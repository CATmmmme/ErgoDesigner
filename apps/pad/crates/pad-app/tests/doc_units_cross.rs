//! 문서를 넘는 화폐 값(결함 찾기 1회차 M3, 2026-11-20): 포함 '값' 모드와 노드 편집기 문서 노드는 기준 화폐가 다른 문서의 값을 수치만 넘겨 받는 문서의 기준 화폐로 다시 읽히게 하면 안 된다.
//! 정한 것 `[AI 제안]`: 포함 값은 기준 화폐 이름을 달고 넘어가 받는 문서가 자기 환율표로 환산(없으면 `missing_rate`), 문서 노드는 f64 왕복이라 기준 화폐가 다른 문서의 화폐 핀끼리 이으면 그 노드의 오류.
//! 기대값은 손으로 푼 값: 1 USD = 1350 KRW(시험용 값, 출처 아님) — 10 USD = 13500 KRW.
use pad_app::{Docs, IncludeStep, Shared, project_calc};
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-units-cross", name)
}

fn math(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "source": source})
}

/// 환율표(`calc_options.currency`)를 가진 문서 파일.
fn write_doc(path: &Path, calc_options: &Value, regions: &Value) -> TestResult {
    let doc = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI", "calc_options": calc_options},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]});
    fs::write(path, doc.to_string())?;
    Ok(())
}

fn usd_base() -> Value {
    json!({"currency": {"base": "USD", "rates": {"KRW": 0.00074}}})
}

fn krw_base() -> Value {
    json!({"currency": {"base": "KRW", "rates": {"USD": 1350}}})
}

fn text(v: &Value, region: &str) -> String {
    v["results"][region]["text"].as_str().or_else(|| v["results"][region]["error"].as_str()).unwrap_or("").to_owned()
}

/// 포함 '값' 모드: 기준 USD 문서의 `10 USD` 를 기준 KRW 문서가 값으로 가져오면 13500 KRW 여야 한다(10 KRW 가 아니다).
#[test]
fn regression_values_include_carries_the_source_base_currency_name() -> TestResult {
    let root = dir("values")?;
    write_doc(&root.join("b.odpad"), &usd_base(), &json!([math("r1", "p := 10 USD"), math("r2", "n := 4 m")]))?;
    write_doc(&root.join("a.odpad"), &krw_base(), &json!([{"id": "n1", "type": "include", "path": "b.odpad", "mode": "values"}]))?;
    let mut docs = Docs::default();
    let id = docs.open(&root.join("a.odpad"))?["id"].as_str().ok_or("id")?.to_owned();
    let IncludeStep::Run(job) = docs.include_begin(&id, "refresh", &json!({"region": "n1"}))? else { return Err("읽기 일감이 아님".into()) };
    let reply = job.run();
    assert_eq!(reply["status"], "ok", "{reply}");
    let stored: Vec<(String, String)> = reply["values"].as_array().ok_or("values")?.iter().map(|v| (v["name"].as_str().unwrap_or_default().to_owned(), v["text"].as_str().unwrap_or_default().to_owned())).collect();
    assert!(stored.contains(&("p".into(), "(1e1 USD)".into())), "화폐 값은 기준 화폐 이름을 달고 넘어간다: {stored:?}");
    assert!(stored.contains(&("n".into(), "(4e0 m)".into())), "다른 값은 그대로: {stored:?}");
    // 받는 쪽: 같은 저장값을 값 모드 include 로 받은 문서 — 자기 환율표로 환산한다.
    let values: serde_json::Map<String, Value> = stored.iter().map(|(n, t)| (n.clone(), json!(t))).collect();
    let cached = json!({"at": "2026-11-20T00:00:00Z", "values": values});
    write_doc(
        &root.join("c.odpad"),
        &krw_base(),
        &json!([{"id": "n1", "type": "include", "path": "b.odpad", "mode": "values", "cached_at": cached}, math("y", "y := p / (1 KRW)"), math("z", "z := p / (1 USD)")]),
    )?;
    let mut docs = Docs::default();
    let cid = docs.open(&root.join("c.odpad"))?["id"].as_str().ok_or("id")?.to_owned();
    let shown = docs.summary_of(&cid)?;
    assert_eq!(text(&shown, "y"), "13500", "10 USD = 13500 KRW: {shown}");
    assert_eq!(text(&shown, "z"), "10", "{shown}");
    // 받는 문서에 환율표가 없으면 환산할 수 없다: 조용히 틀린 값이 아니라 환율 없음 오류.
    write_doc(
        &root.join("d.odpad"),
        &json!({}),
        &json!([{"id": "n1", "type": "include", "path": "b.odpad", "mode": "values", "cached_at": cached}, math("y", "y := p")]),
    )?;
    let mut docs = Docs::default();
    let did = docs.open(&root.join("d.odpad"))?["id"].as_str().ok_or("id")?.to_owned();
    let shown = docs.summary_of(&did)?;
    assert!(text(&shown, "y").contains("환율표에 USD 환율이 없습니다"), "{shown}");
    Ok(())
}

