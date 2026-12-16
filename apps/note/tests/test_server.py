"""동기화 서버 시험: 저장소(버전·충돌·묘비·판 기록), 기기 등록, HTTP, HTTPS, 두 기기 종단간 동기화."""
from __future__ import annotations

import base64
import json
import os
import shutil
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))

import sync_server as S  # noqa: E402
from tests.server_backend import BIN, make_backend  # noqa: E402  (ERGO_SERVER_BIN 이 있으면 Rust 서버를 띄운다)

SKIP_STORE = unittest.skipIf(BIN, "파이썬 저장소·내부를 직접 부르는 시험 — Rust 쪽은 server/ 의 cargo test 가 같은 뜻으로 본다(docs/설계도.md 시험 표)")

NODE = shutil.which("node")
FID = "a" * 64
FID2 = "b" * 64
META = base64.b64encode(b"\x01" + b"x" * 40).decode()
H1, H2, H3 = "1" * 64, "2" * 64, "3" * 64
PLAIN_BIG = 21 * 1024 * 1024 + 3  # 20MB 를 넘는 평문 — 조각 형식 암호문 = 1 + 평문 + 조각 수 * 28


def big_cipher(fill=b"x"):
    n = -(-PLAIN_BIG // S.BIG_CHUNK)
    size = 1 + PLAIN_BIG + n * S.BIG_OVER
    return b"\x02" + fill * (size - 1)


class FakeClock:
    def __init__(self, t=1_800_000_000.0):
        self.t = t

    def __call__(self):
        return self.t


class TempDirCase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-notes-test-"))

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)


@SKIP_STORE
class StoreTests(TempDirCase):
    def make(self, clock=None, days=30):
        return S.SyncStore(self.tmp / "data", history_days=days, clock=clock or FakeClock())

    def test_put_same_conflict_ok(self):
        st = self.make()
        r = st.put(FID, b"one", META, H1, 0, "A")
        self.assertEqual(r["status"], "ok")
        v1 = r["entry"]["version"]
        self.assertEqual(st.put(FID, b"one", META, H1, 0, "B")["status"], "same")
        c = st.put(FID, b"two", META, H2, 0, "B")
        self.assertEqual(c["status"], "conflict")
        self.assertEqual(c["current"]["version"], v1)
        ok = st.put(FID, b"two", META, H2, v1, "B")
        self.assertEqual(ok["status"], "ok")
        self.assertGreater(ok["entry"]["version"], v1)
        data, e = st.read(FID)
        self.assertEqual(data, b"two")

    def test_delete_tombstone_and_stale_delete(self):
        st = self.make()
        v1 = st.put(FID, b"one", META, H1, 0, "A")["entry"]["version"]
        v2 = st.put(FID, b"two", META, H2, v1, "B")["entry"]["version"]
        self.assertEqual(st.delete(FID, v1, "A")["status"], "conflict")  # 옛 판 기준 삭제는 거절
        d = st.delete(FID, v2, "A")
        self.assertEqual(d["status"], "ok")
        self.assertTrue(d["entry"]["deleted"])
        with self.assertRaises(FileNotFoundError):
            st.read(FID)
        ch = st.changes(v2)
        self.assertEqual([(e["id"], e["deleted"]) for e in ch["entries"]], [(FID, True)])
        # 묘비 위에 쓰기 = 되살리기(내용을 잃지 않게)
        self.assertEqual(st.put(FID, b"three", META, H3, v1, "B")["status"], "ok")
        self.assertEqual(st.read(FID)[0], b"three")

    def test_changes_since_only_newer(self):
        st = self.make()
        st.put(FID, b"1", META, H1, 0, "A")
        cur = st.changes(0)["cursor"]
        st.put(FID2, b"2", META, H2, 0, "A")
        ch = st.changes(cur)
        self.assertEqual([e["id"] for e in ch["entries"]], [FID2])

    def test_history_and_retention(self):
        clock = FakeClock()
        st = self.make(clock, days=30)
        v1 = st.put(FID, b"old", META, H1, 0, "A")["entry"]["version"]
        clock.t += 86400
        st.put(FID, b"new", META, H2, v1, "A")
        hist = st.history(FID)
        self.assertEqual([h["version"] for h in hist][1], v1)
        self.assertEqual(st.read(FID, v1)[0], b"old")
        clock.t += 31 * 86400
        self.assertEqual(st.prune(), 1)
        with self.assertRaises(FileNotFoundError):
            st.read(FID, v1)
        self.assertEqual(st.read(FID)[0], b"new")

    def _fail_state_once(self, st):
        """state.json 쓰기를 한 번만 실패시키고, 상태 저장 시도 횟수를 센다"""
        real, calls = S._atomic_write, []

        def flaky(target, data):
            if target == st.state_file:
                calls.append(target)
                if len(calls) == 1:
                    raise OSError("디스크 가득(모의)")
            real(target, data)
        self.addCleanup(setattr, S, "_atomic_write", real)
        S._atomic_write = flaky
        return calls

    def test_put_save_failure_keeps_memory_and_old_blob(self):
        """R0507 2: 저장 실패 뒤 재시도가 저장 없이 same 이 되지 않고, 옛 blob 은 저장 성공 뒤에만 지운다"""
        clock = FakeClock()
        st = self.make(clock, days=30)
        v1 = st.put(FID, b"old", META, H1, 0, "A")["entry"]["version"]
        clock.t += 31 * 86400  # v1 이 다음 put 에서 보관 기간 지남
        calls = self._fail_state_once(st)
        with self.assertRaises(OSError):
            st.put(FID, b"new", META, H2, v1, "A")
        self.assertEqual(st.read(FID)[0], b"old")
        self.assertEqual(st.read(FID, v1)[0], b"old")  # 저장 실패 → 옛 blob 그대로
        r = st.put(FID, b"new", META, H2, v1, "A")
        self.assertEqual(r["status"], "ok")
        self.assertEqual(len(calls), 2)
        with self.assertRaises(FileNotFoundError):
            st.read(FID, v1)
        again = self.make(clock)
        self.assertEqual(again.read(FID)[0], b"new")
        self.assertEqual(again.seq, r["entry"]["version"])

    def test_delete_save_failure_retry_saves(self):
        st = self.make()
        v1 = st.put(FID, b"one", META, H1, 0, "A")["entry"]["version"]
        calls = self._fail_state_once(st)
        with self.assertRaises(OSError):
            st.delete(FID, v1, "A")
        self.assertFalse(st.entry(FID)["deleted"])
        self.assertTrue(st.delete(FID, v1, "A")["entry"]["deleted"])
        self.assertEqual(len(calls), 2)
        self.assertTrue(self.make().files[FID]["deleted"])

    def test_rejects_bad_id_meta_hmac(self):
        st = self.make()
        for bad in ("../x", "A" * 64, "a" * 63, ""):
            with self.assertRaises(ValueError):
                st.put(bad, b"x", META, H1, 0, "A")
        with self.assertRaises(ValueError):
            st.put(FID, b"x", "not base64 !!", H1, 0, "A")
        with self.assertRaises(ValueError):
            st.put(FID, b"x", META, "zz", 0, "A")

    def test_vault_header_once(self):
        st = self.make()
        self.assertTrue(st.init_vault("c2FsdA==", META, {"name": "scrypt", "N": 32768, "r": 8, "p": 1}))
        self.assertFalse(st.init_vault("c2FsdA==", META, {"name": "scrypt", "N": 32768, "r": 8, "p": 1}))
        st2 = self.make()
        self.assertEqual(st2.get_vault()["salt"], "c2FsdA==")

    def test_vault_header_save_fail_not_published(self):
        """loop7 A5: 머리 저장이 실패하면 초기화 안 된 것으로 남고 다시 시도할 수 있다"""
        st = self.make()
        real = S._atomic_write
        self.addCleanup(setattr, S, "_atomic_write", real)
        S._atomic_write = lambda *a: (_ for _ in ()).throw(OSError("full"))
        with self.assertRaises(OSError):
            st.init_vault("c2FsdA==", META, {"name": "scrypt"})
        self.assertIsNone(st.get_vault())
        S._atomic_write = real
        self.assertTrue(st.init_vault("c2FsdA==", META, {"name": "scrypt"}))

    def test_device_keys_are_hashed(self):
        st = self.make()
        dev_id, key = st.add_device("내 폰")
        raw = (self.tmp / "data" / "devices.json").read_text("utf-8")
        self.assertNotIn(key, raw)
        self.assertEqual(st.device_for_key(key)[0], dev_id)
        self.assertTrue(st.revoke(dev_id))
        self.assertIsNone(st.device_for_key(key))


