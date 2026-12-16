//! 노드 편집기 문서 노드 `pad:doc` + `.mdproj` v2(W8-4 P5-NF4): 왕복 바이트, 문서를 읽어 계산(입력 핀은 이름이 같은 정의를 덮어씀·차원 유지),
//! 폴더 밖 경로·링크·신뢰 밖·순환 거절, 모르는 판. 창 없음.
mod common;
use pad_app::{Docs, Shared, project_calc};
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
    tmp_dir::temp_dir_real_plain("pad-app-project-doc", name)
}

fn math(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "source": source})
}

fn write_doc(path: &Path, regions: &Value) -> TestResult {
    fs::create_dir_all(path.parent().ok_or("부모 없음")?)?;
    let doc = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]});
    fs::write(path, doc.to_string())?;
    Ok(())
}

/// 상자 문서: 입력이 될 상수 L·W, 다른 정의를 읽는 A·X(출력만), 포함한 문서의 K.
fn write_box(root: &Path) -> TestResult {
    write_doc(&root.join("sub/k.odpad"), &json!([math("r1", "K := 4")]))?;
    write_doc(
        &root.join("sub/box.odpad"),
        &json!([math("r1", "L := 2 m"), math("r2", "W := 3 m"), math("r3", "A := L*W"), math("r4", "X := L + 1 m"), json!({"id": "r5", "type": "include", "path": "k.odpad", "mode": "defs"})]),
    )?;
    Ok(())
}

fn link(id: &str, from: &str, from_pin: &str, to: &str, to_pin: &str) -> Value {
    json!({ "id": id, "from_node": from, "from_pin": from_pin, "to_node": to, "to_pin": to_pin })
}

fn doc_node(id: &str, path: &str) -> Value {
    json!({ "id": id, "kind": "pad:doc", "params": { "path": path } })
}

fn project_text(version: u64, nodes: &Value, links: &Value) -> Result<String, Box<dyn StdError>> {
    let p = json!({"format": "odyssey-selector-project", "format_version": version, "graph": {"nodes": nodes, "links": links}});
    Ok(format!("{}\n", serde_json::to_string_pretty(&p)?))
}

fn open(docs: &mut Docs, p: &Path) -> Result<Value, Box<dyn StdError>> {
    docs.approve_picked_any(Some(p.to_path_buf()), &["odpad", "mdproj"], false)?;
    Ok(docs.project_open(p.to_string_lossy().as_ref())?)
}

fn id_of(v: &Value) -> Result<String, Box<dyn StdError>> {
    Ok(v["id"].as_str().ok_or("id 없음")?.to_owned())
}

/// 프로젝트 파일을 쓰고 연 공유 상태(신뢰는 `trusted` 일 때만).
fn state(root: &Path, text: &str, trusted: bool) -> Result<(Shared, String), Box<dyn StdError>> {
    let path = root.join("g.mdproj");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let id = id_of(&open(&mut docs, &path)?)?;
    if trusted {
        let approved = docs.trust_path(&id)?;
        assert_eq!(docs.trust_document(&id, &approved, false)?["trusted"], true);
    }
    Ok((Mutex::new(docs), id))
}

fn calc(shared: &Shared, id: &str, text: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(serde_json::from_str(&project_calc(shared, id, text)?)?)
}

fn near(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|x| (x - want).abs() <= want.abs() * 1e-12)
}

