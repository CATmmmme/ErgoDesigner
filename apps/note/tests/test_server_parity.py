"""개인 서버 통로 계약 시험(R0609): 20MB 넘는 파일 올리기·받기, 판 보존 365일, 지운 파일 목록, 판 기록 기기 이름, 옛 판 앱 호환, 서버 메모리.

기대값은 구현이 아니라 계약(SPEC.md 2절 '서버 통로(R0609)')에서 뽑았다. 서버는 실제 HTTP 로 띄운다(시계만 주입).
번호는 지시서 '잴 것' 번호 — 7~9 중 클라이언트 왕복은 tests/js/e2e_parity.mjs(아래 EndToEndParityTests 가 돌린다).
"""
from __future__ import annotations

import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import unittest.mock
import urllib.error
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))

import sync_server as S  # noqa: E402
from tests.server_backend import BIN, big_cipher, free_port, make_backend  # noqa: E402  (ERGO_SERVER_BIN 이 있으면 Rust 서버를 띄운다)

NODE = shutil.which("node")
FID, FID2, FID3 = "a" * 64, "b" * 64, "c" * 64
META = base64.b64encode(b"\x01" + b"x" * 40).decode()
H1, H2, H3 = "1" * 64, "2" * 64, "3" * 64
MIB = 1024 * 1024
PIECE = 4 * MIB
DAY = 86400


class Clock:
    def __init__(self, t=None):
        self.t = time.time() if t is None else t

    def __call__(self):
        return self.t


class ServerCase(unittest.TestCase):
    clock_cls = Clock

    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-parity-"))
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)
        self.backend = make_backend(self.tmp, clock=Clock(), rate=(10000, 100000))
        self.addCleanup(self.backend.close)
        self.clock = self.backend.clock

    @property
    def url(self):
        return self.backend.url

    def device(self, name):
        return {"X-Device-Key": self.backend.add_device(name)}

    def assert_ulock_keys(self, keys):
        """올리기 잠금 표(파이썬 내부)의 열쇠 — Rust 서버는 안쪽을 볼 수 없어 건너뛴다(server/src/store.rs 의 #[test] 가 본다)"""
        u = self.backend.ulocks()
        if u is not None:
            self.assertEqual(sorted(u), sorted(keys))

    def req(self, method, path, body=None, headers=None):
        r = urllib.request.Request(self.url + path, data=body, method=method, headers=headers or {})
        try:
            with urllib.request.urlopen(r, timeout=30) as res:
                return res.status, res.read(), dict(res.headers)
        except urllib.error.HTTPError as e:
            return e.code, e.read(), dict(e.headers)

    def jreq(self, *a, **k):
        st, body, h = self.req(*a, **k)
        return st, (json.loads(body) if body[:1] in (b"{", b"[") else body), h

    # --- 큰 파일 올리기 도구
    def start_upload(self, key, data, fid=FID, base=0, hmac=H1, meta=META, size=None):
        return self.jreq("POST", f"/api/upload?id={fid}&base={base}", None,
                         {**key, "X-Meta": meta, "X-Hmac": hmac, "X-Size": str(len(data) if size is None else size)})

    def send(self, key, up, data, start=0, stop=None):
        stop = len(data) if stop is None else stop
        for at in range(start, stop, PIECE):
            st, body, _ = self.jreq("PUT", f"/api/upload?upload={up}&offset={at}", data[at:min(at + PIECE, stop)], key)
            self.assertEqual(st, 200, body)

    def finish(self, key, up):
        return self.jreq("POST", f"/api/upload/finish?upload={up}", None, key)

    def upload(self, key, data, **kw):
        st, r, _ = self.start_upload(key, data, **kw)
        self.assertEqual(st, 200, r)
        if r["status"] != "upload":
            return st, r
        self.send(key, r["upload"], data)
        st, r, _ = self.finish(key, r["upload"])
        return st, r

    def uploads_left(self):
        d = self.tmp / "data" / "uploads"
        return sorted(p.name for p in d.iterdir()) if d.is_dir() else []

    def changes(self, key, big=True):
        return self.jreq("GET", "/api/changes?since=0", None, {**key, **({"X-Big": "1"} if big else {})})[1]["entries"]

    def history(self, key, fid=FID, big=True):
        return self.jreq("GET", f"/api/history?id={fid}", None, {**key, **({"X-Big": "1"} if big else {})})[1]["versions"]


