//! 영역 메모·태그(set_metadata, W6-8 X5 통합): 화면 편집 op → View 의 tags·memo → 되돌리기·다시 하기 → 저장 → 다시 열기, 보호 구역 거부.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "메모", "format_version": { "major": 1, "minor": 3 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "r1", "type": "math", "source": "a := 2 m" } ], "children": [] },
    { "id": "s2", "kind": "flow", "area": { "protected": true }, "regions": [ { "id": "r2", "type": "math", "source": "b := 3 m" } ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-metadata-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn op(region: &str, tags: &[&str], memo: &str) -> Value {
    json!({ "op": "set_metadata", "region": region, "tags": tags, "memo": memo })
}

fn view_of<'a>(v: &'a Value, region: &str) -> Option<&'a Value> {
    v["changed"].as_array()?.iter().find(|r| r["id"] == region)
}

#[test]
fn regression_set_metadata_updates_the_view_and_undoes_redoes() -> TestResult {
    let (mut docs, id, _) = opened("undo")?;
    let u = docs.apply(&id, &op("r1", &["검토", "승인 전"], "근거 확인"))?;
    let v = view_of(&u, "r1").ok_or("바뀐 영역 view 가 응답에 있어야 한다")?;
    assert_eq!((v["tags"].clone(), v["memo"].as_str()), (json!(["검토", "승인 전"]), Some("근거 확인")));
    assert_eq!((u["dirty"].as_bool(), u["can_undo"].as_bool()), (Some(true), Some(true)));
    let u = docs.undo(&id)?;
    let v = view_of(&u, "r1").ok_or("되돌린 view")?;
    assert_eq!((v["tags"].clone(), v["memo"].as_str(), u["dirty"].as_bool()), (json!([]), Some(""), Some(false)), "되돌리면 저장본과 같다");
    let u = docs.redo(&id)?;
    assert_eq!(view_of(&u, "r1").ok_or("다시 한 view")?["memo"], "근거 확인");
    Ok(())
}

#[test]
fn regression_metadata_survives_save_and_reopen() -> TestResult {
    let (mut docs, id, path) = opened("save")?;
    docs.apply(&id, &op("r1", &["검토"], "둘째 줄\n있음"))?;
    docs.save(&id)?;
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    let r1 = &raw["sections"][0]["regions"][0];
    assert_eq!((r1["tags"].clone(), r1["memo"].as_str()), (json!(["검토"]), Some("둘째 줄\n있음")), "저장 형식은 기존 tags·memo 키");
    let mut again = Docs::default();
    let reopened = again.open(&path)?;
    let r = reopened["regions"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == "r1")).ok_or("r1")?;
    assert_eq!((r["tags"].clone(), r["memo"].as_str()), (json!(["검토"]), Some("둘째 줄\n있음")));
    Ok(())
}

#[test]
fn edge_metadata_edit_without_save_is_recovered_from_the_journal() -> TestResult {
    let (mut docs, id, path) = opened("journal")?;
    docs.apply(&id, &op("r1", &["복구"], "저널 메모"))?;
    drop(docs); // 저장 없이 닫힘 — 저널만 남는다
    let mut again = Docs::default();
    again.set_data_dir(path.parent().ok_or("부모")?.join("data"));
    let q = again.open(&path)?;
    let journal = q["recover"]["journal"].as_str().ok_or("복구 질문이 와야 한다")?.to_owned();
    let recovered = again.recover(&journal)?;
    let r =recovered["regions"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == "r1")).ok_or("r1")?;
    assert_eq!((r["tags"].clone(), r["memo"].as_str()), (json!(["복구"]), Some("저널 메모")), "복구한 문서에 메모·태그가 있다");
    Ok(())
}

#[test]
fn edge_set_metadata_rejects_protected_sections_and_malformed_arguments() -> TestResult {
    let (mut docs, id, _) = opened("reject")?;
    let err = docs.apply(&id, &op("r2", &["a"], "b")).err().ok_or("보호 구역은 거절")?;
    assert!(err.contains("보호"), "{err}");
    for (bad, why) in [
        (json!({ "op": "set_metadata", "region": "r1", "tags": "문자열", "memo": "" }), "tags 가 배열이 아님"),
        (json!({ "op": "set_metadata", "region": "r1", "tags": [1], "memo": "" }), "태그가 글이 아님"),
        (json!({ "op": "set_metadata", "region": "r1", "tags": [] }), "memo 없음"),
        (json!({ "op": "set_metadata", "tags": [], "memo": "" }), "region 없음"),
    ] {
        assert!(docs.apply(&id, &bad).is_err(), "{why} 는 거절해야 한다");
    }
    assert_eq!(docs.summary_of(&id)?["dirty"], false, "거절된 편집은 문서를 바꾸지 않는다");
    Ok(())
}
