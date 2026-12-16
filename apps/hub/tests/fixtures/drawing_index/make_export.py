# -*- coding: utf-8 -*-
"""원본(파이썬) `drawing_index.build_workbook`·`save_workbook` 로 검색 통합문서를 만든다.
사용: python make_export.py <ref 폴더> <입력 JSON> <출력 xlsx>
입력 JSON: {"rows": [[제품명, 업체명, 경로, 루트], ...], "meta": {...}, "max_results": n, "link_to_server": bool, "drives": {"X:": "\\\\서버\\공유", ...}}
"""
import json
import os
import sys
import tempfile

ref, src, out = sys.argv[1:4]
sys.path.insert(0, ref)
os.environ["DRAWBOM_USER_DIR"] = tempfile.mkdtemp(prefix="drawbom_py_")
from drawbom.core import drawing_index as di  # noqa: E402

case = json.load(open(src, encoding="utf-8"))
drives = case.get("drives", {})
wb = di.build_workbook([tuple(r) for r in case["rows"]], dict(case["meta"]), max_results=case["max_results"],
                       link_to_server=case["link_to_server"], resolve=lambda d: drives.get(d))
di.save_workbook(wb, out)
print("ok")