@SKIP_STORE
class StoreBigTests(TempDirCase):
    def make(self, clock=None, days=365):
        return S.SyncStore(self.tmp / "data", history_days=days, clock=clock or FakeClock(time.time()))

    def upload(self, st, dev, data, base=0, hmac=H1, file_id=FID, cut=None):
        r = st.upload_start(file_id, len(data), META, hmac, base, dev)
        if r["status"] != "upload":
            return r
        at = 0
        while at < len(data) if cut is None else at < cut:
            n = min(5 * 1024 * 1024, len(data) - at)
            piece = memoryview(data)[at:at + n]
            pos = [0]

            def read(k, piece=piece, pos=pos):
                b = bytes(piece[pos[0]:pos[0] + k])
                pos[0] += len(b)
                return b
            st.upload_append(r["upload"], dev, at, read, n)
            at += n
        return st.upload_finish(r["upload"], dev) if cut is None else r

    def test_default_history_is_365_days(self):
        self.assertEqual(S.SyncStore(self.tmp / "d1").history_days, 365)
        self.assertEqual(S.load_config(None)["history_days"], 365)

    def test_big_upload_hidden_until_finished_then_visible(self):
        st = self.make()
        dev, _ = st.add_device("A")
        data = big_cipher()
        r = self.upload(st, dev, data, cut=6 * 1024 * 1024)  # 중간에 끊김
        self.assertEqual(r["status"], "upload")
        self.assertEqual(st.changes(0)["entries"], [])
        self.assertEqual(st.history(FID), [])
        res = self.upload(st, dev, data)  # 같은 기기·파일이 다시 시작하면 앞 임시 파일은 버려지고 처음부터
        self.assertEqual(res["status"], "ok")
        self.assertEqual(res["entry"]["size"], len(data))
        fh, size, _ = st.open_blob(FID)
        with fh:
            self.assertEqual(size, len(data))
        self.assertEqual(list((self.tmp / "data" / "uploads").iterdir()), [])
        self.assertEqual(st.history(FID)[0]["device"], "A")

    def test_big_same_conflict_and_bad_shapes(self):
        st = self.make()
        dev, _ = st.add_device("A")
        data = big_cipher()
        v1 = self.upload(st, dev, data)["entry"]["version"]
        self.assertEqual(self.upload(st, dev, data, base=0)["status"], "same")
        c = st.upload_start(FID, len(data), META, H2, 0, dev)
        self.assertEqual(c["status"], "conflict")
        self.assertEqual(c["current"]["version"], v1)
        with self.assertRaises(ValueError):
            st.upload_start(FID, 1 + 3 * (S.BIG_CHUNK + S.BIG_OVER) + 10, META, H2, v1, dev)  # 조각 형식 크기가 아님
        with self.assertRaises(ValueError):
            st.upload_start(FID, 1000, META, H2, v1, dev)  # 큰 파일이 아님

    def test_big_finish_rechecks_base_and_needs_all_bytes_and_header(self):
        st = self.make()
        a, _ = st.add_device("A")
        b, _ = st.add_device("B")
        data = big_cipher()
        r = st.upload_start(FID, len(data), META, H1, 0, a)
        with self.assertRaises(ValueError):
            st.upload_finish(r["upload"], a)  # 아직 다 안 올림
        with self.assertRaises(FileNotFoundError):
            st.upload_finish(r["upload"], b)  # 다른 기기의 올리기
        with self.assertRaises(S.UploadOffset):
            st.upload_append(r["upload"], a, 5, lambda n: b"", 1)
        # 올리는 사이 다른 기기가 같은 파일을 올림 → 끝내기에서 충돌
        st.put(FID, b"small", META, H3, 0, "B")
        part =self.tmp / "data" / "uploads" / f"{r['upload']}.part"
        part.write_bytes(data)
        self.assertEqual(st.upload_finish(r["upload"], a)["status"], "conflict")
        self.assertFalse(part.exists())
        bad = st.upload_start(FID2, len(data), META, H1, 0, a)
        (self.tmp / "data" / "uploads" / f"{bad['upload']}.part").write_bytes(b"\x01" + data[1:])
        with self.assertRaises(ValueError):
            st.upload_finish(bad["upload"], a)  # 조각 형식 머리(2)가 아님

    def test_stale_uploads_are_cleaned(self):
        clock = FakeClock(time.time())
        st = self.make(clock)
        dev, _ = st.add_device("A")
        r = st.upload_start(FID, len(big_cipher()), META, H1, 0, dev)
        part = self.tmp / "data" / "uploads" / f"{r['upload']}.part"
        self.assertEqual(st.clean_uploads(), 0)
        clock.t += S.UPLOAD_TTL + 60
        self.assertEqual(self.make(clock).clean_uploads(), 0)  # 서버 시작 때 이미 정리됨(__init__)
        self.assertFalse(part.exists())
        self.assertEqual(list((self.tmp / "data" / "uploads").iterdir()), [])

    def test_legacy_view_hides_big_and_never_streams_it(self):
        st = self.make()
        dev, _ = st.add_device("A")
        st.put(FID2, b"small", META, H2, 0, "A")
        self.upload(st, dev, big_cipher())
        self.assertEqual({e["id"] for e in st.changes(0)["entries"]}, {FID, FID2})
        self.assertEqual([e["id"] for e in st.changes(0, big=False)["entries"]], [FID2])
        self.assertIsNotNone(st.history(FID)[0]["hmac"])
        self.assertIsNone(st.history(FID, big=False)[0]["hmac"])

    def test_old_format_data_folder_is_read_as_is(self):
        """이 기능 전 서버가 만든 자료 폴더(들여쓰기 json·meta 없는 판 기록)를 그대로 읽는다"""
        d = self.tmp / "data"
        (d / "blobs" / FID[:2] / FID).mkdir(parents=True)
        (d / "blobs" / FID[:2] / FID / "2.bin").write_bytes(b"old")
        (d / "blobs" / FID[:2] / FID / "5.bin").write_bytes(b"new")
        now = int(FakeClock()() * 1000)
        old = {"seq": 5, "files": {FID: {"version": 5, "deleted": False, "hmac": H2, "size": 3, "time": now, "meta": META, "device": "B",
               "history": [{"version": 2, "time": now - 1000, "size": 3, "deleted": False, "hmac": H1, "device": "A"}]}}}
        (d / "state.json").write_text(json.dumps(old, indent=1), "utf-8")
        st = self.make()
        self.assertEqual(st.read(FID)[0], b"new")
        self.assertEqual(st.read(FID, 2)[0], b"old")
        h = st.history(FID)
        self.assertEqual([x["device"] for x in h], ["B", "A"])
        self.assertIsNone(h[1]["meta"])
        self.assertEqual(st.put(FID, b"newer", META, H3, 5, "C")["status"], "ok")
        self.assertEqual(st.history(FID)[1]["meta"], META)  # 새 판부터 기록에 meta 가 남는다
        self.assertEqual(json.loads((d / "state.json").read_text("utf-8"))["seq"], 6)

    def test_deleted_files_list_restorable_with_deleter_meta_and_expire(self):
        clock = FakeClock()
        st = self.make(clock)
        meta2 = base64.b64encode(b"\x01" + b"y" * 40).decode()
        v1 = st.put(FID, b"one", META, H1, 0, "A")["entry"]["version"]
        self.assertEqual(st.deleted_files(), [])
        st.delete(FID, v1, "B", meta2)
        got = st.deleted_files()
        self.assertEqual([(f["id"], f["meta"], f["version"]) for f in got], [(FID, meta2, v1)])
        self.assertEqual(st.read(FID, v1)[0], b"one")
        self.assertEqual(st.history(FID)[0]["device"], "B")
        st.delete(FID, 0, "B", "not base64 !!")  # 이미 지운 것 — 그대로
        # 되살리기(묘비 위에 쓰기)는 목록에서 빠진다
        st.put(FID, b"back", META, H2, 0, "A")
        self.assertEqual(st.deleted_files(), [])
        # 보관 기간이 지나면 되살릴 판이 없어 목록에서 사라진다
        v3 = st.history(FID)[0]["version"]
        st.delete(FID, v3, "B")
        self.assertEqual(len(st.deleted_files()), 1)
        clock.t += 366 * 86400
        self.assertGreaterEqual(st.prune(), 1)
        self.assertEqual(st.deleted_files(), [])


