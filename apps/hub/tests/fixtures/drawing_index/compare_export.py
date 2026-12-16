# -*- coding: utf-8 -*-
"""두 검색 통합문서(xlsx)의 눈에 보이는 내용을 openpyxl 로 읽어 비교한다 — 시트 이름·보임/숨김·칸 값·수식·서식·열 너비·병합·고정·하이퍼링크·조건부 서식·
데이터 검증·문서 속성. 사용: python compare_export.py <기준 xlsx> <비교 xlsx>   (같으면 '차이 없음', 다르면 항목별로 한 줄씩)
같다고 보는 차이(모양은 같고 표현만 다른 것):
  - 열 너비 0.2 이내·행 높이 0.3 이내(rust_xlsxwriter 는 픽셀로 받아 올림 차이가 난다). 숨긴 열은 너비를 보지 않는다. 열 범위(min~max)는 칸마다 풀어 비교한다.
  - 글꼴 크기·색을 적지 않은 칸(크기 None·색 None)은 기본값(11·본문 글자색 theme1)과 같다.
"""
import sys
from openpyxl import load_workbook
from openpyxl.utils import get_column_letter


def color(c):
    if c is None:
        return None
    v = getattr(c, "rgb", None)
    if isinstance(v, str):
        return v[-6:].upper()
    t = getattr(c, "theme", None)
    return "theme%s" % t if t is not None else None


def cell_info(c):
    f, fl, a, b = c.font, c.fill, c.alignment, c.border
    return {
        "v": c.value,
        "nf": c.number_format,
        "font": (f.name, f.sz or 11.0, bool(f.b), bool(f.i), color(f.color) or "theme1"),
        "fill": (fl.fill_type, color(fl.fgColor) if fl.fill_type else None),
        "al": (a.horizontal, a.vertical, bool(a.wrap_text), a.indent),
        "bd": tuple((getattr(getattr(b, s), "style", None), color(getattr(getattr(b, s), "color", None)) if getattr(getattr(b, s), "style", None) else None) for s in ("left", "right", "top", "bottom")),
    }


def sheet_info(ws):
    d = {"state": ws.sheet_state, "dim": ws.dimensions, "freeze": ws.freeze_panes, "merged": sorted(str(m) for m in ws.merged_cells.ranges),
         "autofilter": ws.auto_filter.ref, "tab": color(ws.sheet_properties.tabColor), "grid": ws.sheet_view.showGridLines,
         "zoom": ws.sheet_view.zoomScale, "protect": bool(ws.protection.sheet)}
    cols = {}
    for k, v in sorted(ws.column_dimensions.items()):
        if v.hidden or v.width:
            for i in range(v.min or 0, (v.max or v.min or 0) + 1):
                cols[get_column_letter(i)] = (bool(v.hidden), 0.0 if v.hidden else float(v.width or 0))
    d["cols"] = cols
    d["rows"] = {k: (bool(v.hidden), v.height) for k, v in sorted(ws.row_dimensions.items()) if v.hidden or v.height}
    d["cells"] = {c.coordinate: cell_info(c) for row in ws.iter_rows() for c in row if c.value is not None or c.has_style}
    d["links"] = {c.coordinate: (c.hyperlink.target, c.hyperlink.location, c.hyperlink.display) for row in ws.iter_rows() for c in row if c.hyperlink}
    cf = []
    for rng, rules in ws.conditional_formatting._cf_rules.items():
        for r in rules:
            dx = r.dxf
            cf.append((str(rng.sqref), r.type, r.operator, tuple(r.formula or ()), r.priority,
                       (color(dx.font.color) if dx and dx.font else None, bool(dx.font.b) if dx and dx.font else None, color(dx.fill.bgColor) if dx and dx.fill else None)))
    d["cf"] = sorted(cf, key=str)
    d["dv"] = sorted((str(v.sqref), v.type, v.formula1, v.formula2, v.operator, bool(v.allow_blank)) for v in ws.data_validations.dataValidation)
    return d


def book_info(path):
    wb = load_workbook(path)
    p = wb.properties
    return {"sheets": wb.sheetnames, "active": wb.active.title if wb.active else None, "props": (p.creator, p.title, p.subject, p.description, p.keywords, p.category),
            "names": sorted(wb.defined_names.keys()) if hasattr(wb.defined_names, "keys") else [], "sh": {ws.title: sheet_info(ws) for ws in wb.worksheets}}


a, b = book_info(sys.argv[1]), book_info(sys.argv[2])
diffs = []


def walk(x, y, path):
    if isinstance(x, dict) and isinstance(y, dict):
        for k in sorted(set(x) | set(y), key=str):
            if k not in x:
                diffs.append("%s/%s: 비교 쪽에만 있음 %r" % (path, k, y[k]))
            elif k not in y:
                diffs.append("%s/%s: 기준 쪽에만 있음 %r" % (path, k, x[k]))
            else:
                walk(x[k], y[k], "%s/%s" % (path, k))
    elif isinstance(x, tuple) and isinstance(y, tuple) and "/cols/" in path and len(x) == 2:
        if x[0] != y[0] or abs(x[1] - y[1]) > 0.2:
            diffs.append("%s: %r != %r" % (path, x, y))
    elif "/rows/" in path and isinstance(x, tuple) and len(x) == 2:
        if x[0] != y[0] or abs((x[1] or 0) - (y[1] or 0)) > 0.3:
            diffs.append("%s: %r != %r" % (path, x, y))
    elif x != y:
        diffs.append("%s: %r != %r" % (path, x, y))


walk(a, b, "")
print("\n".join(diffs[:60]) if diffs else "차이 없음")
if len(diffs) > 60:
    print("… 외 %d건" % (len(diffs) - 60))
