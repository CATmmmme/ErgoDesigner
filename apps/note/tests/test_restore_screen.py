"""R0714 상태 기억 화면 시험: 앱을 이 시험 안에서만 띄운 서버(빈 포트)로 열어 '상태 바꾸기 → 다시 열기 → 같은 상태'를 본다
(마지막 볼트·열어 둔 탭·마지막으로 보던 탭·스크롤 자리·왼쪽 판, 보던 노트가 없어졌을 때 홈으로). 지어낸 브라우저 안 볼트만 쓴다.
Edge 나 node 가 없으면 건너뛴다. 캡처 폴더: ERGO_SCREEN_OUT.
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
from tests.server_backend import make_backend  # noqa: E402  (ERGO_SERVER_BIN 이 있으면 Rust 서버로 화면 시험)

NODE = shutil.which("node")
EDGE_CANDIDATES = [
    os.environ.get("ERGO_EDGE", ""),
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    shutil.which("msedge") or "",
    shutil.which("microsoft-edge") or "",
]
EDGE = next((p for p in EDGE_CANDIDATES if p and Path(p).exists()), None)


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 화면 시험을 건너뜀")
class RestoreScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-screen-"))
        self.backend = make_backend(self.tmp)  # 빈 포트(사용자 서버 8765 와 겹치지 않음)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_restore_screen(self):
        keep = os.environ.get("ERGO_SCREEN_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "restore_screen.mjs"), url, EDGE, str(out)],
                               capture_output=True, text=True, encoding="utf-8", timeout=300)
        except subprocess.TimeoutExpired as e:  # 멈춘 자리를 알 수 있게 마지막 출력을 남긴다
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("restore_screen.mjs 300 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        print(f"restore_screen.mjs: {last}")
        if keep:
            print("캡처 폴더: " + str(out))
            (out / "restore.log").write_text(r.stdout + r.stderr, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")
