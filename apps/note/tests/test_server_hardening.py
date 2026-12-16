"""동기화 서버 단단히 하기 시험(R0625 서버 지적 3~7) — 서버를 자식 프로세스로 띄워 파이썬 판·Rust 판에 같은 시험을 돌린다.

- 3: 서버가 도는 중에는 `--revoke` 가 실패한다(메모리 기기표가 해제를 되살리지 못하게)
- 4: 자료 폴더 잠금(`server.lock`) — 두 판 사이에서도 서로 막는다, 포트가 쓰이는 중이면 저장소를 건드리기 전에 실패, `--list-devices` 는 읽기만
- 5: 설정 host 가 localhost 면 IPv4(127.0.0.1) 에 묶인다(Rust 판만 어긋났음 — 이 PC 의 resolver 는 IPv4 만 줘서 bwrap 으로 /etc/hosts 를 바꿔 본다)
- 6: 포트 범위 밖이면 시작 실패(Rust 판은 `as u16` 으로 접었음)
- 7: `--config` 없을 때 설정 파일을 실행 파일 옆에서 먼저 찾고, 어느 파일을 읽었는지 시작 줄에 찍는다

Rust 판이 필요한 시험은 `ERGO_SERVER_BIN`(release 실행 파일)이 있을 때만 돈다. 파이썬 판은 늘 돈다.
"""
from __future__ import annotations

import itertools
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))

from tests.server_backend import BIN, free_port  # noqa: E402

PY = [sys.executable, str(ROOT / "sync_server.py")]
SERVERS = [("py", PY)] + ([("rs", [BIN])] if BIN else [])
FID = "a" * 64
H1 = "1" * 64
META = "AQ=="


KILL = getattr(signal, "SIGKILL", signal.SIGTERM)


class Proc:
    """서버(또는 한 번 돌고 끝나는 명령)를 자식으로 띄운다. 출력은 파일로"""

    def __init__(self, cmd, tmp: Path, tag: str, *, data=None, host="127.0.0.1", port=None, extra=(), env=None, prefix=(), cwd=None, config=True, cfg_extra=None):
        self.tmp = tmp
        self.port = port if port is not None else free_port()
        self.data = Path(data) if data is not None else tmp / f"data-{tag}"
        self.cfg = tmp / f"{tag}.json"
        args = []
        if config:
            c = {"data_path": str(self.data), "host": host, "port": self.port, "web_dir": str(ROOT / "web")}
            c.update(cfg_extra or {})
            self.cfg.write_text(json.dumps(c), "utf-8")
            args = ["--config", str(self.cfg)]
        self.log = tmp / f"{tag}.log"
        self._fh = open(self.log, "wb")
        e = {**os.environ, "PYTHONIOENCODING": "utf-8", "PYTHONUNBUFFERED": "1", **(env or {})}
        self.proc = subprocess.Popen([*prefix, *cmd, *args, *extra], stdout=self._fh, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, env=e, cwd=str(cwd or ROOT), start_new_session=True)

    def up(self, timeout=15.0, line=None) -> bool:
        """포트가 열리면 True, 그 전에 프로세스가 끝나면 False. line 을 주면 그 글자가 출력에 나올 때까지 더 기다린다 —
        파이썬 판은 포트를 연 뒤에 시작 줄을 찍어서, 바쁜 PC 에서는 포트만 보고 바로 끄면 시작 줄이 없다"""
        end = time.time() + timeout
        while time.time() < end:
            if self.proc.poll() is not None:
                return False
            try:
                socket.create_connection(("127.0.0.1", self.port), timeout=1).close()
                break
            except OSError:
                time.sleep(0.05)
        else:
            return False
        while line and line not in self.text() and time.time() < end and self.proc.poll() is None:
            time.sleep(0.05)
        return True

    def wait(self, timeout=15.0):
        """끝나기를 기다려 종료 코드를 돌려준다(안 끝나면 None 이고 프로세스를 죽인다)"""
        try:
            return self.proc.wait(timeout)
        except subprocess.TimeoutExpired:
            self.kill()
            return None

    def text(self) -> str:
        return self.log.read_text("utf-8", "replace")

    def _signal(self, sig):
        """프로세스 묶음째 보낸다 — bwrap 같은 앞붙이만 끝나고 안쪽 서버가 남는 일을 막는다"""
        try:
            if hasattr(os, "killpg"):
                os.killpg(self.proc.pid, sig)
            elif self.proc.poll() is None:  # 윈도: 묶음 신호가 없어 그 프로세스만
                self.proc.kill()
        except ProcessLookupError:
            pass

    def kill(self):
        self._signal(KILL)
        self.proc.wait()
        self._fh.close()

    def stop(self):
        if self.proc.poll() is None:
            self._signal(signal.SIGTERM)
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                pass
        self._signal(KILL)
        self.proc.wait()
        self._fh.close()