@SKIP_STORE
class PairingTests(unittest.TestCase):
    def setUp(self):
        self.msgs = []
        self.clock = FakeClock()
        self.p = S.Pairing(self.msgs.append, self.clock)

    def test_one_time(self):
        code = self.p.new_code()
        self.assertTrue(self.p.check(code, "1.1.1.1"))
        self.assertFalse(self.p.check(code, "1.1.1.1"))

    def test_expires_after_5_minutes(self):
        code = self.p.new_code()
        self.clock.t += 301
        self.assertFalse(self.p.check(code, "1.1.1.1"))

    def test_locks_after_5_wrong(self):
        code = self.p.new_code()
        wrong = "000000" if code != "000000" else "111111"
        for i in range(5):
            self.assertFalse(self.p.check(wrong, f"10.0.0.{i}"))
        self.assertFalse(self.p.check(code, "10.0.0.99"), "5번 틀리면 맞는 코드도 막힘")
        self.assertTrue(any("잠갔어요" in m for m in self.msgs))

    def test_ip_lockout(self):
        self.p.new_code()
        for _ in range(5):
            self.p.check("999999x", "9.9.9.9")
        code = self.p.new_code()
        self.assertFalse(self.p.check(code, "9.9.9.9"), "같은 주소는 15분 막힘")
        self.assertTrue(self.p.check(code, "8.8.8.8"))


