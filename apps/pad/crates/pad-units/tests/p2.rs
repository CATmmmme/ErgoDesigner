// 단위 P2(W4-7 X9): 복합 표기·단위계 전환·사용자 단위계·화폐 환율표·사용자 단위 순환.
use pad_units::{
    Axis, Compound, Dim, Meta, RateTable, UnitError, UnitSystem, UnitTable, convert, format_composite,
    from_unit, parse_composite, split_composite,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn close(a: f64, b: f64, rel: f64) {
    assert!((a - b).abs() <= rel * b.abs().max(1e-300), "{a} vs {b}");
}

fn rates() -> Result<UnitTable, UnitError> {
    let mut r = RateTable::new("KRW")?;
    r.set("USD", 1350.0)?;
    r.set("JPY", 9.0)?;
    let mut t = UnitTable::builtin();
    t.set_rates(&r)?;
    Ok(t)
}

// ---- 복합 단위 글 ----

#[test]
fn regression_compound_text_round_trips() -> TestResult {
    for text in ["kN·m/s²", "J/(kg·K)", "N·m", "m/s²", "kg·m^(1/2)", "1/s", "m²", "kg/(m·s²)"] {
        let c = Compound::parse(text)?;
        assert_eq!(c.to_string(), text, "{text}");
        assert_eq!(Compound::parse(&c.to_string())?, c);
    }
    // 다른 철자는 같은 구조로 읽혀 정규형으로 나온다.
    assert_eq!(Compound::parse("kN*m/s^2")?.to_string(), "kN·m/s²");
    assert_eq!(Compound::parse("m/s^2")?, Compound::parse("m·s⁻²")?);
    assert_eq!(Compound::parse("m·m")?.to_string(), "m²");
    assert_eq!(Compound::parse("m/m")?.factors.len(), 0);
    Ok(())
}

#[test]
fn regression_compound_resolves_to_si_factor_and_dim() -> TestResult {
    let t = UnitTable::builtin();
    // kN·m/s² = 1000 kg·m²/s⁴ (SI Brochure 9판 표 4: N = kg·m·s⁻²)
    let u = Compound::parse("kN·m/s²")?.resolve(&t)?;
    assert_eq!(u.factor, 1000.0);
    assert_eq!(u.dim, Dim::from_integers([2, 1, -4, 0, 0, 0, 0, 0]));
    // 단일 단위는 표의 단위 그대로(°C 오프셋 보존)
    assert_eq!(Compound::parse("°C")?.resolve(&t)?.offset, 273.15);
    // 계수: 4.184·J 로 kJ 환산 (NIST SP 811 B.8 cal_th = 4.184 J)
    assert_eq!(Compound::parse("4.184·J")?.resolve(&t)?.factor, 4.184);
    Ok(())
}

#[test]
fn edge_compound_syntax_errors() {
    let t = UnitTable::builtin();
    for bad in ["", "  ", "m·", "·m", "(m", "m)", "m^", "m^(1/0)", "m^(", "m^1.5"] {
        assert!(matches!(Compound::parse(bad), Err(UnitError::Syntax(_)) | Err(UnitError::InvalidExponent)), "{bad:?}");
    }
    assert!(matches!(Compound::parse(&"(".repeat(100)), Err(UnitError::Syntax(_))));
    assert!(matches!(Compound::parse(&"m".repeat(2000)), Err(UnitError::Syntax(_))));
    assert_eq!(Compound::parse("zzz").and_then(|c| c.resolve(&t)), Err(UnitError::UnknownUnit("zzz".into())));
}

// ---- 복합 표기(ft-in, deg-min-sec, hr-min-sec) ----

#[test]
fn golden_ft_in_hr_min_sec_deg_min_sec() -> TestResult {
    let t = UnitTable::builtin();
    let parts = |names: &[&str]| -> Result<Vec<_>, UnitError> {
        names.iter().map(|n| Compound::parse(n)?.resolve(&t)).collect()
    };
    // NIST SP 811 B.8: 1 ft = 0.3048 m, 1 in = 0.0254 m (정확) -> 4 ft 3 in = 1.2954 m
    let (si, meta, units) = parse_composite("4 ft 3 in", &t)?;
    close(si, 1.2954, 1e-12);
    let v = split_composite(si, &meta, &units)?;
    assert_eq!(v[0], 4.0);
    close(v[1], 3.0, 1e-12);
    assert_eq!(format_composite(&v, &units), "4 ft 3 in"); // 표시는 소수 10자리로 맺는다
    // hr-min-sec: 5400 s = 1 hr 30 min 0 s (SI Brochure 9판 표 8: h = 3600 s, min = 60 s)
    let hms = parts(&["hr", "min", "s"])?;
    let v = split_composite(5400.0, &Meta::linear(Dim::base(Axis::Time)), &hms)?;
    assert_eq!(v, vec![1.0, 30.0, 0.0]);
    // deg-min-sec: 30.5° = 30° 30′ 0″ (SI Brochure 9판 표 8: 1′ = (1/60)°, 1″ = (1/60)′)
    let dms = parts(&["deg", "arcmin", "arcsec"])?;
    let (rad, m, _) = parse_composite("30 deg 30 arcmin", &t)?;
    close(rad, 30.5_f64.to_radians(), 1e-12);
    let v = split_composite(rad, &m, &dms)?;
    assert_eq!(v[..2], [30.0, 30.0]);
    assert!(v[2].abs() < 1e-6);
    Ok(())
}

#[test]
fn regression_composite_round_trip_keeps_si_value() -> TestResult {
    let t = UnitTable::builtin();
    for text in ["4 ft 3 in", "1 hr 2 min 3 s", "-1 hr -30 min", "5 ft", "12 yd 2 ft 7.5 in"] {
        let (si, meta, units) = parse_composite(text, &t)?;
        let shown = format_composite(&split_composite(si, &meta, &units)?, &units);
        let (back, ..) = parse_composite(&shown, &t)?;
        close(back, si, 1e-12);
    }
    // 붙여 쓴 4ft 3in 도 읽는다
    close(parse_composite("4ft 3in", &t)?.0, 1.2954, 1e-12);
    Ok(())
}

#[test]
fn edge_composite_errors() {
    let t = UnitTable::builtin();
    assert!(matches!(parse_composite("", &t), Err(UnitError::Syntax(_))));
    assert!(matches!(parse_composite("4 ft 3", &t), Err(UnitError::Syntax(_))));
    assert!(matches!(parse_composite("ft", &t), Err(UnitError::Syntax(_))));
    assert_eq!(parse_composite("1 m 2 s", &t).map(|_| ()), Err(UnitError::DimensionMismatch));
    // 큰 단위부터
    assert!(matches!(parse_composite("3 in 4 ft", &t), Err(UnitError::Syntax(_))));
    // 온도 오프셋 단위는 복합 표기 불가
    assert_eq!(parse_composite("1 °C 2 °C", &t).map(|_| ()), Err(UnitError::AbsoluteTemperature));
    let k = Meta::linear(Dim::base(Axis::Temperature));
    assert!(split_composite(1.0, &k, &[]).is_err());
}

// ---- 단위계 전환 ----

#[test]
fn golden_system_display_matches_nist_b8() -> TestResult {
    let t = UnitTable::builtin();
    let force = Meta::linear(Dim::from_integers([1, 1, -2, 0, 0, 0, 0, 0]));
    let pressure = Meta::linear(Dim::from_integers([-1, 1, -2, 0, 0, 0, 0, 0]));
    let power = Meta::linear(Dim::from_integers([2, 1, -3, 0, 0, 0, 0, 0]));
    let uscs = UnitSystem::uscs();
    // NIST SP 811 B.8 (인쇄 자릿수): lbf 4.448 222 N, psi 6.894 757 E+03 Pa, hp(기계) 7.456 999 E+02 W
    let s = uscs.display(4.448_222, &force, &t)?;
    assert_eq!(s.unit_text, "lbf");
    close(s.value, 1.0, 1e-7);
    let s = uscs.display(6894.757, &pressure, &t)?;
    assert_eq!(s.unit_text, "psi");
    close(s.value, 1.0, 1e-7);
    let s = uscs.display(745.6999, &power, &t)?;
    assert_eq!(s.unit_text, "hp");
    close(s.value, 1.0, 1e-7);
    // CGS: dyne 1.0 E-05 N, erg 1.0 E-07 J
    let cgs = UnitSystem::cgs();
    close(cgs.display(1.0, &force, &t)?.value, 1e5, 1e-12);
    let energy = Meta::linear(Dim::from_integers([2, 1, -2, 0, 0, 0, 0, 0]));
    let s = cgs.display(1.0, &energy, &t)?;
    assert_eq!(s.unit_text, "erg");
    close(s.value, 1e7, 1e-12);
    Ok(())
}

#[test]
fn regression_system_switch_changes_display_only() -> TestResult {
    let t = UnitTable::builtin();
    let ft = t.lookup("ft")?;
    let (si, meta) = from_unit(10.0, ft)?;
    let before = (si, meta.clone());
    let a = UnitSystem::si().display(si, &meta, &t)?;
    assert_eq!((a.unit_text.as_str(), a.value), ("m", 3.048));
    let b = UnitSystem::uscs().display(si, &meta, &t)?;
    assert_eq!(b.unit_text, "ft");
    close(b.value, 10.0, 1e-12);
    let c = UnitSystem::cgs().display(si, &meta, &t)?;
    assert_eq!(c.unit_text, "cm");
    close(c.value, 304.8, 1e-12);
    assert_eq!(before, (si, meta)); // 내부 SI 값은 그대로
    Ok(())
}

#[test]
fn regression_system_derived_units_compose_from_base() -> TestResult {
    let t = UnitTable::builtin();
    // 가속도 9.80665 m/s²(NIST B.8 g_n): SI m/s², USCS ft/s², CGS cm/s²
    let acc = Meta::linear(Dim::from_integers([1, 0, -2, 0, 0, 0, 0, 0]));
    assert_eq!(UnitSystem::si().display(9.80665, &acc, &t)?.unit_text, "m/s²");
    let us = UnitSystem::uscs().display(9.80665, &acc, &t)?;
    assert_eq!(us.unit_text, "ft/s²");
    close(us.value, 9.80665 / 0.3048, 1e-12);
    assert_eq!(UnitSystem::cgs().display(9.80665, &acc, &t)?.unit_text, "cm/s²");
    // 무차원은 단위 글 없음
    assert_eq!(UnitSystem::si().display(2.0, &Meta::default(), &t)?.unit_text, "");
    // 온도: 절대(°C 값)는 USCS 에서 °F, 차이는 Δ°F
    let c = t.lookup("°C")?;
    let (si, meta) = from_unit(100.0, c)?;
    let s = UnitSystem::uscs().display(si, &meta, &t)?;
    assert_eq!(s.unit_text, "°F");
    close(s.value, 212.0, 1e-12);
    let d = t.lookup("Δ°C")?;
    let (si, meta) = from_unit(10.0, d)?;
    let s = UnitSystem::uscs().display(si, &meta, &t)?;
    assert_eq!(s.unit_text, "Δ°F");
    close(s.value, 18.0, 1e-12);
    Ok(())
}

#[test]
fn regression_frequency_period_picks_hz_or_rad_per_s() -> TestResult {
    let t = UnitTable::builtin();
    let (si, meta) = from_unit(60.0, t.lookup("rpm")?)?;
    let s = UnitSystem::si().display(si, &meta, &t)?;
    assert_eq!(s.unit_text, "rad/s");
    close(s.value, std::f64::consts::TAU, 1e-12);
    let (si, meta) = from_unit(5.0, t.lookup("Hz")?)?;
    assert_eq!(UnitSystem::si().display(si, &meta, &t)?.unit_text, "Hz");
    Ok(())
}

// ---- 사용자 단위계 ----

#[test]
fn regression_custom_system_overrides_base_and_derived() -> TestResult {
    let t = UnitTable::builtin();
    let sys = UnitSystem::custom("구조", &UnitSystem::si(), &["mm", "kN", "MPa"], &t)?;
    assert_eq!(sys.name(), "구조");
    let len = Meta::linear(Dim::base(Axis::Length));
    let s = sys.display(0.5, &len, &t)?;
    assert_eq!(s.unit_text, "mm");
    close(s.value, 500.0, 1e-12);
    let force = Meta::linear(Dim::from_integers([1, 1, -2, 0, 0, 0, 0, 0]));
    close(sys.display(2000.0, &force, &t)?.value, 2.0, 1e-12);
    let pressure = Meta::linear(Dim::from_integers([-1, 1, -2, 0, 0, 0, 0, 0]));
    let s = sys.display(2.5e6, &pressure, &t)?;
    assert_eq!((s.unit_text.as_str(), s.value), ("MPa", 2.5));
    // 고르지 않은 유도 차원은 바뀐 기본 단위로 조립(면적 mm²)
    let area = Meta::linear(Dim::from_integers([2, 0, 0, 0, 0, 0, 0, 0]));
    let s = sys.display(1e-4, &area, &t)?;
    assert_eq!(s.unit_text, "mm²");
    close(s.value, 100.0, 1e-12);
    // 부모 단위계는 그대로
    assert_eq!(UnitSystem::si().display(0.5, &len, &t)?.unit_text, "m");
    Ok(())
}

#[test]
fn edge_custom_system_errors() {
    let t = UnitTable::builtin();
    let si = UnitSystem::si();
    assert_eq!(UnitSystem::custom("x", &si, &["mm", "cm"], &t), Err(UnitError::DuplicateUnit("cm".into())));
    assert_eq!(UnitSystem::custom("x", &si, &["zzz"], &t), Err(UnitError::UnknownUnit("zzz".into())));
    assert!(matches!(UnitSystem::custom("x", &si, &["%"], &t), Err(UnitError::Syntax(_))));
    assert!(matches!(UnitSystem::custom("x", &si, &["m·"], &t), Err(UnitError::Syntax(_))));
}

// ---- 화폐 환율표 ----

#[test]
fn golden_currency_conversion_uses_document_rates() -> TestResult {
    let t = rates()?;
    // 문서 표(손 입력): 1 USD = 1350 KRW, 1 JPY = 9 KRW -> 1 USD = 150 JPY (환율은 시험용 값, 출처 아님)
    let usd = t.lookup("USD")?;
    close(convert(1.0, usd, t.lookup("KRW")?)?, 1350.0, 1e-12);
    close(convert(3.0, usd, t.lookup("JPY")?)?, 450.0, 1e-12);
    // 내부 값은 기준 화폐(KRW) 수량
    close(from_unit(2.0, usd)?.0, 2700.0, 1e-12);
    Ok(())
}

#[test]
fn regression_missing_rate_and_unknown_currency() -> TestResult {
    let t = rates()?; // EUR 환율 없음
    assert_eq!(t.lookup("EUR").map(|_| ()), Err(UnitError::MissingRate("EUR".into())));
    assert_eq!(t.lookup("GBP").map(|_| ()), Err(UnitError::UnknownUnit("GBP".into())));
    // 환율표를 아직 안 넣은 표도 같다
    assert_eq!(UnitTable::builtin().lookup("USD").map(|_| ()), Err(UnitError::MissingRate("USD".into())));
    // 다시 넣으면 이전 환율을 지우고 바꾼다
    let mut t = t;
    let mut r = RateTable::new("KRW")?;
    r.set("EUR", 1500.0)?;
    t.set_rates(&r)?;
    assert!(t.lookup("EUR").is_ok());
    assert_eq!(t.lookup("USD").map(|_| ()), Err(UnitError::MissingRate("USD".into())));
    Ok(())
}

#[test]
fn regression_currency_only_converts_to_currency() -> TestResult {
    let t = rates()?;
    let usd = t.lookup("USD")?;
    assert_eq!(convert(1.0, usd, t.lookup("m")?), Err(UnitError::DimensionMismatch));
    let (_, money) = from_unit(1.0, usd)?;
    let (_, len) = from_unit(1.0, t.lookup("m")?)?;
    assert_eq!(money.add(&len), Err(UnitError::DimensionMismatch));
    // 화폐 × 길이 는 새 차원이라 화폐로도 길이로도 환산되지 않는다
    let per = usd.checked_mul(t.lookup("m")?)?;
    assert_eq!(per.dim, Dim::from_integers([1, 0, 0, 0, 0, 0, 0, 1]));
    assert_eq!(convert(1.0, &per, usd), Err(UnitError::DimensionMismatch));
    assert_eq!(convert(1.0, &per, t.lookup("m")?), Err(UnitError::DimensionMismatch));
    // 단가 USD/m 는 KRW/m 로 환산된다
    let unit_price = Compound::parse("USD/m")?.resolve(&t)?;
    let krw_m = Compound::parse("KRW/m")?.resolve(&t)?;
    close(convert(2.0, &unit_price, &krw_m)?, 2700.0, 1e-12);
    Ok(())
}

#[test]
fn edge_rate_table_validation() {
    assert!(RateTable::new("GBP").is_err());
    let mut r = RateTable::new("KRW").unwrap();
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(r.set("USD", bad), Err(UnitError::InvalidFactor));
    }
    assert_eq!(r.set("KRW", 2.0), Err(UnitError::InvalidFactor)); // 기준 화폐는 1
    assert!(r.set("GBP", 1.0).is_err());
    assert_eq!(r.rate("KRW"), Some(1.0));
    assert_eq!(r.rate("USD"), None);
}

