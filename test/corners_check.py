#!/usr/bin/env python3
"""창 모서리 모양 재기(R0714 3차) — test/run-win-corners.ps1 이 찍은 그림(단색 바탕 위 앱 창)에서 보이는 사각의 네 모서리를 읽어 이론 원호와 견준다.
    python3 test/corners_check.py <corners-<테마>.png> <창 사각 L T R B> [--r 8] [--edge 5] [--bg 122,154,58]
Pillow 필요(가상 환경의 것을 쓴다). 바탕과 다른 칸 = 창이 그린 칸. 줄마다 '바깥에서 안으로 훑어 처음 그려진 칸'까지의 들어옴(px)이 이론값
R - sqrt(R² - (R - y - 0.5)²) 과 얼마나 다른지(최대·평균)와, 창 사각 둘레(가장자리 띠·바깥 24px)에 바탕과 다른 칸이 없는지(비침·번짐 0)를 센다."""
import argparse, math, sys
from PIL import Image

ap = argparse.ArgumentParser()
ap.add_argument("png"); ap.add_argument("rect", nargs=4, type=int)
ap.add_argument("--r", type=int, default=8); ap.add_argument("--edge", type=int, default=5); ap.add_argument("--bg", default="122,154,58")
a = ap.parse_args()
im = Image.open(a.png).convert("RGB"); px = im.load()
bg = tuple(int(v) for v in a.bg.split(","))
L, T, R_, B = a.rect
drawn = lambda x, y: sum(abs(px[x, y][i] - bg[i]) for i in range(3)) > 40
vl, vt, vr, vb = L + a.edge, T + a.edge, R_ - a.edge, B - a.edge
# 가장자리 띠와 바깥 24px 에 그려진 칸(비침·번짐) 세기 — 창 사각 밖과 띠 안, 단 보이는 사각 안쪽은 제외
leak = 0
for y in range(T - 24, B + 24):
    for x in range(L - 24, R_ + 24):
        if not (vl <= x < vr and vt <= y < vb) and drawn(x, y):
            leak += 1
out = {"visible_rect": [vl, vt, vr, vb], "leak_pixels_outside_visible_rect": leak, "corners": {}}
R = a.r
th = [R - math.sqrt(max(0.0, R * R - (R - k - 0.5) ** 2)) for k in range(R)]
for name, cx, cy, dx, dy in (("top-left", vl, vt, 1, 1), ("top-right", vr - 1, vt, -1, 1), ("bottom-left", vl, vb - 1, 1, -1), ("bottom-right", vr - 1, vb - 1, -1, -1)):
    rows = []
    for k in range(R):
        y = cy + dy * k
        first = next((j for j in range(0, R + 8) if drawn(cx + dx * j, y)), -1)
        rows.append(first)
    dev = [abs(r - t) for r, t in zip(rows, th)]
    out["corners"][name] = {"offsets": rows, "max_dev_px": round(max(dev), 2), "mean_dev_px": round(sum(dev) / len(dev), 2)}
import json
out["theory"] = [round(t, 1) for t in th]
print(json.dumps(out, ensure_ascii=False))
