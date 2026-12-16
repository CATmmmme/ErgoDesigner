//! 사용자 정의 단위계·환율표(W4-7) 앱 길: 편집 응답의 `settings`(대화상자가 읽는다)·결과 글·환율 없음 오류·되돌리기·저장 왕복. 창·Tauri 런타임 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "단위", "format_version": { "major": 1, "minor": 7 }, "units_system": "SI" },
  "sections": [ { "id": "s1", "kind": "flow", "regions": [
    { "id": "price", "type": "math", "source": "p := 2 USD" },
    { "id": "euro", "type": "math", "source": "e := 5 EUR" },
    { "id": "force", "type": "math", "source": "F := 12000 N" },
    { "id": "len", "type": "math", "source": "L := 2 m" }
  ], "children": [] } ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-units-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn text<'a>(v: &'a Value, region: &str) -> Option<&'a str> {
    v["results"][region]["text"].as_str()
}

fn batch() -> Value {
    json!({ "op": "batch", "ops": [
        { "op": "set_custom_units", "custom_units": { "name": "구조", "picks": ["mm", "kN", "MPa"] } },
        { "op": "set_units_system", "system": "구조" },
        { "op": "set_currency", "currency": { "base": "KRW", "rates": { "USD": 1350 } } }] })
}

#[test]
fn golden_one_batch_sets_custom_units_and_rates_and_one_undo_restores_everything() -> TestResult {
    let (mut docs, id, _) = opened("batch")?;
    let before = docs.summary_of(&id)?;
    assert_eq!(text(&before, "len"), Some("2 (SI 단위)"));
    let euro = before["results"]["euro"].to_string();
    assert!(euro.contains("USD") || euro.contains("EUR"), "환율표 없을 때 화폐 단위는 오류: {euro}");
    let u = docs.apply(&id, &batch())?;
    let s = &u["settings"];
    assert_eq!((s["units_system"].as_str(), s["custom_units"]["name"].as_str(), s["currency"]["base"].as_str(), s["currency"]["rates"]["USD"].as_f64()), (Some("구조"), Some("구조"), Some("KRW"), Some(1350.0)), "{s}");
    assert_eq!(text(&u, "len"), Some("2000 mm"));
    assert_eq!(text(&u, "force"), Some("12 kN"));
    assert_eq!(text(&u, "price"), Some("2700 KRW"));
    // 환율이 없는 화폐(EUR)는 오류 그대로 — 조용히 1 로 치지 않는다
    assert!(u["results"]["euro"].to_string().contains("환율표에 EUR 환율이 없습니다"), "{}", u["results"]["euro"]);
    // 되돌리기 한 번이 세 칸을 모두 처음으로
    let u = docs.undo(&id)?;
    assert_eq!(u["settings"], before["settings"]);
    assert_eq!(text(&u, "len"), Some("2 (SI 단위)"));
    Ok(())
}

#[test]
fn regression_new_values_are_checked_and_a_rejected_edit_changes_nothing() -> TestResult {
    let (mut docs, id, _) = opened("reject")?;
    let before = docs.summary_of(&id)?;
    for bad in [
        json!({ "op": "set_currency", "currency": { "base": "KRW", "rates": { "USD": 0 } } }),
        json!({ "op": "set_currency", "currency": { "base": "GBP" } }),
        json!({ "op": "set_custom_units", "custom_units": { "name": "x", "picks": ["mm", "cm"] } }),
        json!({ "op": "set_units_system", "system": "구조" }),
    ] {
        assert!(docs.apply(&id, &bad).is_err(), "{bad}");
    }
    assert_eq!(docs.summary_of(&id)?["settings"], before["settings"]);
    Ok(())
}

#[test]
fn regression_saved_file_reopens_with_the_same_settings_and_results() -> TestResult {
    let (mut docs, id, path) = opened("save")?;
    docs.apply(&id, &batch())?;
    docs.save(&id)?;
    let saved: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(saved["meta"]["units_system"], "구조");
    assert_eq!(saved["meta"]["calc_options"]["currency"]["rates"]["USD"], 1350);
    assert_eq!(saved["meta"]["calc_options"]["custom_units"]["picks"], json!(["mm", "kN", "MPa"]));
    let mut again = Docs::default();
    let id2 = again.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let s = again.summary_of(&id2)?;
    assert_eq!(text(&s, "len"), Some("2000 mm"));
    assert_eq!(text(&s, "price"), Some("2700 KRW"));
    assert_eq!(s["settings"]["currency"]["base"], "KRW");
    Ok(())
}
