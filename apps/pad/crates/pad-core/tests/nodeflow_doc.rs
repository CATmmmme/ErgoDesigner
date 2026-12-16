//! 노드 편집기 문서 노드 `pad:doc`(W8-4 P5-NF4, `.mdproj` v2)의 Rust 평가 — 문서를 읽는 쪽(`DocHost`)은 가짜로 두고 노드·핀·연결·오류 규칙만 본다.
//! 가짜 문서 `box.odpad`: 정의 `L := 2 m`(핀 L: 입력·출력), `W := 3 m`(입력·출력), `A := L W`(출력만 — 다른 정의를 읽어 덮어쓸 입력이 아니다)를 SI 수치로 흉내 낸다.
use pad_core::nodeflow::{DocHost, DocPins, evaluate_project, evaluate_project_docs};
use serde_json::{Value, json};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

#[derive(Default)]
struct Fake {
    runs: Vec<Vec<(String, f64)>>,
}

impl DocHost for Fake {
    fn pins(&mut self, path: &str) -> Result<DocPins, String> {
        match path {
            "box.odpad" => Ok(DocPins { ins: vec!["L".into(), "W".into()], outs: vec!["L".into(), "W".into(), "A".into()], ..DocPins::default() }),
            "sub/loop.odpad" => Err("include 순환: 'loop.odpad' 이(가) 이미 포함되는 중입니다".into()),
            _ => Err(format!("include 파일을 찾을 수 없습니다: {path}")),
        }
    }

    fn run(&mut self, _path: &str, given: &[(String, f64)]) -> Result<Vec<(String, f64)>, String> {
        self.runs.push(given.to_vec());
        let get = |n: &str, own: f64| given.iter().find(|(k, _)| k == n).map_or(own, |(_, v)| *v);
        let (l, w) = (get("L", 2.0), get("W", 3.0));
        Ok(vec![("L".into(), l), ("W".into(), w), ("A".into(), l * w)])
    }
}

fn project(version: u64, nodes: &Value, links: &Value) -> String {
    json!({ "format": "odyssey-selector-project", "format_version": version, "graph": { "nodes": nodes, "links": links } }).to_string()
}

fn link(id: &str, from: &str, from_pin: &str, to: &str, to_pin: &str) -> Value {
    json!({ "id": id, "from_node": from, "from_pin": from_pin, "to_node": to, "to_pin": to_pin })
}

fn doc_node(id: &str, path: &str) -> Value {
    json!({ "id": id, "kind": "pad:doc", "params": { "path": path } })
}

#[test]
fn regression_doc_node_uses_its_own_values_and_only_linked_inputs_override() -> TestResult {
    let nodes = json!([doc_node("d", "box.odpad"), {"id": "n", "kind": "number", "params": {"value": 5.0}}, {"id": "v", "kind": "display", "params": {}}]);
    // 연결 없음: 문서 자신의 값(L=2, W=3, A=6) — 입력 핀을 0.0 으로 덮지 않는다.
    let mut host = Fake::default();
    let reply = evaluate_project_docs(&project(2, &nodes, &json!([link("l1", "d", "A", "v", "value")])), &mut host).ok_or("엔진 몫으로 넘어감")?;
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["nodes"]["d"]["out"], json!({"L": 2.0, "W": 3.0, "A": 6.0}));
    assert_eq!(reply["nodes"]["d"]["in"], json!({"L": null, "W": null}));
    assert_eq!(reply["nodes"]["d"]["pins"], json!({"in": ["L", "W"], "out": ["L", "W", "A"]}));
    assert_eq!(reply["nodes"]["v"]["in"]["value"], 6.0);
    assert_eq!(host.runs, vec![Vec::<(String, f64)>::new()]);
    // L 에 숫자 노드 5 를 잇는다: 그 핀만 덮고 A = 5 × 3.
    let mut host = Fake::default();
    let links = json!([link("l1", "n", "value", "d", "L"), link("l2", "d", "A", "v", "value")]);
    let reply = evaluate_project_docs(&project(2, &nodes, &links), &mut host).ok_or("엔진 몫으로 넘어감")?;
    assert_eq!(reply["nodes"]["d"]["out"]["A"], 15.0);
    assert_eq!(reply["nodes"]["d"]["in"], json!({"L": 5.0, "W": null}));
    assert_eq!(host.runs, vec![vec![("L".to_string(), 5.0)]]);
    assert!(reply["nodes"]["n"].get("pins").is_none(), "핀 목록은 문서 노드 줄에만 있다");
    Ok(())
}

