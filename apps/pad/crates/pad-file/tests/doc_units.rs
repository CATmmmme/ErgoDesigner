//! 사용자 정의 단위계·환율표(W4-7): 편집 JSON(`set_currency`·`set_custom_units`)·저널 복구·저장 왕복(판 그대로)·결과 표시(`Looks`). 저장 자리는 meta `calc_options` 의 키 둘이다.
use pad_core::{Document, Engine, Value, apply_op};
use pad_file::looks::Looks;
use pad_file::opjson::parse_op;
use pad_file::{Journal, from_str, to_string};
use pad_units::UnitTable;
use serde_json::{Value as Json, json};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn base() -> Result<Document, Box<dyn Error>> {
    let text = r#"{"id":"d","meta":{"title":"t","format_version":{"major":1,"minor":7},"units_system":"SI"},
        "sections":[{"id":"s1","regions":[
            {"id":"m1","type":"math","source":"price := 2 USD"},
            {"id":"m2","type":"math","source":"f := 12000 N"},
            {"id":"m3","type":"math","source":"len := 0.25 m"}]}]}"#;
    Ok(from_str(text)?.0)
}

fn run(d: &mut Document, json: Json) -> TestResult {
    let (edit, _) = parse_op(d, &json, None).map_err(|e| e.msg)?;
    apply_op(d, edit)?;
    Ok(())
}

const CURRENCY: fn() -> Json = || json!({"op": "set_currency", "currency": {"base": "KRW", "rates": {"USD": 1350, "JPY": 9}}});
const CUSTOM: fn() -> Json = || json!({"op": "set_custom_units", "custom_units": {"name": "구조", "picks": ["mm", "kN", "MPa"]}});

