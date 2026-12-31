"""견본 계산기 팩 SAMPLE 을 만든다(서명 없음, 제조사 값 없음) — 앱의 창구 시험과 새 계산기의 본보기.

    py -3 screen-kit/make_sample.py <나갈 .odpack> [--needs doc@9] [--pack-api 5] [--screen <html>]

뒤의 셋은 시험용이다: 앱에 없는 창구가 꼭 필요한 팩, 새 형식 번호의 팩, 망가진 화면이 든 팩.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from make_packs import write_odpack  # noqa: E402
from screen_html import pack_screens  # noqa: E402

WASM = ROOT / "crates/pad-sel/tests/fixtures/wasm/minipack.wasm"


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("out", type=Path)
    ap.add_argument("--needs", action="append", default=[])
    ap.add_argument("--pack-api", type=int, default=4)
    ap.add_argument("--screen", type=Path)
    ap.add_argument("--serial", type=int, default=1)
    args = ap.parse_args(argv)
    screens, files = pack_screens(ROOT / "screen-kit/sample", {"echo"})
    if args.screen:
        files[screens[0]["entry"]] = args.screen.read_bytes()
    screens[0]["needs"] += args.needs
    files |= {"app/pack.wasm": WASM.read_bytes(), "app/cat/CAT_A.json": b"{}", "app/cat/CAT_B.json": b"{}",
              "data/tools/echo/tool.json": b'{"id": "echo"}'}
    folder = args.out.with_suffix(".src")
    rows = []
    for rel, data in sorted(files.items()):
        (folder / rel).parent.mkdir(parents=True, exist_ok=True)
        (folder / rel).write_bytes(data)
        rows.append({"path": rel, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()})
    meta = {"pack_format": 1, "name": "SAMPLE", "title": "견본 계산기", "version": f"v{args.serial}", "serial": args.serial,
            "requires": {"pack_api": args.pack_api, "abi": 1}, "tools": ["echo"], "catalogs": {}, "input_keys": {"echo": ["a", "b"]},
            "wasm": {"abi": 1, "sha256": hashlib.sha256(files["app/pack.wasm"]).hexdigest(), "calls": ["echo"], "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"]},
            "screens": screens, "files": rows}
    args.out.unlink(missing_ok=True)
    write_odpack(args.out, folder, (json.dumps(meta, ensure_ascii=False, indent=1) + "\n").encode("utf-8"), None, rows)
    print(args.out, args.out.stat().st_size)
    return 0


if __name__ == "__main__":
    sys.exit(main())
