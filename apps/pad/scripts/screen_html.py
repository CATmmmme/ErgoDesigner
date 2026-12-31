"""계산기 화면(팩의 `screens`)을 바깥 자원 없는 html 한 파일로 묶는다(R0768). 설계 원본: Odyssey work/engineer/ergodesigner/팩-화면-설계.md 5단계.

    py -3 scripts/screen_html.py <화면 폴더> --out <폴더>      (손으로 볼 때. 팩은 bundle_selector.py 가 이 파일의 함수를 부른다)

화면 폴더에는 `screens.json` 이 있다:
    {"scripts": ["a.js", …], "styles": ["a.css", …],
     "screens": [{"id", "title", "tool", "needs": [창구…], "wants": [창구…]}, …]}
html 하나 = 앱 CSS 에서 고른 단추·칸·표 규칙 + styles + 창구 코드(link.js·screen.js) + `ergoScreenInfo` + scripts(적힌 순서).
같은 폴더의 화면들은 코드를 같이 쓰고 `window.ergoScreenInfo`({id, title, tool})로 저를 가린다.
"""
from __future__ import annotations

import argparse
import html
import json
import re
import sys
from pathlib import Path

PAD_ROOT = Path(__file__).resolve().parents[1]
WEB = PAD_ROOT / "crates/pad-app/web"
KIT = [WEB / "calc/link.js", PAD_ROOT / "screen-kit/screen.js"]
LOOK_JS = WEB / "calc/host.js"
#: 팩 안 자리와 상한 — 패드 `pad-sel/src/screen_decl.rs` 와 같은 값이어야 한다
SCREENS_DST = "app/screens"
MAX_SCREEN_BYTES = 4 * 1024 * 1024
SCREEN_ID = re.compile(r"[a-z][a-z0-9_-]{0,47}\Z")
WANT = re.compile(r"[a-z]+@[1-9][0-9]*(/[a-z]+\.[a-z_]+)?\Z")
KEYS = {"id", "title", "tool", "needs", "wants"}


def app_ports() -> set[str]:
    """앱이 여는 창구와 요청 이름(`calc/link.js` 의 APP_PORTS)."""
    body = re.search(r"const APP_PORTS = Object\.freeze\(\{(.*?)\}\);", KIT[0].read_text(encoding="utf-8"), re.S)[1]
    rows = re.findall(r'"([a-z]+@\d+)": \[([^\]]*)\]', body)
    return {port for port, _ in rows} | {f"{port}/{name}" for port, names in rows for name in re.findall(r'"([^"]+)"', names)}


#: 앱 CSS 에서 화면에 넣어 주는 것 — 이 선택자만으로 된 규칙. 앱의 단추·칸·표가 바뀌면 화면도 다음에 묶을 때 따라간다.
APP_RULES = {
    "app.css": re.compile(r"(\*|\[hidden\]|button|input|select|textarea|select option|select optgroup|button:disabled|:focus-visible|input\[type=\"(checkbox|radio)\"\])\Z"),
    "workbench/workbench.css": re.compile(r"\.wb-(grow|state|btn|dim|empty|in|num|table|scroll)(?![\w-])[^.]*(\.(primary|danger|on|wb-num)(?![\w-])[^.]*)?\Z"),
}


def fail(msg: str):
    raise SystemExit(msg)


def top_rules(css: str) -> list[tuple[str, str]]:
    """맨 바깥 규칙들 [(선택자, 본문)]. `@media` 같은 묶음은 건너뛴다(화면은 폭을 스스로 정한다)."""
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    out, depth, start, head = [], 0, 0, ""
    for i, c in enumerate(css):
        if c == "{":
            if depth == 0:
                head, start = css[start:i].strip(), i + 1
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                if not head.startswith("@"):
                    out.append((head, css[start:i].strip()))
                start = i + 1
    return out


def app_css() -> str:
    lines = []
    for rel, wanted in APP_RULES.items():
        for head, body in top_rules((WEB / rel).read_text(encoding="utf-8")):
            keep = [s.strip() for s in re.split(r",(?![^(]*\))", head) if wanted.match(s.strip())]
            if keep:
                lines.append(f"{', '.join(keep)} {{ {body} }}")
    return "\n".join(lines)


def look_vars() -> set[str]:
    """앱이 화면에 보내는 색·글꼴 이름(host.js `LOOK_VARS`)."""
    found = re.search(r"LOOK_VARS = Object\.freeze\((\[.*?\])\)", LOOK_JS.read_text(encoding="utf-8"), re.S)
    return set(json.loads(found.group(1)))


def check_vars(css: str, where: str) -> None:
    """화면이 쓰는 색 이름은 앱이 보내는 것이거나 화면이 스스로 정한 것이어야 한다 — 아니면 그 색이 조용히 빠진다."""
    given = look_vars() | {"scale"} | set(re.findall(r"--([\w-]+)\s*:", css))
    if missing := sorted(set(re.findall(r"var\(--([\w-]+)\)", css)) - given):
        fail(f"{where}: 앱이 보내지 않는 색 이름 {', '.join(missing)}")


