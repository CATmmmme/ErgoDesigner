"""Rust 핵심(core/) 산출물 검사(R0625 3단계): web/core 의 wasm 이 core/ 소스에서 나온 것인지, 그리고(켜면) Rust 시험·린트.

Rust 시험은 오래 걸려 기본은 건너뛴다. 켜는 법: ERGO_CORE_CARGO=1 (CARGO_TARGET_DIR 는 저장소 밖으로)
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CORE = ROOT / "core"


class CoreBuildTests(unittest.TestCase):
    def test_committed_wasm_matches_core_source(self):
        """올려 둔 web/core 가 core/ 소스·build.json 해시와 맞는다(core 를 고치고 build_core.py 를 안 돌렸으면 여기서 실패)"""
        r = subprocess.run([sys.executable, str(ROOT / "scripts" / "build_core.py"), "--check"], capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_wasm_is_served_as_static_file(self):
        """웹 판은 빌드 없는 정적 파일 — wasm 과 붙임 JS 가 web/ 아래에 있고 모듈 이름이 로더와 같다"""
        wasm = (ROOT / "web" / "core" / "ergo_note_wasm_bg.wasm").read_bytes()
        self.assertIsNone(re.search(rb"/home/|[/\\]Users[/\\]", wasm), "빌드한 PC 의 홈 폴더가 남았다 — build_core.py 로 다시 만든다")
        loader = (ROOT / "web" / "js" / "core.js").read_text(encoding="utf-8")
        self.assertIn("../core/ergo_note_wasm.js", loader)
        self.assertIn("../core/ergo_note_wasm_bg.wasm", loader)

    @unittest.skipUnless(os.environ.get("ERGO_CORE_CARGO") and shutil.which("cargo"), "ERGO_CORE_CARGO=1 이고 cargo 가 있을 때만")
    def test_cargo_test_and_clippy(self):
        for args in (["test", "--locked"], ["clippy", "--locked", "--all-targets", "--", "-D", "warnings"]):
            r = subprocess.run(["cargo", *args], cwd=CORE, capture_output=True, text=True, encoding="utf-8")
            self.assertEqual(r.returncode, 0, "cargo " + " ".join(args) + "\n" + r.stdout[-2000:] + r.stderr[-2000:])


if __name__ == "__main__":
    unittest.main()
