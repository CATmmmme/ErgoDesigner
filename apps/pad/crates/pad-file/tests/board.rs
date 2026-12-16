//! 프로젝트 보드(파일 판 1.10, 보드 설계서 2·5·6): 왕복 바이트·모르는 키 보존·불변식 고침·op 역연산·저널 복구·가져오기·읽는 순서.
use pad_core::{Document, EditOp, RegionBody, apply_op};
use pad_file::board::{self, ImportFrom};
use pad_file::opjson::parse_op;
use pad_file::{Journal, Warning, from_str, to_string};
use serde_json::{Value, json};
use std::error::Error as StdError;
use std::fs;

type TestResult = Result<(), Box<dyn StdError>>;

fn meta(minor: u32) -> Value {
    json!({"title": "판", "format_version": {"major": 1, "minor": minor}, "units_system": "SI"})
}

fn region(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "source": source})
}

fn card(id: &str, kind: &str, x: i64, y: i64, regions: &[&str]) -> Value {
    json!({"id": id, "type": "card", "kind": kind, "x": x, "y": y, "width": 300, "height": 150, "regions": regions})
}

/// 보드 문서(영역 r1~r3, 카드 둘) JSON.
fn board_doc(minor: u32) -> Value {
    json!({
        "id": "b-1", "meta": meta(minor),
        "sections": [{"id": "board", "kind": "flow", "regions": [region("r1", "a := 2 m"), region("r2", "b := a * 3"), region("r3", "c := b + 1 m")], "children": []}],
        "board": {"v": 1, "nodes": [card("c1", "calc", 40, 40, &["r1", "r2"]), card("c2", "calc", 400, 40, &["r3"])], "edges": [{"id": "e1", "fromNode": "c1", "toNode": "c2", "kind": "note"}]}
    })
}

fn open(v: &Value) -> Result<(Document, Vec<Warning>), Box<dyn StdError>> {
    Ok(from_str(&v.to_string())?)
}

fn healed(warnings: &[Warning]) -> Vec<String> {
    warnings.iter().filter_map(|w| if let Warning::BoardHealed { what } = w { Some(what.clone()) } else { None }).collect()
}