// ---- 사용자 단위 정의(순환) ----

#[test]
fn regression_define_all_order_independent() -> TestResult {
    let mut t = UnitTable::builtin();
    t.define_all(&[("big", "3·kn_m"), ("kn_m", "kN·m"), ("N_per_mm2", "N/mm²")])?;
    let u = t.lookup("big")?;
    assert_eq!(u.factor, 3000.0);
    assert_eq!(u.dim, Dim::from_integers([2, 1, -2, 0, 0, 0, 0, 0]));
    close(t.lookup("N_per_mm2")?.factor, 1e6, 1e-12);
    Ok(())
}

#[test]
fn regression_cyclic_user_units_are_errors_and_leave_table_unchanged() {
    let mut t = UnitTable::builtin();
    let n = t.len();
    assert!(matches!(t.define_all(&[("a", "b"), ("b", "a")]), Err(UnitError::CyclicDefinition(_))));
    assert!(matches!(t.define_all(&[("a", "2·a")]), Err(UnitError::CyclicDefinition(_))));
    assert!(matches!(t.define_all(&[("a", "b·m"), ("b", "c"), ("c", "a")]), Err(UnitError::CyclicDefinition(_))));
    // 깨진 정의가 섞이면 앞의 정상 정의도 들어가지 않는다
    assert_eq!(t.define_all(&[("ok1", "m"), ("bad", "zzz")]), Err(UnitError::UnknownUnit("zzz".into())));
    assert_eq!(t.len(), n);
}

