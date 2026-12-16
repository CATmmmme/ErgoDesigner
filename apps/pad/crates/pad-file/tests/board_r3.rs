//! 프로젝트 보드 3단계: 읽기 좋은 영역 id(보드 설계서 3.4 [AI 제안]) — 보드 문서의 새 셀렉터 영역은 도구 약칭 + 번호(`lmguide1`), 그 밖은 `r<번호>`.
//! 이미 있는 `r<번호>` id 는 바꾸지 않는다(자료 식별자·옛 파일 호환). 값은 모두 지어낸 것.
use pad_core::{Document, EditOp, SelectorEngine, ToolInfo, apply_op};
use pad_file::from_str;
use pad_file::opjson::{fresh_id_for, id_stem, parse_op};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// 도구 이름만 아는 가짜 엔진(입력 핀 없음) — 영역 id 규칙만 본다.
struct Fake(Vec<&'static str>);
impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "t".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.0.contains(&tool_id).then(|| ToolInfo { pins: BTreeMap::new(), catalog_sha256: None, input_keys: None })
    }
    fn calc(&self, _: &str, _: &str) -> Result<String, String> {
        Err("계산 안 함".into())
    }
}

fn board_doc(sections_regions: Value) -> Document {
    let text = json!({"id": "b", "meta": {"title": "t", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "regions": sections_regions, "children": []}],
        "board": {"v": 1, "nodes": [], "edges": []}})
    .to_string();
    from_str(&text).expect("열기").0
}

fn run(doc: &mut Document, engine: &Fake, op: Value) -> Option<String> {
    let (edit, id) = parse_op(doc, &op, Some(engine)).expect("해석");
    apply_op(doc, edit).expect("적용");
    id
}

fn ids(doc: &Document) -> Vec<String> {
    doc.sections.iter().flat_map(|s| s.regions.iter().map(|r| r.id.clone())).collect()
}

#[test]
fn stem_keeps_ascii_alnum_lowercase_without_leading_digits() {
    assert_eq!(id_stem("lmguide").as_deref(), Some("lmguide"));
    assert_eq!(id_stem("Ball_Screw-2").as_deref(), Some("ballscrew2"));
    assert_eq!(id_stem("9bolt").as_deref(), Some("bolt"), "식별자는 숫자로 시작할 수 없다");
    assert_eq!(id_stem("a_very_long_tool_identifier").as_deref(), Some("averylongtoo"), "12자까지");
    assert_eq!(id_stem("볼트").as_deref(), None);
    assert_eq!(id_stem("123").as_deref(), None);
}

#[test]
fn board_selector_ids_are_tool_stem_plus_number() {
    let engine = Fake(vec!["lmguide", "ball_screw"]);
    let mut doc = board_doc(json!([{"id": "r1", "type": "math", "source": "a := 1"}, {"id": "r2", "type": "math", "source": "b := 2"}]));
    // insert_region 은 준 위치 뒤에 넣고 새 id 를 돌려준다
    let a = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide", "after": "r2"})).expect("id");
    let b = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide", "after": "r2"})).expect("id");
    let c = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "ball_screw", "after": "r2"})).expect("id");
    assert_eq!((a.as_str(), b.as_str(), c.as_str()), ("lmguide1", "lmguide2", "ballscrew1"));
    // 수식 영역은 그대로 r<번호>(r1·r2 다음)
    let m = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "math", "after": "r2"})).expect("id");
    assert_eq!(m, "r3", "셀렉터가 아닌 영역은 r<번호>: {:?}", ids(&doc));
    // 이미 있는 r<번호> id 는 그대로
    assert!(ids(&doc).iter().any(|i| i == "r1") && ids(&doc).iter().any(|i| i == "r2"));
}

#[test]
fn add_card_names_every_selector_region_and_skips_taken_numbers() {
    let engine = Fake(vec!["lmguide"]);
    let mut doc = board_doc(json!([{"id": "lmguide3", "type": "math", "source": "x := 1"}]));
    let op = json!({"op": "add_card", "kind": "selector", "x": 0, "y": 0, "width": 300, "height": 200,
        "regions": [{"kind": "selector", "tool_id": "lmguide"}, {"kind": "selector", "tool_id": "lmguide"}]});
    run(&mut doc, &engine, op);
    let all = ids(&doc);
    assert!(all.contains(&"lmguide4".to_string()) && all.contains(&"lmguide5".to_string()), "가장 큰 번호 + 1 부터: {all:?}");
}

#[test]
fn old_documents_keep_r_numbers() {
    // 보드가 없는 `.odpad` 문서는 셀렉터 영역도 r<번호> 그대로(옛 파일·에이전트 문서 호환)
    let engine = Fake(vec!["lmguide"]);
    let text = json!({"id": "b", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []}]})
    .to_string();
    let mut doc = from_str(&text).expect("열기").0;
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide", "after": "r1"})).expect("id");
    assert_eq!(id, "r2");
    // 같은 규칙을 함수로도: 보드 없음 → fresh_id 와 같다
    let sel = pad_core::RegionBody::Selector(pad_core::SelectorSpec { tool_id: "lmguide".into(), ..Default::default() });
    assert_eq!(fresh_id_for(&doc, &sel), "r3");
}

