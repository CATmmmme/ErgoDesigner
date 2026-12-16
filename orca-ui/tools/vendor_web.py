"""orca-ui/web/* 를 앱 폴더로 사본으로 쓴다 — 앱에 손으로 고친 사본을 두지 않는다(각 앱 scripts/gen_tokens.py 와 같은 방식, R0721).

    python3 tools/vendor_web.py <대상 폴더>            # 사본을 다시 쓴다
    python3 tools/vendor_web.py <대상 폴더> --check    # 같은지만 본다(다르거나 없으면 종료코드 1)
사본 첫 줄에 원본 sha256 앞 16자리를 단다. 원본은 이 파일 옆 ../web/ 이다(읽기만).
"""
from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path

SRC = Path(__file__).resolve().parent.parent / "web"
HEAD = "만든 것: orca-ui tools/vendor_web.py — 고치지 않는다. 원본 web/{name} sha256 {sha}"


def render(path: Path) -> str:
    raw = path.read_bytes()
    sha = hashlib.sha256(raw).hexdigest()[:16]
    head = HEAD.format(name=path.name, sha=sha)
    line = f"/* {head} */" if path.suffix == ".css" else f"// {head}"
    return line + "\n" + raw.decode("utf-8")


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("dest")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    dest = Path(args.dest)
    files = sorted(p for p in SRC.iterdir() if p.is_file())
    bad = 0
    for p in files:
        want = render(p)
        out = dest / p.name
        if args.check:
            same = out.exists() and out.read_bytes().decode("utf-8") == want
            print(f"{'같음' if same else '다름'}: {out}")
            bad += not same
        else:
            dest.mkdir(parents=True, exist_ok=True)
            out.write_bytes(want.encode("utf-8"))
            print(f"썼다: {out}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
