# -*- coding: utf-8 -*-
"""엑셀(.xlsx) 구조 점검 — 엑셀이 '복구하시겠습니까?' 를 띄우는 흔한 원인(요소 순서·행/칸 순서·관계 대상 누락·내용 형식 누락)을 본다.
실제 엑셀이 없는 PC용 근사 점검이다(엑셀에서 연 결과는 윈도 PC 에서 따로 확인해야 한다).
사용: python validate_xlsx.py <파일.xlsx>...   → 문제 줄을 찍고, 없으면 '구조 이상 없음'
"""
import posixpath
import re
import sys
import zipfile
import xml.etree.ElementTree as ET

NS = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
# ECMA-376 CT_Worksheet 자식 순서
ORDER = ["sheetPr", "dimension", "sheetViews", "sheetFormatPr", "cols", "sheetData", "sheetCalcPr", "sheetProtection", "protectedRanges", "scenarios",
         "autoFilter", "sortState", "dataConsolidate", "customSheetViews", "mergeCells", "phoneticPr", "conditionalFormatting", "dataValidations",
         "hyperlinks", "printOptions", "pageMargins", "pageSetup", "headerFooter", "rowBreaks", "colBreaks", "customProperties", "cellWatches",
         "ignoredErrors", "smartTags", "drawing", "legacyDrawing", "legacyDrawingHF", "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst"]


def col_num(s):
    n = 0
    for ch in s:
        n = n * 26 + ord(ch) - 64
    return n


def check(path):
    probs = []
    z = zipfile.ZipFile(path)
    names = set(z.namelist())
    for n in names:
        if n.endswith((".xml", ".rels", ".vml")):
            try:
                ET.fromstring(z.read(n))
            except ET.ParseError as e:
                probs.append("XML 오류 %s: %s" % (n, e))
    ct = ET.fromstring(z.read("[Content_Types].xml"))
    defaults = {e.get("Extension").lower() for e in ct if e.tag.endswith("Default")}
    overrides = {e.get("PartName") for e in ct if e.tag.endswith("Override")}
    for n in names:
        if n == "[Content_Types].xml" or n.endswith("/"):
            continue
        ext = n.rsplit(".", 1)[-1].lower()
        if "/" + n not in overrides and ext not in defaults:
            probs.append("내용 형식 없음: %s" % n)
    for o in overrides:
        if o.lstrip("/") not in names:
            probs.append("없는 부분을 가리키는 Override: %s" % o)
    for n in names:
        if n.endswith(".rels"):
            base = posixpath.dirname(posixpath.dirname(n))
            for r in ET.fromstring(z.read(n)):
                if r.get("TargetMode") == "External":
                    continue
                t = r.get("Target")
                full = t.lstrip("/") if t.startswith("/") else posixpath.normpath(posixpath.join(base, t))
                if full not in names:
                    probs.append("관계 대상 없음: %s -> %s" % (n, t))
    for n in sorted(names):
        if re.fullmatch(r"xl/worksheets/sheet\d+\.xml", n):
            root = ET.fromstring(z.read(n))
            tags = [c.tag.replace(NS, "") for c in root]
            idx = [ORDER.index(t) if t in ORDER else -1 for t in tags]
            if -1 in idx:
                probs.append("%s: 모르는 요소 %s" % (n, [t for t, i in zip(tags, idx) if i < 0]))
            if idx != sorted(idx):
                probs.append("%s: 요소 순서 %s" % (n, tags))
            if len({t for t in tags if t != "conditionalFormatting"}) != len([t for t in tags if t != "conditionalFormatting"]):
                probs.append("%s: 중복 요소 %s" % (n, tags))
            prev_r = 0
            for row in root.iter(NS + "row"):
                r = int(row.get("r"))
                if r <= prev_r:
                    probs.append("%s: 행 순서 %d 뒤 %d" % (n, prev_r, r))
                prev_r = r
                prev_c = 0
                for c in row.findall(NS + "c"):
                    m = re.fullmatch(r"([A-Z]+)(\d+)", c.get("r"))
                    if not m or int(m.group(2)) != r:
                        probs.append("%s: 칸 좌표 %s (행 %d)" % (n, c.get("r"), r))
                        continue
                    cn = col_num(m.group(1))
                    if cn <= prev_c:
                        probs.append("%s: 칸 순서 %s" % (n, c.get("r")))
                    prev_c = cn
            hl = root.find(NS + "hyperlinks")
            if hl is not None:
                for h in hl:
                    if not h.get("ref"):
                        probs.append("%s: 하이퍼링크 ref 없음" % n)
            dim = root.find(NS + "dimension")
            if dim is not None and root.find(NS + "sheetData") is not None:
                pass
    return probs


def main():
    bad = 0
    for p in sys.argv[1:]:
        pr = check(p)
        for x in pr:
            print("%s: %s" % (p, x))
        bad += len(pr)
    print("구조 이상 없음" if not bad else "문제 %d건" % bad)


if __name__ == "__main__":
    main()
    sys.exit(0)