#[test]
fn regression_v2_file_round_trips_byte_for_byte_and_v1_stays_v1() -> TestResult {
    let root = dir("roundtrip")?;
    let v2 = project_text(2, &json!([doc_node("d", "sub/box.odpad"), {"id": "n", "kind": "number", "params": {"value": 5.0}}]), &json!([link("l1", "n", "value", "d", "L")]))?;
    let path = root.join("a.mdproj");
    fs::write(&path, &v2)?;
    let mut docs = Docs::default();
    let opened = open(&mut docs, &path)?;
    let text = opened["text"].as_str().ok_or("text 없음")?;
    assert_eq!(text, v2);
    docs.project_save(&id_of(&opened)?, text)?;
    assert_eq!(fs::read_to_string(&path)?, v2, "v2 도 열고 그대로 저장하면 바이트가 같다");
    let v1 = project_text(1, &json!([{"id": "n", "kind": "number", "params": {"value": 5.0}}]), &json!([]))?;
    let p1 = root.join("b.mdproj");
    fs::write(&p1, &v1)?;
    let o1 = open(&mut docs, &p1)?;
    docs.project_save(&id_of(&o1)?, o1["text"].as_str().ok_or("text 없음")?)?;
    assert_eq!(fs::read_to_string(&p1)?, v1, "v1 은 v1 그대로");
    // 모르는 판(3)은 열지도 저장하지도 않는다.
    let v3 = v2.replace("\"format_version\": 2", "\"format_version\": 3");
    let p3 = root.join("c.mdproj");
    fs::write(&p3, &v3)?;
    assert!(docs.approve_picked_any(Some(p3.clone()), &["mdproj"], false).is_ok());
    assert!(docs.project_open(p3.to_string_lossy().as_ref()).is_err_and(|e| e.contains("더 새 판(3)")));
    assert!(docs.project_save(&id_of(&opened)?, &v3).is_err());
    assert_eq!(fs::read_to_string(&path)?, v2);
    Ok(())
}

#[test]
fn regression_pad_doc_reads_the_document_and_linked_inputs_override_its_definitions() -> TestResult {
    let root = dir("calc")?;
    write_box(&root)?;
    let nodes = json!([doc_node("d", "sub/box.odpad"), {"id": "n", "kind": "number", "params": {"value": 5.0}}, {"id": "v", "kind": "display", "params": {}}]);
    let links = json!([link("l1", "d", "A", "v", "value")]);
    let text = project_text(2, &nodes, &links)?;
    let (shared, id) = state(&root, &text, true)?;
    // 연결 없는 입력은 문서 자신의 값: L=2 m, W=3 m → A=6 m², X=3 m, 포함한 문서의 K=4.
    let reply = calc(&shared, &id, &text)?;
    assert_eq!(reply["ok"], true, "{reply}");
    let d = &reply["nodes"]["d"];
    assert_eq!(d["error"], Value::Null, "{d}");
    assert_eq!(d["pins"], json!({"in": ["L", "W", "K"], "out": ["L", "W", "A", "X", "K"]}), "{d}");
    assert!(near(&d["out"]["A"], 6.0) && near(&d["out"]["X"], 3.0) && near(&d["out"]["K"], 4.0), "{d}");
    assert!(near(&reply["nodes"]["v"]["in"]["value"], 6.0));
    // L 에 5 를 잇는다 → 같은 이름의 정의를 덮어쓰고 차원(m)을 지켜 A=15, X=6(`L + 1 m` 가 차원 오류 없이 계산).
    let linked = project_text(2, &nodes, &json!([link("l1", "n", "value", "d", "L"), link("l2", "d", "A", "v", "value")]))?;
    let reply = calc(&shared, &id, &linked)?;
    let d = &reply["nodes"]["d"];
    assert!(near(&d["out"]["A"], 15.0) && near(&d["out"]["X"], 6.0) && near(&d["out"]["L"], 5.0) && near(&d["out"]["W"], 3.0), "{d}");
    assert!(near(&d["in"]["L"], 5.0) && d["in"]["W"].is_null());
    // 문서 파일은 계산이 덮지 않는다.
    assert!(fs::read_to_string(root.join("sub/box.odpad"))?.contains("L := 2 m"));
    // 입력 핀이 아닌 이름(A)에 연결하면 프로젝트 전체가 '없는 핀' 오류.
    let bad = project_text(2, &nodes, &json!([link("l1", "n", "value", "d", "A")]))?;
    let reply = calc(&shared, &id, &bad)?;
    assert_eq!(reply["ok"], false);
    assert!(reply["error"]["message"].as_str().is_some_and(|m| m.contains("입력 핀 'A'")), "{reply}");
    Ok(())
}

