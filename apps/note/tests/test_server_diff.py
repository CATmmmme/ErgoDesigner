"""파이썬 서버 ↔ Rust 서버 차분 시험(R0625) — 같은 요청을 두 서버에 보내 응답(상태·머리글·본문 바이트)과 디스크 모양을 견준다.

`ERGO_SERVER_BIN`(server/ 에서 cargo build --release 한 ergo-note-server)이 없으면 건너뛴다.
파이썬 서버는 이 프로세스 안에서(시계 주입), Rust 서버는 자식 프로세스로(시계 파일) 띄우고 시계는 같은 값에서 같이 움직인다.

견주지 않는 것: `Date`·`Server` 머리글(시각·구현 이름), 서버가 무작위로 만드는 값(기기 열쇠·기기 id·등록 코드·올리기 번호 — 자리표시자로 바꿔 견줌),
devices.json 안의 열쇠 해시(무작위라 구조만 견줌).

모든 어긋남을 모아서 한꺼번에 보여 준다(첫 어긋남에서 멈추지 않는다).
"""
from __future__ import annotations

import base64
import json
import re
import shutil
import socket
import sys
import tempfile
import time
import unittest
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))

import sync_server as S  # noqa: E402
from tests.server_backend import BIN, BinBackend, PyBackend, big_cipher  # noqa: E402

FID, FID2, FID3 = "a" * 64, "b" * 64, "c" * 64
H1, H2, H3 = "1" * 64, "2" * 64, "3" * 64
META = base64.b64encode(b"\x01" + b"x" * 40).decode()
MIB = 1024 * 1024
T0 = 1_800_000_000.0
DAY = 86400.0
PIECE = 4 * MIB


class Clock:
    def __init__(self, t=T0):
        self.t = t

    def __call__(self):
        return self.t


def build(method, path, headers=None, body=None, version="HTTP/1.1", close=True):
    h = {"Host": "127.0.0.1"}
    if close:
        h["Connection"] = "close"
    h.update(headers or {})
    if body is not None and not any(k.lower() == "content-length" for k in h):
        h["Content-Length"] = str(len(body))
    head = f"{method} {path} {version}\r\n" + "".join(f"{k}: {v}\r\n" for k, v in h.items()) + "\r\n"
    return head.encode("utf-8") + (body or b"")


def exchange(addr, data: bytes, idle=0.4, limit=64 * MIB) -> bytes:
    """보내고, 서버가 닫거나 idle 초 조용할 때까지 받는다"""
    s = socket.create_connection(addr, timeout=10)
    try:
        try:
            s.sendall(data)
        except OSError:
            pass
        s.settimeout(idle)
        out = bytearray()
        while len(out) < limit:
            try:
                chunk = s.recv(1 << 20)
            except socket.timeout:
                break
            except OSError:
                break
            if not chunk:
                break
            out += chunk
        return bytes(out)
    finally:
        s.close()


DATE_SERVER = re.compile(rb"(?im)^(Date|Server): [^\r\n]*\r\n")
DATE_LEN = re.compile(rb"Content-Length: \d+")
JSON_ERR = re.compile(rb'\{"error": "[^\r\n]*"\}$')


@unittest.skipUnless(BIN, "ERGO_SERVER_BIN 이 없어 차분 시험을 건너뜀")
class DiffCase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-diff-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        (self.tmp / "py").mkdir()
        (self.tmp / "rs").mkdir()
        self.clock = Clock()
        self.py = PyBackend(self.tmp / "py", clock=self.clock, rate=(100000, 1000000), extra_cfg=self.cfg_extra("py"))
        self.addCleanup(self.py.close)
        self.rs = BinBackend(self.tmp / "rs", clock=Clock(), rate=(100000, 1000000), extra_cfg=self.cfg_extra("rs"))
        self.addCleanup(self.rs.close)
        self.names = {"py": {}, "rs": {}}  # 자리표시자 이름 -> 서버별 실제 값
        self.diffs = []
        self.count = 0

    def cfg_extra(self, which):
        """두 서버의 설정 파일에 더 넣을 키(`server_backend` 의 `extra_cfg=`) — 기본은 없음"""
        return None

    # --- 시계는 두 서버에 같이
    def set_time(self, t):
        self.py.clock.t = t
        self.rs.clock.t = t

    # --- 자리표시자
    def fmt(self, which, text):
        if isinstance(text, bytes):
            for k, v in self.names[which].items():
                text = text.replace(("{" + k + "}").encode(), v.encode())
            return text
        for k, v in self.names[which].items():
            text = text.replace("{" + k + "}", v)
        return text

    def norm(self, which, raw: bytes) -> bytes:
        raw = DATE_SERVER.sub(b"", raw)
        for k, v in self.names[which].items():
            raw = raw.replace(v.encode(), f"<{k}>".encode())
        return raw

    def addr(self, which):
        return (self.py if which == "py" else self.rs).server_address

    # --- 한 요청을 두 서버에
    def raw(self, label, data_for, *, idle=0.4, reg=None, show=False, loose=False):
        """data_for(which) -> 보낼 바이트. 응답을 정규화해 견준다. reg = {이름: json -> 값} 로 무작위 값을 자리표시자로 등록"""
        out = {}
        for which in ("py", "rs"):
            out[which] = exchange(self.addr(which), data_for(which), idle=idle)
        if reg:
            for which in ("py", "rs"):
                body = out[which].split(b"\r\n\r\n", 1)[-1]
                try:
                    j = json.loads(body)
                except ValueError:
                    continue
                for name, fn in reg.items():
                    try:
                        self.names[which][name] = fn(j)
                    except (KeyError, TypeError, IndexError):
                        pass
        a, b = self.norm("py", out["py"]), self.norm("rs", out["rs"])
        if loose:  # 파이썬 json 모듈의 오류 글(영어 설명·줄·칸)은 옮기지 않았다 — 상태·머리글 모양·나머지는 그대로 견준다
            a, b = (JSON_ERR.sub(b'{"error": "<MSG>"}', DATE_LEN.sub(b"Content-Length: N", x)) for x in (a, b))
        self.count += 1
        if show:
            print(label, a[:300])
        if a != b:
            i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
            self.diffs.append(f"[{label}] 길이 py={len(a)} rs={len(b)}, 처음 다른 자리 {i}:\n  py: {a[max(0, i - 80):i + 160]!r}\n  rs: {b[max(0, i - 80):i + 160]!r}")
        return out

    def step(self, label, method, path, body=None, headers=None, key="KEY1", **kw):
        def data_for(which):
            h = dict(headers or {})
            if key:
                h["X-Device-Key"] = "{" + key + "}"
            h = {k: self.fmt(which, v) for k, v in h.items()}
            b = self.fmt(which, body) if body is not None else None
            return build(method, self.fmt(which, path), h, b)
        return self.raw(f"{method} {path} {label}", data_for, **kw)

    def pair(self, name, tag="1"):
        """코드를 받아(루프백) 등록한다. 등록 응답까지 견준다"""
        self.raw(f"pair-code#{tag}", lambda w: build("POST", "/api/pair-code"), reg={"CODE": lambda j: j["code"]})
        body = json.dumps({"code": "{CODE}", "name": name}, ensure_ascii=False)
        self.raw(f"pair#{tag}", lambda w: build("POST", "/api/pair", {"Content-Type": "application/json"}, self.fmt(w, body).encode("utf-8")),
                 reg={f"KEY{tag}": lambda j: j["device_key"], f"DEV{tag}": lambda j: j["device_id"]})

    def check(self):
        print(f"\n차분 시험: 요청 {self.count}개를 두 서버에 보내 견줌, 어긋남 {len(self.diffs)}곳", file=sys.stderr)
        self.assertEqual(self.diffs, [], f"\n{len(self.diffs)} 곳이 어긋남(요청 {self.count}개 중):\n" + "\n".join(self.diffs))