class BigUploadContractTests(ServerCase):
    def test_1_big_version_invisible_until_finish_then_visible(self):
        k = self.device("A")
        data = big_cipher()
        st, r, _ = self.start_upload(k, data)
        self.assertEqual((st, r["status"], r["offset"]), (200, "upload", 0))
        self.send(k, r["upload"], data)  # 바이트는 다 갔지만 끝내기 전
        big = {**k, "X-Big": "1"}
        self.assertEqual(self.changes(k), [])
        self.assertEqual(self.history(k), [])
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, big)[0], 404)
        self.assertEqual(self.req("GET", f"/api/entry?id={FID}", None, big)[0], 404)
        st, done, _ = self.finish(k, r["upload"])
        self.assertEqual((st, done["status"]), (200, "ok"))
        self.assertEqual([e["id"] for e in self.changes(k, big=True)], [FID])
        self.assertEqual(len(self.history(k)), 1)
        st, body, _ = self.req("GET", f"/api/file?id={FID}", None, big)
        self.assertEqual((st, body == data), (200, True))

    def test_1b_same_content_returns_same_and_finish_same(self):
        k = self.device("A")
        data = big_cipher()
        st, r = self.upload(k, data)
        self.assertEqual(r["status"], "ok")
        st, r, _ = self.start_upload(k, data, base=0)
        self.assertEqual((st, r["status"]), (200, "same"))
        self.assertEqual(r["entry"]["hmac"], H1)

    def test_2_other_device_newer_version_wins_finish_is_409_head_untouched(self):
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, r, _ = self.start_upload(a, data, base=0, hmac=H1)
        self.send(a, r["upload"], data)
        st, put, _ = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"B-small", {**b, "X-Meta": META, "X-Hmac": H3})
        self.assertEqual(st, 200, put)
        st, fin, _ = self.finish(a, r["upload"])
        self.assertEqual(st, 409)
        self.assertEqual(fin["status"], "conflict")
        self.assertEqual(fin["current"]["hmac"], H3)
        head = self.jreq("GET", f"/api/entry?id={FID}", None, a)[1]["entry"]
        self.assertEqual((head["hmac"], head["version"]), (H3, put["entry"]["version"]))
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, {**a, "X-Big": "1"})[1], b"B-small")
        self.assertEqual(len(self.history(a)), 1)  # 큰 판은 사슬에 끼지 않았다
        self.assertEqual(self.uploads_left(), [])

    def test_2b_conflict_at_start_when_base_differs(self):
        a, b = self.device("A"), self.device("B")
        v1 = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"x", {**b, "X-Meta": META, "X-Hmac": H3})[1]["entry"]["version"]
        st, r, _ = self.start_upload(a, big_cipher(), base=0, hmac=H1)
        self.assertEqual((st, r["status"], r["current"]["version"]), (409, "conflict", v1))

    def test_3_short_declared_size_is_rejected_and_makes_no_version(self):
        k = self.device("A")
        data = big_cipher()
        st, r, _ = self.start_upload(k, data)
        self.send(k, r["upload"], data, stop=len(data) - 10)  # 선언보다 10 바이트 짧게
        st, body, _ = self.finish(k, r["upload"])
        self.assertEqual(st, 400, body)
        self.assertEqual(self.changes(k), [])
        self.assertEqual(self.history(k), [])

    def test_3_long_piece_beyond_declared_size_is_rejected_and_makes_no_version(self):
        k = self.device("A")
        data = big_cipher()
        st, r, _ = self.start_upload(k, data)
        self.send(k, r["upload"], data, stop=len(data) - 10)
        st, body, _ = self.jreq("PUT", f"/api/upload?upload={r['upload']}&offset={len(data) - 10}", b"z" * 20, k)  # 선언보다 10 바이트 길게
        self.assertEqual(st, 400, body)
        st, body, _ = self.finish(k, r["upload"])
        self.assertEqual(st, 400, body)  # 짧은 채로 끝내기 거절
        self.assertEqual(self.changes(k), [])
        self.assertEqual(self.history(k), [])
        # 이미 다 받은 뒤 더 보내도 거절, 선언한 길이만 판이 된다
        k2 = self.device("B")
        st, r, _ = self.start_upload(k2, data, fid=FID2)
        self.send(k2, r["upload"], data)
        self.assertEqual(self.jreq("PUT", f"/api/upload?upload={r['upload']}&offset={len(data)}", b"z", k2)[0], 400)
        st, fin, _ = self.finish(k2, r["upload"])
        self.assertEqual((st, fin["entry"]["size"]), (200, len(data)))

    def test_3_wrong_format_first_byte_is_rejected(self):
        k = self.device("A")
        data = big_cipher(first=1)  # 작은 파일 형식 머리(1)
        st, r, _ = self.start_upload(k, data)
        self.assertEqual(st, 200, r)
        self.send(k, r["upload"], data)
        st, body, _ = self.finish(k, r["upload"])
        self.assertEqual(st, 400, body)
        self.assertEqual(self.changes(k), [])
        self.assertEqual(self.history(k), [])
        self.assertEqual(self.uploads_left(), [])

    def test_3_declared_size_that_is_not_big_form_is_rejected_at_start(self):
        k = self.device("A")
        data = big_cipher()
        for bad in (1000, 20 * MIB, 1 + 3 * (8 * MIB + 28) + 10, 0):  # 작은 크기 · 20MB 이하 · 조각 형식에 없는 길이 · 0
            st, r, _ = self.start_upload(k, data, size=bad)
            self.assertEqual(st, 400, (bad, r))

    def test_4_other_device_cannot_touch_my_upload(self):
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, r, _ = self.start_upload(a, data)
        up = r["upload"]
        self.send(a, up, data, stop=PIECE)
        for method, path, body in (("PUT", f"/api/upload?upload={up}&offset={PIECE}", b"evil"),
                                   ("POST", f"/api/upload/finish?upload={up}", None),
                                   ("DELETE", f"/api/upload?upload={up}", None)):
            st, _, _ = self.req(method, path, body, b)
            self.assertIn(st, (403, 404), (method, st))
        st, _, _ = self.req("PUT", f"/api/upload?upload={up}&offset={PIECE}", b"evil", {})  # 키 없음
        self.assertEqual(st, 401)
        # 남이 건드려도 내 올리기는 그대로 — 이어서 끝낼 수 있고 바이트가 같다
        self.send(a, up, data, start=PIECE)
        self.assertEqual(self.finish(a, up)[1]["status"], "ok")
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, {**a, "X-Big": "1"})[1] == data, True)

    def test_5_abort_leaves_nothing_in_uploads(self):
        k = self.device("A")
        data = big_cipher()
        st, r, _ = self.start_upload(k, data)
        self.send(k, r["upload"], data, stop=PIECE)
        self.assertNotEqual(self.uploads_left(), [])
        st, body, _ = self.jreq("DELETE", f"/api/upload?upload={r['upload']}", None, k)
        self.assertEqual((st, body), (200, {"aborted": True}))
        self.assertEqual(self.uploads_left(), [])
        self.assertEqual(self.req("PUT", f"/api/upload?upload={r['upload']}&offset=0", b"z", k)[0], 404)

    def test_5_stale_temp_after_24h_is_cleaned_but_23h_is_kept(self):
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, old, _ = self.start_upload(a, data, fid=FID)
        self.send(a, old["upload"], data, stop=PIECE)
        self.clock.t += 23 * 3600
        st, mid, _ = self.start_upload(b, data, fid=FID2)  # 새 올리기가 정리를 돌려도 23시간 된 것은 남는다
        self.assertEqual(len(self.uploads_left()), 4)
        self.assertEqual(self.jreq("PUT", f"/api/upload?upload={old['upload']}&offset={PIECE}", data[PIECE:2 * PIECE], a)[0], 200)
        self.clock.t += 2 * 3600  # 이제 둘 다 만진 지 25시간(서버는 임시 파일 수정 시각과 주입한 시계로 잰다)
        c = self.device("C")
        st, fresh, _ = self.start_upload(c, data, fid=FID3)
        self.assertEqual(st, 200, fresh)
        self.assertEqual(sorted(self.uploads_left()), sorted([f"{fresh['upload']}.json", f"{fresh['upload']}.part"]))
        self.assertEqual(self.req("PUT", f"/api/upload?upload={old['upload']}&offset={2 * PIECE}", b"z", a)[0], 404)

    def test_5_stale_temp_is_cleaned_on_server_start(self):
        k = self.device("A")
        st, r, _ = self.start_upload(k, big_cipher())
        self.assertNotEqual(self.uploads_left(), [])
        self.clock.t += S.UPLOAD_TTL + 60
        self.backend.restart()  # 서버를 다시 켠 것
        self.assertEqual(self.uploads_left(), [])


