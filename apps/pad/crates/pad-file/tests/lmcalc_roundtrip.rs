//! LM 가이드 계산 요약 영역 `lmcalc`(파일 판 1.11·저널 13판, R0762): 안 쓰는 문서는 판·저장 바이트가 그대로, 쓰는 문서만 1.11,
//! 저장→읽기→저장이 바이트까지 같고, 넣기·갱신은 되돌리기 한 번, 새로 쓰는 편집은 엄격하고 읽기는 관대하다. 내보내기는 계산서 자료를 싣는다.
use pad_core::{Document, EditOp, RegionBody, apply_op};
use pad_file::opjson::parse_op;
use pad_file::{Journal, JournalWarning, LMCALC_FORMAT_VERSION, Warning, export, from_str, kind_op_from_json, to_string};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-lmcalc", name)
}

/// 지어낸 작은 표본(카탈로그 값이 아니다).
fn spec() -> Value {
    json!({
        "v": 1,
        "title": "표본 이송축",
        "calc_id": "lm-1a-0",
        "input": {"layout": {"rails": 2, "blocks_per_rail": 2}, "masses": [{"name": "표본", "mass_kg": 1}]},
        "summary": {"model": "표본형번 15", "verdict": "정적안전계수 합격", "ok": true, "preload": {"grade": "보통", "confirmed": false, "page": "A1-0", "confirm": []}, "accuracy": {"grade": "H", "confirmed": true, "confirm": ["H"]},
                    "order": {"text": "표본 2 +100L", "complete": false, "pending": ["예압 보통은 추천값 — 확정 필요"], "confirm": ["씰 기호 확인"]}},
        "report": {"summary": {"conditions": [{"label": "자세", "value": "수평"}]},
                   "load_table": [{"block": "P1", "phase_label": "갈 때 가속", "PE_radial_N": 80.875, "PE_reverse_radial_N": 0}],
                   "premises": ["표본 전제 한 줄"],
                   "steps": [{"name": "표본 단계", "symbol": "α1", "formula": "V / t", "substituted": "1/0.2", "result": "5 m/s²", "page": "A1-0"}]},
        "pack_version": "PACK v0",
        "saved_at": "2026-12-28 09:00"
    })
}

fn file(minor: u32, region: Option<Value>) -> String {
    let mut regions = vec![json!({"id": "a", "type": "math", "calc_on": true, "source": "x := 1"})];
    regions.extend(region);
    serde_json::to_string_pretty(&json!({
        "id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": minor}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]
    }))
    .unwrap_or_default()
        + "\n"
}

fn region() -> Value {
    let mut r = json!({"id": "l1", "type": "lmcalc", "calc_on": true});
    if let (Some(o), Some(s)) = (r.as_object_mut(), spec().as_object()) {
        o.extend(s.clone());
    }
    r
}

fn version_of(text: &str) -> Result<(u64, u64), Box<dyn StdError>> {
    let v: Value = serde_json::from_str(text)?;
    Ok((v["meta"]["format_version"]["major"].as_u64().ok_or("major")?, v["meta"]["format_version"]["minor"].as_u64().ok_or("minor")?))
}

fn insert_op(doc: &Document, spec: Value) -> Result<(EditOp, String), String> {
    let (edit, id) = parse_op(doc, &json!({"op": "insert_region", "kind": "lmcalc", "spec": spec, "below": "a"}), None).map_err(|e| e.msg)?;
    Ok((edit, id.ok_or("새 id")?))
}

#[test]
fn only_a_document_with_the_summary_is_saved_as_1_11_and_it_round_trips() -> TestResult {
    assert_eq!(LMCALC_FORMAT_VERSION, (1, 11));
    let (plain, _) = from_str(&file(7, None))?;
    assert_eq!(version_of(&to_string(&plain)?)?, (1, 7), "안 쓰면 판을 올리지 않는다");
    let (doc, warnings) = from_str(&file(11, Some(region())))?;
    assert!(warnings.is_empty(), "1.11 은 이 판이 아는 판이다: {warnings:?}");
    assert!(matches!(doc.sections[0].regions[1].body, RegionBody::LmCalc(_)));
    let text = to_string(&doc)?;
    assert_eq!(version_of(&text)?, (1, 11));
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "저장→읽기→저장이 바이트까지 같다");
    let v: Value = serde_json::from_str(&text)?;
    for key in ["v", "title", "calc_id", "input", "summary", "report", "pack_version", "saved_at"] {
        assert_eq!(v["sections"][0]["regions"][1][key], spec()[key], "{key}");
    }
    // 더 새 부 판은 알리고 낮추지 않는다
    let (doc, warnings) = from_str(&file(12, Some(region())))?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 12) }), "{warnings:?}");
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 12));
    Ok(())
}

