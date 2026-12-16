"""R0721 움직임 화면 시험: 공용 토스트 연결·대화상자·메뉴 들어옴/나감 치움·줄인 움직임·탭 바꿈 빈 프레임 없음·칸 접기·상태줄 칸 재사용.
지어낸 브라우저 안 볼트만 쓴다.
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
class SmoothScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-smooth-"))
        self.backend = make_backend(self.tmp)  # 빈 포트(사용자 서버 8765 와 겹치지 않음)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_smooth_screen(self):
        keep = os.environ.get("ERGO_SCREEN_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "smooth_screen.mjs"), url, EDGE, str(out)],
                               capture_output=True, text=True, encoding="utf-8", timeout=300)
        except subprocess.TimeoutExpired as e:  # 멈춘 자리를 알 수 있게 마지막 출력을 남긴다
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("smooth_screen.mjs 300 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        print(f"smooth_screen.mjs: {last}")
        if keep:
            print("캡처 폴더: " + str(out))
            (out / "smooth.log").write_text(r.stdout + r.stderr, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")



class VendorCopies(unittest.TestCase):
    def test_vendored_web_matches_orca_ui(self):
        """web/motion.css·toast.css·toast.js 는 orca-ui tools/vendor_web.py 사본 — 손으로 고치지 않는다."""
        tool = ROOT.parents[1] / "orca-ui" / "tools" / "vendor_web.py"  # apps/note → 저장소 루트
        r = subprocess.run([sys.executable, "-X", "utf8", str(tool), str(ROOT / "web"), "--check"], capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_no_old_toast_left(self):
        """옛 토스트(.toasts·.toast 규칙)는 걷었다 — 알림은 공용 토스트 하나."""
        css = "".join(p.read_text(encoding="utf-8") for p in (ROOT / "web" / "css").glob("*.css"))
        self.assertNotIn(".toasts", css.replace(".otoast", ""))
        self.assertNotIn("toastBox", (ROOT / "web" / "js" / "ui.js").read_text(encoding="utf-8"))
