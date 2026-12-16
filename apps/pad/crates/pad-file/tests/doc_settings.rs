//! 문서 설정 op(단위계·계산 옵션·머리글/바닥글·결과 서식): 편집 JSON 해석·저널 복구·저장 왕복. 저장 키는 판 1.3 에 이미 있는 meta 키와 영역 `result_format` 뿐이다.
use pad_core::{DocSetting, Document, EditOp, Engine, apply_op};
use pad_file::opjson::parse_op;
use pad_file::{Journal, from_str, to_string};
use serde_json::{Value, json};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn base() -> Result<Document, Box<dyn Error>> {
    let text = r#"{"id":"d","meta":{"title":"t","format_version":{"major":1,"minor":7},"units_system":"SI"},
        "sections":[{"id":"s1","regions":[{"id":"m1","type":"math","source":"a := 2 m"}]}]}"#;
    Ok(from_str(text)?.0)
}

fn op(doc: &Document, json: Value) -> Result<EditOp, String> {
    parse_op(doc, &json, None).map(|(op, _)| op).map_err(|e| e.msg)
}

fn run(d: &mut Document, json: Value) -> TestResult {
    let edit = op(d, json)?;
    apply_op(d, edit)?;
    Ok(())
}

#[test]
fn regression_parse_op_builds_the_four_settings_edits() -> TestResult {
    let d = base()?;
    assert_eq!(op(&d, json!({"op": "set_units_system", "system": "USCS"}))?, EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "USCS".into() });
    assert_eq!(
        op(&d, json!({"op": "set_header_footer", "header_footer": {"header": {"left": "A"}}}))?,
        EditOp::SetDocSetting { setting: DocSetting::HeaderFooter, value: r#"{"header":{"left":"A"}}"#.into() }
    );
    assert_eq!(op(&d, json!({"op": "set_header_footer", "header_footer": null}))?, EditOp::SetDocSetting { setting: DocSetting::HeaderFooter, value: String::new() });
    assert_eq!(
        op(&d, json!({"op": "set_result_format", "region": "m1", "format": {"notation": "eng"}}))?,
        EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"eng"}"#.into() }
    );
    // 문서 기본 결과 서식·TOL 은 calc_options 한 칸에 합쳐진다 — 있는 키는 두고 말한 키만 바꾼다.
    let mut d = d;
    run(&mut d, json!({"op": "set_calc_options", "tol": 1e-6}))?;
    run(&mut d, json!({"op": "set_result_format", "format": {"notation": "sci", "digits": 3}}))?;
    run(&mut d, json!({"op": "set_calc_options", "ctol": 0.01}))?;
    let now: Value = serde_json::from_str(&d.meta.calc_options)?;
    assert_eq!((now["tol"].as_f64(), now["ctol"].as_f64(), now["result_format"]["digits"].as_u64()), (Some(1e-6), Some(0.01), Some(3)));
    run(&mut d, json!({"op": "set_calc_options", "tol": null, "ctol": null}))?;
    run(&mut d, json!({"op": "set_result_format", "format": null}))?;
    assert_eq!(d.meta.calc_options, "", "다 지우면 키 자체를 쓰지 않는다");
    Ok(())
}

#[test]
fn regression_parse_op_rejects_bad_shapes() -> TestResult {
    let d = base()?;
    for bad in [
        json!({"op": "set_units_system"}),
        json!({"op": "set_header_footer"}),
        json!({"op": "set_header_footer", "header_footer": 5}),
        json!({"op": "set_result_format"}),
        json!({"op": "set_result_format", "format": "x"}),
    ] {
        assert!(op(&d, bad.clone()).is_err(), "{bad}");
    }
    let mut d = d;
    d.meta.calc_options = "깨짐".into();
    assert!(op(&d, json!({"op": "set_calc_options", "tol": 0.1})).is_err(), "깨진 옛 원문과는 합치지 않는다");
    Ok(())
}