#[test]
fn insert_and_update_are_one_undo_step_each_and_the_journal_replays_them() -> TestResult {
    let path = dir("journal")?.join("a.odpad.journal");
    let (mut doc, _) = from_str(&file(7, None))?;
    let before = doc.clone();
    let mut journal = Journal::start(&path, &doc)?;
    let (insert, id) = insert_op(&doc, spec())?;
    let undo_insert = apply_op(&mut doc, insert.clone())?;
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 11));
    let mut s = spec();
    s["title"] = json!("고친 이름");
    let update = kind_op_from_json(json!({"op": "kind", "kind": "lmcalc", "region": id, "spec": s}))?;
    let undo_update = apply_op(&mut doc, update.clone())?;
    journal.append(&[insert, update])?;
    assert!(fs::read_to_string(&path)?.starts_with("{\"journal\":13,"));
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, &rec.warnings), (2, &Vec::<JournalWarning>::new()));
    assert_eq!(rec.doc, doc);
    apply_op(&mut doc, undo_update)?;
    let RegionBody::LmCalc(c) = &doc.sections[0].regions[1].body else { return Err("lmcalc".into()) };
    assert_eq!(c.get("title"), Some("\"표본 이송축\""));
    apply_op(&mut doc, undo_insert)?;
    assert_eq!(doc, before, "되돌리기 한 번으로 요약이 사라진다");
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 7));
    Ok(())
}

#[test]
fn new_writes_are_strict_but_opening_is_lenient() -> TestResult {
    let (doc, _) = from_str(&file(7, None))?;
    let cases: [(&str, fn(&mut Value)); 7] = [
        ("모르는 키", |s| s["extra"] = json!(1)),
        ("판", |s| s["v"] = json!(2)),
        ("입력 없음", |s| s["input"] = Value::Null),
        ("형번 없음", |s| s["summary"] = json!({"verdict": "합격"})),
        ("계산서 없음", |s| s["report"] = Value::Null),
        ("이름이 김", |s| s["title"] = json!("x".repeat(500))),
        ("너무 큼", |s| s["report"] = json!({"x": "a".repeat(600_000)})),
    ];
    for (name, change) in cases {
        let mut s = spec();
        change(&mut s);
        assert!(insert_op(&doc, s).is_err(), "{name} 은 거절된다");
    }
    assert!(parse_op(&doc, &json!({"op": "insert_region", "kind": "lmcalc"}), None).is_err(), "빈 요약은 없다");
    let mut odd = region();
    odd["summary"] = json!("망가짐");
    odd["손으로"] = json!({"고친": true});
    let (doc, _) = from_str(&file(11, Some(odd)))?;
    let v: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(v["sections"][0]["regions"][1]["summary"], json!("망가짐"), "원문 보존");
    assert_eq!(v["sections"][0]["regions"][1]["손으로"], json!({"고친": true}));
    Ok(())
}

#[test]
fn every_text_export_carries_the_draft_marks_and_the_confirm_lines() -> TestResult {
    let (doc, _) = from_str(&file(11, Some(region())))?;
    let none = |_: &str| None;
    let no_sel = |_: &str| None;
    let input = export::Input { doc: &doc, result: &none, selector: &no_sel, tools: &[], title: "보고서" };
    for (name, e) in [("md", export::to_markdown(&input)), ("html", export::to_html(&input))] {
        let text = String::from_utf8(e.bytes.clone())?;
        for want in ["표본형번 15", "미완성", "확정 전", "삼익THK에 확인", "씰 기호 확인", "표본 전제 한 줄", "표본 단계", "80.9", "515-1K"] {
            assert!(text.contains(want), "{name}: {want}\n{text}");
        }
        assert!(e.skipped.is_empty(), "{name}");
    }
    let mut bad = region();
    bad["summary"] = json!({});
    let (doc, _) = from_str(&file(11, Some(bad)))?;
    let input = export::Input { doc: &doc, result: &none, selector: &no_sel, tools: &[], title: "보고서" };
    assert_eq!(export::to_markdown(&input).skipped, vec![export::Skipped { region: "l1".into(), kind: "lmcalc".into() }]);
    Ok(())
}