class RangeContractTests(ServerCase):
    def setUp(self):
        super().setUp()
        self.k = {**self.device("A"), "X-Big": "1"}
        self.data = big_cipher(seed=5)
        st, r = self.upload(self.k, self.data)
        self.assertEqual(r["status"], "ok")
        self.n = len(self.data)

    def rng(self, spec):
        return self.req("GET", f"/api/file?id={FID}", None, {**self.k, "Range": spec})

    def test_6_ranges_equal_original_bytes(self):
        n, d = self.n, self.data
        cases = {
            "bytes=0-0": (0, 0), "bytes=0-99": (0, 99), f"bytes={MIB - 10}-{MIB + 10}": (MIB - 10, MIB + 10),  # 1MiB 흘림 조각 경계
            f"bytes={PIECE - 1}-{PIECE}": (PIECE - 1, PIECE), f"bytes={n - 100}-{n - 1}": (n - 100, n - 1),
            f"bytes={n - 1}-{n - 1}": (n - 1, n - 1), f"bytes={n - 100}-": (n - 100, n - 1), "bytes=5-": (5, n - 1),
            "bytes=-100": (n - 100, n - 1), "bytes=-1": (n - 1, n - 1), f"bytes={n - 10}-{n + 5000}": (n - 10, n - 1),  # 끝을 넘기면 끝으로
        }
        for spec, (a, b) in cases.items():
            st, body, h = self.rng(spec)
            self.assertEqual(st, 206, spec)
            self.assertEqual(h["Content-Range"], f"bytes {a}-{b}/{n}", spec)
            self.assertEqual(len(body), b - a + 1, spec)
            self.assertEqual(body == d[a:b + 1], True, spec)

    def test_6_out_of_range_is_416(self):
        for spec in (f"bytes={self.n}-", f"bytes={self.n}-{self.n + 10}", f"bytes={self.n + 100}-{self.n + 200}", "bytes=10-5"):
            st, _, h = self.rng(spec)
            self.assertEqual(st, 416, spec)
            self.assertEqual(h.get("Content-Range"), f"bytes */{self.n}", spec)

    def test_6_no_range_gives_whole_file_and_old_version_range_works(self):
        st, body, h = self.req("GET", f"/api/file?id={FID}", None, self.k)
        self.assertEqual((st, body == self.data), (200, True))
        v1 = self.jreq("GET", f"/api/entry?id={FID}", None, self.k)[1]["entry"]["version"]
        new = big_cipher(seed=9)
        self.assertEqual(self.upload(self.k, new, base=v1, hmac=H2)[1]["status"], "ok")
        st, body, h = self.req("GET", f"/api/file?id={FID}&version={v1}", None, {**self.k, "Range": "bytes=100-199"})
        self.assertEqual((st, body == self.data[100:200]), (206, True))  # 옛 판도 범위로 받는다
        st, body, _ = self.req("GET", f"/api/file?id={FID}", None, {**self.k, "Range": "bytes=100-199"})
        self.assertEqual(body == new[100:200], True)


