# -*- coding: utf-8 -*-
"""도면 복사 시험 자료 만들기 — 지어낸 폴더 트리와 서식이 많은 엑셀 한 벌(openpyxl).
사용: python make_fixtures.py <출력 폴더>   (회사 자료·실제 경로·이름 없음)
만드는 것:
  <out>/tree/...            검색 폴더 두 개(루트1·루트2)와 폐기 폴더
  <out>/list.xlsx           도면 목록(병합·열 너비·숨김 열·행 높이·서식·메모·하이퍼링크·수식·두 번째 시트·검증·조건부 서식·정의된 이름·자동 필터)
"""
import os
import sys
import zipfile
import re
import shutil
import time

from openpyxl import Workbook
from openpyxl.comments import Comment
from openpyxl.formatting.rule import CellIsRule, FormulaRule
from openpyxl.styles import Alignment, Border, Font, PatternFill, Side
from openpyxl.workbook.defined_name import DefinedName
from openpyxl.worksheet.datavalidation import DataValidation

# 도면번호 → 파일들(루트, 폴더, 파일 이름들)
FILES = [
    ("루트1", "가사/제품1", ["DWG-001.pdf", "DWG-001.dwg"]),
    ("루트1", "가사/제품2", ["DWG-002.pdf"]),
    ("루트1", "나사", ["DWG-003.pdf", "DWG-003.dwg", "dwg-004.PDF"]),
    ("루트1", "나사/하위/깊은", ["DWG-005 (참고).pdf"]),
    ("루트1", "폐기/옛것", ["DWG-006.pdf"]),            # 제외 폴더
    ("루트2", "다사", ["DWG-003.pdf"]),                 # 중복(루트1 에도 있음)
    ("루트2", "다사/O00품", ["ABC-O00-1.pdf"]),
    ("루트2", "다사", ["XYZ-7.pdf", "XYZ-7B.dwg", "PQR_88 상세.pdf"]),
    ("루트2", "라사", ["가나다-1.pdf", "가나다-2.pdf"]),
]
# 엑셀 행: (No, 품명, 규격, 재질, 도면번호, 수량, 단가, 분류, 메모)
ROWS = [
    (1, "브래킷", "50x20", "SS400", "DWG-001", 2, 1200, "가공", ""),
    (2, "샤프트", "φ20", "S45C", "DWG-002", 1, 5400, "가공", "급함"),
    (3, "플레이트", "100x100", "SS400", "DWG-003", 4, 800, "구매", ""),
    (4, "커버", "t3", "AL", "DWG-004", 3, 300, "가공", ""),
    (5, "핀", "φ5", "SUS", "DWG-005", 10, 50, "구매", ""),
    (6, "폐기품", "-", "-", "DWG-006", 1, 0, "가공", ""),
    (7, "없는품", "-", "-", "NOPE-999", 1, 1, "가공", ""),
    (8, "영문오", "-", "-", "ABC-O000-1", 1, 100, "구매", ""),
    (9, "끝알파", "-", "-", "XYZ-7A", 1, 100, "가공", ""),
    (10, "괄호", "-", "-", "PQR_88 (비고)", 1, 100, "구매", ""),
    (11, "다중", "-", "-", "가나다", 1, 100, "가공", ""),
    (12, "분류없음", "-", "-", "DWG-001", 1, 100, "", ""),
]
HEADER_ROW = 3
COLS = ["No", "품명", "규격", "재질", "도면번호", "수량", "단가", "금액", "분류", "메모"]


def build_tree(out):
    tree = os.path.join(out, "tree")
    if os.path.isdir(tree):
        shutil.rmtree(tree)
    n = 0
    for root, folder, names in FILES:
        d = os.path.join(tree, root, *folder.split("/"))
        os.makedirs(d, exist_ok=True)
        for name in names:
            n += 1
            p = os.path.join(d, name)
            with open(p, "wb") as f:
                f.write(("%s|%s|%s\n" % (root, folder, name)).encode("utf-8") * 20)
            t = 1700000000 + n * 1000
            os.utime(p, (t, t))
    return tree