#[test]
fn regression_text_exports_carry_the_safety_floor_grade_reasons_and_warnings() -> TestResult {
    let mut value = spec();
    let summary = &mut value["summary"];
    summary["fs"] = json!({"value": 9.5, "min": 2, "ok": true, "auto": false, "auto_min": 5, "source": "user_lowered", "reason": "표본 낮춘 까닭", "text": "표본 하한 글"});
    summary["preload"] = json!({"grade": "C1", "confirmed": true, "recommended": "보통", "reason": "표본 강성 사유", "reasons": ["표본 추천 까닭"], "page": "A1-0", "confirm": []});
    summary["life"] = json!({"h": 100, "over_100k": false, "required_h": 200, "ok": false});
    summary["rail"] = json!({"length_mm": 940.25, "required_mm": 900, "max_length_mm": 3000, "kind_text": "특수 길이", "short": false});
    summary["warnings"] = json!(["표본 주의 글"]);
    value["report"]["steps"][0]["matches"] = json!(false);
    let exported = |value: Value| -> Result<[(&str, String); 2], Box<dyn StdError>> {
        let (mut doc, _) = from_str(&file(9, None))?;
        let (op, _) = insert_op(&doc, value)?;
        apply_op(&mut doc, op)?;
        let none = |_: &str| None;
        let no_sel = |_: &str| None;
        let input = export::Input { doc: &doc, result: &none, selector: &no_sel, tools: &[], title: "보고서" };
        Ok([("md", String::from_utf8(export::to_markdown(&input).bytes)?), ("html", String::from_utf8(export::to_html(&input).bytes)?)])
    };
    for (name, out) in exported(value)? {
        for want in ["9.5", "2 이상", "5에서 낮춤, 사유: 표본 낮춘 까닭", "표본 하한 글", "추천(보통)과 다름, 사유: 표본 강성 사유", "표본 추천 까닭", "200시간 이상", "불합격", "940.25 mm", "주의: 표본 주의 글", "검산값과 다름"] {
            assert!(out.contains(want), "{name}: {want}\n{out}");
        }
    }
    value = spec();
    value["summary"]["fs"] = json!({"value": 9.5, "min": 5, "ok": true, "auto": true, "auto_min": 5, "source": "auto"});
    assert!(exported(value)?[0].1.contains("5 이상 · 자동으로 5 선택"));
    Ok(())
}

#[test]
fn on_a_board_the_summary_is_its_own_card_and_add_update_undo_and_export_work() -> TestResult {
    let (mut doc, _) = from_str(&file(11, None))?;
    doc.board = json!({"v": 1, "nodes": [{"id": "c1", "type": "card", "kind": "calc", "x": 0, "y": 0, "width": 300, "height": 150, "regions": ["a"]}], "edges": []}).to_string();
    let before = doc.clone();
    // 화면(board_model.routeInsert)이 보내는 꼴: 카드 종류는 region 그대로, 영역은 lmcalc
    let op = json!({"op": "add_card", "kind": "region", "x": 40, "y": 40, "width": 420, "height": 440, "regions": [{"kind": "lmcalc", "spec": spec()}]});
    let (add, card) = parse_op(&doc, &op, None).map_err(|e| e.msg)?;
    assert_eq!(card.as_deref(), Some("c2"));
    let undo_add = apply_op(&mut doc, add)?;
    let region = doc.sections[0].regions.last().ok_or("영역 없음")?;
    assert!(matches!(region.body, RegionBody::LmCalc(_)));
    let id = region.id.clone();
    let board: Value = serde_json::from_str(&doc.board)?;
    assert_eq!((board["nodes"][1]["kind"].as_str(), board["nodes"][1]["regions"][0].as_str()), (Some("region"), Some(id.as_str())));
    let mut s = spec();
    s["title"] = json!("고친 이름");
    let undo_update = apply_op(&mut doc, kind_op_from_json(json!({"op": "kind", "kind": "lmcalc", "region": id, "spec": s}))?)?;
    let saved = to_string(&doc)?;
    assert_eq!(to_string(&from_str(&saved)?.0)?, saved);
    // 판의 '내보내기(근거 포함)' — 요약과 계산 과정까지 실리고, 카드 종류 이름('영역')은 머리로 나오지 않는다
    let none = |_: &str| None;
    let no_sel = |_: &str| None;
    let md = String::from_utf8(export::to_markdown(&export::Input { doc: &doc, result: &none, selector: &no_sel, tools: &[], title: "보고서" }).bytes)?;
    for want in ["고친 이름", "표본형번 15", "표본 단계", "80.9", "미완성"] {
        assert!(md.contains(want), "{want}\n{md}");
    }
    assert!(!md.lines().any(|l| l.trim_start_matches('#').trim() == "영역"), "{md}");
    apply_op(&mut doc, undo_update)?;
    apply_op(&mut doc, undo_add)?;
    assert_eq!(serde_json::from_str::<Value>(&doc.board)?, serde_json::from_str::<Value>(&before.board)?);
    assert_eq!(doc.sections, before.sections, "넣기는 되돌리기 한 번에 카드와 요약이 함께 사라진다");
    Ok(())
}