class ChangesHistoryDeletedTests(ServerCase):
    def test_9_history_has_device_name_and_meta_for_small_and_big(self):
        a, b = self.device("A기기"), self.device("B기기")
        m2 = base64.b64encode(b"\x01" + b"y" * 40).decode()
        v1 = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"one", {**a, "X-Meta": META, "X-Hmac": H1})[1]["entry"]["version"]
        v2 = self.jreq("PUT", f"/api/file?id={FID}&base={v1}", b"two", {**b, "X-Meta": m2, "X-Hmac": H2})[1]["entry"]["version"]
        h = self.history(a)
        self.assertEqual([(x["version"], x["device"], x["meta"]) for x in h], [(v2, "B기기", m2), (v1, "A기기", META)])
        st, r = self.upload(a, big_cipher(), fid=FID2, hmac=H3, meta=m2)
        h = self.history(b, FID2)
        self.assertEqual([(x["device"], x["meta"]) for x in h], [("A기기", m2)])
        v3 = r["entry"]["version"]
        self.assertEqual(self.upload(b, big_cipher(seed=3), fid=FID2, base=v3, hmac=H1, meta=META)[1]["status"], "ok")
        self.assertEqual([x["device"] for x in self.history(a, FID2)], ["B기기", "A기기"])

    def test_9_version_without_meta_shows_registered_device_name(self):
        a = self.device("서버등록이름")
        st, r, _ = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"legacy", {**a, "X-Hmac": H1})  # 옛 앱: 메타 헤더 없음
        self.assertEqual(st, 200, r)
        h = self.history(a)
        self.assertEqual(h[0]["device"], "서버등록이름")
        self.assertFalse(h[0]["meta"])

    def test_deleted_lists_newest_first_with_last_content_version_and_skips_never_had_content(self):
        a = self.device("A")
        v1 = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"one", {**a, "X-Meta": META, "X-Hmac": H1})[1]["entry"]["version"]
        v2 = self.jreq("PUT", f"/api/file?id={FID}&base={v1}", b"two", {**a, "X-Meta": META, "X-Hmac": H2})[1]["entry"]["version"]
        self.clock.t += 10
        w1 = self.jreq("PUT", f"/api/file?id={FID2}&base=0", b"w", {**a, "X-Meta": META, "X-Hmac": H3})[1]["entry"]["version"]
        self.assertEqual(self.jreq("GET", "/api/deleted", None, a)[1], {"files": []})
        self.assertEqual(self.req("DELETE", f"/api/file?id={FID}&base={v2}", None, a)[0], 200)
        self.clock.t += 10
        self.assertEqual(self.req("DELETE", f"/api/file?id={FID2}&base={w1}", None, a)[0], 200)
        self.assertEqual(self.req("DELETE", f"/api/file?id={FID3}&base=0", None, a)[0], 200)  # 한 번도 올린 적 없는 것
        files = self.jreq("GET", "/api/deleted", None, a)[1]["files"]
        self.assertEqual([(f["id"], f["version"]) for f in files], [(FID2, w1), (FID, v2)])  # 새로 지운 것 먼저, 마지막 내용 판
        self.assertTrue(all(f["meta"] and f["time"] > 0 for f in files))
        st, body, _ = self.req("GET", f"/api/file?id={FID}&version={v2}", None, a)
        self.assertEqual((st, body), (200, b"two"))
        # 되살리면(묘비 위에 쓰기) 목록에서 빠진다
        self.assertEqual(self.req("PUT", f"/api/file?id={FID}&base=0", b"two", {**a, "X-Meta": META, "X-Hmac": H2})[0], 200)
        self.assertEqual([f["id"] for f in self.jreq("GET", "/api/deleted", None, a)[1]["files"]], [FID2])

    def test_deleted_requires_key(self):
        self.assertEqual(self.req("GET", "/api/deleted")[0], 401)
        self.assertEqual(self.req("GET", "/api/history?id=" + FID)[0], 401)


