//! 프로젝트 보드 0단계 결함 찾기 1회차(자료·보안 두 세션)가 낸 재현 시험 — 고치기 전에는 실패하고 고친 뒤 통과한다. 값은 모두 지어낸 것.
use pad_core::{Document, EditOp, RawSpec, Region, RegionBody, Section, apply_op};
use pad_file::board::{self, ImportFrom};
use pad_file::opjson::parse_op;
use pad_file::{Warning, assets, from_str, to_string};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::error::Error as StdError;
use std::time::{Duration, Instant};

type TestResult = Result<(), Box<dyn StdError>>;

fn from() -> ImportFrom {
    ImportFrom { path: "옛.odpad".into(), sha256: "ab".repeat(32), at: "2026-12-20T10:00:00Z".into() }
}

fn meta(minor: u32) -> Value {
    json!({"title": "판", "format_version": {"major": 1, "minor": minor}, "units_system": "SI"})
}

fn healed(warnings: &[Warning]) -> Vec<String> {
    warnings.iter().filter_map(|w| if let Warning::BoardHealed { what } = w { Some(what.clone()) } else { None }).collect()
}

fn tmp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("board-r1-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("임시 폴더");
    dir
}

fn plain_doc() -> Document {
    let text = json!({"id": "old", "meta": meta(7), "sections": [
        {"id": "s1", "kind": "flow", "name": "하중", "regions": [{"id": "r1", "type": "math", "source": "a := 1 m"}], "children": []}]})
    .to_string();
    from_str(&text).expect("옛 문서").0
}

fn board_doc() -> Document {
    let text = json!({"id": "b", "meta": meta(10), "sections": [{"id": "board", "kind": "flow", "regions": [
        {"id": "r1", "type": "math", "source": "a := 1"}, {"id": "r2", "type": "math", "source": "b := 2"}], "children": []}],
        "board": {"v": 1, "nodes": [{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 300, "height": 100, "regions": ["r1", "r2"]}], "edges": []}})
    .to_string();
    from_str(&text).expect("보드 문서").0
}

fn parse(doc: &Document, op: Value) -> Result<EditOp, (String, String)> {
    parse_op(doc, &op, None).map(|(edit, _)| edit).map_err(|e| (e.code.to_owned(), e.msg))
}

// ---- 자료 1회차 ------------------------------------------------------------------------------------------------------

/// 3: 구역의 모르는 키·영역 없는 구역은 풀면 사라진다 — 묶음으로 둔다.
#[test]
fn p1_flatten_keeps_section_unknown_keys_and_empty_section_names() -> TestResult {
    let text = json!({"id": "old", "meta": meta(7), "sections": [
        {"id": "s1", "kind": "flow", "name": "빈 구역 이름", "regions": [], "children": []},
        {"id": "s2", "kind": "flow", "name": "계산", "regions": [{"id": "r1", "type": "math", "source": "a := 1 m"}], "children": [], "zz_future": {"k": 1}},
        {"id": "s3", "kind": "flow", "name": "평범", "regions": [{"id": "r2", "type": "math", "source": "b := 2 m"}], "children": []}
    ]})
    .to_string();
    let (old, _) = from_str(&text)?;
    let (doc, report) = board::import(&old, &from());
    let out = to_string(&doc)?;
    assert!(out.contains("zz_future"), "구역 모르는 키가 가져오기에서 사라짐");
    assert!(out.contains("빈 구역 이름"), "영역 없는 구역 이름이 사라짐");
    assert_eq!((report.groups, report.flattened_sections), (2, 1), "둘은 묶음, 평범한 구역은 그대로 푼다: {report:?}");
    Ok(())
}

