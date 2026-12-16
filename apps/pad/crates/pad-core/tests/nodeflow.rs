//! 노드 편집기 내장 노드 Rust 평가(W7-2 P5-NF3, `pad_core::nodeflow`).
//! 정답의 원본은 OdysseySelector 엔진 보조의 `nodeflow` 도구다 — 골든은 그 응답을 파일로 굳힌 것(`tests/golden/nodeflow/cases.json`, `engine_tag` 가 만든 엔진).
//! 같은 사례를 살아 있는 엔진과 대조하는 시험은 pad-app `tests/nodeflow_equiv.rs`(`PAD_ENGINE_DIR` 있을 때).
use pad_core::nodeflow::{evaluate_project, evaluate_project_web};
use serde_json::{Value, json};
use std::{error::Error, fs, path::Path};

type TestResult = Result<(), Box<dyn Error>>;

/// JSON 값이 같은가: 숫자는 비트 단위, 객체는 키 순서까지.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(p), Some(q)) => p.to_bits() == q.to_bits(),
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((k1, v1), (k2, v2))| k1 == k2 && same(v1, v2)),
        _ => a == b,
    }
}

fn project(nodes: Value, links: Value) -> String {
    json!({ "format": "odyssey-selector-project", "format_version": 1, "graph": { "nodes": nodes, "links": links } }).to_string()
}

fn eval(text: &str) -> Result<Value, Box<dyn Error>> {
    evaluate_project(text).ok_or_else(|| "Rust 평가가 엔진 몫으로 넘겼다".into())
}

fn link(id: &str, from: &str, from_pin: &str, to: &str, to_pin: &str) -> Value {
    json!({ "id": id, "from_node": from, "from_pin": from_pin, "to_node": to, "to_pin": to_pin })
}

#[test]
fn regression_default_project_is_fourteen_with_the_engine_response_shape() -> TestResult {
    let nodes = json!([
        {"id": "n1", "kind": "number", "params": {"value": 3.0}}, {"id": "n2", "kind": "number", "params": {"value": 4.0}},
        {"id": "n3", "kind": "number", "params": {"value": 2.0}}, {"id": "n4", "kind": "add", "params": {}},
        {"id": "n5", "kind": "multiply", "params": {}}, {"id": "n6", "kind": "display", "params": {}}
    ]);
    let links = json!([
        link("l1", "n1", "value", "n4", "a"), link("l2", "n2", "value", "n4", "b"), link("l3", "n4", "result", "n5", "a"),
        link("l4", "n3", "value", "n5", "b"), link("l5", "n5", "result", "n6", "value")
    ]);
    let reply = eval(&project(nodes, links))?;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["tool"], "nodeflow");
    assert_eq!(reply["unsupported"], json!([]));
    assert_eq!(reply["warnings"], json!([]));
    assert_eq!(reply["app_version"], "0.1.0");
    assert_eq!(reply["nodes"]["n5"]["out"]["result"], 14.0);
    assert_eq!(reply["nodes"]["n6"]["in"]["value"], 14.0);
    assert_eq!(reply["nodes"]["n6"]["out"], json!({}));
    assert_eq!(reply["nodes"]["n1"]["error"], Value::Null);
    Ok(())
}

#[test]
fn regression_unit_conversions_match_hand_values() -> TestResult {
    // 손 계산: 2500 N = 2.5 kN, 60 m/min = 1000 mm/s, 1 kgf = 9.80665 N(표준 g), round g = 9.8 → 1 kgf = 9.8 N.
    let cases = [("N_to_kN", "std", 2500.0, 2.5), ("m_min_to_mm_s", "std", 60.0, 1000.0), ("kgf_to_N", "std", 1.0, 9.80665), ("kgf_to_N", "round", 1.0, 9.8)];
    for (conversion, g, x, want) in cases {
        let nodes = json!([
            {"id": "a", "kind": "number", "params": {"value": x}},
            {"id": "u", "kind": "util:unit_convert", "params": {"conversion": conversion, "g": g}}
        ]);
        let reply = eval(&project(nodes, json!([link("l1", "a", "value", "u", "value")])))?;
        let got = reply["nodes"]["u"]["out"]["result"].as_f64().ok_or("결과 없음")?;
        assert!((got - want).abs() <= want.abs() * 1e-15, "{conversion}/{g}: {got} != {want}");
    }
    Ok(())
}