def build_xlsx(path):
    wb = Workbook()
    ws = wb.active
    ws.title = "도면목록"
    ws.sheet_properties.tabColor = "FF1F3864"
    ws["A1"] = "도면 목록 시험"
    ws.merge_cells("A1:F1")
    ws["A1"].font = Font(name="맑은 고딕", size=16, bold=True, color="FFFFFFFF")
    ws["A1"].fill = PatternFill("solid", start_color="FF1F3864", end_color="FF1F3864")
    ws["A1"].alignment = Alignment(horizontal="left", vertical="center", indent=1)
    ws.row_dimensions[1].height = 30
    ws["A2"] = "※ 시험용"
    thin = Side(style="thin", color="FF999999")
    box = Border(left=thin, right=thin, top=thin, bottom=thin)
    for i, h in enumerate(COLS, start=1):
        c = ws.cell(HEADER_ROW, i, h)
        c.font = Font(name="맑은 고딕", bold=True, color="FFFFFFFF")
        c.fill = PatternFill("solid", start_color="FF2E5496", end_color="FF2E5496")
        c.alignment = Alignment(horizontal="center")
        c.border = box
    # 오른쪽 설정 열 밖(K·L 은 비워 둠 — 처리가 쓰는 곳), M 부터는 사용자 열
    ws.cell(HEADER_ROW, 13, "합계참조").font = Font(bold=True)
    for k, row in enumerate(ROWS):
        r = HEADER_ROW + 1 + k
        for pos, v in enumerate(row, start=1):
            i = pos if pos <= 7 else pos + 1            # 8열(H)은 수식 칸(금액)
            c = ws.cell(r, i, v if v != "" else None)
            c.border = box
            if i in (6, 7):
                c.number_format = "#,##0"
            if i == 5:
                c.font = Font(name="맑은 고딕", color="FF0000FF")
        ws.cell(r, 8, "=F%d*G%d" % (r, r)).number_format = "#,##0"
        ws.cell(r, 8).border = box
        ws.cell(r, 13, "=H%d+$H$%d" % (r, HEADER_ROW + 1)).number_format = "0"
        if k % 2:
            ws.cell(r, 2).fill = PatternFill("solid", start_color="FFEAF1FA", end_color="FFEAF1FA")
        ws.row_dimensions[r].height = 18 + (k % 3)
    last = HEADER_ROW + len(ROWS)
    ws.cell(last + 2, 7, "합계")
    ws.cell(last + 2, 8, "=SUM(H%d:H%d)" % (HEADER_ROW + 1, last)).number_format = "#,##0"
    ws.cell(last + 2, 13, "=SUM(M%d:M%d)" % (HEADER_ROW + 1, last))
    for col, w in {"A": 6, "B": 14, "C": 12, "D": 10, "E": 20, "F": 8, "G": 10, "H": 12, "I": 10, "J": 14, "K": 40, "L": 28, "M": 14}.items():
        ws.column_dimensions[col].width = w
    ws.column_dimensions["D"].hidden = True
    ws.freeze_panes = "A4"
    ws.auto_filter.ref = "A3:J%d" % last
    dv = DataValidation(type="list", formula1='"가공,구매"', allow_blank=True)
    ws.add_data_validation(dv)
    dv.add("I4:I%d" % last)
    ws.conditional_formatting.add("F4:F%d" % last, CellIsRule(operator="greaterThan", formula=["5"], fill=PatternFill("solid", bgColor="FFFFC7CE", fgColor="FFFFC7CE")))
    ws.conditional_formatting.add("B4:B%d" % last, FormulaRule(formula=['$I4="구매"'], font=Font(color="FF9C0006")))
    ws["J5"].comment = Comment("사용자 메모입니다", "시험")
    ws["B4"].comment = Comment("품명 메모", "시험")
    ws["A2"].hyperlink = "https://example.com/doc"
    ws["B%d" % last].hyperlink = "#'요약'!A1"
    ws.print_title_rows = "3:3"
    wb.defined_names["합계칸"] = DefinedName("합계칸", attr_text="'도면목록'!$H$%d" % (last + 2))

    s2 = wb.create_sheet("요약")
    s2["A1"] = "요약"
    s2["B1"] = "='도면목록'!H%d" % (last + 2)
    s2["A2"] = "행수"
    s2["B2"] = "=COUNTA('도면목록'!E4:E%d)" % last
    s2.column_dimensions["A"].width = 18
    wb.save(path)


def share_formulas(path):
    """H 열 수식 둘째 줄부터를 공유 수식(<f t="shared">)으로 바꿔 엑셀이 쓰는 모양을 만든다."""
    tmp = path + ".tmp"
    with zipfile.ZipFile(path) as zin, zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if item.filename == "xl/worksheets/sheet1.xml":
                s = data.decode("utf-8")
                first = [True]

                def repl(m):
                    ref = m.group(1)
                    if first[0]:
                        first[0] = False
                        return '<c r="%s"%s><f t="shared" ref="M4:M15" si="0">H4+$H$4</f><v>0</v></c>' % (ref, m.group(2))
                    return '<c r="%s"%s><f t="shared" si="0"/><v>0</v></c>' % (ref, m.group(2))
                s = re.sub(r'<c r="(M(?:[4-9]|1[0-5]))"([^>]*)><f>[^<]*</f><v\s*/></c>', repl, s)
                s = re.sub(r'<c r="(M(?:[4-9]|1[0-5]))"([^>]*)><f>[^<]*</f><v></v></c>', repl, s)
                data = s.encode("utf-8")
            zout.writestr(item, data)
    os.replace(tmp, path)


