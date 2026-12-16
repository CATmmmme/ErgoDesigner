//! 작업대 상태(`workbench`, 파일 판 1.8·저널 10판)와 영역 넣을 자리(`below`) — R0716 ②-B.
//! 정답은 파일 계약에서 나온다: 작업대를 안 쓰는 문서는 1.7 그대로(저장 바이트 불변), 쓰는 문서만 1.8 로 올라가고 모르는 키는 원문 그대로 남는다.
use pad_core::{Document, EditOp, RegionBody, SelectorSpec, apply_op};
use pad_file::opjson::{insertion_point, parse_op};
use pad_file::{Journal, JournalWarning, Warning, WORKBENCH_FORMAT_VERSION, from_str, to_string};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, io::Write, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-workbench", name)
}

const STATE: &str = r#"{"facets":[{"key":"stroke_mm","text":"0.6 m","unit":"mm","z":1.50}],"checks":["life"],"snapshot":{"model":"A"}}"#;

fn file(minor: u32, workbench: Option<&str>) -> String {
    let wb = workbench.map(|w| format!(r#","workbench":{w}"#)).unwrap_or_default();
    format!(
        r#"{{"id":"d1","meta":{{"title":"t","format_version":{{"major":1,"minor":{minor}}},"units_system":"SI"}},"sections":[
  {{"id":"s1","kind":"flow","regions":[
    {{"id":"a","type":"math","calc_on":true,"source":"x := 1"}},
    {{"id":"R","type":"selector","calc_on":true,"tool_id":"ballscrew","inputs":{{"mass_kg":"x"}}{wb}}},
    {{"id":"b","type":"math","calc_on":true,"source":"y := 2"}}
  ],"children":[]}},
  {{"id":"s2","kind":"flow","regions":[{{"id":"c","type":"math","calc_on":true,"source":"z := 3"}}],"children":[]}}]}}"#
    )
}

fn version_of(text: &str) -> Result<(u64, u64), Box<dyn StdError>> {
    let v: Value = serde_json::from_str(text)?;
    let f = &v["meta"]["format_version"];
    Ok((f["major"].as_u64().ok_or("major")?, f["minor"].as_u64().ok_or("minor")?))
}

fn spec_of(doc: &Document) -> Result<SelectorSpec, Box<dyn StdError>> {
    for s in &doc.sections {
        for r in &s.regions {
            if let RegionBody::Selector(spec) = &r.body {
                return Ok(spec.clone());
            }
        }
    }
    Err("셀렉터 영역 없음".into())
}

#[test]
fn a_document_without_workbench_saves_the_same_bytes_and_stays_1_7() -> TestResult {
    let (doc, warnings) = from_str(&file(7, None))?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = to_string(&doc)?;
    assert!(!text.contains("workbench"));
    assert_eq!(version_of(&text)?, (1, 7), "작업대를 안 쓰면 판을 올리지 않는다");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등");
    // 옛 판(1.6)은 현재 판 1.7 로 저장된다(작업대와 무관) — 1.8 로 올라가지 않는다.
    let (old, warnings) = from_str(&file(6, None))?;
    assert!(warnings.contains(&Warning::OlderVersion { file: (1, 6) }));
    assert_eq!(version_of(&to_string(&old)?)?, (1, 7));
    Ok(())
}

#[test]
fn workbench_round_trips_in_1_8_and_keeps_unknown_keys_verbatim() -> TestResult {
    assert_eq!(WORKBENCH_FORMAT_VERSION, (1, 8));
    let (doc, warnings) = from_str(&file(8, Some(STATE)))?;
    assert!(warnings.is_empty(), "1.8 은 이 판이 아는 판이다: {warnings:?}");
    let spec = spec_of(&doc)?;
    assert_eq!(serde_json::from_str::<Value>(&spec.workbench)?, serde_json::from_str::<Value>(STATE)?);
    let text = to_string(&doc)?;
    assert_eq!(version_of(&text)?, (1, 8));
    assert!(text.contains("1.50"), "작업대 안의 모르는 수 표기가 원문 그대로 남는다: {text}");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등");
    let back: Value = serde_json::from_str(&text)?;
    let region = &back["sections"][0]["regions"][1];
    assert_eq!(region["workbench"]["checks"], json!(["life"]));
    assert_eq!(region["tool_id"], "ballscrew");
    Ok(())
}

