"""동기화 서버 시험의 서버 바꿔 끼우기 — 같은 시험을 파이썬 서버와 Rust 서버에 그대로 돌린다.

기본은 파이썬 서버를 이 프로세스 안에서 띄운다(`PyBackend`, 지금까지와 같다).
환경 변수 `ERGO_SERVER_BIN` 에 Rust 서버 실행 파일(server/ 에서 cargo build --release 한 ergo-note-server)을 주면
그 파일을 자식 프로세스로 띄운다(`BinBackend`) — 시험의 기대값은 그대로이고 서버를 띄우는 곳만 바뀐다.

시험이 서버 안쪽을 만지던 자리는 이 모듈의 공통 손잡이로 바꿨다:
- 기기 등록: `add_device(name)` (파이썬은 저장소에 바로, Rust 는 HTTP 로 등록 코드 → 등록)
- 시계를 앞으로 돌리기: `clock.t` (파이썬은 주입한 시계, Rust 는 시험 전용 환경 변수 ERGO_TEST_CLOCK_FILE 의 파일)
- 보관 기간 정리: `prune()` (Rust 는 서버를 멈추고 `--prune` 한 번 돌린 뒤 다시 띄운다)
- 서버를 다시 켜기: `restart()`
- 남은 디스크 공간 흉내: `fake_free(base)` (파이썬은 shutil.disk_usage 대체, Rust 는 ERGO_TEST_FREE_FILE)
- 요청 속도 제한 값: `rate=(초당, 최대)` (Rust 는 ERGO_TEST_RATE)
- 올리기 잠금 표(`_ulocks`) 검사: 파이썬 내부라 `ulocks()` 가 None 이면(Rust) 건너뛴다 — Rust 쪽은 server/src/store.rs 의 #[test] 가 본다
- 설정 파일에 옛 `agent_*` 키가 있어도 두 서버가 뜬다: `extra_cfg={…}` 로 설정 파일에 키를 더 넣는다(R0657 — 서버 쪽 도우미는 걷었고, 남은 설정은 무시)
"""
from __future__ import annotations

import json
import os
import re
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest.mock
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))

import sync_server as S  # noqa: E402

BIN = os.environ.get("ERGO_SERVER_BIN") or None


MIB = 1024 * 1024


