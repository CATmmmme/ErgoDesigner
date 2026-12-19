#!/usr/bin/env python3
"""파이썬 `unicodedata.normalize("NFKC", s)` 의 Rust 판(`rust/pycompat/src/nfkc.rs`)이 쓰는 자료표와 대조용 표본을 만든다.

외부 의존성 0 이라 유니코드 표를 소스에 둔다. 표는 이 스크립트를 돌리는 파이썬의 `unicodedata`(`unidata_version`)에서 뽑으며, 맨 위 주석에 그 버전을 적는다.
  · NFKD: 호환 분해가 있는 글자 → 완전 분해(재귀 전개된 글자들). 한글 음절(AC00~D7A3)은 알고리즘이라 뺀다.
  · CCC: 결합 클래스가 0 이 아닌 글자.
  · COMP: 정규 합성 쌍 (앞, 뒤) → 합친 글자(합성 제외 목록은 `normalize("NFC", ...)` 가 합쳐 주는지로 거른다).
  · ND_STARTS: 십진 숫자(Nd) 묶음의 첫 글자 — 파이썬 `re` 의 `\\d` 와 `float()` 가 받는 글자(`pycompat::nfkc::decimal_value`).
사용: python scripts/rust_gen_nfkc.py --data rust/pycompat/src/nfkc_data.rs --samples rust/pycompat/tests/data/nfkc_samples.jsonl --decimal rust/pycompat/tests/data/decimal_samples.jsonl
"""
from __future__ import annotations

import argparse
import json
import random
import sys
import unicodedata as u
from pathlib import Path


def esc(s: str) -> str:
    return "".join(f"\\u{{{ord(c):X}}}" for c in s)


def tables() -> tuple[list, list, list]:
    nfkd, ccc, comp = [], [], []
    for cp in range(0x110000):
        if 0xD800 <= cp <= 0xDFFF or 0xAC00 <= cp <= 0xD7A3:
            continue
        c = chr(cp)
        n = u.normalize("NFKD", c)
        if n != c:
            nfkd.append((cp, n))
        k = u.combining(c)
        if k:
            ccc.append((cp, k))
        d = u.decomposition(c)
        if d and not d.startswith("<"):
            parts = d.split()
            if len(parts) == 2:
                a, b = (chr(int(x, 16)) for x in parts)
                if u.normalize("NFC", a + b) == c:
                    comp.append((ord(a), ord(b), cp))
    comp.sort()
    return nfkd, ccc, comp


def nd_starts() -> list[int]:
    """파이썬 정규식 `\\d` 와 `float()` 가 받는 십진 숫자(Nd). 값 0 인 글자를 묶음 머리로 삼고 이어진 열 글자가 0~9 인지 확인한다."""
    starts = []
    for cp in range(0x110000):
        d = u.decimal(chr(cp), -1)
        if d == 0:
            assert all(u.decimal(chr(cp + i), -1) == i for i in range(10)), hex(cp)
            starts.append(cp)
        elif d > 0:
            assert u.decimal(chr(cp - d), -1) == 0 and starts and cp - d >= starts[-1], hex(cp)
    return starts


def write_decimal_samples(path: Path) -> None:
    """십진 숫자 판정 대조표 — 모든 Nd 글자 + 경계(묶음 앞뒤)·아닌 글자 무작위. 줄: {"cp": 코드포인트, "d": 값 또는 -1}."""
    rng = random.Random(20261122)
    cps = {cp for cp in range(0x110000) if u.decimal(chr(cp), -1) >= 0}
    cps |= {cp + k for cp in list(cps) for k in (-1, 10)} | {rng.randrange(0x110000) for _ in range(3000)}
    cps = sorted(c for c in cps if 0 <= c < 0x110000 and not 0xD800 <= c <= 0xDFFF)
    path.write_text("".join(json.dumps({"cp": cp, "d": u.decimal(chr(cp), -1)}) + "\n" for cp in cps), encoding="utf-8")


