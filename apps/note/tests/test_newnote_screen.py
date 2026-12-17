"""새 노트 자리와 제목 → 본문 초점 화면 시험(사용자 2026-12-17). 브라우저는 ERGO_EDGE."""
from __future__ import annotations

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


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 새 노트 화면 시험을 건너뜀")
class NewNoteScreenTests(unittest.TestCase):
    def test_regression_newnote_screen(self):
        tmp = Path(tempfile.mkdtemp(prefix="ergo-newnote-"))
        backend = make_backend(tmp)
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "newnote_screen.mjs"), f"http://127.0.0.1:{backend.port}/", EDGE, str(tmp)],
                               capture_output=True, text=True, encoding="utf-8", timeout=180)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        finally:
            backend.close()
            shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    unittest.main()
