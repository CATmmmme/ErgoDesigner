"""폰 CSS 가드(R0688): web/css/mobile.css 의 모든 규칙은 `:root[data-mobile]` 아래에 있다 — 표식이 없는 데스크톱·브라우저에는 한 규칙도 안 걸린다.
다른 CSS 파일에는 data-mobile 규칙이 없고(폰 모양은 이 파일 하나), index.html 은 이 파일을 마지막에 읽는다.
    py -3 -m unittest tests.test_mobile_css
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CSS = ROOT / "web" / "css"
PREFIX = ":root[data-mobile]"


def strip_comments(s):
    return re.sub(r"/\*.*?\*/", "", s, flags=re.S)


def rules(css):
    """(선택자 목록, 속 글) — @media 안 규칙은 안으로 들어가 읽는다"""
    out, i, n = [], 0, len(css)
    while i < n:
        j = css.find("{", i)
        if j < 0:
            break
        head = css[i:j].strip()
        depth, k = 1, j + 1
        while k < n and depth:
            depth += {"{": 1, "}": -1}.get(css[k], 0)
            k += 1
        body = css[j + 1:k - 1]
        if head.startswith("@media") or head.startswith("@supports"):
            out += rules(body)
        else:
            out.append((head, body))
        i = k
    return out


def split_top(sel):
    parts, depth, cur = [], 0, ""
    for ch in sel:
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
        if ch == "," and depth == 0:
            parts.append(cur.strip())
            cur = ""
        else:
            cur += ch
    return parts + [cur.strip()]


class MobileCssTests(unittest.TestCase):
    def test_every_rule_is_under_the_mobile_mark(self):
        css = strip_comments((CSS / "mobile.css").read_text(encoding="utf-8"))
        rs = rules(css)
        self.assertGreater(len(rs), 10)
        for head, _ in rs:
            for sel in split_top(head):
                self.assertTrue(sel.startswith(PREFIX), f"표식 밖 규칙: {sel!r}")

    def test_no_other_css_knows_the_mark(self):
        for f in CSS.glob("*.css"):
            if f.name != "mobile.css":
                self.assertNotIn("data-mobile", f.read_text(encoding="utf-8"), f.name)

    def test_loaded_last(self):
        html = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
        links = re.findall(r'<link rel="stylesheet" href="(css/[^"]+)">', html)
        self.assertEqual(links[-1], "css/mobile.css")


if __name__ == "__main__":
    unittest.main()
