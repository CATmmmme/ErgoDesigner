#!/usr/bin/env python3
"""최대화 틀 재기(R0714) — test/run-win-max.ps1 이 찍은 그림에서 창 사각 안에 '바탕(황록)이 비친 칸'과 가장자리 선을 센다.
    python3 test/max_check.py <out-max 폴더> [--meta max.json|state.json] [--bg 122,154,58]
최대화(open-then-max·max-then-open)는 창 사각 안에 바탕색 칸이 0 이어야 하고 네 귀퉁이 칸이 바탕색이 아니어야 한다(둥근 틀·틈 없음).
복원(restored)은 네 귀퉁이 칸이 바탕색이어야 한다(둥근 모서리 그대로). 끝나면 종료 코드 0(전부 맞음)·1."""
import argparse, json, os, sys
from PIL import Image

ap = argparse.ArgumentParser()
ap.add_argument("dir"); ap.add_argument("--bg", default="122,154,58"); ap.add_argument("--meta", default="max.json")
a = ap.parse_args()
bg = tuple(int(v) for v in a.bg.split(","))
near = lambda p: sum(abs(p[i] - bg[i]) for i in range(3)) <= 30
meta = json.load(open(os.path.join(a.dir, a.meta), encoding="utf-8-sig"))
rows, ok = [], True
for s in meta["shots"]:
    im = Image.open(os.path.join(a.dir, s["name"] + ".png")).convert("RGB"); px = im.load()
    L, T, R, B = s["rect"]
    L, T, R, B = max(L, 0), max(T, 0), min(R, im.width), min(B, im.height)
    back = sum(1 for y in range(T, B) for x in range(L, R) if near(px[x, y]))
    corners = {n: near(px[x, y]) for n, (x, y) in {"tl": (L, T), "tr": (R - 1, T), "bl": (L, B - 1), "br": (R - 1, B - 1)}.items()}
    # 왼쪽 아래 귀퉁이 32x32 안의 바탕 칸 수(지적된 자리) — 최대화에서는 0 이어야 한다
    bl = sum(1 for y in range(B - 32, B) for x in range(L, L + 32) if near(px[x, y]))
    want_max = s["case"] != "restored"
    good = (s["zoomed"] and back == 0 and not any(corners.values())) if want_max else ((not s["zoomed"]) and all(corners.values()))
    ok &= good
    rows.append({"shot": s["name"], "zoomed": s["zoomed"], "rect": s["rect"], "backdrop_px_in_rect": back, "backdrop_in_bottom_left_32": bl, "corner_is_backdrop": corners, "pass": good})
print(json.dumps({"pass": ok, "rows": rows}, ensure_ascii=False, indent=1))
sys.exit(0 if ok else 1)
