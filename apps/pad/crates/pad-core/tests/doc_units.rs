//! 문서 환율표(`calc_options.currency`)와 사용자 단위계(`calc_options.custom_units`, W4-7): 환산·없는 환율 오류·재계산·표시 단위계·검사.
//! 기대값은 손으로 푼 값이다: 1 USD = 1350 KRW, 1 JPY = 9 KRW(시험용 값, 출처 아님), 1 kN = 1000 N = 1e-3 MN, 1 MPa = 1e6 Pa.
use pad_core::{DocSetting, Document, EditOp, Engine, Evaluation, Region, RegionBody, Section, SectionKind, Value, apply_op, settings};
use pad_units::{Axis, Dim, Meta, UnitTable};
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

const RATES: &str = r#"{"currency":{"base":"KRW","rates":{"USD":1350,"JPY":9}}}"#;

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

fn options(value: &str) -> EditOp {
    EditOp::SetDocSetting { setting: DocSetting::CalcOptions, value: value.into() }
}

fn value(engine: &Engine, region: &str) -> Option<Value> {
    Some(engine.results().regions.get(region)?.value.clone())
}

fn number(engine: &Engine, region: &str) -> Option<f64> {
    match value(engine, region)? {
        Value::Quantity { v, .. } => Some(v),
        _ => None,
    }
}

fn error_msg(e: &Evaluation) -> Option<&str> {
    match &e.value {
        Value::Error { msg, .. } => Some(msg),
        _ => None,
    }
}

#[test]
fn golden_currency_units_convert_through_the_document_rate_table() -> TestResult {
    let units = UnitTable::builtin();
    let mut d = doc(&["a := 3 USD", "b := a / (1 JPY)", "c := 5 KRW + 1 USD"]);
    d.meta.calc_options = RATES.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    // 내부 값은 기준 화폐(KRW) 수량: 3 USD = 4050 KRW
    assert_eq!(number(&engine, "m1"), Some(4050.0));
    // 4050 KRW / 9 KRW = 450
    assert_eq!(number(&engine, "m2"), Some(450.0));
    assert_eq!(number(&engine, "m3"), Some(1355.0));
    Ok(())
}

#[test]
fn regression_missing_rate_is_an_error_not_one() -> TestResult {
    let units = UnitTable::builtin();
    // 환율표 없음, 표에 없는 화폐(EUR)
    for calc_options in ["", RATES] {
        let mut d = doc(&["e := 5 EUR", "u := 5 USD"]);
        d.meta.calc_options = calc_options.into();
        let mut engine = Engine::new(d);
        engine.recompute_all(&(), &units);
        let e = engine.results().regions.get("m1").ok_or("결과 없음")?;
        assert!(error_msg(e).is_some_and(|m| m.contains("환율표에 EUR 환율이 없습니다")), "{:?}", e.value);
        let u = engine.results().regions.get("m2").ok_or("결과 없음")?;
        if calc_options.is_empty() {
            assert!(error_msg(u).is_some_and(|m| m.contains("환율표에 USD 환율이 없습니다")), "{:?}", u.value);
        } else {
            assert_eq!(number(&engine, "m2"), Some(6750.0));
        }
    }
    Ok(())
}

