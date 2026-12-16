//! 용지 방향(set_page): 화면 편집·되돌리기·저장 안 함 표시·저장 파일·인쇄 요약의 쪽 크기. 창·Tauri 런타임 없음.
use pad_app::{Docs, snapshot_page_mm};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "용지", "format_version": { "major": 1, "minor": 1 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "r1", "type": "math", "source": "a := 2 m" } ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-page-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn set_page(orientation: &str) -> Value {
    json!({ "op": "set_page", "orientation": orientation })
}

fn page_mm(v: &Value) -> (Option<&str>, Option<f64>, Option<f64>) {
    (v["page"]["orientation"].as_str(), v["page"]["width_mm"].as_f64(), v["page"]["height_mm"].as_f64())
}

#[test]
fn golden_default_is_portrait_a4_and_landscape_is_297_by_210() -> TestResult {
    let (mut docs, id, _) = opened("golden")?;
    assert_eq!(page_mm(&docs.summary_of(&id)?), (Some("portrait"), Some(210.0), Some(297.0)), "방향이 없는 문서는 세로 A4");
    assert_eq!(docs.summary_of(&id)?["page"]["size"], "A4");
    let u = docs.apply(&id, &set_page("landscape"))?;
    assert_eq!(page_mm(&u), (Some("landscape"), Some(297.0), Some(210.0)));
    assert_eq!(page_mm(&docs.summary_of(&id)?), (Some("landscape"), Some(297.0), Some(210.0)), "탭을 바꿔 돌아와도 문서 방향");
    Ok(())
}

#[test]
fn regression_set_page_is_a_document_edit_with_undo_and_dirty_flag() -> TestResult {
    let (mut docs, id, _) = opened("undo")?;
    assert_eq!(docs.summary_of(&id)?["dirty"], false);
    let u = docs.apply(&id, &set_page("landscape"))?;
    assert_eq!((u["dirty"].as_bool(), u["can_undo"].as_bool(), u["changed"].as_array().map(Vec::len)), (Some(true), Some(true), Some(0)), "저장 안 함 표시가 켜지고 영역은 안 바뀐다");
    let u = docs.undo(&id)?;
    assert_eq!((page_mm(&u).0, u["dirty"].as_bool(), u["can_redo"].as_bool()), (Some("portrait"), Some(false), Some(true)), "되돌리면 저장본과 같아 저장 안 함 표시가 꺼진다");
    let u = docs.redo(&id)?;
    assert_eq!((page_mm(&u).0, u["dirty"].as_bool()), (Some("landscape"), Some(true)));
    Ok(())
}

#[test]
fn regression_landscape_is_saved_to_the_file_and_reopened() -> TestResult {
    let (mut docs, id, path) = opened("save")?;
    docs.apply(&id, &set_page("landscape"))?;
    let saved = docs.save(&id)?;
    assert_eq!((saved["dirty"].as_bool(), page_mm(&saved).0), (Some(false), Some("landscape")));
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(raw["meta"]["page"], json!({ "size": "A4", "orientation": "landscape" }));
    assert_eq!(raw["meta"]["format_version"]["minor"], 7);
    let mut again = Docs::default();
    let reopened = again.open(&path)?;
    assert_eq!(page_mm(&reopened), (Some("landscape"), Some(297.0), Some(210.0)));
    Ok(())
}

#[test]
fn regression_print_snapshot_carries_the_page_size_for_pdf() -> TestResult {
    let (mut docs, id, _) = opened("print")?;
    assert_eq!(snapshot_page_mm(&docs.print_snapshot(&id)?)?, (210.0, 297.0));
    docs.apply(&id, &set_page("landscape"))?;
    assert_eq!(snapshot_page_mm(&docs.print_snapshot(&id)?)?, (297.0, 210.0), "가로 문서의 PDF 는 297×210 mm");
    Ok(())
}

#[test]
fn edge_unknown_orientation_is_refused_and_document_untouched() -> TestResult {
    let (mut docs, id, _) = opened("bad")?;
    for op in [set_page("diagonal"), json!({ "op": "set_page" }), json!({ "op": "set_page", "orientation": 3 })] {
        assert!(docs.apply(&id, &op).is_err(), "{op}");
    }
    let s = docs.summary_of(&id)?;
    assert_eq!((page_mm(&s).0, s["dirty"].as_bool(), s["can_undo"].as_bool()), (Some("portrait"), Some(false), Some(false)));
    Ok(())
}

#[test]
fn edge_snapshot_without_page_size_is_an_error() {
    assert!(snapshot_page_mm(&json!({})).is_err());
    assert!(snapshot_page_mm(&json!({ "page": { "width_mm": 0, "height_mm": 210 } })).is_err());
}

fn open_version(name: &str, major: u32, minor: u32) -> Result<(Value, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-page-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    let text = SAMPLE.replace(r#""major": 1, "minor": 1"#, &format!(r#""major": {major}, "minor": {minor}"#));
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let summary = docs.open(&path)?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    docs.save(&id)?;
    Ok((summary, path))
}

#[test]
fn regression_older_minor_of_same_major_opens_without_a_notice_and_saves_as_current() -> TestResult {
    let (summary, path) = open_version("older-minor", 1, 0)?;
    assert_eq!(summary["warnings"], json!([]), "주 판이 같고 부 판만 낮은 파일은 알리지 않는다: {summary}");
    let saved: Value = serde_json::from_str(&fs::read_to_string(path)?)?;
    assert_eq!(saved["meta"]["format_version"], json!({ "major": 1, "minor": 7 }), "저장하면 현재 판으로 쓰인다");
    Ok(())
}

#[test]
fn edge_older_major_still_gets_the_notice() -> TestResult {
    let (summary, _) = open_version("older-major", 0, 5)?;
    let texts = summary["warnings"].to_string();
    assert!(texts.contains("0.5"), "주 판이 낮은 파일은 옛 판 알림이 남는다: {texts}");
    Ok(())
}
