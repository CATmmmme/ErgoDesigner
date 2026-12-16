//! 기호 키워드 숨김(set_hide_keywords, W6-9 S7 통합): 화면 편집 op → View 의 latex_shown·label → 되돌리기 → 저장 → 다시 열기 → 저널 복구, 수식 아닌 영역 거부.
//! 계산 시험 없음 — 값은 바뀌지 않고 화면 글만 바뀐다(보조 파이썬 없이 돈다).
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "키워드", "format_version": { "major": 1, "minor": 7 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [
      { "id": "r1", "type": "math", "source": "x^2 - 4 -> solve, x" },
      { "id": "t1", "type": "text", "body": null }
    ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-hidekw-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn op(region: &str, on: bool) -> Value {
    json!({ "op": "set_hide_keywords", "region": region, "on": on })
}

fn changed<'a>(v: &'a Value, region: &str) -> Option<&'a Value> {
    v["changed"].as_array()?.iter().find(|r| r["id"] == region)
}

fn region<'a>(summary: &'a Value, id: &str) -> Option<&'a Value> {
    summary["regions"].as_array()?.iter().find(|r| r["id"] == id)
}

#[test]
fn regression_hide_keywords_adds_the_shown_latex_and_undoes() -> TestResult {
    let (mut docs, id, _) = opened("undo")?;
    let u = docs.apply(&id, &op("r1", true))?;
    let v = changed(&u, "r1").ok_or("바뀐 영역 view")?;
    let shown = v["latex_shown"].as_str().ok_or("latex_shown")?;
    assert!(!shown.contains("solve") && shown.contains("scriptstyle"), "{shown}");
    assert!(v["label"].as_str().is_some_and(|l| l.contains("solve")), "낭독 이름에는 키워드가 남는다: {}", v["label"]);
    assert!(v["latex"].as_str().is_some_and(|l| l.contains("solve")), "편집용 latex 는 그대로: {}", v["latex"]);
    assert_eq!(v["hide_keywords"], true, "단추 상태를 읽는 필드(P6)");
    let u = docs.undo(&id)?;
    let v = changed(&u, "r1").ok_or("되돌린 view")?;
    assert_eq!(v["hide_keywords"], false);
    assert!(v["latex_shown"].is_null() && v["label"].is_null(), "{v}");
    assert_eq!(u["dirty"].as_bool(), Some(false));
    Ok(())
}

#[test]
fn regression_hide_keywords_survives_save_and_journal_recovery() -> TestResult {
    let (mut docs, id, path) = opened("save")?;
    docs.apply(&id, &op("r1", true))?;
    docs.save(&id)?;
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(raw["sections"][0]["regions"][0]["show"], json!({ "keywords": false }), "저장 형식은 기존 show 키");
    let reopened = Docs::default().open(&path)?;
    assert!(region(&reopened, "r1").ok_or("r1")?["latex_shown"].is_string());

    let (mut docs, id, path) = opened("journal")?;
    docs.apply(&id, &op("r1", true))?;
    drop(docs); // 저장 없이 닫힘 — 저널만 남는다
    let mut again = Docs::default();
    again.set_data_dir(path.parent().ok_or("부모")?.join("data"));
    let journal = again.open(&path)?["recover"]["journal"].as_str().ok_or("복구 질문")?.to_owned();
    let recovered = again.recover(&journal)?;
    assert!(region(&recovered, "r1").ok_or("r1")?["latex_shown"].is_string(), "복구한 문서에도 숨김이 켜져 있다");
    Ok(())
}

#[test]
fn edge_hide_keywords_rejects_non_math_unknown_region_and_bad_flag() -> TestResult {
    let (mut docs, id, _) = opened("reject")?;
    assert!(docs.apply(&id, &op("t1", true)).is_err(), "글 영역은 거절");
    assert!(docs.apply(&id, &op("nope", true)).is_err(), "없는 영역은 거절");
    assert!(docs.apply(&id, &json!({ "op": "set_hide_keywords", "region": "r1", "on": "yes" })).is_err(), "on 이 불리언이 아님");
    Ok(())
}
