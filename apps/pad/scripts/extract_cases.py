"""grammar.md §9 사례표 → crates/pad-parse/tests/cases.tsv (번호, statement|fragment, 기대 패드 텍스트).

사용: py -3 scripts/extract_cases.py crates/pad-parse/grammar.md crates/pad-parse/tests/cases.tsv
"""
import re
import sys

KIND = {"문장": "statement", "조각": "fragment"}


def main(src: str, dst: str) -> None:
    text = open(src, encoding="utf-8").read()
    sec = text.split("\n## 9.", 1)[1].split("\n## ", 1)[0]
    rows = []
    for line in sec.splitlines():
        m = re.match(r"\|\s*(\d+)\s*\|(.*)\|\s*$", line)
        if not m:
            continue
        cells = [c.strip() for c in m.group(2).split("|")]
        expected = re.fullmatch(r"`([^`]+)`", cells[2])
        if cells[0] not in KIND or not expected:
            sys.exit(f"사례 {m.group(1)} 칸 모양이 다르다: {line}")
        rows.append(f"{m.group(1)}\t{KIND[cells[0]]}\t{expected.group(1)}")
    with open(dst, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(rows) + "\n")
    print(f"{len(rows)} 건 → {dst}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
