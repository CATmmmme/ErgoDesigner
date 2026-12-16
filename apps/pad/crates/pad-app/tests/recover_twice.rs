//! 복구한 뒤 저장하지 않고 또 끝낸 문서의 복구 질문(2026-11-30 가상 머신): 복구는 저널을 복구한 문서를 바탕으로 다시 쓰므로 두 번째 질문의 op 수는 0이다 —
//! 질문이 "0개가 남아 있습니다" 라고 말하지 않게, 수가 0이면 `applied` 를 싣지 않고 복구 경고에도 개수를 쓰지 않는다.
use pad_app::Docs;
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "복구", "format_version": { "major": 1, "minor": 7 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "r1", "type": "math", "source": "a := 2 m" } ], "children": [] }
  ]
}
"#;

fn fresh(d: &Path) -> Result<Docs, Box<dyn StdError>> {
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    Ok(docs)
}

#[test]
fn regression_second_recovery_question_never_says_zero_edits() -> TestResult {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-recover-twice");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;

    let mut docs = fresh(&d)?;
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    docs.apply(&id, &serde_json::json!({ "op": "set_source", "region": "r1", "source": "1+2" }))?;
    drop(docs); // 확정하지 않은 채 끝남 — 저널만 남는다

    let mut again = fresh(&d)?;
    let first = again.open(&path)?["recover"].clone();
    assert!(first["applied"].as_u64().is_some_and(|n| n >= 1), "첫 질문은 실제 개수: {first}");
    let journal = first["journal"].as_str().ok_or("journal")?.to_owned();
    let summary = again.recover(&journal)?;
    assert!(summary["warnings"][0].as_str().is_some_and(|w| w.contains("개를")), "첫 복구 경고는 개수: {summary}");
    drop(again); // 복구만 하고 저장하지 않은 채 또 끝남

    let mut third = fresh(&d)?;
    let second = third.open(&path)?["recover"].clone();
    assert!(second.is_object(), "저널이 남아 있으니 또 묻는다: {second}");
    assert!(second["applied"].as_u64().is_none_or(|n| n > 0), "0개라고 하지 않는다: {second}");
    let journal = second["journal"].as_str().ok_or("journal")?.to_owned();
    let summary = third.recover(&journal)?;
    let warn = summary["warnings"][0].as_str().ok_or("경고")?;
    assert!(!warn.contains("0개"), "복구 경고도 0개라고 하지 않는다: {warn}");
    Ok(())
}