#[test]
fn regression_settings_survive_journal_recovery_and_undo_lines() -> TestResult {
    let dir = std::env::temp_dir().join(format!("pad-file-docset-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("a.odpad.journal");
    let result = (|| -> TestResult {
        let mut d = base()?;
        let mut journal = Journal::start(&path, &d)?;
        let ops = [
            EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "CGS".into() },
            EditOp::SetDocSetting { setting: DocSetting::CalcOptions, value: r#"{"tol":0.01}"#.into() },
            EditOp::SetDocSetting { setting: DocSetting::HeaderFooter, value: r#"{"first_page_different":true}"#.into() },
            EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"fraction"}"#.into() },
        ];
        for edit in ops {
            let inverse = apply_op(&mut d, edit.clone())?;
            journal.append(&[edit])?;
            journal.append(std::slice::from_ref(&inverse))?; // 되돌리기
            apply_op(&mut d, inverse)?;
        }
        journal.append(&[EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "USCS".into() }])?;
        drop(journal);
        let rec = Journal::recover(&path)?.ok_or("저널이 없음")?;
        assert_eq!(rec.applied, 9);
        assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
        assert_eq!(rec.doc.meta.units_system, "USCS");
        assert_eq!(rec.doc.meta.calc_options, "");
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[test]
fn regression_settings_roundtrip_through_the_file_without_new_keys() -> TestResult {
    let mut d = base()?;
    for edit in [
        EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "USCS".into() },
        EditOp::SetDocSetting { setting: DocSetting::CalcOptions, value: r#"{"tol":0.01,"result_format":{"notation":"sci","digits":4}}"#.into() },
        EditOp::SetDocSetting { setting: DocSetting::HeaderFooter, value: r#"{"header":{"left":"{title}"},"continuous":false}"#.into() },
        EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"eng"}"#.into() },
    ] {
        apply_op(&mut d, edit)?;
    }
    let text = to_string(&d)?;
    let (back, warnings) = from_str(&text)?;
    assert_eq!(back, d);
    assert!(warnings.is_empty(), "{warnings:?}");
    let v: Value = serde_json::from_str(&text)?;
    assert_eq!(v["meta"]["units_system"], "USCS");
    assert_eq!(v["meta"]["calc_options"]["tol"], 0.01);
    assert_eq!(v["meta"]["header_footer"]["header"]["left"], "{title}");
    assert_eq!(v["sections"][0]["regions"][0]["result_format"]["notation"], "eng");
    // 엔진도 같은 문서로 계산한다(옵션이 문서에 실려 와도 읽는다).
    let mut engine = Engine::new(back);
    engine.recompute_all(&(), &pad_units::UnitTable::builtin());
    assert!(engine.results().regions.contains_key("m1"));
    Ok(())
}

/// 문서 설정 op 는 옛 앱이 모르는 줄이라, 저널 머리 판이 옛 앱이 받는 가장 높은 판(7)보다 높아야 옛 앱이 복구를 거절하고 저널을 그대로 둔다
/// (옛 앱은 모르는 줄에서 재생을 멈추고 앞부분만으로 저널을 덮어써 뒤 편집을 잃는다).
#[test]
fn regression_journal_version_is_above_what_the_old_app_accepts() -> TestResult {
    let dir = std::env::temp_dir().join(format!("pad-file-jver-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("v.odpad.journal");
    let result = (|| -> TestResult {
        let mut journal = Journal::start(&path, &base()?)?;
        journal.append(&[EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "CGS".into() }])?;
        drop(journal);
        let text = std::fs::read_to_string(&path)?;
        let head: Value = serde_json::from_str(text.lines().next().ok_or("머리 줄 없음")?)?;
        assert!(head["journal"].as_u64().ok_or("판 없음")? > 7, "옛 앱 판 7 을 넘어야 한다: {}", head["journal"]);
        assert_eq!(Journal::recover(&path)?.ok_or("저널이 없음")?.applied, 1);
        // 이 앱도 자기보다 높은 판은 거절하고 파일은 그대로 둔다.
        let future = text.replacen(&head["journal"].to_string(), "99", 1);
        std::fs::write(&path, &future)?;
        assert!(Journal::recover(&path).is_err());
        assert_eq!(std::fs::read_to_string(&path)?, future);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

#[test]
fn regression_set_calc_options_rejects_keys_it_does_not_own() -> TestResult {
    let d = base()?;
    for bad in [
        json!({"op": "set_calc_options", "result_format": {"notation": "fixed", "digits": 2}}),
        json!({"op": "set_calc_options", "tol": 0.1, "typo": 1}),
    ] {
        let err = parse_op(&d, &bad, None).err().ok_or_else(|| format!("거절해야 한다: {bad}"))?;
        assert_eq!(err.code, "bad_ops", "{bad}");
    }
    Ok(())
}