def read_screens(folder: Path) -> dict:
    """screens.json 을 읽고 모양을 본다. 오타 난 키는 여기서 막는다(앱은 모르는 키를 무시한다)."""
    path = folder / "screens.json"
    try:
        top = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        fail(f"{path}: 읽지 못했다: {e}")
    if not isinstance(top, dict) or set(top) - {"scripts", "styles", "screens"} or not top.get("scripts") or not top.get("screens"):
        fail(f"{path}: {{scripts, styles, screens}} 모양이 아니다")
    for rel in [*top["scripts"], *top.get("styles", [])]:
        p = folder / rel
        if not p.resolve().is_relative_to(folder.resolve()) or not p.is_file():
            fail(f"{path}: 파일이 없거나 폴더 밖이다: {rel}")
    seen: set[str] = set()
    for s in top["screens"]:
        where = f"{path} 의 화면 {s.get('id')!r}"
        if unknown := sorted(set(s) - KEYS):
            fail(f"{where}: 모르는 키 {', '.join(unknown)}")
        if not isinstance(s.get("id"), str) or not SCREEN_ID.match(s["id"]) or s["id"] in seen:
            fail(f"{where}: id 가 올바르지 않거나 겹친다")
        seen.add(s["id"])
        if not all(isinstance(s.get(k), str) and s[k].strip() for k in ("title", "tool")):
            fail(f"{where}: title·tool 이 없다")
        for key in ("needs", "wants"):
            if bad := [w for w in s.get(key, []) if not isinstance(w, str) or not WANT.match(w)]:
                fail(f"{where}: {key} 는 '창구@번호' 또는 '창구@번호/요청' 이다: {bad}")
            if odd := [w for w in s.get(key, []) if w not in app_ports()]:
                print(f"경고: {where}: {key} 의 {', '.join(odd)} 는 이 저장소의 앱에 없는 창구다(오타인지 볼 것)", file=sys.stderr)
    return top


def inline(path: Path) -> str:
    text = path.read_text(encoding="utf-8").replace("\r\n", "\n").strip("\n")
    if re.search(r"</(script|style)|<!--", text, re.I):
        fail(f"{path.name}: html 안에 넣을 수 없는 글(</script, </style, <!--)이 있다")
    return text


def screen_html(folder: Path, top: dict, screen: dict) -> bytes:
    css = "\n".join([app_css(), "html, body { height: 100%; }\nbody { margin: 0; font: 400 calc(14px * var(--scale, 1))/1.25 var(--font); color: var(--text); background: var(--bg); }",
                     *(inline(folder / rel) for rel in top.get("styles", []))])
    check_vars(css, f"{folder.name}/{screen['id']}")
    info = json.dumps({k: screen[k] for k in ("id", "title", "tool")}, ensure_ascii=False).replace("<", "\\u003c")
    scripts = [*(inline(p) for p in KIT), f"window.ergoScreenInfo = {info};", *(inline(folder / rel) for rel in top["scripts"])]
    body = "\n".join(f"<script>\n{s}\n</script>" for s in scripts)
    page = f'<!doctype html>\n<html lang="ko">\n<head>\n<meta charset="utf-8">\n<title>{html.escape(screen["title"])}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{body}\n</body>\n</html>\n'
    data = page.encode("utf-8")
    if len(data) > MAX_SCREEN_BYTES:
        fail(f"{folder.name}/{screen['id']}: 화면이 너무 크다({len(data)} > {MAX_SCREEN_BYTES} 바이트)")
    return data


def pack_screens(folder: Path, tools: set[str]) -> tuple[list[dict], dict[str, bytes]]:
    """화면 폴더에서 `tools`(한 팩의 도구)의 화면만 → (pack.json `screens`, {팩 안 경로: html})."""
    top = read_screens(folder)
    rows, files = [], {}
    for s in top["screens"]:
        if s["tool"] not in tools:
            continue
        entry = f"{SCREENS_DST}/{s['id']}.html"
        files[entry] = screen_html(folder, top, s)
        rows.append({"id": s["id"], "title": s["title"], "tool": s["tool"], "entry": entry, "needs": s.get("needs", []), "wants": s.get("wants", [])})
    return rows, files


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("folder", type=Path)
    ap.add_argument("--out", required=True, type=Path)
    args = ap.parse_args(argv)
    top = read_screens(args.folder)
    args.out.mkdir(parents=True, exist_ok=True)
    for s in top["screens"]:
        data = screen_html(args.folder, top, s)
        (args.out / f"{s['id']}.html").write_bytes(data)
        print(s["id"], len(data))
    return 0


if __name__ == "__main__":
    sys.exit(main())
