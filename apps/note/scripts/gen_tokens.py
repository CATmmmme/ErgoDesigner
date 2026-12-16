"""공용 색·글꼴 원본(orca-ui/tokens.json)에서 노트 web/css/tokens.css 를 만든다 — 노트에 따로 고친 사본을 두지 않는다(패드 scripts/gen_tokens.py 와 같은 방식, 사용자 2026-11-08, Engineer note-0362).

    py -3 scripts/gen_tokens.py            # tokens.css 를 다시 쓴다
    py -3 scripts/gen_tokens.py --check    # 파일이 원본과 같은지만 본다(다르면 종료코드 1)
원본 위치: 환경변수 ORCA_UI_TOKENS 또는 기본 저장소 루트 orca-ui/tokens.json(읽기만 한다).
- :root 는 어두운 판(노트는 어두운 판만 쓴다, R0620 사용자 2026-11-20). 밝은 값은 인쇄·PDF 때만 붙는 :root[data-print] 로 남긴다(app.js printNote). 원본 tokens.json 은 그대로(다른 앱이 밝은 값을 쓴다).
- 변수 이름은 토큰 키 그대로 `--<키>`, 글꼴은 `--font`·`--font-mono`. 노트 옛 이름(--bg-side·--accent …)은 theme.css 별칭이 이 이름을 가리킨다.
- 구문 강조·그래프·블록 색·배경 그림 값 등 토큰에 없는 노트 전용 값은 theme.css 에 남는다.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "web" / "css" / "tokens.css"
DEFAULT_SRC = str(OUT.parents[4] / "orca-ui" / "tokens.json")  # 저장소 루트의 orca-ui


def block(selector: str, colors: dict[str, str], extra: dict[str, str] | None = None) -> str:
    rows = {**{f"--{k}": v for k, v in colors.items()}, **(extra or {})}
    return selector + " {\n" + "".join(f"  {k}: {v};\n" for k, v in rows.items()) + "}\n"


def render(raw: bytes) -> str:
    tok = json.loads(raw)
    light, dark = tok["color"]["light"], tok["color"]["dark"]
    font = {"--font": tok["font"]["family"], "--font-mono": tok["font"]["mono"]}
    m = tok.get("motion")  # 움직임 값(R0721) — web/motion.css 가 같은 이름을 씀
    if m:
        font |= {f"--motion-{k}": f"{v}ms" if k != "exit-ratio" else str(v) for k, v in m["duration"].items()}
        font |= {f"--ease-{k}": v.replace(",", ", ") for k, v in m["ease"].items()}
        font |= {f"--motion-dist-{k}": f"{v}px" for k, v in m["distance"].items()}
    light = {**light, "scrim": tok["elevation"]["light"]["scrim"]}
    dark = {**dark, "scrim": tok["elevation"]["dark"]["scrim"]}
    sha = hashlib.sha256(raw).hexdigest()[:16]
    head = f"/* 만든 것: scripts/gen_tokens.py — 고치지 않는다. 원본 orca-ui/tokens.json sha256 {sha} */\n"
    return head + block(":root", dark, font) + block(":root[data-print]", light)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    src = Path(os.environ.get("ORCA_UI_TOKENS", DEFAULT_SRC))
    if not src.exists():
        print(f"원본 {src} 이 없다 — 저장소 루트의 orca-ui 를 되돌리거나 ORCA_UI_TOKENS 를 지정한다")
        return 2
    css = render(src.read_bytes())
    if args.check:
        same = OUT.exists() and OUT.read_text(encoding="utf-8") == css
        print("tokens.css 가 원본과 같음" if same else "tokens.css 가 원본과 다름 — scripts/gen_tokens.py 를 다시 돌린다")
        return 0 if same else 1
    OUT.write_text(css, encoding="utf-8", newline="\n")
    print(f"{OUT} 를 썼다")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
