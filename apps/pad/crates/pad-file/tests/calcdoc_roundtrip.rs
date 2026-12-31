//! 계산기 카드·계산서 영역 `calcdoc`(파일 판 1.13·저널 15판, R0768): 쓰는 문서만 1.13, 저장→읽기→저장이 바이트까지 같고, 넣기·갱신은 되돌리기 한 번,
//! 새로 쓰는 편집은 엄격하고 읽기는 관대하다. 내보내기는 계산서 조각을 순서대로 싣는다.
use pad_core::{Document, EditOp, RegionBody, apply_op};
use pad_file::opjson::parse_op;
use pad_file::{CALCDOC_FORMAT_VERSION, Journal, JournalWarning, Warning, export, from_str, kind_op_from_json, to_string};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-calcdoc", name)
}

/// 지어낸 표본(카탈로그 값이 아니다).
fn spec() -> Value {
    json!({
        "v": 1, "title": "표본 이송축", "label": "표본 계산기",
        "source": {"tool": "sample_calc", "calc_id": "", "format": 1, "state": {"x": [1, 2.50]}},
        "card": [{"k": "key", "text": "표본형번 15", "badge": {"text": "합격", "tone": "ok"}}],
        "report": [
            {"k": "head", "text": "표본 계산서"},
            {"k": "key", "label": "주문 형번", "text": "표본 2 +100L", "badge": {"text": "미완성", "tone": "warn"}, "note": "2세트"},
            {"k": "facts", "items": [{"label": "수명", "text": "80.90 h", "note": "기준 없음"}]},
            {"k": "page"},
            {"k": "table", "cols": ["블록", {"text": "가속 (N)", "align": "right"}], "rows": [["P1", {"text": "80.9", "strong": true}]]},
            {"k": "list", "title": "주의", "items": ["접힌 주의 글"], "fold": true},
            {"k": "step", "name": "가속도", "ref": "A1-0", "expr": "α1 = V / t = 1/0.2", "result": [{"t": "5·10"}, {"t": "3", "sup": true}, {"t": " mm/s"}]},
        ],
        "pack": "PACK v0", "saved_at": "2026-12-30 09:00"
    })
}

fn file(minor: u32, region: Option<Value>) -> String {
    let mut regions = vec![json!({"id": "a", "type": "math", "calc_on": true, "source": "x := 1"})];
    regions.extend(region);
    json!({
        "id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": minor}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]
    })
    .to_string()
}

fn region(change: impl FnOnce(&mut Value)) -> Value {
    let mut r = json!({"id": "l1", "type": "calcdoc", "calc_on": true});
    let mut s = spec();
    change(&mut s);
    if let (Some(o), Some(s)) = (r.as_object_mut(), s.as_object()) {
        o.extend(s.clone());
    }
    r
}

fn version_of(text: &str) -> Result<u64, Box<dyn StdError>> {
    let v: Value = serde_json::from_str(text)?;
    Ok(v["meta"]["format_version"]["minor"].as_u64().ok_or("minor")?)
}

fn insert_op(doc: &Document, spec: Value) -> Result<(EditOp, String), String> {
    let (edit, id) = parse_op(doc, &json!({"op": "insert_region", "kind": "calcdoc", "spec": spec, "below": "a"}), None).map_err(|e| e.msg)?;
    Ok((edit, id.ok_or("새 id")?))
}

fn exported(region: Value) -> Result<(String, Vec<export::Skipped>), Box<dyn StdError>> {
    let (doc, _) = from_str(&file(13, Some(region)))?;
    let (none, no_sel) = (|_: &str| None, |_: &str| None);
    let e = export::to_markdown(&export::Input { doc: &doc, result: &none, selector: &no_sel, tools: &[], title: "보고서" });
    Ok((String::from_utf8(e.bytes)?, e.skipped))
}

