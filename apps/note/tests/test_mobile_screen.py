"""폰 판 화면 시험(R0688): 머리 없는 Edge/Chrome 에서 폭 360×780(터치)으로 ?mobile 표식을 달아 앱을 띄워 시작 화면·새 볼트·홈·오늘 페이지·탐색기 덮개·편집·
빠른 이동·동기화 칸·설정·밝게를 캡처하며 겹침·넘침·단축키 문구·막대 색 다리를 검사한다. 안전 영역(상태 표시줄·키보드)은 앱 몫이라 에뮬레이터 그림으로 본다.
캡처 폴더: ERGO_MOBILE_OUT 를 주면 거기에 남기고 없으면 임시 폴더에 찍은 뒤 지운다. 브라우저는 ERGO_EDGE, 인자는 ERGO_EDGE_ARGS.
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


@unittest.skipUnless(NODE and EDGE, "node 나 Edge 가 없어 폰 판 화면 시험을 건너뜀")
class MobileScreenTests(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="ergo-mobile-screen-"))
        self.backend = make_backend(self.tmp)

    def tearDown(self):
        self.backend.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_mobile_screen(self):
        keep = os.environ.get("ERGO_MOBILE_OUT")
        out = Path(keep) if keep else self.tmp / "shots"
        url = f"http://127.0.0.1:{self.backend.port}/"
        try:
            r = subprocess.run([NODE, str(HERE / "js" / "mobile_screen.mjs"), url, EDGE, str(out)], capture_output=True, text=True, encoding="utf-8", timeout=600)
        except subprocess.TimeoutExpired as e:
            o = e.stdout if isinstance(e.stdout, str) else (e.stdout or b"").decode("utf-8", "replace")
            self.fail("mobile_screen.mjs 600 s 안에 안 끝남 · 마지막 출력:\n" + "\n".join(o.splitlines()[-8:]))
        lines = r.stdout.strip().splitlines()
        last = lines[-1] if lines else ""
        print(f"mobile_screen.mjs: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")