#[test]
fn edge_untrusted_project_does_not_read_documents_but_builtin_nodes_still_work() -> TestResult {
    let root = dir("untrusted")?;
    write_box(&root)?;
    let nodes = json!([doc_node("d", "sub/box.odpad"), {"id": "n", "kind": "number", "params": {"value": 5.0}}]);
    let text = project_text(2, &nodes, &json!([]))?;
    let (shared, id) = state(&root, &text, false)?;
    let reply = calc(&shared, &id, &text)?;
    assert_eq!(reply["ok"], true, "{reply}");
    assert!(reply["nodes"]["d"]["error"].as_str().is_some_and(|m| m.contains("신뢰하지 않은")), "{reply}");
    assert_eq!(reply["nodes"]["d"]["out"], json!({}));
    assert!(near(&reply["nodes"]["n"]["out"]["value"], 5.0));
    Ok(())
}

#[test]
fn edge_paths_outside_the_project_folder_are_refused_without_leaking_content() -> TestResult {
    let root = dir("escape")?;
    let inner = root.join("proj");
    write_doc(&root.join("secret.odpad"), &json!([math("r1", "secret := 77")]))?;
    write_doc(&inner.join("ok.odpad"), &json!([math("r1", "x := 1")]))?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&root, inner.join("up"))?;
    let abs = root.join("secret.odpad").to_string_lossy().into_owned();
    let mut paths = vec!["../secret.odpad", "sub/../../secret.odpad", "/secret.odpad", "C:/secret.odpad", "\\\\srv\\s\\secret.odpad", "ok.txt", "missing.odpad", &abs];
    if cfg!(unix) {
        paths.push("up/secret.odpad");
    }
    for path in paths {
        let text = project_text(2, &json!([doc_node("d", path)]), &json!([]))?;
        let (shared, id) = state(&inner, &text, true)?;
        let reply = calc(&shared, &id, &text)?;
        assert_eq!(reply["ok"], true, "{path}: {reply}");
        assert!(reply["nodes"]["d"]["error"].is_string(), "{path}: 거절해야 함 {reply}");
        assert!(!reply.to_string().contains("77"), "{path}: 밖 문서의 값이 새면 안 됨");
    }
    let text = project_text(2, &json!([doc_node("d", "ok.odpad")]), &json!([]))?;
    let (shared, id) = state(&inner, &text, true)?;
    assert!(near(&calc(&shared, &id, &text)?["nodes"]["d"]["out"]["x"], 1.0), "폴더 안은 통과");
    Ok(())
}

#[test]
fn edge_include_cycle_behind_a_doc_node_is_that_nodes_error() -> TestResult {
    let root = dir("cycle")?;
    let inc = |path: &str| json!({"id": "i", "type": "include", "path": path, "mode": "defs"});
    write_doc(&root.join("a.odpad"), &json!([math("r1", "a := 1"), inc("b.odpad")]))?;
    write_doc(&root.join("b.odpad"), &json!([math("r1", "b := 2"), inc("a.odpad")]))?;
    write_doc(&root.join("self.odpad"), &json!([inc("self.odpad")]))?;
    write_doc(&root.join("fine.odpad"), &json!([math("r1", "c := 3")]))?;
    let nodes = json!([doc_node("a", "a.odpad"), doc_node("s", "self.odpad"), doc_node("f", "fine.odpad")]);
    let text = project_text(2, &nodes, &json!([]))?;
    let (shared, id) = state(&root, &text, true)?;
    let reply = calc(&shared, &id, &text)?;
    assert_eq!(reply["ok"], true, "{reply}");
    for node in ["a", "s"] {
        assert!(reply["nodes"][node]["error"].as_str().is_some_and(|m| m.contains("순환")), "{node}: {reply}");
    }
    assert_eq!(reply["nodes"]["f"]["error"], Value::Null, "순환 아닌 문서는 같은 프로젝트에서 계산된다");
    // 같은 문서를 두 노드가 쓰는 것(마름모)은 순환이 아니다.
    let twice = project_text(2, &json!([doc_node("p", "fine.odpad"), doc_node("q", "fine.odpad")]), &json!([]))?;
    let reply = calc(&shared, &id, &twice)?;
    assert!(near(&reply["nodes"]["p"]["out"]["c"], 3.0) && near(&reply["nodes"]["q"]["out"]["c"], 3.0), "{reply}");
    Ok(())
}

