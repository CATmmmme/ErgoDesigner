//! 검증 블록 앱 경계(창 없음): 화면이 보내는 kind op(target 포함)를 받고, 재계산 결과에 판정이 실려 오며,
//! 대상 값이 바뀌면 같은 갱신 안에서 판정이 다시 나온다. 옛 블록(target 없음)은 미지원.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const DOC: &str = r#"{"id":"d1","meta":{"title":"t","format_version":{"major":1,"minor":7},"units_system":"SI"},
"sections":[{"id":"s1","name":"본문","kind":"flow","regions":[
 {"id":"x","type":"math","calc_on":true,"source":"x := 1001 mm"},
 {"id":"v","type":"verify","calc_on":true}],"children":[]}]}"#;

fn open(name: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("verify-block-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let a = d.join("a.odpad");
    pad_file::write(&a, &pad_file::from_str(DOC)?.0)?;
    let mut docs = Docs::default();
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    Ok((docs, id))
}

fn verdict(update: &Value) -> Result<String, Box<dyn StdError>> {
    Ok(update["results"]["v"]["verify"]["verdict"].as_str().ok_or_else(|| format!("판정 없음: {}", update["results"]["v"]))?.to_owned())
}

#[test]
fn regression_target_op_gives_verdict_and_rejudges_when_the_target_changes() -> TestResult {
    let (mut docs, id) = open("rejudge")?;
    let spec = json!({"reference": "1 m", "tol": "2 mm", "tol_source": "표 3", "target": "x"});
    let update = docs.apply(&id, &json!({"op": "kind", "kind": "verify", "region": "v", "spec": spec}))?;
    assert_eq!(verdict(&update)?, "pass", "{update}");
    let shown = &update["results"]["v"];
    assert_eq!(shown["verify"]["label"], "통과");
    assert!(shown["text"].as_str().is_some_and(|t| t.starts_with("통과 · 실제 1.001 m")), "{shown}");
    let update = docs.apply(&id, &json!({"op": "set_source", "region": "x", "source": "x := 1010 mm"}))?;
    assert_eq!(verdict(&update)?, "fail", "대상이 바뀌면 판정이 다시 나온다: {update}");
    Ok(())
}

#[test]
fn edge_old_block_without_target_is_unsupported_and_unit_mismatch_is_an_error() -> TestResult {
    let (mut docs, id) = open("old")?;
    let old = json!({"reference": "1 m", "tol": "2 mm", "tol_source": "표 3"});
    let update = docs.apply(&id, &json!({"op": "kind", "kind": "verify", "region": "v", "spec": old}))?;
    assert_eq!(verdict(&update)?, "unsupported", "{update}");
    assert!(update["results"]["v"]["verify"]["reason"].as_str().is_some_and(|r| r.contains("target")));
    let wrong = json!({"reference": "1 s", "tol": "2 s", "tol_source": "표 3", "target": "x"});
    let update = docs.apply(&id, &json!({"op": "kind", "kind": "verify", "region": "v", "spec": wrong}))?;
    assert!(update["results"]["v"]["error"].is_string(), "{update}");
    Ok(())
}
