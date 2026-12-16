# -*- coding: utf-8 -*-
"""정답 파일(theme_golden.json) 만들기 — 파이썬 원본 drawbom/ui/theme.py 의 함수를 그대로 불러 얻은 값이다.

    DRAWBOM_REF=<원본 폴더> python make_theme_golden.py

설정 파일은 임시 폴더만 쓴다. 입력 값은 모두 지어낸 것이다.
"""
import json
import os
import random
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
TMP = tempfile.TemporaryDirectory()
for key in ("APPDATA", "LOCALAPPDATA", "USERPROFILE", "HOME"):
    os.environ[key] = TMP.name
sys.path.insert(0, os.environ["DRAWBOM_REF"])

from drawbom.core import settings  # noqa: E402
from drawbom.ui import theme  # noqa: E402

assert str(settings.settings_path()).startswith(TMP.name), "임시 폴더 밖의 설정은 쓰지 않는다"

DARK = {"bg": "#101418", "panel": "#1a2026", "fg": "#e6edf3", "line": "#30363d", "accent": "#d97706"}
LIGHT = {"bg": "#f7f3ea", "panel": "#fffdf8", "fg": "#2b2620", "line": "#d8cfbf", "accent": "#0f766e"}
LOW = {"bg": "#777777", "panel": "#808080", "fg": "#8a8a8a", "line": "#7c7c7c", "accent": "#787878"}
MINE = [{"name": "바다", "base": "cad", "gen": 2, "colors": DARK, "font": "malgun.ttf", "line_spacing": "wide", "shape": "round"},
        {"name": "모래", "base": "light", "colors": LIGHT, "char_width": 92, "letter_spacing": 0.5},
        {"name": "밝게", "base": "light", "colors": {"accent": "#be185d"}, "shape": "custom:각진", "radii": {"ctrl": 2.5, "card": 99}},
        {"name": "옛기준", "base": "orca", "colors": {"accent": "#1b5fd1"}}]
CLOCK = {"follow": False, "bg": "#102030", "fg": "#F0E0D0", "date": "8090a0", "accent": "#ff8800", "border": "#445566", "hand": "#ffeecc"}


def ui(**t):
    """프리셋 목록은 사용자 프리셋을 쓰는 테마에만 붙인다(정답 파일을 작게)"""
    return {"theme": t, "theme_presets": MINE} if str(t["preset"]).startswith("custom:") else {"theme": t}