@SKIP_STORE
class GrowthBoundTests(unittest.TestCase):
    """R0625 지적 2: 등록 잠금(주소별 틀린 횟수)·속도 제한 통 지도가 지워지지 않아 새 주소마다 커졌다. 크기가 묶이되 동작은 그대로"""

    def test_pairing_ip_table_stays_bounded(self):
        clock = FakeClock()
        p = S.Pairing(lambda m: None, clock)
        for i in range(20000):
            p.ip_locked(f"q{i}")
        self.assertLessEqual(len(p.ip_fails), 8192, "묻기만 한 주소가 표에 쌓인다")
        p.new_code()
        for i in range(20000):
            p.check("x", f"f{i}")
            p.code = "123456"  # 코드 잠금(5번)에 걸리지 않게 — 주소별 표만 본다
            p.tries = 0
        self.assertLessEqual(len(p.ip_fails), 8192, "틀린 주소가 표에 쌓인다")

    def test_locked_address_survives_a_flood(self):
        clock = FakeClock()
        p = S.Pairing(lambda m: None, clock)
        p.new_code()
        for _ in range(5):
            p.check("999999x", "6.6.6.6")
            p.code, p.tries = "123456", 0
        self.assertTrue(p.ip_locked("6.6.6.6"))
        for i in range(20000):
            p.check("x", f"f{i}")
            p.code, p.tries = "123456", 0
        self.assertTrue(p.ip_locked("6.6.6.6"), "한 번씩 틀린 주소들이 잠긴 주소를 밀어냈다")
        clock.t += 901
        self.assertFalse(p.ip_locked("6.6.6.6"), "15분이 지나면 풀린다")

    def test_expired_ips_are_swept(self):
        clock = FakeClock()
        p = S.Pairing(lambda m: None, clock)
        p.new_code()
        for i in range(S.TRACK_MAX - 100):
            p.check("x", f"a{i}")
            p.code, p.tries = "123456", 0
        clock.t += 901
        for i in range(300):
            p.check("x", f"b{i}")
            p.code, p.tries = "123456", 0
        self.assertLessEqual(len(p.ip_fails), 400, "15분이 지난 항목이 안 치워진다")

    def test_rate_limiter_table_stays_bounded(self):
        clock = FakeClock(1000.0)
        lim = S.RateLimiter(50, 400, clock)
        for i in range(20000):
            lim.wait(f"k{i}")
            if i % 500 == 499:
                clock.t += 0.1  # 통이 다시 차는 시간(1/50 초)이 지난 옛 주소는 새 주소와 같다
        self.assertLessEqual(len(lim.buckets), 8192)

    def test_rate_limiter_flood_keeps_drained_bucket_and_answers(self):
        clock = FakeClock(1000.0)
        lim = S.RateLimiter(50, 400, clock)
        waits = [lim.wait("victim") for _ in range(402)]
        self.assertEqual(waits[:400], [0] * 400)
        self.assertGreater(waits[400], 0)
        for i in range(20000):  # 시계가 안 가는 동안 새 주소 2만 개 — 비운 통은 밀려나지 않는다
            self.assertEqual(lim.wait(f"k{i}"), 0)
        self.assertLessEqual(len(lim.buckets), 8192)
        self.assertGreater(lim.wait("victim"), 0)
        clock.t += 1
        self.assertEqual(lim.wait("victim"), 0, "시간이 지나면 다시 찬다")


class DeadHelperTests(unittest.TestCase):
    """N3(R0657 결함 찾기 1회차): 걷은 서버 쪽 도우미만 쓰던 파이썬 값 변환 함수가 Rust 서버에 다시 남지 않는다(호출처 0 인 죽은 코드)"""

    def test_format_rs_has_no_dead_py_helpers(self):
        import re

        src = (ROOT / "server" / "src" / "format.rs").read_text(encoding="utf-8")
        for name in ("py_isspace", "py_strip", "py_type_name", "py_repr_value", "py_str", "py_float_repr"):
            self.assertIsNone(re.search(rf"\b{name}\b", src), name)


class HttpCase(TempDirCase):
    rate = (1000, 5000)  # 요청 속도 제한(초당, 최대)

    def setUp(self):
        super().setUp()
        self.backend = make_backend(self.tmp, rate=self.rate)
        self.url = self.backend.url
        self.server_address = self.backend.server_address

    def tearDown(self):
        self.backend.close()
        super().tearDown()

    def req(self, method, path, body=None, headers=None):
        r = urllib.request.Request(self.url + path, data=body, method=method, headers=headers or {})
        try:
            with urllib.request.urlopen(r, timeout=10) as res:
                return res.status, res.read(), dict(res.headers)
        except urllib.error.HTTPError as e:
            return e.code, e.read(), dict(e.headers)

    def pair(self, name="기기"):
        code = self.backend.new_code()
        st, body, _ = self.req("POST", "/api/pair", json.dumps({"code": code, "name": name}).encode(),
                               {"Content-Type": "application/json"})
        self.assertEqual(st, 200, body)
        return json.loads(body)


