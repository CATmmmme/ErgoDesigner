"""icons/*.svg(Lucide 원본, ISC) → icons.js(요소 목록). 아이콘을 더하면 원본 SVG 를 icons/ 에 복사하고 이 파일을 다시 돈다.

    py -3 web/vendor/lucide/build_icons.py
"""
from __future__ import annotations

import json
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
NS = "{http://www.w3.org/2000/svg}"
KEEP = {"path", "circle", "rect", "line", "polyline", "polygon", "ellipse"}


def nodes(svg: Path) -> list:
    root = ET.parse(svg).getroot()
    out = []
    for el in root.iter():
        tag = el.tag.replace(NS, "")
        if tag in KEEP:
            out.append([tag, dict(el.attrib)])
    return out


def main() -> None:
    icons = {p.stem: nodes(p) for p in sorted((HERE / "icons").glob("*.svg"))}
    version = (HERE / "VERSIONS.md").read_text("utf-8").split("lucide-static ", 1)[1].split()[0]
    body = ",\n".join(f"  {json.dumps(k)}: {json.dumps(v, ensure_ascii=False, separators=(',', ':'))}" for k, v in icons.items())
    js = (f"// 이 파일은 build_icons.py 가 만든다(손으로 고치지 않음). Lucide {version}, ISC — LICENSE 참고.\n"
          f"export const LUCIDE_VERSION = {json.dumps(version)};\nexport const ICONS = {{\n{body}\n}};\n")
    (HERE / "icons.js").write_text(js, "utf-8", newline="\n")
    print(f"icons.js: {len(icons)}개")


if __name__ == "__main__":
    main()