def big_size(plain: int) -> int:
    """평문 plain 바이트의 조각 형식 암호문 길이 = 1 + 평문 + 조각 수 * 28 (계약: 평문 8MiB 조각마다 +28, 머리 1바이트)"""
    return 1 + plain + -(-plain // (8 * MIB)) * 28


def big_cipher(plain: int = 21 * MIB + 3, first: int = 2, seed: int = 0) -> bytes:
    """조각 형식(첫 바이트 2) 흉내. 바이트마다 위치를 알아볼 수 있게 반복 무늬를 쓴다(범위 시험에서 어긋난 자리를 잡으려고)"""
    n = big_size(plain)
    pat = bytes((i * 7 + seed) % 251 for i in range(65521))  # 소수 길이라 조각 경계와 안 맞는다
    body = (pat * (-(-(n - 1) // len(pat))))[:n - 1]
    return bytes([first]) + body


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class ValueBox:
    """`.t` 에 값을 쓰면 파일에도 적히는 시계(Rust 서버의 시험용 시계 파일)"""

    def __init__(self, path: Path, t: float):
        self.path = path
        self._t = t
        self.path.write_text(repr(t), "ascii")

    @property
    def t(self) -> float:
        return self._t

    @t.setter
    def t(self, value: float) -> None:
        self._t = value
        tmp = self.path.with_suffix(".tmp")
        tmp.write_text(repr(value), "ascii")
        os.replace(tmp, self.path)  # 서버가 반쯤 쓴 파일을 읽지 않게

    def __call__(self) -> float:
        return self._t


class FreeHandle:
    """`.v` 에 값을 쓰면 서버가 보는 '남은 디스크 바이트' 기준값이 바뀐다(파이썬: 대체한 disk_usage, Rust: 파일)"""

    def __init__(self, set_fn, v):
        self._set, self._v = set_fn, v
        set_fn(v)

    @property
    def v(self):
        return self._v

    @v.setter
    def v(self, value):
        self._v = value
        self._set(value)


class PyBackend:
    kind = "py"

    def __init__(self, tmp: Path, days: float = 365, clock=None, rate=(1000, 5000), announce=None, extra_cfg=None):
        self.tmp = tmp
        self.days = days
        self.clock = clock  # 시험이 주입한 시계(없으면 실제 시각)
        self.rate = rate
        self.announce = announce or (lambda m: None)
        self.extra_cfg = extra_cfg or {}  # 파이썬 쪽은 설정 파일 없이 핸들러를 바로 만든다(설정 읽기는 test_server 의 load_config 시험이 따로 본다) — 두 벌 같은 호출 꼴만 맞춘다
        self.httpd = None
        self.store = None
        self.pairing = None
        self.start()

    @property
    def data_dir(self) -> Path:
        return self.tmp / "data"

    def start(self) -> None:
        kw = {"clock": self.clock} if self.clock is not None else {}
        self.store = S.SyncStore(self.data_dir, history_days=self.days, lock_dir=True, **kw)  # 서버와 같게 자료 폴더 잠금을 쥔다
        self.pairing = S.Pairing(self.announce, **kw)
        handler = S.make_handler(self.store, self.pairing, limiter=S.RateLimiter(*self.rate))
        self.httpd = S.SyncHTTPServer(("127.0.0.1", 0), handler)
        self.httpd.daemon_threads = True
        self.httpd.handle_error = lambda *a: None  # 응답 없이 끊는 파이썬 서버의 잡히지 않은 예외 출력을 조용히(동작은 그대로)
        self.port = self.httpd.server_address[1]
        self.url = f"http://127.0.0.1:{self.port}"
        self.server_address = self.httpd.server_address
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()

    def stop(self) -> None:
        if self.httpd is not None:
            self.httpd.shutdown()
            self.httpd.server_close()
            self.httpd = None
        if self.store is not None:
            self.store.close()  # 자료 폴더 잠금을 놓는다(다시 켜기·다른 서버가 같은 폴더를 열 수 있게)

    def restart(self) -> None:
        self.stop()
        self.start()

    def new_code(self) -> str:
        return self.pairing.new_code()

    def add_device(self, name: str) -> str:
        return self.store.add_device(name)[1]

    def prune(self) -> int:
        return self.store.prune()

    def clean_uploads(self) -> int:
        return self.store.clean_uploads()

    @property
    def history_days(self) -> float:
        return self.store.history_days

    def ulocks(self):
        return self.store._ulocks

    def fake_free(self, base: int) -> FreeHandle:
        def usage(path):
            written = sum(p.stat().st_size for p in (self.data_dir / "uploads").glob("*.part"))
            return type("U", (), {"total": 0, "used": 0, "free": handle.v - written})()
        patcher = unittest.mock.patch.object(S.shutil, "disk_usage", usage)
        patcher.start()
        self._patchers = getattr(self, "_patchers", []) + [patcher]
        handle = FreeHandle(lambda v: None, base)
        return handle

    def close(self) -> None:
        self.stop()
        for p in getattr(self, "_patchers", []):
            p.stop()


class BinBackend:
    kind = "bin"

    def __init__(self, tmp: Path, days: float = 365, clock=None, rate=(1000, 5000), announce=None, extra_cfg=None):
        self.tmp = tmp
        self.days = days
        self.rate = rate
        self.extra_cfg = extra_cfg or {}
        self.port = free_port()
        self.url = f"http://127.0.0.1:{self.port}"
        self.server_address = ("127.0.0.1", self.port)
        self.proc = None
        self.free_file = None
        self.clock_file = tmp / "clock.txt"
        self.clock = ValueBox(self.clock_file, clock.t if clock is not None else time.time()) if clock is not None else None
        self.cfg = tmp / "server_cfg.json"
        self.log = tmp / "server.log"
        self.start()

    @property
    def data_dir(self) -> Path:
        return self.tmp / "data"

    def _env(self) -> dict:
        env = {**os.environ, "ERGO_TEST_RATE": f"{self.rate[0]},{self.rate[1]}"}
        if self.clock is not None:
            env["ERGO_TEST_CLOCK_FILE"] = str(self.clock_file)
        if self.free_file is not None:
            env["ERGO_TEST_FREE_FILE"] = str(self.free_file)
        return env

    def _cmd(self, *extra) -> list:
        cfg = {"data_path": str(self.data_dir), "host": "127.0.0.1", "port": self.port, "history_days": self.days}
        cfg.update(self.extra_cfg)
        self.cfg.write_text(json.dumps(cfg), "utf-8")
        return [BIN, "--config", str(self.cfg), "--web", str(ROOT / "web"), *extra]

    def start(self) -> None:
        self._logfh = open(self.log, "ab")
        self.proc = subprocess.Popen(self._cmd(), stdout=self._logfh, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, env=self._env())
        for _ in range(200):
            if self.proc.poll() is not None:
                self._logfh.close()
                raise RuntimeError("Rust 서버가 바로 끝났어요:\n" + self.log.read_text("utf-8", "replace")[-2000:])
            try:
                socket.create_connection(self.server_address, timeout=2).close()  # 요청 속도 제한 표를 쓰지 않게 연결만 본다
                return
            except OSError:
                time.sleep(0.05)
        raise RuntimeError("Rust 서버가 안 떴어요")

    def stop(self) -> None:
        if self.proc is not None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait()
            self.proc = None
            self._logfh.close()

    def restart(self) -> None:
        self.stop()
        self.start()

    def _post(self, path: str, body: dict | None = None) -> dict:
        data = json.dumps(body).encode() if body is not None else None
        r = urllib.request.Request(self.url + path, data=data, method="POST", headers={"Content-Type": "application/json"} if data else {})
        with urllib.request.urlopen(r, timeout=10) as res:
            return json.loads(res.read())

    def new_code(self) -> str:
        return self._post("/api/pair-code")["code"]

    def add_device(self, name: str) -> str:
        return self._post("/api/pair", {"code": self.new_code(), "name": name})["device_key"]

    def prune(self) -> int:
        self.stop()
        r = subprocess.run(self._cmd("--prune"), capture_output=True, text=True, encoding="utf-8", env=self._env(), timeout=60)
        self.start()
        m = re.search(r"오래된 판 (\d+)개", r.stdout)
        assert r.returncode == 0 and m, (r.stdout, r.stderr)
        return int(m.group(1))

    def clean_uploads(self) -> int:
        self.restart()  # 서버는 시작 때·새 올리기 때 정리한다 — 시작 정리를 돌린다(개수는 알 수 없다)
        return 0

    @property
    def history_days(self) -> float:
        return self.days

    def ulocks(self):
        return None

    def fake_free(self, base: int) -> FreeHandle:
        self.free_file = self.tmp / "free.txt"
        handle = FreeHandle(lambda v: self.free_file.write_text(str(v), "ascii"), base)
        self.restart()  # 환경 변수(파일 경로)를 넘기려면 서버를 다시 띄워야 한다
        return handle

    def close(self) -> None:
        self.stop()


def make_backend(tmp: Path, **kw):
    return (BinBackend if BIN else PyBackend)(tmp, **kw)
