#!/usr/bin/env python3
"""공용 색·글꼴 원본(orca-ui/tokens.json)에서 web/css/tokens.css 를 만든다 — 사본을 손으로 고치지 않는다(ErgoNote scripts/gen_tokens.py 와 같은 방식).
    python3 scripts/gen_tokens.py            # tokens.css 를 다시 쓴다
    python3 scripts/gen_tokens.py --check    # 파일이 원본과 같은지만 본다(다르면 종료코드 1)
원본 위치: 환경변수 ORCA_UI_TOKENS 또는 저장소 루트 orca-ui/tokens.json(읽기만). 딥 테마(R0645)는 어두운 판 하나라 `color.dark` 만 쓰고, 딥이 따로 정하는 색(DEEP_OWN: 창 바탕·칸 색·포인트색 등)은 빼서 web/css/theme.css(맨 위 :root)가 정한다."""
import hashlib
import json
import os
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "web" / "css" / "tokens.css"
SRC = Path(os.environ.get("ORCA_UI_TOKENS") or OUT.parents[4] / "orca-ui" / "tokens.json")


# 원본 값이 파랑 포인트·옛 회색 판이라 딥 테마(web/css/theme.css)가 직접 정하는 키 — tokens.css 에 넣지 않는다
DEEP_OWN = {"bg", "card", "rail", "menu", "text-faint", "on-primary", "primary", "primary-bg", "primary-ink"}


def render(raw: bytes) -> str:
    tok = json.loads(raw)
    rows = {f"--{k}": v for k, v in tok["color"]["dark"].items() if k not in DEEP_OWN}
    rows["--scrim"] = tok["elevation"]["dark"]["scrim"]
    rows["--font"] = tok["font"]["family"]
    rows["--font-mono"] = tok["font"]["mono"]
    m = tok["motion"]   # 움직임(R0721) — web/vendor/motion.css 가 같은 이름의 변수를 쓴다(원본 orca-ui `docs/motion.md`)
    for k in ("fast", "base", "panel"):
        rows[f"--motion-{k}"] = f"{m['duration'][k]}ms"
    rows["--motion-exit-ratio"] = str(m["duration"]["exit-ratio"])
    for k in ("in", "out", "move"):
        rows[f"--ease-{k}"] = m["ease"][k]
    for k in ("small", "large"):
        rows[f"--motion-dist-{k}"] = f"{m['distance'][k]}px"
    head = f"/* 만든 것: scripts/gen_tokens.py — 고치지 않는다. 원본 orca-ui/tokens.json sha256 {hashlib.sha256(raw).hexdigest()[:16]} (color.dark, 딥이 정하는 색 뺌, motion) */\n"
    return head + ":root {\n" + "".join(f"  {k}: {v};\n" for k, v in rows.items()) + "}\n"


def main() -> int:
    text = render(SRC.read_bytes())
    if "--check" in sys.argv:
        same = OUT.is_file() and OUT.read_text(encoding="utf-8") == text
        print("tokens.css 는 원본과 같다" if same else "tokens.css 가 원본과 다르다 — gen_tokens.py 를 돌린다")
        return 0 if same else 1
    OUT.write_text(text, encoding="utf-8")
    print("wrote", OUT)
    return 0


if __name__ == "__main__":
    sys.exit(main())
