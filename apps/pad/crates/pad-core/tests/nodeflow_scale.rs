//! 노드 편집기 웹 평가의 규모 시험(M8-R1 B1): 큰 `.mdproj` 도 몇 초 안에 응답해야 한다(연결 검사·위상 정렬·미지원 하류 표시가 연결 수의 3제곱으로 늘던 결함).
//! 시험은 평가를 별도 스레드에서 돌리고 시간 안에 못 끝나면 실패로 센다(옛 구현은 끝나지 않는다 — 그 스레드는 시험 프로세스가 끝날 때 같이 사라진다).
use pad_core::nodeflow::evaluate_project_web;
use serde_json::{Value, json};
use std::sync::mpsc;
use std::time::Duration;

const N: usize = 20_000;
/// 선형 구현이 디버그 빌드에서 1 초 안팎으로 끝나는 크기이므로 넉넉한 상한.
const LIMIT: Duration = Duration::from_secs(20);

fn project(nodes: Vec<Value>, links: Vec<Value>) -> String {
    json!({ "format": "odyssey-selector-project", "format_version": 1, "graph": { "nodes": nodes, "links": links } }).to_string()
}

fn link(id: &str, from: &str, from_pin: &str, to: &str, to_pin: &str) -> Value {
    json!({ "id": id, "from_node": from, "from_pin": from_pin, "to_node": to, "to_pin": to_pin })
}

/// 평가를 스레드에서 돌려 `LIMIT` 안에 응답을 받는다.
fn timed(text: String) -> Value {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(evaluate_project_web(&text));
    });
    rx.recv_timeout(LIMIT).unwrap_or_else(|_| panic!("{} 초 안에 응답하지 못했다", LIMIT.as_secs()))
}

/// 숫자 노드 하나(값 1) 뒤에 `add` 가 N 개 사슬로 이어지고, 연결은 끝에서부터 역순으로 적힌다.
fn reversed_chain() -> (Vec<Value>, Vec<Value>) {
    let mut nodes = vec![json!({"id": "n0", "kind": "number", "params": {"value": 1.0}})];
    nodes.extend((1..=N).map(|i| json!({"id": format!("n{i}"), "kind": "add", "params": {}})));
    let links = (0..N)
        .rev()
        .map(|i| link(&format!("l{i}"), &format!("n{i}"), if i == 0 { "value" } else { "result" }, &format!("n{}", i + 1), "a"))
        .collect();
    (nodes, links)
}

#[test]
fn a_long_chain_with_links_written_backwards_is_evaluated_in_time() {
    let (nodes, links) = reversed_chain();
    let reply = timed(project(nodes, links));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    let last = &reply["nodes"][format!("n{N}")];
    assert_eq!(last["out"]["result"], json!(1.0), "끝 노드: {last}");
    assert_eq!(reply["nodes"].as_object().map(|m| m.len()), Some(N + 1));
}

#[test]
fn values_downstream_of_an_unsupported_node_are_marked_in_time() {
    // 미지원 노드(tool:x) 하나에서 시작해 사슬 전체가 '웹 미지원' 을 받는다 — 연결은 역순.
    let mut nodes = vec![json!({"id": "n0", "kind": "tool:x"})];
    nodes.extend((1..=N).map(|i| json!({"id": format!("n{i}"), "kind": "add", "params": {}})));
    let links = (0..N).rev().map(|i| link(&format!("l{i}"), &format!("n{i}"), "result", &format!("n{}", i + 1), "a")).collect();
    let reply = timed(project(nodes, links));
    assert_eq!(reply["ok"], json!(true), "{reply}");
    assert_eq!(reply["unsupported"], json!(["n0"]));
    let last = &reply["nodes"][format!("n{N}")];
    assert_eq!(last["flags"], json!(["undetermined"]), "{last}");
    assert_eq!(last["error"], json!("웹 미지원 노드의 값을 받습니다 — 데스크톱 노드 편집기에서 계산하세요."));
}

#[test]
fn a_cycle_closing_a_long_chain_is_reported_at_that_link_in_time() {
    let (nodes, mut links) = reversed_chain();
    // 맨 끝 연결: 마지막 add 의 결과를 첫 add(n1)의 b 입력에 잇는다 → 순환. 연결 id 는 목록 맨 끝이다.
    links.push(link("close", &format!("n{N}"), "result", "n1", "b"));
    let reply = timed(project(nodes, links));
    assert_eq!(reply["ok"], json!(false), "{reply}");
    assert_eq!(reply["error"]["message"], json!(format!("n{N} -> n1 연결은 순환을 만든다 — 연결 close: 웹 화면")));
}

#[test]
fn link_id_duplicates_in_a_long_list_are_found_in_time() {
    let (nodes, mut links) = reversed_chain();
    links.push(link("l5", "n0", "value", "n2", "b"));
    let reply = timed(project(nodes, links));
    assert_eq!(reply["error"]["message"], json!("연결 id 가 겹칩니다: l5: 웹 화면"), "{reply}");
}

/// 첫 오류가 이긴다 — 순환을 만드는 연결과 다른 오류의 순서(연결 목록 순서)가 응답을 정한다.
#[test]
fn the_first_failing_link_in_file_order_decides_the_error() {
    let nodes = || vec![json!({"id": "a", "kind": "add"}), json!({"id": "b", "kind": "add"}), json!({"id": "c", "kind": "add"})];
    let chain = || vec![link("l1", "a", "result", "b", "a"), link("l2", "b", "result", "c", "a")];
    let message = |links: Vec<Value>| timed(project(nodes(), links))["error"]["message"].as_str().unwrap_or_default().to_owned();
    // 순환이 먼저, 없는 핀이 나중 → 순환.
    let mut links = chain();
    links.extend([link("l3", "c", "result", "a", "a"), link("l4", "a", "nope", "c", "b")]);
    assert_eq!(message(links), "c -> a 연결은 순환을 만든다 — 연결 l3: 웹 화면");
    // 없는 핀이 먼저, 순환이 나중 → 없는 핀.
    let mut links = chain();
    links.extend([link("l3", "a", "nope", "c", "b"), link("l4", "c", "result", "a", "a")]);
    assert_eq!(message(links), "a 에는 출력 핀 'nope' 이 없다 — 연결 l3: 웹 화면");
    // 같은 연결 안에서는 핀 검사가 순환보다 앞이다.
    let mut links = chain();
    links.push(link("l3", "c", "nope", "a", "a"));
    assert_eq!(message(links), "c 에는 출력 핀 'nope' 이 없다 — 연결 l3: 웹 화면");
    // 두 연결이 함께 순환을 만들면 먼저 적힌 쪽(그 연결이 닫는다).
    let links = vec![link("l1", "a", "result", "b", "a"), link("l2", "b", "result", "c", "a"), link("l3", "c", "result", "a", "a")];
    assert_eq!(message(links), "c -> a 연결은 순환을 만든다 — 연결 l3: 웹 화면");
    // 자기 자신 연결은 순환 검사 전에 걸린다.
    assert_eq!(message(vec![link("l1", "a", "result", "a", "a")]), "자기 자신에 연결할 수 없다: a — 연결 l1: 웹 화면");
}