#[test]
fn edge_define_all_duplicates() {
    let mut t = UnitTable::builtin();
    assert_eq!(t.define_all(&[("m", "ft")]), Err(UnitError::DuplicateUnit("m".into())));
    assert_eq!(t.define_all(&[("x", "m"), ("x", "ft")]), Err(UnitError::DuplicateUnit("x".into())));
    assert!(t.define_all(&[]).is_ok());
}

// ---- 결함 찾기 1회차(2026-11-20): `$` 별칭·화폐 축 글·계수 단위 ----

#[test]
fn regression_dollar_sign_is_a_usd_alias_when_a_rate_table_is_set() -> TestResult {
    let t = rates()?; // 기준 KRW, USD 1350
    close(convert(2.0, t.lookup("$")?, t.lookup("KRW")?)?, 2700.0, 1e-12);
    // 기준이 USD 면 $ 가 기준 화폐 자신이다
    let mut r = RateTable::new("USD")?;
    r.set("KRW", 0.00074)?;
    let mut u = UnitTable::builtin();
    u.set_rates(&r)?;
    close(from_unit(1.0, u.lookup("$")?)?.0, 1.0, 1e-12);
    // USD 가 기준도 표 안도 아니면 $ 는 환율 없음 오류
    let mut r = RateTable::new("KRW")?;
    r.set("JPY", 9.0)?;
    let mut u = UnitTable::builtin();
    u.set_rates(&r)?;
    assert_eq!(u.lookup("$").map(|_| ()), Err(UnitError::MissingRate("USD($)".into())));
    // 환율표를 다시 넣으면 `$` 도 새 표를 따른다
    let mut t = t;
    let mut r = RateTable::new("KRW")?;
    r.set("USD", 1400.0)?;
    t.set_rates(&r)?;
    close(from_unit(1.0, t.lookup("$")?)?.0, 1400.0, 1e-12);
    Ok(())
}

#[test]
fn regression_si_text_uses_the_rate_table_base_currency_name() -> TestResult {
    let money = Dim::base(Axis::Currency);
    assert_eq!(UnitTable::builtin().si_text(&money), "$");
    assert_eq!(rates()?.si_text(&money), "KRW");
    assert_eq!(rates()?.currency_symbol(), "KRW");
    // 단가(화폐/길이)도 같은 이름을 쓴다
    assert_eq!(rates()?.si_text(&money.checked_div(&Dim::base(Axis::Length))?), "KRW/m");
    assert_eq!(pad_units::si_unit_text(&Dim::base(Axis::Length), "KRW"), "m");
    Ok(())
}

#[test]
fn edge_custom_system_rejects_coefficient_units() {
    let t = UnitTable::builtin();
    let si = UnitSystem::si();
    // `2*mm` 처럼 계수가 붙은 단위는 차원의 표시 단위가 될 수 없다(결과를 그 계수로 나눠 읽게 되어 값이 어긋난다)
    assert!(matches!(UnitSystem::custom("x", &si, &["2*mm"], &t), Err(UnitError::Syntax(_))));
    assert!(UnitSystem::custom("x", &si, &["mm"], &t).is_ok());
}
