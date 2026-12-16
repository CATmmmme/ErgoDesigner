"""S펜 필기 칸 화면 시험(사용자 2026-12-01): 머리 없는 Chrome 에 펜·터치 입력을 주입해 폰 360·탭 800 도구 막대(겹침 없음)·펜 종류·필압·지우개·되돌리기·자동 저장·이어 쓰기·데스크톱 모양 그대로를 본다.
캡처 폴더: ERGO_INK_OUT 를 주면 거기에 남기고 없으면 임시 폴더에 찍은 뒤 지운다. 브라우저는 ERGO_EDGE, 인자는 ERGO_EDGE_ARGS.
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
from tests.test_screen import EDGE, NODE  # noqa: E402


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 필기 칸 화면 시험을 건너뜀")
class InkScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="ergo-ink-screen-"))
        self.backend = make_backend(self.tmp)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_ink_screen(self):
        keep = os.environ.get("ERGO_INK_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "ink_screen.mjs"), url, EDGE, str(out)], capture_output=True, text=True, encoding="utf-8", timeout=300)
        except subprocess.TimeoutExpired as e:
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("ink_screen.mjs 300 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        print(f"ink_screen.mjs: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")


if __name__ == "__main__":
    unittest.main()
