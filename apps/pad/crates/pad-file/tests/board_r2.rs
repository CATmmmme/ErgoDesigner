//! 프로젝트 보드 0단계 결함 찾기 2회차(자료·보안 두 세션)가 낸 재현 시험 — 고치기 전에는 실패하고 고친 뒤 통과한다. 값은 모두 지어낸 것.
use pad_core::{Document, RawSpec, Region, RegionBody, Section, apply_op};
use pad_file::opjson::parse_op;
use pad_file::{assets, from_str};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn raw_board(nodes: Value, extra: Value) -> String {
    let mut board = json!({"v": 1, "nodes": nodes, "edges": []});
    if let (Some(b), Some(e)) = (board.as_object_mut(), extra.as_object()) {
        b.extend(e.clone());
    }
    json!({"id": "b", "meta": {"title": "t", "format_version": {"major": 1, "minor": 10}, "units_system": "SI"},
        "sections": [{"id": "board", "kind": "flow", "regions": [
            {"id": "r1", "type": "math", "source": "a := 1"}, {"id": "r2", "type": "math", "source": "b := 2"}], "children": []}],
        "board": board})
    .to_string()
}

fn nodes_of(doc: &Document) -> Vec<Value> {
    let board: Value = serde_json::from_str(&doc.board).expect("보드 JSON");
    board["nodes"].as_array().cloned().unwrap_or_default()
}

fn deep(k: usize) -> Value {
    (0..k).fold(json!(1), |v, _| json!({"a": v}))
}

/// 1. type 없이 regions 만 든 카드는 카드다 — 열 때 type 을 채우고 영역을 새 카드로 겹쳐 넣지 않는다.
#[test]
fn untyped_card_is_a_card_for_heal_and_reading_order() {
    let node = json!({"id": "c1", "kind": "calc", "x": 0, "y": 0, "width": 300, "height": 100, "regions": ["r1", "r2"]});
    let (doc, _) = from_str(&raw_board(json!([node]), json!({}))).expect("열기");
    let nodes = nodes_of(&doc);
    assert_eq!(nodes.len(), 1, "새 카드가 겹쳐 들어가면 안 된다: {nodes:?}");
    assert_eq!(nodes[0]["type"], "card");
    let holders = nodes.iter().filter(|n| n["regions"].as_array().is_some_and(|l| l.iter().any(|x| x == "r1"))).count();
    assert_eq!(holders, 1);
    // 읽는 순서도 같은 판단을 쓴다(고치기 전 보드 원문에서도).
    let raw = Document { board: json!({"v": 1, "nodes": [node], "edges": []}).to_string(), ..doc.clone() };
    let ordered = pad_file::board::reading_order(&raw);
    assert_eq!(ordered.sections.iter().map(|s| s.regions.len()).sum::<usize>(), 2);
    // 묶음 틀 등 다른 type 은 카드로 세지 않는다.
    assert!(!pad_file::board::is_card(&json!({"id": "g1", "type": "group", "regions": ["r1"]})));
    assert!(pad_file::board::is_card(&json!({"id": "c9", "regions": []})));
    assert!(!pad_file::board::is_card(&json!({"id": "c9"})));
}

#[test]
fn board_patch_fills_the_card_type() {
    let (mut doc, _) = from_str(&raw_board(json!([{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 300, "height": 100, "regions": ["r1", "r2"]}]), json!({}))).expect("열기");
    let op = json!({"op": "board_patch", "nodes": {"c1": {"id": "c1", "kind": "calc", "x": 500, "y": 0, "width": 300, "height": 100, "regions": ["r1", "r2"]}}});
    let (edit, _) = parse_op(&doc, &op, None).map_err(|e| e.msg).expect("해석");
    apply_op(&mut doc, edit).expect("적용");
    let nodes = nodes_of(&doc);
    assert_eq!(nodes[0]["type"], "card", "{nodes:?}");
    assert_eq!(nodes[0]["x"], 500);
}

