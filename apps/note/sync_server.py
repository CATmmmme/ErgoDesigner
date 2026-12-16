#!/usr/bin/env python3
"""ErgoNote 동기화 서버 — 파이썬 표준 라이브러리만 쓴다.

- 웹 앱(web/)을 같은 주소로 내어 준다.
- 로그인·구독 없음: 서버 창에 뜨는 6자리 코드(일회용·5분)로 기기를 등록하면 기기 키를 준다.
  기기 키는 서버에 해시로만 남는다.
- 종단간 암호화: 서버는 암호문(파일 내용·경로)과 경로 id(HMAC)만 받는다. 평문·키를 모른다.
- 바뀐 파일만 주고받는다(버전 번호), 삭제는 묘비로 전파, 이전 판은 보관 기간(기본 365일) 동안 남긴다.
- 20MB 넘는 파일(조각 형식 암호문)은 조각을 임시 파일에 이어 쓰고(/api/upload) 범위(Range)로 내려 준다 — 본문을 메모리에 통째로 들지 않는다.
  능력 표시(X-Big: 1)를 안 보낸 옛 앱에는 그런 큰 항목을 목록·내려받기에서 감춘다.
- 충돌은 덮지 않는다: 기준 판이 다르면 409 로 거절하고, 기기가 충돌 사본을 새 파일로 올린다.

실행: py -3 sync_server.py [--config sync_config.json]
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import hmac
import json
import math
import mimetypes
import os
import re
import secrets
import shutil
import ssl
import sys
import threading
import time
import urllib.parse
from contextlib import contextmanager
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


APP_VERSION = "0.1.0"
HERE = Path(__file__).resolve().parent
WEB_DIR = HERE / "web"
DEFAULT_CONFIG = HERE / "sync_config.json"
DEFAULT_PORT = 8765


class SyncHTTPServer(ThreadingHTTPServer):
    """대기열 5(기본)는 브라우저가 한꺼번에 여러 연결을 열면 넘쳐 Windows 가 접속을 거부한다(ERR_CONNECTION_REFUSED)."""
    request_queue_size = 128


MAX_BODY = 64 * 1024 * 1024
MAX_PAIR_BODY = 4096    # /api/pair 본문 상한 — {"code": 6자리, "name": 기기 이름(32자로 자름)}
MAX_META = 4096
# 20MB 넘는 파일(web/js/vaultcrypto.js 큰 파일 절): 작은 형식 암호문 = 평문 + 29 바이트, 이보다 크면 조각 형식(평문 8MiB 조각마다 +28)
BIG_MIN = 20 * 1024 * 1024 + 29
BIG_CHUNK = 8 * 1024 * 1024
BIG_OVER = 12 + 16
BIG_FORMAT = 2
MAX_BIG = 100 * 1024**3     # [AI 제안] 파일 하나 상한 — 100GiB
MIN_FREE = 1024**3          # [AI 제안] 올리기 뒤에도 남겨 둘 빈 공간 — 1GiB
UPLOAD_TTL = 86400          # [AI 제안] 끊긴 올리기 임시 파일을 지우는 나이(초) — 24시간
STREAM_PIECE = 1024 * 1024
HIST_KEYS = ("version", "time", "size", "deleted", "hmac", "device", "meta")
CODE_TTL = 300          # 등록 코드 유효 시간(초) — 5분
CODE_MAX_TRIES = 5      # 틀리면 이 횟수 뒤 코드 잠금
IP_PAIR_FAILS = 5       # 한 주소가 이만큼 틀리면
IP_PAIR_LOCK = 900      # 이 시간(초) 동안 등록 시도 막음
ID_RE = re.compile(r"^[0-9a-f]{64}$")
LOOPBACK = {"127.0.0.1", "::1", "localhost"}
TRACK_MAX = 4096        # 주소별 틀린 횟수·속도 제한 통 표가 이 수를 넘으면 오래된 것부터 치운다(새 주소마다 표가 끝없이 커지지 않게)
LOCK_NAME = "server.lock"   # 자료 폴더 잠금 파일 — 서버(파이썬·Rust 판)가 도는 동안 flock 배타 잠금을 쥔다
# 서버 PC 의 루프백 이름(Host)·출처(Origin) — DNS 되묶기 페이지는 Host 가 자기 이름이고 브라우저가 Origin 을 붙인다
LOOPBACK_HOST_RE = re.compile(r"(?:127\.0\.0\.1|localhost|\[::1\])(?::[0-9]{1,5})?", re.ASCII | re.IGNORECASE)
LOOPBACK_ORIGIN_RE = re.compile(r"https?://" + LOOPBACK_HOST_RE.pattern, re.ASCII | re.IGNORECASE)


def sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def now_text(ts: float) -> str:
    return datetime.fromtimestamp(ts).strftime("%Y-%m-%d %H:%M")


def sanitize_device_name(name: str) -> str:
    bad = set('<>:"|?*\\/()[]#^') | {chr(c) for c in range(32)}
    cleaned = "".join(ch for ch in (name or "") if ch not in bad).strip()
    return cleaned[:32].strip() or "기기"


def big_plain_size(csize: int) -> int:
    """조각 형식 암호문 크기 → 평문 크기(조각 형식 크기가 아니면 -1). vaultcrypto.js bigPlainSize 와 같다"""
    n = -(-(csize - 1) // (BIG_CHUNK + BIG_OVER))
    s = csize - 1 - n * BIG_OVER
    return s if n > 0 and (n - 1) * BIG_CHUNK < s <= n * BIG_CHUNK else -1


class UploadOffset(Exception):
    """조각 시작 위치가 서버가 받은 길이와 다름 — have 가 지금까지 받은 바이트"""

    def __init__(self, have: int):
        super().__init__("조각 위치가 맞지 않아요")
        self.have = have


class DiskFull(Exception):
    pass


class StoreLocked(Exception):
    """자료 폴더를 다른 서버(프로세스)가 쥐고 있음"""


def _lock_file(path: Path):
    """잠금 파일을 열어 배타 잠금(기다리지 않음)을 건다 — 열린 fd 를 돌려주고, 닫으면 풀린다(프로세스가 죽어도 풀린다).
    유닉스는 flock, 윈도는 첫 1바이트 잠금(msvcrt). Rust 판은 같은 파일에 `File::try_lock`(유닉스 flock·윈도 LockFileEx)으로 건다"""
    fd = os.open(path, os.O_RDWR | os.O_CREAT, 0o666)
    try:
        if os.name == "nt":
            import msvcrt
            try:
                msvcrt.locking(fd, msvcrt.LK_NBLCK, 1)
            except OSError as ex:  # 잠금 충돌(EACCES)
                raise StoreLocked(str(path)) from ex
        else:
            import fcntl
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError as ex:  # 다른 프로세스가 쥐고 있음(EWOULDBLOCK) — 그 밖의 오류는 그대로 올린다
                raise StoreLocked(str(path)) from ex
    except BaseException:
        os.close(fd)
        raise
    return fd


def _atomic_write(target: Path, data: bytes) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    tmp = target.with_name(f".{target.name}.{secrets.token_hex(4)}.tmp")
    with open(tmp, "wb") as fh:
        fh.write(data)
    os.replace(tmp, target)


def check_id(file_id: str) -> str:
    if not isinstance(file_id, str) or not ID_RE.match(file_id):
        raise ValueError("파일 id 가 올바르지 않습니다")
    return file_id


def check_b64(text: str, limit: int) -> str:
    if not isinstance(text, str) or len(text) > limit:
        raise ValueError("암호화된 값이 올바르지 않습니다")
    try:
        base64.b64decode(text, validate=True)
    except Exception as ex:  # noqa: BLE001
        raise ValueError("암호화된 값이 올바르지 않습니다") from ex
    return text


class SyncStore:
    """암호문 저장소. 파일 id(경로 HMAC)마다 버전·묘비·이전 판을 둔다. 평문을 다루지 않는다."""

    def __init__(self, data_dir: Path, history_days: float = 365, clock=time.time, *, lock_dir: bool = False, maintain: bool = True, create: bool = True):
        """lock_dir: 자료 폴더 잠금(`server.lock`)을 쥔다 — 서버·`--revoke` 가 쓴다(못 쥐면 StoreLocked). 닫을 때 close().
        maintain: 열 때 이전 판·끊긴 올리기를 정리한다. create: 폴더가 없으면 만든다(읽기만 하는 `--list-devices` 는 둘 다 끈다)"""
        self.root = Path(data_dir).resolve()
        self._lock_fd = None
        if create:
            self.root.mkdir(parents=True, exist_ok=True)
        if lock_dir:
            self._lock_fd = _lock_file(self.root / LOCK_NAME)  # 상태를 읽기 전에 쥔다 — 읽은 뒤에 다른 서버가 쓰면 낡은 메모리로 덮게 된다
        self.blobs = self.root / "blobs"
        self.uploads = self.root / "uploads"  # 끊긴 큰 파일 올리기의 임시 파일(.part)·세션(.json) — 다 올리고 검증된 뒤에야 blobs 로 옮김
        self._ulocks: dict[str, threading.Lock] = {}
        self.history_days = float(history_days)
        self.clock = clock
        self.lock = threading.RLock()
        self.state_file = self.root / "state.json"
        self.devices_file = self.root / "devices.json"
        self.vault_file = self.root / "vault.json"
        self.seq = 0
        self.files: dict[str, dict] = {}
        self.devices: dict[str, dict] = {}
        self.vault: dict | None = None
        self._load()
        if maintain:
            self.prune()
            self.clean_uploads()

    def close(self) -> None:
        """자료 폴더 잠금을 놓는다(없으면 아무 일도 안 한다)"""
        fd, self._lock_fd = self._lock_fd, None
        if fd is not None:
            os.close(fd)

    # ---------- 저장 ----------
    def _load(self) -> None:
        if self.state_file.exists():
            st = json.loads(self.state_file.read_text("utf-8"))
            self.seq = int(st.get("seq", 0))
            self.files = st.get("files", {})
        if self.devices_file.exists():
            self.devices = json.loads(self.devices_file.read_text("utf-8"))
        if self.vault_file.exists():
            self.vault = json.loads(self.vault_file.read_text("utf-8"))

    def _save(self) -> None:
        _atomic_write(self.state_file, json.dumps({"seq": self.seq, "files": self.files}, separators=(",", ":")).encode())

    def _commit(self, file_id: str, e: dict, seq: int) -> None:
        """새 판(사본)을 먼저 원자 저장하고 성공한 뒤에만 메모리에 반영 — 저장 실패 뒤 재시도가 저장 없이 same·ok 가 되지 않게"""
        files = {**self.files, file_id: e}
        _atomic_write(self.state_file, json.dumps({"seq": seq, "files": files}, separators=(",", ":")).encode())
        self.seq, self.files = seq, files

    def _save_devices(self) -> None:
        _atomic_write(self.devices_file, json.dumps(self.devices, ensure_ascii=False, indent=1).encode("utf-8"))

    def _blob(self, file_id: str, version: int) -> Path:
        return self.blobs / file_id[:2] / file_id / f"{version}.bin"

    @staticmethod
    def _public(file_id: str, e: dict) -> dict:
        return {"id": file_id, "version": e["version"], "deleted": e["deleted"], "hmac": e.get("hmac"),
                "size": e.get("size", 0), "time": e.get("time", 0), "meta": e.get("meta")}

    # ---------- 볼트 머리(소금·검증 블록) ----------
    def get_vault(self) -> dict | None:
        with self.lock:
            return dict(self.vault) if self.vault else None

    def init_vault(self, salt: str, check: str, kdf: dict) -> bool:
        check_b64(salt, 256)
        check_b64(check, 1024)
        if not isinstance(kdf, dict) or set(kdf) - {"name", "N", "r", "p"}:
            raise ValueError("kdf 값이 올바르지 않습니다")
        with self.lock:
            if self.vault:
                return False
            vault = {"salt": salt, "check": check, "kdf": kdf, "created": now_text(self.clock())}
            _atomic_write(self.vault_file, json.dumps(vault).encode())
            self.vault = vault  # 저장이 성공한 뒤에만 공개 — 실패하면 미초기화로 남아 다시 시도할 수 있게
            return True

    # ---------- 동기화 ----------
    def changes(self, since: int, big: bool = True) -> dict:
        """big=False(능력 표시가 없는 옛 앱): 큰 파일 항목은 감춘다 — 옛 앱은 그 암호문을 풀지 못하고 통째로 받다가 멈출 수 있다"""
        with self.lock:
            entries = [self._public(i, e) for i, e in self.files.items()
                       if e["version"] > since and (big or e.get("size", 0) <= BIG_MIN)]
            entries.sort(key=lambda e: e["version"])
            return {"cursor": self.seq, "entries": entries}

    def entry(self, file_id: str) -> dict | None:
        with self.lock:
            e = self.files.get(check_id(file_id))
            return self._public(file_id, e) if e else None

    def read(self, file_id: str, version: int | None = None) -> tuple[bytes, dict]:
        check_id(file_id)
        with self.lock:
            e = self.files.get(file_id)
            if not e:
                raise FileNotFoundError(file_id)
            if version is None or int(version) == e["version"]:
                if e["deleted"]:
                    raise FileNotFoundError(file_id)
                return self._blob(file_id, e["version"]).read_bytes(), self._public(file_id, e)
            for h in e.get("history", []):
                if h["version"] == int(version) and not h["deleted"]:
                    return self._blob(file_id, h["version"]).read_bytes(), dict(h, id=file_id, meta=e.get("meta"))
            raise FileNotFoundError(file_id)

    def open_blob(self, file_id: str, version: int | None = None):
        """read 와 같은 판 고르기, 내용은 열린 파일로 — (파일, 크기, 판 정보). 부르는 쪽이 닫는다(통째로 읽지 않으려고)"""
        check_id(file_id)
        with self.lock:
            e = self.files.get(file_id)
            if not e:
                raise FileNotFoundError(file_id)
            if version is None or int(version) == e["version"]:
                if e["deleted"]:
                    raise FileNotFoundError(file_id)
                info = self._public(file_id, e)
            else:
                h = next((h for h in e.get("history", []) if h["version"] == int(version) and not h["deleted"]), None)
                if not h:
                    raise FileNotFoundError(file_id)
                info = dict(h, id=file_id, meta=e.get("meta"))
            fh = open(self._blob(file_id, info["version"]), "rb")
            return fh, os.fstat(fh.fileno()).st_size, info

    def history(self, file_id: str, big: bool = True) -> list[dict]:
        """새 판 먼저. meta = 그 판을 올릴 때 기기가 암호화해 보낸 값(경로·수정 시각·기기 이름), 이 기능 전 판은 없음(None).
        big=False: 큰 판의 내용 표식을 감춰 옛 앱이 '되돌릴 수 없음'으로 보게 한다"""
        check_id(file_id)
        with self.lock:
            e = self.files.get(file_id)
            if not e:
                return []
            rows = [{k: e.get(k) for k in HIST_KEYS}] + [dict(h) for h in reversed(e.get("history", []))]
            for r in rows:
                r.setdefault("meta", None)
                if not big and (r.get("size") or 0) > BIG_MIN:
                    r["hmac"] = None
            return rows

    def deleted_files(self) -> list[dict]:
        """지운 파일(묘비 머리) 중 되살릴 내용 판이 남은 것 — version 은 그 마지막 내용 판(GET /api/file?version= 으로 받음). 새로 지운 것 먼저"""
        with self.lock:
            out = []
            for i, e in self.files.items():
                if not e["deleted"]:
                    continue
                last = next((h for h in reversed(e.get("history", [])) if not h["deleted"]), None)
                if last:
                    out.append({"id": i, "meta": e.get("meta"), "time": e.get("time", 0), "version": last["version"]})
            out.sort(key=lambda f: -f["time"])
            return out

    def _push_history(self, e: dict) -> None:
        e.setdefault("history", []).append({k: e.get(k) for k in HIST_KEYS})

    def put(self, file_id: str, data: bytes, meta: str, hmac_hex: str, base_version: int, device: str) -> dict:
        check_id(file_id)
        check_b64(meta, MAX_META)
        if not isinstance(hmac_hex, str) or not ID_RE.match(hmac_hex):
            raise ValueError("내용 표식이 올바르지 않습니다")
        with self.lock:
            cur = self.files.get(file_id)
            if cur and not cur["deleted"] and cur.get("hmac") == hmac_hex:
                return {"status": "same", "entry": self._public(file_id, cur)}
            # 기준 판이 지금 판과 다르면 덮지 않는다. 묘비 위에 쓰는 것은 되살리기로 받는다(내용을 잃지 않게).
            if cur and int(base_version or 0) != cur["version"] and not cur["deleted"]:
                return {"status": "conflict", "current": self._public(file_id, cur)}
            version = self.seq + 1
            _atomic_write(self._blob(file_id, version), data)  # 저장 실패 뒤 재시도는 같은 판 번호라 이 blob 을 덮어쓴다
            new = {**cur, "history": list(cur.get("history", []))} if cur else {}
            if cur:
                self._push_history(new)
            new.update({"version": version, "deleted": False, "hmac": hmac_hex, "size": len(data),
                        "time": int(self.clock() * 1000), "meta": meta, "device": device})
            gone = self._expire(new)
            self._commit(file_id, new, version)
            self._unlink(file_id, gone)  # 옛 blob 정리는 저장 성공 뒤
            return {"status": "ok", "entry": self._public(file_id, new)}

    def delete(self, file_id: str, base_version: int, device: str, meta: str | None = None) -> dict:
        """meta: 지우는 기기가 암호화해 보낸 값 — 묘비에 적어 '지운 파일'이 지운 기기를 보이게(없거나 틀리면 앞 판의 것을 그대로)"""
        check_id(file_id)
        try:
            meta = check_b64(meta, MAX_META) if meta else None
        except ValueError:
            meta = None
        with self.lock:
            cur = self.files.get(file_id)
            if not cur or cur["deleted"]:
                return {"status": "ok", "entry": self._public(file_id, cur) if cur else None}
            if int(base_version or 0) != cur["version"]:
                return {"status": "conflict", "current": self._public(file_id, cur)}
            new = {**cur, "history": list(cur.get("history", []))}
            self._push_history(new)
            new.update({"version": self.seq + 1, "deleted": True, "hmac": None, "size": 0,
                        "time": int(self.clock() * 1000), "device": device, **({"meta": meta} if meta else {})})
            self._commit(file_id, new, self.seq + 1)
            return {"status": "ok", "entry": self._public(file_id, new)}

    # ---------- 큰 파일 올리기(조각을 임시 파일에 이어 씀) ----------
    def _session_paths(self, uid: str) -> tuple[Path, Path]:
        return self.uploads / f"{uid}.json", self.uploads / f"{uid}.part"

    @contextmanager
    def _ulock(self, uid: str, dev_id: str | None = None):
        """올리기 번호별 잠금. dev_id 를 주면(조각·끝내기·취소) 번호 꼴·세션 존재·소유 기기를 확인한 뒤에야 잠금을 만든다(틀린 번호가 잠금을 쌓지 않게).
        세션이 끝나면 _drop_session 이 표에서 뺀다 — 기다리던 쪽이 낡은 잠금을 쥐고 깨면 다시 잡는다"""
        if dev_id is not None:
            self._session(uid, dev_id)
        while True:
            with self.lock:
                lk = self._ulocks.setdefault(uid, threading.Lock())
            lk.acquire()
            with self.lock:
                if self._ulocks.get(uid) is lk:
                    break
            lk.release()
        try:
            yield
        finally:
            lk.release()

    def _session(self, uid: str, dev_id: str) -> dict:
        if not isinstance(uid, str) or not re.fullmatch(r"[0-9a-f]{32}", uid):
            raise ValueError("올리기 번호가 올바르지 않습니다")
        meta_file, part = self._session_paths(uid)
        try:
            s = json.loads(meta_file.read_text("utf-8"))
        except (FileNotFoundError, ValueError) as ex:
            raise FileNotFoundError(uid) from ex
        if s.get("dev") != dev_id or not part.exists():
            raise FileNotFoundError(uid)
        return s

    def _drop_session(self, uid: str, release: bool = True) -> None:
        """release=False: 같은 잠금 안에서 곧 새 세션을 만들 때(upload_start)"""
        for p in self._session_paths(uid):
            p.unlink(missing_ok=True)
        if release:
            with self.lock:
                self._ulocks.pop(uid, None)

    def _reserved(self) -> int:
        """진행 중인 올리기가 앞으로 쓸 바이트(선언한 크기 - 이미 받은 길이)의 합 — 여유 공간에서 미리 뺀다"""
        total = 0
        for meta_file in self.uploads.glob("*.json"):
            try:
                size = int(json.loads(meta_file.read_text("utf-8"))["size"])
                have = meta_file.with_suffix(".part").stat().st_size
            except (OSError, ValueError, KeyError, TypeError):
                continue
            total += max(0, size - have)
        return total

    def _check_space(self, need: int) -> None:
        if shutil.disk_usage(self.uploads).free - self._reserved() < need + MIN_FREE:
            raise DiskFull("서버 저장 공간이 모자라요")

    def upload_start(self, file_id: str, data_len: int, meta: str, hmac_hex: str, base_version: int, dev_id: str) -> dict:
        """큰 파일 올리기 시작. 이미 같은 내용이면 same, 기준 판이 다르면 conflict(작은 파일과 같은 규칙), 아니면 upload 번호.
        같은 기기·같은 파일의 앞선 올리기는 버리고 처음부터 다시(끊긴 올리기를 이어 쓰지 않음)"""
        check_id(file_id)
        check_b64(meta, MAX_META)
        if not isinstance(hmac_hex, str) or not ID_RE.match(hmac_hex):
            raise ValueError("내용 표식이 올바르지 않습니다")
        if not isinstance(data_len, int) or not BIG_MIN <= data_len <= MAX_BIG or big_plain_size(data_len) <= 0:
            raise ValueError("큰 파일 암호문 크기가 올바르지 않습니다")
        with self.lock:
            cur = self.files.get(file_id)
            if cur and not cur["deleted"] and cur.get("hmac") == hmac_hex:
                return {"status": "same", "entry": self._public(file_id, cur)}
            if cur and int(base_version or 0) != cur["version"] and not cur["deleted"]:
                return {"status": "conflict", "current": self._public(file_id, cur)}
        self.clean_uploads()
        uid = sha256_hex(f"{dev_id}|{file_id}".encode())[:32]
        with self._ulock(uid):
            meta_file, part = self._session_paths(uid)
            self._drop_session(uid, release=False)
            self.uploads.mkdir(parents=True, exist_ok=True)
            with self.lock:  # 다른 올리기와 동시에 재도 서로의 몫을 겹쳐 세지 않게, 여유 재기부터 예약(세션 쓰기)까지 한 덩이로
                try:
                    self._check_space(data_len)
                except DiskFull:
                    self._drop_session(uid)
                    raise
                part.touch()
                _atomic_write(meta_file, json.dumps({"dev": dev_id, "id": file_id, "meta": meta, "hmac": hmac_hex,
                                                     "size": data_len, "base": int(base_version or 0)}).encode())
        return {"status": "upload", "upload": uid, "offset": 0}

    def upload_append(self, uid: str, dev_id: str, offset: int, read, length: int) -> int:
        """조각 하나를 임시 파일 끝에 잇는다. read(n) 은 요청 본문에서 n 바이트 이하를 읽는 함수. 돌려주는 값 = 지금까지 받은 길이"""
        with self._ulock(uid, dev_id):
            s = self._session(uid, dev_id)
            part = self._session_paths(uid)[1]
            have = part.stat().st_size
            if int(offset) != have:
                raise UploadOffset(have)
            if length <= 0 or have + length > s["size"]:
                raise ValueError("조각 크기가 올바르지 않습니다")
            try:
                self._check_space(0)  # 이 세션의 남은 몫도 예약에 들어 있어, 여유가 예약 + 보존 공간 밑이면 더 쓰지 않는다
            except DiskFull:
                self._drop_session(uid)
                raise
            left = length
            try:
                with open(part, "ab") as fh:
                    while left:
                        b = read(min(STREAM_PIECE, left))
                        if not b:
                            raise ValueError("조각이 도중에 끊겼어요")
                        fh.write(b)
                        left -= len(b)
            except BaseException:
                os.truncate(part, have)  # 반쯤 쓴 조각은 버려 다시 같은 위치에서 받게 한다
                raise
            return have + length

    def upload_finish(self, uid: str, dev_id: str) -> dict:
        """다 받았는지·조각 형식 머리인지 보고, 기준 판을 다시 확인한 뒤에야 판으로 올린다(그 전에는 changes·history 에 안 보임)"""
        with self._ulock(uid, dev_id):
            s = self._session(uid, dev_id)
            meta_file, part = self._session_paths(uid)
            if part.stat().st_size != s["size"]:
                raise ValueError("아직 다 올리지 않았어요")
            with open(part, "rb") as fh:
                if fh.read(1) != bytes([BIG_FORMAT]):
                    self._drop_session(uid)
                    raise ValueError("큰 파일 암호문 모양이 맞지 않아요")
            file_id = s["id"]
            with self.lock:
                cur = self.files.get(file_id)
                if cur and not cur["deleted"] and cur.get("hmac") == s["hmac"]:
                    self._drop_session(uid)
                    return {"status": "same", "entry": self._public(file_id, cur)}
                if cur and s["base"] != cur["version"] and not cur["deleted"]:
                    self._drop_session(uid)
                    return {"status": "conflict", "current": self._public(file_id, cur)}
                version = self.seq + 1
                target = self._blob(file_id, version)
                target.parent.mkdir(parents=True, exist_ok=True)
                os.replace(part, target)
                new = {**cur, "history": list(cur.get("history", []))} if cur else {}
                if cur:
                    self._push_history(new)
                new.update({"version": version, "deleted": False, "hmac": s["hmac"], "size": s["size"],
                            "time": int(self.clock() * 1000), "meta": s["meta"], "device": self.devices.get(dev_id, {}).get("name", "")})
                gone = self._expire(new)
                self._commit(file_id, new, version)
                self._unlink(file_id, gone)
                self._drop_session(uid)
                return {"status": "ok", "entry": self._public(file_id, new)}

    def upload_abort(self, uid: str, dev_id: str) -> None:
        with self._ulock(uid, dev_id):
            self._session(uid, dev_id)
            self._drop_session(uid)

    def clean_uploads(self) -> int:
        """UPLOAD_TTL 보다 오래 안 만진 임시 파일을 정리한다(올리다 끊겨 쌓이지 않게) — 서버 시작·새 올리기 때.
        세션(.json)과 조각 파일(.part)은 한 쌍으로 보고 둘 중 나중에 만진 시각으로 잰다(오래 올리는 중인 세션을 지우지 않게)"""
        if not self.uploads.is_dir():
            return 0
        limit, n, groups = self.clock() - UPLOAD_TTL, 0, {}
        for p in self.uploads.iterdir():
            try:
                if p.is_file():
                    key = p.name if p.name.startswith(".") else p.stem  # 쓰다 만 임시(.이름.tmp)는 각자
                    groups.setdefault(key, []).append((p, p.stat().st_mtime))
            except FileNotFoundError:
                pass
        for key, files in groups.items():
            if max(t for _, t in files) >= limit:
                continue
            for p, _ in files:
                try:
                    p.unlink()
                    n += 1
                except FileNotFoundError:
                    pass
            with self.lock:
                self._ulocks.pop(key, None)
        return n

    # ---------- 이전 판 정리 ----------
    def _expire(self, e: dict) -> list[int]:
        """보관 기간이 지난 이전 판을 e 의 이력에서 빼고 그 판 번호들을 돌려준다(blob 은 안 지움)"""
        limit = (self.clock() - self.history_days * 86400) * 1000
        hist = e.get("history", [])
        # 판을 올린 시각 기준으로 보관 기간이 지나면 지운다
        e["history"] = [h for h in hist if h.get("time", 0) >= limit]
        return [h["version"] for h in hist if h.get("time", 0) < limit]

    def _unlink(self, file_id: str, versions: list[int]) -> None:
        for v in versions:
            self._blob(file_id, v).unlink(missing_ok=True)

    def _prune_one(self, file_id: str, e: dict) -> int:
        gone = self._expire(e)
        self._unlink(file_id, gone)
        return len(gone)

    def prune(self) -> int:
        with self.lock:
            gone = sum(self._prune_one(i, e) for i, e in self.files.items())
            if gone:
                self._save()
            return gone

    # ---------- 기기 ----------
    def add_device(self, name: str) -> tuple[str, str]:
        with self.lock:
            dev_id = secrets.token_hex(8)
            key = secrets.token_urlsafe(32)
            self.devices[dev_id] = {"name": sanitize_device_name(name), "key_hash": sha256_hex(key.encode()),
                                    "created": now_text(self.clock()), "last_seen": ""}
            self._save_devices()
            return dev_id, key

    def device_for_key(self, key: str | None) -> tuple[str, dict] | None:
        if not key or len(key) > 200:
            return None
        h = sha256_hex(key.encode())
        with self.lock:
            for dev_id, d in self.devices.items():
                if hmac.compare_digest(d["key_hash"], h):
                    return dev_id, d
        return None

    def touch_device(self, dev_id: str) -> None:
        with self.lock:
            d = self.devices.get(dev_id)
            stamp = now_text(self.clock())
            if d is not None and d.get("last_seen") != stamp:
                d["last_seen"] = stamp
                self._save_devices()

    def list_devices(self) -> list[dict]:
        with self.lock:
            return [{"id": i, "name": d["name"], "created": d["created"], "last_seen": d.get("last_seen", "")}
                    for i, d in self.devices.items()]

    def revoke(self, dev_id: str) -> bool:
        with self.lock:
            if self.devices.pop(dev_id, None) is None:
                return False
            self._save_devices()
            return True


class Pairing:
    """6자리 등록 코드. 서버 창에만 찍힌다. 일회용·5분 만료·5번 틀리면 잠금(새 코드를 서버에서 다시 받아야 함)."""

    def __init__(self, announce=print, clock=time.time):
        self.announce = announce
        self.clock = clock
        self.lock = threading.Lock()
        self.code: str | None = None
        self.expires = 0.0
        self.tries = 0
        self.ip_fails: dict[str, list] = {}

    def new_code(self) -> str:
        with self.lock:
            self.code = f"{secrets.randbelow(1_000_000):06d}"
            self.expires = self.clock() + CODE_TTL
            self.tries = 0
            code = self.code
        self.announce(f"[기기 등록 코드] {code}  ({CODE_TTL // 60}분 동안, 한 번만 쓸 수 있어요)")
        return code

    def _sweep(self, now: float) -> None:
        """표가 TRACK_MAX 를 넘으면 15분이 지난 기록을 치우고, 그래도 넘으면 잠기지 않은(5번 미만) 주소·오래된 주소부터 절반으로 줄인다 — 잠긴 주소는 마지막에 밀어낸다"""
        keep = {ip: [t for t in fails if t > now - IP_PAIR_LOCK] for ip, fails in self.ip_fails.items()}
        keep = {ip: fails for ip, fails in keep.items() if fails}
        if len(keep) > TRACK_MAX:
            order = sorted(keep, key=lambda ip: (len(keep[ip]) >= IP_PAIR_FAILS, max(keep[ip])))
            for ip in order[: len(keep) - TRACK_MAX // 2]:
                del keep[ip]
        self.ip_fails = keep

    def ip_locked(self, ip: str) -> bool:
        with self.lock:
            now = self.clock()
            fails = [t for t in self.ip_fails.get(ip, []) if t > now - IP_PAIR_LOCK]
            if fails:
                self.ip_fails[ip] = fails
            else:
                self.ip_fails.pop(ip, None)
            return len(fails) >= IP_PAIR_FAILS

    def check(self, code: str, ip: str = "") -> bool:
        if self.ip_locked(ip):
            return False
        with self.lock:
            if not self.code or self.clock() > self.expires:
                self.code = None
                ok = False
            else:
                ok = hmac.compare_digest(str(code or "").strip(), self.code)
            if ok:
                self.code = None
            else:
                self.ip_fails.setdefault(ip, []).append(self.clock())
                if len(self.ip_fails) > TRACK_MAX:
                    self._sweep(self.clock())
                if self.code:
                    self.tries += 1
                    if self.tries >= CODE_MAX_TRIES:
                        self.code = None
                        self.announce("[기기 등록] 5번 틀려서 코드를 잠갔어요. 새 코드가 필요하면 서버 창에 '코드' 를 입력해 주세요.")
            return ok


class RateLimiter:
    """주소별 토큰 통. 초당 rate 개, 최대 burst 개."""

    def __init__(self, rate: float = 50, burst: float = 400, clock=time.monotonic):
        self.rate, self.burst, self.clock = rate, burst, clock
        self.lock = threading.Lock()
        self.buckets: dict[str, list] = {}

    def wait(self, key: str) -> int:
        """통과면 0(토큰 하나 씀), 막히면 토큰 하나가 찰 때까지의 초(올림) — 429 의 Retry-After"""
        with self.lock:
            now = self.clock()
            tokens, last = self.buckets.get(key, [self.burst, now])
            tokens = min(self.burst, tokens + (now - last) * self.rate)
            ok = tokens >= 1
            self.buckets[key] = [tokens - 1 if ok else tokens, now]
            if len(self.buckets) > TRACK_MAX:
                self._sweep(now)
            return 0 if ok else max(1, math.ceil((1 - tokens) / self.rate))

    def _sweep(self, now: float) -> None:
        """표가 TRACK_MAX 를 넘으면 다시 가득 찬 통(= 처음 보는 주소와 같은 것)을 치우고, 그래도 넘으면 가장 찬 통부터 절반으로 줄인다 — 비운 통은 마지막에 밀어낸다"""
        proj = {k: min(self.burst, v[0] + (now - v[1]) * self.rate) for k, v in self.buckets.items()}
        keep = [k for k, tokens in proj.items() if tokens < self.burst]
        if len(keep) > TRACK_MAX:
            keep.sort(key=lambda k: proj[k])
            keep = keep[: TRACK_MAX // 2]
        self.buckets = {k: self.buckets[k] for k in keep}


CSP = ("default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' blob: data:; "
       "font-src 'self'; connect-src 'self'; media-src 'self' blob:; object-src 'none'; frame-src 'none'; base-uri 'none'; "
       "form-action 'none'; frame-ancestors 'none'")


def make_handler(store: SyncStore, pairing: Pairing, web_dir: Path = WEB_DIR, log=None,
                 limiter: RateLimiter | None = None):
    web_root = Path(web_dir).resolve()
    limiter = limiter or RateLimiter()

    class Handler(BaseHTTPRequestHandler):
        server_version = "OdysseyNotesSync/" + APP_VERSION
        protocol_version = "HTTP/1.1"
        disable_nagle_algorithm = True  # 머리·본문을 따로 쓰면 Nagle + 지연 ACK 로 요청마다 루프백 21~42ms 를 기다렸다(결함 찾기 2026-11-19)

        def log_message(self, fmt, *args):  # noqa: N802
            if log:
                log(fmt % args)

        def _head(self, code: int, length: int, ctype: str, extra: dict | None = None):
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(length))
            # 본문을 안 읽고 답하면(401·429·오류) 남은 본문이 다음 요청으로 읽히지 않게 연결을 닫는다
            if self.command in ("PUT", "POST") and not self._body_done and (self.headers.get("Content-Length") or "0") != "0":
                self.send_header("Connection", "close")
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("X-Frame-Options", "DENY")
            if ctype.startswith("text/html"):
                self.send_header("Content-Security-Policy", CSP)
            for k, v in (extra or {}).items():
                self.send_header(k, v)
            self.end_headers()

        def _send(self, code: int, body: bytes, ctype: str, extra: dict | None = None):
            self._head(code, len(body), ctype, extra)
            if self.command != "HEAD":
                self.wfile.write(body)

        def _send_blob(self, fh, size: int, extra: dict):
            """파일을 STREAM_PIECE 씩 흘려 보낸다. Range: bytes=a-b / a- / -n 한 구간이면 206"""
            start, end, code = 0, size - 1, 200
            m = re.fullmatch(r"bytes=(\d*)-(\d*)", (self.headers.get("Range") or "").strip())
            if m and (m[1] or m[2]):
                if m[1]:
                    start, end = int(m[1]), min(int(m[2]) if m[2] else size - 1, size - 1)
                else:
                    start = max(0, size - int(m[2]))
                if start >= size or start > end:
                    return self._send(416, b"", "application/octet-stream", {"Content-Range": f"bytes */{size}"})
                code = 206
                extra = {**extra, "Content-Range": f"bytes {start}-{end}/{size}"}
            n = end - start + 1 if size else 0
            self._head(code, n, "application/octet-stream", {**extra, "Accept-Ranges": "bytes"})
            if self.command == "HEAD":
                return
            fh.seek(start)
            while n:
                b = fh.read(min(STREAM_PIECE, n))
                if not b:
                    self.close_connection = True  # 파일이 줄어듦 — 약속한 길이를 못 채웠으니 연결을 끊는다
                    return
                self.wfile.write(b)
                n -= len(b)

        def _json(self, code: int, obj, extra: dict | None = None):
            self._send(code, json.dumps(obj, ensure_ascii=False).encode("utf-8"), "application/json; charset=utf-8", extra)

        def _err(self, code: int, msg: str):
            self._json(code, {"error": msg})

        def _length(self) -> int:
            n = int(self.headers.get("Content-Length") or 0)
            if n < 0:  # rfile.read(음수) 는 연결이 끝날 때까지 읽는다 — 상한 검사를 지나 메모리가 끝없이 는다
                raise ValueError("Content-Length 가 올바르지 않습니다")
            return n

        def _body(self, limit: int = MAX_BODY) -> bytes:
            n = self._length()
            if n > limit:
                raise ValueError("파일이 너무 큽니다")
            data = self.rfile.read(n) if n else b""
            self._body_done = True
            return data

        def _big(self) -> bool:
            """능력 표시: 큰 파일(조각 형식)을 아는 앱만 X-Big: 1 을 보낸다"""
            return self.headers.get("X-Big") == "1"

        def _ip(self) -> str:
            # 같은 PC 의 대리 서버(tailscale serve 등) 뒤에서는 모든 요청이 127.0.0.1 로 보인다 — 넘겨받은 주소가 있으면 바깥 기기로 본다(등록 코드 발급·잠금·속도 제한)
            ip = self.client_address[0]
            via = (self.headers.get("X-Forwarded-For") or "").split(",")[0].strip()
            return via if via and ip in LOOPBACK else ip

        def _loopback_page(self) -> bool:
            """Host 가 루프백 이름이고 Origin 이 있으면 그것도 루프백 출처일 때만 참 — 접속 주소가 루프백이어도 DNS 되묶기 페이지는 다른 이름을 단다.
            Host 가 없는 요청은 거절한다(브라우저는 항상 보낸다). 우리 도구(agent_sync.mjs 의 fetch·서버 창 명령)는 Host 를 보내고 Origin 은 없다"""
            if not LOOPBACK_HOST_RE.fullmatch(self.headers.get("Host") or ""):
                return False
            origin = self.headers.get("Origin")
            return origin is None or LOOPBACK_ORIGIN_RE.fullmatch(origin) is not None

        def _limited(self) -> bool:
            wait = limiter.wait(self._ip())
            if not wait:
                return False
            self._json(429, {"error": "요청이 너무 많아요. 잠시 뒤에 다시 해 주세요."}, {"Retry-After": str(wait)})
            return True

        def _auth(self):
            dev = store.device_for_key(self.headers.get("X-Device-Key"))
            if not dev:
                self._err(401, "등록되지 않은 기기입니다. 기기 등록 코드를 넣어 주세요.")
                return None
            store.touch_device(dev[0])
            return dev

        def _query(self):
            self._body_done = False
            u = urllib.parse.urlsplit(self.path)
            return u.path, {k: v[0] for k, v in urllib.parse.parse_qs(u.query, keep_blank_values=True).items()}

        def _static(self, path: str):
            rel = urllib.parse.unquote(path).lstrip("/") or "index.html"
            full = (web_root / rel).resolve()
            if web_root not in full.parents and full != web_root:
                return self._err(404, "없음")
            if full.is_dir():
                full = full / "index.html"
            if not full.is_file():
                return self._err(404, "없음")
            ctype = mimetypes.guess_type(full.name)[0] or "application/octet-stream"
            if full.suffix in (".js", ".mjs"):
                ctype = "text/javascript"
            if ctype.startswith("text/") or ctype == "application/json":
                ctype += "; charset=utf-8"
            self._send(200, full.read_bytes(), ctype)

        def do_HEAD(self):  # noqa: N802
            self.do_GET()

        def do_GET(self):  # noqa: N802
            path, q = self._query()
            if not path.startswith("/api/"):
                return self._static(path)
            if self._limited():
                return
            try:
                if path == "/api/info":
                    return self._json(200, {"app": "ErgoNote Sync", "version": APP_VERSION,
                                            "vault": bool(store.get_vault()), "big": True})
                dev = self._auth()
                if not dev:
                    return
                if path == "/api/whoami":
                    return self._json(200, {"device_id": dev[0], "name": dev[1]["name"]})
                if path == "/api/vault":
                    v = store.get_vault()
                    return self._json(200, v) if v else self._err(404, "아직 볼트 암호가 정해지지 않았어요")
                if path == "/api/changes":
                    return self._json(200, store.changes(int(q.get("since") or 0), self._big()))
                if path == "/api/entry":
                    e = store.entry(q.get("id", ""))
                    return self._json(200, {"entry": e}) if e else self._err(404, "파일이 없습니다")
                if path == "/api/file":
                    ver = int(q["version"]) if q.get("version") else None
                    fh, size, e = store.open_blob(q.get("id", ""), ver)
                    with fh:
                        extra = {"X-Version": str(e["version"]), "X-Hmac": e.get("hmac") or ""}
                        if size > BIG_MIN and not self._big():  # 옛 앱은 큰 암호문을 풀지 못한다 — 통째로 보내지 않고 빈 본문(풀기 실패 → 건너뜀)
                            return self._send(200, b"", "application/octet-stream", extra)
                        return self._send_blob(fh, size, extra)
                if path == "/api/history":
                    return self._json(200, {"versions": store.history(q.get("id", ""), self._big())})
                if path == "/api/deleted":
                    return self._json(200, {"files": store.deleted_files()})
                if path == "/api/devices":
                    return self._json(200, {"devices": store.list_devices(), "me": dev[0]})
                return self._err(404, "없는 주소입니다")
            except FileNotFoundError:
                return self._err(404, "파일이 없습니다")
            except ValueError as ex:
                return self._err(400, str(ex))

        def do_POST(self):  # noqa: N802
            path, q = self._query()
            if self._limited():
                return
            try:
                if path == "/api/pair-code":
                    if self._ip() not in LOOPBACK:
                        return self._err(403, "새 코드는 서버 PC 에서만 받을 수 있어요")
                    if not self._loopback_page():
                        return self._err(403, "새 코드는 서버 PC 의 127.0.0.1 주소로 연 화면에서만 받을 수 있어요")
                    return self._json(200, {"code": pairing.new_code()})
                if path == "/api/pair":
                    body = json.loads(self._body(MAX_PAIR_BODY) or b"{}")  # 인증 전이라 작은 상한
                    if pairing.ip_locked(self._ip()):
                        return self._err(429, "여러 번 틀려서 잠시 막았어요. 15분 뒤에 다시 해 주세요.")
                    if not pairing.check(body.get("code", ""), self._ip()):
                        return self._err(403, "코드가 맞지 않거나 시간이 지났어요. 서버 창의 새 코드를 넣어 주세요.")
                    dev_id, key = store.add_device(body.get("name", ""))
                    if log:
                        log(f"기기 등록: {store.devices[dev_id]['name']} ({dev_id})")
                    return self._json(200, {"device_id": dev_id, "device_key": key,
                                            "name": store.devices[dev_id]["name"]})
                if path in ("/api/upload", "/api/upload/finish"):
                    dev = self._auth()
                    if not dev:
                        return
                    if path == "/api/upload":
                        res = store.upload_start(q.get("id", ""), int(self.headers.get("X-Size") or 0), self.headers.get("X-Meta", ""),
                                                 self.headers.get("X-Hmac", ""), int(q.get("base") or 0), dev[0])
                    else:
                        res = store.upload_finish(q.get("upload", ""), dev[0])
                    return self._json(409 if res["status"] == "conflict" else 200, res)
                if path == "/api/vault":
                    if not self._auth():
                        return
                    body = json.loads(self._body() or b"{}")
                    if not store.init_vault(body.get("salt"), body.get("check"), body.get("kdf") or {}):
                        return self._err(409, "이미 볼트 암호가 정해져 있어요")
                    return self._json(200, store.get_vault())
                return self._err(404, "없는 주소입니다")
            except (ValueError, json.JSONDecodeError) as ex:
                return self._err(400, str(ex))
            except FileNotFoundError:
                return self._err(404, "올리기가 없어요(끊겼거나 오래돼 정리됨). 처음부터 다시 올려 주세요.")
            except DiskFull as ex:
                return self._err(507, str(ex))

        def do_PUT(self):  # noqa: N802
            path, q = self._query()
            if self._limited():
                return
            dev = self._auth()
            if not dev:
                return
            try:
                if path == "/api/upload":
                    n = self._length()
                    if n > MAX_BODY:
                        raise ValueError("조각이 너무 큽니다")
                    have = store.upload_append(q.get("upload", ""), dev[0], int(q.get("offset") or 0), self.rfile.read, n)
                    self._body_done = True
                    return self._json(200, {"offset": have})
                if path != "/api/file":
                    return self._err(404, "없는 주소입니다")
                res = store.put(q.get("id", ""), self._body(), self.headers.get("X-Meta", ""),
                                self.headers.get("X-Hmac", ""), int(q.get("base") or 0), dev[1]["name"])
                return self._json(409 if res["status"] == "conflict" else 200, res)
            except UploadOffset as ex:
                return self._json(409, {"error": str(ex), "offset": ex.have})
            except FileNotFoundError:
                return self._err(404, "올리기가 없어요(끊겼거나 오래돼 정리됨). 처음부터 다시 올려 주세요.")
            except DiskFull as ex:
                return self._err(507, str(ex))
            except ValueError as ex:
                return self._err(400, str(ex))

        def do_DELETE(self):  # noqa: N802
            path, q = self._query()
            if self._limited():
                return
            dev = self._auth()
            if not dev:
                return
            try:
                if path == "/api/file":
                    res = store.delete(q.get("id", ""), int(q.get("base") or 0), dev[1]["name"], self.headers.get("X-Meta"))
                    return self._json(409 if res["status"] == "conflict" else 200, res)
                if path == "/api/upload":
                    store.upload_abort(q.get("upload", ""), dev[0])
                    return self._json(200, {"aborted": True})
                if path == "/api/devices":
                    ok = store.revoke(q.get("id", ""))
                    return self._json(200 if ok else 404, {"revoked": ok})
                return self._err(404, "없는 주소입니다")
            except FileNotFoundError:
                return self._err(404, "올리기가 없어요")
            except ValueError as ex:
                return self._err(400, str(ex))

    return Handler


def config_line(path: Path | None) -> str:
    """시작 줄 — 어느 설정 파일을 읽었는지(또는 못 찾아 기본값인지). Rust 판과 같은 글"""
    if path and Path(path).exists():
        return f"설정 파일: {Path(path).resolve()}"
    return f"설정 파일: 없음 — 기본값으로 시작해요({path} 를 찾지 못했어요)"


def load_config(path: Path | None) -> dict:
    cfg = {"data_path": str(Path.home() / "OdysseyNotesSync" / "data"), "host": "127.0.0.1",
           "port": DEFAULT_PORT, "cert_file": "", "key_file": "", "history_days": 365}
    if path and Path(path).exists():
        cfg.update(json.loads(Path(path).read_text("utf-8")))
    return cfg


def build_server(cfg: dict, announce=print, log=None):
    host = cfg["host"]
    tls = bool(cfg.get("cert_file"))
    if not tls and host not in LOOPBACK:  # http 는 이 PC 안에서만(브라우저도 다른 주소의 http 에서는 WebCrypto 를 막는다)
        raise SystemExit("이 PC 밖에서 접속하려면 HTTPS 인증서가 필요해요(README 'HTTPS' 절). "
                         "cert_file·key_file 을 설정해 주세요.")
    # 포트를 먼저 잡는다 — 이미 쓰이는 포트면 자료 폴더를 건드리기(만들기·정리·잠금) 전에 실패한다
    httpd = SyncHTTPServer((host, int(cfg["port"])), BaseHTTPRequestHandler)
    try:
        store = SyncStore(Path(cfg["data_path"]).expanduser(), cfg.get("history_days", 365), lock_dir=True)
    except StoreLocked as ex:
        httpd.server_close()
        raise SystemExit(f"이 저장 폴더({Path(str(ex)).parent})는 다른 서버가 쓰고 있어요 — 그 서버를 먼저 멈춰 주세요.") from None
    except BaseException:
        httpd.server_close()
        raise
    pairing = Pairing(announce)
    httpd.RequestHandlerClass = make_handler(store, pairing, log=log)
    httpd.daemon_threads = True
    if tls:
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.minimum_version = ssl.TLSVersion.TLSv1_2
        ctx.load_cert_chain(cfg["cert_file"], cfg.get("key_file") or None)
        httpd.socket = ctx.wrap_socket(httpd.socket, server_side=True)
    return httpd, store, pairing


def console_loop(store: SyncStore, pairing: Pairing) -> None:
    """서버 창 명령: 코드 · 기기 · 해제 <기기ID> · 정리"""
    for line in sys.stdin:
        cmd, _, arg = line.strip().partition(" ")
        if cmd in ("코드", "code"):
            pairing.new_code()
        elif cmd in ("기기", "devices"):
            for d in store.list_devices():
                print(f"  {d['id']}  {d['name']}  등록 {d['created']}  마지막 {d['last_seen'] or '-'}", flush=True)
        elif cmd in ("해제", "revoke"):
            print("해제했어요." if store.revoke(arg.strip()) else "그런 기기가 없어요.", flush=True)
        elif cmd in ("정리", "prune"):
            print(f"오래된 판 {store.prune()}개를 지웠어요.", flush=True)
        elif cmd:
            print("명령: 코드 · 기기 · 해제 <기기ID> · 정리", flush=True)


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="ErgoNote 동기화 서버")
    ap.add_argument("--config", default=str(DEFAULT_CONFIG), help="설정 파일(json)")
    ap.add_argument("--data", help="서버 저장 폴더(설정 파일보다 우선)")
    ap.add_argument("--host")
    ap.add_argument("--port", type=int)
    ap.add_argument("--list-devices", action="store_true", help="등록된 기기 목록")
    ap.add_argument("--revoke", metavar="기기ID", help="기기 등록 해제")
    a = ap.parse_args(argv)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    cfg = load_config(Path(a.config))
    if a.data:
        cfg["data_path"] = a.data
    if a.host:
        cfg["host"] = a.host
    if a.port:
        cfg["port"] = a.port
    if a.list_devices or a.revoke:
        data = Path(cfg["data_path"]).expanduser()
        if a.revoke:
            # 서버가 도는 중에는 하지 않는다 — 도는 서버는 메모리의 기기표로 그 키를 계속 받고 1분 안에 devices.json 을 되살린다
            try:
                store = SyncStore(data, cfg.get("history_days", 365), lock_dir=True, maintain=False)
            except StoreLocked:
                print("서버가 도는 중이라 못 해요 — 앱에서 해제하거나 서버를 멈추고 하세요.", file=sys.stderr)
                return 1
            try:
                print("해제했어요." if store.revoke(a.revoke) else "그런 기기가 없어요.")
            finally:
                store.close()
        else:  # 읽기만: 잠금도 정리도 폴더 만들기도 하지 않는다(서버가 도는 중에도 된다)
            store = SyncStore(data, cfg.get("history_days", 365), maintain=False, create=False)
        for d in store.list_devices():
            print(f"{d['id']}  {d['name']}  등록 {d['created']}  마지막 {d['last_seen'] or '-'}")
        return 0
    httpd, store, pairing = build_server(cfg, log=lambda m: print(m, flush=True))
    scheme = "https" if cfg.get("cert_file") else "http"
    shown = "127.0.0.1" if cfg["host"] in ("0.0.0.0", "", "::") else cfg["host"]
    print(f"ErgoNote 동기화 서버 {APP_VERSION}", flush=True)
    print(config_line(Path(a.config)), flush=True)
    print(f"저장 폴더(암호문만): {store.root}", flush=True)
    print(f"앱 주소: {scheme}://{shown}:{cfg['port']}/", flush=True)
    pairing.new_code()
    print("서버 창 명령: 코드 · 기기 · 해제 <기기ID> · 정리 — 끝내려면 Ctrl+C", flush=True)
    if sys.stdin and sys.stdin.isatty():
        threading.Thread(target=console_loop, args=(store, pairing), daemon=True).start()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print("서버를 닫았어요.")
    finally:
        httpd.server_close()
        store.close()
    return 0


if __name__ == "__main__":
    sys.exit(main())