class HttpTests(HttpCase):
    def test_static_app_200_with_csp(self):
        st, body, h = self.req("GET", "/")
        self.assertEqual(st, 200)
        self.assertIn("ErgoNote".encode(), body)
        self.assertIn("script-src 'self'", h.get("Content-Security-Policy", ""))
        # 사용자 2026-10-28: 웹판 재생기는 blob 소리·영상만 더 허용, PDF iframe 은 계속 막음
        self.assertIn("media-src 'self' blob:;", h["Content-Security-Policy"])
        self.assertIn("frame-src 'none'", h["Content-Security-Policy"])
        self.assertEqual(self.req("GET", "/../sync_server.py")[0], 404)

    def test_static_is_never_cached(self):
        # 배경은 번짐 하나(사용자 2026-11-21) — 오래 캐시하던 블랙홀 그림(R0465)이 없어져 정적 응답은 모두 no-store
        for path in ("/", "/css/deep.css", "/css/loop.css", "/?v=1", "/css/deep.css?v=1"):
            st, _, h = self.req("GET", path)
            self.assertEqual((st, h["Cache-Control"]), (200, "no-store"), path)
        self.assertFalse(hasattr(S, "CACHED_ASSETS"))

    def test_api_requires_key_and_revoke_gives_401(self):
        self.assertEqual(self.req("GET", "/api/changes")[0], 401)
        dev = self.pair("폰")
        k = {"X-Device-Key": dev["device_key"]}
        self.assertEqual(self.req("GET", "/api/changes", headers=k)[0], 200)
        st, body, _ = self.req("GET", "/api/devices", headers=k)
        self.assertEqual(json.loads(body)["devices"][0]["name"], "폰")
        self.assertEqual(self.req("DELETE", "/api/devices?id=" + dev["device_id"], headers=k)[0], 200)
        self.assertEqual(self.req("GET", "/api/changes", headers=k)[0], 401)

    def test_pair_wrong_code_403_and_code_is_one_time(self):
        code = self.backend.new_code()
        body = json.dumps({"code": code, "name": "a"}).encode()
        self.assertEqual(self.req("POST", "/api/pair", body)[0], 200)
        self.assertEqual(self.req("POST", "/api/pair", body)[0], 403)

    def test_put_conflict_is_409(self):
        k = {"X-Device-Key": self.pair()["device_key"], "X-Meta": META}
        st, body, _ = self.req("PUT", f"/api/file?id={FID}&base=0", b"x", {**k, "X-Hmac": H1})
        self.assertEqual(st, 200)
        st, body, _ = self.req("PUT", f"/api/file?id={FID}&base=0", b"y", {**k, "X-Hmac": H2})
        self.assertEqual(st, 409)
        self.assertEqual(json.loads(body)["status"], "conflict")

    def test_big_roundtrip_range_streaming_and_old_app_view(self):
        """20MB 넘는 암호문: 시작 → 조각 → 끝내기 → 범위로 읽기. X-Big 없는 옛 앱에는 목록·내려받기에서 감춘다"""
        k = {"X-Device-Key": self.pair()["device_key"]}
        data = big_cipher(b"q")
        st, body, _ = self.req("POST", f"/api/upload?id={FID}&base=0", None, {**k, "X-Meta": META, "X-Hmac": H1, "X-Size": str(len(data))})
        self.assertEqual(st, 200, body)
        up = json.loads(body)
        self.assertEqual((up["status"], up["offset"]), ("upload", 0))
        for at in range(0, len(data), 4 * 1024 * 1024):
            st, body, _ = self.req("PUT", f"/api/upload?upload={up['upload']}&offset={at}", data[at:at + 4 * 1024 * 1024], k)
            self.assertEqual(st, 200, body)
        st, body, _ = self.req("PUT", f"/api/upload?upload={up['upload']}&offset=1", b"z", k)
        self.assertEqual((st, json.loads(body)["offset"]), (409, len(data)))
        self.assertEqual(self.req("GET", "/api/changes?since=0", None, {**k, "X-Big": "1"})[0], 200)
        st, body, _ = self.req("POST", f"/api/upload/finish?upload={up['upload']}", None, k)
        self.assertEqual((st, json.loads(body)["status"]), (200, "ok"))
        big = {**k, "X-Big": "1"}
        self.assertEqual(len(json.loads(self.req("GET", "/api/changes?since=0", None, big)[1])["entries"]), 1)
        self.assertEqual(json.loads(self.req("GET", "/api/changes?since=0", None, k)[1])["entries"], [])  # 옛 앱
        st, body, h = self.req("GET", f"/api/file?id={FID}", None, {**big, "Range": "bytes=10-19"})
        self.assertEqual((st, body, h["Content-Range"]), (206, data[10:20], f"bytes 10-19/{len(data)}"))
        st, body, h = self.req("GET", f"/api/file?id={FID}", None, {**big, "Range": f"bytes={len(data) - 5}-"})
        self.assertEqual((st, body), (206, data[-5:]))
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, {**big, "Range": f"bytes={len(data)}-"})[0], 416)
        st, body, _ = self.req("GET", f"/api/file?id={FID}", None, big)
        self.assertEqual((st, len(body)), (200, len(data)))
        st, body, h = self.req("GET", f"/api/file?id={FID}", None, k)  # 옛 앱: 통째로 보내지 않는다
        self.assertEqual((st, body), (200, b""))
        e = json.loads(self.req("GET", f"/api/entry?id={FID}", None, k)[1])["entry"]
        self.assertEqual((e["size"], e["hmac"]), (len(data), H1))
        self.assertEqual(self.req("GET", f"/api/entry?id={FID2}", None, k)[0], 404)
        self.assertEqual(self.req("PUT", f"/api/upload?upload={'0' * 32}&offset=0", b"z", k)[0], 404)

    def test_big_upload_abort_and_delete_with_meta_listed(self):
        k = {"X-Device-Key": self.pair()["device_key"]}
        data = big_cipher()
        st, body, _ = self.req("POST", f"/api/upload?id={FID}&base=0", None, {**k, "X-Meta": META, "X-Hmac": H1, "X-Size": str(len(data))})
        up = json.loads(body)["upload"]
        self.assertEqual(self.req("DELETE", f"/api/upload?upload={up}", None, k)[0], 200)
        self.assertEqual(self.req("PUT", f"/api/upload?upload={up}&offset=0", b"z", k)[0], 404)
        v = json.loads(self.req("PUT", f"/api/file?id={FID2}&base=0", b"x", {**k, "X-Meta": META, "X-Hmac": H2})[1])["entry"]["version"]
        meta2 = base64.b64encode(b"\x01" + b"y" * 40).decode()
        self.assertEqual(self.req("DELETE", f"/api/file?id={FID2}&base={v}", None, {**k, "X-Meta": meta2})[0], 200)
        files = json.loads(self.req("GET", "/api/deleted", None, k)[1])["files"]
        self.assertEqual([(f["id"], f["meta"], f["version"]) for f in files], [(FID2, meta2, v)])
        hist = json.loads(self.req("GET", f"/api/history?id={FID2}", None, k)[1])["versions"]
        self.assertEqual([(x["device"], x["meta"]) for x in hist], [("기기", meta2), ("기기", META)])

    def test_pair_code_only_loopback_and_returns_code(self):
        st, body, _ = self.req("POST", "/api/pair-code")
        self.assertEqual(st, 200)
        self.assertRegex(json.loads(body)["code"], r"^\d{6}$")

    def test_pair_code_refused_through_local_proxy(self):
        st, _, _ = self.req("POST", "/api/pair-code", None, {"X-Forwarded-For": "100.64.0.9"})
        self.assertEqual(st, 403)

    def test_pair_code_checks_host_and_origin(self):
        """R0625 지적 1: 접속 주소가 루프백이어도 DNS 되묶기 페이지는 Host 가 자기 이름이고 브라우저가 Origin 을 붙인다 — 루프백 이름이 아니면 거절"""
        p = self.backend.port
        ok = [
            (f"127.0.0.1:{p}", None), ("127.0.0.1", None), (f"localhost:{p}", None), (f"LocalHost:{p}", None), (f"[::1]:{p}", None), ("[::1]", None),
            (f"127.0.0.1:{p}", f"http://127.0.0.1:{p}"), (f"localhost:{p}", f"http://localhost:{p}"), (f"127.0.0.1:{p}", "http://[::1]:3000"),
            (f"127.0.0.1:{p}", "http://localhost"),
        ]
        bad = [
            (f"evil.example:{p}", None), ("evil.example", None), ("127.0.0.1.evil.example", None), (f"localhost.evil.example:{p}", None),
            (f"127.0.0.1:{p}@evil.example", None), ("[::1", None), (f"127.0.0.1:{p}x", None), ("", None),
            (f"evil.example:{p}", f"http://evil.example:{p}"), (f"127.0.0.1:{p}", "http://evil.example"), (f"127.0.0.1:{p}", "null"),
            (f"127.0.0.1:{p}", "http://127.0.0.1.evil.example"), (f"127.0.0.1:{p}", "http://127.0.0.1@evil.example"), (f"127.0.0.1:{p}", ""),
            (f"127.0.0.1:{p}", "file://"), (f"127.0.0.1:{p}", "chrome-extension://abc"),
        ]
        for host, origin in ok + bad:
            h = {"Host": host}
            if origin is not None:
                h["Origin"] = origin
            st, body, _ = self.req("POST", "/api/pair-code", None, h)
            want = 200 if (host, origin) in ok else 403
            self.assertEqual(st, want, (host, origin, body))
        # Host 머리글이 아예 없는 요청(HTTP/1.1 이 요구하지만 파이썬 서버는 받는다)도 거절
        with socket.create_connection(self.server_address, timeout=5) as c:
            c.sendall(b"POST /api/pair-code HTTP/1.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            self.assertEqual(c.recv(65536).split(b"\r\n")[0], b"HTTP/1.1 403 Forbidden")


class BodyLengthTests(HttpCase):
    """결함 찾기 2026-11-19: 음수 Content-Length 가 상한을 지나 끝없이 읽던 것, 인증 전 /api/pair 의 큰 본문, Nagle 지연"""

    def raw(self, head: bytes) -> bytes:
        """머리만 보내고(본문 없음) 답 첫 줄을 받는다. 서버가 본문을 기다리면 시간 초과"""
        with socket.create_connection(self.server_address, timeout=5) as c:
            c.sendall(head)
            try:
                return c.recv(65536).split(b"\r\n")[0]
            except socket.timeout:
                return b"timeout"

    def test_negative_length_is_400_without_reading(self):
        self.assertEqual(self.raw(b"POST /api/pair HTTP/1.1\r\nHost: x\r\nContent-Length: -1\r\n\r\n"), b"HTTP/1.1 400 Bad Request")
        k = self.pair()["device_key"].encode()
        self.assertEqual(self.raw(b"PUT /api/file?id=" + FID.encode() + b"&base=0 HTTP/1.1\r\nHost: x\r\nX-Device-Key: " + k
                                  + b"\r\nContent-Length: -5\r\n\r\n"), b"HTTP/1.1 400 Bad Request")

    def test_pair_body_cap_before_auth(self):
        # 등록 본문은 {"code": 6자리, "name": 32자 이하} — 1MiB 를 말하면 받지 않고 바로 400
        self.assertEqual(self.raw(b"POST /api/pair HTTP/1.1\r\nHost: x\r\nContent-Length: 1048576\r\n\r\n"), b"HTTP/1.1 400 Bad Request")
        self.assertEqual(self.pair("폰")["name"], "폰")

    def test_keepalive_requests_have_no_nagle_delay(self):
        # Nagle + 지연 ACK 이면 한 연결의 요청마다 루프백 21~42ms(재현 rv-nagle) — 20개면 0.4초 넘음
        import http.client
        c = http.client.HTTPConnection(*self.server_address, timeout=5)
        t0 = time.perf_counter()
        for _ in range(20):
            c.request("GET", "/api/info")
            self.assertEqual(c.getresponse().read()[:1], b"{")
        c.close()
        self.assertLess(time.perf_counter() - t0, 0.3)


class RateLimitTests(HttpCase):
    rate = (0.001, 5)

    def test_429_after_burst(self):
        codes = [self.req("GET", "/api/info")[0] for _ in range(8)]
        self.assertEqual(codes[:5], [200] * 5)
        self.assertIn(429, codes[5:])

    def test_429_says_when_to_retry(self):
        for _ in range(6):
            st, _, h = self.req("GET", "/api/info")
        # 토큰 하나가 차는 데 1/0.001 = 1000초(시험이 도는 사이 조금 찬 몫만 줄어든다)
        self.assertEqual(st, 429)
        self.assertIn(int(h.get("Retry-After", "0")), range(990, 1001))


@unittest.skipUnless(NODE, "node 가 없어 종단간 시험을 건너뜀")
class EndToEndTests(HttpCase):
    def test_two_devices_e2e_and_no_plaintext_on_server(self):
        a = self.pair("A기기")["device_key"]
        b = self.pair("B기기")["device_key"]
        r = subprocess.run([NODE, str(HERE / "js" / "e2e_sync.mjs"), self.url, a, b],
                           capture_output=True, text=True, encoding="utf-8", timeout=300)
        print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-2000:])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        # 서버 저장 폴더 전체에 평문 표식·파일 이름이 없어야 한다
        needles = ["PLAINTEXT-MARKER", "가나다", "노트", "충돌", "같은 이름", "고침"]
        files = [p for p in (self.tmp / "data").rglob("*") if p.is_file()]
        self.assertGreater(len(files), 5)
        for p in files:
            raw = p.read_bytes()
            for n in needles:
                self.assertNotIn(n.encode("utf-8"), raw, f"{p.name} 에 평문 '{n}'")
            if p.suffix == ".json":
                txt = raw.decode("utf-8")
                for n in needles:
                    self.assertNotIn(n, txt)
                    self.assertNotIn(json.dumps(n)[1:-1], txt)