class RetentionTests(ServerCase):
    def test_10_default_is_365_days_and_boundary_364_366(self):
        self.assertEqual(self.backend.history_days, 365)
        a = self.device("A")
        v1 = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"old", {**a, "X-Meta": META, "X-Hmac": H1})[1]["entry"]["version"]
        v2 = self.jreq("PUT", f"/api/file?id={FID}&base={v1}", b"new", {**a, "X-Meta": META, "X-Hmac": H2})[1]["entry"]["version"]
        t0 = self.clock.t
        self.clock.t = t0 + 364 * DAY
        self.assertEqual(self.backend.prune(), 0)
        self.assertEqual([x["version"] for x in self.history(a)], [v2, v1])
        self.assertEqual(self.req("GET", f"/api/file?id={FID}&version={v1}", None, a)[1], b"old")
        self.clock.t = t0 + 366 * DAY
        self.assertEqual(self.backend.prune(), 1)
        self.assertEqual([x["version"] for x in self.history(a)], [v2])
        self.assertEqual(self.req("GET", f"/api/file?id={FID}&version={v1}", None, a)[0], 404)
        self.assertFalse((self.tmp / "data" / "blobs" / FID[:2] / FID / f"{v1}.bin").exists())
        self.clock.t = t0 + 5000 * DAY  # 머리 판은 언제나 남는다
        self.assertEqual(self.backend.prune(), 0)
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, a)[1], b"new")
        self.assertEqual(self.history(a)[0]["version"], v2)

    def test_10_big_head_survives_prune_and_old_big_version_expires(self):
        a = self.device("A")
        d1, d2 = big_cipher(seed=1), big_cipher(seed=2)
        v1 = self.upload(a, d1, hmac=H1)[1]["entry"]["version"]
        self.assertEqual(self.upload(a, d2, base=v1, hmac=H2)[1]["status"], "ok")
        self.clock.t += 366 * DAY
        self.assertEqual(self.backend.prune(), 1)
        big = {**a, "X-Big": "1"}
        self.assertEqual(self.req("GET", f"/api/file?id={FID}&version={v1}", None, big)[0], 404)
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, big)[1] == d2, True)

    def test_10_deleted_entry_leaves_list_after_content_expires(self):
        a = self.device("A")
        v = self.jreq("PUT", f"/api/file?id={FID}&base=0", b"x", {**a, "X-Meta": META, "X-Hmac": H1})[1]["entry"]["version"]
        self.req("DELETE", f"/api/file?id={FID}&base={v}", None, a)
        self.clock.t += 364 * DAY
        self.backend.prune()
        self.assertEqual(len(self.jreq("GET", "/api/deleted", None, a)[1]["files"]), 1)
        self.clock.t += 2 * DAY
        self.backend.prune()
        self.assertEqual(self.jreq("GET", "/api/deleted", None, a)[1]["files"], [])