#[test]
fn edge_unreadable_doc_fails_only_that_node_and_keeps_linked_pins() -> TestResult {
    for path in ["sub/loop.odpad", "none.odpad", ""] {
        let nodes = json!([doc_node("d", path), {"id": "v", "kind": "display", "params": {}}, {"id": "n", "kind": "number", "params": {"value": 1.0}}]);
        let links = json!([link("l1", "n", "value", "d", "x"), link("l2", "d", "y", "v", "value")]);
        let reply = evaluate_project_docs(&project(2, &nodes, &links), &mut Fake::default()).ok_or("엔진 몫으로 넘어감")?;
        assert_eq!(reply["ok"], true, "{path:?}: 프로젝트 전체는 계산된다");
        let why = reply["nodes"]["d"]["error"].as_str().ok_or("노드 오류 없음")?;
        assert!(why.contains("순환") || why.contains("찾을 수 없") || why.contains("경로가 없"), "{path:?}: {why}");
        assert_eq!(reply["nodes"]["d"]["flags"], json!(["undetermined"]));
        assert_eq!(reply["nodes"]["d"]["pins"], json!({"in": ["x"], "out": ["y"]}), "연결에 적힌 핀을 그대로 받는다");
        assert_eq!(reply["nodes"]["v"]["error"], "입력 값이 없습니다: value");
        assert_eq!(reply["nodes"]["n"]["error"], Value::Null, "다른 노드는 계산된다");
    }
    Ok(())
}

#[test]
fn edge_link_to_a_missing_pin_of_a_readable_doc_rejects_the_project() -> TestResult {
    let nodes = json!([doc_node("d", "box.odpad"), {"id": "n", "kind": "number", "params": {}}]);
    let reply = evaluate_project_docs(&project(2, &nodes, &json!([link("l1", "n", "value", "d", "Q")])), &mut Fake::default()).ok_or("엔진 몫")?;
    assert_eq!(reply["ok"], false);
    assert_eq!(reply["error"]["message"], "d 에는 입력 핀 'Q' 이 없다 — 연결 l1: 웹 화면");
    Ok(())
}

#[test]
fn edge_versions_and_engine_boundaries() -> TestResult {
    let nodes = json!([doc_node("d", "box.odpad")]);
    let links = json!([]);
    // 호스트가 없으면 이 종류는 엔진 몫, 판은 1 만 받는다(기존 동치 유지).
    assert!(evaluate_project(&project(2, &nodes, &links)).is_none());
    let plain = json!([{"id": "n", "kind": "number", "params": {}}]);
    assert!(evaluate_project(&project(2, &plain, &links)).is_some_and(|r| r["error"]["message"].as_str().is_some_and(|m| m.contains("더 새 판(2)"))));
    // 호스트가 있으면 판 1·2 를 받고 3 은 거절한다.
    for (version, ok) in [(1, true), (2, true), (3, false), (0, false)] {
        let reply = evaluate_project_docs(&project(version, &nodes, &links), &mut Fake::default()).ok_or("엔진 몫")?;
        assert_eq!(reply["ok"], ok, "판 {version}: {reply}");
    }
    let reply = evaluate_project_docs(&project(3, &nodes, &links), &mut Fake::default()).ok_or("엔진 몫")?;
    assert!(reply["error"]["message"].as_str().is_some_and(|m| m.contains("더 새 판(3)")));
    // 문서 노드와 엔진 노드가 같이 있으면 계산할 곳이 없다.
    let mixed = json!([doc_node("d", "box.odpad"), {"id": "t", "kind": "tool:ballscrew", "params": {}}]);
    let reply = evaluate_project_docs(&project(2, &mixed, &links), &mut Fake::default()).ok_or("엔진 몫")?;
    assert_eq!((reply["ok"].clone(), reply["error"]["code"].clone()), (json!(false), json!("unsupported")));
    // 엔진 노드만 있으면 호스트가 있어도 엔진 몫.
    assert!(evaluate_project_docs(&project(1, &json!([{"id": "t", "kind": "tool:ballscrew", "params": {}}]), &links), &mut Fake::default()).is_none());
    Ok(())
}

#[test]
fn edge_non_finite_doc_input_is_refused_before_the_host_runs() -> TestResult {
    let nodes = json!([doc_node("d", "box.odpad"), {"id": "a", "kind": "number", "params": {"value": 1e308}}, {"id": "m", "kind": "add", "params": {}}]);
    let links = json!([link("l1", "a", "value", "m", "a"), link("l2", "a", "value", "m", "b"), link("l3", "m", "result", "d", "L")]);
    let mut host = Fake::default();
    let reply = evaluate_project_docs(&project(2, &nodes, &links), &mut host).ok_or("엔진 몫")?;
    assert_eq!(reply["nodes"]["d"]["error"], "결과가 유한한 숫자가 아닙니다.", "무한 입력은 다른 노드와 같은 문구로 거절한다");
    assert!(host.runs.is_empty());
    Ok(())
}
