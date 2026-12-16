"""머리 없는 Edge 화면 시험: 앱을 이 시험 안에서만 띄운 서버(빈 포트)로 열어 배치·글 화면·단축키를 검사하고
어둡게·밝게 캡처를 남긴다. PDF 강조 저장·복원·지우기·원본 SHA-256·600MB 조각 읽기도 검사한다.
Edge 나 node 가 없으면 건너뛴다. ERGO_PDFHL_ONLY=1 이면 PDF 시나리오만 실행한다.

캡처 폴더: 환경변수 ERGO_SCREEN_OUT 를 주면 거기에 남기고, 없으면 임시 폴더에 찍은 뒤 지운다.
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
class ScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="odyssey-screen-"))
        self.backend = make_backend(self.tmp)  # 빈 포트(사용자 서버 8765 와 겹치지 않음)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_screen(self):
        keep = os.environ.get("ERGO_SCREEN_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "screen.mjs"), url, EDGE, str(out)],
                               capture_output=True, text=True, encoding="utf-8", timeout=600)
        except subprocess.TimeoutExpired as e:  # 멈춘 자리를 알 수 있게 마지막 출력을 남긴다
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("screen.mjs 600 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        print(f"screen.mjs: {last}")
        if keep:
            print("캡처 폴더: " + str(out))
            (out / "screen.log").write_text(r.stdout + r.stderr, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")

    def test_pdf_standard_fonts(self):
        """글꼴을 싣지 않은 Helvetica 4종 PDF: 보기에서 글자가 그려지고, 동봉 Liberation Sans 2.x 로도 1.x 때와 같은 줄 폭(2026-11-08)"""
        url = f"http://127.0.0.1:{self.backend.port}/"
        r = subprocess.run([NODE, str(HERE / "js" / "pdffont_screen.mjs"), url, EDGE],
                           capture_output=True, text=True, encoding="utf-8", timeout=120)
        last = r.stdout.strip().splitlines()[-1] if r.stdout.strip() else ""
        print(f"pdffont_screen.mjs: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")

    def test_graph_live_screen(self):
        """그래프 늘 출렁임(R0682): 식은 뒤에도 노드가 움직임(2D·층 보기·지역 그래프)·가리면 멈춤·움직임 줄이기/끔에 멈춤·다른 탭으로 가면 프레임 안 남음.
        ERGO_GRAPH_BENCH=1 이면 시험 대신 노드 수별 프레임 비용 표를 찍는다. 캡처는 ERGO_SCREEN_OUT 폴더(없으면 임시)"""
        keep = os.environ.get("ERGO_SCREEN_OUT")
        out = Path(keep) if keep else self.tmp / "graph-live"
        url = f"http://127.0.0.1:{self.backend.port}/"
        r = subprocess.run([NODE, str(HERE / "js" / "graph_live_screen.mjs"), url, EDGE, str(out)],
                           capture_output=True, text=True, encoding="utf-8", timeout=300)
        last = r.stdout.strip().splitlines()[-1] if r.stdout.strip() else ""
        print(f"graph_live_screen.mjs: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")

    def test_recovery_screen(self):
        """실제 합성 폴더 + Tauri IPC 대역: 볼트 열기 → 알림 → 비교 → 원자 복구·휴지통"""
        url = f"http://127.0.0.1:{self.backend.port}/"
        r = subprocess.run([NODE, str(HERE / "js" / "recovery_screen.mjs"), url, EDGE],
                           capture_output=True, text=True, encoding="utf-8", timeout=120)
        last = r.stdout.strip().splitlines()[-1] if r.stdout.strip() else ""
        print(f"recovery_screen.mjs: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")

    def test_core_fail_screen(self):
        """WASM 핵심을 못 올릴 때(R0625 B): 앱은 뜨고 실패 알림이 한 번, 핵심 기능만 한국어 오류"""
        url = f"http://127.0.0.1:{self.backend.port}/"
        r = subprocess.run([NODE, str(HERE / "js" / "core_fail_screen.mjs"), url, EDGE],
                           capture_output=True, text=True, encoding="utf-8", timeout=180)
        last = r.stdout.strip().splitlines()[-1] if r.stdout.strip() else ""
        print(f"core_fail_screen.mjs: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")


if __name__ == "__main__":
    unittest.main()