class OldAppCompatTests(ServerCase):
    def test_11_without_x_big_big_entries_hidden_small_untouched(self):
        k = self.device("A")
        small = self.jreq("PUT", f"/api/file?id={FID2}&base=0", b"small", {**k, "X-Meta": META, "X-Hmac": H2})[1]["entry"]
        self.assertEqual(self.upload(k, big_cipher(), fid=FID, hmac=H1)[1]["status"], "ok")
        old = self.jreq("GET", "/api/changes?since=0", None, k)[1]
        self.assertEqual([e["id"] for e in old["entries"]], [FID2])
        self.assertEqual(old["entries"][0], small)  # 작은 항목은 그대로
        new = self.jreq("GET", "/api/changes?since=0", None, {**k, "X-Big": "1"})[1]
        self.assertEqual(sorted(e["id"] for e in new["entries"]), sorted([FID, FID2]))
        self.assertEqual(old["cursor"], new["cursor"])
        st, body, _ = self.req("GET", f"/api/file?id={FID2}", None, k)
        self.assertEqual((st, body), (200, b"small"))
        for bad in ("0", "", "true", "yes"):  # '1' 만 능력 표시
            self.assertEqual([e["id"] for e in self.jreq("GET", "/api/changes?since=0", None, {**k, "X-Big": bad})[1]["entries"]], [FID2], bad)

    def test_11_without_x_big_big_file_get_does_not_stream_megabytes(self):
        k = self.device("A")
        data = big_cipher()
        self.assertEqual(self.upload(k, data)[1]["status"], "ok")
        for extra in ({}, {"Range": "bytes=0-99"}):
            st, body, h = self.req("GET", f"/api/file?id={FID}", None, {**k, **extra})
            self.assertEqual(st, 200)
            self.assertLess(len(body), 1024 * 1024)
            self.assertLess(int(h.get("Content-Length", "0")), 1024 * 1024)
        self.assertEqual(self.req("GET", f"/api/file?id={FID}&version=1", None, k)[0] in (200, 404), True)
        self.assertIsNone(self.history(k, big=False)[0]["hmac"])  # 옛 앱은 '되돌릴 수 없음'으로 본다
        self.assertEqual(self.history(k, big=True)[0]["hmac"], H1)

    def write_old_state(self, with_deleted=True):
        d = self.tmp / "data"
        now = int(self.clock.t * 1000)
        for ver in (2, 5, 7):
            (d / "blobs" / FID[:2] / FID).mkdir(parents=True, exist_ok=True)
            (d / "blobs" / FID[:2] / FID / f"{ver}.bin").write_bytes(f"v{ver}".encode())
        old = {"seq": 8, "files": {
            FID: {"version": 5, "deleted": False, "hmac": H2, "size": 2, "time": now, "meta": META, "device": "옛기기",
                  "history": [{"version": 2, "time": now - 1000, "size": 2, "deleted": False, "hmac": H1, "device": "옛기기"}]},
            FID2: {"version": 8, "deleted": True, "hmac": None, "size": 0, "time": now, "meta": META, "device": "옛기기",
                   "history": [{"version": 7, "time": now - 5, "size": 2, "deleted": False, "hmac": H3, "device": "옛기기"}]}}}
        if not with_deleted:
            del old["files"][FID2]
        (d / "blobs" / FID2[:2] / FID2).mkdir(parents=True, exist_ok=True)
        (d / "blobs" / FID2[:2] / FID2 / "7.bin").write_bytes(b"gone")
        (d / "state.json").write_text(json.dumps(old, indent=1, ensure_ascii=False), "utf-8")

    def test_11_old_state_json_is_read_as_is_over_http(self):
        self.backend.stop()
        self.write_old_state()
        self.backend.start()
        k = self.device("새로 등록")
        ch = self.jreq("GET", "/api/changes?since=0", None, {**k, "X-Big": "1"})[1]
        self.assertEqual((ch["cursor"], sorted((e["id"], e["version"]) for e in ch["entries"])), (8, [(FID, 5), (FID2, 8)]))
        self.assertEqual(self.req("GET", f"/api/file?id={FID}", None, k)[1], b"v5")
        self.assertEqual(self.req("GET", f"/api/file?id={FID}&version=2", None, k)[1], b"v2")
        h = self.history(k)
        self.assertEqual([(x["version"], x["device"], x["meta"]) for x in h], [(5, "옛기기", META), (2, "옛기기", None)])
        self.assertEqual(self.jreq("GET", "/api/deleted", None, k)[1]["files"][0]["version"], 7)
        # 옛 자료 위에 새 판을 쓰면 번호가 이어지고 기록에 meta 가 남는다
        st, put, _ = self.jreq("PUT", f"/api/file?id={FID}&base=5", b"v8", {**k, "X-Meta": META, "X-Hmac": H3})
        self.assertEqual((st, put["entry"]["version"]), (200, 9))
        self.assertEqual([x["version"] for x in self.history(k)], [9, 5, 2])
        self.assertEqual(self.history(k)[1]["meta"], META)
        state = json.loads((self.tmp / "data" / "state.json").read_text("utf-8"))
        self.assertEqual(state["seq"], 9)