fn doc_node(id: &str, path: &str) -> Value {
    json!({ "id": id, "kind": "pad:doc", "params": { "path": path } })
}

fn link(id: &str, from: &str, from_pin: &str, to: &str, to_pin: &str) -> Value {
    json!({ "id": id, "from_node": from, "from_pin": from_pin, "to_node": to, "to_pin": to_pin })
}

fn project_text(nodes: &Value, links: &Value) -> Result<String, Box<dyn StdError>> {
    let p = json!({"format": "odyssey-selector-project", "format_version": 2, "graph": {"nodes": nodes, "links": links}});
    Ok(format!("{}\n", serde_json::to_string_pretty(&p)?))
}

fn state(root: &Path, text: &str) -> Result<(Shared, String), Box<dyn StdError>> {
    let path = root.join("g.mdproj");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.approve_picked_any(Some(path.clone()), &["odpad", "mdproj"], false)?;
    let id = docs.project_open(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id")?.to_owned();
    let approved = docs.trust_path(&id)?;
    assert_eq!(docs.trust_document(&id, &approved, false)?["trusted"], true);
    Ok((Mutex::new(docs), id))
}

fn calc(shared: &Shared, id: &str, text: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&project_calc(shared, id, text)?)?)
}

/// 문서 노드(블록): 기준 화폐가 다른 두 문서의 화폐 핀을 이으면 f64 만 넘어가 값이 틀리므로 그 노드의 오류다. 기준이 같거나 화폐가 아닌 핀은 그대로 통한다.
#[test]
fn regression_doc_nodes_refuse_currency_values_across_different_base_currencies() -> TestResult {
    let root = dir("block")?;
    write_doc(&root.join("a.odpad"), &usd_base(), &json!([math("r1", "p := 10 USD"), math("r2", "n := 4 m")]))?;
    write_doc(&root.join("b.odpad"), &krw_base(), &json!([math("r1", "p := 1 $"), math("r2", "n := 1 m"), math("r3", "q := p * 2")]))?;
    write_doc(&root.join("c.odpad"), &usd_base(), &json!([math("r1", "p := 1 $"), math("r2", "q := p * 2")]))?;
    let nodes = json!([doc_node("a", "a.odpad"), doc_node("b", "b.odpad"), doc_node("c", "c.odpad")]);
    // 화폐 핀: A(USD 기준) → B(KRW 기준) — 10 이 10 KRW 로 읽히는 길
    let text = project_text(&nodes, &json!([link("l1", "a", "p", "b", "p")]))?;
    let (shared, id) = state(&root, &text)?;
    let reply = calc(&shared, &id, &text)?;
    assert_eq!(reply["ok"], true, "{reply}");
    let b = &reply["nodes"]["b"];
    assert!(b["error"].as_str().is_some_and(|m| m.contains("기준 화폐") && m.contains("USD") && m.contains("KRW")), "{b}");
    assert_eq!(b["out"], json!({}), "{b}");
    // 화폐가 아닌 핀(길이)은 기준 화폐와 상관없이 통한다
    let text = project_text(&nodes, &json!([link("l1", "a", "n", "b", "n")]))?;
    let reply = calc(&shared, &id, &text)?;
    assert_eq!(reply["nodes"]["b"]["error"], Value::Null, "{reply}");
    assert_eq!(reply["nodes"]["b"]["out"]["n"], json!(4.0), "{reply}");
    // 기준 화폐가 같은 문서끼리는 화폐 핀도 통한다(10 USD → 20 USD)
    let text = project_text(&nodes, &json!([link("l1", "a", "p", "c", "p")]))?;
    let reply = calc(&shared, &id, &text)?;
    assert_eq!(reply["nodes"]["c"]["error"], Value::Null, "{reply}");
    assert_eq!(reply["nodes"]["c"]["out"]["q"], json!(20.0), "{reply}");
    Ok(())
}
