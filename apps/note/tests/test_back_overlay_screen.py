"""Alt+← 가 겹창(도식 고치기 창) 밑에서 노트를 바꾸지 않고 죽은 뷰 저장을 알리는 화면 시험(R0748 결함 찾기 1회차, 폰 뒤로 가기 쪽은 R0752 로 걷음). 브라우저는 ERGO_EDGE."""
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
from tests.static_server import make_backend  # noqa: E402
from tests.test_screen import EDGE, NODE  # noqa: E402


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 겹창 뒤로 화면 시험을 건너뜀")
class BackOverlayScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="ergo-backov-screen-"))
        self.backend = make_backend(self.tmp)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_back_overlay_screen(self):
        keep = os.environ.get("ERGO_BACKOV_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "back_overlay_screen.mjs"), url, EDGE, str(out)], capture_output=True, text=True, encoding="utf-8", timeout=300)
        except subprocess.TimeoutExpired as e:
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("back_overlay_screen.mjs 300 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        print(r.stdout)
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")


if __name__ == "__main__":
    unittest.main()
