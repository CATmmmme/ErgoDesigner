"""cases.json 의 사례(프로젝트 글)를 만든다: py -3 gen_cases.py cases.json
engine_reply·engine_tag 는 비운다 — 만든 뒤 pad-app tests/nodeflow_equiv.rs 를 PAD_ENGINE_DIR·PAD_WRITE_GOLDEN=1 로 돌려 엔진 응답을 굳힌다.
01~10 이 계획서의 동치 10건, 11~ 은 오류 모양."""
import json, sys

def proj(nodes, links, **extra):
    d = {"format": "odyssey-selector-project", "format_version": 1, "app_version": "0.1.0",
         "saved_at": "2026-01-01T09:00:00+09:00", "graph": {"nodes": nodes, "links": links}}
    d.update(extra)
    return d

def N(i, kind, **params):
    return {"id": i, "kind": kind, "params": params}

def L(i, a, ap, b, bp):
    return {"id": i, "from_node": a, "from_pin": ap, "to_node": b, "to_pin": bp}

cases = []
def add(name, why, p):
    text = p if isinstance(p, str) else json.dumps(p, ensure_ascii=False)
    cases.append({"name": name, "why": why, "project": text})

# 1 (3+4)*2
add("01_basic", "다섯 종류 중 숫자·더하기·곱하기·결과 표시 — 프로젝트 형식 문서의 (3+4)x2", proj(
    [N("n1", "number", value=3.0), N("n2", "number", value=4.0), N("n3", "number", value=2.0),
     N("n4", "add"), N("n5", "multiply"), N("n6", "display")],
    [L("l1", "n1", "value", "n4", "a"), L("l2", "n2", "value", "n4", "b"), L("l3", "n4", "result", "n5", "a"),
     L("l4", "n3", "value", "n5", "b"), L("l5", "n5", "result", "n6", "value")],
    view={"nodes": {"n1": {"pos": [40, 40]}}}))

# 2 미연결 입력
add("02_unconnected", "미연결 입력은 0.0, 상류가 비면 하류도 비고 undetermined 가 번진다", proj(
    [N("n1", "number", value=5), N("n2", "add"), N("n3", "add"), N("n4", "multiply"), N("n5", "display"), N("n6", "display")],
    [L("l1", "n1", "value", "n3", "a"), L("l2", "n3", "result", "n4", "b"), L("l3", "n4", "result", "n6", "value")]))

# 3 순환
add("03_cycle", "순환 연결은 invalid_project", proj(
    [N("n1", "number", value=1.0), N("n2", "add"), N("n3", "multiply")],
    [L("l1", "n1", "value", "n2", "a"), L("l2", "n2", "result", "n3", "a"), L("l3", "n3", "result", "n2", "b")]))

# 4 0 과 음수
add("04_zero_negative", "0·-0.0·음수·반올림이 갈리는 값", proj(
    [N("n1", "number", value=0), N("n2", "number", value=-0.0), N("n3", "number", value=-7.5), N("n4", "number", value=3),
     N("n5", "multiply"), N("n6", "add"), N("n7", "multiply"), N("n8", "add"), N("n9", "display")],
    [L("l1", "n2", "value", "n5", "a"), L("l2", "n4", "value", "n5", "b"), L("l3", "n1", "value", "n6", "a"),
     L("l4", "n2", "value", "n6", "b"), L("l5", "n3", "value", "n7", "a"), L("l6", "n1", "value", "n7", "b"),
     L("l7", "n3", "value", "n8", "a"), L("l8", "n4", "value", "n8", "b"), L("l9", "n8", "result", "n9", "value")]))

# 5 큰 수
add("05_large", "큰 수·작은 수·정수 글자 반올림·넘침(inf)·0.1+0.2", proj(
    [N("n1", "number", value=1.7976931348623157e308), N("n2", "number", value=1e308), N("n3", "add"), N("n4", "display"),
     N("n5", "number", value=5e-324), N("n6", "number", value=0.5), N("n7", "multiply"),
     N("n8", "number", value=9007199254740993), N("n9", "number", value=1), N("n10", "add"),
     N("n11", "number", value=0.1), N("n12", "number", value=0.2), N("n13", "add"),
     N("n14", "number", value=1e22), N("n15", "multiply"), N("n16", "add")],
    [L("l1", "n1", "value", "n3", "a"), L("l2", "n2", "value", "n3", "b"), L("l3", "n3", "result", "n4", "value"),
     L("l4", "n5", "value", "n7", "a"), L("l5", "n6", "value", "n7", "b"),
     L("l6", "n8", "value", "n10", "a"), L("l7", "n9", "value", "n10", "b"),
     L("l8", "n11", "value", "n13", "a"), L("l9", "n12", "value", "n13", "b"),
     L("l10", "n14", "value", "n15", "a"), L("l11", "n14", "value", "n15", "b"), L("l12", "n15", "result", "n16", "a"),
     L("l13", "n3", "result", "n16", "b")]))

