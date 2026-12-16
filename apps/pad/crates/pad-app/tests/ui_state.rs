//! 창 틀 상태(탭 모음·테마)와 탭 전환용 요약 시험: 앱 데이터 폴더의 json 하나, 문서 파일은 건드리지 않는다.
use pad_app::Docs;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-ui", name)
}

#[test]
fn regression_state_roundtrips_and_first_run_is_empty() -> TestResult {
    let d = dir("roundtrip")?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data")); // 폴더가 아직 없어도 저장이 만든다
    let abs = if cfg!(windows) { PathBuf::from("C:/a.odpad") } else { PathBuf::from("/tmp/a.odpad") }; // OS 에 맞는 절대 경로
    docs.approve_picked(Some(abs.clone()), "odpad", false)?; // 쓰는 탭은 인정 경로여야 한다(경로 범위)
    assert_eq!(docs.ui_state_load()?, "", "처음 켜면 빈 글");
    let p = abs.to_string_lossy();
    let text = &serde_json::json!({"v":1,"theme":"dark","groups":[],"tabs":[{"path":p,"group":null}],"active":p}).to_string();
    docs.ui_state_save(text)?;
    // 탭마다 앱이 인정한 실제 경로 `real` 을 더해 쓴다(경로 범위 2차). 나머지는 그대로.
    let mut loaded: serde_json::Value = serde_json::from_str(&docs.ui_state_load()?)?;
    assert!(loaded["tabs"][0]["real"].as_str().is_some_and(|r| r.to_lowercase().ends_with("a.odpad")), "{loaded}");
    loaded["tabs"][0].as_object_mut().ok_or("탭이 객체가 아니다")?.remove("real");
    assert_eq!(loaded, serde_json::from_str::<serde_json::Value>(text)?);
    docs.ui_state_save("{}")?;
    assert_eq!(docs.ui_state_load()?, "{}", "다시 쓰면 덮어쓴다");
    assert!(!d.join("data").join("ui-state.json.tmp").exists(), "임시 파일이 남지 않는다");
    Ok(())
}

#[test]
fn edge_state_rejects_garbage_and_oversize_without_touching_the_file() -> TestResult {
    let d = dir("edge")?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.ui_state_save(r#"{"v":1}"#)?;
    assert!(docs.ui_state_save("not json").is_err());
    assert!(docs.ui_state_save(&format!("\"{}\"", "x".repeat(600 * 1024))).is_err());
    assert_eq!(docs.ui_state_load()?, r#"{"v":1}"#, "거절한 뒤에도 앞 상태가 그대로");
    Ok(())
}

#[test]
fn edge_state_without_data_dir_is_an_error() {
    let docs = Docs::default();
    assert!(docs.ui_state_load().is_err());
    assert!(docs.ui_state_save("{}").is_err());
}

#[test]
fn regression_summary_of_open_doc_matches_open_and_unknown_id_errors() -> TestResult {
    let d = dir("summary")?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let made = docs.new_doc()?;
    let id = made["id"].as_str().ok_or("id 없음")?.to_owned();
    let again = docs.summary_of(&id)?;
    assert_eq!(again["id"], made["id"]);
    assert_eq!(again["regions"], made["regions"]);
    assert_eq!(again["warnings"], serde_json::json!([]), "다시 그리기 요약에는 열 때의 경고를 되풀이하지 않는다");
    assert!(docs.summary_of("nope").is_err());
    Ok(())
}

#[test]
fn regression_state_never_keeps_or_restores_calc_sheet_paths() -> TestResult {
    let d = dir("sheets")?;
    let sheets = d.join("tmp").join("OdysseySelector").join("calc-sheets");
    fs::create_dir_all(&sheets)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.set_sheet_dir(sheets.clone());
    let base = sheets.to_string_lossy().replace('\\', "/");
    let inside = format!("{base}/a.odpad");
    let dotdot = format!("{}/x/../B.ODPAD", base.to_uppercase());
    let outside = d.join("keep.odpad").to_string_lossy().replace('\\', "/");
    let sibling = format!("{base}-other/c.odpad");
    let text = serde_json::json!({"v":1,"theme":"dark","groups":[],"active":inside,
        "tabs":[{"path":inside,"group":null},{"path":dotdot,"group":null},{"path":outside,"group":null},{"path":sibling,"group":null}]});
    // 쓰는 탭은 인정 경로여야 한다(경로 범위): 남아야 하는 두 경로는 열기로 인정해 둔다
    docs.approve_picked(Some(PathBuf::from(&outside)), "odpad", false)?;
    docs.approve_picked(Some(PathBuf::from(&sibling)), "odpad", false)?;
    let paths = |v: &serde_json::Value| v["tabs"].as_array().map(|a| a.iter().map(|t| t["path"].as_str().unwrap_or("").to_string()).collect::<Vec<_>>());
    // 쓸 때: 임시 계산서 경로는 파일에 들어가지 않는다
    docs.ui_state_save(&text.to_string())?;
    let file = d.join("data").join("ui-state.json");
    let on_disk: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file)?)?;
    assert_eq!(paths(&on_disk), Some(vec![outside.clone(), sibling.clone()]));
    assert!(on_disk["active"].is_null(), "빠진 탭이 active 였으면 active 도 비운다");
    // 읽을 때: 옛 파일에 이미 들어 있는 경로도 건너뛴다
    fs::write(&file, text.to_string())?;
    let loaded: serde_json::Value = serde_json::from_str(&docs.ui_state_load()?)?;
    assert_eq!(paths(&loaded), Some(vec![outside, sibling]));
    assert_eq!(loaded["theme"], "dark");
    Ok(())
}
