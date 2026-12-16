"""테마 CSS 정적 검사(Codex 1차 5건): 페이지 카드 제외·칸 머리 반투명·부품 테두리 대비 3:1·코드 상자 복사 단추 자리·기본 원본 경로.
    py -3 -m unittest tests.test_theme_css
"""
import json
import os
import re
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CSS = ROOT / "web" / "css"
sys.path.insert(0, str(ROOT / "scripts"))
import gen_tokens as g  # noqa: E402


def lum(h):
    c = [int(h[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    c = [x / 12.92 if x <= 0.03928 else ((x + 0.055) / 1.055) ** 2.4 for x in c]
    return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]


def ratio(a, b):
    hi, lo = sorted((lum(a), lum(b)), reverse=True)
    return (hi + 0.05) / (lo + 0.05)


def over(fg, a, bg):
    """fg(#rrggbb)를 알파 a 로 bg(#rrggbb) 위에 얹은 색"""
    f = [int(fg[i:i + 2], 16) for i in (1, 3, 5)]
    b = [int(bg[i:i + 2], 16) for i in (1, 3, 5)]
    return "#" + "".join("%02x" % round(x * a + y * (1 - a)) for x, y in zip(f, b))


def block(css, selector):
    """selector { ... } 한 블록의 속 글(중첩 괄호 없음)"""
    i = css.index(selector + " {")
    return css[css.index("{", i) + 1:css.index("\n}", i)]


def decls(body):
    """블록 속 `--이름: 값;` 들(주석 뺀 뒤, 값 속 `;`·`,` 는 data URI·그림자라 `;` 로만 나눔)"""
    body = re.sub(r"/\*.*?\*/", "", body, flags=re.S)
    return {m.group(1): m.group(2).strip() for m in re.finditer(r"(--[\w-]+):\s*((?:[^;\"]|\"[^\"]*\")+);", body)}


LIGHT_SEL = ':root[data-theme="light"]:not([data-print])'


class ThemeCss(unittest.TestCase):
    def read(self, n):
        return (CSS / n).read_text(encoding="utf-8")

    def test_link_chip_skips_page_card(self):
        for line in [l for l in self.read("app.css").splitlines() if "a.internal-link" in l and "nb-page-card" in l]:
            self.assertIn(":not(.nb-pagecard)", line)

    def test_pane_head_transparent_on_plate(self):
        self.assertRegex(self.read("deep.css"), r"& \.pane-head \{ background: transparent;")

    def test_control_border_contrast(self):
        theme = self.read("theme.css")
        dark = re.search(r"--control-line: (#[0-9a-f]{6});", theme).group(1)
        light = re.search(r'\[data-print\] \{\s*--control-line: (#[0-9a-f]{6});', theme).group(1)  # 인쇄용 흰 종이 값
        for line, surfaces in ((light, ("#ffffff", "#f3f3f3")), (dark, ("#2d2d2d", "#272727", "#202020"))):
            for s in surfaces:
                self.assertGreaterEqual(ratio(line, s), 3.0, (line, s))
        app = self.read("app.css")
        self.assertRegex(app, r"\.input \{[^}]*border: var\(--line-w\) solid var\(--control-line\)")
        self.assertRegex(app, r"\.btn \{[^}]*border: var\(--line-w\) solid var\(--control-line\)")

    # ── 밝게 (R0662) ──
    def light(self):
        return decls(block(self.read("light.css"), LIGHT_SEL))

    def read_index(self):
        return (CSS.parent / "index.html").read_text(encoding="utf-8")

    def test_light_is_one_block_and_never_touches_print(self):
        deep = self.read("light.css")
        self.assertEqual(deep.count(LIGHT_SEL + " {"), 1, "밝게 값 표는 한 블록")
        self.assertNotIn(LIGHT_SEL, self.read("deep.css"), "deep.css 는 어둡게 값과 부품 규칙만")
        self.assertIn('href="css/light.css"', (CSS.parent / "index.html").read_text(encoding="utf-8"))
        self.assertLess(self.read_index().index("css/deep.css"), self.read_index().index("css/light.css"), "밝게는 어둡게 다음에 읽는다")
        for n in ("theme.css", "tokens.css", "app.css", "loop.css"):
            self.assertNotIn('data-theme="light"', self.read(n), n)  # 인쇄(:root[data-print])와 섞지 않는다 — 인쇄 값 블록에는 밝게 선택자가 없다
        self.assertIn("color-scheme: light;", block(deep, LIGHT_SEL))
        self.assertNotIn("data-theme", self.read("tokens.css"))

    def test_light_values_come_from_orca_ui_deep_light(self):
        src = Path(os.environ.get("ORCA_UI_TOKENS", g.DEFAULT_SRC))
        want = json.loads(src.read_text(encoding="utf-8"))["deep"]["light"]
        got = self.light()
        norm = lambda v: re.sub(r"\s+", "", v).lower()
        same = {  # deep.light 이름 → 노트 변수(들)
            "win-bg": ["--bg"], "plate-a": ["--plate-a"], "plate-b": ["--plate-b"], "plate-mid": ["--rail", "--card"], "plate-edge": ["--plate-edge", "--border-strong"],
            "float-edge": ["--float-edge"], "float-sh": ["--float-sh"], "fill-sh": ["--fill-sh"], "btn-sh": ["--btn-sh"], "thumb": ["--thumb"], "thumb-sh": ["--thumb-sh"],
            "track-off": ["--track-off"], "dot-off": ["--dot-off", "--control-line"], "hover": ["--hover"], "selected": ["--checked", "--tab-sel"], "line": ["--line"],
            "text": ["--text"], "text-muted": ["--text-muted"], "text-faint": ["--text-faint"], "scroll": ["--scroll"], "scrim": ["--scrim"],
            "ok": ["--ok"], "warn": ["--warn"], "error": ["--error"], "ok-ink": ["--ok-ink"], "warn-ink": ["--warn-ink"], "error-ink": ["--error-ink"],
            "inner": ["--float-side"],
        }
        for name, vs in same.items():
            for v in vs:
                self.assertEqual(norm(got[v]), norm(want[name]), (name, v))
        for a in ("--ok-text", "--warn-text", "--err"):
            self.assertIn("-ink", got[a])
        self.assertEqual(norm(got["--code-bg"]), norm(want["field"]))
        self.assertEqual(norm(got["--quote-bg"]), norm(want["inner"]))
        # 포인트 글자색 = 노트 기본 mid × 0.5(채널마다 반올림) — orca-ui accent-ink
        mid = "#2f86ff"
        ink = "#" + "".join("%02x" % int(int(mid[i:i + 2], 16) * want["accent-ink-mix"] + 0.5) for i in (1, 3, 5))
        self.assertEqual(got["--acc-ink"], ink)
        self.assertEqual(ink, "#184380")
        # 입력 칸 = field(검정 알파)를 판 가운데 위에 얹은 불투명 값
        self.assertEqual(got["--input"], over("#000000", float(re.search(r"([\d.]+)\)$", want["field"]).group(1)), want["plate-mid"]))
        # 큰 아이콘 도형 불투명도
        self.assertIn("opacity='.%d'" % round(want["ghost-opacity"] * 100), got["--ghost-img"])
        self.assertIn("opacity='.24'", self.read("deep.css"))  # 어둡게 기본 그림은 그대로

    def test_dark_keeps_its_values_and_gets_only_new_names(self):
        d = decls(block(self.read("deep.css"), ":root"))
        self.assertEqual(decls(block(self.read("theme.css"), ":root"))["--acc-ink"], "var(--primary)")  # 글자·선 포인트의 어둡게 값(링크·포커스 선은 지금 쓰던 값 그대로)
        for k, v in {"--bg": "#0c0d11", "--plate-a": "#23262f", "--plate-b": "#0d0e12", "--rail": "#181a20", "--text-faint": "#a8a8a8", "--acc-mid": "#2f86ff",
                     "--float-sh": "0 8px 24px rgba(0, 0, 0, 0.55)", "--btn-sh": "inset 0 1px 0 rgba(255, 255, 255, 0.4), 0 1px 3px rgba(0, 0, 0, 0.5)",
                     "--tab-sel": "rgba(255, 255, 255, 0.07)", "--track-off": "rgba(205, 209, 213, 0.22)", "--dot-off": "#cdd1d5",
                     "--thumb-sh": "0 1px 2px rgba(0, 0, 0, 0.5)"}.items():
            self.assertEqual(d[k], v, k)

    def test_light_text_contrast(self):
        L = self.light()
        a, b, card, field = L["--plate-a"], L["--plate-b"], L["--card"], L["--input"]
        chip = over("#000000", 0.05, b)  # 코드 상자·입력칸 위 최악 바탕(어두운 쪽 끝 위 검정 5%)
        for name in ("--text", "--text-muted", "--text-faint", "--acc-ink", "--primary-ink", "--ok-ink", "--warn-ink", "--error-ink", "--current"):
            for surf in (a, b, card, field, chip):
                self.assertGreaterEqual(ratio(L[name], surf), 4.5, (name, L[name], surf))
        for k in ("hl-kw", "hl-str", "hl-num", "hl-com"):
            self.assertGreaterEqual(ratio(L["--" + k], chip), 4.5, k)
        for k in ("gray", "brown", "orange", "yellow", "green", "blue", "purple", "pink", "red"):  # 색 글자는 제 색 칠(알파) 위에서
            m = re.search(r"rgba\((\d+), (\d+), (\d+), ([\d.]+)\)", L[f"--c-{k}-bg"])
            tint = over("#%02x%02x%02x" % tuple(int(x) for x in m.groups()[:3]), float(m.group(4)), b)
            self.assertGreaterEqual(ratio(L[f"--c-{k}"], tint), 4.5, k)
        self.assertGreaterEqual(ratio(L["--control-line"], chip), 3.0)
        self.assertGreaterEqual(ratio(L["--control-line"], field), 3.0)
        # 채움 위 글자는 두 테마가 같다 — 밝게 블록이 다시 정하지 않는다
        for k in ("--on-primary", "--acc-hi", "--acc-mid", "--acc-lo", "--primary", "--fill", "--fill-b"):
            self.assertNotIn(k, L)

    def test_no_hardcoded_colors_left_outside_value_tables(self):
        lit = re.compile(r"#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(|(?<![\w-])(?:white|black)(?![\w-])")
        # 남기는 것(이유): PDF 쪽 종이·형광펜 색(문서 내용)·html 보기의 흰 종이(문서 내용, R0690 — 테마를 따르면 바탕색을 안 정한 html 의 검은 글자가 안 보인다)
        # ·사진 위 자르기 상자·영상 레터박스·채움 위 눌림 그늘·PDF 도구줄 그림자
        keep = (".fv-crop", ".fv-pdf-page {", ".fv-highlight:focus-visible", ".fv-highlight[data-color", ".fv-highlight-tools {", ".fv-highlight-tools [data-color",
                ".fv-video", ":active { filter: brightness(0.84)")
        bad = []
        for f in sorted(CSS.glob("*.css")):
            if f.name in ("tokens.css", "theme.css"):  # 값 표(생성·별칭·노트 전용 색)
                continue
            for n, line in enumerate(re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), f.read_text(encoding="utf-8"), flags=re.S).splitlines(), 1):
                st = line.strip()
                if st.startswith("--") or not lit.search(line) or any(k in line for k in keep):
                    continue
                if f.name in ("deep.css", "light.css") and ("data:image/svg+xml" in line):
                    continue
                bad.append(f"{f.name}:{n}: {st[:90]}")
        self.assertEqual(bad, [])

    def test_code_box_leaves_room_for_copy_button(self):
        app = self.read("app.css")
        self.assertIn(".preview pre:has(> .copy-code) { padding-top: var(--s10); }", app)
        self.assertIn("@media print { .preview pre:has(> .copy-code) { padding-top: var(--s3); } }", app)
        self.assertRegex(app, r"\.preview pre \{[^}]*padding: var\(--s3\) calc\(var\(--s4\) \+ var\(--s1\)\);")

    def test_default_source_is_in_this_repo(self):
        self.assertTrue(g.DEFAULT_SRC.replace("\\", "/").endswith("/orca-ui/tokens.json"))
        self.assertEqual(Path(g.DEFAULT_SRC).parent.parent, ROOT.parents[1])  # apps/note → 저장소 루트


if __name__ == "__main__":
    unittest.main()
