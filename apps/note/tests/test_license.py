"""오픈소스 공개 준비(2026-11-08): LICENSE(MIT, 2026-11-10)·제3자 고지·글꼴 라이선스."""
from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

STD = ROOT / "web/vendor/pdfjs-6.5.438/standard_fonts"


class LicenseFiles(unittest.TestCase):
    def test_mit_license_is_standard_text(self):
        # https://opensource.org/license/mit 표준 문구(사용자 2026-11-10)
        text = (ROOT / "LICENSE").read_text("utf-8").replace("\r\n", "\n")
        self.assertTrue(text.startswith("MIT License\n\nCopyright (c) 2026 Moon\n\nPermission is hereby granted, free of charge"))
        self.assertIn('THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND', text)
        self.assertNotIn("Apache", text)

    def test_copyright_notice_everywhere(self):
        # 저작권 표시 글(R0670, 사용자 2026-11-24): LICENSE 저작권자 줄 · 앱 정보 화면 한 줄 · 실행 파일 속성이 같은 이름
        self.assertNotRegex((ROOT / "LICENSE").read_text("utf-8"), r"(?i)contributors|기여자")
        notice = "\u00a9 2026 Moon. 무상 사용 허락, 보증 없음."
        self.assertIn(notice, (ROOT / "web/js/app.js").read_text("utf-8"))
        b = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text("utf-8"))["bundle"]
        self.assertEqual(b["copyright"], "\u00a9 2026 Moon")

    def test_readme_and_header_say_mit(self):
        self.assertIn("MIT", (ROOT / "README.md").read_text("utf-8"))
        self.assertIn("MIT License", (ROOT / "THIRD_PARTY_NOTICES.txt").read_text("utf-8"))

    def test_bundle_ships_license_files(self):
        b = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text("utf-8"))["bundle"]
        self.assertEqual(b["licenseFile"], "../LICENSE")
        for src, dst in b["resources"].items():
            self.assertTrue((ROOT / "src-tauri" / src).is_file(), src)
            self.assertEqual(Path(src).name, dst)
        self.assertEqual(sorted(b["resources"].values()), ["LICENSE", "THIRD_PARTY_NOTICES.txt"])

    def test_katex_fonts_have_ofl(self):
        ofl = (ROOT / "web/vendor/katex/fonts/OFL.txt").read_text("utf-8")
        self.assertIn("SIL OPEN FONT LICENSE Version 1.1", ofl)
        self.assertIn("Design Science", ofl)
        self.assertIn("Khan Academy", ofl)

    def test_liberation_sans_is_2x_ofl(self):
        want = {"Regular": "76d04c18ea243f426b7de1f3ad208e927008f961dc5945e5aad352d0dfde8ee8", "Bold": "788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173",
                "Italic": "e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0", "BoldItalic": "698da70fc191cc5f33ad4d6d3fe830fe4624b898ea2e3169955928b7c491f1ee"}
        for style, sha in want.items():
            self.assertEqual(hashlib.sha256((STD / f"LiberationSans-{style}.ttf").read_bytes()).hexdigest(), sha, style)
        lic = (STD / "LICENSE_LIBERATION").read_text("utf-8")
        self.assertIn("SIL OPEN FONT LICENSE", lic)
        self.assertNotIn("GNU GENERAL PUBLIC LICENSE", lic)


@unittest.skipUnless(shutil.which("cargo"), "cargo 가 없어 제3자 고지 생성 검사를 건너뜀")
class ThirdParty(unittest.TestCase):
    def test_check_passes(self):
        r = subprocess.run([sys.executable, str(ROOT / "scripts/gen_third_party.py"), "--check"], capture_output=True, text=True, encoding="utf-8", cwd=ROOT)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_contents(self):
        text = (ROOT / "THIRD_PARTY_NOTICES.txt").read_text("utf-8")
        for need in ("CodeMirror", "mathjs", "KaTeX", "Lucide", "Geist", "PDF.js", "Liberation Sans 2.1.5", "Apache License", "option-ext", "MPL-2.0 crate 는 고치지 않고"):
            self.assertIn(need, text)
        self.assertNotIn("GNU GENERAL PUBLIC LICENSE\n                       Version 2", text)


if __name__ == "__main__":
    unittest.main()