#[test]
fn candidate_ids_are_never_unit_names() {
    // 후보가 단위 이름과 같으면 다음 번호로 비켜 가는 안전망이 있다(`fresh_id_for`). 지금 내장 단위 표에는 `<글자><숫자>` 꼴 이름이 없어
    // 비켜 가는 경우는 안 생긴다 — 대신 흔한 짧은 도구 약칭이 단위 이름이 되지 않는 것을 지킨다(단위 표가 바뀌면 이 시험이 먼저 알린다).
    let table = pad_units::UnitTable::builtin();
    for stem in ["m", "s", "n", "pa", "kg", "mm", "w", "v", "a", "k", "j", "c", "f", "hz", "rpm", "deg", "rad", "min", "h", "l"] {
        assert!(!table.is_unit(&format!("{stem}1")), "{stem}1 이 단위 이름이다 — fresh_id_for 가 비켜 가야 한다");
    }
    let engine = Fake(vec!["mm"]);
    let mut doc = board_doc(json!([]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "mm"})).expect("id");
    assert_eq!(id, "mm1");
}

#[test]
fn journal_replays_same_ids() {
    // 영역 id 는 op 안에 그대로 들어 있어 저널 다시 재생해도 같다 — 형식은 안 바뀐다
    let engine = Fake(vec!["lmguide"]);
    let mut doc = board_doc(json!([]));
    let (edit, id) = parse_op(&doc, &json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"}), Some(&engine)).expect("해석");
    let EditOp::InsertRegion { region, .. } = &edit else { panic!("InsertRegion 이어야 한다") };
    assert_eq!(Some(region.id.clone()), id);
    apply_op(&mut doc, edit).expect("적용");
}

// ---- 결함 찾기 1회차 3·6: 새 셀렉터 id 는 문서에 쓰인 이름과 겹치지 않는다 ----

#[test]
fn new_selector_id_avoids_defined_names_and_table_columns() {
    let engine = Fake(vec!["lmguide"]);
    // 사용자가 `lmguide1` 을 식에서 정의했다 → 같은 이름의 셀렉터 영역이 생기면 duplicate_name 으로 줄이 깨진다
    let mut doc = board_doc(json!([{"id": "r1", "type": "math", "source": "lmguide1 := 5 N"}]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"})).expect("id");
    assert_eq!(id, "lmguide2", "정의한 이름 lmguide1 은 비켜 간다");
    // 표 열 이름도 정의한 이름이다
    let mut doc = board_doc(json!([{"id": "r1", "type": "table", "columns": [{"name": "lmguide1"}, {"name": "lmguide2"}], "cells": [["1", "2"]]}]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"})).expect("id");
    assert_eq!(id, "lmguide3", "표 열 이름 lmguide1·lmguide2 도 비켜 간다");
}

#[test]
fn new_selector_id_avoids_names_read_by_broken_references() {
    let engine = Fake(vec!["lmguide"]);
    // lmguide1 카드를 지운 뒤: 식이 아직 lmguide1.C 를 읽는다(끊긴 참조) → 같은 번호를 다시 쓰면 말없이 새 카드에 붙는다
    let mut doc = board_doc(json!([{"id": "r1", "type": "math", "source": "q := lmguide1.C * 2"}]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"})).expect("id");
    assert_eq!(id, "lmguide2", "끊긴 참조 lmguide1 은 다시 쓰지 않는다");
    // 문법 오류라 이름을 못 읽는 줄도 글자로 부르는 이름은 비켜 간다
    let mut doc = board_doc(json!([{"id": "r1", "type": "math", "source": "lmguide1.C +"}]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"})).expect("id");
    assert_eq!(id, "lmguide2");
    // 읽는 것이 없으면 번호 1 부터(지운 번호를 되쓸 수 있다 — 아무도 안 읽는다)
    let mut doc = board_doc(json!([{"id": "r1", "type": "math", "source": "q := 1"}]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"})).expect("id");
    assert_eq!(id, "lmguide1");
}

#[test]
fn new_selector_id_avoids_builtin_function_names() {
    // 내장 함수 이름(sin 등)과 겹치면 식 `sin(x)` 와 부딪친다 — 도구 약칭 `sin` 이라면 sin1 이어서 안 겹치지만 안전망은 번호를 올린다
    assert!(pad_core::is_builtin_function("sin"));
    let engine = Fake(vec!["sin"]);
    let mut doc = board_doc(json!([]));
    let id = run(&mut doc, &engine, json!({"op": "insert_region", "kind": "selector", "tool_id": "sin"})).expect("id");
    assert!(!pad_core::is_builtin_function(&id) && id.starts_with("sin"), "{id}");
}