#[test]
fn regression_editing_the_rate_table_recomputes_and_undo_restores() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2 USD", "k := 7"]));
    engine.apply(options(RATES), &(), &units)?;
    assert_eq!(number(&engine, "m1"), Some(2700.0));
    // 환율만 바꿔도(TOL·CTOL 은 그대로) 모든 영역이 다시 돈다
    engine.apply(options(r#"{"currency":{"base":"KRW","rates":{"USD":1400}}}"#), &(), &units)?;
    assert_eq!(number(&engine, "m1"), Some(2800.0));
    // 환율 표에서 USD 를 빼면 오류로 돌아간다
    engine.apply(options(r#"{"currency":{"base":"KRW"}}"#), &(), &units)?;
    assert!(engine.results().regions.get("m1").and_then(error_msg).is_some_and(|m| m.contains("USD")));
    engine.undo(&(), &units);
    engine.undo(&(), &units);
    assert_eq!(number(&engine, "m1"), Some(2700.0));
    assert_eq!(number(&engine, "m2"), Some(7.0));
    // 기준 화폐를 바꾸면 내부 값의 단위가 바뀐다: base USD, 1 KRW = 0.001 USD -> 2 USD 는 2
    engine.apply(options(r#"{"currency":{"base":"USD","rates":{"KRW":0.001}}}"#), &(), &units)?;
    assert_eq!(number(&engine, "m1"), Some(2.0));
    Ok(())
}

#[test]
fn regression_currency_does_not_mix_with_other_dimensions() -> TestResult {
    let units = UnitTable::builtin();
    let mut d = doc(&["a := 2 USD + 1 m", "p := 3 USD / (2 m)"]);
    d.meta.calc_options = RATES.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    assert!(engine.results().regions.get("m1").is_some_and(|e| e.value.is_error()), "화폐 + 길이는 차원 오류");
    // 단가는 기준 화폐 수량 / m: 3 USD / 2 m = 4050 / 2
    assert_eq!(number(&engine, "m2"), Some(2025.0));
    Ok(())
}

fn custom(units_system: &str, calc_options: &str) -> Document {
    let mut d = doc(&[]);
    d.meta.units_system = units_system.into();
    d.meta.calc_options = calc_options.into();
    d
}

const STRUCT: &str = r#"{"custom_units":{"name":"구조","parent":"SI","picks":["mm","kN","MPa"]}}"#;

#[test]
fn golden_custom_unit_system_displays_the_picked_units() -> TestResult {
    let table = UnitTable::builtin();
    let system = settings::display_system(&custom("구조", STRUCT));
    assert_eq!(system.name(), "구조");
    let length = Meta { dim: Dim::base(Axis::Length), ..Meta::default() };
    let shown = system.display(0.25, &length, &table)?;
    assert_eq!((shown.value, shown.unit_text.as_str()), (250.0, "mm"));
    // 힘 = kg·m/s²: 12 kN 은 12000 N
    let force = Meta { dim: Dim::from_integers([1, 1, -2, 0, 0, 0, 0, 0]), ..Meta::default() };
    let shown = system.display(12000.0, &force, &table)?;
    assert_eq!((shown.value, shown.unit_text.as_str()), (12.0, "kN"));
    // 압력 = N/m²: 3.5 MPa 은 3.5e6 Pa
    let pressure = Meta { dim: Dim::from_integers([-1, 1, -2, 0, 0, 0, 0, 0]), ..Meta::default() };
    let shown = system.display(3.5e6, &pressure, &table)?;
    assert_eq!((shown.value, shown.unit_text.as_str()), (3.5, "MPa"));
    // 고르지 않은 차원(질량)은 바탕(SI) 그대로
    let mass = Meta { dim: Dim::base(Axis::Mass), ..Meta::default() };
    assert_eq!(system.display(2.0, &mass, &table)?.unit_text, "kg");
    Ok(())
}

#[test]
fn regression_display_system_falls_back_and_follows_the_base_currency() {
    let si = pad_units::UnitSystem::si();
    assert_eq!(settings::display_system(&custom("", "")), si);
    assert_eq!(settings::display_system(&custom("USCS", "")), pad_units::UnitSystem::uscs());
    // 정의가 없는 이름·어긋난 정의는 SI(문서는 열린다)
    assert_eq!(settings::display_system(&custom("구조", "")), si);
    assert_eq!(settings::display_system(&custom("구조", r#"{"custom_units":{"name":"구조","picks":["zzz"]}}"#)), si);
    // 환율표가 있으면 화폐 축이 기준 화폐로 보인다
    let with_rates = settings::display_system(&custom("SI", RATES));
    assert_eq!(with_rates, si.clone().with_currency("KRW"));
    assert_ne!(with_rates, si);
}

#[test]
fn regression_new_settings_are_checked_but_old_values_load() -> TestResult {
    for bad in [
        r#"{"currency":"KRW"}"#,
        r#"{"currency":{"rates":{"USD":1}}}"#,
        r#"{"currency":{"base":"GBP"}}"#,
        r#"{"currency":{"base":"KRW","rates":{"USD":0}}}"#,
        r#"{"currency":{"base":"KRW","rates":{"USD":-3}}}"#,
        r#"{"currency":{"base":"KRW","rates":{"USD":"x"}}}"#,
        r#"{"currency":{"base":"KRW","rates":{"GBP":1}}}"#,
        r#"{"currency":{"base":"KRW","rates":{"KRW":2}}}"#,
        r#"{"currency":{"base":"KRW","rates":[1]}}"#,
        r#"{"custom_units":{"name":"SI","picks":[]}}"#,
        r#"{"custom_units":{"name":"","picks":[]}}"#,
        r#"{"custom_units":{"name":"x","parent":"MKS","picks":[]}}"#,
        r#"{"custom_units":{"name":"x","picks":["mm","cm"]}}"#,
        r#"{"custom_units":{"name":"x","picks":["zzz"]}}"#,
        r#"{"custom_units":{"name":"x","picks":[1]}}"#,
        r#"{"custom_units":{"name":"x"}}"#,
        r#"{"custom_units":"x"}"#,
    ] {
        assert!(settings::check_calc_options(bad).is_err(), "{bad}");
        assert!(apply_op(&mut Document::default(), options(bad)).is_err(), "{bad}");
    }
    assert!(settings::check_calc_options(&format!("{{{}}}", &RATES[1..RATES.len() - 1])).is_ok());
    assert!(settings::check_calc_options(STRUCT).is_ok());
    // 옛 문서에 어긋난 값이 있어도 읽고 계산한다: 환율표 없음으로 본다
    let units = UnitTable::builtin();
    let mut d = doc(&["a := 1 m"]);
    d.meta.calc_options = r#"{"currency":"KRW","tol":0.01}"#.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    assert_eq!(number(&engine, "m1"), Some(1.0));
    Ok(())
}

#[test]
fn regression_units_system_name_must_be_a_document_custom_system() -> TestResult {
    let mut d = Document::default();
    let name = |setting: &str| EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: setting.into() };
    assert!(apply_op(&mut d, name("구조")).is_err(), "정의 없는 이름");
    // 정의를 먼저 넣으면 고를 수 있고, 되돌리면 원래 값으로 돌아온다
    let undo_options = apply_op(&mut d, options(STRUCT))?;
    let undo_name = apply_op(&mut d, name("구조"))?;
    assert_eq!(d.meta.units_system, "구조");
    apply_op(&mut d, undo_name)?;
    apply_op(&mut d, undo_options)?;
    assert_eq!(d.meta.units_system, "");
    assert_eq!(d.meta.calc_options, "");
    // 묶음은 앞 편집이 정의를 넣은 뒤 이름을 고른다
    let batch = EditOp::Batch { ops: vec![options(STRUCT), name("구조")] };
    apply_op(&mut d, batch)?;
    assert_eq!(d.meta.units_system, "구조");
    Ok(())
}

#[test]
fn regression_system_settings_stay_display_only_without_rate_change() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(&["a := 2 m", "b := 3 m"]));
    engine.recompute_all(&(), &units);
    assert_eq!(engine.last_dirty(), 2);
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "a := 4 m".into() }, &(), &units)?;
    assert_eq!(engine.last_dirty(), 1);
    engine.apply(options(STRUCT), &(), &units)?;
    assert_eq!(engine.last_dirty(), 1, "사용자 단위계 편집은 재계산하지 않는다");
    let both = format!("{{{},{}}}", &RATES[1..RATES.len() - 1], &STRUCT[1..STRUCT.len() - 1]);
    engine.apply(options(&both), &(), &units)?;
    assert_eq!(engine.last_dirty(), 2, "환율표가 바뀌면 모든 영역을 다시 계산한다");
    Ok(())
}

// ---- 결함 찾기 1회차 고침(2026-11-20) ----

fn error_code(engine: &Engine, region: &str) -> Option<String> {
    match &engine.results().regions.get(region)?.value {
        Value::Error { code, .. } => Some(code.clone()),
        _ => None,
    }
}

/// M1: 환율표가 있는 문서에서 `$` 는 USD 의 별칭이다 `[AI 제안 2026-11-20]` — 기준 화폐 1 이 아니다. USD 환율이 없으면 `missing_rate`.
#[test]
fn regression_dollar_sign_is_a_usd_alias_when_the_document_has_a_rate_table() -> TestResult {
    let units = UnitTable::builtin();
    let mut d = doc(&["d := 5 $", "p := 2 USD", "q := p / (1 $)", "r := 3 $ + 1 KRW"]);
    d.meta.calc_options = RATES.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    assert_eq!(number(&engine, "m1"), Some(6750.0), "5 $ = 5 USD = 6750 KRW");
    assert_eq!(number(&engine, "m3"), Some(2.0), "2 USD / 1 $ = 2");
    assert_eq!(number(&engine, "m4"), Some(4051.0));
    // USD 환율이 표에 없으면 `$` 도 환율 없음(조용히 1 로 치지 않는다)
    let mut d = doc(&["d := 5 $", "k := 5 KRW"]);
    d.meta.calc_options = r#"{"currency":{"base":"KRW","rates":{"JPY":9}}}"#.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    assert_eq!(error_code(&engine, "m1").as_deref(), Some("missing_rate"));
    assert_eq!(number(&engine, "m2"), Some(5.0));
    // 기준 화폐가 USD 이면 `$` = 기준 화폐 1
    let mut d = doc(&["d := 5 $"]);
    d.meta.calc_options = r#"{"currency":{"base":"USD","rates":{"KRW":0.001}}}"#.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    assert_eq!(number(&engine, "m1"), Some(5.0));
    // 환율표가 없는 옛 문서의 `$` 는 그대로(추상 화폐 1)
    let mut engine = Engine::new(doc(&["d := 5 $", "e := d + 1 $"]));
    engine.recompute_all(&(), &units);
    assert_eq!(number(&engine, "m2"), Some(6.0));
    Ok(())
}

/// M2: 환율표가 있으면 화폐 축의 기본 단위 글은 `$` 가 아니라 기준 화폐 이름이다 — 대입 단계·값 고정이 같은 한 곳(`UnitTable::si_text`)에서 글을 낸다.
#[test]
fn regression_base_unit_text_of_currency_is_the_document_base_currency() -> TestResult {
    let units = UnitTable::builtin();
    let mut d = doc(&["a := 2 USD", "b := a * 3"]);
    d.meta.calc_options = RATES.into();
    if let Some(r) = d.sections[0].regions.get_mut(1) {
        r.show_steps = true;
    }
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    let steps = engine.results().regions.get("m2").and_then(|e| e.steps.clone()).ok_or("대입 단계 없음")?;
    assert!(steps.contains("2700 KRW") && !steps.contains('$'), "{steps}");
    match engine.capture_op("m1")? {
        EditOp::SetSource { source, .. } => assert!(source.contains("2700 KRW") && !source.contains('$'), "{source}"),
        other => return Err(format!("값 고정 편집이 아님: {other:?}").into()),
    }
    // 환율표가 없는 문서는 기준과 같은 `$`
    let mut plain = Engine::new(doc(&["a := 2 $"]));
    plain.recompute_all(&(), &units);
    match plain.capture_op("m1")? {
        EditOp::SetSource { source, .. } => assert!(source.contains("2 $"), "{source}"),
        other => return Err(format!("값 고정 편집이 아님: {other:?}").into()),
    }
    assert_eq!(UnitTable::builtin().si_text(&Dim::base(Axis::Currency)), "$");
    Ok(())
}

/// L1: 지금 고른 사용자 단위계의 정의를 지우거나 이름을 바꾸는 편집은 거절한다(units_system 이 허공을 가리키지 않게). 다른 단위계를 고른 뒤에는 지울 수 있다.
#[test]
fn regression_cannot_remove_or_rename_the_selected_custom_system() -> TestResult {
    let mut d = Document::default();
    apply_op(&mut d, options(STRUCT))?;
    apply_op(&mut d, EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "구조".into() })?;
    let before = d.clone();
    assert!(apply_op(&mut d, options("")).is_err(), "정의 지우기");
    assert!(apply_op(&mut d, options(r#"{"custom_units":{"name":"구조2","picks":["mm"]}}"#)).is_err(), "이름 바꾸기");
    assert_eq!(d, before, "거절된 편집은 문서를 바꾸지 않는다");
    // 같은 이름으로 단위 목록만 바꾸는 것은 된다
    apply_op(&mut d, options(r#"{"custom_units":{"name":"구조","picks":["cm"]}}"#))?;
    // 다른 단위계를 먼저 고르면 지울 수 있다
    apply_op(&mut d, EditOp::SetDocSetting { setting: DocSetting::UnitsSystem, value: "SI".into() })?;
    apply_op(&mut d, options(""))?;
    Ok(())
}

/// L9: 예전에 모르는 키로 들어 있던 모양 다른 `currency`·`custom_units` 가 다른 계산 옵션 편집을 막지 않는다. 그 키를 고치는 편집에는 검사가 걸린다.
#[test]
fn regression_old_malformed_unit_keys_do_not_block_other_calc_option_edits() -> TestResult {
    let mut d = Document::default();
    d.meta.calc_options = r#"{"currency":"KRW","custom_units":[1],"tol":0.01}"#.into();
    apply_op(&mut d, options(r#"{"currency":"KRW","custom_units":[1],"tol":0.02}"#))?;
    assert!(apply_op(&mut d, options(r#"{"currency":"USD","custom_units":[1],"tol":0.02}"#)).is_err(), "그 키를 고치는 편집은 검사");
    // 지우는 편집은 통과
    apply_op(&mut d, options(r#"{"tol":0.02}"#))?;
    Ok(())
}

/// L3·L5: 환율 오류 글은 단위 정의 문구가 아니라 환율 말이고, 아주 작거나 큰 수는 받지 않는다.
#[test]
fn regression_rate_error_messages_and_range() {
    let why = |opts: &str| settings::check_calc_options(opts).err().unwrap_or_default();
    assert!(why(r#"{"currency":{"base":"KRW","rates":{"KRW":2}}}"#).contains("기준 화폐 KRW 환율은 1"));
    assert!(why(r#"{"currency":{"base":"KRW","rates":{"USD":0}}}"#).contains("USD 환율은"));
    assert!(why(r#"{"currency":{"base":"KRW","rates":{"USD":-3}}}"#).contains("USD 환율은"));
    assert!(why(r#"{"currency":{"base":"KRW","rates":{"USD":1e-320}}}"#).contains("1e-9 이상 1e9 이하"));
    assert!(why(r#"{"currency":{"base":"KRW","rates":{"USD":1e12}}}"#).contains("1e-9 이상 1e9 이하"));
    assert!(why(r#"{"currency":{"base":"KRW","rates":{"GBP":1}}}"#).contains("GBP 는 지원하지 않는 화폐"));
    for bad in [r#"{"currency":{"base":"KRW","rates":{"USD":0}}}"#, r#"{"currency":{"base":"KRW","rates":{"KRW":2}}}"#] {
        assert!(!why(bad).contains("단위 배율"), "{}", why(bad));
    }
}

/// L4: 표에 없는 화폐가 `to` 대상이어도 오류 code 는 `missing_rate` 다.
#[test]
fn regression_missing_rate_code_in_unit_position() -> TestResult {
    let units = UnitTable::builtin();
    let mut d = doc(&["p := 2 USD", "x := p to EUR", "y := 5 EUR"]);
    d.meta.calc_options = RATES.into();
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &units);
    assert_eq!(error_code(&engine, "m2").as_deref(), Some("missing_rate"));
    assert_eq!(error_code(&engine, "m3").as_deref(), Some("missing_rate"));
    Ok(())
}

/// L2: 계수가 붙은 단위(`2*mm`)는 사용자 단위계에 넣을 수 없다 — 결과를 그 계수로 나눠 읽어 값이 어긋나던 길.
#[test]
fn regression_custom_system_rejects_coefficient_picks() {
    let mut d = Document::default();
    let err = apply_op(&mut d, options(r#"{"custom_units":{"name":"구조","picks":["2*mm"]}}"#)).err().map(|e| e.to_string());
    assert!(err.is_some_and(|m| m.contains("계수")), "계수 붙은 단위는 거절");
    assert!(apply_op(&mut d, options(r#"{"custom_units":{"name":"구조","picks":["mm"]}}"#)).is_ok());
}
