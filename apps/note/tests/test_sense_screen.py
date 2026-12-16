"""노트 안 찾기에 붙인 뜻 찾기 화면 시험(R0747, 가짜 껍데기 명령) — 머리 없는 Edge(·크롬)에서 sensescreen.mjs 를 돈다.
Edge 나 node 가 없으면 건너뛴다. ERGO_SCREEN_OUT 를 주면 캡처를 남긴다."""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from tests.server_backend import make_backend  # noqa: E402
from tests.test_screen import EDGE, NODE  # noqa: E402


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 화면 시험을 건너뜀")
class SenseScreenTests(unittest.TestCase):
    def test_sense_screen(self):
        tmp = Path(tempfile.mkdtemp(prefix="odyssey-sensescreen-"))
        backend = make_backend(tmp)
        try:
            keep = os.environ.get("ERGO_SCREEN_OUT")
            out = Path(keep) if keep else tmp / "shots"
            r = subprocess.run([NODE, str(HERE / "js" / "sensescreen.mjs"), f"http://127.0.0.1:{backend.port}/", EDGE, str(out)],
                               capture_output=True, text=True, encoding="utf-8", timeout=300)
            last = (r.stdout.strip().splitlines() or [""])[-1]
            print(f"sensescreen.mjs: {last}")
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertRegex(last, r"^PASS \d+ FAIL 0$")
        finally:
            backend.close()
            shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