#[test]
fn regression_error_texts_follow_the_engine() -> TestResult {
    let reply = eval(&project(json!([{"id": "n1", "kind": "number", "params": {"value": null}}, {"id": "n2", "kind": "add", "params": {}}]), json!([link("l1", "n1", "value", "n2", "a")])))?;
    assert_eq!(reply["nodes"]["n1"]["error"], "TypeError: float() argument must be a string or a real number, not 'NoneType'");
    assert_eq!(reply["nodes"]["n1"]["flags"], json!(["undetermined"]));
    assert_eq!(reply["nodes"]["n2"]["error"], "입력 값이 없습니다: a");
    assert_eq!(reply["nodes"]["n2"]["in"], json!({"a": null, "b": 0.0}));
    assert_eq!(reply["nodes"]["n2"]["flags"], json!(["undetermined"]));
    let reply = eval(&project(json!([{"id": "n1", "kind": "number", "params": {"value": "1_000.5"}}]), json!([])))?;
    assert_eq!(reply["nodes"]["n1"]["out"]["value"], 1000.5);
    Ok(())
}

#[test]
fn edge_other_kinds_and_unreadable_text_are_left_to_the_engine() {
    let with_tool = project(json!([{"id": "n1", "kind": "number", "params": {}}, {"id": "n2", "kind": "tool:ballscrew", "params": {}}]), json!([]));
    assert!(evaluate_project(&with_tool).is_none(), "선정기 노드가 하나라도 있으면 엔진 몫");
    assert!(evaluate_project(&project(json!([{"id": "n1", "params": {}}]), json!([]))).is_none(), "종류 없는 노드도 엔진 몫");
    assert!(evaluate_project("{").is_none());
    assert!(evaluate_project("").is_none());
}

#[test]
fn edge_cycle_unit_mismatch_and_overflow() -> TestResult {
    let cycle = project(
        json!([{"id": "a", "kind": "add", "params": {}}, {"id": "b", "kind": "multiply", "params": {}}]),
        json!([link("l1", "a", "result", "b", "a"), link("l2", "b", "result", "a", "a")]),
    );
    let reply = eval(&cycle)?;
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["error"]["code"], "invalid_project");
    assert_eq!(reply["error"]["message"], "b -> a 연결은 순환을 만든다 — 연결 l2: 웹 화면");
    let mismatch = project(
        json!([{"id": "a", "kind": "util:unit_convert", "params": {"conversion": "kgf_to_N"}}, {"id": "b", "kind": "util:unit_convert", "params": {"conversion": "mm_to_m"}}]),
        json!([link("l1", "a", "result", "b", "value")]),
    );
    assert_eq!(eval(&mismatch)?["error"]["message"], "단위가 다릅니다: N -> mm. [단위 변환] 노드를 넣으세요. — 연결 l1: 웹 화면");
    let over = project(
        json!([{"id": "a", "kind": "number", "params": {"value": 1e308}}, {"id": "b", "kind": "add", "params": {}}]),
        json!([link("l1", "a", "value", "b", "a"), link("l2", "a", "value", "b", "b")]),
    );
    let reply = eval(&over)?;
    assert_eq!(reply["nodes"]["b"]["error"], "결과가 유한한 숫자가 아닙니다.");
    assert_eq!(reply["nodes"]["b"]["out"], json!({}));
    assert_eq!(reply["nodes"]["b"]["flags"], json!(["undetermined"]));
    Ok(())
}

