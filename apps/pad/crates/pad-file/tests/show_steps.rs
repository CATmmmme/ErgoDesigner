//! 대입값 보이기(파일 판 1.2, 지시서 craft-items 3항): 켠 영역만 `show_steps: true` 를 쓰고, 옛 문서(키 없음)는 꺼진 채 열리고,
//! 왕복·저널·모르는 값 거절이 맞다. 새 키만 더했으므로 부 판만 올린다(design-plan 2.2).
use pad_core::{Document, EditOp, Region, RegionBody, apply_op};
use pad_file::{FORMAT_VERSION, Journal, Warning, from_str, to_string};
use serde_json::Value;
use std::{error::Error, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn Error>>;

fn file(minor: u32, region_tail: &str) -> String {
    format!(
        r#"{{"id":"d","meta":{{"title":"t","format_version":{{"major":1,"minor":{minor}}},"units_system":"SI"}},"sections":[{{"id":"s","kind":"flow","regions":[{{"id":"r1","type":"math","calc_on":true{region_tail},"source":"F := m*a"}}],"children":[]}}]}}"#
    )
}

fn region_of(doc: &Document) -> &Region {
    &doc.sections[0].regions[0]
}

#[test]
fn golden_old_document_opens_with_steps_off_and_saving_upgrades() -> TestResult {
    // 1.1 문서: 키가 없다 → 꺼짐, 옛 판 경고 하나뿐, 저장하면 1.7 로 올라가되 꺼진 영역에는 키를 새로 쓰지 않는다.
    let (doc, warnings) = from_str(&file(1, ""))?;
    assert!(!region_of(&doc).show_steps);
    assert_eq!(warnings, vec![Warning::OlderVersion { file: (1, 1) }]);
    let saved: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(saved["meta"]["format_version"]["minor"], 7);
    assert!(saved["sections"][0]["regions"][0].get("show_steps").is_none(), "꺼진 영역은 키가 없다");
    Ok(())
}

#[test]
fn regression_on_roundtrips_and_is_written_only_when_on() -> TestResult {
    let (mut doc, _) = from_str(&file(7, r#","show_steps":true"#))?;
    assert!(region_of(&doc).show_steps);
    let saved: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(saved["sections"][0]["regions"][0]["show_steps"], true);
    assert_eq!(from_str(&to_string(&doc)?)?, (doc.clone(), vec![]), "왕복하면 같고 경고 없음");
    doc.sections[0].regions[0].show_steps = false;
    assert!(!to_string(&doc)?.contains("show_steps"));
    Ok(())
}

#[test]
fn edge_explicit_null_is_off_and_non_bool_is_rejected() -> TestResult {
    let (doc, warnings) = from_str(&file(7, r#","show_steps":null"#))?;
    assert!(!region_of(&doc).show_steps && warnings.is_empty());
    for bad in ["1", r#""true""#, "[]"] {
        assert!(from_str(&file(7, &format!(r#","show_steps":{bad}"#))).is_err(), "{bad}");
    }
    assert_eq!(FORMAT_VERSION, (1, 7));
    Ok(())
}

#[test]
fn regression_journal_roundtrips_the_toggle_op() -> TestResult {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-show-steps-journal");
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path)?;
    let path = path.join("a.odpad.journal");
    let (mut doc, _) = from_str(&file(7, ""))?;
    let mut journal = Journal::start(&path, &doc)?;
    let op = EditOp::SetShowSteps { region: "r1".into(), on: true };
    apply_op(&mut doc, op.clone())?;
    journal.append(std::slice::from_ref(&op))?;
    drop(journal);
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (1, true));
    assert_eq!(rec.doc, doc);
    assert!(region_of(&rec.doc).show_steps);
    Ok(())
}

// 1.1 앱(저널 판 1만 앎)은 set_show_steps 를 모르고 거기서 재생을 멈춘 뒤 앞부분만으로 저널을 덮어쓴다 — 뒤 편집을 잃는다.
// 판을 올려 두면 옛 앱은 머리에서 "모르는 저널 판"으로 거절하고 파일을 건드리지 않는다. 판 1 저널은 새 앱이 계속 읽는다.
#[test]
fn regression_journal_head_version_is_not_the_one_old_apps_replay() -> TestResult {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-show-steps-journal-version");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let path = dir.join("a.odpad.journal");
    let (doc, _) = from_str(&file(7, ""))?;
    let mut journal = Journal::start(&path, &doc)?;
    journal.append(&[EditOp::SetShowSteps { region: "r1".into(), on: true }])?;
    drop(journal);
    let text = fs::read_to_string(&path)?;
    let head: Value = serde_json::from_str(text.lines().next().ok_or("머리 줄")?)?;
    assert_ne!(head["journal"], 1, "옛 앱이 재생하는 판 1 이면 뒤 편집을 잃는다");
    assert!(Journal::recover(&path)?.is_some());
    let legacy = dir.join("legacy.odpad.journal");
    fs::write(&legacy, text.replacen(&format!("\"journal\":{}", head["journal"]), "\"journal\":1", 1))?;
    assert!(Journal::recover(&legacy)?.is_some(), "판 1 저널(이전 앱이 쓴 것)은 계속 복구된다");
    Ok(())
}

#[test]
fn edge_toggle_on_a_text_region_is_an_error_and_leaves_the_document() -> TestResult {
    let (mut doc, _) = from_str(&file(7, ""))?;
    doc.sections[0].regions[0].body = RegionBody::Text(String::new());
    let before = doc.clone();
    assert!(apply_op(&mut doc, EditOp::SetShowSteps { region: "r1".into(), on: true }).is_err());
    assert_eq!(doc, before);
    Ok(())
}
