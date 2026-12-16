//! 문서 스타일(set_styles, W7-10 X4b 통합): 화면 편집 op → 응답·요약의 meta_styles → 되돌리기·다시 하기 → 저장 → 다시 열기 → 저널 복구, 깨진 값 거절.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "스타일", "format_version": { "major": 1, "minor": 7 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "r1", "type": "math", "source": "a := 2 m" } ], "children": [] }
  ]
}
"#;

const STYLES: &str = r#"{"version":1,"text":[{"name":"강조","size":16}],"rules":{"kind":{"text":"강조"},"region":{}}}"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-styles-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn op(styles: &str) -> Value {
    json!({ "op": "set_styles", "styles": styles })
}

#[test]
fn regression_set_styles_reaches_response_and_summary_and_undoes_redoes() -> TestResult {
    let (mut docs, id, path) = opened("undo")?;
    assert_eq!(docs.summary_of(&id)?["meta_styles"], "", "스타일 없는 문서는 빈 글");
    let u = docs.apply(&id, &op(STYLES))?;
    assert_eq!((u["meta_styles"].as_str(), u["dirty"].as_bool(), u["can_undo"].as_bool()), (Some(STYLES), Some(true), Some(true)));
    assert_eq!(docs.summary_of(&id)?["meta_styles"], STYLES, "탭을 바꿔 돌아와도 그 문서의 스타일");
    let u = docs.undo(&id)?;
    assert_eq!((u["meta_styles"].as_str(), u["dirty"].as_bool()), (Some(""), Some(false)), "되돌리면 저장본과 같다");
    let u = docs.redo(&id)?;
    assert_eq!(u["meta_styles"], STYLES);
    docs.save(&id)?;
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(raw["meta"]["styles"], serde_json::from_str::<Value>(STYLES)?, "저장 형식은 기존 meta.styles 키");
    assert_eq!(Docs::default().open(&path)?["meta_styles"], STYLES);
    Ok(())
}

#[test]
fn regression_set_styles_survives_journal_recovery() -> TestResult {
    let (mut docs, id, path) = opened("journal")?;
    docs.apply(&id, &op(STYLES))?;
    drop(docs); // 저장 없이 닫힘 — 저널만 남는다
    let mut again = Docs::default();
    again.set_data_dir(path.parent().ok_or("부모")?.join("data"));
    let journal = again.open(&path)?["recover"]["journal"].as_str().ok_or("복구 질문")?.to_owned();
    assert_eq!(again.recover(&journal)?["meta_styles"], STYLES, "복구한 문서에도 스타일이 있다");
    Ok(())
}

#[test]
fn edge_set_styles_rejects_bad_arguments_and_values_without_change() -> TestResult {
    let (mut docs, id, _) = opened("bad")?;
    docs.apply(&id, &op(STYLES))?;
    for (bad, why) in [
        (json!({ "op": "set_styles" }), "styles 없음"),
        (json!({ "op": "set_styles", "styles": { "a": 1 } }), "글이 아님"),
        (op("{"), "깨진 JSON"),
        (op("[1]"), "객체가 아님"),
        (op(&format!(r#"{{"x":"{}"}}"#, "가".repeat(pad_core::MAX_STYLES_BYTES))), "상한 초과"),
    ] {
        assert!(docs.apply(&id, &bad).is_err(), "{why}");
        assert_eq!(docs.summary_of(&id)?["meta_styles"], STYLES, "{why}: 거절 뒤 문서 불변");
    }
    Ok(())
}
