"""공용 색·글꼴 원본(orca-ui/tokens.json)에서 패드 web/tokens.css 를 만든다 — 패드에 따로 고친 사본을 두지 않는다(design-plan 8절 머리, R0546).

    py -3 scripts/gen_tokens.py            # tokens.css 를 다시 쓴다
    py -3 scripts/gen_tokens.py --check    # 파일이 원본과 같은지만 본다(다르면 종료코드 1)
원본 위치: 환경변수 ORCA_UI_TOKENS 또는 기본 저장소 루트 orca-ui/tokens.json (읽기만 한다).
- 어두운 판만 만든다(R0620, 사용자 2026-11-20 "밝은 테마는 다 뺄 거야"): :root 하나에 color.dark 값을 쓴다. 밝은 판·OS 설정 분기·data-theme 규칙은 없다.
- 변수 이름은 토큰 키 그대로 `--<키>`, 글꼴은 `--font`·`--font-mono`.
- 탭 모음 색은 토큰에 없어 tokens.css 에 넣지 않는다(web/app.css, [사용자 2026-11-08]).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "crates" / "pad-app" / "web" / "tokens.css"
DEFAULT_SRC = str(Path(__file__).resolve().parents[3] / "orca-ui" / "tokens.json")


def block(selector: str, colors: dict[str, str], extra: dict[str, str] | None = None) -> str:
    rows = {**{f"--{k}": v for k, v in colors.items()}, **(extra or {})}
    return selector + " {\n" + "".join(f"  {k}: {v};\n" for k, v in rows.items()) + "}\n"


def render(raw: bytes) -> str:
    tok = json.loads(raw)
    font = {"--font": tok["font"]["family"], "--font-mono": tok["font"]["mono"]}
    # 질문 창 뒤 덮개(elevation.scrim)도 어두운 판 값.
    dark = {**tok["color"]["dark"], "scrim": tok["elevation"]["dark"]["scrim"]}
    sha = hashlib.sha256(raw).hexdigest()[:16]
    head = f"/* 만든 것: scripts/gen_tokens.py — 고치지 않는다. 원본 orca-ui/tokens.json sha256 {sha} */\n"
    return head + block(":root", dark, font)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    src = Path(os.environ.get("ORCA_UI_TOKENS", DEFAULT_SRC))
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
