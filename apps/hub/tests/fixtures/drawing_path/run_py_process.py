# -*- coding: utf-8 -*-
"""원본(파이썬) `drawing_path.process`/`distribute`/`read_classes` 를 시험 자료에 돌려 결과를 JSON 으로 남긴다.
사용: python run_py_process.py <ref 폴더> <작업 폴더> <사례 JSON>
사례 JSON: {"op": "process"|"distribute"|"read_classes", "cfg": {...}, "mapping": {...}}  (경로는 <작업 폴더> 기준 상대로 쓰면 앞에 붙인다: "@/...")
"""
import json
import os
import sys

ref, work, case_path = sys.argv[1:4]
sys.path.insert(0, ref)
os.environ["DRAWBOM_USER_DIR"] = os.path.join(work, "_user")      # 공유 색인 없음 → 직접 검색
from drawbom.core import drawing_path as dp  # noqa: E402


def fix(v):
    if isinstance(v, str) and v.startswith("@/"):
        return os.path.join(work, v[2:])
    if isinstance(v, list):
        return [fix(x) for x in v]
    if isinstance(v, dict):
        return {k: fix(x) for k, x in v.items()}
    return v


case = fix(json.load(open(case_path, encoding="utf-8")))
logs = []
op = case["op"]
if op == "process":
    res = dp.process(case["cfg"], log=logs.append)
elif op == "distribute":
    res = dp.distribute(dp.distribute_cfg(case["cfg"], case.get("classify", {}), date_dir=case.get("date_dir", ""), dup_action=case.get("dup")),
                        dp.class_map_of({"class_map": case["mapping"]}), log=logs.append)
elif op == "read_classes":
    res = dp.read_classes(dp.distribute_cfg(case["cfg"], case.get("classify", {}), date_dir=""))
else:
    raise SystemExit("op?")
json.dump({"result": res, "log": logs}, open(os.path.join(work, "py_result.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print("ok")