class UploadFixTests(ServerCase):
    """Codex 1회차 결함(R0609): 동시 올리기 공간 겹쳐 셈 · 틀린 번호마다 잠금 누적 · 오래 올리는 세션 정보 삭제"""

    def fake_free(self, base):
        """디스크 여유 = 값 - 임시 폴더에 이미 쓴 바이트 (실제 디스크 고갈 없이 공간 부족을 흉내) — 서버가 보는 값을 바꾸는 손잡이는 backend 가 준다"""
        return self.backend.fake_free(base)

    def test_2_concurrent_starts_do_not_double_count_free_space(self):
        self.fake_free(S.MIN_FREE + 30 * MIB)  # 보존 1GiB 위 여유 30MiB — 21MiB 올리기 하나만 들어간다
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, first, _ = self.start_upload(a, data, fid=FID)
        self.assertEqual((st, first["status"]), (200, "upload"))
        st, second, _ = self.start_upload(b, data, fid=FID2)  # 첫째가 아직 한 바이트도 안 보냈어도 그 몫은 예약
        self.assertEqual(st, 507, second)
        self.assertEqual(sorted(self.uploads_left()), sorted([f"{first['upload']}.json", f"{first['upload']}.part"]))

    def test_2_piece_is_refused_507_and_temp_removed_when_free_space_ran_out(self):
        free = self.fake_free(S.MIN_FREE + 100 * MIB)
        k = self.device("A")
        data = big_cipher()
        st, r, _ = self.start_upload(k, data)
        self.assertEqual(st, 200, r)
        free.v = S.MIN_FREE + 5 * MIB  # 그사이 다른 것이 공간을 먹어 남은 몫을 못 채운다
        st, body, _ = self.jreq("PUT", f"/api/upload?upload={r['upload']}&offset=0", data[:65536], k)
        self.assertEqual(st, 507, body)
        self.assertEqual(self.uploads_left(), [])
        self.assert_ulock_keys([])

    def test_2_reservation_is_released_when_other_upload_ends(self):
        self.fake_free(S.MIN_FREE + 30 * MIB)
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, first, _ = self.start_upload(a, data, fid=FID)
        self.assertEqual(self.jreq("DELETE", f"/api/upload?upload={first['upload']}", None, a)[0], 200)
        self.assertEqual(self.start_upload(b, data, fid=FID2)[0], 200)

    def test_3_wrong_upload_numbers_leave_no_locks(self):
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, r, _ = self.start_upload(a, data)
        self.assert_ulock_keys([r["upload"]])
        bad = ["zz", "", "A" * 32, "0" * 31, "0" * 33] + [f"{i:032x}" for i in range(300)]
        for up in bad:
            self.assertIn(self.req("PUT", f"/api/upload?upload={up}&offset=0", b"x", a)[0], (400, 404), up)
            self.assertIn(self.req("POST", f"/api/upload/finish?upload={up}", None, a)[0], (400, 404), up)
            self.assertIn(self.req("DELETE", f"/api/upload?upload={up}", None, a)[0], (400, 404), up)
        self.assertEqual(self.req("PUT", f"/api/upload?upload={r['upload']}&offset=0", b"x", b)[0], 404)  # 남의 번호
        self.assertEqual(self.req("DELETE", f"/api/upload?upload={r['upload']}", None, b)[0], 404)
        self.assert_ulock_keys([r["upload"]])

    def test_3_lock_is_removed_when_session_ends_by_finish_abort_or_cleanup(self):
        a, b, c = self.device("A"), self.device("B"), self.device("C")
        data = big_cipher()
        self.assertEqual(self.upload(a, data, fid=FID)[1]["status"], "ok")  # 끝내기
        self.assert_ulock_keys([])
        st, r, _ = self.start_upload(b, data, fid=FID2)
        self.assertEqual(self.jreq("DELETE", f"/api/upload?upload={r['upload']}", None, b)[0], 200)  # 취소
        self.assert_ulock_keys([])
        st, r, _ = self.start_upload(c, data, fid=FID3)
        self.assert_ulock_keys([r["upload"]])
        self.clock.t += S.UPLOAD_TTL + 60
        self.backend.clean_uploads()  # 정리
        self.assertEqual(self.uploads_left(), [])
        self.assert_ulock_keys([])
        self.assertEqual(self.upload(c, data, fid=FID3)[1]["status"], "ok")  # 잠금을 뺀 뒤에도 같은 기기·파일로 다시 올릴 수 있다

    def test_4_upload_in_progress_for_over_24h_keeps_its_session(self):
        a, b = self.device("A"), self.device("B")
        data = big_cipher()
        st, old, _ = self.start_upload(a, data, fid=FID)
        self.clock.t += 20 * 3600
        self.assertEqual(self.jreq("PUT", f"/api/upload?upload={old['upload']}&offset=0", data[:PIECE], a)[0], 200)
        part = self.tmp / "data" / "uploads" / f"{old['upload']}.part"
        os.utime(part, (self.clock.t, self.clock.t))  # 서버는 주입한 시계와 파일 수정 시각을 견준다
        self.clock.t += 5 * 3600  # 시작한 지 25시간, 마지막 조각은 5시간 전
        st, other, _ = self.start_upload(b, data, fid=FID2)  # 정리가 도는 때
        self.assertEqual(st, 200, other)
        self.assertEqual(self.jreq("PUT", f"/api/upload?upload={old['upload']}&offset={PIECE}", data[PIECE:2 * PIECE], a)[0], 200)
        self.send(a, old["upload"], data, start=2 * PIECE)
        self.assertEqual(self.finish(a, old["upload"])[1]["status"], "ok")


