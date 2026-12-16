//! 문서 설정 편집(SetDocSetting·SetResultFormat): 적용·역·검사·보호 무관·계산 옵션(TOL)이 엔진 값에 닿는지.
use pad_core::{DocSetting, Document, EditOp, Engine, Region, RegionBody, Section, SectionKind, Value, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn doc(sources: &[&str]) -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: sources
                .iter()
                .enumerate()
                .map(|(i, s)| Region { id: format!("m{}", i + 1), calc_on: true, body: RegionBody::Math { source: (*s).into() }, ..Default::default() })
                .collect(),
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn setting(setting: DocSetting, value: &str) -> EditOp {
    EditOp::SetDocSetting { setting, value: value.into() }
}

fn number(engine: &Engine, region: &str) -> Option<f64> {
    match &engine.results().regions.get(region)?.value {
        Value::Quantity { v, .. } => Some(*v),
        _ => None,
    }
}

#[test]
fn regression_each_setting_swaps_its_meta_slot_and_inverse_restores() -> TestResult {
    let mut d = doc(&["a := 1"]);
    for (s, value) in [
        (DocSetting::UnitsSystem, "USCS"),
        (DocSetting::CalcOptions, r#"{"tol":0.01,"future":1}"#),
        (DocSetting::HeaderFooter, r#"{"header":{"left":"{title}"},"first_page_different":true}"#),
    ] {
        let before = d.clone();
        let inverse = apply_op(&mut d, setting(s, value))?;
        assert_ne!(d, before, "{s:?}");
        assert_eq!(apply_op(&mut d, inverse)?, setting(s, value), "역의 역은 처음 op");
        assert_eq!(d, before, "{s:?}");
    }
    Ok(())
}

#[test]
fn regression_bad_settings_are_rejected_without_changing_the_document() {
    let mut d = doc(&["a := 1"]);
    let before = d.clone();
    for (s, value) in [
        (DocSetting::UnitsSystem, "MKS"),
        (DocSetting::CalcOptions, "[1]"),
        (DocSetting::CalcOptions, r#"{"tol":0}"#),
        (DocSetting::CalcOptions, r#"{"result_format":{"notation":"x"}}"#),
        (DocSetting::HeaderFooter, r#"{"header":5}"#),
        (DocSetting::HeaderFooter, "깨짐"),
    ] {
        assert!(apply_op(&mut d, setting(s, value)).is_err(), "{s:?} {value}");
    }
    assert_eq!(d, before);
}

#[test]
fn regression_result_format_edits_only_that_key_of_the_region_extra() -> TestResult {
    let mut d = doc(&["a := 1"]);
    d.sections[0].regions[0].extra = r#"{"future":true}"#.into();
    let fmt = r#"{"notation":"sci","digits":3}"#;
    let inverse = apply_op(&mut d, EditOp::SetResultFormat { region: "m1".into(), format: fmt.into() })?;
    assert_eq!(inverse, EditOp::SetResultFormat { region: "m1".into(), format: String::new() });
    let extra: serde_json::Value = serde_json::from_str(&d.sections[0].regions[0].extra)?;
    assert_eq!((extra["future"].as_bool(), extra["result_format"]["digits"].as_u64()), (Some(true), Some(3)));
    apply_op(&mut d, inverse)?;
    assert_eq!(d.sections[0].regions[0].extra, r#"{"future":true}"#);
    // 서식만 있던 영역은 지우면 extra 가 빈 글로 돌아온다.
    d.sections[0].regions[0].extra.clear();
    apply_op(&mut d, EditOp::SetResultFormat { region: "m1".into(), format: fmt.into() })?;
    apply_op(&mut d, EditOp::SetResultFormat { region: "m1".into(), format: String::new() })?;
    assert_eq!(d.sections[0].regions[0].extra, "");
    Ok(())
}

#[test]
fn regression_result_format_rejects_bad_text_missing_and_non_math_regions() {
    let mut d = doc(&["a := 1"]);
    d.sections[0].regions.push(Region { id: "t1".into(), body: RegionBody::Text(String::new()), ..Default::default() });
    let set = |region: &str, format: &str| EditOp::SetResultFormat { region: region.into(), format: format.into() };
    assert!(apply_op(&mut d, set("m1", r#"{"digits":99}"#)).is_err());
    assert!(apply_op(&mut d, set("m1", "x")).is_err());
    assert!(apply_op(&mut d, set("zz", "")).is_err());
    assert!(apply_op(&mut d, set("t1", r#"{"notation":"eng"}"#)).is_err());
}

#[test]
fn regression_tol_option_reaches_root_and_undo_restores_the_exact_value() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["r := root(x^2 - 2, x, 0, 2)", "k := TOL"]));
    engine.recompute_all(&(), &units);
    let exact = number(&engine, "m1").ok_or("root 결과 없음")?;
    assert!((exact - 2f64.sqrt()).abs() < 1e-9, "옵션 없으면 pad-num 기본 허용오차: {exact}");
    assert_eq!(number(&engine, "m2"), Some(0.001));

    engine.apply(setting(DocSetting::CalcOptions, r#"{"tol":0.1}"#), &(), &units)?;
    let loose = number(&engine, "m1").ok_or("root 결과 없음")?;
    assert!((loose - exact).abs() > 1e-6 && (loose - exact).abs() < 0.2, "TOL 0.1 이 근 허용오차로 쓰인다: {loose}");
    assert_eq!(number(&engine, "m2"), Some(0.1), "TOL 이름 읽기도 옵션 값");
    assert_eq!(engine.system_variables().iter().find(|v| v.name == "TOL").map(|v| v.default), Some(Some(0.1)));

    engine.undo(&(), &units);
    assert_eq!(number(&engine, "m1"), Some(exact));
    assert_eq!(number(&engine, "m2"), Some(0.001));
    Ok(())
}

#[test]
fn regression_document_tol_definition_wins_over_the_option() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["TOL := 0.5", "k := TOL"]));
    engine.apply(setting(DocSetting::CalcOptions, r#"{"tol":0.1}"#), &(), &units)?;
    assert_eq!(number(&engine, "m2"), Some(0.5), "문서의 TOL 정의가 이긴다");
    Ok(())
}

#[test]
fn regression_non_calc_settings_keep_results_and_manual_mode_does_not_go_stale() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2"]));
    engine.recompute_all(&(), &units);
    engine.set_manual(true, &(), &units);
    let results = engine.results().regions.clone();
    engine.apply(setting(DocSetting::UnitsSystem, "CGS"), &(), &units)?;
    engine.apply(setting(DocSetting::HeaderFooter, r#"{"enabled":false}"#), &(), &units)?;
    engine.apply(EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"eng"}"#.into() }, &(), &units)?;
    assert!(!engine.stale(), "표시 설정은 계산하지 않은 편집이 아니다");
    assert_eq!(&engine.results().regions, &results);
    engine.apply(setting(DocSetting::CalcOptions, r#"{"tol":0.01}"#), &(), &units)?;
    assert!(engine.stale(), "계산 옵션은 값에 닿으므로 수동 계산에선 쌓인다");
    Ok(())
}

/// 문서 설정도 없고 `TOL`·`CTOL` 정의도 없는 문서의 근·적분·미분 허용오차는 pad-num 기본값(문서 설정 도입 전과 같다) 그대로다.
/// (`TOL := 0.1` 을 문서가 정의하면 그 값을 쓰는 것은 뜻한 동작 — Mathcad 와 같다.)
#[test]
fn regression_without_tol_definition_or_option_numeric_functions_use_the_pad_num_defaults() -> TestResult {
    use pad_num::{Cancel, quad, roots};
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["r := root(x^2 - 2, x, 1.4, 2)", "g := root(x^2 - 2, x, 1.5)", "i := integrate(x^2, x, 0, 3)", "d := derivative(x^3, x, 2)", "CTOL := 0.5"]));
    engine.recompute_all(&(), &units);
    let root = roots::root_brent(|x| x * x - 2.0, 1.4, 2.0, roots::RootOpts::default(), Cancel::NONE)?;
    let guess = roots::root_guess(|x| x * x - 2.0, 1.5, roots::RootOpts::default(), Cancel::NONE)?;
    let integral = quad::integrate(&mut |x| Ok(x * x), 0.0, 3.0, quad::Method::default(), &quad::Opts::default())?.value;
    let slope = quad::derivative(&mut |x| Ok(x * x * x), 2.0, 1, &quad::DiffOpts::default())?.value;
    for (region, want) in [("m1", root), ("m2", guess), ("m3", integral), ("m4", slope)] {
        let got = number(&engine, region).ok_or("결과 없음")?;
        assert!((got - want).abs() <= 1e-12 * want.abs(), "{region}: {got} != {want}");
    }
    assert_eq!(number(&engine, "m1"), Some(root), "근은 허용오차가 다르면 값이 달라지므로 비트까지 같아야 한다");
    assert!((root - 2f64.sqrt()).abs() < 1e-11, "기본 근 허용오차 1e-12: {root}");
    Ok(())
}

/// 문서 기본 결과 서식·표시용 칸만 바꾸는 계산 옵션 편집은 값에 닿지 않는다 — 수동 계산 모드에서 낡음(stale)을 남기지 않는다.
#[test]
fn regression_calc_options_edit_that_keeps_tol_and_ctol_does_not_go_stale() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2"]));
    engine.recompute_all(&(), &units);
    engine.set_manual(true, &(), &units);
    engine.apply(setting(DocSetting::CalcOptions, r#"{"result_format":{"notation":"fixed","digits":2}}"#), &(), &units)?;
    assert!(!engine.stale(), "문서 기본 결과 서식은 표시만 바꾼다");
    engine.apply(setting(DocSetting::CalcOptions, r#"{"tol":0.01,"result_format":{"notation":"fixed","digits":2}}"#), &(), &units)?;
    assert!(engine.stale(), "TOL 이 바뀌면 값에 닿는다");
    engine.recompute_all(&(), &units);
    assert!(!engine.stale());
    engine.apply(setting(DocSetting::CalcOptions, r#"{"tol":0.01,"future":1}"#), &(), &units)?;
    assert!(!engine.stale(), "TOL·CTOL 이 그대로면(서식 지움·모르는 키) 낡지 않는다");
    engine.apply(setting(DocSetting::CalcOptions, r#"{"tol":0.01,"ctol":0.5}"#), &(), &units)?;
    assert!(engine.stale(), "CTOL 이 바뀌면 값에 닿는다");
    Ok(())
}

/// 대화상자는 저장을 `batch` 하나로 보낸다 — 안쪽이 전부 표시 편집이면 수동 계산 모드에서 낡음을 남기지 않고, 계산 편집이 하나라도 있으면 남긴다.
#[test]
fn regression_batch_of_display_settings_does_not_go_stale_in_manual_mode() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2"]));
    engine.recompute_all(&(), &units);
    engine.set_manual(true, &(), &units);
    let display = EditOp::Batch {
        ops: vec![setting(DocSetting::UnitsSystem, "CGS"), setting(DocSetting::HeaderFooter, r#"{"enabled":false}"#), EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"eng"}"#.into() }],
    };
    engine.apply(display, &(), &units)?;
    assert!(!engine.stale(), "표시 편집만 든 묶음은 계산하지 않은 편집이 아니다");
    let mixed = EditOp::Batch { ops: vec![setting(DocSetting::UnitsSystem, "USCS"), setting(DocSetting::CalcOptions, r#"{"tol":0.01}"#)] };
    engine.apply(mixed, &(), &units)?;
    assert!(engine.stale(), "묶음 안에 TOL 변경이 있으면 쌓인다");
    Ok(())
}

/// 수식 변경으로 낡음이 걸려 있을 때 표시만 바꾸는 편집은 보류 중인 수식을 계산하지 않고 낡음을 그대로 둔다(F9 에서만 계산).
#[test]
fn regression_display_edit_keeps_pending_formula_stale_until_calculate() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2"]));
    engine.recompute_all(&(), &units);
    engine.set_manual(true, &(), &units);
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "a := 10".into() }, &(), &units)?;
    assert!(engine.stale());
    engine.apply(setting(DocSetting::CalcOptions, r#"{"result_format":{"notation":"fixed","digits":2}}"#), &(), &units)?;
    engine.apply(EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"eng"}"#.into() }, &(), &units)?;
    engine.apply(EditOp::Batch { ops: vec![setting(DocSetting::UnitsSystem, "CGS")] }, &(), &units)?;
    assert!(engine.stale(), "표시 편집이 보류 중인 계산을 지우면 안 된다");
    assert_eq!(number(&engine, "m1"), Some(2.0), "F9 전에는 옛 값");
    engine.calculate_now(&(), &units);
    assert!(!engine.stale());
    assert_eq!(number(&engine, "m1"), Some(10.0));
    Ok(())
}

/// 계산해 둔 자동 계산 모드 엔진. 관찰점은 `Engine::last_dirty()` — 전체 재계산 길(`recompute` 의 일찍 끝냄 뒤)에서만 다시 매겨진다.
/// 처음 계산 뒤 값은 영역 수 2 이고, 이름이 같은 문서를 지문 재사용으로 다시 돌면 0 이 된다.
fn calculated() -> (Engine, UnitTable) {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2", "b := a * 3"]));
    engine.recompute_all(&(), &units);
    assert_eq!(engine.last_dirty(), 2, "관찰점 점검: 처음 계산은 두 영역 모두 새로 구한다");
    (engine, units)
}

fn display_batch() -> EditOp {
    EditOp::Batch {
        ops: vec![setting(DocSetting::UnitsSystem, "CGS"), setting(DocSetting::HeaderFooter, r#"{"enabled":false}"#), EditOp::SetResultFormat { region: "m1".into(), format: r#"{"notation":"eng"}"#.into() }],
    }
}

/// 자동 계산 모드에서 안쪽이 전부 표시 편집인 묶음은 재계산을 돌리지 않는다 — 전체 길을 탔다면 지문이 같아 `last_dirty` 가 0 으로 내려간다.
#[test]
fn regression_auto_mode_display_only_batch_does_not_recompute() -> TestResult {
    let (mut engine, units) = calculated();
    let results = engine.results().regions.clone();
    engine.apply(display_batch(), &(), &units)?;
    assert_eq!(engine.last_dirty(), 2, "표시 편집 묶음이 전체 재계산 길로 갔다");
    assert!(!engine.stale());
    assert_eq!(engine.results().regions, results);
    Ok(())
}

/// 대조: 자동 계산 모드에서 안쪽에 계산 편집(TOL 변경)이 하나라도 든 묶음은 재계산이 돌아 두 영역을 새로 구한다.
#[test]
fn regression_auto_mode_batch_with_calc_edit_recomputes() -> TestResult {
    let (mut engine, units) = calculated();
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "a := 2".into() }, &(), &units)?;
    assert_eq!(engine.last_dirty(), 0, "관찰점 점검: 값이 같은 재계산은 새로 구하는 영역이 없다");
    let mixed = EditOp::Batch { ops: vec![setting(DocSetting::UnitsSystem, "USCS"), setting(DocSetting::CalcOptions, r#"{"tol":0.01}"#)] };
    engine.apply(mixed, &(), &units)?;
    assert_eq!(engine.last_dirty(), 2, "계산 편집이 든 묶음은 재계산을 돌려야 한다");
    assert!(!engine.stale());
    Ok(())
}

/// 표시 편집 묶음이 중간에 실패하면 문서는 그대로이고 재계산도 돌지 않는다(`apply` 가 `after_edit` 전에 돌려준다).
#[test]
fn edge_auto_mode_failed_display_batch_rolls_back_without_recompute() -> TestResult {
    let (mut engine, units) = calculated();
    let (document, results, undo) = (engine.document().clone(), engine.results().regions.clone(), engine.can_undo());
    let failing = EditOp::Batch { ops: vec![setting(DocSetting::UnitsSystem, "CGS"), setting(DocSetting::UnitsSystem, "MKS")] };
    assert!(engine.apply(failing, &(), &units).is_err());
    assert_eq!(engine.last_dirty(), 2, "실패한 묶음이 재계산을 돌렸다");
    assert_eq!(engine.document(), &document, "전체가 되돌려져야 한다");
    assert_eq!(engine.results().regions, results);
    assert_eq!(engine.can_undo(), undo, "실패한 편집은 되돌리기 칸을 쌓지 않는다");
    Ok(())
}
