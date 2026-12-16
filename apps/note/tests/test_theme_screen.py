"""밝게 테마 화면 시험(R0662): 머리 없는 Edge 로 주 화면·판·대화 상자를 어둡게·밝게로 캡처하고,
밝게에서 글자·아이콘 명암비(4.5:1, 큰 글자·아이콘 3:1)와 어두운 조각 남음을 재며, 밝게 화면에서도 인쇄·흰 종이·어두운 판
내보내기가 어둡게 화면과 같은지 비교한다. Edge 나 node 가 없으면 건너뛴다.

캡처 폴더: 환경변수 ERGO_THEME_OUT 를 주면 거기에 남기고, 없으면 임시 폴더에 찍은 뒤 지운다.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(ROOT))
from tests.server_backend import make_backend  # noqa: E402
from tests.test_screen import EDGE, NODE  # noqa: E402  (같은 Edge·node 찾기)


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 밝게 화면 시험을 건너뜀")
class ThemeScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-theme-screen-"))
        self.backend = make_backend(self.tmp)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_theme_screen(self):
        keep = os.environ.get("ERGO_THEME_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "theme_screen.mjs"), url, EDGE, str(out)],
                               capture_output=True, text=True, encoding="utf-8", timeout=600)
        except subprocess.TimeoutExpired as e:
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("theme_screen.mjs 600 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        print(f"theme_screen.mjs: {last}")
        if keep:
            (out / "theme_screen.log").write_text(r.stdout + r.stderr, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")
