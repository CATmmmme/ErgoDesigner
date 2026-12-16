# -*- coding: utf-8 -*-
"""원본(파이썬) 도면 검색을 지어낸 트리에 돌려 색인 JSON 과 검색 결과를 남긴다(리눅스에서 윈도 경로 규칙 대신 posix 로 — ntpath 를 갈아 끼움).
사용:
  python run_py_scan.py scan   <ref> <루트> <색인 JSON> <결과 JSON>      훑어서 색인을 저장하고 {"elapsed", "rows", "dwg"} 와 검색 결과를 남긴다
  python run_py_scan.py reload <ref> <색인 JSON> <다시 쓴 JSON>         색인 파일을 읽어(파이썬 판) 그대로 다시 JSON 으로 쓴다
  python run_py_scan.py search <ref> <색인 JSON> <결과 JSON>            색인에서 검색어마다 찾은 (제품명, 경로) 목록을 남긴다
"""
import json
import os
import posixpath
import sys
import tempfile
import time

mode, ref = sys.argv[1], sys.argv[2]
sys.path.insert(0, ref)
os.environ["DRAWBOM_USER_DIR"] = tempfile.mkdtemp(prefix="drawbom_py_")
from drawbom.core import drawing_index as di, drawing_search as ds  # noqa: E402

di.ntpath = posixpath
ds.ntpath = posixpath

QUERIES = ["가나", "bracket", "ㅂㄹㅋ", "업체:다라", "경로:판재 브라켓", "mk%1", "mk 0", "상사 브라켓", "없는말", "ABC", "핀-0", "old", "폐기"]


def searches(index):
    out = {}
    for q in QUERIES:
        for dwg in (False, True):
            view = index.dwg if dwg else index
            r = ds.search(view, q, "", 5000)
            out["%s|%s" % (q, "dwg" if dwg else "row")] = [[view.rows[i][0], view.rows[i][2]] for i in r.hits]
    return out


if mode == "scan":
    root, index_file, result_file = sys.argv[3:6]
    rules = di.rules_from_dict({"exclude_classes": ["폐기"], "exclude_keywords": ["old"]})
    t0 = time.time()
    res = ds.scan([root], rules, check=lambda r: (True, ""), index_file=index_file)
    wall = time.time() - t0
    idx = res["index"]
    json.dump({"elapsed": res["elapsed"], "wall": wall, "rows": len(idx.rows), "dwg": len(idx.dwg_rows or []), "search": searches(idx)},
              open(result_file, "w", encoding="utf-8"), ensure_ascii=False)
elif mode == "reload":
    index_file, out = sys.argv[3:5]
    idx = ds.load_index(index_file)
    json.dump(idx.to_json(), open(out, "w", encoding="utf-8"), ensure_ascii=False)
elif mode == "search":
    index_file, out = sys.argv[3:5]
    json.dump(searches(ds.load_index(index_file)), open(out, "w", encoding="utf-8"), ensure_ascii=False)
else:
    raise SystemExit("mode?")
print("ok")