/// 고침1: 입력 덮어쓰기는 글을 다시 해석하지 않는다 — 문서가 단위 이름(`m`)을 변수로 가려도 값·차원이 그대로고, 문서에 내부 이름(`pad_in_0`)이 이미 있어도 부딪치지 않는다.
#[test]
fn regression_input_override_is_not_shadowed_by_user_names_for_units() -> TestResult {
    let root = dir("shadow")?;
    write_doc(&root.join("s.odpad"), &json!([math("r1", "m := 2"), math("r2", "L := 100 cm"), math("r3", "T := L/(1 s)"), math("r4", "pad_in_0 := 7")]))?;
    let nodes = json!([doc_node("d", "s.odpad"), {"id": "n", "kind": "number", "params": {"value": 5.0}}]);
    let text = project_text(2, &nodes, &json!([link("l1", "n", "value", "d", "L")]))?;
    let (shared, id) = state(&root, &text, true)?;
    let d = calc(&shared, &id, &text)?["nodes"]["d"].clone();
    assert_eq!(d["error"], Value::Null, "{d}");
    // L 은 5 m(차원 길이), m 변수는 2 그대로: 값 5, T = 5 m/s → SI 값 5.
    assert!(near(&d["out"]["L"], 5.0) && near(&d["out"]["T"], 5.0) && near(&d["out"]["m"], 2.0) && near(&d["out"]["pad_in_0"], 7.0), "{d}");
    Ok(())
}

/// 고침2: 내부 입력 이름(`pad_in_<n>`)이 문서가 실제로 정의하는 이름과 부딪치지 않는다 — 첨자 꼴(`pad_{in_0}`)·시트 이름·include 로 들어온 정의도 같다.
#[test]
fn regression_input_key_avoids_names_the_document_defines_in_any_form() -> TestResult {
    let root = dir("keyclash")?;
    write_doc(&root.join("k.odpad"), &json!([math("r1", "pad_in_0 := 9")]))?;
    let sheet = json!({"id": "sh", "type": "sheet", "cells": {"A1": "7"}, "names": {"pad_in_0": "A1"}});
    let include = json!({"id": "inc", "type": "include", "path": "k.odpad", "mode": "defs"});
    let cases = [
        ("sub", json!([math("r1", "L := 2"), math("r2", "pad_{in_0} := 7")])),
        ("sheet", json!([math("r1", "L := 2"), sheet])),
        ("include", json!([math("r1", "L := 2"), include])),
    ];
    let mut wrong = Vec::new();
    for (name, regions) in cases {
        write_doc(&root.join(format!("{name}.odpad")), &regions)?;
        let nodes = json!([doc_node("d", &format!("{name}.odpad")), {"id": "n", "kind": "number", "params": {"value": 5.0}}]);
        let text = project_text(2, &nodes, &json!([link("l1", "n", "value", "d", "L")]))?;
        let (shared, id) = state(&root, &text, true)?;
        let d = calc(&shared, &id, &text)?["nodes"]["d"].clone();
        if d["error"] != Value::Null || !near(&d["out"]["L"], 5.0) {
            wrong.push(format!("{name}: L 은 연결한 5 여야 한다(문서의 pad_in_ 정의 값이 아니라) {d}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    Ok(())
}