#[test]
fn edge_python_style_float_text_in_messages() -> TestResult {
    // 파이썬 repr 꼴: 1e-05·1e+16·0.0001·정수형 소수.
    let values = [("1e-5", "1e-05"), ("1e16", "1e+16"), ("0.0001", "0.0001"), ("1e15", "1000000000000000.0"), ("1.5e-7", "1.5e-07")];
    for (value, shown) in values {
        let text = format!(
            r#"{{"format":"odyssey-selector-project","format_version":1,"graph":{{"nodes":[{{"id":"u","kind":"util:unit_convert","params":{{"conversion":{value}}}}}],"links":[]}}}}"#
        );
        let reply = eval(&text)?;
        assert_eq!(reply["nodes"]["u"]["error"], format!("ValueError: 알 수 없는 변환 종류: {shown}"));
    }
    Ok(())
}

#[test]
fn golden_engine_replies_are_reproduced_bit_for_bit() -> TestResult {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("nodeflow").join("cases.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let tag = file["engine_tag"].as_str().unwrap_or_default();
    assert!(!tag.is_empty(), "골든에 엔진 태그가 없다 — pad-app nodeflow_equiv 를 PAD_WRITE_GOLDEN=1 로 돌려 굳힌다");
    let cases = file["cases"].as_array().ok_or("cases 없음")?;
    assert!(cases.len() >= 10, "동치 사례는 10건 이상");
    for case in cases {
        let name = case["name"].as_str().ok_or("name 없음")?;
        let want: Value = serde_json::from_str(case["engine_reply"].as_str().ok_or_else(|| format!("{name}: engine_reply 없음"))?)?;
        let got = eval(case["project"].as_str().ok_or("project 없음")?).map_err(|e| format!("{name}: {e}"))?;
        assert!(same(&got, &want), "{name} (엔진 {tag})\nRust: {got}\n엔진: {want}");
    }
    Ok(())
}

#[test]
fn web_golden_engine_replies_are_reproduced_bit_for_bit() -> TestResult {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("nodeflow").join("web_cases.json");
    let file: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    let commit = file["engine_commit"].as_str().unwrap_or_default();
    assert!(!commit.is_empty(), "골든에 엔진 커밋이 없다 — pad-app nodeflow_equiv 를 PAD_WRITE_GOLDEN=1 로 돌려 굳힌다");
    let cases = file["cases"].as_array().ok_or("cases 없음")?;
    assert!(cases.len() >= 20, "웹 동치 사례는 20건 이상");
    for case in cases {
        let name = case["name"].as_str().ok_or("name 없음")?;
        let want: Value = serde_json::from_str(case["engine_reply"].as_str().ok_or_else(|| format!("{name}: engine_reply 없음"))?)?;
        let got = evaluate_project_web(case["project"].as_str().ok_or("project 없음")?);
        assert!(same(&got, &want), "{name} (엔진 {commit})\nRust: {got}\n엔진: {want}");
    }
    Ok(())
}

#[test]
fn web_evaluation_keeps_builtin_replies_and_marks_engine_nodes_unsupported() -> TestResult {
    // 내장 노드만이면 웹 평가는 기존 평가와 같은 응답이다.
    let basic = project(
        json!([{"id": "a", "kind": "number", "params": {"value": 3.0}}, {"id": "b", "kind": "number", "params": {"value": 4.0}}, {"id": "s", "kind": "add"}, {"id": "d", "kind": "display"}]),
        json!([link("l1", "a", "value", "s", "a"), link("l2", "b", "value", "s", "b"), link("l3", "s", "result", "d", "value")]),
    );
    assert!(same(&evaluate_project_web(&basic), &eval(&basic)?));
    // 선정기 노드가 있으면 기존 평가는 엔진 몫(None), 웹 평가가 낸다.
    let with_tool = project(json!([{"id": "t", "kind": "tool:x"}, {"id": "d", "kind": "display"}]), json!([link("l1", "t", "o", "d", "value")]));
    assert!(evaluate_project(&with_tool).is_none());
    let reply = evaluate_project_web(&with_tool);
    assert_eq!(reply["unsupported"], json!(["t"]));
    assert_eq!(reply["nodes"]["d"]["error"], "웹 미지원 노드의 값을 받습니다 — 데스크톱 노드 편집기에서 계산하세요.");
    assert_eq!(reply["nodes"]["d"]["flags"], json!(["undetermined"]));
    assert!(reply["nodes"].get("t").is_none(), "미지원 노드는 줄이 없다");
    Ok(())
}
