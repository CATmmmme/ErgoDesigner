#!/usr/bin/env python3
"""Xvfb `-fbdir` 의 XWD 화면 → PNG(표준 라이브러리만). 막대 아이콘 캡처(test/tabicon_shots.sh)와 대비 실측(`--contrast`)이 쓴다.
  xwd_png.py <in.xwd> <out.png> [--crop X Y W H] [--scale N]
  xwd_png.py <in.xwd> --contrast X Y W H    # 그 칸 안 픽셀 중 바탕(가장 많은 색)과 가장 먼 색의 WCAG 대비 — 아이콘이 바탕과 구분되는지 본다
"""
import struct
import sys
import zlib


def load(path):
    d = open(path, "rb").read()
    h = struct.unpack(">25I", d[:100])
    hs, w, hh, bo, bpl, nent = h[0], h[4], h[5], h[7], h[12], h[19]
    off = hs + nent * 12
    rows = []
    for y in range(hh):
        r = d[off + y * bpl: off + y * bpl + w * 4]
        px = bytearray()
        for x in range(w):
            b, g, rr = (r[x * 4], r[x * 4 + 1], r[x * 4 + 2]) if bo == 0 else (r[x * 4 + 3], r[x * 4 + 2], r[x * 4 + 1])
            px += bytes((rr, g, b))
        rows.append(bytes(px))
    return w, hh, rows


def crop(w, h, rows, x, y, cw, ch):
    return cw, ch, [r[x * 3:(x + cw) * 3] for r in rows[y:y + ch]]


def scale(w, h, rows, n):
    out = []
    for r in rows:
        big = b"".join(r[i:i + 3] * n for i in range(0, len(r), 3))
        out += [big] * n
    return w * n, h * n, out


def save(path, w, h, rows):
    raw = b"".join(b"\x00" + r for r in rows)

    def chunk(t, data):
        c = struct.pack(">I", len(data)) + t + data
        return c + struct.pack(">I", zlib.crc32(t + data) & 0xFFFFFFFF)

    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")
    open(path, "wb").write(png)


def lum(c):
    f = lambda v: (v / 255 / 12.92) if v / 255 <= 0.03928 else (((v / 255) + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])


def ratio(a, b):
    la, lb = lum(a), lum(b)
    hi, lo = max(la, lb), min(la, lb)
    return (hi + 0.05) / (lo + 0.05)


if __name__ == "__main__":
    a = sys.argv[1:]
    w, h, rows = load(a[0])
    if "--contrast" in a:
        i = a.index("--contrast")
        x, y, cw, ch = map(int, a[i + 1:i + 5])
        _, _, rr = crop(w, h, rows, x, y, cw, ch)
        cnt = {}
        for r in rr:
            for k in range(0, len(r), 3):
                c = tuple(r[k:k + 3])
                cnt[c] = cnt.get(c, 0) + 1
        bg = max(cnt, key=cnt.get)
        far = max(cnt, key=lambda c: ratio(c, bg))
        print(f"bg={bg} far={far} ratio={ratio(far, bg):.2f}")
        sys.exit(0)
    if "--crop" in a:
        i = a.index("--crop")
        w, h, rows = crop(w, h, rows, *map(int, a[i + 1:i + 5]))
    if "--scale" in a:
        w, h, rows = scale(w, h, rows, int(a[a.index("--scale") + 1]))
    save(a[1], w, h, rows)
