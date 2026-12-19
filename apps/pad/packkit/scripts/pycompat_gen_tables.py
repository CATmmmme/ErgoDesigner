#!/usr/bin/env python3
"""`rust/pycompat/src/unitables.rs` 를 만든다.

파이썬 `repr(str)` 은 `str.isprintable()` 이 거짓인 글자를 `\\x..`·`\\u....` 로 바꾸고, 서식 지정자의 폭·정밀도 숫자는
`unicodedata.decimal` 이 있는 모든 글자를 받는다. Rust 표준 라이브러리의 같은 성질은 유니코드 판·범주 정의가 달라
어긋날 수 있어, 쓰는 파이썬의 표를 그대로 옮긴다. 표준 라이브러리만 쓴다.
사용: `python scripts/pycompat_gen_tables.py [--check]` (`--check` 는 파일이 최신인지만 본다).
"""
from __future__ import annotations

import argparse
import sys
import unicodedata
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "rust" / "pycompat" / "src" / "unitables.rs"


def nonprintable_ranges() -> list[tuple[int, int]]:
    ranges: list[tuple[int, int]] = []
    start = None
    for cp in range(0x110000):
        if 0xD800 <= cp <= 0xDFFF:   # 서로게이트는 Rust char 가 아니다 — 표에서 뺀다
            bad = False
        else:
            bad = not chr(cp).isprintable()
        if bad and start is None:
            start = cp
        elif not bad and start is not None:
            ranges.append((start, cp - 1))
            start = None
    if start is not None:
        ranges.append((start, 0x10FFFF))
    return ranges


def decimal_run_starts() -> list[int]:
    starts = []
    for cp in range(0x110000):
        if unicodedata.decimal(chr(cp), None) == 0:
            for k in range(10):
                if unicodedata.decimal(chr(cp + k), None) != k:
                    raise SystemExit(f"U+{cp:04X} 에서 시작한 십진 숫자열이 0~9 로 이어지지 않는다")
            starts.append(cp)
    # 0~9 가 아닌 십진 값이 열 개 묶음 밖에 있는지 확인
    covered = {s + k for s in starts for k in range(10)}
    for cp in range(0x110000):
        if unicodedata.decimal(chr(cp), None) is not None and cp not in covered:
            raise SystemExit(f"U+{cp:04X} 가 열 개 묶음 밖의 십진 숫자다")
    return starts


def render() -> str:
    npr = nonprintable_ranges()
    dec = decimal_run_starts()
    lines = [
        "//! 생성 파일 — 고치지 말고 `scripts/pycompat_gen_tables.py` 를 다시 돌린다.",
        f"//! 만든 판: Python {sys.version.split()[0]}, 유니코드 데이터 {unicodedata.unidata_version}.",
        "",
        "/// `str.isprintable()` 이 거짓인 글자 범위(양 끝 포함, 서로게이트 제외, 오름차순). `repr(str)` 이 이스케이프하는 글자.",
        "#[rustfmt::skip]",
        f"pub(crate) static NONPRINTABLE: [(u32, u32); {len(npr)}] = [",
    ]
    for i in range(0, len(npr), 4):
        lines.append("    " + " ".join(f"(0x{a:X}, 0x{b:X})," for a, b in npr[i:i + 4]))
    lines += [
        "];",
        "",
        "/// 십진 숫자(`unicodedata.decimal`) 열 개 묶음의 시작 글자(0 에 해당) — 서식 지정자 폭·정밀도에 쓰인다.",
        "#[rustfmt::skip]",
        f"pub(crate) static DECIMAL_DIGIT_STARTS: [u32; {len(dec)}] = [",
    ]
    for i in range(0, len(dec), 8):
        lines.append("    " + " ".join(f"0x{a:X}," for a in dec[i:i + 8]))
    lines += ["];", ""]
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    text = render()
    if args.check:
        ok = OUT.is_file() and OUT.read_text(encoding="utf-8") == text
        print("최신" if ok else "낡음")
        return 0 if ok else 1
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"{OUT} 썼다")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
