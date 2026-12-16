"""gen_tokens.py 시험: 어두운 판 값만 원본 그대로 들어가고 밝은 판·OS 설정 분기는 없다.
    py -3 -m pytest scripts/test_gen_tokens.py
"""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import gen_tokens as g  # noqa: E402

TOK = {"elevation": {"light": {"scrim": "rgba(0,0,0,.47)"}, "dark": {"scrim": "rgba(0,0,0,.8)"}}, "color": {"light": {"bg": "#ffffff", "text": "#111111"}, "dark": {"bg": "#272727", "text": "#eeeeee"}}, "font": {"family": "A,sans-serif", "mono": "M,monospace"}}


def css():
    return g.render(json.dumps(TOK).encode())


def test_only_dark_values_from_source():
    c = css()
    assert ":root {\n  --bg: #272727;" in c and "--font: A,sans-serif;" in c and "--scrim: rgba(0,0,0,.8);" in c
    assert "#ffffff" not in c and "rgba(0,0,0,.47)" not in c


def test_no_light_branch():
    c = css()
    assert "prefers-color-scheme" not in c and "data-theme" not in c


def test_same_source_same_output():
    assert css() == css()
