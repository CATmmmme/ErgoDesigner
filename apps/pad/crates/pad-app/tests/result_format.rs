//! 결과 서식 연결(W6-5 X7a 통합): 영역의 `result_format` 이 화면 결과 글에만 닿고, 값·단위 글·틀린 서식·서식 없는 영역은 그대로다.
use pad_app::Docs;
use serde_json::Value;
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "서식", "format_version": { "major": 1, "minor": 3 }, "units_system": "SI" },
  "sections": [ { "id": "s1", "kind": "flow", "regions": [
    { "id": "plain", "type": "math", "source": "a := 1 / 3" },
    { "id": "fixed", "type": "math", "source": "b := 1 / 3", "result_format": { "notation": "fixed", "digits": 3 } },
    { "id": "united", "type": "math", "source": "c := 2 / 3 m", "result_format": { "notation": "fixed", "digits": 2 } },
    { "id": "bad", "type": "math", "source": "d := 1 / 3", "result_format": { "notation": "fixed", "digits": 99 } },
    { "id": "mat", "type": "math", "source": "q := [1, 2; 3, 4]", "result_format": { "notation": "fixed", "digits": 1 } }
  ], "children": [] } ]
}
"#;

fn opened(name: &str) -> Result<(Docs, Value), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-resultfmt-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let summary = docs.open(&path)?;
    Ok((docs, summary))
}

fn text<'a>(summary: &'a Value, region: &str) -> Option<&'a str> {
    summary["results"][region]["text"].as_str()
}

#[test]
fn regression_result_format_changes_only_the_shown_text() -> TestResult {
    let (_, s) = opened("shown")?;
    assert_eq!(text(&s, "fixed"), Some("0.333"), "{}", s["results"]);
    assert_ne!(text(&s, "plain"), text(&s, "fixed"), "서식 없는 영역은 기존 글(유효숫자 12자리)");
    assert!(text(&s, "united").is_some_and(|t| t.starts_with("0.67 ")), "단위 글은 호출자가 붙인다: {:?}", text(&s, "united"));
    Ok(())
}

#[test]
fn edge_bad_format_and_matrix_fall_back_without_error() -> TestResult {
    let (_, s) = opened("bad")?;
    assert_eq!(text(&s, "bad"), text(&s, "plain"), "digits 99 는 범위 밖이라 서식 없음으로 본다");
    assert!(s["results"]["bad"]["error"].is_null(), "틀린 서식이 계산 오류가 되지 않는다");
    assert!(text(&s, "mat").is_some_and(|t| t.starts_with('[')), "서식 있는 행렬은 원소 글: {:?}", text(&s, "mat"));
    Ok(())
}

#[test]
fn regression_edit_updates_keep_the_format_of_the_changed_region() -> TestResult {
    let (mut docs, s) = opened("edit")?;
    let id = s["id"].as_str().ok_or("id")?.to_owned();
    let u = docs.apply(&id, &serde_json::json!({ "op": "set_source", "region": "fixed", "source": "b := 2 / 3" }))?;
    assert_eq!(u["results"]["fixed"]["text"], "0.667", "편집 응답의 결과도 서식을 따른다: {}", u["results"]);
    Ok(())
}
