#!/usr/bin/env python3
"""앱 아이콘 한 벌을 svg 원본에서 다시 만든다(R0623 시안 B5 — 출처 orca-ui icons/note.svg 2a7d8f7).

원본: design/icon/note.svg(orca-ui 원본 사본) · 작은 크기용 design/icon/note_small.svg(16·24·32 에서 고리·띠가
뭉개져 고리·띠를 굵게·판을 넓게 한 것, 이 저장소 전용).
만드는 것: src-tauri/icons 의 32x32·128x128·128x128@2x·icon.png(512)·icon.ico, 웹 판 web/icon-32·192·512.png.
도구: Tauri CLI 의 `tauri icon`(svg 입력). rsvg·inkscape·magick 없이 된다.
사용: python3 scripts/make_app_icons.py [--tauri-cli "node …/node_modules/@tauri-apps/cli/tauri.js"]
기본 CLI 는 PATH 의 cargo-tauri, 없으면 저장소의 node_modules/.bin/tauri, node_modules/.bin/tauri.
앱에 박을 때는 `cargo clean -p ergo-note` 뒤 빌드한다(아이콘만 바뀌면 cargo 가 다시 컴파일하지 않는다, orca-ui CLAUDE.md).
표준 라이브러리만 쓴다.
"""
import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "design/icon/note.svg"
SMALL = ROOT / "design/icon/note_small.svg"
OUT = ROOT / "src-tauri/icons"
WEB = ROOT / "web"
ICO_BIG = [48, 64, 256]  # ico 큰 장 — 큰 원본에서
ICO_SMALL = [16, 24, 32]  # ico 작은 장 — 작은 크기용 원본에서(32x32.png·웹 icon-32.png 도 같다)


def tauri_cmd(arg):
    if arg:
        return arg.split()
    if shutil.which("cargo-tauri"):
        return ["cargo-tauri"]
    t = ROOT / "node_modules/.bin/tauri"
    if t.exists():
        return ["node", str(t)]
    sys.exit("tauri CLI 를 못 찾았다: --tauri-cli 로 알려 준다")


def render(cli, svg, sizes, out):
    args = [*cli, "icon", str(svg), "-o", str(out)]
    for s in sizes:
        args += ["-p", str(s)]
    subprocess.run(args, check=True, stdout=subprocess.DEVNULL)


def write_ico(dest, pngs):
    """PNG 장들을 그대로 담은 ico(머리 6바이트 + 항목 16바이트×n + 자료, 폭·높이 256 은 0)."""
    datas = [p.read_bytes() for s, p in pngs]
    off = 6 + 16 * len(datas)
    out = struct.pack("<HHH", 0, 1, len(datas))
    for (s, _), d in zip(pngs, datas):
        out += struct.pack("<BBBBHHII", s % 256, s % 256, 0, 0, 1, 32, len(d), off)
        off += len(d)
    dest.write_bytes(out + b"".join(datas))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--tauri-cli", default=os.environ.get("TAURI_CLI", ""))
    cli = tauri_cmd(ap.parse_args().tauri_cli)
    with tempfile.TemporaryDirectory() as t:
        big, small = Path(t, "big"), Path(t, "small")
        render(cli, SRC, sorted({*ICO_BIG, 128, 192, 512}), big)
        render(cli, SMALL, ICO_SMALL, small)
        shutil.copy(small / "32x32.png", OUT / "32x32.png")
        shutil.copy(big / "128x128.png", OUT / "128x128.png")
        shutil.copy(big / "256x256.png", OUT / "128x128@2x.png")
        shutil.copy(big / "512x512.png", OUT / "icon.png")
        write_ico(OUT / "icon.ico", [(s, small / f"{s}x{s}.png") for s in ICO_SMALL] + [(s, big / f"{s}x{s}.png") for s in ICO_BIG])
        shutil.copy(small / "32x32.png", WEB / "icon-32.png")
        shutil.copy(big / "192x192.png", WEB / "icon-192.png")
        shutil.copy(big / "512x512.png", WEB / "icon-512.png")


if __name__ == "__main__":
    main()
