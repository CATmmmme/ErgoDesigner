"""동기화 서버 재기(R0625) — 파이썬 서버와 Rust 서버를 같은 조건으로 잰다. 둘 다 임시 폴더·빈 포트라 운영 서버(8790)와 자료를 건드리지 않는다.

  python3 scripts/bench_sync_server.py <Rust 서버 실행 파일> [--files 1000] [--threads 8]

재는 것: 실행 파일 크기 · 시작 시간(실행 → /api/info 첫 응답, 10회 중앙값) · 놀 때 메모리(VmRSS) ·
작은 파일(1KiB 암호문 흉내) N 개 올리기/목록/내려받기(연결 하나 순서대로, 연결 여럿 동시에) · 끝난 뒤 메모리(VmRSS·VmHWM).
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import http.client
import json
import os
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
META = base64.b64encode(b"\x01" + b"x" * 40).decode()


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def proc_kib(pid: int, field: str) -> int:
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith(field + ":"):
            return int(line.split()[1])
    return -1


class Srv:
    def __init__(self, kind: str, binary: str | None):
        self.kind, self.binary = kind, binary
        self.tmp = Path(tempfile.mkdtemp(prefix=f"odyssey-bench-{kind}-"))
        self.port = free_port()
        cfg = {"data_path": str(self.tmp / "data"), "host": "127.0.0.1", "port": self.port}
        (self.tmp / "c.json").write_text(json.dumps(cfg), "utf-8")
        self.proc = None

    def cmd(self):
        if self.kind == "rust":
            return [self.binary, "--config", str(self.tmp / "c.json"), "--web", str(ROOT / "web")]
        # 요청 속도 제한(주소별 초당 50개)이 재는 값을 가리지 않게 풀고 띄운다(Rust 쪽은 ERGO_TEST_RATE)
        code = "import sync_server as S; S.RateLimiter.__init__.__defaults__ = (1e9, 1e9, S.time.monotonic); S.main(['--config', %r])" % str(self.tmp / "c.json")
        return [sys.executable, "-c", code]

    def start(self) -> float:
        t0 = time.perf_counter()
        self.proc = subprocess.Popen(self.cmd(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL, cwd=str(ROOT),
                                     env={**os.environ, "ERGO_TEST_RATE": "1000000000,1000000000"})
        while True:
            try:
                socket.create_connection(("127.0.0.1", self.port), timeout=1).close()
                break
            except OSError:
                time.sleep(0.002)
                if self.proc.poll() is not None:
                    raise RuntimeError("서버가 바로 끝남")
        c = http.client.HTTPConnection("127.0.0.1", self.port)
        c.request("GET", "/api/info")
        c.getresponse().read()
        return time.perf_counter() - t0

    def stop(self):
        if self.proc:
            self.proc.terminate()
            self.proc.wait(10)
            self.proc = None


def pair(port: int) -> str:
    c = http.client.HTTPConnection("127.0.0.1", port)
    c.request("POST", "/api/pair-code")
    code = json.loads(c.getresponse().read())["code"]
    c.request("POST", "/api/pair", json.dumps({"code": code, "name": "재기"}).encode(), {"Content-Type": "application/json"})
    return json.loads(c.getresponse().read())["device_key"]


def fid(i: int) -> str:
    return hashlib.sha256(str(i).encode()).hexdigest()


def put_range(port, key, ids, body):
    c = http.client.HTTPConnection("127.0.0.1", port)
    for i in ids:
        c.request("PUT", f"/api/file?id={fid(i)}&base=0", body, {"X-Device-Key": key, "X-Meta": META, "X-Hmac": fid(i + 10**6)})
        r = c.getresponse()
        r.read()
        assert r.status == 200, r.status


def get_range(port, key, ids):
    c = http.client.HTTPConnection("127.0.0.1", port)
    n = 0
    for i in ids:
        c.request("GET", f"/api/file?id={fid(i)}", headers={"X-Device-Key": key})
        r = c.getresponse()
        n += len(r.read())
        assert r.status == 200, r.status
    return n


def parallel(fn, n, threads):
    chunks = [range(k, n, threads) for k in range(threads)]
    ts = [threading.Thread(target=fn, args=(ch,)) for ch in chunks]
    t0 = time.perf_counter()
    for t in ts:
        t.start()
    for t in ts:
        t.join()
    return time.perf_counter() - t0


def bench(kind, binary, files, threads):
    out = {}
    if kind == "rust":
        out["실행 파일 크기(KiB)"] = round(Path(binary).stat().st_size / 1024)
    else:
        out["실행 파일 크기(KiB)"] = round((ROOT / "sync_server.py").stat().st_size / 1024)  # 파이썬 본체는 따로 필요
    starts = []
    for _ in range(10):
        s = Srv(kind, binary)
        starts.append(s.start())
        s.stop()
        shutil.rmtree(s.tmp, ignore_errors=True)
    out["시작 시간 중앙값(ms)"] = round(statistics.median(starts) * 1000, 1)
    s = Srv(kind, binary)
    s.start()
    time.sleep(1.0)
    out["놀 때 메모리 VmRSS(MiB)"] = round(proc_kib(s.proc.pid, "VmRSS") / 1024, 1)
    key = pair(s.port)
    body = os.urandom(1024)
    ids = range(files)
    t0 = time.perf_counter()
    put_range(s.port, key, ids, body)
    out[f"올리기 {files}개 · 연결 1개(초)"] = round(time.perf_counter() - t0, 2)
    c = http.client.HTTPConnection("127.0.0.1", s.port)
    t0 = time.perf_counter()
    for _ in range(20):
        c.request("GET", "/api/changes?since=0", headers={"X-Device-Key": key, "X-Big": "1"})
        r = c.getresponse()
        data = r.read()
    out[f"목록({files}개) 20회(초)"] = round(time.perf_counter() - t0, 2)
    assert len(json.loads(data)["entries"]) == files
    t0 = time.perf_counter()
    get_range(s.port, key, ids)
    out[f"내려받기 {files}개 · 연결 1개(초)"] = round(time.perf_counter() - t0, 2)
    out[f"올리기 {files}개 · 연결 {threads}개 동시(초)"] = round(parallel(lambda ch: put_range(s.port, key, [i + 10**5 for i in ch], body), files, threads), 2)
    out[f"내려받기 {files}개 · 연결 {threads}개 동시(초)"] = round(parallel(lambda ch: get_range(s.port, key, ch), files, threads), 2)
    out["끝난 뒤 메모리 VmRSS(MiB)"] = round(proc_kib(s.proc.pid, "VmRSS") / 1024, 1)
    out["최대 메모리 VmHWM(MiB)"] = round(proc_kib(s.proc.pid, "VmHWM") / 1024, 1)
    out["스레드 수"] = proc_kib(s.proc.pid, "Threads")
    s.stop()
    shutil.rmtree(s.tmp, ignore_errors=True)
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("binary")
    ap.add_argument("--files", type=int, default=1000)
    ap.add_argument("--threads", type=int, default=8)
    a = ap.parse_args()
    res = {k: bench(k, a.binary, a.files, a.threads) for k in ("python", "rust")}
    keys = list(res["python"])
    w = max(len(k) for k in keys)
    print(f"{'':{w}}  {'python':>10}  {'rust':>10}")
    for k in keys:
        print(f"{k:{w}}  {res['python'][k]:>10}  {res['rust'][k]:>10}")


if __name__ == "__main__":
    main()