def cases():
    """(이름, ui 섹션, clock 섹션)"""
    for p in ("dark", "light", "cad"):
        for g, gen in (("지금", {"gen": 2}), ("옛", {})):
            yield "%s %s" % (p, g), ui(preset=p, **gen), {}
            yield "%s %s 옛 프리셋 색" % (p, g), ui(preset=p, colors=theme._OLD_PRESETS[p]["colors"], **gen), {}
            for label, cols in (("어두운", DARK), ("밝은", LIGHT), ("낮은 대비", LOW)):
                yield "%s %s %s 색" % (p, g, label), ui(preset=p, colors=cols, **gen), {"theme": CLOCK}
                for k in cols:
                    yield "%s %s %s 색 %s 하나만" % (p, g, label, k), ui(preset=p, colors={k: cols[k]}, **gen), {}
        for look in (theme.PRESETS, theme._OLD_PRESETS):      # 세대 없는 저장본에서 색 하나만 바꾼 것 — 나머지는 그 세대의 정확한 값
            for k in DARK:
                for preset in (p, "custom:내것"):
                    g = "지금" if look is theme.PRESETS else "옛"
                    yield "%s(%s) %s 색에서 %s 하나만" % (preset, p, g, k), ui(preset=preset, base=p, colors=dict(look[p]["colors"], **{k: DARK[k]})), {}
    for name in ("바다", "모래", "밝게", "밝게 (내 것)", "옛기준", "없음", " 밝게 ", "", "가" * 30, "가" * 31):
        for base in (None, "light", "orca", "zzz"):
            for gen in ({"gen": 2}, {}):
                t = {"preset": "custom:" + name, "base": base, "colors": {"accent": "#7aa2f7"}}
                yield "사용자 프리셋 %r 기준 %s %s" % (name, base, gen), ui(**t, **gen), {}
    yield "은퇴 프리셋 그대로", ui(preset="orca", colors=theme._RETIRED_COLORS), {}
    yield "은퇴 프리셋 색 없음", ui(preset="orca"), {}
    yield "은퇴 프리셋 색 바꿈", ui(preset="orca", colors={"accent": "#AA3366", "bg": "x"}, font="a.otf"), {}
    for gen in (1, 2, 2.0, 3, "2", True, None):
        yield "세대 %r" % (gen,), ui(preset="dark", gen=gen, colors=theme._OLD_PRESETS["dark"]["colors"]), {}
    for bad in (None, 0, 1.5, True, "", "dark", [], ["theme"], {}, {"theme": None}, {"theme": []}, {"theme": "light"}, {"theme": {}},
                {"theme_presets": {"a": 1}}, {"theme": {"preset": 3, "colors": []}}, {"theme": {"preset": "Dark", "colors": "x"}}):
        yield "망가진 ui %r" % (bad,), bad, {"theme": bad}
    for v in ("", "#", "#12345", "#1234567", "#12345g", " #ABCDEF ", "##abcdef", "abcdef", "# abcde", "ａｂｃｄｅｆ", "\x1c#0a0b0c\x1f", None, 5, True, {},
              [], [1, 2], [10, 20, 30], [10.5, 11.5, 12.5, 0], [0.5, 1.5, 254.5], [-1, 0, 0], [256, 0, 0], ["12", " 13.5 ", True], ["x", 0, 0],
              [None, 0, 0], [0, 0, 0, 0, 0]):
        yield "색 모양 %r" % (v,), ui(preset="cad", colors={"bg": v, "fg": v}), {"theme": {"follow": False, "bg": v, "hand": v}}
    for font in ("malgun.ttf", "C:\\Fonts\\A.TTC", "C:b.otf", "x/y.ttf", " c.ttf ", "..ttf", ".ttf", "d.exe", "e", "", 3, None):
        yield "글꼴 %r" % (font,), ui(preset="dark", font=font), {}
    for x in (-99, -2.25, -0.25, 0, 0.25, 0.75, 1.25, 2.5, 3.7, 82.5, 87.5, 97, 112.5, 999, "90", True, None):
        yield "모양 숫자 %r" % (x,), ui(preset="light", char_width=x, letter_spacing=x, shape="custom:내모양", radii={"ctrl": x, "tab": x}), {}
    for s in ("sharp", "mid", "round", "custom:", "custom:" + "나" * 31, "zzz", 1, None):
        yield "모양 %r" % (s,), ui(preset="light", shape=s, line_spacing=s, radii=[]), {}
    for s in ("compact", "normal", "wide"):
        yield "줄 간격 " + s, ui(preset="cad", line_spacing=s), {}
    names = [("밝게", ""), ("light", ""), ("밝게 (내 것)", 3), ("어둡게", "옛"), ("어둡게", ""), (7, "일곱"), (0, ""), (True, ""), (None, ""),
             (" 겹침 ", "먼저"), ("겹침", "나중"), ("다" * 31, "")] + [("번호%d" % i, "옛%d" % i) for i in range(20)]
    many = [{"name": n, "old_name": o, "colors": {"accent": "#%06x" % (i * 4099)}} for i, (n, o) in enumerate(names)] + [None, "x", 3]
    for n in ("밝게", "light", "밝게 (내 것)", "밝게 (내 것 2)", "밝게 (내 것 3)", "어둡게", "어둡게 (내 것)", "옛", "7", "일곱", "0", "True", "겹침", "먼저", "나중",
              "옛3", "옛10", "옛11", "옛12", "옛13", "옛19"):
        yield "프리셋 목록 " + n, {"theme": {"preset": "custom:" + n}, "theme_presets": many}, {}
    for follow in (True, False, None, 0, "x"):
        yield "시계 따라가기 %r" % (follow,), ui(preset="light"), {"theme": dict(CLOCK, follow=follow)}
    for k in CLOCK:
        yield "시계 하나만 " + k, ui(preset="cad", gen=2), {"theme": {"follow": False, k: CLOCK[k]}}
        yield "시계 빈 값 " + k, ui(preset="dark"), {"theme": dict(CLOCK, **{k: ""})}
    # 고르게 섞은 조합 — 반올림·대비 경계. 넷에 하나씩 전체·어두운·밝은·중간 바탕, 셋에 둘은 색 한둘을 비운다.
    rng = random.Random(20261216)
    col = lambda lo=0, hi=255: "#%02x%02x%02x" % tuple(rng.randint(lo, hi) for _ in range(3))  # noqa: E731
    for i in range(240):
        lo, hi = ((0, 255), (0, 90), (165, 255), (90, 165))[i % 4]
        cols = {"bg": col(lo, hi), "panel": col(lo, hi), "fg": col(), "line": col(), "accent": col()}
        for k in rng.sample(sorted(cols), i % 3):
            del cols[k]
        t = {"preset": ("dark", "light", "cad", "custom:섞음")[i // 4 % 4], "base": rng.choice(("dark", "light", "cad")), "colors": cols}
        if i % 5:
            t["gen"] = 2
        yield "섞음 %d" % i, {"theme": t}, {"theme": {"follow": i % 2 == 0, "bg": col(), "fg": col(), "date": col(), "accent": col()}}


def resolved(ui_sec, clock_sec):
    """앱이 시작할 때와 같은 길 — init_theme 이 모듈에 넣은 값을 읽는다."""
    theme.init_theme(ui_sec)
    return {"theme": theme.current_theme(), "light": theme.theme_is_light(), "label_mix": theme.LABEL_MIX_NOW,
            "palette": {k: getattr(theme, k) for k in theme.PALETTE_KEYS + ("ACCENT_TEXT",)},
            "saturday": theme.saturday_color(theme.CARD), "clock": theme.clock_colors(theme.norm_clock_theme(clock_sec.get("theme")))}


def picked(ui_sec, preset):
    """설정 창에서 프리셋을 골랐을 때"""
    presets = theme.normalize_presets(ui_sec.get("theme_presets"))
    theme.load_presets = lambda settings_mod=None: presets      # 설정 파일 대신 지어낸 목록
    return {"theme": theme.preset_theme(preset, ui_sec.get("theme"), presets), "clock": theme.clock_from_preset(preset)}


def raises(ui_sec):
    try:
        theme.init_theme(ui_sec)
    except TypeError:
        return True
    return False


KEEP = [{"theme": t, "theme_presets": MINE} for t in (
    {}, {"preset": "light", "colors": LIGHT, "font": "k.ttf", "line_spacing": "compact", "shape": "sharp", "char_width": 85, "letter_spacing": 1.5},
    {"preset": "custom:지움", "base": "cad", "colors": DARK, "shape": "custom:각진", "radii": {"card": 3}})]
PICKS = ["dark", "light", "cad", "orca", "", "zzz", "custom:바다", "custom:모래", "custom:밝게", "custom:옛기준", "custom:없음", "custom:"]
UNHASHABLE = [{"theme": {k: v}} for k in ("preset", "line_spacing", "shape") for v in ([], {})]

golden = {
    "cases": [{"name": n, "ui": u, "clock": c, "expect": resolved(u, c)} for n, u, c in cases()],
    "picks": [{"ui": k, "preset": p, "expect": picked(k, p)} for k in KEEP for p in PICKS],
    "original_raises": [u for u in UNHASHABLE if raises(u)],      # 원본이 TypeError 로 멈추는 입력
}
blocks = ("%s: [\n%s\n]" % (json.dumps(k), ",\n".join(json.dumps(x, ensure_ascii=False, separators=(",", ":")) for x in v)) for k, v in golden.items())
Path(__file__).with_name("theme_golden.json").write_text("{\n%s\n}\n" % ",\n".join(blocks), encoding="utf-8", newline="\n")
print({k: len(v) for k, v in golden.items()})