def excel_style(path, sst=True, ext=True):
    """엑셀이 저장한 파일에 가까운 모양으로 바꾼다 — 공유 문자열(t="s"), 이름공간 접두어 속성(mc:Ignorable·x14ac:dyDescent·xr:uid),
    계산 결과 캐시(<v>), 확장 목록(extLst) 안 x14 조건부 서식."""
    tmp = path + ".tmp"
    with zipfile.ZipFile(path) as zin:
        parts = {i.filename: zin.read(i.filename) for i in zin.infolist()}
        order = [i for i in zin.infolist()]
    strings = []
    index = {}

    def esc_back(t):
        return t

    def to_sst(m):
        attrs, txt = m.group(1), m.group(2)
        if txt not in index:
            index[txt] = len(strings)
            strings.append(txt)
        return '<c%s t="s"><v>%d</v></c>' % (attrs, index[txt])

    for name in list(parts):
        if re.fullmatch(r"xl/worksheets/sheet\d+\.xml", name):
            x = parts[name].decode("utf-8")
            if sst:
                x = re.sub(r'<c((?: [a-z]+="[^"]*")*?) t="inlineStr"><is><t(?: [^>]*)?>([^<]*)</t></is></c>', to_sst, x)
            x = x.replace('<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">',
                          '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" '
                          'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:x14ac="http://schemas.microsoft.com/office/spreadsheetml/2009/9/ac" '
                          'xmlns:xr="http://schemas.microsoft.com/office/spreadsheetml/2014/revision" mc:Ignorable="x14ac xr" xr:uid="{00000000-0001-0000-0000-000000000000}">')
            x = re.sub(r'<row r="(\d+)"', r'<row r="\1" x14ac:dyDescent="0.25"', x)
            # 수식 칸에 계산 결과 캐시
            x = re.sub(r'(<f>[^<]*</f>)<v\s*/>', r'\1<v>1</v>', x)
            x = re.sub(r'(<f>[^<]*</f>)<v></v>', r'\1<v>1</v>', x)
            if ext and name.endswith("sheet1.xml") and "</worksheet>" in x:
                x = x.replace("</worksheet>", '<extLst><ext uri="{78C0D931-6437-407d-A8EE-F0AAD7539E65}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main">'
                              '<x14:conditionalFormattings><x14:conditionalFormatting xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:cfRule type="expression" priority="9" id="{00000000-0002-0000-0000-000000000000}">'
                              '<xm:f>$H4&gt;0</xm:f></x14:cfRule><xm:sqref>H4:H5</xm:sqref></x14:conditionalFormatting></x14:conditionalFormattings></ext></extLst></worksheet>')
            parts[name] = x.encode("utf-8")
    if sst:
        body = "".join('<si><t xml:space="preserve">%s</t></si>' % t for t in strings)
        parts["xl/sharedStrings.xml"] = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="%d" uniqueCount="%d">%s</sst>' % (len(strings), len(strings), body)).encode("utf-8")
        ct = parts["[Content_Types].xml"].decode("utf-8")
        ct = ct.replace("</Types>", '<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/></Types>')
        parts["[Content_Types].xml"] = ct.encode("utf-8")
        rel = parts["xl/_rels/workbook.xml.rels"].decode("utf-8")
        rel = rel.replace("</Relationships>", '<Relationship Id="rIdSst1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>')
        parts["xl/_rels/workbook.xml.rels"] = rel.encode("utf-8")
    with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in order:
            zout.writestr(item.filename, parts[item.filename])
        if "xl/sharedStrings.xml" in parts and "xl/sharedStrings.xml" not in [i.filename for i in order]:
            zout.writestr("xl/sharedStrings.xml", parts["xl/sharedStrings.xml"])
    os.replace(tmp, path)


if __name__ == "__main__":
    out = sys.argv[1]
    mode = sys.argv[2] if len(sys.argv) > 2 else ""
    os.makedirs(out, exist_ok=True)
    build_tree(out)
    p = os.path.join(out, "list.xlsx")
    build_xlsx(p)
    share_formulas(p)
    if mode == "excel":
        excel_style(p)
    print(p)
