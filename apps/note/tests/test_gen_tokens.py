"""scripts/gen_tokens.py 시험: :root 는 어두운 값 그대로(어두운 판만, R0620), 밝은 값은 인쇄용 :root[data-print] 로만, 생성 파일이 원본과 같음.
    py -3 -m unittest tests.test_gen_tokens
"""
import json
import os
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))
import gen_tokens as g  # noqa: E402

TOK = {"elevation": {"light": {"scrim": "rgba(0,0,0,.47)"}, "dark": {"scrim": "rgba(0,0,0,.8)"}},
       "color": {"light": {"bg": "#ffffff", "text": "#111111"}, "dark": {"bg": "#272727", "text": "#eeeeee"}},
       "font": {"family": "A,sans-serif", "mono": "M,monospace"}}


class GenTokens(unittest.TestCase):
    def css(self):
        return g.render(json.dumps(TOK).encode())

    def test_values_come_from_source(self):
        c = self.css()
        self.assertIn(":root {\n  --bg: #272727;", c)
        self.assertIn(":root[data-print] {\n  --bg: #ffffff;", c)
        self.assertIn("--font: A,sans-serif;", c)
        self.assertIn("--scrim: rgba(0,0,0,.8);", c)

    def test_dark_only_light_kept_for_print(self):
        c = self.css()
        self.assertNotIn("prefers-color-scheme", c)
        self.assertNotIn('data-theme="light"', c)
        self.assertEqual(c.count("--bg:"), 2)  # 어두운 :root 하나 + 인쇄용 하나

    def test_same_source_same_output(self):
        self.assertEqual(self.css(), self.css())

    def test_committed_tokens_css_matches_source(self):
        src = Path(os.environ.get("ORCA_UI_TOKENS", g.DEFAULT_SRC))
        self.assertEqual(g.OUT.read_text(encoding="utf-8"), g.render(src.read_bytes()),
                         "tokens.css 가 원본과 다름 — py -3 scripts/gen_tokens.py")


if __name__ == "__main__":
    unittest.main()