#[test]
fn golden_board_file_round_trips_byte_identical_and_keeps_unknown_keys() -> TestResult {
    let mut raw = board_doc(10);
    raw["future_root_key"] = json!({"keep": [1, 2, {"z": 1, "a": 2}]});
    raw["board"]["zz_unknown"] = json!({"order": ["b", "a"], "n": 1.50});
    raw["board"]["nodes"][0]["x_extra"] = json!({"k": [3, 2, 1]});
    // 숫자 글자(1.50)는 값으로 바꾸지 않고 읽은 그대로 되쓴다 — json! 은 1.5 로 줄이므로 글에서 되돌려 넣는다.
    let source = raw.to_string().replace("\"n\":1.5", "\"n\":1.50");
    assert!(source.contains("1.50"));
    let (doc, warnings) = from_str(&source)?;
    assert!(healed(&warnings).is_empty(), "{warnings:?}");
    let text = to_string(&doc)?;
    let (again, w2) = from_str(&text)?;
    assert_eq!(to_string(&again)?, text, "두 번째 왕복도 바이트가 같다");
    assert_eq!(again, doc);
    assert!(w2.iter().all(|w| matches!(w, Warning::UnknownKeys { .. })), "{w2:?}");
    for kept in [r#""future_root_key""#, r#""zz_unknown""#, r#""x_extra""#, "1.50"] {
        assert!(text.contains(kept), "{kept} 는 그대로 남아야 한다\n{text}");
    }
    assert!(text.contains(r#""minor": 10"#), "보드가 든 문서는 1.10 으로 쓴다");
    Ok(())
}

#[test]
fn documents_without_a_board_keep_their_old_version_and_bytes() -> TestResult {
    let raw = json!({"id": "d", "meta": meta(7), "sections": [{"id": "s1", "kind": "flow", "regions": [region("r1", "a := 1")], "children": []}]});
    let (doc, _) = open(&raw)?;
    let text = to_string(&doc)?;
    assert!(text.contains(r#""minor": 7"#) && !text.contains("board"), "{text}");
    assert_eq!(to_string(&from_str(&text)?.0)?, text);
    Ok(())
}

#[test]
fn a_newer_minor_still_opens_with_the_board_preserved() -> TestResult {
    let (doc, warnings) = open(&board_doc(11))?;
    assert!(warnings.iter().any(|w| matches!(w, Warning::NewerMinor { .. })), "{warnings:?}");
    assert!(doc.board.contains("c1"));
    assert!(to_string(&doc)?.contains(r#""minor": 11"#), "더 큰 부 판은 그 판을 유지한다");
    Ok(())
}

#[test]
fn board_that_is_not_an_object_is_kept_as_an_unknown_key() -> TestResult {
    let mut raw = board_doc(10);
    raw["board"] = json!([1, 2]);
    let (doc, warnings) = open(&raw)?;
    assert!(doc.board.is_empty());
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { keys, .. } if keys.iter().any(|k| k == "board"))), "{warnings:?}");
    assert!(to_string(&doc)?.contains("[\n"), "원문 보존");
    Ok(())
}

// ---- 열 때 고침 -----------------------------------------------------------------------------------------------

#[test]
fn heal_fixes_missing_regions_duplicates_orphans_and_dangling_edges() -> TestResult {
    let mut raw = board_doc(10);
    // c1 이 없는 영역 r9 을 가리키고, r3 도 가진다(c2 와 겹침), c2 는 r3 을 잃는다 → r2 는 카드에 안 든다. 선은 없는 카드를 가리킨다. id 겹친 카드·id 없는 항목.
    raw["board"]["nodes"][0]["regions"] = json!(["r1", "r9", "r3"]);
    raw["board"]["nodes"][1]["regions"] = json!(["r3"]);
    raw["board"]["nodes"].as_array_mut().ok_or("nodes")?.push(card("c1", "memo", 0, 0, &[]));
    raw["board"]["nodes"].as_array_mut().ok_or("nodes")?.push(json!({"type": "card"}));
    raw["board"]["edges"].as_array_mut().ok_or("edges")?.push(json!({"id": "e2", "fromNode": "c1", "toNode": "nope"}));
    let (doc, warnings) = open(&raw)?;
    let said = healed(&warnings);
    assert_eq!(said.len(), 5, "{said:?}");
    let board: Value = serde_json::from_str(&doc.board)?;
    let nodes = board["nodes"].as_array().ok_or("nodes")?;
    let ids: Vec<&str> = nodes.iter().filter_map(|n| n["id"].as_str()).collect();
    assert_eq!(ids, ["c1", "c2", "c3"], "겹친 id·id 없는 항목은 빠지고 영역 r2 를 감싼 카드가 더해진다");
    assert_eq!(nodes[0]["regions"], json!(["r1", "r3"]), "없는 영역은 빠지고 r3 은 첫 카드에만 남는다");
    assert_eq!(nodes[1]["regions"], json!([]));
    assert_eq!(nodes[2]["regions"], json!(["r2"]), "카드에 안 든 영역은 카드로 감싼다");
    assert_eq!(nodes[2]["kind"], "calc");
    assert_eq!(board["edges"].as_array().map(Vec::len), Some(1), "끝이 없는 선은 지운다");
    // 고친 문서는 다시 열어도 고칠 것이 없다.
    assert!(board::check(&doc).is_empty());
    assert!(healed(&from_str(&to_string(&doc)?)?.1).is_empty());
    Ok(())
}

#[test]
fn heal_is_silent_on_a_valid_board() -> TestResult {
    let (doc, warnings) = open(&board_doc(10))?;
    assert!(healed(&warnings).is_empty());
    assert!(board::check(&doc).is_empty());
    Ok(())
}

// ---- op 역연산·opjson ------------------------------------------------------------------------------------------

fn apply_json(doc: &mut Document, op: Value) -> Result<EditOp, Box<dyn StdError>> {
    let (edit, _) = parse_op(doc, &op, None).map_err(|e| e.msg)?;
    Ok(apply_op(doc, edit)?)
}

#[test]
fn add_card_inserts_regions_and_card_in_one_undo_and_remove_card_restores() -> TestResult {
    let (mut doc, _) = open(&board_doc(10))?;
    let start = doc.clone();
    let (edit, id) = parse_op(&doc, &json!({"op": "add_card", "kind": "calc", "title": "새", "regions": [{"kind": "math", "source": "d := 4 m"}, {"kind": "math", "source": "e := d"}]}), None).map_err(|e| e.msg)?;
    assert_eq!(id.as_deref(), Some("c3"), "카드 id 는 가장 큰 번호 + 1");
    let inverse = apply_op(&mut doc, edit)?;
    let board: Value = serde_json::from_str(&doc.board)?;
    let added = board["nodes"].as_array().and_then(|n| n.last()).ok_or("카드")?;
    assert_eq!((added["id"].as_str(), added["kind"].as_str(), added["title"].as_str()), (Some("c3"), Some("calc"), Some("새")));
    assert_eq!(added["regions"], json!(["r4", "r5"]), "영역 id 는 r<번호> 로 차례로");
    assert_eq!((added["x"].clone(), added["y"].clone()), (json!(40), json!(206)), "자리를 안 주면 맨 아래 카드(y 40+150) 밑 16");
    assert!(board::check(&doc).is_empty(), "새 카드는 불변식을 지킨다");
    let region_ids: Vec<&str> = doc.sections[0].regions.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(region_ids, ["r1", "r2", "r3", "r4", "r5"]);
    // 한 번에 되돌아온다.
    apply_op(&mut doc, inverse)?;
    assert_eq!(doc, start);
    assert_eq!(to_string(&doc)?, to_string(&start)?);

    // remove_card: 카드·영역·닿은 선을 한 번에 지우고 한 번에 되살린다.
    let removed = apply_json(&mut doc, json!({"op": "remove_card", "card": "c1"}))?;
    assert!(!doc.board.contains(r#""c1""#) && !doc.board.contains("e1"), "{}", doc.board);
    let left: Vec<&str> = doc.sections[0].regions.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(left, ["r3"]);
    apply_op(&mut doc, removed)?;
    assert_eq!(doc, start);
    assert_eq!(to_string(&doc)?, to_string(&start)?, "되돌린 파일이 바이트까지 같다");
    Ok(())
}

/// 결함 찾기 1회차 4: 판에서 영역을 넣는 길은 카드와 한 묶음 — `insert_region` 에 `card` 를 주면 그 카드 줄에 붙고, 되돌리기 한 번에 둘 다 돌아온다.
#[test]
fn insert_region_with_card_attaches_to_that_card_in_one_undo() -> TestResult {
    let (mut doc, _) = open(&board_doc(10))?;
    let start = doc.clone();
    let (edit, id) = parse_op(&doc, &json!({"op": "insert_region", "after": "r1", "card": "c1"}), None).map_err(|e| e.msg)?;
    assert_eq!(id.as_deref(), Some("r4"));
    let inverse = apply_op(&mut doc, edit)?;
    let board: Value = serde_json::from_str(&doc.board)?;
    assert_eq!(board["nodes"][0]["regions"], json!(["r1", "r4", "r2"]), "after 뒤에 붙는다");
    assert!(board::check(&doc).is_empty(), "카드 밖 영역이 생기지 않는다");
    apply_op(&mut doc, inverse)?;
    assert_eq!(to_string(&doc)?, to_string(&start)?, "한 번에 바이트까지 돌아온다");
    // after 가 그 카드에 없으면 카드 끝
    let (edit, _) = parse_op(&doc, &json!({"op": "insert_region", "after": "r3", "card": "c1"}), None).map_err(|e| e.msg)?;
    apply_op(&mut doc, edit)?;
    let board: Value = serde_json::from_str(&doc.board)?;
    assert_eq!(board["nodes"][0]["regions"], json!(["r1", "r2", "r4"]));
    // 없는 카드는 거절
    let err = parse_op(&start, &json!({"op": "insert_region", "after": "r1", "card": "nope"}), None).err().ok_or("없는 카드를 받음")?;
    assert_eq!(err.code, "card_not_found");
    Ok(())
}

#[test]
fn card_op_errors_leave_the_document_alone() -> TestResult {
    let (doc, _) = open(&board_doc(10))?;
    for (op, code) in [
        (json!({"op": "remove_card", "card": "nope"}), "card_not_found"),
        (json!({"op": "add_card", "kind": "zzz"}), "bad_ops"),
        (json!({"op": "add_card", "kind": "handbook"}), "bad_ops"),
        (json!({"op": "add_card", "kind": "calc", "x": "a"}), "bad_ops"),
        (json!({"op": "board_patch"}), "bad_ops"),
    ] {
        let err = parse_op(&doc, &op, None).err().ok_or_else(|| format!("{op} 는 거절"))?;
        assert_eq!(err.code, code, "{op}: {}", err.msg);
    }
    let batch = parse_op(&doc, &json!({"op": "batch", "ops": [{"op": "add_card", "kind": "calc"}]}), None);
    assert!(batch.is_err(), "묶음 안 add_card 는 새 id 를 정하므로 거절");
    Ok(())
}

#[test]
fn board_patch_op_moves_a_card_and_inverse_is_exact() -> TestResult {
    let (mut doc, _) = open(&board_doc(10))?;
    let start = doc.board.clone();
    let inverse = apply_json(&mut doc, json!({"op": "board_patch", "nodes": {"c2": {"id": "c2", "type": "card", "kind": "calc", "x": 999, "y": 40, "width": 300, "height": 150, "regions": ["r3"]}}}))?;
    assert!(doc.board.contains("999"));
    apply_op(&mut doc, inverse)?;
    assert_eq!(doc.board, start);
    Ok(())
}

// ---- 저널 -------------------------------------------------------------------------------------------------------

fn tmp(name: &str) -> Result<std::path::PathBuf, Box<dyn StdError>> {
    let d = std::env::temp_dir().join(format!("pad-board-{}-{name}", std::process::id()));
    fs::create_dir_all(&d)?;
    Ok(d)
}

#[test]
fn journal_replays_board_ops_in_version_12_and_refuses_malformed_lines() -> TestResult {
    let dir = tmp("journal")?;
    let (base, _) = open(&board_doc(10))?;
    let path = dir.join("b.odboard.journal");
    let mut doc = base.clone();
    let mut journal = Journal::start(&path, &base)?;
    let mut ops = Vec::new();
    for op in [
        json!({"op": "board_patch", "nodes": {"c2": {"id": "c2", "type": "card", "kind": "calc", "x": 5, "y": 6, "width": 300, "height": 150, "regions": ["r3"]}}}),
        json!({"op": "add_card", "kind": "calc", "regions": [{"kind": "math", "source": "q := 1"}]}),
        json!({"op": "remove_card", "card": "c1"}),
    ] {
        let (edit, _) = parse_op(&doc, &op, None).map_err(|e| e.msg)?;
        apply_op(&mut doc, edit.clone())?;
        ops.push(edit);
    }
    journal.append(&ops)?;
    drop(journal);
    let text = fs::read_to_string(&path)?;
    assert!(text.starts_with("{\"journal\":12,"), "{}", &text[..30]);
    assert!(text.contains(r#""op":"board_patch""#) && text.contains(r#""op":"batch""#));
    let rec = Journal::recover(&path)?.ok_or("저널")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (3, true), "{:?}", rec.warnings);
    assert_eq!(rec.doc, doc);
    assert_eq!(to_string(&rec.doc)?, to_string(&doc)?);
    // 모양이 틀린 줄은 재생하지 않는다.
    let head = serde_json::json!({"journal": 12, "base": to_string(&base)?}).to_string();
    for (name, line) in [("no_patch", r#"{"op":"board_patch"}"#), ("patch_not_object", r#"{"op":"board_patch","patch":"x"}"#)] {
        let p = dir.join(format!("{name}.journal"));
        fs::write(&p, format!("{head}\n{line}\n"))?;
        let rec = Journal::recover(&p)?.ok_or("저널")?;
        assert_eq!((rec.applied, rec.doc), (0, base.clone()), "{name}");
        assert!(!rec.warnings.is_empty(), "{name}");
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

// ---- 가져오기 ---------------------------------------------------------------------------------------------------

fn from() -> ImportFrom {
    ImportFrom { path: "옛.odpad".into(), sha256: "ab".repeat(32), at: "2026-12-20T10:00:00Z".into() }
}

fn old_doc(sections: Value) -> Result<Document, Box<dyn StdError>> {
    Ok(from_str(&json!({"id": "old", "meta": meta(7), "sections": sections}).to_string())?.0)
}

fn nodes(doc: &Document) -> Result<Vec<Value>, Box<dyn StdError>> {
    let b: Value = serde_json::from_str(&doc.board)?;
    Ok(b["nodes"].as_array().ok_or("nodes")?.clone())
}

#[test]
fn import_flattens_independent_sections_into_the_root_with_titles_and_keeps_region_ids() -> TestResult {
    let old = old_doc(json!([
        {"id": "s1", "name": "입력", "kind": "flow", "regions": [region("r1", "a := 2 m"), region("r2", "b := 3 m"), {"id": "t1", "type": "text", "body": {}}, region("r3", "c := a + b")], "children": []},
        {"id": "s2", "name": "결과", "kind": "flow", "regions": [region("r4", "d := 10 m")], "children": []}
    ]))?;
    let (doc, report) = board::import(&old, &from());
    assert_eq!((report.strategy.as_str(), report.flattened_sections, report.groups), ("flatten", 2, 0), "{report:?}");
    assert!(report.mismatched_regions.is_empty() && report.compared == report.same, "{report:?}");
    assert_eq!(doc.sections.len(), 1);
    assert_eq!(doc.sections[0].id, "board");
    let ids: Vec<&str> = doc.sections[0].regions.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, ["r1", "r2", "t1", "r3", "r4"], "영역 id 와 순서를 지킨다");
    let n = nodes(&doc)?;
    // 잇달은 수식은 계산 카드 하나, 글은 메모 카드, 구역 이름은 첫 카드 제목.
    let kinds: Vec<&str> = n.iter().filter_map(|c| c["kind"].as_str()).collect();
    assert_eq!(kinds, ["calc", "memo", "calc", "calc"]);
    assert_eq!(n[0]["title"], "입력");
    assert_eq!(n[0]["regions"], json!(["r1", "r2"]));
    assert_eq!(n[3]["title"], "결과");
    assert_eq!(report.cards, 4);
    // 가져온 기록.
    let b: Value = serde_json::from_str(&doc.board)?;
    assert_eq!(b["imported"][0]["from"], "옛.odpad");
    assert_eq!(b["imported"][0]["at"], "2026-12-20T10:00:00Z");
    // 불변식이 맞고 파일로 왕복한다.
    assert!(board::check(&doc).is_empty());
    let text = to_string(&doc)?;
    assert_eq!(to_string(&from_str(&text)?.0)?, text);
    Ok(())
}

#[test]
fn import_keeps_sequential_and_nested_sections_as_groups() -> TestResult {
    let old = old_doc(json!([
        {"id": "s1", "kind": "flow", "regions": [region("r1", "a := 2 m")], "children": [
            {"id": "s2", "name": "단계", "kind": "sequential", "regions": [region("r2", "x := 1"), region("r3", "x := x + 1"), region("r4", "y := x")], "children": []}
        ]}
    ]))?;
    let (doc, report) = board::import(&old, &from());
    assert!(report.mismatched_regions.is_empty(), "{report:?}");
    assert_eq!((report.groups, report.flattened_sections), (2, 0), "자식이 있는 구역과 그 자식은 모두 묶음이다: {report:?}");
    let n = nodes(&doc)?;
    let groups: Vec<&Value> = n.iter().filter(|c| c["type"] == "group").collect();
    assert_eq!(groups.len(), 2);
    assert_eq!((groups[1]["label"].as_str(), groups[1]["title"].as_str(), groups[1]["section"].as_str()), (Some("단계"), Some("단계"), Some("s2")));
    // 계산 뜻이 그대로다: 단계 구역은 자식 구역으로 남는다.
    assert_eq!(doc.sections[0].children[0].children[0].kind, pad_core::SectionKind::Sequential);
    assert!(board::check(&doc).is_empty());
    Ok(())
}

#[test]
fn import_falls_back_to_groups_when_flattening_would_change_a_result() -> TestResult {
    // 두 구역이 같은 이름을 서로 다르게 정의한다 — 풀면 겹쳐서 값이 달라진다(구역 형제는 서로 안 보인다).
    let old = old_doc(json!([
        {"id": "s1", "kind": "flow", "regions": [region("a1", "x := 1 m"), region("a2", "y := x + 1 m")], "children": []},
        {"id": "s2", "kind": "flow", "regions": [region("b1", "x := 5 m"), region("b2", "y := x + 1 m")], "children": []}
    ]))?;
    let (doc, report) = board::import(&old, &from());
    assert_eq!(report.strategy, "groups", "{report:?}");
    assert!(report.mismatched_regions.is_empty() && report.same == report.compared, "{report:?}");
    assert_eq!((report.groups, report.flattened_sections), (2, 0));
    assert!(report.notes.iter().any(|n| n.contains("묶음")));
    assert_eq!(doc.sections[0].children.len(), 2);
    Ok(())
}

fn drawing(id: &str) -> Value {
    json!({"id": id, "type": "drawing", "calc_on": true,
        "shapes": [
            {"id": "S1", "type": "line", "p1": [0.0, 0.0], "p2": [30.0, 0.0]},
            {"id": "S2", "type": "dim", "p1": [0.0, 0.0], "p2": [30.0, 0.0], "at": [0.0, 5.0], "label_expr": "a / mm", "driving": "a"},
            {"id": "S3", "type": "circle", "c": [50.0, 0.0], "r": 5.0}],
        "constraints": [
            {"id": "F", "kind": "fix", "of": ["S1.p1"], "at": [0, 0]},
            {"id": "H", "kind": "horizontal", "of": ["S1"]},
            {"id": "D1", "kind": "coincident", "of": ["S2.p1", "S1.p1"]},
            {"id": "D2", "kind": "coincident", "of": ["S2.p2", "S1.p2"]}],
        "exports": {"w": "S2", "area": {"measure": "area", "of": ["S3"]}}})
}

#[test]
fn import_drops_drawings_and_reports_the_formulas_that_read_them() -> TestResult {
    let old = old_doc(json!([{"id": "s1", "kind": "flow", "regions": [region("m1", "a := 40 mm"), drawing("d"), region("m2", "b := w + 10 mm"), region("m3", "c := area"), region("m4", "z := a * 2")], "children": []}]))?;
    let (doc, report) = board::import(&old, &from());
    assert_eq!(report.dropped_drawings.len(), 1, "{report:?}");
    assert_eq!(report.dropped_drawings[0].region, "d");
    assert_eq!(report.dropped_drawings[0].names, ["w", "area"]);
    assert_eq!(report.changed_regions, ["m2", "m3"], "도면 값을 읽던 식만 달라진다: {report:?}");
    assert!(report.mismatched_regions.is_empty(), "{report:?}");
    assert!(!doc.sections[0].regions.iter().any(|r| matches!(r.body, RegionBody::Drawing(_))), "도면 영역은 판에 없다");
    assert!(!nodes(&doc)?.iter().any(|c| c["kind"] == "drawing"));
    assert!(report.notes.iter().any(|n| n.contains("도면 1개")));
    assert!(board::check(&doc).is_empty());
    Ok(())
}

#[test]
fn import_does_not_touch_the_source_document_and_is_deterministic() -> TestResult {
    let old = old_doc(json!([{"id": "s1", "kind": "flow", "regions": [region("r1", "a := 2 m")], "children": []}]))?;
    let before = old.clone();
    let (d1, r1) = board::import(&old, &from());
    let (d2, r2) = board::import(&old, &from());
    assert_eq!(old, before);
    assert_eq!((to_string(&d1)?, r1), (to_string(&d2)?, r2));
    Ok(())
}

// ---- 읽는 순서 --------------------------------------------------------------------------------------------------

fn ids(doc: &Document) -> Vec<String> {
    fn walk(s: &pad_core::Section, out: &mut Vec<String>) {
        out.extend(s.regions.iter().map(|r| r.id.clone()));
        s.children.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    doc.sections.iter().for_each(|s| walk(s, &mut out));
    out
}

fn headings(doc: &Document) -> Vec<String> {
    fn walk(s: &pad_core::Section, out: &mut Vec<String>) {
        out.extend(s.name.clone());
        s.children.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    doc.sections.iter().for_each(|s| walk(s, &mut out));
    out
}

#[test]
fn reading_order_is_top_to_bottom_then_left_to_right_by_bands() -> TestResult {
    // c1(오른쪽 위), c2(왼쪽 위, 같은 띠), c3(아래), c4(아래·왼쪽). 윗변 차이가 첫 카드 높이의 절반(75) 안이면 같은 띠.
    let raw = json!({
        "id": "b", "meta": meta(10),
        "sections": [{"id": "board", "kind": "flow", "regions": [region("r1", "a := 1"), region("r2", "b := 2"), region("r3", "c := 3"), region("r4", "d := 4")], "children": []}],
        "board": {"v": 1, "nodes": [
            card("c1", "calc", 400, 40, &["r1"]), card("c2", "calc", 40, 60, &["r2"]),
            card("c3", "calc", 400, 300, &["r3"]), card("c4", "calc", 40, 310, &["r4"])], "edges": []}
    });
    let (doc, w) = open(&raw)?;
    assert!(healed(&w).is_empty());
    let ordered = board::reading_order(&doc);
    assert_eq!(ids(&ordered), ["r2", "r1", "r4", "r3"], "같은 띠는 왼쪽부터");
    assert_eq!(doc.sections[0].regions.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["r1", "r2", "r3", "r4"], "원본 문서는 안 바뀐다");
    Ok(())
}

#[test]
fn reading_order_keeps_card_title_groups_and_lines_in_place_and_loses_nothing() -> TestResult {
    let raw = json!({
        "id": "b", "meta": meta(10),
        "sections": [{"id": "board", "kind": "flow", "regions": [region("r1", "a := 1"), region("r2", "b := 2")], "children": [
            {"id": "g", "name": "풀이", "kind": "solve", "regions": [region("r3", "c := 3"), region("r4", "d := 4")], "children": []}]},
        ],
        "board": {"v": 1, "nodes": [
            {"id": "g1", "type": "group", "kind": "group", "section": "g", "label": "풀이", "title": "", "x": 40, "y": 200, "width": 372, "height": 300},
            card("c1", "calc", 40, 40, &["r2", "r1"]),
            card("c2", "calc", 56, 420, &["r4"]), card("c3", "calc", 56, 230, &["r3"])], "edges": []}
    });
    let (doc, w) = open(&raw)?;
    assert!(healed(&w).is_empty(), "{:?}", healed(&w));
    let mut titled = doc.clone();
    let mut b: Value = serde_json::from_str(&titled.board)?;
    b["nodes"][1]["title"] = json!("앞부분");
    titled.board = b.to_string();
    let ordered = board::reading_order(&titled);
    assert_eq!(ids(&ordered), ["r2", "r1", "r3", "r4"], "카드 안 줄은 regions[] 순서, 묶음은 틀의 자리에서 한 덩어리(안은 위에서 아래)");
    assert_eq!(headings(&ordered), ["앞부분", "풀이"], "제목 있는 카드·묶음 이름이 제목 줄이 된다");
    // 어느 카드에도 안 든 영역은 맨 뒤에 붙는다(내보내기에서 사라지지 않게).
    let mut loose = doc.clone();
    let mut b: Value = serde_json::from_str(&loose.board)?;
    b["nodes"][1]["regions"] = json!(["r2"]);
    loose.board = b.to_string();
    assert_eq!(ids(&board::reading_order(&loose)), ["r2", "r3", "r4", "r1"]);
    Ok(())
}

#[test]
fn reading_order_without_a_board_is_the_document_itself() -> TestResult {
    let old = old_doc(json!([{"id": "s1", "kind": "flow", "regions": [region("r1", "a := 2 m")], "children": []}]))?;
    assert_eq!(board::reading_order(&old), old);
    Ok(())
}
