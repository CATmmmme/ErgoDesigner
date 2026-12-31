"""도구 줄은 좁아도 한 줄 화면 시험(사용자 2026-12-30). 브라우저는 ERGO_EDGE."""
from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from tests.static_server import make_backend  # noqa: E402
from tests.test_screen import EDGE, NODE  # noqa: E402


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 도구 줄 화면 시험을 건너뜀")
class FoldLineScreenTests(unittest.TestCase):
    def test_regression_foldline_screen(self):
        tmp = Path(tempfile.mkdtemp(prefix="ergo-foldline-"))
        backend = make_backend(tmp)
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "foldline_screen.mjs"), f"http://127.0.0.1:{backend.port}/", EDGE, str(tmp)],
                               capture_output=True, text=True, encoding="utf-8", timeout=180)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        finally:
            backend.close()
            shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
