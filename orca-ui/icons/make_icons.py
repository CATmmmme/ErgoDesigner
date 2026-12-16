#!/usr/bin/env python3
"""앱 아이콘 svg 원본을 만든다 — 노트·패드·뷰어 한 가족(사용자 2026-11-21 시안 B5 확정) + 허브(R0636)·런처(R0637)·보드(R0718 에르고보드, 2026-12-02)·디자이너(ErgoDesigner, 2026-12-04).

꼴: 검은 둥근 판 + 색이 번지는 고리 하나, 속만 앱마다 다르다 — 노트 = 기운 띠(글 한 줄),
패드 = 기운 두 줄(=, 계산), 뷰어 = 가운데 점(렌즈), 허브 = 고리 밖으로 뻗는 살 셋, 런처 = 네 점(앱 모음),
보드 = 고리를 가로지르는 맥박 선(서버 현황), 디자이너 = 고리 위 꼭지에서 벌어지는 컴퍼스 두 다리(설계, 시안 B7 — 사용자 2026-12-05). 그림판 96×96.
작은 판(`<이름>-small.svg`, 16~32px 용): 큰 그림을 그대로 줄이면 도형이 판의 절반뿐이라 뭉개져 다른 그림처럼 보인다(사용자 2026-12-03
"앱 아이콘이 작아서 다르게도 보여") — 판 여백을 줄이고 도형을 키우고 그늘을 뺀 것. 꼴은 노트·패드의 note_small·pad_small(R0623)과 같다.
사용: python3 icons/make_icons.py  → icons/<note·pad·viewer·hub·launcher·board·designer>.svg · 같은 이름 -small.svg (표준 라이브러리만)
"""
from pathlib import Path

HERE = Path(__file__).resolve().parent

# a 밝은 쪽 · b 가운데 · c 짙은 쪽(고리 번짐) / hi 띠 밝은 끝 / dk 띠 아래 그늘
# [AI 제안] 색 값 전부 — 노트 파랑은 tokens.json accent 계열에서, 패드 주황은 옛 pad.png 에서 눈으로 맞춤.
# 뷰어 청록은 임시값(사용자 확정 전, 2026-11-21). 허브 보라는 사용자 확정(2026-11-22 "색은 보라 그대로"),
# 런처 크롬(흰색에서 은회로 번짐)도 사용자 확정(2026-11-22 시안 '나 크롬').
# 보드 초록은 2026-12-02 개발 유닛이 시안 셋(초록 맥박·금색 맥박·초록 막대) 가운데 고른 것 — 뷰어 청록·패드 주황과 겹치지 않게.
COLORS = {
    "note": dict(a="#6fd6ff", b="#2f86ff", c="#3a4be0", hi="#bfe6ff", dk="#1a2590"),
    "pad": dict(a="#ffd166", b="#ff8f2e", c="#e7462c", hi="#ffe19c", dk="#9c2a12"),
    "viewer": dict(a="#93f0c4", b="#1fbfa6", c="#0c7da3", hi="#bff5d8", dk="#075a72"),
    "hub": dict(a="#d7b5ff", b="#9b5cff", c="#5a2fd8", hi="#eedfff", dk="#2f1488"),
    "launcher": dict(a="#ffffff", b="#a7b0bd", c="#474f5c", hi="#ffffff", dk="#1c2129"),
    "designer": dict(a="#a6f4ff", b="#22c7e8", c="#1170c9", hi="#d6fbff", dk="#0a3f80"),  # 시안 파랑 — 사용자 2026-12-05 "b7으로 해줘"(컴퍼스·청록 시안 B7)
    "board": dict(a="#c6f58a", b="#4fcf5a", c="#14935a", hi="#e6ffc4", dk="#0a5a34"),
}
TILE = ("#23262f", "#0d0e12")  # 판: 왼쪽 위 → 오른쪽 아래
RING_R, RING_W = 27, 14  # 고리 중심 (48,46), 반지름·굵기
RINGS = {}  # 고리를 달리 쓰는 앱(반지름, 굵기)
SMALL_RINGS = {}
SCALE = 0.7  # 판 안에서 도형 크기
SMALL_RING_R, SMALL_RING_W, SMALL_SCALE = 28, 13, 0.9  # 작은 판 — ErgoDesigner apps/note/design/icon/note_small.svg 값


def pill(x, y, w, h, rot, fill, extra=""):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{h / 2}" transform="{rot}" fill="{fill}"{extra}/>'


def compass(fill, hy=18, length=54, spread=24, w=8.5, hinge=7):
    """컴퍼스: 꼭지 (48, hy) 에서 아래로 ±spread 도 벌어진 두 다리 + 꼭지 원(시안 B7 값)"""
    return ("".join(pill(48, hy - w / 2, length, w, f"rotate({90 + d} 48 {hy})", fill) for d in (-spread, spread))
            + f'<circle cx="48" cy="{hy}" r="{hinge}" fill="{fill}"/>')


