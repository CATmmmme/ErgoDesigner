"""R0690: 볼트 .html 그려 보기 화면 시험 — 앱이 쓰는 Rust 응답 만들기(crates/ergo-note-plugin/src/html_serve.rs)를 작은 서버로 돌려 Chrome/Edge 에서 본다.
sandbox 틀·문서 전용 CSP·링크 막음·스크립트 격리·큰 파일·밝게/어둡게 캡처. node·Chrome(Edge)·rustc 중 하나라도 없으면 건너뛴다.
캡처 폴더: ERGO_SCREEN_OUT 를 주면 거기에 남기고, 없으면 임시 폴더에 찍은 뒤 지운다. 브라우저 인자는 ERGO_EDGE_ARGS(JSON 목록, 예 '["--no-sandbox"]').
"""
from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
NODE = shutil.which("node")
RUSTC = shutil.which("rustc") or (str(Path.home() / ".cargo/bin/rustc") if (Path.home() / ".cargo/bin/rustc").exists() else None)
CANDIDATES = [
    os.environ.get("ERGO_EDGE", ""),
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    shutil.which("msedge") or "",
    shutil.which("microsoft-edge") or "",
    shutil.which("google-chrome") or "",
]
BROWSER = next((p for p in CANDIDATES if p and Path(p).exists()), None)


@unittest.skipUnless(NODE and BROWSER and RUSTC, "node·Chrome(Edge)·rustc 가 없어 .html 화면 시험을 건너뜀")
class HtmlViewScreenTests(unittest.TestCase):
    def test_htmlview_screen(self):
        tmp = Path(tempfile.mkdtemp(prefix="odyssey-htmlview-"))
        try:
            exe = tmp / ("html_serve_http.exe" if os.name == "nt" else "html_serve_http")
            c = subprocess.run([RUSTC, "--edition", "2021", "-O", str(ROOT / "crates" / "ergo-note-plugin" / "tools" / "html_serve_http.rs"), "-o", str(exe)],
                               capture_output=True, text=True, encoding="utf-8", timeout=300)
            self.assertEqual(c.returncode, 0, c.stderr)
            keep = os.environ.get("ERGO_SCREEN_OUT")
            out = Path(keep) if keep else tmp / "shots"
            try:
                r = subprocess.run([NODE, str(HERE / "js" / "htmlview_screen.mjs"), BROWSER, str(out), str(exe)],
                                   capture_output=True, text=True, encoding="utf-8", timeout=600)
            except subprocess.TimeoutExpired as e:
                o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
                self.fail("htmlview_screen.mjs 600 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
            lines = r.stdout.strip().splitlines()
            last = lines[-1] if lines else ""
            print(f"htmlview_screen.mjs: {last}")
            if keep:
                print("캡처 폴더: " + str(out))
                (out / "htmlview.log").write_text(r.stdout + r.stderr, encoding="utf-8")
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertRegex(last, r"^PASS \d+ FAIL 0$")
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