/// 3. 파일에서 온 이상한 보드(깊은 카드·객체인 imported)가 다른 카드 편집·영역 삭제를 막지 않는다.
#[test]
fn odd_board_from_a_file_does_not_block_other_edits() {
    for odd in [json!({"imported": {"from": "x"}}), json!({})] {
        let mut card2 = json!({"id": "c2", "type": "card", "kind": "calc", "x": 0, "y": 200, "width": 300, "height": 100, "regions": ["r2"]});
        if odd.as_object().is_some_and(|o| o.is_empty()) {
            card2["view"] = deep(100);
        }
        let nodes = json!([{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 300, "height": 100, "regions": ["r1"]}, card2]);
        let (mut doc, _) = from_str(&raw_board(nodes, odd)).expect("열기");
        let (edit, _) = parse_op(&doc, &json!({"op": "delete_region", "region": "r1"}), None).map_err(|e| e.msg).expect("해석");
        apply_op(&mut doc, edit).expect("깊은 카드가 있어도 영역 삭제는 된다");
        let ids: Vec<String> = nodes_of(&doc).iter().filter_map(|n| n["regions"].as_array()).flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        assert_eq!(ids, ["r2"], "카드 줄에서도 빠진다");
    }
    // 들어오는 조각이 깊으면 여전히 막힌다.
    let (doc, _) = from_str(&raw_board(json!([]), json!({}))).expect("열기");
    let op = json!({"op": "board_patch", "nodes": {"c9": {"id": "c9", "type": "card", "regions": [], "view": deep(70)}}});
    let (edit, _) = parse_op(&doc, &op, None).map_err(|e| e.msg).expect("해석");
    assert!(apply_op(&mut doc.clone(), edit).is_err());
}

fn img_doc() -> Document {
    Document {
        id: "d".into(),
        sections: vec![Section { id: "s".into(), regions: vec![Region { id: "i0".into(), body: RegionBody::Image(RawSpec { fields: vec![("asset_id".into(), json!("x").to_string())] }), ..Default::default() }], ..Default::default() }],
        ..Default::default()
    }
}

/// 6. 판 내보내기의 그림 폴더 — 판 곁이면 판 자신의 그림 폴더를 가리키고 같은 이름 계산서의 폴더를 건드리지 않는다.
#[test]
fn copy_assets_for_a_board_never_touches_the_pad_folder() {
    let dir = std::env::temp_dir().join(format!("board-r2-copy-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("다른")).expect("폴더");
    let (b, pad) = (dir.join("x.odboard"), dir.join("x.odpad"));
    let id = assets::put(&b, b"board-image").expect("판 그림");
    let mut db = img_doc();
    db.sections[0].regions[0].body = RegionBody::Image(RawSpec { fields: vec![("asset_id".into(), json!(id).to_string())] });
    db.board = r#"{"v":1,"nodes":[],"edges":[]}"#.into();
    assets::save(&b, &db, None, &BTreeSet::new()).expect("판 저장");
    // 같은 폴더로 내보내기: 복사 없음, 같은 이름 계산서 폴더(x.assets)가 생기지 않는다.
    assert_eq!(assets::copy_assets(&b, &dir.join("x.md"), &db), 0);
    assert!(!assets::dir_of(&pad).exists(), "x.assets 가 생기면 계산서 폴더와 섞인다");
    // 다른 폴더로: 판 이름의 그림 폴더로 옮긴다.
    assert_eq!(assets::copy_assets(&b, &dir.join("다른/o.md"), &db), 0);
    assert!(dir.join("다른/x.odboard.assets").join(&id).exists());
    assert!(!dir.join("다른/x.assets").exists());
}

/// 7. 배포용 사본은 `.odboard` 이름으로 저장하지 않는다.
#[test]
fn protected_copy_refuses_the_odboard_name() {
    let (doc, _) = from_str(&raw_board(json!([]), json!({}))).expect("열기");
    let engine = pad_core::Engine::new(doc);
    let units = pad_units::UnitTable::builtin();
    let dir = std::env::temp_dir().join(format!("board-r2-protect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("폴더");
    for name in ["사본.odboard", "사본.ODBOARD"] {
        let err = pad_file::export_protected(&engine, &|_, _| json!({"text": "1"}), &units, None, &dir.join(name), &|| Ok(())).expect_err("거절");
        assert!(err.to_string().contains(".odboard"), "{err}");
        assert!(!dir.join(name).exists());
    }
}