#[test]
fn a_1_7_document_gets_1_8_only_when_a_workbench_is_set_and_goes_back_when_cleared() -> TestResult {
    let (mut doc, _) = from_str(&file(7, None))?;
    let set = |wb: Option<&str>| EditOp::SetSelector {
        region: "R".into(),
        inputs: vec![("mass_kg".into(), "x".into())],
        selection: String::new(),
        workbench: wb.map(str::to_owned),
    };
    apply_op(&mut doc, set(Some(STATE)))?;
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 8));
    // 1.8 로 저장된 것을 다시 열어도 열린다(옛 앱이 아니라 이 판).
    assert!(from_str(&to_string(&doc)?)?.1.is_empty());
    apply_op(&mut doc, set(Some("")))?;
    let text = to_string(&doc)?;
    assert!(!text.contains("workbench"));
    assert_eq!(version_of(&text)?, (1, 7), "작업대를 비우면 키도 판도 되돌아간다");
    Ok(())
}

#[test]
fn newer_minor_than_1_8_is_warned_and_the_workbench_is_kept() -> TestResult {
    let (doc, warnings) = from_str(&file(11, Some(STATE)))?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 11) }), "{warnings:?}");
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 11), "더 새 부 판은 낮추지 않는다");
    assert!(!spec_of(&doc)?.workbench.is_empty());
    Ok(())
}

#[test]
fn a_hand_edited_non_object_workbench_still_opens_and_is_kept_for_the_region_to_report() -> TestResult {
    // 파일은 값을 해석하지 않고 원문을 지킨다 — 객체가 아닌 값은 영역 평가가 `bad_workbench` 오류로 알린다(pad-core 시험).
    for bad in ["[1]", "3", "\"x\""] {
        let (doc, _) = from_str(&file(8, Some(bad)))?;
        assert_eq!(spec_of(&doc)?.workbench, bad);
        assert_eq!(spec_of(&from_str(&to_string(&doc)?)?.0)?.workbench, bad, "{bad}");
    }
    // 명시 null 은 없음으로 읽는다(저장하면 키가 사라진다).
    let (doc, _) = from_str(&file(8, Some("null")))?;
    assert!(spec_of(&doc)?.workbench.is_empty());
    assert!(!to_string(&doc)?.contains("workbench"));
    Ok(())
}

fn journal_doc() -> Result<Document, Box<dyn StdError>> {
    Ok(from_str(&file(8, None))?.0)
}

#[test]
fn journal_v10_replays_set_selector_with_workbench() -> TestResult {
    let path = dir("journal")?.join("a.odpad.journal");
    let mut doc = journal_doc()?;
    let mut journal = Journal::start(&path, &doc)?;
    let ops = [
        EditOp::SetSelector { region: "R".into(), inputs: vec![("mass_kg".into(), "x".into())], selection: String::new(), workbench: Some(STATE.into()) },
        EditOp::SetSelector { region: "R".into(), inputs: vec![("mass_kg".into(), "2 x".into())], selection: String::new(), workbench: None },
    ];
    for op in &ops {
        apply_op(&mut doc, op.clone())?;
    }
    journal.append(&ops)?;
    let head = fs::read_to_string(&path)?;
    assert!(head.starts_with("{\"journal\":12,"), "{}", &head[..40]);
    // None 인 줄에는 workbench 키가 없다(옛 저널과 같은 모양).
    assert_eq!(head.lines().skip(1).filter(|l| l.contains("workbench")).count(), 1);
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, rec.warnings), (2, vec![]));
    assert_eq!(rec.doc, doc);
    assert_eq!(spec_of(&rec.doc)?.workbench, STATE, "None 줄은 작업대를 건드리지 않는다");
    Ok(())
}

#[test]
fn journal_line_with_a_non_object_workbench_is_a_corrupt_line_and_stops_recovery() -> TestResult {
    let path = dir("journal-bad")?.join("a.odpad.journal");
    let doc = journal_doc()?;
    Journal::start(&path, &doc)?;
    let mut f = fs::OpenOptions::new().append(true).open(&path)?;
    f.write_all(br#"{"op":"set_selector","region":"R","inputs":[],"selection":"","workbench":"[1]"}"#)?;
    f.write_all(b"\n")?;
    drop(f);
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!(rec.doc, doc);
    assert_eq!((rec.applied, rec.warnings), (0, vec![JournalWarning::CorruptLine { line: 2 }]));
    Ok(())
}

#[test]
fn opjson_set_selector_workbench_absent_null_object_and_wrong_type() -> TestResult {
    let doc = journal_doc()?;
    let op = |extra: Value| {
        let mut base = json!({"op": "set_selector", "region": "R", "inputs": [{"pin": "mass_kg", "text": "x"}], "selection": null});
        if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
            b.extend(e.clone());
        }
        parse_op(&doc, &base, None).map(|(e, _)| e).map_err(|e| e.msg)
    };
    let workbench_of = |e: EditOp| match e {
        EditOp::SetSelector { workbench, .. } => Ok(workbench),
        other => Err(format!("{other:?}")),
    };
    assert_eq!(workbench_of(op(json!({}))?)?, None);
    assert_eq!(workbench_of(op(json!({"workbench": null}))?)?, Some(String::new()));
    let obj: Value = serde_json::from_str(STATE)?;
    let got = workbench_of(op(json!({"workbench": obj.clone()}))?)?.ok_or("Some 이어야 함")?;
    assert_eq!(serde_json::from_str::<Value>(&got)?, obj);
    for bad in [json!("글"), json!([1]), json!(3), json!(true)] {
        assert!(op(json!({"workbench": bad.clone()})).is_err(), "{bad}");
    }
    Ok(())
}