@unittest.skipUnless(NODE, "node 가 없어 종단간 시험을 건너뜀")
class EndToEndBigTests(HttpCase):
    def test_big_file_deleted_restore_and_device_names_e2e(self):
        a = self.pair("A기기")["device_key"]
        b = self.pair("B기기")["device_key"]
        r = subprocess.run([NODE, str(HERE / "js" / "e2e_big.mjs"), self.url, a, b],
                           capture_output=True, text=True, encoding="utf-8", timeout=300)
        print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-2000:])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(list((self.tmp / "data" / "uploads").iterdir()), [])
        for p in (self.tmp / "data").rglob("*"):  # 큰 암호문 포함, 서버 폴더 어디에도 평문 표식이 없어야
            if p.is_file():
                self.assertEqual(p.read_bytes().find(b"BIG-PLAINTEXT-MARKER"), -1, p.name)


AGENT = ROOT / "scripts" / "agent_sync.mjs"
AGENT_PASS = "에이전트 시험 암호 ✓ 1234"  # tests/js/e2e_agent.mjs 의 PASS 와 같아야 한다


@unittest.skipUnless(NODE, "node 가 없어 종단간 시험을 건너뜀")
class EndToEndAgentTests(HttpCase):
    """화면 없는 동기화 도구(scripts/agent_sync.mjs): 열쇠를 가진 기기 하나로 붙어 볼트를 평문 폴더로 받고 고친 것을 올린다."""

    def node(self, *args):
        return subprocess.run([NODE, *map(str, args)], capture_output=True, text=True, encoding="utf-8", timeout=300, stdin=subprocess.DEVNULL)

    def e2e(self, work, key, *extra):
        r = self.node(HERE / "js" / "e2e_agent.mjs", self.url, key, work, *extra)
        print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-2000:])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_agent_e2e_and_no_plaintext_on_server(self):
        a = self.pair("A기기")["device_key"]
        work = self.tmp / "agent"
        work.mkdir()
        self.e2e(work, a, "no-vault")  # 볼트 머리가 아직 없을 때
        self.e2e(work, a)
        needles = ["AGENT-PLAINTEXT-MARKER", "하위 폴더", "새 이름", "한글 이름", "새글", "A가만듦", "로컬만", "병합", "디스크에서"]
        files = [p for p in (self.tmp / "data").rglob("*") if p.is_file()]
        self.assertGreater(len(files), 5)
        for p in files:
            raw = p.read_bytes()
            for n in needles:
                self.assertNotIn(n.encode("utf-8"), raw, f"{p.name} 에 평문 '{n}'")

    def test_agent_cli_refuses_without_terminal_and_has_no_password_path(self):
        h, v = self.tmp / "h", self.tmp / "v"
        r = self.node(AGENT, "enroll", "--server", self.url, "--name", "서버PC", "--home", h, "--vault", v)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("터미널", r.stderr)
        self.assertFalse(h.exists() or v.exists(), "암호를 받을 수 없으면 아무것도 만들지 않는다")
        for bad in (["--password", "x"], ["--pass-file", "x"]):
            r = self.node(AGENT, "enroll", "--server", self.url, "--name", "서버PC", "--home", h, *bad)
            self.assertEqual(r.returncode, 2, r.stderr)
        r = self.node(AGENT, "sync", "--home", h)
        self.assertEqual((r.returncode, h.exists()), (1, False), r.stderr)
        r = self.node(AGENT, "status", "--home", h)
        self.assertEqual(r.returncode, 0)
        self.assertIn("등록: 아니요", r.stdout)
        self.assertIn("열쇠: 없음", r.stdout)

    def test_agent_cli_asks_hidden_password_on_terminal_then_syncs(self):
        try:
            import pty
            import select
            import termios
        except ImportError:
            self.skipTest("pty 가 없는 환경")
        a = self.pair("A기기")["device_key"]
        work = self.tmp / "agent"
        work.mkdir()
        self.e2e(work, a)  # 볼트 암호를 정하고 올려 둔다(이 도구용 상태 폴더는 따로)
        h, v = self.tmp / "h2", self.tmp / "v2"
        master, slave = pty.openpty()
        p = subprocess.Popen([NODE, str(AGENT), "enroll", "--server", self.url, "--name", "서버PC", "--home", str(h), "--vault", str(v)],
                             stdin=slave, stdout=slave, stderr=slave, close_fds=True)
        os.close(slave)
        out, sent, end = b"", False, time.time() + 90
        while time.time() < end:
            if select.select([master], [], [], 0.2)[0]:
                try:
                    chunk = os.read(master, 4096)
                except OSError:
                    break
                if not chunk:
                    break
                out += chunk
            elif p.poll() is not None:
                break
            # 물음 글이 나온 뒤에도 되울림(ECHO)이 꺼질 때까지 기다렸다 보낸다 — 물음 글만 보고 보내면 그 사이에 커널이 되울려 가끔 실패했다(2026-11-22 5번 중 2번)
            if not sent and "볼트 암호".encode() in out and not termios.tcgetattr(master)[3] & termios.ECHO:
                os.write(master, AGENT_PASS.encode() + b"\r")
                sent = True
        p.wait(timeout=60)
        os.close(master)
        text = out.decode("utf-8", "replace")
        self.assertEqual(p.returncode, 0, text)
        self.assertTrue(sent, text)
        self.assertNotIn(AGENT_PASS, text, "암호가 화면에 되울리면 안 된다")
        self.assertEqual((h / "key").stat().st_size, 64)
        self.assertEqual((h / "key").stat().st_mode & 0o777, 0o600)
        r = self.node(AGENT, "sync", "--home", h)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(r.stdout.strip(), r"^받음 \d+ · 올림 0 · 충돌 0 · 건너뜀 0$")
        self.assertTrue((v / "노트.md").is_file())
        r = self.node(AGENT, "status", "--home", h)
        self.assertRegex(r.stdout, r"등록: 예\(서버PC, .+\)\n열쇠: 있음\n마지막 동기화: \d{4}-\d{2}-\d{2} \d{2}:\d{2}\n기록된 파일: \d+")