#[test]
fn only_a_document_with_a_calcdoc_is_saved_as_1_13_and_it_round_trips() -> TestResult {
    assert_eq!(CALCDOC_FORMAT_VERSION, (1, 13));
    assert_eq!(version_of(&to_string(&from_str(&file(7, None))?.0)?)?, 7, "안 쓰면 판을 올리지 않는다");
    let (doc, warnings) = from_str(&file(13, Some(region(|_| {}))))?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(matches!(doc.sections[0].regions[1].body, RegionBody::CalcDoc(_)));
    let text = to_string(&doc)?;
    assert_eq!(version_of(&text)?, 13);
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "저장→읽기→저장이 바이트까지 같다");
    let (_, warnings) = from_str(&file(14, Some(region(|_| {}))))?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 14) }), "{warnings:?}");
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
    let inserted = doc.clone();
    let mut s = spec();
    s["title"] = json!("고친 이름");
    let update = kind_op_from_json(json!({"op": "kind", "kind": "calcdoc", "region": id, "spec": s}))?;
    let undo_update = apply_op(&mut doc, update.clone())?;
    journal.append(&[insert, update])?;
    assert!(fs::read_to_string(&path)?.starts_with("{\"journal\":15,"));
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, &rec.warnings), (2, &Vec::<JournalWarning>::new()));
    assert_eq!(rec.doc, doc);
    apply_op(&mut doc, undo_update)?;
    assert_eq!(doc, inserted);
    apply_op(&mut doc, undo_insert)?;
    assert_eq!(doc, before);
    Ok(())
}

#[test]
fn regression_an_old_lmcalc_update_in_the_journal_does_not_drop_later_edits() -> TestResult {
    use std::io::Write;
    let path = dir("old-journal")?.join("a.odpad.journal");
    let (mut doc, _) = from_str(&file(7, None))?;
    Journal::start(&path, &doc)?;
    let (insert, _) = insert_op(&doc, spec())?;
    apply_op(&mut doc, insert.clone())?;
    let mut f = fs::OpenOptions::new().append(true).open(&path)?;
    writeln!(f, r#"{{"op":"kind","kind":"lmcalc","region":"r9","spec":{{"v":1}}}}"#)?;
    drop(f);
    let one = dir("one-op")?.join("b.odpad.journal");
    Journal::start(&one, &from_str(&file(7, None))?.0)?.append(&[insert])?;
    let line = fs::read_to_string(&one)?.lines().nth(1).ok_or("줄 없음")?.to_owned();
    writeln!(fs::OpenOptions::new().append(true).open(&path)?, "{line}")?;
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, &rec.warnings), (1, &Vec::<JournalWarning>::new()));
    assert_eq!(rec.doc, doc);
    Ok(())
}

#[test]
fn new_writes_are_strict_but_opening_is_lenient() -> TestResult {
    let (doc, _) = from_str(&file(7, None))?;
    let cases: [(&str, fn(&mut Value)); 4] = [
        ("모르는 키", |s| s["extra"] = json!(1)),
        ("판", |s| s["v"] = json!(2)),
        ("도구 없음", |s| s["source"] = json!({"format": 1})),
        ("대신 보일 글 없는 새 조각", |s| s["report"] = json!([{"k": "model3d"}])),
    ];
    for (name, change) in cases {
        let mut s = spec();
        change(&mut s);
        assert!(insert_op(&doc, s).is_err(), "{name} 은 거절된다");
    }
    let (doc, _) = from_str(&file(13, Some(region(|s| s["card"] = json!("망가짐")))))?;
    let v: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(v["sections"][0]["regions"][1]["card"], json!("망가짐"), "원문 보존");
    let (md, skipped) = exported(region(|s| s["card"] = json!("망가짐")))?;
    assert!(md.contains("읽을 수 없는 계산서"), "{md}");
    assert_eq!(skipped, vec![export::Skipped { region: "l1".into(), kind: "calcdoc".into() }]);
    Ok(())
}

#[test]
fn export_carries_the_report_in_order_without_rounding() -> TestResult {
    let (md, skipped) = exported(region(|_| {}))?;
    assert!(skipped.is_empty());
    let mut from = 0;
    for want in ["표본 계산서", "주문 형번", "표본 2 +100L", "미완성", "2세트", "80.90 h", "기준 없음", "가속 (N)", "80.9", "주의", "접힌 주의 글", "가속도", "A1-0", "V ÷ t", "PACK v0", "2026-12-30 09:00"] {
        let at = md[from..].find(want).ok_or_else(|| format!("{want} 이 없거나 순서가 다르다\n{md}"))?;
        from += at;
    }
    assert!(md.contains("10^3") || md.contains("10\\^3"), "위 첨자를 붙여 쓰지 않는다\n{md}");
    let (md, _) = exported(region(|s| s["report"] = json!([{"k": "text", "text": "앞"}, {"k": "model3d", "alt": "3D 그림 자리"}])))?;
    assert!(md.contains("못 그리는 내용 1곳") && md.contains("3D 그림 자리"), "{md}");
    Ok(())
}