def write_data(path: Path) -> None:
    nfkd, ccc, comp = tables()
    out = [f"//! 유니코드 {u.unidata_version} 정규화 자료표 — `scripts/rust_gen_nfkc.py` 가 만든다(손으로 고치지 않는다).\n",
           "#![allow(clippy::unreadable_literal)]\n\n",
           "/// 호환 분해가 있는 글자 → 완전 분해(NFKD). 글자 순.\n",
           f"pub static NFKD: [(u32, &str); {len(nfkd)}] = [\n"]
    out += [f'    (0x{cp:X}, "{esc(n)}"),\n' for cp, n in nfkd]
    out += ["];\n\n/// 결합 클래스가 0 이 아닌 글자. 글자 순.\n", f"pub static CCC: [(u32, u8); {len(ccc)}] = [\n"]
    out += [f"    (0x{cp:X}, {k}),\n" for cp, k in ccc]
    out += ["];\n\n/// 정규 합성 쌍 (앞, 뒤, 합친 글자). (앞, 뒤) 순.\n", f"pub static COMP: [(u32, u32, u32); {len(comp)}] = [\n"]
    out += [f"    (0x{a:X}, 0x{b:X}, 0x{c:X}),\n" for a, b, c in comp]
    out.append("];\n")
    starts = nd_starts()
    out += ["\n/// 십진 숫자(Nd) 묶음의 첫 글자(0). 한 묶음은 값 0~9 가 이어진 열 글자다. 글자 순.\n", f"pub static ND_STARTS: [u32; {len(starts)}] = [\n"]
    out += [f"    0x{cp:X},\n" for cp in starts]
    out.append("];\n")
    path.write_text("".join(out), encoding="utf-8")


def sample_texts(seed: int, count: int) -> list[str]:
    rng = random.Random(seed)
    nfkd, ccc, comp = tables()
    pools = [
        [chr(cp) for cp, _ in nfkd],
        [chr(cp) for cp, _ in ccc],
        [chr(a) for a, _, _ in comp] + [chr(b) for _, b, _ in comp] + [chr(c) for _, _, c in comp],
        [chr(c) for c in range(0x20, 0x7F)],
        [chr(c) for c in range(0x1100, 0x1200)] + [chr(c) for c in range(0xAC00, 0xAC00 + 600)],
        [chr(c) for c in range(0xFF01, 0xFF5F)] + ["　", "－", "‐", "‑", "–", "—", "−", "ø", "Å", "°", "℃", "²", "㎜", "ﬁ", "①"],
    ]
    texts = ["", "UBB16-80", "ＵＢＢ１６－８０", "WP 13 －100", "UL6-20 - LKC", "Å", "Å", "Å", "é", "ẛ̣", "ﬁ", "㎜", "한", "한",
             "ạ̇", "ạ̇", "שּׁ", "क़"]
    for _ in range(count):
        pool = rng.choice(pools)
        k = rng.randint(1, 8)
        parts = [rng.choice(rng.choice(pools) if rng.random() < 0.3 else pool) for _ in range(k)]
        texts.append("".join(parts))
    return texts


def write_samples(path: Path, count: int) -> None:
    seen, lines = set(), []
    for t in sample_texts(20261121, count):
        if t in seen:
            continue
        seen.add(t)
        lines.append(json.dumps({"in": t, "out": u.normalize("NFKC", t)}, ensure_ascii=False))
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--data")
    ap.add_argument("--samples")
    ap.add_argument("--decimal")
    ap.add_argument("--count", type=int, default=4000)
    args = ap.parse_args(argv)
    if args.data:
        write_data(Path(args.data))
    if args.samples:
        write_samples(Path(args.samples), args.count)
    if args.decimal:
        write_decimal_samples(Path(args.decimal))
    return 0


if __name__ == "__main__":
    sys.exit(main())