def http(port, method, path, body=None, headers=None):
    import http.client
    c = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    try:
        c.request(method, path, body=body, headers=headers or {})
        r = c.getresponse()
        return r.status, r.read()
    finally:
        c.close()


def register(port, name="기기"):
    """(기기 id, 기기 키) — 서버 PC 의 루프백 주소로 코드를 받아 등록"""
    st, body = http(port, "POST", "/api/pair-code")
    assert st == 200, (st, body)
    code = json.loads(body)["code"]
    st, body = http(port, "POST", "/api/pair", json.dumps({"code": code, "name": name}).encode(), {"Content-Type": "application/json"})
    assert st == 200, (st, body)
    j = json.loads(body)
    return j["device_id"], j["device_key"]


class Case(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-hard-"))
        self.procs: list[Proc] = []
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.addCleanup(self._stop_all)

    def _stop_all(self):
        for p in self.procs:
            p.stop()

    def launch(self, cmd, tag, **kw) -> Proc:
        p = Proc(cmd, self.tmp, tag, **kw)
        self.procs.append(p)
        return p

    def sub(self, label):
        d = self.tmp / label
        d.mkdir(exist_ok=True)
        return d


class RevokeWhileRunningTests(Case):
    """지적 3: 서버가 도는 중 --revoke 는 '해제했어요' 를 찍고도 도는 서버가 그 키를 계속 받고 devices.json 을 되살렸다"""

    def test_revoke_refused_while_server_runs(self):
        for label, cmd in SERVERS:
            with self.subTest(server=label):
                s = self.launch(cmd, f"{label}-srv", data=self.sub(label) / "data")
                self.assertTrue(s.up(), s.text())
                dev_id, key = register(s.port)
                before = (s.data / "devices.json").read_bytes()
                r = subprocess.run([*cmd, "--config", str(s.cfg), "--revoke", dev_id], capture_output=True, text=True, encoding="utf-8", timeout=30, cwd=str(ROOT), stdin=subprocess.DEVNULL)
                self.assertNotEqual(r.returncode, 0, (r.stdout, r.stderr))
                self.assertIn("서버가 도는 중", r.stdout + r.stderr)
                self.assertNotIn("해제했어요", r.stdout)
                self.assertEqual((s.data / "devices.json").read_bytes(), before, "실패한 해제가 기기표를 건드리지 않는다")
                self.assertEqual(http(s.port, "GET", "/api/whoami", None, {"X-Device-Key": key})[0], 200)
                # 읽기만 하는 --list-devices 는 서버가 도는 중에도 된다
                r = subprocess.run([*cmd, "--config", str(s.cfg), "--list-devices"], capture_output=True, text=True, encoding="utf-8", timeout=30, cwd=str(ROOT), stdin=subprocess.DEVNULL)
                self.assertEqual(r.returncode, 0, (r.stdout, r.stderr))
                self.assertIn(dev_id, r.stdout)
                # 서버를 멈춘 뒤에는 된다
                s.stop()
                r = subprocess.run([*cmd, "--config", str(s.cfg), "--revoke", dev_id], capture_output=True, text=True, encoding="utf-8", timeout=30, cwd=str(ROOT), stdin=subprocess.DEVNULL)
                self.assertEqual((r.returncode, r.stdout.strip().splitlines()[0]), (0, "해제했어요."), (r.stdout, r.stderr))
                self.assertNotIn(dev_id, json.loads((s.data / "devices.json").read_text("utf-8")))


class DataDirLockTests(Case):
    """지적 4: 자료 폴더를 두 프로세스가 같이 열면 각자의 메모리 seq·files 로 state.json 을 덮어 판이 사라졌다"""

    def test_second_server_on_same_data_refused(self):
        for (la, ca), (lb, cb) in itertools.product(SERVERS, SERVERS):
            with self.subTest(first=la, second=lb):
                d = self.sub(f"{la}-{lb}") / "data"
                a = self.launch(ca, f"{la}-{lb}-a", data=d)
                self.assertTrue(a.up(), a.text())
                b = self.launch(cb, f"{la}-{lb}-b", data=d)
                rc = b.wait()
                self.assertIsNotNone(rc, "두 번째 서버가 시작을 거절하지 않고 떠 있다:\n" + b.text())
                self.assertNotEqual(rc, 0, b.text())
                msg = b.text()
                self.assertIn("다른 서버", msg)
                self.assertEqual(len([ln for ln in msg.splitlines() if ln.strip()]), 1, "이유는 한 줄:\n" + msg)
                # 첫 서버는 그대로 일한다
                self.assertEqual(http(a.port, "GET", "/api/info")[0], 200)
                a.stop()

    def test_lock_dies_with_the_process(self):
        for (la, ca), (lb, cb) in itertools.product(SERVERS, SERVERS):
            with self.subTest(first=la, second=lb):
                d = self.sub(f"{la}-{lb}") / "data"
                a = self.launch(ca, f"{la}-{lb}-a", data=d)
                self.assertTrue(a.up(), a.text())
                a.kill()  # 강제로 죽어도 잠금은 남지 않는다
                b = self.launch(cb, f"{la}-{lb}-b", data=d)
                self.assertTrue(b.up(), b.text())
                b.stop()

    def test_busy_port_fails_before_touching_store(self):
        for label, cmd in SERVERS:
            with self.subTest(server=label):
                with socket.socket() as busy:
                    busy.bind(("127.0.0.1", 0))
                    busy.listen(1)
                    d = self.sub(label) / "data"
                    s = self.launch(cmd, f"{label}-busy", data=d, port=busy.getsockname()[1])
                    rc = s.wait()
                    self.assertIsNotNone(rc, s.text())
                    self.assertNotEqual(rc, 0, s.text())
                    self.assertFalse(d.exists(), "포트를 못 잡았는데 자료 폴더를 만들었다")

    def test_list_devices_reads_only(self):
        for label, cmd in SERVERS:
            with self.subTest(server=label):
                base = self.sub(label)
                # 폴더가 없으면 만들지 않는다
                gone = base / "none" / "data"
                p = self.launch(cmd, f"{label}-list0", data=gone, extra=["--list-devices"])
                self.assertEqual(p.wait(), 0, p.text())
                self.assertFalse(gone.exists(), "읽기만 하는 명령이 자료 폴더를 만들었다")
                # 보관 기간이 지난 판이 있어도 정리를 돌리지 않는다
                d = base / "old" / "data"
                (d / "blobs" / "aa" / FID).mkdir(parents=True)
                (d / "blobs" / "aa" / FID / "1.bin").write_bytes(b"old")
                (d / "blobs" / "aa" / FID / "2.bin").write_bytes(b"new")
                entry = {"version": 2, "deleted": False, "hmac": H1, "size": 3, "time": int(time.time() * 1000), "meta": META, "device": "x",
                         "history": [{"version": 1, "time": 1000, "size": 3, "deleted": False, "hmac": H1, "device": "x", "meta": META}]}
                (d / "state.json").write_text(json.dumps({"seq": 2, "files": {FID: entry}}), "utf-8")
                before = (d / "state.json").read_bytes()
                p = self.launch(cmd, f"{label}-list1", data=d, extra=["--list-devices"])
                self.assertEqual(p.wait(), 0, p.text())
                self.assertEqual((d / "state.json").read_bytes(), before, "읽기만 하는 명령이 state.json 을 고쳤다")
                self.assertTrue((d / "blobs" / "aa" / FID / "1.bin").exists(), "읽기만 하는 명령이 옛 판을 지웠다")


class PortRangeTests(Case):
    """지적 6: --port 70000 → 4464, 65536 → 0 으로 접히던 것(Rust). 파이썬은 bind 가 OverflowError 로 거절한다"""

    def test_out_of_range_port_refused(self):
        for label, cmd in SERVERS:
            # 18446744073709560381 = 2**64 + 8765 — i64 로 접으면 8765 가 되던 값
            for bad in ("70000", "65536", "-1", "99999999999", "18446744073709560381"):
                with self.subTest(server=label, port=bad, via="--port"):
                    d = self.sub(f"{label}-cli{bad}") / "data"
                    s = self.launch(cmd, f"{label}-p{bad}", data=d, extra=[f"--port={bad}"])
                    rc = s.wait(10)
                    self.assertIsNotNone(rc, "범위 밖 포트인데 서버가 떠 있다:\n" + s.text())
                    self.assertNotEqual(rc, 0, s.text())
                    self.assertFalse(d.exists(), "범위 밖 포트인데 자료 폴더를 만들었다")
            with self.subTest(server=label, via="config"):
                d = self.sub(f"{label}-cfg") / "data"
                s = self.launch(cmd, f"{label}-pc", data=d, port=70000)
                rc = s.wait(10)
                self.assertIsNotNone(rc, s.text())
                self.assertNotEqual(rc, 0, s.text())
                self.assertFalse(d.exists())


@unittest.skipUnless(BIN, "ERGO_SERVER_BIN 이 없어 건너뜀")
class DefaultConfigTests(Case):
    """지적 7: --config 가 없으면 Rust 판은 현재 폴더에서만 찾고 없으면 말없이 기본값으로 빈 저장소를 열었다"""

    def setup_dirs(self):
        exe_dir = self.sub("bin")
        exe = exe_dir / "ergo-note-server"
        shutil.copy2(BIN, exe)
        cwd = self.sub("cwd")
        home = self.sub("home")
        return exe_dir, exe, cwd, home

    def run_default(self, tag, exe, cwd, home, extra=()):
        s = self.launch([str(exe)], tag, config=False, cwd=cwd, env={"HOME": str(home)}, extra=extra)
        s.up()
        s.stop()
        return s

    def conf(self, where: Path, data: Path, port: int):
        (where / "sync_config.json").write_text(json.dumps({"data_path": str(data), "host": "127.0.0.1", "port": port, "web_dir": str(ROOT / "web")}), "utf-8")

    def test_exe_dir_config_found_first_and_named(self):
        exe_dir, exe, cwd, home = self.setup_dirs()
        port = free_port()
        self.conf(exe_dir, self.tmp / "data-exe", port)
        self.conf(cwd, self.tmp / "data-cwd", port)  # 현재 폴더에도 있지만 실행 파일 옆이 먼저
        s = self.launch([str(exe)], "exe", config=False, cwd=cwd, env={"HOME": str(home)}, port=port)
        self.assertTrue(s.up(line="설정 파일:"), s.text())
        s.stop()
        self.assertTrue((self.tmp / "data-exe").is_dir(), s.text())
        self.assertFalse((self.tmp / "data-cwd").exists())
        self.assertFalse((home / "OdysseyNotesSync").exists())
        line = next(ln for ln in s.text().splitlines() if ln.startswith("설정 파일:"))
        self.assertIn(str(exe_dir / "sync_config.json"), line)

    def test_cwd_config_still_found(self):
        exe_dir, exe, cwd, home = self.setup_dirs()
        port = free_port()
        self.conf(cwd, self.tmp / "data-cwd", port)
        s = self.launch([str(exe)], "cwd", config=False, cwd=cwd, env={"HOME": str(home)}, port=port)
        self.assertTrue(s.up(line="설정 파일:"), s.text())
        s.stop()
        self.assertTrue((self.tmp / "data-cwd").is_dir(), s.text())
        self.assertIn("설정 파일: " + str(cwd / "sync_config.json"), s.text())

    def test_no_config_says_so_in_start_line(self):
        exe_dir, exe, cwd, home = self.setup_dirs()
        port = free_port()
        s = self.launch([str(exe)], "none", config=False, cwd=cwd, env={"HOME": str(home)}, port=port, extra=["--port", str(port), "--web", str(ROOT / "web")])
        self.assertTrue(s.up(line="설정 파일:"), s.text())
        s.stop()
        line = next((ln for ln in s.text().splitlines() if ln.startswith("설정 파일:")), "")
        self.assertIn("없음", line, s.text())
        self.assertTrue((home / "OdysseyNotesSync" / "data").is_dir())


class ConfigLineTests(Case):
    """지적 7: 두 판의 시작 줄에 같은 꼴의 '설정 파일:' 줄이 있다"""

    def test_both_print_which_config(self):
        for label, cmd in SERVERS:
            with self.subTest(server=label):
                s = self.launch(cmd, f"{label}-line", data=self.sub(label) / "data")
                self.assertTrue(s.up(line="설정 파일:"), s.text())
                s.stop()
                lines = [ln for ln in s.text().splitlines() if ln.startswith("설정 파일:")]
                self.assertEqual(lines, ["설정 파일: " + str(s.cfg.resolve())], s.text())

    def test_missing_config_named_in_both(self):
        for label, cmd in SERVERS:
            with self.subTest(server=label):
                miss = self.tmp / f"{label}-nope.json"
                port = free_port()
                extra = ["--config", str(miss), "--data", str(self.sub(label) / "data"), "--port", str(port)]
                if label == "rs":
                    extra += ["--web", str(ROOT / "web")]
                s = self.launch(cmd, f"{label}-miss", config=False, extra=extra, port=port)
                self.assertTrue(s.up(line="설정 파일:"), s.text())
                s.stop()
                line = next((ln for ln in s.text().splitlines() if ln.startswith("설정 파일:")), "")
                self.assertIn("없음", line, s.text())
                self.assertIn(str(miss), line)


def _bwrap_hosts_ok(hosts: Path) -> bool:
    bw = shutil.which("bwrap")
    if not bw:
        return False
    try:
        r = subprocess.run([bw, "--bind", "/", "/", "--dev-bind", "/dev", "/dev", "--ro-bind", str(hosts), "/etc/hosts", "getent", "ahosts", "localhost"], capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return r.returncode == 0 and r.stdout.lstrip().startswith("::1")


class LocalhostIpv4Tests(Case):
    """지적 5: host "localhost" 가 getaddrinfo 순서 때문에 [::1] 에만 묶일 수 있었다(Rust). bwrap 으로 /etc/hosts 에 ::1 을 먼저 둔다"""

    def test_localhost_binds_ipv4(self):
        hosts = self.tmp / "hosts"
        hosts.write_text("::1 localhost\n127.0.0.1 localhost\n", "utf-8")
        if not _bwrap_hosts_ok(hosts):
            self.skipTest("bwrap 으로 /etc/hosts 를 바꿀 수 없어 건너뜀")
        prefix = ["bwrap", "--bind", "/", "/", "--dev-bind", "/dev", "/dev", "--ro-bind", str(hosts), "/etc/hosts"]
        for label, cmd in SERVERS:
            with self.subTest(server=label):
                s = self.launch(cmd, f"{label}-lh", host="localhost", prefix=prefix, data=self.sub(label) / "data")
                self.assertTrue(s.up(), "127.0.0.1 로 접속되지 않는다(IPv6 에만 묶였을 수 있음):\n" + s.text())
                s.stop()


if __name__ == "__main__":
    unittest.main()