fn region_order(doc: &Document) -> Vec<String> {
    doc.sections.iter().flat_map(|s| s.regions.iter().map(|r| r.id.clone())).collect()
}

fn insert(doc: &mut Document, op: Value) -> Result<(String, Vec<EditOp>), Box<dyn StdError>> {
    let (edit, id) = parse_op(doc, &op, None).map_err(|e| e.msg)?;
    apply_op(doc, edit.clone())?;
    Ok((id.ok_or("새 id")?, vec![edit]))
}

#[test]
fn insert_below_the_chosen_region_or_at_the_document_end() -> TestResult {
    let mut doc = journal_doc()?;
    assert_eq!(region_order(&doc), ["a", "R", "b", "c"]);
    // 고른 영역 바로 아래(같은 구역).
    let (id, _) = insert(&mut doc, json!({"op": "insert_region", "below": "R", "kind": "math"}))?;
    assert_eq!(region_order(&doc), ["a", "R", id.as_str(), "b", "c"]);
    // 다른 구역의 영역을 고르면 그 구역 안에서 아래.
    let (id2, _) = insert(&mut doc, json!({"op": "insert_region", "below": "c", "kind": "math"}))?;
    assert_eq!(region_order(&doc).last(), Some(&id2));
    // 고른 것이 없거나(null·키만) 문서에 없으면(지워진 뒤 늦게 온 요청) 문서 맨 뒤.
    for (n, below) in [json!(null), json!("없는영역")].into_iter().enumerate() {
        let (idn, _) = insert(&mut doc, json!({"op": "insert_region", "below": below, "kind": "text"}))?;
        assert_eq!(region_order(&doc).last(), Some(&idn), "{n}");
    }
    // after 와 below 를 함께 주면 거절. 기존 after 는 그대로(null = 구역 맨 앞).
    assert!(parse_op(&doc, &json!({"op": "insert_region", "below": "R", "after": "a"}), None).is_err());
    let (front, _) = insert(&mut doc, json!({"op": "insert_region", "after": null, "section": "s1", "kind": "math"}))?;
    assert_eq!(region_order(&doc).first(), Some(&front));
    Ok(())
}

#[test]
fn insertion_point_cases_and_one_undo_step() -> TestResult {
    let doc = journal_doc()?;
    assert_eq!(insertion_point(&doc, Some("b")).map_err(|e| e.msg)?, ("s1".into(), Some("b".into())));
    assert_eq!(insertion_point(&doc, Some("c")).map_err(|e| e.msg)?, ("s2".into(), Some("c".into())));
    assert_eq!(insertion_point(&doc, None).map_err(|e| e.msg)?, ("s2".into(), Some("c".into())), "고른 것이 없으면 문서 맨 뒤");
    assert_eq!(insertion_point(&doc, Some("ghost")).map_err(|e| e.msg)?, ("s2".into(), Some("c".into())));
    // 영역이 하나도 없는 문서는 첫 구역 맨 앞, 구역도 없으면 오류.
    let mut empty = doc.clone();
    for s in &mut empty.sections {
        s.regions.clear();
    }
    assert_eq!(insertion_point(&empty, Some("a")).map_err(|e| e.msg)?, ("s1".into(), None));
    empty.sections.clear();
    assert!(insertion_point(&empty, None).is_err());
    // 한 번 넣으면 되돌리기 한 번에 처음으로 돌아온다.
    let mut d = doc.clone();
    let (edit, _) = parse_op(&d, &json!({"op": "insert_region", "below": "R", "kind": "math"}), None).map_err(|e| e.msg)?;
    let inverse = apply_op(&mut d, edit)?;
    assert_ne!(d, doc);
    apply_op(&mut d, inverse)?;
    assert_eq!(d, doc);
    Ok(())
}