@unittest.skipIf(BIN, "Rust 서버는 HTTPS 를 직접 처리하지 않는다(앞단 tailscale serve) — cert_file 거절은 server 의 cargo test 가 본다")
@unittest.skipUnless(shutil.which("openssl"), "openssl 이 없어 HTTPS 시험을 건너뜀")
class HttpsTests(TempDirCase):
    def test_https_serves_and_insecure_lan_refused(self):
        cert, key = self.tmp / "c.pem", self.tmp / "k.pem"
        r = subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                            "-subj", "/CN=localhost", "-keyout", str(key), "-out", str(cert)],
                           capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        cfg = {"data_path": str(self.tmp / "data"), "host": "127.0.0.1", "port": 0,
               "cert_file": str(cert), "key_file": str(key), "history_days": 30}
        httpd, store, pairing = S.build_server(cfg, announce=lambda m: None)
        t = threading.Thread(target=httpd.serve_forever, daemon=True)
        t.start()
        try:
            ctx = ssl.create_default_context()
            ctx.check_hostname = False
            ctx.verify_mode = ssl.CERT_NONE
            url = f"https://127.0.0.1:{httpd.server_address[1]}/api/info"
            with urllib.request.urlopen(url, context=ctx, timeout=10) as res:
                self.assertEqual(res.status, 200)
        finally:
            httpd.shutdown()
            httpd.server_close()
            store.close()
        with self.assertRaises(SystemExit):
            S.build_server({**cfg, "host": "0.0.0.0", "cert_file": "", "key_file": ""}, announce=lambda m: None)