# 6 단위 변환 사슬
add("06_unit_chain", "숫자→단위 변환→단위 변환(kN)→더하기, round 중력가속도, 단위 변환 입력 미연결", proj(
    [N("n1", "number", value=12.5), N("n2", "util:unit_convert", conversion="kgf_to_N", g="std"),
     N("n3", "util:unit_convert", conversion="N_to_kN", g="std"), N("n4", "add"), N("n5", "display"),
     N("n6", "util:unit_convert", conversion="kgf_to_N", g="round"), N("n7", "util:unit_convert", conversion="N_to_kgf", g="round"),
     N("n8", "util:unit_convert", conversion="m_min_to_mm_s"), N("n9", "multiply")],
    [L("l1", "n1", "value", "n2", "value"), L("l2", "n2", "result", "n3", "value"), L("l3", "n3", "result", "n4", "a"),
     L("l4", "n4", "result", "n5", "value"), L("l5", "n1", "value", "n6", "value"), L("l6", "n6", "result", "n7", "value"),
     L("l7", "n7", "result", "n9", "a"), L("l8", "n8", "result", "n9", "b")]))

# 7 단위가 다른 연결
add("07_unit_mismatch", "단위가 다른 quantity 연결은 invalid_project", proj(
    [N("n1", "util:unit_convert", conversion="kgf_to_N"), N("n2", "util:unit_convert", conversion="mm_to_m")],
    [L("l1", "n1", "result", "n2", "value")]))

# 8 변환 전부
CONV = ["kgf_to_N", "N_to_kgf", "kN_to_N", "N_to_kN", "mm_to_m", "m_to_mm", "m_to_km", "km_to_m", "m_min_to_mm_s", "mm_s_to_m_min",
        "Nm_to_Nmm", "Nmm_to_Nm", "Nm_to_kNm", "kNm_to_Nm", "g_cm2_to_kg_m2", "kg_m2_to_g_cm2", "daN_to_N", "N_to_daN",
        "daN_cm_to_N_m", "N_m_to_daN_cm", "kgf_cm_to_N_m", "N_m_to_kgf_cm", "kgf_mm2_to_N_mm2", "N_mm2_to_kgf_mm2",
        "W_to_kW", "kW_to_W", "kg_cm2_to_kg_m2", "kg_m2_to_kg_cm2", "mm3_to_cm3", "cm3_to_mm3", "mm_to_cm", "cm_to_mm",
        "g_to_kg", "kg_to_g"]
GDEP = ["kgf_to_N", "N_to_kgf", "kgf_cm_to_N_m", "N_m_to_kgf_cm", "kgf_mm2_to_N_mm2", "N_mm2_to_kgf_mm2"]
nodes, links, k = [], [], 0
for i, c in enumerate(CONV):
    for g in (["std", "round"] if c in GDEP else ["std"]):
        k += 1
        v = 1234.5678 * (i + 1) / 7.0 * (-1 if i % 5 == 4 else 1)
        nodes += [N(f"v{k}", "number", value=v), N(f"u{k}", "util:unit_convert", conversion=c, g=g)]
        links.append(L(f"l{k}", f"v{k}", "value", f"u{k}", "value"))
nodes.append(N("d0", "util:unit_convert", conversion="W_to_kW"))   # 입력 미연결(0.0)
add("08_all_conversions", "변환 34종 전부(kgf 가 든 6종은 std·round 둘 다) + 입력 미연결", proj(nodes, links))

# 9 잘못된 값
add("09_bad_params", "숫자 아닌 값·글자 숫자·알 수 없는 변환·알 수 없는 g·너무 큰 정수·1e400", '{"format":"odyssey-selector-project","format_version":1,"graph":{"nodes":['
    '{"id":"a1","kind":"number","params":{"value":null}},'
    '{"id":"a2","kind":"number","params":{"value":"abc"}},'
    '{"id":"a3","kind":"number","params":{"value":true}},'
    '{"id":"a4","kind":"number","params":{"value":"12.5"}},'
    '{"id":"a5","kind":"number","params":{"value":" 1_000.5 "}},'
    '{"id":"a6","kind":"number","params":{"value":"nan"}},'
    '{"id":"a7","kind":"number","params":{"value":"1e3"}},'
    '{"id":"a8","kind":"number","params":{"value":"inf"}},'
    '{"id":"a9","kind":"number","params":{"value":' + "1" + "0" * 400 + '}},'
    '{"id":"a10","kind":"number","params":{"value":1e400}},'
    '{"id":"a11","kind":"number","params":{"value":"it\'s"}},'
    '{"id":"b1","kind":"util:unit_convert","params":{"conversion":null}},'
    '{"id":"b2","kind":"util:unit_convert","params":{"conversion":"foo"}},'
    '{"id":"b3","kind":"util:unit_convert","params":{"conversion":"kgf_to_N","g":"moon"}},'
    '{"id":"b4","kind":"util:unit_convert","params":{"conversion":5}},'
    '{"id":"b5","kind":"util:unit_convert","params":{"conversion":"mm_to_m","g":"moon"}},'
    '{"id":"b6","kind":"util:unit_convert","params":{"conversion":1.5e-7}},'
    '{"id":"c1","kind":"add","params":{}},{"id":"c2","kind":"display","params":{}}],'
    '"links":[{"id":"l1","from_node":"a1","from_pin":"value","to_node":"c1","to_pin":"a"},'
    '{"id":"l2","from_node":"c1","from_pin":"result","to_node":"c2","to_pin":"value"},'
    '{"id":"l3","from_node":"a8","from_pin":"value","to_node":"b5","to_pin":"value"}]}}')