class EndToEndParityTests(ServerCase):
    @unittest.skipUnless(NODE, "node 가 없어 종단간 시험을 건너뜀")
    def test_7_8_9_client_roundtrip_conflict_tamper_deleted_names(self):
        a = self.backend.add_device("A기기")
        b = self.backend.add_device("B기기")
        r = subprocess.run([NODE, str(HERE / "js" / "e2e_parity.mjs"), self.url, a, b],
                           capture_output=True, text=True, encoding="utf-8", timeout=600)
        print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-2000:])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(self.uploads_left(), [])


class OldStateUpgradeTests(ServerCase):
    @unittest.skipUnless(NODE, "node 가 없어 종단간 시험을 건너뜀")
    def test_1_state_from_old_app_pulls_hidden_big_files_once_without_redownload_or_conflicts(self):
        a = self.backend.add_device("A기기")
        x = self.backend.add_device("X기기")
        r = subprocess.run([NODE, str(HERE / "js" / "e2e_oldstate.mjs"), self.url, a, x],
                           capture_output=True, text=True, encoding="utf-8", timeout=600)
        print(r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr[-2000:])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


@unittest.skipUnless(sys.platform.startswith("linux"), "서버 최대 상주 메모리는 /proc 으로 읽어 리눅스에서만 잰다")
class ServerMemoryTests(unittest.TestCase):
    def test_12_64mib_upload_and_download_keep_server_peak_under_half_the_file(self):
        tmp = Path(tempfile.mkdtemp(prefix="odyssey-parity-mem-"))
        self.addCleanup(shutil.rmtree, tmp, ignore_errors=True)
        port = free_port()
        cfg = tmp / "c.json"
        cfg.write_text(json.dumps({"data_path": str(tmp / "data"), "host": "127.0.0.1", "port": port}), "utf-8")
        cmd = [BIN, "--config", str(cfg), "--web", str(ROOT / "web")] if BIN else [sys.executable, str(ROOT / "sync_server.py"), "--config", str(cfg)]
        proc = subprocess.Popen(cmd,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
        self.addCleanup(lambda: (proc.terminate(), proc.wait(10)))
        base = f"http://127.0.0.1:{port}"

        def req(method, path, body=None, headers=None, read=True):
            r = urllib.request.Request(base + path, data=body, method=method, headers=headers or {})
            with urllib.request.urlopen(r, timeout=60) as res:
                if not read:
                    n = 0
                    while chunk := res.read(MIB):
                        n += len(chunk)
                    return res.status, n
                return res.status, json.loads(res.read() or b"{}")

        for _ in range(100):
            try:
                req("GET", "/api/info")
                break
            except OSError:
                time.sleep(0.1)
        else:
            self.fail("서버가 안 떴어요")

        def hwm_kib():
            for line in Path(f"/proc/{proc.pid}/status").read_text().splitlines():
                if line.startswith("VmHWM:"):
                    return int(line.split()[1])
            self.fail("VmHWM 을 못 읽었어요")

        code = req("POST", "/api/pair-code")[1]["code"]
        key = {"X-Device-Key": req("POST", "/api/pair", json.dumps({"code": code, "name": "메모리"}).encode(), {"Content-Type": "application/json"})[1]["device_key"], "X-Big": "1"}
        plain = 64 * MIB + 3
        data = big_cipher(plain)
        self.assertGreaterEqual(len(data), 64 * MIB)
        st, up = req("POST", f"/api/upload?id={FID}&base=0", None, {**key, "X-Meta": META, "X-Hmac": H1, "X-Size": str(len(data))})
        self.assertEqual(up["status"], "upload")
        for at in range(0, len(data), PIECE):
            req("PUT", f"/api/upload?upload={up['upload']}&offset={at}", data[at:at + PIECE], key)
        self.assertEqual(req("POST", f"/api/upload/finish?upload={up['upload']}", None, key)[1]["status"], "ok")
        self.assertEqual(req("GET", f"/api/file?id={FID}", None, key, read=False), (200, len(data)))
        self.assertEqual(req("GET", f"/api/file?id={FID}", None, {**key, "Range": "bytes=0-9"}, read=False), (206, 10))
        peak = hwm_kib() * 1024
        print(f"서버 최대 상주 메모리 {peak / MIB:.1f} MiB (파일 {len(data) / MIB:.1f} MiB)")
        self.assertLessEqual(peak, len(data) // 2)


if __name__ == "__main__":
    unittest.main()