/// 7: 끝값 좌표에서도 열기가 panic 하지 않는다.
#[test]
fn p2_heal_overflow_on_huge_coordinates() -> TestResult {
    let text = json!({"id": "b", "meta": meta(10), "sections": [{"id": "board", "kind": "flow", "regions": [
        {"id": "r1", "type": "math", "source": "a := 1"}, {"id": "r2", "type": "math", "source": "b := 2"}], "children": []}],
        "board": {"v": 1, "nodes": [{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": i64::MAX, "width": 1, "height": 10, "regions": ["r1"]}], "edges": []}
    })
    .to_string();
    let r = std::panic::catch_unwind(|| from_str(&text).map(|(d, _)| d.board));
    let board = r.expect("판 파일 하나가 열기에서 panic")?;
    assert!(board.contains(r#""id":"c2""#), "카드에 안 든 r2 는 새 카드로 감싼다: {board}");
    Ok(())
}

/// 2: 보드 없는 문서에는 카드 op·board_patch 를 못 쓴다(한 가지 code) — 보드는 import·new x.odboard 로만 생긴다.
#[test]
fn p3_card_ops_are_refused_on_a_document_without_a_board() {
    let doc = plain_doc();
    for op in [json!({"op": "add_card", "kind": "memo"}), json!({"op": "remove_card", "card": "c1"}), json!({"op": "board_patch", "nodes": {"c1": {"id": "c1"}}}), json!({"op": "board_patch", "whole": {"v": 1, "nodes": [], "edges": []}})] {
        let err = parse(&doc, op.clone()).expect_err("보드 없는 문서");
        assert_eq!(err.0, "no_board", "{op}: {err:?}");
    }
    assert!(doc.board.is_empty() && doc.meta.format_version.1 == 7);
}

/// 2: 보드를 통째로 지우는 조각은 거절하고, 1.10 표지는 보드가 있을 때만 남는다.
#[test]
fn p3b_erasing_the_board_is_refused_and_1_10_needs_a_board() -> TestResult {
    let mut doc = board_doc();
    let err = parse(&doc, json!({"op": "board_patch", "whole": null})).expect_err("보드 지우기");
    assert_eq!(err.0, "bad_ops", "{err:?}");
    assert!(to_string(&doc)?.contains(r#""minor": 10"#));
    // 보드가 없는데 1.10 표지만 남은 문서는 쓸 때 내용에 맞는 판으로 내린다.
    doc.board.clear();
    let text = to_string(&doc)?;
    assert!(!text.contains(r#""minor": 10"#) && !text.contains("\"board\": {"), "{text}");
    Ok(())
}

/// 4: 이 앱이 아는 것보다 새 `board.v` 는 고치지 않고 그대로 되쓰며 카드 편집을 거절하고 경고 한 줄을 낸다.
#[test]
fn p4_newer_board_v_is_not_healed_not_edited_and_warns_once() -> TestResult {
    let raw = json!({"id": "b", "meta": meta(10), "sections": [{"id": "board", "kind": "flow", "regions": [
        {"id": "r1", "type": "math", "source": "a := 1"}, {"id": "r2", "type": "math", "source": "b := 2"}], "children": []}],
        "board": {"v": 2, "nodes": [{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 1, "height": 1, "regions": ["r1", "gone"], "future": [1, 2]}], "edges": [{"id": "e1", "fromNode": "zz", "toNode": "yy"}], "z": {"k": 1}}});
    let (doc, warnings) = from_str(&raw.to_string())?;
    assert_eq!(healed(&warnings).len(), 1, "{warnings:?}");
    assert!(healed(&warnings)[0].contains("v=2"), "{warnings:?}");
    let back: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(back["board"], raw["board"], "새 판 보드는 원문 그대로");
    for op in [json!({"op": "add_card", "kind": "memo"}), json!({"op": "remove_card", "card": "c1"}), json!({"op": "board_patch", "nodes": {"c1": null}})] {
        assert_eq!(parse(&doc, op.clone()).expect_err("새 판 보드").0, "newer_board", "{op}");
    }
    Ok(())
}

/// 5(자료 시험 겸): 같은 구역을 가리키는 둘째 이후 묶음 틀은 열 때 뺀다.
#[test]
fn p4b_heal_drops_second_group_frames_of_the_same_section() -> TestResult {
    let raw = json!({"id": "b", "meta": meta(10), "sections": [{"id": "board", "kind": "flow", "regions": [], "children": [
        {"id": "s", "kind": "flow", "name": "하나", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []}]}],
        "board": {"v": 1, "nodes": [
            {"id": "g1", "type": "group", "kind": "group", "section": "s", "label": "하나", "x": 0, "y": 0, "width": 10, "height": 10},
            {"id": "g2", "type": "group", "kind": "group", "section": "s", "label": "하나", "x": 0, "y": 20, "width": 10, "height": 10},
            {"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 1, "height": 1, "regions": ["r1"]}], "edges": []}});
    let (doc, warnings) = from_str(&raw.to_string())?;
    assert_eq!(healed(&warnings).len(), 1, "{warnings:?}");
    assert!(doc.board.contains(r#""id":"g1""#) && !doc.board.contains(r#""id":"g2""#), "{}", doc.board);
    Ok(())
}

/// 13: 옛 구역 id `board` 를 바꿀 새 이름은 옛 구역 id(`board.old` 포함)와 겹치지 않는다.
#[test]
fn p5_board_old_section_id_collision() -> TestResult {
    let text = json!({"id": "old", "meta": meta(7), "sections": [
        {"id": "board", "kind": "sequential", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []},
        {"id": "board.old", "kind": "sequential", "regions": [{"id": "r2", "type": "math", "source": "b := 2"}], "children": []}
    ]})
    .to_string();
    let (old, _) = from_str(&text)?;
    let (doc, _) = board::import(&old, &from());
    let ids: Vec<String> = doc.sections[0].children.iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len(), "구역 id 가 겹침: {ids:?}");
    assert!(ids.contains(&"board.old".to_owned()), "원래 있던 board.old 는 그대로: {ids:?}");
    let (re, _) = from_str(&to_string(&doc)?)?;
    let ordered = board::reading_order(&re);
    let mut regions = Vec::new();
    fn walk(s: &Section, out: &mut Vec<String>) {
        out.extend(s.regions.iter().map(|r| r.id.clone()));
        s.children.iter().for_each(|c| walk(c, out));
    }
    ordered.sections.iter().for_each(|s| walk(s, &mut regions));
    regions.sort();
    assert_eq!(regions, ["r1", "r2"], "읽는 순서에 영역이 빠지거나 겹치지 않는다");
    Ok(())
}

/// 1(자료): 같은 이름의 `.odpad` 와 `.odboard` 는 그림 폴더를 나누어 쓴다 — 한쪽 저장의 정리가 다른 쪽 그림을 지우지 않는다.
#[test]
fn p7_same_stem_docs_do_not_share_assets_or_gc_each_other() -> TestResult {
    let dir = tmp("p7");
    let (old_path, board_path) = (dir.join("shaft.odpad"), dir.join("shaft.odboard"));
    assert_eq!(assets::dir_of(&old_path), dir.join("shaft.assets"));
    assert_eq!(assets::dir_of(&board_path), dir.join("shaft.odboard.assets"));
    assert_eq!(assets::dir_of(&dir.join("shaft.ODBOARD")), dir.join("shaft.ODBOARD.assets"));
    let a = assets::put(&old_path, b"\x89PNG\r\n\x1a\nold-image")?;
    let b = assets::put(&board_path, b"\x89PNG\r\n\x1a\nboard-image")?;
    let img = |id: &str, asset: &str| Region { id: id.into(), body: RegionBody::Image(RawSpec { fields: vec![("asset_id".into(), format!("\"{asset}\""))] }), ..Default::default() };
    let mut old = plain_doc();
    old.sections[0].regions.push(img("i1", &a));
    assets::save(&old_path, &old, None, &BTreeSet::new())?;
    let (mut brd, _) = board::import(&old, &from());
    brd.sections[0].regions.push(img("i2", &b));
    assets::save(&board_path, &brd, Some(&old_path), &BTreeSet::new())?;
    assert!(assets::read(&board_path, &b).is_ok());
    // 판에서 옛 그림 영역을 지우고 저장해도 옛 계산서 폴더의 그림은 그대로다.
    brd.sections[0].regions.retain(|r| r.id != "i1");
    assets::save(&board_path, &brd, None, &BTreeSet::new())?;
    assert!(assets::read(&old_path, &a).is_ok(), "옛 계산서의 그림이 지워짐");
    // 옛 계산서를 다시 저장해도 판의 그림은 그대로다.
    assets::save(&old_path, &old, None, &BTreeSet::new())?;
    assert!(assets::read(&board_path, &b).is_ok(), "판의 그림이 지워짐");
    Ok(())
}

// ---- 보안 1회차 ------------------------------------------------------------------------------------------------------

fn img_doc(ids: &[&str]) -> Document {
    Document {
        id: "d".into(),
        sections: vec![Section {
            id: "s".into(),
            regions: ids
                .iter()
                .enumerate()
                .map(|(i, id)| Region { id: format!("i{i}"), body: RegionBody::Image(RawSpec { fields: vec![("asset_id".into(), json!(id).to_string()), ("alt".into(), "\"x\"".into())] }), ..Default::default() })
                .collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// 1(보안): 판을 저장해도 같은 이름 옛 계산서의 그림이 지워지지 않는다.
#[test]
fn p1_shared_assets_dir_board_save_does_not_delete_odpad_images() -> TestResult {
    let d = tmp("sec1");
    let (a, b) = (d.join("x.odpad"), d.join("x.odboard"));
    let (id1, id2) = (assets::put(&a, b"image-one")?, assets::put(&a, b"image-two")?);
    assets::save(&a, &img_doc(&[&id1, &id2]), None, &BTreeSet::new())?;
    let mut doc_b = img_doc(&[&id1]);
    doc_b.board = r#"{"v":1,"nodes":[],"edges":[]}"#.into();
    assets::save(&b, &doc_b, Some(&a), &BTreeSet::new())?;
    assert!(assets::read(&a, &id2).is_ok(), "그림 2 가 지워짐");
    assert!(assets::read(&b, &id1).is_ok(), "판 폴더로 옮긴 그림 1 이 없음");
    assert!(assets::read(&a, &id1).is_ok(), "옛 폴더는 그대로");
    Ok(())
}

/// 5: 배포용(보호) 사본에는 보드가 실리지 않고 판 번호도 보드 없는 판이다.
#[test]
fn p2_protected_copy_drops_the_board() -> TestResult {
    use pad_core::{Engine, Evaluation, Value as PV};
    let raw = json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": 10}, "units_system": "SI", "page": {"size": "A4", "orientation": "portrait"}},
        "sections": [{"id": "board", "kind": "flow", "area": {"protected": true}, "regions": [{"id": "l1", "type": "math", "calc_on": true, "source": "sq_leak := 1234.5 m * 2"}], "children": []}],
        "board": {"v": 1, "nodes": [{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 300, "height": 100, "regions": ["l1"], "title": "TITLE_sq_leak := 1234.5 m * 2", "view": {"src": "VIEW_sq_leak"}}], "edges": [], "note": "TOPKEY_sq_leak"}
    });
    let (doc, _) = from_str(&raw.to_string())?;
    let units = pad_units::UnitTable::builtin();
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units);
    let shown = |_: &str, e: &Evaluation| match &e.value {
        PV::Error { msg, .. } => json!({"error": msg}),
        v => json!({"text": format!("{v:?}")}),
    };
    let text = to_string(&pad_file::seal(&engine, &shown, &units)?)?;
    for leak in ["TITLE_sq_leak", "VIEW_sq_leak", "TOPKEY_sq_leak", "\"board\": {"] {
        assert!(!text.contains(leak), "{leak} 가 배포용 사본에 남음");
    }
    assert!(!text.contains(r#""minor": 10"#), "판 번호가 보드 없는 판이어야 한다: {text}");
    Ok(())
}

/// 구역 `depth` 겹 × 겹마다 묶음 틀 `k` 개 문서.
fn chain_doc(depth: usize, k: usize, dup: bool) -> Value {
    let name = |d: usize| if dup { "s".to_owned() } else { format!("s{d}") };
    let mut sec = json!({"id": name(depth), "kind": "flow", "regions": [], "children": []});
    for d in (1..depth).rev() {
        sec = json!({"id": name(d), "kind": "flow", "regions": [], "children": [sec]});
    }
    let mut nodes = Vec::new();
    for d in 1..=depth {
        for j in 0..k {
            nodes.push(json!({"id": format!("g{d}_{j}"), "type": "group", "kind": "group", "section": name(d), "label": "구역", "x": 0, "y": d * 10 + j, "width": 10, "height": 10}));
        }
    }
    json!({"id": "d", "meta": meta(10), "sections": [sec], "board": {"v": 1, "nodes": nodes, "edges": []}})
}

fn count(s: &[Section]) -> usize {
    s.iter().map(|x| 1 + count(&x.children)).sum()
}

/// 6: 같은 구역을 가리키는 묶음 틀이 많아도 읽는 순서 계산은 틀 수에 비례한다(깊이 20 × 3개가 1초 안).
#[test]
fn p3_reading_order_is_not_exponential() -> TestResult {
    let raw = chain_doc(20, 3, false);
    let (mut doc, w) = from_str(&raw.to_string())?;
    assert_eq!(healed(&w).len(), 1, "구역마다 틀 3개 중 둘은 열 때 뺀다(20 × 2): {w:?}");
    assert_eq!(doc.board.matches(r#""type":"group""#).count(), 20);
    // 열 때 고침을 거치지 않은 보드(예: 편집으로 막 생긴 것)도 견뎌야 한다.
    doc.board = raw["board"].to_string();
    let t = Instant::now();
    let ordered = board::reading_order(&doc);
    assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
    assert_eq!(count(&ordered.sections), 20, "구역은 한 번씩만 낸다");
    Ok(())
}

/// 6: 같은 id 구역이 중첩돼 있어도 무한 재귀하지 않는다.
#[test]
fn p3b_reading_order_survives_nested_sections_with_the_same_id() -> TestResult {
    let mut raw = chain_doc(2, 1, true);
    raw["sections"][0]["children"][0]["regions"] = json!([{"id": "r1", "type": "math", "source": "a := 1"}]);
    let (mut doc, _) = from_str(&raw.to_string())?;
    for board_text in [doc.board.clone(), raw["board"].to_string()] {
        doc.board = board_text;
        let ordered = board::reading_order(&doc);
        let mut ids = Vec::new();
        fn walk(s: &[Section], out: &mut Vec<String>) {
            for s in s {
                out.extend(s.regions.iter().map(|r| r.id.clone()));
                walk(&s.children, out);
            }
        }
        walk(&ordered.sections, &mut ids);
        assert_eq!(ids, ["r1"], "영역은 빠지지도 겹치지도 않는다");
    }
    Ok(())
}

/// 7: 정수 끝값 좌표에서 열기·고침이 panic 하지 않는다.
#[test]
fn p4_heal_overflow() -> TestResult {
    let raw = json!({"id": "d", "meta": meta(10),
        "sections": [{"id": "board", "kind": "flow", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []}],
        "board": {"v": 1, "nodes": [{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": i64::MAX, "width": 1, "height": 5, "regions": []}], "edges": []}});
    let r = std::panic::catch_unwind(|| from_str(&raw.to_string()).map(|(d, _)| d.board));
    let board = r.expect("panic")?;
    assert!(board.contains(r#""id":"c2""#), "{board}");
    Ok(())
}

/// 7: 카드 번호가 끝값이어도 새 카드 id 가 있는 id(`c0` 포함)와 겹치지 않는다.
#[test]
fn p4b_next_number_does_not_wrap_onto_existing_ids() -> TestResult {
    let raw = json!({"id": "d", "meta": meta(10),
        "sections": [{"id": "board", "kind": "flow", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []}],
        "board": {"v": 1, "nodes": [
            {"id": "c18446744073709551615", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 1, "height": 5, "regions": []},
            {"id": "c0", "type": "card", "kind": "memo", "x": 0, "y": 0, "width": 1, "height": 5, "regions": []}], "edges": []}});
    let (doc, _) = from_str(&raw.to_string())?;
    let board: Value = serde_json::from_str(&doc.board)?;
    let ids: Vec<&str> = board["nodes"].as_array().map(|n| n.iter().filter_map(|c| c["id"].as_str()).collect()).unwrap_or_default();
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 3, "id 가 겹침: {ids:?}");
    // add_card 도 같다.
    let mut doc = doc;
    let (edit, id) = parse_op(&doc, &json!({"op": "add_card", "kind": "memo", "y": i64::MAX}), None).map_err(|e| e.msg)?;
    apply_op(&mut doc, edit).map_err(|e| e.to_string())?;
    let id = id.ok_or("카드 id 가 없다")?;
    assert!(!ids.contains(&id.as_str()), "{id}");
    Ok(())
}

/// 8: 깊이가 한계를 넘는 조각은 편집할 때 거절한다(받아 저장하면 파일이 다시 안 읽히는 문제).
#[test]
fn p5_deep_patch_is_refused_at_edit_time_and_the_file_stays_readable() -> TestResult {
    let nested = |k: usize| {
        let mut inner = json!(1);
        for _ in 0..k {
            inner = json!({"a": inner});
        }
        json!({"nodes": {"c1": {"id": "c1", "type": "card", "kind": "memo", "x": 0, "y": 0, "width": 1, "height": 1, "regions": [], "deep": inner}}}).to_string()
    };
    let mut doc = plain_with_empty_board();
    let before = doc.board.clone();
    let res = apply_op(&mut doc, EditOp::SetBoard { patch: nested(124) });
    assert!(res.is_err(), "깊이 124 조각을 받음");
    assert_eq!(doc.board, before, "거절하면 보드는 그대로");
    apply_op(&mut doc, EditOp::SetBoard { patch: nested(40) }).map_err(|e| e.to_string())?;
    let (back, _) = from_str(&to_string(&doc)?)?;
    assert_eq!(back.board, doc.board, "받아들인 보드는 파일로 쓰고 다시 읽힌다");
    Ok(())
}

fn plain_with_empty_board() -> Document {
    let mut doc = board_doc();
    doc.board = pad_core::board::EMPTY_BOARD.into();
    doc.sections[0].regions.clear();
    doc
}

// ---- 낮음 ------------------------------------------------------------------------------------------------------------

/// 9: `regions` 줄은 `type:"card"` 만 가진다 — 묶음 틀이 우연히 지닌 `regions` 키는 영역을 가져가지 않는다.
#[test]
fn heal_counts_regions_only_for_cards() -> TestResult {
    let raw = json!({"id": "b", "meta": meta(10), "sections": [{"id": "board", "kind": "flow", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []}],
        "board": {"v": 1, "nodes": [{"id": "g1", "type": "group", "kind": "group", "section": "board", "label": "x", "x": 0, "y": 0, "width": 1, "height": 1, "regions": ["r1"]}], "edges": []}});
    let (doc, w) = from_str(&raw.to_string())?;
    assert!(healed(&w).iter().any(|s| s.contains("카드에 안 든 영역 1개")), "{w:?}");
    assert!(doc.board.contains(r#""regions":["r1"]"#) && doc.board.contains(r#""id":"c1""#), "{}", doc.board);
    Ok(())
}

/// 14: 영역 하나를 지우면 그 영역을 든 카드 줄도 같은 묶음에서 빠지고 되돌리기 한 번에 둘 다 돌아온다.
#[test]
fn deleting_a_region_cleans_the_card_reference_in_one_undo() -> TestResult {
    let doc = board_doc();
    let before = (to_string(&doc)?, doc.board.clone());
    let edit = parse(&doc, json!({"op": "delete_region", "region": "r1"})).map_err(|e| e.1)?;
    let units = pad_units::UnitTable::builtin();
    let mut engine = pad_core::Engine::new(doc.clone());
    engine.recompute_all(&(), &units);
    engine.apply(edit, &(), &units).map_err(|e| e.to_string())?;
    let after = engine.document().clone();
    assert!(!after.board.contains("\"r1\"") && after.board.contains("\"r2\""), "{}", after.board);
    assert!(board::check(&after).is_empty(), "열 때 고칠 것이 없어야 한다: {:?}", board::check(&after));
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(engine.document().board, before.1, "되돌리기 한 번에 보드도 돌아온다");
    assert_eq!(to_string(engine.document())?, before.0);
    Ok(())
}

/// 16: 도면 카드는 새로 만들 수 없다(옛 파일의 도면 카드는 그대로 읽힌다).
#[test]
fn drawing_cards_cannot_be_created_but_old_ones_still_read() -> TestResult {
    let doc = board_doc();
    let err = parse(&doc, json!({"op": "add_card", "kind": "drawing", "regions": []})).expect_err("drawing");
    assert_eq!(err.0, "bad_ops", "{err:?}");
    let raw = json!({"id": "b", "meta": meta(10), "sections": [{"id": "board", "kind": "flow", "regions": [], "children": []}],
        "board": {"v": 1, "nodes": [{"id": "c1", "type": "card", "kind": "drawing", "x": 0, "y": 0, "width": 1, "height": 1, "regions": []}], "edges": []}});
    let (old, w) = from_str(&raw.to_string())?;
    assert!(healed(&w).is_empty(), "{w:?}");
    assert!(old.board.contains("drawing"));
    Ok(())
}

/// 18: 카드에 안 든 영역은 구역마다 따로 카드로 감싼다(두 구역의 수식이 한 계산 카드에 섞이지 않는다).
#[test]
fn heal_wraps_orphans_one_card_per_section() -> TestResult {
    let raw = json!({"id": "b", "meta": meta(10), "sections": [
        {"id": "s1", "kind": "flow", "regions": [{"id": "r1", "type": "math", "source": "a := 1"}], "children": []},
        {"id": "s2", "kind": "flow", "regions": [{"id": "r2", "type": "math", "source": "b := 2"}], "children": []}],
        "board": {"v": 1, "nodes": [], "edges": []}});
    let (doc, _) = from_str(&raw.to_string())?;
    let board: Value = serde_json::from_str(&doc.board)?;
    let lists: Vec<Value> = board["nodes"].as_array().map(|n| n.iter().map(|c| c["regions"].clone()).collect()).unwrap_or_default();
    assert_eq!(lists, [json!(["r1"]), json!(["r2"])], "{}", doc.board);
    Ok(())
}

/// 19: 묶음 틀의 `label` 은 구역 이름이다(이름이 없으면 구역 종류).
#[test]
fn group_label_is_the_section_name() -> TestResult {
    let text = json!({"id": "old", "meta": meta(7), "sections": [
        {"id": "s1", "kind": "sequential", "name": "하중 계산", "regions": [{"id": "r1", "type": "math", "source": "a := 1 m"}], "children": []},
        {"id": "s2", "kind": "sequential", "regions": [{"id": "r2", "type": "math", "source": "b := 2 m"}], "children": []}]})
    .to_string();
    let (old, _) = from_str(&text)?;
    let (doc, report) = board::import(&old, &from());
    assert_eq!(report.groups, 2);
    let board: Value = serde_json::from_str(&doc.board)?;
    let labels: Vec<&str> = board["nodes"].as_array().into_iter().flatten().filter(|n| n["type"] == "group").filter_map(|n| n["label"].as_str()).collect();
    assert_eq!(labels, ["하중 계산", "단계"], "{}", doc.board);
    Ok(())
}
