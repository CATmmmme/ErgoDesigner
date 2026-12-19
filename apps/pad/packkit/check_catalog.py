"""표준 카탈로그 JSON(`catalog/1`)과 선정 결과 사례(`tool-result/1`) 검사 — 표준 라이브러리만. 규격은 CATALOG_SPEC.md.

    python check_catalog.py [--legacy] [--notes-root 폴더] [--pdf-root 폴더] 경로...

- 경로는 .json 파일이나 폴더(아래 *.json 전부). 오류가 하나라도 있으면 종료 코드 1, 경고만 있으면 0.
- `spec` 이 없는 파일은 오류다. `--legacy` 를 주면 `spec` 없는 파일의 문제는 모두 경고로 낮춘다(옛 자료는 고치지 않는다).
- `--notes-root` 를 주면 `<폴더>/<manufacturer>/<series>/` 의 SOURCE.txt·NOTES.md·AUDIT.md 를 본다.
- `--pdf-root` 를 주면 `<폴더>/<source.file>` 의 sha256 을 JSON 과 견준다.
- 글에는 값 대신 자리(`models[3]`)만 적는다 — 출력을 남에게 보여도 카탈로그 값이 새지 않게.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
import sys
from pathlib import Path, PureWindowsPath

CATALOG, RESULT = "catalog/1", "tool-result/1"
SECTIONS = ("formulas", "tables", "models", "examples", "unclear")
SOURCE_REQ = {"file": str, "sha256": str, "pages_total": int, "language": str, "printed_page_format": str}
SOURCE_OPT = {"catalog_no", "title", "edition", "pages_read", "scanned", "notes"}
MAKER = re.compile(r"[A-Z][A-Z0-9_]*\Z")  # [사용자 2026-12-18] PACK_RULES.md '이름'
SERIES = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]*\Z")
TOOL_ID = re.compile(r"[a-z][a-z0-9_]*\Z")
SHA = re.compile(r"[0-9a-f]{64}\Z")
EMAIL = re.compile(r"[\w.+-]+@[\w-]+\.[\w.-]+")
PRIVATE_KEYS = {"author", "user", "user_name", "company", "customer", "email", "phone", "address"}
AUDIT_LINE = re.compile(r"^## 결과[ \t]*\n(?:[ \t]*\n)*오기:[ \t]*(\d+)[ \t]*·[ \t]*누락:[ \t]*(\d+)", re.M)  # '## 결과' 아래 첫 줄(빈 줄은 건넘)
NO_EXAMPLE = "예제 없음"


class Out:
    def __init__(self):
        self.err: list[str] = []
        self.warn: list[str] = []

    def e(self, where: str, msg: str):
        self.err.append(f"{where}: {msg}")

    def w(self, where: str, msg: str):
        self.warn.append(f"{where}: {msg}")


def is_int(v) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def is_num(v) -> bool:
    return is_int(v) or (isinstance(v, float) and math.isfinite(v))


def text(v) -> bool:
    return isinstance(v, str) and bool(v.strip())


def check_page(o: Out, where: str, it: dict, total, printed: bool = True):
    page, pages = it.get("page"), it.get("pages")
    if page is None and pages is None:
        return o.e(where, "page 도 pages 도 없다")
    for p in ([page] if page is not None else []) + (pages if isinstance(pages, list) else []):
        if not is_int(p) or p < 1 or (is_int(total) and p > total):
            o.e(where, "쪽은 1 이상 source.pages_total 이하의 정수다")
    if pages is not None and not (isinstance(pages, list) and pages):
        o.e(where, "pages 는 비지 않은 정수 배열이다")
    if "printed_page" in it and not isinstance(it["printed_page"], str):
        o.e(where, "printed_page 는 글자다")
    elif printed and "printed_page" not in it:
        o.w(where, "printed_page 없음")


def check_qty(o: Out, where: str, q):
    if not isinstance(q, dict) or "value" not in q:
        return o.e(where, "수치는 {value, unit} 객체다")
    v = q["value"]
    if isinstance(v, bool) or not (is_num(v) or isinstance(v, str)):
        o.e(where, "value 는 유한한 숫자나 글자다")
    if not text(q.get("unit")):
        o.e(where, "unit 이 없다(무차원은 \"-\")")


def items(o: Out, d: dict, sec: str) -> list[tuple[str, dict]]:
    v = d.get(sec)
    if not isinstance(v, list):
        o.e(sec, "배열이어야 한다(없으면 [])")
        return []
    out = []
    for i, it in enumerate(v):
        if isinstance(it, dict):
            out.append((f"{sec}[{i}]", it))
        else:
            o.e(f"{sec}[{i}]", "객체가 아니다")
    return out


def unique(o: Out, rows: list[tuple[str, dict]], key: str):
    seen = set()
    for where, it in rows:
        k = it.get(key)
        if not text(k):
            o.e(where, f"{key} 가 없다")
        elif k in seen:
            o.e(where, f"{key} 가 겹친다")
        else:
            seen.add(k)
    return seen


def check_source(o: Out, s) -> int | None:
    if not isinstance(s, dict):
        o.e("source", "객체 하나여야 한다(여러 PDF 는 JSON 을 나눈다)")
        return None
    for k, t in SOURCE_REQ.items():
        if not isinstance(s.get(k), t) or isinstance(s.get(k), bool):
            o.e("source", f"{k} 가 없거나 꼴이 틀리다")
    if extra := sorted(set(s) - set(SOURCE_REQ) - SOURCE_OPT):
        o.e("source", f"규격 밖 키 {extra}")
    if isinstance(s.get("sha256"), str) and not SHA.match(s["sha256"]):
        o.e("source", "sha256 은 소문자 16진 64자다")
    total = s.get("pages_total")
    if is_int(total) and total < 1:
        o.e("source", "pages_total 은 1 이상이다")
    check_file_path(o, s.get("file"))
    if "pages_read" in s and not (isinstance(s["pages_read"], list) and all(
            is_int(p) and 1 <= p and not (is_int(total) and p > total) for p in s["pages_read"])):
        o.e("source", "pages_read 는 1 이상 pages_total 이하의 정수(PDF 쪽) 배열이다")
    return total if is_int(total) else None


def rel_path(f) -> bool:
    """source.file 은 PDF 뿌리 기준 상대 경로, `/` 구분(절대 경로면 --pdf-root 를 벗어나고 PC 의 폴더 이름이 샌다)."""
    return isinstance(f, str) and "\\" not in f and not PureWindowsPath(f).anchor and ".." not in f.split("/")


def check_file_path(o: Out, f):
    if isinstance(f, str) and not rel_path(f):
        o.e("source.file", "PDF 뿌리 기준 상대 경로(`/` 구분, `..` 없이)다")


def check_catalog(o: Out, d: dict, path: Path, notes_root: Path | None, pdf_root: Path | None):
    maker, series = d.get("manufacturer"), d.get("series")
    if not (isinstance(maker, str) and MAKER.match(maker)):
        o.e("manufacturer", "대문자 영문으로 시작하는 영숫자·_ 여야 한다")
    elif path.parent.name != maker:
        o.e("manufacturer", "파일이 든 폴더 이름과 다르다")
    if not (isinstance(series, str) and SERIES.match(series)):
        o.e("series", "영숫자·_·- 여야 한다")
    elif path.stem != series:
        o.e("series", "파일 이름(확장자 뺀 것)과 다르다")
    total = check_source(o, d.get("source"))
    rows = {sec: items(o, d, sec) for sec in SECTIONS}
    for sec, rs in rows.items():
        for where, it in rs:
            check_page(o, where, it, total)
    formula_ids = unique(o, rows["formulas"], "id")
    unique(o, rows["tables"], "name")
    unique(o, rows["models"], "model")
    unique(o, rows["examples"], "id")
    for where, f in rows["formulas"]:
        if not text(f.get("expr")):
            o.e(where, "expr 가 없다(인쇄 그대로 옮긴 식)")
        if not (isinstance(f.get("result"), dict) and text(f["result"].get("unit"))):
            o.e(where, "result 에 unit(글자, 무차원은 \"-\")이 없다")
        vs = f.get("vars")
        if not isinstance(vs, dict) or not all(isinstance(v, dict) and text(v.get("unit")) for v in vs.values()):
            o.e(where, "vars 는 {기호: {unit, desc}} 다(unit 은 글자, 무차원은 \"-\")")
    for where, t in rows["tables"]:
        cols, body = t.get("columns"), t.get("rows")
        if not (isinstance(cols, list) and cols and all(isinstance(c, str) for c in cols)):
            o.e(where, "columns 는 비지 않은 글자 배열이다")
        elif not (isinstance(body, list) and all(isinstance(r, list) and len(r) == len(cols) for r in body)):
            o.e(where, "rows 의 각 행 길이가 columns 와 다르다")
    for where, m in rows["models"]:
        for k, v in m.items():
            if isinstance(v, dict) and "value" in v:
                check_qty(o, f"{where}.{k}", v)
            elif isinstance(v, dict) and any(is_num(x) for x in v.values()) and not text(v.get("unit")):
                o.e(f"{where}.{k}", "숫자 묶음에 unit 이 없다")
            elif k not in ("page", "pages") and is_num(v):
                o.e(f"{where}.{k}", "맨 숫자다 — {value, unit} 로 적는다")
    for where, ex in rows["examples"]:
        refs = ex.get("formulas")
        if not (isinstance(refs, list) and all(isinstance(r, str) and r in formula_ids for r in refs)):
            o.e(where, "formulas 가 formulas[].id 에 없는 식을 가리킨다")
        for part in ("inputs", "outputs"):
            q = ex.get(part)
            if not isinstance(q, dict):
                o.e(where, f"{part} 는 객체다")
                continue
            for k, v in q.items():
                check_qty(o, f"{where}.{part}.{k}", v)
                if part == "outputs" and isinstance(v, dict) and not text(v.get("printed")):
                    o.e(f"{where}.{part}.{k}", "printed(인쇄 글자 그대로 — 허용 오차의 근거)가 없다")
    for where, u in rows["unclear"]:
        if not (text(u.get("what")) and text(u.get("why"))):
            o.e(where, "what·why 가 없다")
    if isinstance(d.get("examples"), list) and not d["examples"] and not any(
            str(u.get("what", "")).startswith(NO_EXAMPLE) for _, u in rows["unclear"]):
        o.e("examples", f"비었으면 unclear 에 '{NO_EXAMPLE}…' 줄을 둔다")
    src = d.get("source") if isinstance(d.get("source"), dict) else {}
    if notes_root and isinstance(maker, str) and isinstance(series, str):
        check_notes(o, notes_root / maker / series, src.get("sha256"))
    if pdf_root and rel_path(src.get("file")):
        pdf = pdf_root / src["file"]
        if not pdf.is_file():
            o.e("source.file", "PDF 가 없다")
        elif hashlib.sha256(pdf.read_bytes()).hexdigest() != src.get("sha256"):
            o.e("source.sha256", "PDF 와 다르다")


def check_notes(o: Out, folder: Path, sha):
    texts = {}
    for name in ("SOURCE.txt", "NOTES.md", "AUDIT.md"):
        try:
            texts[name] = (folder / name).read_text(encoding="utf-8")
        except FileNotFoundError:
            o.e("노트", f"{name} 가 없다")
        except (OSError, UnicodeDecodeError) as e:
            o.e("노트", f"{name} 를 UTF-8 글로 읽지 못했다({type(e).__name__})")
    if "SOURCE.txt" in texts:
        m = re.search(r"^sha256:\s*(\S+)", texts["SOURCE.txt"], re.M)
        if not m or m.group(1) != sha:
            o.e("노트", "SOURCE.txt 의 sha256 이 JSON source.sha256 과 다르다")
    if "AUDIT.md" in texts:
        m = AUDIT_LINE.search(texts["AUDIT.md"])
        if not m:
            o.e("노트", "AUDIT.md 의 '## 결과' 아래 첫 줄이 '오기: n · 누락: n' 이 아니다")
        elif m.groups() != ("0", "0"):
            o.e("노트", "감사가 끝나지 않았다(오기·누락이 0 이 아니다)")


def check_private(o: Out, v, where: str = "$"):
    if isinstance(v, dict):
        for k, x in v.items():
            if k.lower() in PRIVATE_KEYS:
                o.e(f"{where}.{k}", "개인·회사 정보 칸은 옮기지 않는다")
            check_private(o, x, f"{where}.{k}")
    elif isinstance(v, list):
        for i, x in enumerate(v):
            check_private(o, x, f"{where}[{i}]")
    elif isinstance(v, str) and EMAIL.search(v):
        o.e(where, "이메일 주소가 있다")


def check_result(o: Out, d: dict):
    maker = d.get("manufacturer")
    if not (isinstance(maker, str) and MAKER.match(maker)):
        o.e("manufacturer", "대문자 영문으로 시작하는 영숫자·_ 여야 한다")
    if not (isinstance(d.get("tool"), dict) and text(d["tool"].get("name")) and text(d["tool"].get("version"))):
        o.e("tool", "{name, version} 객체다")
    total = None
    s = d.get("source")
    if not (isinstance(s, dict) and isinstance(s.get("file"), str) and SHA.match(str(s.get("sha256")))
            and is_int(s.get("pages_total"))):
        o.e("source", "{file, sha256, pages_total} 객체다")
    else:
        total = s["pages_total"]
        check_file_path(o, s["file"])
    tool = d.get("target_tool")
    if not (isinstance(tool, str) and TOOL_ID.match(tool)):
        o.e("target_tool", "소문자 영문으로 시작하는 영숫자·_ 여야 한다")
    elif isinstance(maker, str) and not tool.startswith(maker.lower() + "_"):
        o.w("target_tool", "제조사 접두가 없다(옛 도구면 그대로 둔다)")  # [사용자 2026-12-18] PACK_RULES.md '이름'
    if d.get("use") not in ("golden", "data"):
        o.e("use", "golden 또는 data 다")
    for part in ("inputs", "outputs"):
        q = d.get(part)
        if not (isinstance(q, dict) and q):
            o.e(part, "비지 않은 객체다")
            continue
        for k, v in q.items():
            where = f"{part}.{k}"
            check_qty(o, where, v)
            if isinstance(v, dict):
                check_page(o, where, v, total, printed=False)
                if not text(v.get("field")):
                    o.e(where, "field(결과 PDF 의 칸 이름 그대로)가 없다")
    check_private(o, d)


def check_file(path: Path, legacy: bool = False, notes_root: Path | None = None, pdf_root: Path | None = None) -> tuple[list[str], list[str]]:
    o = Out()
    try:
        d = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        o.e("파일", f"JSON 을 읽지 못했다({type(e).__name__})")
        return o.err, o.warn
    if not isinstance(d, dict):
        o.e("파일", "맨 위가 객체가 아니다")
        return o.err, o.warn
    spec = d.get("spec")
    if spec == RESULT:
        check_result(o, d)
    elif spec == CATALOG or spec is None:
        check_catalog(o, d, path, notes_root, pdf_root)
        if spec is None and legacy:
            return [], ["spec 없음: 옛 자료로 보고 경고만 낸다"] + o.err + o.warn
        if spec is None:
            o.err.insert(0, "spec 없음: 새 자료는 \"spec\": \"catalog/1\", 옛 자료면 --legacy")
    else:
        o.e("spec", f"모르는 판이다({CATALOG} 또는 {RESULT})")
    return o.err, o.warn


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description="표준 카탈로그 JSON·선정 결과 사례 검사")
    ap.add_argument("paths", nargs="+", type=Path)
    ap.add_argument("--legacy", action="store_true", help="spec 없는 옛 파일의 문제를 경고로 낮춘다")
    ap.add_argument("--notes-root", type=Path, help="노트 뿌리(<뿌리>/<manufacturer>/<series>/)")
    ap.add_argument("--pdf-root", type=Path, help="PDF 뿌리(source.file 의 기준)")
    ap.add_argument("--max", type=int, default=20, help="파일마다 보일 글 수(기본 20)")
    a = ap.parse_args(argv)
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(errors="replace")  # 윈도 콘솔(cp949)에서 못 찍는 글자로 멈추지 않게
    files = sorted({f for p in a.paths for f in ([p] if p.is_file() else p.rglob("*.json"))})
    n_err = n_warn = 0
    for f in files:
        err, warn = check_file(f, a.legacy, a.notes_root, a.pdf_root)
        n_err, n_warn = n_err + len(err), n_warn + len(warn)
        if err or warn:
            print(f"{f}: 오류 {len(err)} · 경고 {len(warn)}")
            lines = [f"  오류 {m}" for m in err] + [f"  경고 {m}" for m in warn]
            print("\n".join(lines[:a.max]) + (f"\n  … 외 {len(lines) - a.max}" if len(lines) > a.max else ""))
    print(f"파일 {len(files)} · 오류 {n_err} · 경고 {n_warn}")
    return 1 if n_err or not files else 0


if __name__ == "__main__":
    sys.exit(main())
