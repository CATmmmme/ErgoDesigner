"""손 시험(docs/manual-test.md)용 합성 .odpad 를 만든다: 수식 영역 N 개, 매 K 번째는 글 영역. 표준 라이브러리만 쓴다.

사용: py -3 scripts/make_manual_test_doc.py <출력.odpad> [--regions 5200] [--text-every 10]
- 모양은 pad-file 의 encode 와 같다(crates/pad-file/src/encode.rs: id·meta·sections[kind·regions·children], 영역 type·calc_on·source/body).
- 수식은 서로 이름이 겹치지 않는 `x<번호> := <번호> m` 이라 문서 전체가 오류 없이 계산된다.
- 쪽 수는 이 파일이 정하지 않는다: print_smoke.mjs 의 300영역(수식 2 : 글 1)이 12쪽(영역 25개/쪽)이었다는 것이 어림의 근거일 뿐이다 — 실제 쪽 수는 PDF 에서 읽는다.
"""

import argparse
import json
from pathlib import Path


def region(i, text_every):
    if text_every and i % text_every == text_every - 1:
        body = {"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": f"글 영역 {i}: 합성 시험용 한 줄"}]}]}
        return {"id": f"r{i}", "type": "text", "calc_on": True, "body": body}
    return {"id": f"r{i}", "type": "math", "calc_on": True, "source": f"x{i} := {i} m"}


def document(regions, text_every):
    return {
        "id": "manual-test",
        "meta": {"title": f"손 시험 합성 {regions}영역", "format_version": {"major": 1, "minor": 0}, "units_system": "SI"},
        "sections": [
            {"id": "s1", "name": "본문", "kind": "flow", "regions": [region(i, text_every) for i in range(regions)], "children": []},
        ],
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--regions", type=int, default=5200)
    ap.add_argument("--text-every", type=int, default=10, help="N 번째마다 글 영역(0 이면 글 영역 없음)")
    a = ap.parse_args()
    if a.regions < 1 or a.text_every < 0 or a.text_every == 1:
        ap.error("--regions 는 1 이상, --text-every 는 0 또는 2 이상이어야 합니다(1 이면 수식이 없다)")
    out = Path(a.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(document(a.regions, a.text_every), ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    last = max(i for i in range(a.regions) if region(i, a.text_every)["type"] == "math")
    print(f"{out} 에 {a.regions} 영역을 썼습니다")
    print(f"첫 수식 이름: x0 · 마지막 수식 이름: x{last}")


if __name__ == "__main__":
    main()