class StaticAndInfoTests(DiffCase):
    def test_static_files_and_paths(self):
        web = ROOT / "web"
        files = sorted(p.relative_to(web).as_posix() for p in web.rglob("*") if p.is_file())
        self.assertGreater(len(files), 10)
        for rel in files:
            self.step("정적 파일", "GET", "/" + rel, key=None)
        for p in ["/", "/index.html", "/?a=1", "//", "/nope", "/js/", "/js", "/css", "/..", "/../sync_server.py", "/%2e%2e/sync_server.py",
                  "/js/../index.html", "/%2e%2e%2fsync_server.py", "/index.html%00", "/index.html/", "/INDEX.HTML", "/.git/config", "/js/sync.js?x=1#f",
                  "/%ED%95%9C", "/한", "/a%20b", "/js/%73ync.js", "/js//sync.js", "/./index.html", "/index.html;x", "/%"]:
            self.step("정적 경로", "GET", p, key=None)
        self.step("HEAD", "HEAD", "/", key=None)
        self.step("HEAD api", "HEAD", "/api/info", key=None)
        for m in ["POST", "PUT", "DELETE"]:
            self.step("정적에 " + m, m, "/index.html", body=b"x" if m != "DELETE" else None, key=None)
        self.step("info", "GET", "/api/info", key=None)
        self.step("info 쿼리", "GET", "/api/info?x=1", key=None)
        self.step("없는 api", "GET", "/api/nope", key=None)
        self.step("api 끝 슬래시", "GET", "/api/info/", key=None)
        self.step("agent", "GET", "/api/agent/status", key=None)
        self.step("agent post", "POST", "/api/agent/run", body=b"{}", key=None)
        self.check()