def inner(app, c):
    if app == "designer":  # 그늘은 고리 위에서만 아래로 비낀다(노트·보드와 같은 꼴)
        return f'<g mask="url(#m)"><g transform="translate(0 4.5)" opacity=".5">{compass(c["dk"])}</g></g>' + compass("url(#band)")
    if app == "note":
        rot = "rotate(-13 48 55)"
        shade = ' opacity=".4"'
        return (f'<g mask="url(#m)">{pill(3, 51, 90, 15, rot, c["dk"], shade)}</g>'
                + pill(3, 47.5, 90, 15, rot, "url(#band)"))
    if app == "pad":
        rot = "rotate(-13 48 46)"
        shade = ' opacity=".35"'
        return (f'<g mask="url(#m)">{pill(5, 37, 86, 8.5, rot, c["dk"], shade)}{pill(5, 52.5, 86, 8.5, rot, c["dk"], shade)}</g>'
                + pill(5, 34.5, 86, 8.5, rot, "url(#band)") + pill(5, 50, 86, 8.5, rot, "url(#band)"))
    if app == "hub":  # 살 셋(위·오른쪽 아래·왼쪽 아래), 그늘은 진하게 — 사용자 2026-11-22 시안 '바4·음영 2' 확정
        def spokes(fill, extra=""):
            return "".join(pill(68, 40.5, 22, 11, f"rotate({a} 48 46)", fill, extra) for a in (-90, 30, 150))
        return (f'<g mask="url(#m)"><g transform="translate(0 4.5)">{spokes(c["dk"], ' opacity=".6"')}</g></g>'
                + spokes("url(#band)"))
    if app == "launcher":  # 네 점 — 사용자 2026-11-22 시안 '나 크롬(원)' 확정
        return "".join(f'<circle cx="{48 + x}" cy="{46 + y}" r="6" fill="url(#band)"/>' for y in (-8.5, 8.5) for x in (-8.5, 8.5))
    if app == "board":  # 맥박 선 하나 — 노트 띠처럼 고리 밖까지 가로지르고, 고리 위 그늘은 아래로 비낀다
        def pulse(stroke, extra=""):
            return (f'<polyline points="4,50 31,50 40,27 54,65 63,50 92,50" fill="none" stroke="{stroke}" stroke-width="11"'
                    f' stroke-linecap="round" stroke-linejoin="round"{extra}/>')
        return f'<g mask="url(#m)"><g transform="translate(0 4)">{pulse(c["dk"], ' opacity=".5"')}</g></g>' + pulse("url(#band)")
    return '<circle cx="48" cy="46" r="10.5" fill="url(#band)"/>'


def svg(app):
    c = COLORS[app]
    r, w = RINGS.get(app, (RING_R, RING_W))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">
<defs>
<linearGradient id="tile" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{TILE[0]}"/><stop offset="1" stop-color="{TILE[1]}"/></linearGradient>
<linearGradient id="ring" x1=".1" y1="0" x2=".9" y2="1"><stop offset="0" stop-color="{c["a"]}"/><stop offset=".5" stop-color="{c["b"]}"/><stop offset="1" stop-color="{c["c"]}"/></linearGradient>
<linearGradient id="band" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{c["hi"]}"/><stop offset=".5" stop-color="{c["a"]}"/><stop offset="1" stop-color="{c["b"]}"/></linearGradient>
<mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="96" height="96"><circle cx="48" cy="46" r="{RING_R}" fill="none" stroke="#fff" stroke-width="{RING_W}"/></mask>
</defs>
<rect x="5" y="5" width="86" height="86" rx="25" fill="url(#tile)" stroke="#808080" stroke-opacity=".25"/>
<g transform="translate(48 48) scale({SCALE}) translate(-48 -46)">
<circle cx="48" cy="46" r="{r}" fill="none" stroke="url(#ring)" stroke-width="{w}"/>
{inner(app, c)}
</g>
</svg>
'''


def inner_small(app):
    if app == "designer":
        return compass("url(#band)", hy=16, length=58, spread=24, w=11, hinge=8.5)
    band = "url(#band)"
    if app == "note":
        return pill(3, 38.5, 90, 15, "rotate(-13 48 46)", band)
    if app == "pad":
        return "".join(pill(3, y, 90, 9, "rotate(-13 48 46)", band) for y in (31, 52))
    if app == "hub":
        return "".join(pill(66, 39, 26, 14, f"rotate({a} 48 46)", band) for a in (-90, 30, 150))
    if app == "launcher":
        return "".join(f'<circle cx="{48 + x}" cy="{46 + y}" r="7" fill="{band}"/>' for y in (-9, 9) for x in (-9, 9))
    if app == "board":
        return (f'<polyline points="3,50 30,50 40,24 55,68 64,50 93,50" fill="none" stroke="{band}" stroke-width="12"'
                ' stroke-linecap="round" stroke-linejoin="round"/>')
    return f'<circle cx="48" cy="46" r="11.5" fill="{band}"/>'


def svg_small(app):
    c = COLORS[app]
    r, w = SMALL_RINGS.get(app, (SMALL_RING_R, SMALL_RING_W))
    return f'''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">
<defs>
<linearGradient id="tile" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="{TILE[0]}"/><stop offset="1" stop-color="{TILE[1]}"/></linearGradient>
<linearGradient id="ring" x1=".1" y1="0" x2=".9" y2="1"><stop offset="0" stop-color="{c["a"]}"/><stop offset=".5" stop-color="{c["b"]}"/><stop offset="1" stop-color="{c["c"]}"/></linearGradient>
<linearGradient id="band" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{c["hi"]}"/><stop offset=".5" stop-color="{c["a"]}"/><stop offset="1" stop-color="{c["b"]}"/></linearGradient>
</defs>
<rect x="2" y="2" width="92" height="92" rx="24" fill="url(#tile)"/>
<g transform="translate(48 48) scale({SMALL_SCALE}) translate(-48 -46)">
<circle cx="48" cy="46" r="{r}" fill="none" stroke="url(#ring)" stroke-width="{w}"/>
{inner_small(app)}
</g>
</svg>
'''


if __name__ == "__main__":
    for app in COLORS:
        for out, text in ((HERE / f"{app}.svg", svg(app)), (HERE / f"{app}-small.svg", svg_small(app))):
            out.write_text(text, encoding="utf-8")
            print(out.name, out.stat().st_size)