class OldAgentKeysTests(HttpCase):
    """옛 서버 쪽 도우미(R0657 에 걷음)의 설정 키가 남은 설정 파일로도 서버가 뜨고, /api/agent/* 는 없는 api(404)"""

    def test_config_with_agent_keys_boots(self):
        old = {"data_path": str(self.tmp / "old-data"), "host": "127.0.0.1", "port": 0, "history_days": 30,
               "agent_vault_path": "/표본/볼트", "agent_model": "opus[1m]", "agent_timeout": 4, "claude_command": ["표본-claude"],
               "agent_presync_command": ["표본-sync"]}
        f = self.tmp / "old-cfg.json"
        f.write_text(json.dumps(old), "utf-8")
        httpd, store, _ = S.build_server(S.load_config(f), announce=lambda m: None)
        t = threading.Thread(target=httpd.serve_forever, daemon=True)
        t.start()
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{httpd.server_address[1]}/api/info", timeout=10) as res:
                self.assertEqual(res.status, 200)
        finally:
            httpd.shutdown()
            httpd.server_close()
            store.close()

    def test_agent_paths_are_404(self):
        key = self.pair()["device_key"]
        for method, path, body in [("GET", "/api/agent/status", None), ("GET", "/api/agent/proposals", None), ("POST", "/api/agent/run", b'{"prompt":"x"}')]:
            st, _, _ = self.req(method, path, body, {"X-Device-Key": key})
            self.assertEqual(st, 404, (method, path))


# 개인 서버 통로 계약 시험(R0609) — 새 파일 tests/test_server_parity.py
from tests.test_server_parity import BigUploadContractTests, ChangesHistoryDeletedTests, EndToEndParityTests, OldAppCompatTests, OldStateUpgradeTests, RangeContractTests, RetentionTests, ServerMemoryTests, UploadFixTests  # noqa: E402,F401


if __name__ == "__main__":
    unittest.main()