class FlowTests(DiffCase):
    def test_auth_pairing_files_and_errors(self):
        k = "KEY1"
        # 인증 전
        self.step("키 없음", "GET", "/api/whoami", key=None)
        self.step("틀린 키", "GET", "/api/whoami", headers={"X-Device-Key": "x" * 64}, key=None)
        self.step("짧은 키", "GET", "/api/changes", headers={"X-Device-Key": "x"}, key=None)
        self.step("빈 키", "GET", "/api/changes", headers={"X-Device-Key": ""}, key=None)
        self.step("한글 키", "GET", "/api/changes", headers={"X-Device-Key": "열쇠"}, key=None)
        # 등록
        self.step("틀린 코드(코드 없음)", "POST", "/api/pair", body=b'{"code":"123456","name":"x"}', key=None)
        self.step("pair 본문 비어", "POST", "/api/pair", body=b"", key=None)
        self.step("pair 깨진 json", "POST", "/api/pair", body=b"{", key=None, loose=True)
        self.step("pair json 아님", "POST", "/api/pair", body=b"[1]", key=None)
        self.step("pair 본문 4097", "POST", "/api/pair", body=b"x" * 4097, key=None)
        self.pair("내 폰 ✓", "1")
        self.pair("   ", "2")  # 이름이 공백뿐
        self.pair("가" * 100 + "\n\t나", "3")
        self.step("코드 재사용(1회용)", "POST", "/api/pair", body=json.dumps({"code": "{CODE}", "name": "x"}).encode(), key=None)
        self.step("whoami", "GET", "/api/whoami")
        self.step("devices", "GET", "/api/devices")
        # 볼트 머리
        self.step("볼트 없음", "GET", "/api/vault")
        self.step("info 볼트 전", "GET", "/api/info", key=None)
        self.step("볼트 깨진 json", "POST", "/api/vault", body=b"{", loose=True)
        self.step("볼트 필드 없음", "POST", "/api/vault", body=b"{}")
        self.step("볼트 kdf 이상", "POST", "/api/vault", body=json.dumps({"salt": "c2FsdA==", "check": META, "kdf": {"x": 1}}).encode())
        self.step("볼트 salt 이상", "POST", "/api/vault", body=json.dumps({"salt": "!!", "check": META, "kdf": {"name": "scrypt"}}).encode())
        self.step("볼트 salt 숫자", "POST", "/api/vault", body=json.dumps({"salt": 5, "check": META, "kdf": {"name": "scrypt"}}).encode())
        self.step("볼트 만들기", "POST", "/api/vault", body=json.dumps({"salt": "c2FsdA==", "check": META, "kdf": {"name": "scrypt", "N": 32768, "r": 8, "p": 1}}).encode())
        self.step("볼트 두 번째", "POST", "/api/vault", body=json.dumps({"salt": "c2FsdA==", "check": META, "kdf": {"name": "scrypt"}}).encode())
        self.step("볼트 읽기", "GET", "/api/vault")
        self.step("info 볼트 뒤", "GET", "/api/info", key=None)
        # 파일 올리기·내려받기
        self.set_time(T0 + 5)
        m = {"X-Meta": META, "X-Hmac": H1}
        self.step("put 새로", "PUT", f"/api/file?id={FID}&base=0", b"one", m)
        self.step("put same", "PUT", f"/api/file?id={FID}&base=0", b"one", m)
        self.set_time(T0 + 9)
        self.step("put conflict", "PUT", f"/api/file?id={FID}&base=0", b"two", {"X-Meta": META, "X-Hmac": H2})
        self.step("put ok", "PUT", f"/api/file?id={FID}&base=1", b"two", {"X-Meta": META, "X-Hmac": H2})
        self.step("put 다른 파일", "PUT", f"/api/file?id={FID2}&base=0", b"\x00\xff\x10binary", {"X-Meta": META, "X-Hmac": H3}, key="KEY2")
        for label, q, hd in [("id 없음", "", m), ("id 짧음", "?id=abc", m), ("id 대문자", "?id=" + "A" * 64, m), ("id 끝 개행", "?id=" + "a" * 64 + "%0A", m),
                             ("meta 없음", f"?id={FID3}", {"X-Hmac": H1}), ("meta 이상", f"?id={FID3}", {"X-Meta": "!!", "X-Hmac": H1}),
                             ("hmac 없음", f"?id={FID3}", {"X-Meta": META}), ("hmac 이상", f"?id={FID3}", {"X-Meta": META, "X-Hmac": "zz"}),
                             ("base 글자", f"?id={FID3}&base=abc", m), ("base 음수", f"?id={FID3}&base=-1", m), ("base 밑줄", f"?id={FID3}&base=1_0", m),
                             ("base 공백", f"?id={FID3}&base=%201%20", m), ("base 전각", f"?id={FID3}&base=%EF%BC%91", m), ("base 큰 수", f"?id={FID3}&base=99999999999999999999999", m),
                             ("base 소수", f"?id={FID3}&base=1.5", m), ("base 빈", f"?id={FID3}&base=", m), ("id 둘", f"?id={FID3}&id={FID2}&base=0", m)]:
            self.step("put " + label, "PUT", "/api/file" + q, b"x", hd)
        self.step("put 본문 없음", "PUT", f"/api/file?id={FID3}&base=0", b"", m)
        self.step("put 메타 4097", "PUT", f"/api/file?id={FID3}&base=0", b"x", {"X-Meta": "A" * 4096 + "AAAA", "X-Hmac": H1})
        self.step("put 메타 4096", "PUT", f"/api/file?id={FID3}&base=0", b"x", {"X-Meta": "A" * 4096, "X-Hmac": H1})
        self.step("put 없는 주소", "PUT", "/api/nope", b"x")
        self.step("put 키 없음", "PUT", f"/api/file?id={FID3}&base=0", b"x", {**m}, key=None)
        for label, q in [("file", f"?id={FID}"), ("file v1", f"?id={FID}&version=1"), ("file v2", f"?id={FID}&version=2"), ("file v99", f"?id={FID}&version=99"),
                         ("file 글자 v", f"?id={FID}&version=x"), ("file 없는 id", f"?id={FID3}"), ("file id 없음", ""), ("file 이상 id", "?id=zz"), ("file 빈 version", f"?id={FID}&version="),
                         ("file id2", f"?id={FID2}")]:
            self.step("get " + label, "GET", "/api/file" + q)
        self.step("get file 키 없음", "GET", f"/api/file?id={FID}", key=None)
        for label, q in [("entry", f"?id={FID}"), ("entry 없음", f"?id={FID3}"), ("entry id 없음", ""), ("entry 이상", "?id=zz")]:
            self.step("get " + label, "GET", "/api/entry" + q)
        for q in ["", "?since=0", "?since=1", "?since=2", "?since=3", "?since=abc", "?since=-1", "?since=1_0", "?since=%201", "?since=1.0", "?since=", "?since=1&since=2",
                  "?since=%EF%BC%91", "?since=99999999999999999999", "?since=+1", "?since=0x1", "?SINCE=1", "?since"]:
            self.step("changes" + q, "GET", "/api/changes" + q)
        self.step("changes 옛 앱(X-Big 없음)", "GET", "/api/changes?since=0")
        self.step("changes X-Big", "GET", "/api/changes?since=0", headers={"X-Big": "1"})
        for q in [f"?id={FID}", f"?id={FID2}", f"?id={FID3}", "", "?id=zz"]:
            self.step("history" + q, "GET", "/api/history" + q)
            self.step("history big" + q, "GET", "/api/history" + q, headers={"X-Big": "1"})
        self.step("deleted 빈", "GET", "/api/deleted")
        # 삭제
        self.set_time(T0 + 20)
        self.step("delete 옛 판", "DELETE", f"/api/file?id={FID}&base=1")
        self.step("delete", "DELETE", f"/api/file?id={FID}&base=3", headers={"X-Meta": META})
        self.step("delete 또", "DELETE", f"/api/file?id={FID}&base=3")
        self.step("delete 없는 파일", "DELETE", f"/api/file?id={FID3}&base=0")
        self.step("delete 이상 meta", "DELETE", f"/api/file?id={FID2}&base=4", headers={"X-Meta": "!!"})
        self.step("delete id 이상", "DELETE", "/api/file?id=zz&base=0")
        self.step("deleted 목록", "GET", "/api/deleted")
        self.step("file 지운 것", "GET", f"/api/file?id={FID}")
        self.step("file 지운 것 옛 판", "GET", f"/api/file?id={FID}&version=2")
        self.step("changes 지운 뒤", "GET", "/api/changes?since=0", headers={"X-Big": "1"})
        self.step("되살리기", "PUT", f"/api/file?id={FID}&base=0", b"back", {"X-Meta": META, "X-Hmac": H3})
        self.step("history 끝", "GET", f"/api/history?id={FID}", headers={"X-Big": "1"})
        # 기기
        self.step("whoami 2", "GET", "/api/whoami", key="KEY2")
        self.step("devices 끝", "GET", "/api/devices")
        self.step("해제 없는 id", "DELETE", "/api/devices?id=nope")
        self.step("해제 id 없음", "DELETE", "/api/devices")
        self.step("해제", "DELETE", "/api/devices?id={DEV3}")
        self.step("해제된 키", "GET", "/api/whoami", key="KEY3")
        self.step("devices 해제 뒤", "GET", "/api/devices")
        self.step("delete 없는 주소", "DELETE", "/api/nope")
        self.step("post 없는 주소", "POST", "/api/nope", body=b"{}")
        self.step("post 키 없음 upload", "POST", f"/api/upload?id={FID}", key=None)
        self.step("pair-code 에 GET", "GET", "/api/pair-code", key=None)
        self.step("whoami 에 POST", "POST", "/api/whoami", body=b"", key=None)
        self.check()

    def test_big_upload_range_and_old_app(self):
        data = big_cipher()
        n = len(data)
        self.pair("A", "1")
        self.pair("B", "2")
        self.set_time(T0 + 100)
        big = {"X-Big": "1"}
        st = {"X-Meta": META, "X-Hmac": H1, "X-Size": str(n)}
        self.step("start id 없음", "POST", "/api/upload", headers=st)
        self.step("start 크기 없음", "POST", f"/api/upload?id={FID}&base=0", headers={"X-Meta": META, "X-Hmac": H1})
        self.step("start 작은 크기", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Size": "1000"})
        self.step("start 크기 글자", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Size": "abc"})
        self.step("start 크기 형식 아님", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Size": str(1 + 3 * (8 * MIB + 28) + 10)})
        self.step("start 크기 너무 큼", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Size": str(101 * 1024 * MIB)})
        self.step("start 메타 이상", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Meta": "!!"})
        self.step("start hmac 이상", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Hmac": "zz"})
        self.step("start 키 없음", "POST", f"/api/upload?id={FID}&base=0", headers=st, key=None)
        self.step("start", "POST", f"/api/upload?id={FID}&base=0", headers=st, reg={"UP1": lambda j: j["upload"]})
        self.step("start 또(처음부터)", "POST", f"/api/upload?id={FID}&base=0", headers=st, reg={"UP1": lambda j: j["upload"]})
        self.step("finish 덜 올림", "POST", "/api/upload/finish?upload={UP1}")
        self.step("finish 번호 이상", "POST", "/api/upload/finish?upload=zz")
        self.step("finish 번호 없음", "POST", "/api/upload/finish")
        self.step("finish 남의 번호", "POST", "/api/upload/finish?upload={UP1}", key="KEY2")
        self.step("put 조각 남의 번호", "PUT", "/api/upload?upload={UP1}&offset=0", b"x", key="KEY2")
        self.step("put 조각 번호 이상", "PUT", "/api/upload?upload=zz&offset=0", b"x")
        self.step("put 조각 위치 틀림", "PUT", "/api/upload?upload={UP1}&offset=5", b"x")
        self.step("put 조각 위치 글자", "PUT", "/api/upload?upload={UP1}&offset=x", b"x")
        self.step("put 조각 빈", "PUT", "/api/upload?upload={UP1}&offset=0", b"")
        for at in range(0, n, PIECE):
            self.step(f"조각 {at}", "PUT", f"/api/upload?upload={{UP1}}&offset={at}", data[at:at + PIECE])
        self.step("조각 끝 넘김", "PUT", f"/api/upload?upload={{UP1}}&offset={n}", b"x")
        self.step("finish", "POST", "/api/upload/finish?upload={UP1}")
        self.step("finish 또", "POST", "/api/upload/finish?upload={UP1}")
        self.step("start same", "POST", f"/api/upload?id={FID}&base=0", headers=st)
        self.step("start conflict", "POST", f"/api/upload?id={FID}&base=0", headers={**st, "X-Hmac": H2})
        self.step("changes 옛 앱", "GET", "/api/changes?since=0")
        self.step("changes 새 앱", "GET", "/api/changes?since=0", headers=big)
        self.step("history 옛 앱", "GET", f"/api/history?id={FID}")
        self.step("history 새 앱", "GET", f"/api/history?id={FID}", headers=big)
        self.step("entry", "GET", f"/api/entry?id={FID}")
        self.step("file 옛 앱(빈 본문)", "GET", f"/api/file?id={FID}")
        self.step("file 새 앱", "GET", f"/api/file?id={FID}", headers=big)
        for rng in ["bytes=0-9", "bytes=0-", "bytes=5-5", "bytes=-10", f"bytes={n - 5}-", f"bytes={n - 5}-{n + 100}", f"bytes={n}-", f"bytes={n + 5}-", "bytes=10-5", "bytes=-0", "bytes=-",
                    "bytes=a-b", "bytes=0-1,5-6", "items=0-9", "bytes=0-9 ", " bytes=0-9", "bytes=0 - 9", "bytes=00-09", "BYTES=0-9", "bytes=", "bytes=-99999999999", "bytes=1-2-3",
                    f"bytes=0-{n - 1}", f"bytes=1-{n}", "bytes=0", ""]:
            self.step("Range " + rng, "GET", f"/api/file?id={FID}", headers={**big, "Range": rng})
        self.step("Range 옛 앱", "GET", f"/api/file?id={FID}", headers={"Range": "bytes=0-9"})
        self.step("Range 작은 파일", "GET", f"/api/file?id={FID}&version=1", headers={**big, "Range": "bytes=0-9"})
        # 취소·끊김
        self.step("start2", "POST", f"/api/upload?id={FID2}&base=0", headers={**st, "X-Hmac": H2}, reg={"UP2": lambda j: j["upload"]})
        self.step("조각2", "PUT", "/api/upload?upload={UP2}&offset=0", data[:PIECE])
        self.step("취소", "DELETE", "/api/upload?upload={UP2}")
        self.step("취소 또", "DELETE", "/api/upload?upload={UP2}")
        self.step("취소 번호 이상", "DELETE", "/api/upload?upload=zz")
        self.step("취소 번호 없음", "DELETE", "/api/upload")
        # 모자란 올리기·머리 틀린 올리기
        bad = bytearray(data)
        bad[0] = 1
        self.step("start3", "POST", f"/api/upload?id={FID3}&base=0", headers={**st, "X-Hmac": H3}, reg={"UP3": lambda j: j["upload"]})
        for at in range(0, n, PIECE):
            self.step(f"조각3 {at}", "PUT", f"/api/upload?upload={{UP3}}&offset={at}", bytes(bad[at:at + PIECE]))
        self.step("finish 머리 틀림", "POST", "/api/upload/finish?upload={UP3}")
        self.step("finish 머리 틀린 뒤 또", "POST", "/api/upload/finish?upload={UP3}")
        self.step("deleted", "GET", "/api/deleted")
        self.check()
        self.compare_disk()

    def compare_disk(self):
        """디스크 모양: state.json·vault.json 은 바이트 같음, blobs 는 같은 이름·같은 내용, uploads 는 같은 개수, devices.json 은 구조만"""
        a, b = self.tmp / "py" / "data", self.tmp / "rs" / "data"
        for name in ("state.json", "vault.json"):
            pa, pb = a / name, b / name
            self.assertEqual(pa.exists(), pb.exists(), name)
            if pa.exists():
                self.assertEqual(pa.read_bytes(), pb.read_bytes(), name)
        for d in ("blobs", "uploads"):
            fa = sorted((p.relative_to(a / d).as_posix(), p.stat().st_size) for p in (a / d).rglob("*") if p.is_file()) if (a / d).exists() else []
            fb = sorted((p.relative_to(b / d).as_posix(), p.stat().st_size) for p in (b / d).rglob("*") if p.is_file()) if (b / d).exists() else []
            if d == "uploads":  # 올리기 번호는 기기 id 에서 나와 무작위 — 확장자·크기만 견준다
                fa = sorted((Path(x).suffix, s) for x, s in fa)
                fb = sorted((Path(x).suffix, s) for x, s in fb)
            self.assertEqual(fa, fb, d)
        for p in (a / "blobs").rglob("*.bin"):
            self.assertEqual(p.read_bytes() == (b / "blobs" / p.relative_to(a / "blobs")).read_bytes(), True, str(p))
        if (a / "devices.json").exists():
            da, db = json.loads((a / "devices.json").read_text("utf-8")), json.loads((b / "devices.json").read_text("utf-8"))
            shape = lambda d: sorted((sorted(v.keys()), v["name"], v["created"]) for v in d.values())  # noqa: E731
            self.assertEqual(shape(da), shape(db))
            ta, tb = (a / "devices.json").read_text("utf-8"), (b / "devices.json").read_text("utf-8")
            self.assertEqual(ta.count("\n"), tb.count("\n"))  # 들여쓰기 모양(indent=1)이 같다
            self.assertEqual(ta.split('"')[0], tb.split('"')[0])


class RawEdgeTests(DiffCase):
    """HTTP 가장자리: 깨진 요청·긴 머리글·메서드·본문 길이·연결 유지"""

    def case(self, label, data, idle=0.4, **kw):
        self.raw(label, lambda w: data(w) if callable(data) else data, idle=idle, **kw)

    def test_request_line_and_headers(self):
        self.pair("A", "1")
        key = lambda w: "X-Device-Key: " + self.names[w]["KEY1"] + "\r\n"  # noqa: E731
        cases = {
            "HTTP/1.0": b"GET /api/info HTTP/1.0\r\n\r\n",
            "HTTP/1.0 keep-alive": b"GET /api/info HTTP/1.0\r\nConnection: keep-alive\r\n\r\n",
            "HTTP/1.1 Host 없음": b"GET /api/info HTTP/1.1\r\n\r\n",
            "HTTP/1.1 keep-alive 두 번": b"GET /api/info HTTP/1.1\r\nHost: x\r\n\r\nGET /api/info HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
            "HTTP/0.9": b"GET /api/info\r\n",
            "HTTP/9.9": b"GET /api/info HTTP/9.9\r\n\r\n",
            "HTTP/2.0": b"GET /api/info HTTP/2.0\r\n\r\n",
            "HTTP/1.2": b"GET /api/info HTTP/1.2\r\nConnection: close\r\n\r\n",
            "HTTP/1.10": b"GET /api/info HTTP/1.10\r\nConnection: close\r\n\r\n",
            "버전 글자": b"GET /api/info HTTP/x\r\n\r\n",
            "소문자 메서드": b"get /api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "PATCH": b"PATCH /api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "OPTIONS": b"OPTIONS /api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "OPTIONS *": b"OPTIONS * HTTP/1.1\r\nConnection: close\r\n\r\n",
            "CONNECT": b"CONNECT x:1 HTTP/1.1\r\nConnection: close\r\n\r\n",
            "TRACE": b"TRACE / HTTP/1.1\r\nConnection: close\r\n\r\n",
            "빈 줄만": b"\r\n",
            "빈 줄 뒤 요청": b"\r\nGET /api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "토막 한 줄": b"GET\r\n\r\n",
            "토막 둘": b"GET /\r\n\r\n",
            "공백 둘": b"GET  /api/info  HTTP/1.1\r\nConnection: close\r\n\r\n",
            "탭": b"GET\t/api/info\tHTTP/1.1\r\nConnection: close\r\n\r\n",
            "경로 공백": b"GET /a b HTTP/1.1\r\nConnection: close\r\n\r\n",
            "경로 한글 바이트": "GET /한글 HTTP/1.1\r\nConnection: close\r\n\r\n".encode(),
            "경로 이상 바이트": b"GET /\xff\xfe HTTP/1.1\r\nConnection: close\r\n\r\n",
            "절대 주소": b"GET http://x/api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "경로 //": b"GET //api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "경로 슬래시 없음": b"GET api/info HTTP/1.1\r\nConnection: close\r\n\r\n",
            "머리글 콜론 없음": b"GET /api/info HTTP/1.1\r\nHost x\r\nConnection: close\r\n\r\n",
            "머리글 이름 공백": b"GET /api/info HTTP/1.1\r\nHost : x\r\nConnection: close\r\n\r\n",
            "머리글 접기": b"GET /api/info HTTP/1.1\r\nHost: x\r\n y\r\nConnection: close\r\n\r\n",
            "머리글 이상 바이트": b"GET /api/info HTTP/1.1\r\nX-A: \xff\xfe\r\nConnection: close\r\n\r\n",
            "머리글 NUL": b"GET /api/info HTTP/1.1\r\nX-A: a\x00b\r\nConnection: close\r\n\r\n",
            "개행만 LF": b"GET /api/info HTTP/1.1\nHost: x\nConnection: close\n\n",
            "CR 단독": b"GET /api/info HTTP/1.1\rHost: x\r\rConnection: close\r\r",
            "Connection 대소문자": b"GET /api/info HTTP/1.1\r\nconnection: CLOSE\r\n\r\n",
            "Connection keep-alive,close": b"GET /api/info HTTP/1.1\r\nConnection: keep-alive, close\r\n\r\n",
            "Connection 두 줄": b"GET /api/info HTTP/1.1\r\nConnection: keep-alive\r\nConnection: close\r\n\r\n",
            "머리글 중복 X-Big": b"GET /api/changes HTTP/1.1\r\nX-Big: 0\r\nX-Big: 1\r\nConnection: close\r\n\r\n",
            "머리글 소문자 키": b"GET /api/whoami HTTP/1.1\r\nx-device-key: %s\r\nConnection: close\r\n\r\n",
        }
        for label, data in cases.items():
            if b"%s" in data:
                self.case(label, lambda w, d=data: d.replace(b"%s", self.names[w]["KEY1"].encode()))
            else:
                self.case(label, data)
        # 긴 요청
        self.case("요청줄 65536", b"GET /" + b"a" * 65536 + b" HTTP/1.1\r\nConnection: close\r\n\r\n")
        self.case("요청줄 65500", b"GET /" + b"a" * 65500 + b" HTTP/1.1\r\nConnection: close\r\n\r\n")
        self.case("머리글 하나 65537", b"GET /api/info HTTP/1.1\r\nX-A: " + b"a" * 65537 + b"\r\nConnection: close\r\n\r\n")
        self.case("머리글 101개", b"GET /api/info HTTP/1.1\r\n" + b"".join(b"X-%d: a\r\n" % i for i in range(101)) + b"Connection: close\r\n\r\n")
        self.case("머리글 100개", b"GET /api/info HTTP/1.1\r\n" + b"".join(b"X-%d: a\r\n" % i for i in range(99)) + b"Connection: close\r\n\r\n")
        self.case("머리글 150개", b"GET /api/info HTTP/1.1\r\n" + b"".join(b"X-%d: a\r\n" % i for i in range(150)) + b"Connection: close\r\n\r\n")
        self.case("머리 끝 없이 끊김", b"GET /api/info HTTP/1.1\r\nHost: x\r\n", idle=0.5)
        self.case("요청줄 도중 끊김", b"GET /api/in", idle=0.5)
        self.check()

    def test_bodies_and_lengths(self):
        self.pair("A", "1")
        m = {"X-Meta": META, "X-Hmac": H1}

        def put(label, headers, body, path=f"/api/file?id={FID}&base=0", method="PUT", idle=0.4, version="HTTP/1.1", close=True):
            def data(w):
                h = {"X-Device-Key": self.names[w]["KEY1"], **m, **headers}
                return build(method, path, h, body, version=version, close=close)
            self.raw(label, data, idle=idle)

        put("CL 글자", {"Content-Length": "abc"}, b"x")
        put("CL 음수", {"Content-Length": "-1"}, b"x")
        put("CL 앞 공백", {"Content-Length": " 1"}, b"x")
        put("CL +1", {"Content-Length": "+1"}, b"x")
        put("CL 1_0", {"Content-Length": "1_0"}, b"x")
        put("CL 0 인데 본문", {"Content-Length": "0"}, b"xxxx")
        put("CL 길이보다 짧은 본문", {"Content-Length": "10"}, b"abc", idle=0.6)
        put("CL 본문보다 짧음", {"Content-Length": "2"}, b"abcdef")
        put("CL 64MiB+1", {"Content-Length": str(64 * MIB + 1)}, None)
        put("CL 64MiB", {"Content-Length": str(64 * MIB)}, None, idle=0.6)
        put("Transfer-Encoding chunked", {"Transfer-Encoding": "chunked"}, b"3\r\nabc\r\n0\r\n\r\n")
        put("Content-Length 없는 PUT", {}, None)
        put("Content-Length 없는 POST", {}, None, method="POST", path="/api/vault")
        put("POST 본문 비어 있음", {}, b"", method="POST", path="/api/vault")
        put("POST 본문 안 읽는 404", {}, b"x" * 1000, method="POST", path="/api/nope")
        put("PUT 본문 안 읽는 404", {}, b"x" * 1000, path="/api/nope")
        put("PUT 키 없이 본문", {"X-Device-Key": "zzz"}, b"x" * 1000)
        put("GET 에 본문", {}, b"abc", method="GET", path="/api/info")
        put("GET 에 큰 CL", {"Content-Length": "5"}, None, method="GET", path="/api/info", idle=0.6)
        put("DELETE 에 본문", {}, b"abc", method="DELETE", path="/api/file?id=" + FID + "&base=0")
        put("Expect 100-continue", {"Expect": "100-continue"}, b"abc", close=False, idle=0.5)
        put("Expect 100-continue 404", {"Expect": "100-continue"}, b"abc", path="/api/nope", close=False, idle=0.5)
        put("Expect 대문자", {"Expect": "100-CONTINUE"}, b"abc", close=False, idle=0.5)
        put("Expect 이상한 값", {"Expect": "foo"}, b"abc", close=False, idle=0.5)
        put("HTTP/1.0 PUT", {}, b"abc2", version="HTTP/1.0", close=False)
        put("keep-alive PUT 뒤 GET", {}, b"abc3", path=f"/api/file?id={FID2}&base=0", close=False, idle=0.5)
        # 한 연결에 두 요청(본문 읽은 뒤·안 읽은 뒤)
        def two(w):
            k = self.names[w]["KEY1"]
            a = build("PUT", f"/api/file?id={FID3}&base=0", {"X-Device-Key": k, **m}, b"hello", close=False)
            b = build("GET", f"/api/file?id={FID3}", {"X-Device-Key": k}, close=True)
            return a + b
        self.raw("PUT 뒤 GET(같은 연결)", two, idle=0.5)
        def two_unread(w):
            k = self.names[w]["KEY1"]
            a = build("POST", "/api/nope", {"X-Device-Key": k}, b"zzzz", close=False)
            b = build("GET", "/api/info", {}, close=True)
            return a + b
        self.raw("안 읽은 POST 뒤 GET(같은 연결)", two_unread, idle=0.5)
        def three(w):
            k = self.names[w]["KEY1"]
            return b"".join(build("GET", p, {"X-Device-Key": k}, close=False) for p in ["/api/whoami", "/api/info", "/api/nope"]) + build("GET", "/api/info", {}, close=True)
        self.raw("GET 네 개 한 연결", three, idle=0.5)
        self.check()

    def test_pair_lockout_and_loopback_rules(self):
        self.raw("pair-code", lambda w: build("POST", "/api/pair-code"), reg={"CODE": lambda j: j["code"]})
        for i in range(6):
            self.raw(f"틀린 코드 {i}", lambda w, i=i: build("POST", "/api/pair", {}, json.dumps({"code": f"00000{i}", "name": "x"}).encode()))
        self.raw("맞는 코드(잠금 뒤)", lambda w: build("POST", "/api/pair", {}, self.fmt(w, '{"code":"{CODE}","name":"x"}').encode()))
        self.raw("pair-code 다시", lambda w: build("POST", "/api/pair-code"), reg={"CODE": lambda j: j["code"]})
        self.raw("pair 코드 숫자", lambda w: build("POST", "/api/pair", {}, b'{"code":123456,"name":"x"}'))
        self.raw("pair 이름 숫자", lambda w: build("POST", "/api/pair", {}, self.fmt(w, '{"code":"{CODE}","name":5}').encode()))
        self.raw("pair 한글 코드", lambda w: build("POST", "/api/pair", {}, '{"code":"한글","name":"x"}'.encode()), idle=0.6)
        for ip in ["8.8.8.8", "::1", "127.0.0.2"]:
            self.raw("pair-code XFF " + ip, lambda w, ip=ip: build("POST", "/api/pair-code", {"X-Forwarded-For": ip}), reg={"CODE": lambda j: j["code"]})
        self.raw("pair-code XFF 두 개", lambda w: build("POST", "/api/pair-code", {"X-Forwarded-For": "8.8.8.8, 127.0.0.1"}), reg={"CODE": lambda j: j["code"]})
        self.raw("pair-code XFF 빈", lambda w: build("POST", "/api/pair-code", {"X-Forwarded-For": ""}), reg={"CODE": lambda j: j["code"]})
        self.check()


# ---------- 옛 서버 쪽 도우미(/api/agent/*)는 걷었다(R0657) ----------
class AgentKeysIgnoredDiffTests(DiffCase):
    """설정 파일에 옛 `agent_*`·`claude_command` 키가 남아 있어도 두 서버가 뜨고(알 수 없는 키는 무시), /api/agent/* 는 없는 api 로 같은 404 를 준다"""

    def cfg_extra(self, which):
        return {"agent_vault_path": "/표본/볼트", "agent_model": "opus[1m]", "agent_timeout": 4, "claude_command": ["표본-claude"],
                "agent_presync_command": ["표본-sync"], "agent_off": False}

    def test_boots_and_agent_paths_are_404(self):
        self.pair("폰", "1")
        self.step("info", "GET", "/api/info", key=None)
        for method, path, body in [("GET", "/api/agent/status", None), ("GET", "/api/agent/stream?run=x&after=0", None), ("GET", "/api/agent/proposals", None),
                                   ("POST", "/api/agent/run", b'{"prompt":"x"}'), ("POST", "/api/agent/stop", b'{"run":"x"}'), ("HEAD", "/api/agent/status", None)]:
            self.step("옛 도우미 경로", method, path, body=body)
            self.step("옛 도우미 경로(인증 없이)", method, path, body=body, key=None)
        self.check()


class CrossFormatTests(unittest.TestCase):
    """같은 자료 폴더를 두 서버가 번갈아 열어도 같은 바이트가 나온다 — 파이썬만 쓴 기준 폴더와 견준다"""

    def run_ops(self, backend, key, phase):
        import urllib.error
        import urllib.request

        def req(method, path, body=None, headers=None):
            r = urllib.request.Request(backend.url + path, data=body, method=method, headers={"X-Device-Key": key, **(headers or {})})
            try:
                with urllib.request.urlopen(r, timeout=30) as res:
                    return res.status, res.read()
            except urllib.error.HTTPError as e:
                return e.code, e.read()

        m = lambda h: {"X-Meta": META, "X-Hmac": h}  # noqa: E731
        if phase == 1:
            assert req("PUT", f"/api/file?id={FID}&base=0", b"one", m(H1))[0] == 200
            assert req("PUT", f"/api/file?id={FID2}&base=0", b"small two", m(H2))[0] == 200
            assert req("POST", "/api/vault", json.dumps({"salt": "c2FsdA==", "check": META, "kdf": {"name": "scrypt", "N": 32768, "r": 8, "p": 1}}).encode())[0] == 200
        elif phase == 2:
            assert req("PUT", f"/api/file?id={FID}&base=1", "two 한글".encode(), m(H3))[0] == 200
            assert req("DELETE", f"/api/file?id={FID2}&base=2", None, {"X-Meta": META})[0] == 200
            data = big_cipher(21 * MIB + 3)
            st, body = req("POST", f"/api/upload?id={FID3}&base=0", None, {**m(H1), "X-Size": str(len(data))})
            assert st == 200, body
            up = json.loads(body)["upload"]
            for at in range(0, len(data), PIECE):
                assert req("PUT", f"/api/upload?upload={up}&offset={at}", data[at:at + PIECE])[0] == 200
            assert req("POST", f"/api/upload/finish?upload={up}")[0] == 200
        else:
            assert req("PUT", f"/api/file?id={FID2}&base=0", b"revived", m(H2))[0] == 200
            assert req("PUT", f"/api/file?id={FID}&base=3", b"three", m(H2))[0] == 200
            assert req("GET", f"/api/file?id={FID3}", None, {"X-Big": "1", "Range": "bytes=0-9"})[0] == 206

    def run_chain(self, order):
        """order 예: ('py','rs','py') — 단계마다 그 서버가 같은 폴더를 열고 일한다. 시계는 단계 사이에 하루씩 간다"""
        tmp = Path(tempfile.mkdtemp(prefix="odyssey-cross-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        key = None
        clock = Clock()
        for i, which in enumerate(order, 1):
            clock.t = T0 + i * DAY
            cls = PyBackend if which == "py" else BinBackend
            be = cls(tmp, clock=clock, rate=(100000, 1000000))
            try:
                if key is None:
                    code = be.new_code()
                    import urllib.request
                    r = urllib.request.Request(be.url + "/api/pair", data=json.dumps({"code": code, "name": "교차"}).encode(), method="POST")
                    with urllib.request.urlopen(r, timeout=10) as res:
                        key = json.loads(res.read())["device_key"]
                self.run_ops(be, key, i)
            finally:
                be.close()
        return tmp / "data"

    def assert_same_data(self, a: Path, b: Path):
        for name in ("state.json", "vault.json"):
            self.assertEqual((a / name).read_bytes(), (b / name).read_bytes(), name)
        la = sorted((p.relative_to(a / "blobs").as_posix(), p.read_bytes()) for p in (a / "blobs").rglob("*.bin"))
        lb = sorted((p.relative_to(b / "blobs").as_posix(), p.read_bytes()) for p in (b / "blobs").rglob("*.bin"))
        self.assertEqual(la, lb, "blobs")

    @unittest.skipUnless(BIN, "ERGO_SERVER_BIN 이 없어 건너뜀")
    def test_cross_open_both_directions(self):
        # 기준: 세 단계를 전부 파이썬이(기기 열쇠는 폴더마다 무작위라 state.json 에는 안 들어간다)
        ref = self.run_chain(("py", "py", "py"))
        for order in [("py", "rs", "py"), ("rs", "py", "rs"), ("rs", "rs", "rs"), ("py", "py", "rs"), ("rs", "py", "py")]:
            with self.subTest(order=order):
                got = self.run_chain(order)
                self.assert_same_data(ref, got)
                # 파이썬 저장소로 열어 읽는다(Rust 가 쓴 폴더를 파이썬 SyncStore 가 읽을 수 있고 내용이 같다)
                st = S.SyncStore(got, clock=Clock(T0 + 10 * DAY))
                self.assertEqual(st.read(FID)[0], b"three")
                self.assertEqual(st.read(FID2)[0], b"revived")
                self.assertEqual(st.read(FID, 1)[0], b"one")


@unittest.skipUnless(BIN, "ERGO_SERVER_BIN 이 없어 건너뜀")
class CliTests(unittest.TestCase):
    """명령줄: --list-devices · --revoke · --prune 가 같은 자료 폴더에서 같은 글을 낸다(서버를 띄우지 않는 모드)"""

    def run_cli(self, which, data, *args):
        import subprocess
        base = [sys.executable, str(ROOT / "sync_server.py")] if which == "py" else [BIN]
        r = subprocess.run([*base, "--data", str(data), *args], capture_output=True, text=True, encoding="utf-8", timeout=60, cwd=str(ROOT), stdin=subprocess.DEVNULL)
        return r.returncode, r.stdout, r.stderr

    def test_list_revoke_prune(self):
        import urllib.request
        tmp = Path(tempfile.mkdtemp(prefix="odyssey-cli-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        be = PyBackend(tmp / "src", clock=Clock(), rate=(100000, 1000000))
        try:
            ids = []
            for name in ("폰", "노트북 ✓", "   "):
                r = urllib.request.Request(be.url + "/api/pair", data=json.dumps({"code": be.new_code(), "name": name}).encode(), method="POST")
                with urllib.request.urlopen(r, timeout=10) as res:
                    ids.append(json.loads(res.read())["device_id"])
        finally:
            be.close()
        src = tmp / "src" / "data"
        for label, args in [("목록", ["--list-devices"]), ("해제 없는 id", ["--revoke", "nope"]), ("해제", ["--revoke", ids[1]])]:
            outs = {}
            for which in ("py", "rs"):
                d = tmp / which
                if not d.exists():
                    shutil.copytree(src, d)
                outs[which] = self.run_cli(which, d, *args)
            self.assertEqual(outs["py"], outs["rs"], label)
        self.assertEqual(self.run_cli("py", tmp / "py", "--list-devices"), self.run_cli("rs", tmp / "rs", "--list-devices"))
        self.assertEqual((tmp / "py" / "devices.json").read_bytes(), (tmp / "rs" / "devices.json").read_bytes())  # 해제 뒤 디스크 바이트도 같다
        rc, out, err = self.run_cli("rs", tmp / "rs", "--prune")
        self.assertEqual((rc, out.strip()), (0, "오래된 판 0개를 지웠어요."))
        rc, out, err = self.run_cli("rs", tmp / "rs", "--version")
        self.assertEqual(rc, 0)
        self.assertIn("0.1.0", out)
        rc, out, err = self.run_cli("rs", tmp / "rs", "--port", "x")
        self.assertEqual(rc, 2)


if __name__ == "__main__":
    unittest.main()