#[test]
fn regression_ops_merge_into_calc_options_and_null_removes() -> TestResult {
    let mut d = base()?;
    run(&mut d, json!({"op": "set_calc_options", "tol": 0.01}))?;
    run(&mut d, CURRENCY())?;
    run(&mut d, CUSTOM())?;
    let o: Json = serde_json::from_str(&d.meta.calc_options)?;
    assert_eq!(o["tol"], 0.01, "다른 키는 그대로");
    assert_eq!(o["currency"]["rates"]["USD"], 1350);
    assert_eq!(o["custom_units"]["picks"], json!(["mm", "kN", "MPa"]));
    // 한 키만 바꾸면 다른 키는 그대로, null 이면 그 키만 지운다
    run(&mut d, json!({"op": "set_currency", "currency": {"base": "USD", "rates": {"KRW": 0.0007}}}))?;
    run(&mut d, json!({"op": "set_custom_units", "custom_units": null}))?;
    let o: Json = serde_json::from_str(&d.meta.calc_options)?;
    assert_eq!((&o["tol"], &o["currency"]["base"], o.get("custom_units")), (&json!(0.01), &json!("USD"), None));
    run(&mut d, json!({"op": "set_currency", "currency": null}))?;
    assert_eq!(d.meta.calc_options, r#"{"tol":0.01}"#);
    // 어긋난 편집은 거절: 없는 키·객체 아님·검사 실패
    for bad in [
        json!({"op": "set_currency"}),
        json!({"op": "set_currency", "currency": "KRW"}),
        json!({"op": "set_currency", "currency": {"base": "KRW", "rates": {"USD": 0}}}),
        json!({"op": "set_custom_units", "custom_units": []}),
        json!({"op": "set_custom_units", "custom_units": {"name": "x", "picks": ["mm", "cm"]}}),
    ] {
        let mut e = d.clone();
        assert!(run(&mut e, bad.clone()).is_err(), "{bad}");
        assert_eq!(e, d, "거절된 편집은 문서를 안 바꾼다: {bad}");
    }
    Ok(())
}

#[test]
fn regression_batch_defines_the_system_before_selecting_it() -> TestResult {
    let d = base()?;
    let batch = json!({"op": "batch", "ops": [CUSTOM(), {"op": "set_units_system", "system": "구조"}, CURRENCY()]});
    let (edit, _) = parse_op(&d, &batch, None).map_err(|e| e.msg)?;
    let mut e = d.clone();
    let undo = apply_op(&mut e, edit)?;
    assert_eq!(e.meta.units_system, "구조");
    apply_op(&mut e, undo)?;
    assert_eq!(e, d, "묶음 하나로 되돌려진다");
    // 정의 없이 이름만 고르면 거절
    let (edit, _) = parse_op(&d, &json!({"op": "set_units_system", "system": "구조"}), None).map_err(|e| e.msg)?;
    assert!(apply_op(&mut d.clone(), edit).is_err());
    Ok(())
}

#[test]
fn regression_roundtrip_keeps_the_file_version_and_old_documents_open() -> TestResult {
    let mut d = base()?;
    let before = to_string(&d)?;
    run(&mut d, CURRENCY())?;
    run(&mut d, CUSTOM())?;
    run(&mut d, json!({"op": "set_units_system", "system": "구조"}))?;
    let text = to_string(&d)?;
    let (back, warnings) = from_str(&text)?;
    assert_eq!(back, d);
    assert!(warnings.is_empty(), "{warnings:?}");
    let v: Json = serde_json::from_str(&text)?;
    assert_eq!(v["meta"]["calc_options"]["currency"]["base"], "KRW");
    assert_eq!(v["meta"]["calc_options"]["custom_units"]["name"], "구조");
    assert_eq!(v["meta"]["units_system"], "구조");
    assert!(v["meta"].get("currency").is_none(), "meta.currency 예약 자리는 건드리지 않는다");
    let old: Json = serde_json::from_str(&before)?;
    assert_eq!(v["meta"]["format_version"], old["meta"]["format_version"], "파일 판은 그대로");
    // 옛 문서(키 없음): 같은 계산·표시 — 환율표·사용자 단위계 없이도 열리고 화폐 단위는 환율 없음 오류
    let (old_doc, _) = from_str(&before)?;
    let mut engine = Engine::new(old_doc.clone());
    engine.recompute_all(&(), &UnitTable::builtin());
    assert!(engine.results().regions.get("m1").is_some_and(|e| e.value.is_error()));
    Ok(())
}

#[test]
fn regression_ops_survive_journal_recovery() -> TestResult {
    let dir = std::env::temp_dir().join(format!("pad-file-units-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("u.odpad.journal");
    let result = (|| -> TestResult {
        let mut d = base()?;
        let mut journal = Journal::start(&path, &d)?;
        for body in [CUSTOM(), CURRENCY(), json!({"op": "set_units_system", "system": "구조"})] {
            let (edit, _) = parse_op(&d, &body, None).map_err(|e| e.msg)?;
            apply_op(&mut d, edit.clone())?;
            journal.append(&[edit])?;
        }
        drop(journal);
        let rec = Journal::recover(&path)?.ok_or("저널이 없음")?;
        assert_eq!(rec.applied, 3);
        assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
        assert_eq!(rec.doc, d);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn shown(doc: &Document, region: &str) -> Result<(f64, String), Box<dyn Error>> {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc.clone());
    engine.recompute_all(&(), &units);
    let e = engine.results().regions.get(region).ok_or("결과 없음")?;
    let table = engine.units(&units);
    match Looks::of(doc).displayed(e, &table) {
        Some(e) => match e.display {
            Some(d) => match d.numeric {
                Value::Quantity { v, .. } => Ok((v, d.unit_text)),
                other => Err(format!("{other:?}").into()),
            },
            None => Err("표시 없음".into()),
        },
        None => Err("입힐 표시 없음".into()),
    }
}

#[test]
fn golden_results_show_in_the_custom_system_and_the_base_currency() -> TestResult {
    let mut d = base()?;
    run(&mut d, CURRENCY())?;
    // SI + 환율표: 화폐 결과만 기준 화폐로 보인다(2 USD = 2700 KRW), 다른 차원은 기존 SI 표시 그대로(입힐 것이 없음)
    assert_eq!(shown(&d, "m1")?, (2700.0, "KRW".to_string()));
    assert!(shown(&d, "m2").is_err() && shown(&d, "m3").is_err());
    // 사용자 단위계: 12000 N = 12 kN, 0.25 m = 250 mm
    run(&mut d, CUSTOM())?;
    run(&mut d, json!({"op": "set_units_system", "system": "구조"}))?;
    assert_eq!(shown(&d, "m2")?, (12.0, "kN".to_string()));
    assert_eq!(shown(&d, "m3")?, (250.0, "mm".to_string()));
    assert_eq!(shown(&d, "m1")?, (2700.0, "KRW".to_string()));
    // 기본 단위계(CGS)에서도 환율표는 화폐 축을 기준 화폐로 보인다
    run(&mut d, json!({"op": "set_units_system", "system": "CGS"}))?;
    assert_eq!(shown(&d, "m3")?, (25.0, "cm".to_string()));
    assert_eq!(shown(&d, "m1")?, (2700.0, "KRW".to_string()));
    Ok(())
}

#[test]
fn regression_plain_si_without_rates_adds_no_display() -> TestResult {
    let d = base()?;
    for r in ["m2", "m3"] {
        assert!(shown(&d, r).is_err(), "{r}: SI 기본은 기존 표시를 그대로 둔다");
    }
    let mut with_unknown = d.clone();
    with_unknown.meta.units_system = "정의없음".into();
    assert!(shown(&with_unknown, "m3").is_err(), "모르는 단위계 이름은 SI 와 같다");
    Ok(())
}
