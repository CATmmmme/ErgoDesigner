# -*- coding: utf-8 -*-
"""두 작업 폴더(py·rs)의 엑셀·복사 결과·요약 JSON 을 비교한다 — openpyxl 로 열어 칸 값·수식·서식·열 너비·행 높이·병합·숨김·메모·하이퍼링크·다른 시트·검증·조건부 서식·정의된 이름을 본다.
사용: python compare_xlsx.py <py 폴더> <rs 폴더> <이름>   → 차이를 줄로 찍고, 없으면 마지막에 '차이 없음'
(수식 계산 결과 캐시는 비교하지 않는다 — 원본(openpyxl)은 지우고 Rust 판은 남겨 두고 열 때 다시 계산하게 한다.)
"""
import glob
import json
import os
import sys

from openpyxl import load_workbook

py, rs, name = sys.argv[1:4]
diffs = []
BASES = {}


def nz(v, side):
    """작업 폴더 경로를 <W> 로 바꿔 두 쪽을 같은 모양으로 맞춘다(문자열일 때만)"""
    return v.replace(BASES[side], "<W>") if isinstance(v, str) else v


def d(msg):
    diffs.append(msg)


def cell_sig(c):
    f = c.font
    fill = c.fill
    b = c.border
    al = c.alignment
    return (
        f.name, f.sz, f.b, f.i, f.u, (f.color.rgb if f.color is not None and f.color.type == "rgb" else (f.color.theme if f.color is not None else None)),
        fill.fill_type, fill.fgColor.rgb if fill.fgColor is not None and fill.fgColor.type == "rgb" else None,
        c.number_format,
        al.horizontal, al.vertical, al.indent, al.wrap_text,
        tuple((getattr(b, s).style, getattr(b, s).color.rgb if getattr(b, s).color is not None else None) for s in ("left", "right", "top", "bottom")),
        c.style,
    )


def cmp_ws(a, b, label, sa="py", sb="rs"):
    if a.max_row != b.max_row or a.max_column != b.max_column:
        d("%s: 크기 %sx%s vs %sx%s" % (label, a.max_row, a.max_column, b.max_row, b.max_column))
    for r in range(1, max(a.max_row, b.max_row) + 1):
        for c in range(1, max(a.max_column, b.max_column) + 1):
            x, y = a.cell(r, c), b.cell(r, c)
            if nz(x.value, sa) != nz(y.value, sb):
                d("%s %s: 값 %r vs %r" % (label, x.coordinate, x.value, y.value))
            if x.has_style or y.has_style:
                if cell_sig(x) != cell_sig(y):
                    d("%s %s: 서식 %s vs %s" % (label, x.coordinate, cell_sig(x), cell_sig(y)))
            hx = nz(x.hyperlink.target, sa) if x.hyperlink else None
            hy = nz(y.hyperlink.target, sb) if y.hyperlink else None
            lx = x.hyperlink.location if x.hyperlink else None
            ly = y.hyperlink.location if y.hyperlink else None
            if (hx, lx) != (hy, ly):
                d("%s %s: 링크 %r vs %r" % (label, x.coordinate, (hx, lx), (hy, ly)))
            if x.hyperlink and y.hyperlink and x.hyperlink.ref != y.hyperlink.ref:
                d("%s %s: 링크 ref %r vs %r" % (label, x.coordinate, x.hyperlink.ref, y.hyperlink.ref))
            cx = (nz(x.comment.text, sa), x.comment.author) if x.comment else None
            cy = (nz(y.comment.text, sb), y.comment.author) if y.comment else None
            if cx != cy:
                d("%s %s: 메모 %r vs %r" % (label, x.coordinate, cx, cy))
    ca = {k: (v.width, v.hidden, v.min, v.max) for k, v in a.column_dimensions.items()}
    cb = {k: (v.width, v.hidden, v.min, v.max) for k, v in b.column_dimensions.items()}
    if ca != cb:
        d("%s: 열 너비·숨김 %s vs %s" % (label, ca, cb))
    ra = {k: (v.height, v.hidden) for k, v in a.row_dimensions.items() if v.height is not None or v.hidden}
    rb = {k: (v.height, v.hidden) for k, v in b.row_dimensions.items() if v.height is not None or v.hidden}
    if ra != rb:
        d("%s: 행 높이 %s vs %s" % (label, ra, rb))
    if sorted(map(str, a.merged_cells.ranges)) != sorted(map(str, b.merged_cells.ranges)):
        d("%s: 병합 %s vs %s" % (label, sorted(map(str, a.merged_cells.ranges)), sorted(map(str, b.merged_cells.ranges))))
    if a.freeze_panes != b.freeze_panes:
        d("%s: 틀 고정 %s vs %s" % (label, a.freeze_panes, b.freeze_panes))
    if a.sheet_state != b.sheet_state or a.sheet_properties.tabColor != b.sheet_properties.tabColor:
        d("%s: 시트 상태·탭 색" % label)
    if (a.auto_filter.ref or "") != (b.auto_filter.ref or ""):
        d("%s: 자동 필터 %s vs %s" % (label, a.auto_filter.ref, b.auto_filter.ref))
    dva = sorted((str(v.sqref), v.type, v.formula1) for v in a.data_validations.dataValidation)
    dvb = sorted((str(v.sqref), v.type, v.formula1) for v in b.data_validations.dataValidation)
    if dva != dvb:
        d("%s: 데이터 검증 %s vs %s" % (label, dva, dvb))
    cfa = sorted((str(k.sqref), [(r.type, r.formula, r.operator) for r in v]) for k, v in a.conditional_formatting._cf_rules.items())
    cfb = sorted((str(k.sqref), [(r.type, r.formula, r.operator) for r in v]) for k, v in b.conditional_formatting._cf_rules.items())
    if cfa != cfb:
        d("%s: 조건부 서식 %s vs %s" % (label, cfa, cfb))
    if str(a.print_title_rows) != str(b.print_title_rows):
        d("%s: 인쇄 제목" % label)