# 10 알림
add("10_warnings", "옛 형식 이름·모르는 키·view 문제는 알림으로 열린다", {
    "format": "mdesign-project", "format_version": 1, "app_version": "0.1.0", "saved_at": "x",
    "graph": {"nodes": [{"id": "n1", "kind": "number", "params": {"value": 2.0, "foo": 1, "bar": "x"}, "note": "메모", "zeta": 1},
                        N("n2", "add", extra=1), N("n3", "display"), N("n4", "number")],
              "links": [L("l1", "n1", "value", "n2", "a")]},
    "catalog": {}, "editor": {"zoom": 1}, "aaa": 0,
    "view": {"nodes": {"n1": {"pos": [1, 2]}, "ghost": {"pos": [0, 0]}, "n2": {"pos": "x"}, "n3": {"pos": [True, 2]},
                       "n4": {"pos": [1.5, 2, 3]}, "n5": 3}, "zoom": 2, "editor": {}}})

# 11~ 오류 모양
add("11_version_new", "더 새 판", dict(proj([N("n1", "number")], []), format_version=2))
add("12_version_zero", "format_version 0", dict(proj([N("n1", "number")], []), format_version=0))
add("13_version_text", "format_version 이 글자", dict(proj([N("n1", "number")], []), format_version="1"))
add("14_format_wrong", "형식 이름이 다르다", dict(proj([], []), format="other"))
add("15_nested_param", "중첩 params 는 거절", proj([N("n1", "number", value=[1, 2])], []))
add("16_node_not_object", "노드 항목이 객체가 아니다", proj([N("n1", "number"), 5], []))
add("17_node_id_int", "노드 id 가 숫자", proj([{"id": 5, "kind": "number", "params": {}}], []))
add("18_node_id_list", "노드 id 가 목록 — 엔진은 internal 오류", proj([{"id": [1], "kind": "number", "params": {}}], []))
add("19_node_id_empty_dup", "빈 id", proj([{"id": "", "kind": "number", "params": {}}], []))
add("20_node_id_dup", "id 겹침", proj([N("n1", "number"), N("n1", "add")], []))
add("21_params_not_object", "params 가 목록", proj([{"id": "n1", "kind": "number", "params": []}], []))
add("22_input_twice", "같은 입력 핀에 연결 둘", proj(
    [N("n1", "number"), N("n2", "number"), N("n3", "add")],
    [L("l1", "n1", "value", "n3", "a"), L("l2", "n2", "value", "n3", "a")]))
add("23_missing_pin", "없는 핀·없는 노드·자기 자신 연결", proj(
    [N("n1", "number"), N("n2", "add")], [L("l1", "n1", "result", "n2", "a")]))
add("24_missing_node", "없는 노드", proj([N("n1", "number")], [L("l1", "n1", "value", "n9", "a")]))
add("25_self_link", "자기 자신 연결", proj([N("n1", "add")], [L("l1", "n1", "result", "n1", "a")]))
add("26_graph_missing", "graph 가 없다", {"format": "odyssey-selector-project", "format_version": 1})
add("27_nodes_not_list", "nodes 가 목록이 아니다", {"format": "odyssey-selector-project", "format_version": 1, "graph": {"nodes": {}, "links": []}})
add("28_link_id_dup", "연결 id 겹침·id 숫자", proj(
    [N("n1", "number"), N("n2", "number"), N("n3", "add")],
    [L("l1", "n1", "value", "n3", "a"), L("l1", "n2", "value", "n3", "b")]))
add("29_link_not_str", "연결 핀이 글자가 아니다", proj([N("n1", "number"), N("n2", "add")], [{"id": "l1", "from_node": "n1", "from_pin": 1, "to_node": "n2", "to_pin": "a"}]))
add("30_empty", "빈 그래프", proj([], []))
add("31_top_not_object", "최상위가 목록", "[1,2]")

json.dump({"engine_tag": "", "engine_commit": "", "cases": cases}, open(sys.argv[1], "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print(len(cases))