def cmp_files(fa, fb, label):
    wa, wb_ = load_workbook(fa), load_workbook(fb)
    if wa.sheetnames != wb_.sheetnames:
        d("%s: 시트 이름 %s vs %s" % (label, wa.sheetnames, wb_.sheetnames))
    for n in wa.sheetnames:
        if n in wb_.sheetnames:
            cmp_ws(wa[n], wb_[n], "%s[%s]" % (label, n))
    na = sorted((k, v.attr_text) for k, v in wa.defined_names.items())
    nb = sorted((k, v.attr_text) for k, v in wb_.defined_names.items())
    if na != nb:
        d("%s: 정의된 이름 %s vs %s" % (label, na, nb))


def tree(folder):
    out = {}
    for p in glob.glob(os.path.join(folder, "**", "*"), recursive=True):
        if os.path.isfile(p) and not p.endswith((".json", ".xlsx", ".tmp")) and "_user" not in p and os.sep + "tree" + os.sep not in p:
            out[os.path.relpath(p, folder)] = os.path.getsize(p)
    return out


BASES["py"], BASES["rs"] = py, rs
for fa in sorted(glob.glob(os.path.join(py, "*.xlsx"))):
    fb = os.path.join(rs, os.path.basename(fa))
    if not os.path.exists(fb):
        d("Rust 쪽에 없음: %s" % os.path.basename(fa))
        continue
    cmp_files(fa, fb, os.path.basename(fa))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from validate_xlsx import check as structure_check  # noqa: E402

for fb in glob.glob(os.path.join(rs, "*.xlsx")):
    for pr in structure_check(fb):
        d("Rust 출력 구조 문제 %s: %s" % (os.path.basename(fb), pr))
    if not os.path.exists(os.path.join(py, os.path.basename(fb))):
        d("원본 쪽에 없음: %s" % os.path.basename(fb))

ta, tb = tree(py), tree(rs)
if ta != tb:
    d("복사·배포 결과 파일 %s vs %s" % (sorted(ta.items()), sorted(tb.items())))

for fa in sorted(glob.glob(os.path.join(py, "py_result*.json"))):
    i = os.path.basename(fa)[len("py_result"):-len(".json")]
    fb = os.path.join(rs, "rs_result%s.json" % i)
    A, B = json.load(open(fa, encoding="utf-8")), json.load(open(fb, encoding="utf-8"))
    ra, rb = A["result"], B["result"]
    if isinstance(ra, dict):
        ka = {k: v for k, v in ra.items() if k not in ("out", "copy_dir", "made_dirs")}
        kb = {k: v for k, v in rb.items() if k not in ("out", "copy_dir", "made_dirs")}
        if ka != kb:
            d("요약 %s: %s vs %s" % (i, ka, kb))
        for k in ("out", "copy_dir"):
            if k in ra and os.path.basename(ra[k]) != os.path.basename(rb[k]):
                d("요약 %s %s: %s vs %s" % (i, k, ra[k], rb[k]))
        if "made_dirs" in ra and [os.path.relpath(x, py) for x in ra["made_dirs"]] != [os.path.relpath(x, rs) for x in rb["made_dirs"]]:
            d("요약 %s made_dirs: %s vs %s" % (i, ra["made_dirs"], rb["made_dirs"]))
    elif ra != rb:
        d("요약 %s: %s vs %s" % (i, ra, rb))

    def strip(lines, base):
        return [l.replace(base, "<W>") for l in lines if "[공유 색인]" not in l]
    la, lb = strip(A["log"], py), strip(B["log"], rs)
    # 원본 로그의 검색 폴더 경로는 작업 폴더 기준이므로 같은 모양으로 맞춘다
    la = [l.replace(py, "<W>") for l in la]
    lb = [l.replace(rs, "<W>") for l in lb]
    if la != lb:
        d("로그 %s: 다름\n  원본: %s\n  Rust: %s" % (i, la, lb))

print("\n".join(diffs) if diffs else "차이 없음")
