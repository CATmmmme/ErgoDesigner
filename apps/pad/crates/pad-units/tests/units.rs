use pad_units::{
    Affine, Axis, Dim, Meta, Period, Ratio, ScalarOp, Unit, UnitError, UnitTable, convert,
    exponent, from_unit, scale_period, to_unit,
};
use proptest::prelude::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn user_absolute_zero_kelvin_and_meta_value_boundaries() -> TestResult {
    let t = UnitTable::builtin();
    let c = t.lookup("°C")?;
    let k = t.lookup("K")?;
    let d = t.lookup("Δ°C")?;
    assert_eq!(from_unit(-300.0, c), Err(UnitError::AbsoluteTemperature));
    assert_eq!(from_unit(-1.0, k), Err(UnitError::AbsoluteTemperature));
    assert_eq!(from_unit(-273.15, c)?.0, 0.0);
    assert_eq!(from_unit(-300.0, d)?.0, -300.0);
    assert_eq!(
        c.meta().sub(&k.meta())?.validate_value(-6.85),
        Err(UnitError::AbsoluteTemperature)
    );
    assert!(d.meta().validate_value(-6.85).is_ok());
    assert!(k.meta().compare(&c.meta()).is_ok());
    assert!(c.meta().compare(&k.meta()).is_ok());
    assert_eq!(k.meta().sub(&c.meta())?.affine, Affine::Interval);
    assert_eq!(c.meta().sub(&k.meta())?.affine, Affine::AbsTemp);
    assert_eq!(k.meta().add(&c.meta())?.affine, Affine::AbsTemp);
    assert_eq!(
        to_unit(-1.0, &c.meta(), k),
        Err(UnitError::AbsoluteTemperature)
    );
    Ok(())
}

fn small_dim() -> impl Strategy<Value = Dim> {
    prop::array::uniform8((-12_i32..=12, 1_i32..=12)).prop_filter_map("정규 유리수", |pairs| {
        let mut exponents = [Ratio::from_integer(0); 8];
        for (dst, (n, d)) in exponents.iter_mut().zip(pairs) {
            *dst = exponent(n, d).ok()?;
        }
        Dim::new(exponents).ok()
    })
}

fn ulps(a: f64, b: f64) -> u64 {
    a.abs().to_bits().abs_diff(b.abs().to_bits())
}

proptest! {
    #[test]
    fn property_dimension_group(a in small_dim(), b in small_dim(), c in small_dim()) {
        prop_assert_eq!(a.checked_mul(&Dim::default())?, a.clone());
        prop_assert_eq!(a.checked_div(&a)?, Dim::default());
        prop_assert_eq!(a.checked_mul(&b)?, b.checked_mul(&a)?);
        prop_assert_eq!(a.checked_mul(&b)?.checked_mul(&c)?, a.checked_mul(&b.checked_mul(&c)?)?);
        prop_assert_eq!(a.checked_mul(&b)?.checked_div(&b)?, a);
    }

    #[test]
    fn property_rational_normalization(n in -1000_i32..=1000, d in 1_i32..=1000, k in 1_i32..=1000) {
        let l = Dim::base(Axis::Length);
        prop_assert_eq!(l.checked_pow(exponent(n*k, d*k)?)?, l.checked_pow(exponent(n,d)?)?);
        prop_assert_eq!(l.checked_pow(exponent(1,2)?)?.checked_pow(exponent(2,1)?)?, l);
    }

    #[test]
    fn property_round_trip(x in -1e100_f64..1e100, a in any::<usize>(), b in any::<usize>()) {
        let table = UnitTable::builtin();
        let units: Vec<_> = table.iter().map(|(_,u)|u).filter(|u| u.affine == Affine::None).collect();
        let u = units[a % units.len()];
        let targets: Vec<_> = units.into_iter().filter(|v|u.meta().conversion(&v.meta()).is_ok()).collect();
        let v = targets[b % targets.len()];
        // [사용자 2026-11-04] 음의 절대 K는 왕복 입력이 아니라 오류다.
        if u.dim == Dim::base(Axis::Temperature) && x < 0.0 {
            prop_assert_eq!(convert(x,u,v), Err(UnitError::AbsoluteTemperature));
            return Ok(());
        }
        let y = convert(x,u,v)?;
        let z = convert(y,v,u)?;
        // 왕복은 곱·나눗셈 4회(n=4). 오프셋 없는 정상수 범위에서 1 ulp × n.
        prop_assert!(ulps(x,z) <= 4, "x={x}, z={z}, ulps={}", ulps(x,z));
    }

    #[test]
    fn property_absolute_addition_rejected(x in -200.0_f64..1000.0, y in -200.0_f64..1000.0) {
        let table = UnitTable::builtin();
        let (_, a) = from_unit(x, table.lookup("°C")?)?;
        let (_, b) = from_unit(y, table.lookup("°F")?)?;
        prop_assert_eq!(a.add(&b), Err(UnitError::AbsoluteTemperature));
        prop_assert_eq!(a.sub(&b)?.affine, Affine::Interval);
    }

    #[test]
    fn property_period_conversion(x in -1e8_f64..1e8) {
        let table = UnitTable::builtin();
        let (hz, rpm, rad) = (table.lookup("Hz")?, table.lookup("rpm")?, table.lookup("rad/s")?);
        for target in [rpm,rad] {
            prop_assert_eq!(convert(x,hz,target), Err(UnitError::PeriodMismatch));
            prop_assert_eq!(convert(x,target,hz), Err(UnitError::PeriodMismatch));
            prop_assert_eq!(hz.meta().add(&target.meta()), Err(UnitError::PeriodMismatch));
            prop_assert_eq!(hz.meta().sub(&target.meta()), Err(UnitError::PeriodMismatch));
            prop_assert_eq!(hz.meta().compare(&target.meta()), Err(UnitError::PeriodMismatch));
        }
        prop_assert_eq!(convert(x,rpm,rad)?, x * (std::f64::consts::TAU/60.0));
    }
}

#[test]
fn golden_frequency_definitions() -> TestResult {
    let t = UnitTable::builtin();
    let (rpm, rad, hz) = (t.lookup("rpm")?, t.lookup("rad/s")?, t.lookup("Hz")?);
    // 1500 rev/min × 2π rad/rev ÷ 60 s/min = 50π rad/s. 정답은 정의식.
    let expected = 50.0 * std::f64::consts::PI;
    assert!((convert(1500.0, rpm, rad)? - expected).abs() <= f64::EPSILON * expected);
    let (f, meta) = from_unit(50.0, hz)?;
    let omega = f * std::f64::consts::TAU;
    let angle = meta.scale(std::f64::consts::TAU, ScalarOp::Mul)?;
    // ω = 2πf = 100π rad/s.
    assert_eq!(to_unit(omega, &angle, rad)?, 100.0 * std::f64::consts::PI);
    let unmarked = Unit::linear(
        "inverse_second",
        1.0,
        Dim::from_integers([0, 0, -1, 0, 0, 0, 0, 0]),
    )?;
    assert_eq!(convert(10.0, &unmarked, rad)?, 10.0);
    // 리더 2026-11-08: 표지 없음과 표지의 합은 섞임이라 Lost, 단위 변환은 값의 표지를 그대로 둔다.
    assert_eq!(unmarked.meta().add(&hz.meta())?.period, Period::Lost);
    assert_eq!(rad.meta().add(&unmarked.meta())?.period, Period::Lost);
    assert_eq!(
        unmarked.meta().conversion(&rad.meta())?.period,
        Period::None
    );
    assert!(UnitError::PeriodMismatch.to_string().contains("2π"));
    Ok(())
}

#[test]
fn regression_period_scale_is_one_exact_operation() -> TestResult {
    let t = UnitTable::builtin();
    let hz = t.lookup("Hz")?.meta();
    let angle = hz.scale(std::f64::consts::TAU, ScalarOp::Mul)?;
    assert_eq!(angle.period, Period::Angle);
    assert_eq!(angle.scale(std::f64::consts::TAU, ScalarOp::Div)?, hz);
    for x in [
        2.0,
        std::f64::consts::PI,
        -std::f64::consts::TAU,
        std::f64::consts::TAU.next_up(),
    ] {
        assert_eq!(scale_period(Period::Cycle, x, ScalarOp::Mul), Period::Cycle);
    }
    assert_eq!(
        hz.scale(2.0, ScalarOp::Mul)?
            .scale(std::f64::consts::PI, ScalarOp::Mul)?
            .period,
        Period::Cycle
    );
    assert_eq!(hz.mul(&Meta::default())?.period, Period::Cycle);
    assert_eq!(Meta::default().mul(&hz)?.period, Period::Cycle);
    assert_eq!(hz.div(&Meta::default())?.period, Period::Cycle);
    // 사용자 2026-11-08: 차원이 바뀌면 표지 없음이 아니라 Lost
    assert_eq!(Meta::default().div(&hz)?.period, Period::Lost);
    assert_eq!(
        hz.mul(&Meta::linear(Dim::base(Axis::Length)))?.period,
        Period::Lost
    );
    assert_eq!(hz.div(&hz)?.period, Period::None);
    assert_eq!(hz.pow(exponent(1, 1)?)?.period, Period::Cycle);
    assert_eq!(hz.pow(exponent(2, 1)?)?.period, Period::Lost); // 리더 2026-11-08 오염 규칙
    let tau = Unit::linear("tau", std::f64::consts::TAU, Dim::default())?;
    let hz_unit = t.lookup("Hz")?;
    let omega = tau.checked_mul(hz_unit)?;
    assert_eq!(omega.period, Period::Angle);
    assert_eq!(hz_unit.checked_mul(&tau)?.period, Period::Angle);
    assert_eq!(omega.checked_div(&tau)?.period, Period::Cycle);
    let two = Unit::linear("two", 2.0, Dim::default())?;
    let pi = Unit::linear("pi", std::f64::consts::PI, Dim::default())?;
    assert_eq!(
        two.checked_mul(hz_unit)?.checked_mul(&pi)?.period,
        Period::Cycle
    );
    Ok(())
}

#[test]
fn regression_conversion_uses_definition_product() -> TestResult {
    let t = UnitTable::builtin();
    // Python Fraction(x)*Fraction(TAU/60)를 정확히 계산해 f64로 반올림한 독립 기준.
    // 이 PC의 GNU mul_add(x, factor, 0)는 이 사례에서 1 ulp 다른 값을 내므로 회귀로 보존한다.
    assert_eq!(
        convert(18460307.842521444, t.lookup("rpm")?, t.lookup("rad/s")?)?,
        1933158.9167023804
    );
    Ok(())
}

#[test]
fn golden_temperature_offsets_and_operations() -> TestResult {
    let t = UnitTable::builtin();
    let (c, f, k, dc, df) = (
        t.lookup("°C")?,
        t.lookup("°F")?,
        t.lookup("K")?,
        t.lookup("Δ°C")?,
        t.lookup("Δ°F")?,
    );
    assert_eq!(convert(0.0, c, k)?, 273.15);
    assert!((convert(32.0, f, c)?).abs() < 1e-13);
    assert!((convert(212.0, f, c)? - 100.0).abs() < 1e-13);
    // 두 SI 오프셋(약 273 K, 255 K)의 소거 오차를 각 1 ulp씩 허용한 전방 오차 한계.
    let offset_error = (c.offset.next_up() - c.offset + f.offset.next_up() - f.offset) / f.factor;
    assert!((convert(-40.0, c, f)? + 40.0).abs() <= offset_error);
    assert_eq!(convert(9.0, df, dc)?, 5.0);
    let (si, abs) = from_unit(50.0, c)?;
    assert_eq!(si, 323.15);
    let delta = dc.meta();
    assert_eq!(abs.add(&abs), Err(UnitError::AbsoluteTemperature));
    assert_eq!(abs.sub(&abs)?, delta);
    assert_eq!(abs.add(&delta)?, abs);
    assert_eq!(delta.add(&abs)?, abs);
    assert_eq!(abs.sub(&delta)?, abs);
    assert_eq!(delta.sub(&abs), Err(UnitError::AbsoluteTemperature));
    assert_eq!(abs.compare(&delta), Err(UnitError::AbsoluteTemperature));
    assert_eq!(
        abs.mul(&Meta::default()),
        Err(UnitError::AbsoluteTemperature)
    );
    assert_eq!(
        abs.div(&Meta::default()),
        Err(UnitError::AbsoluteTemperature)
    );
    assert_eq!(
        abs.scale(1.0, ScalarOp::Mul),
        Err(UnitError::AbsoluteTemperature)
    );
    assert_eq!(
        abs.pow(exponent(1, 1)?),
        Err(UnitError::AbsoluteTemperature)
    );
    assert_eq!(to_unit(si, &abs, k)?, si);
    assert_eq!(abs.conversion(&k.meta())?.affine, Affine::AbsTemp);
    assert_eq!(c.checked_mul(k), Err(UnitError::AbsoluteTemperature));
    Ok(())
}

#[test]
fn regression_temperature_interval_conversion_and_kelvin() -> TestResult {
    let t = UnitTable::builtin();
    let (c, f, dc, df, k) = (
        t.lookup("°C")?,
        t.lookup("°F")?,
        t.lookup("Δ°C")?,
        t.lookup("Δ°F")?,
        t.lookup("K")?,
    );
    for interval in [dc, df] {
        let (_, meta) = from_unit(10.0, interval)?;
        assert_eq!(meta.affine, Affine::Interval);
        for absolute in [c, f] {
            assert_eq!(
                convert(10.0, interval, absolute),
                Err(UnitError::TemperatureKindMismatch)
            );
            assert_eq!(
                convert(20.0, absolute, interval),
                Err(UnitError::TemperatureKindMismatch)
            );
        }
        assert_eq!(meta.conversion(&k.meta())?.affine, Affine::Interval);
    }
    assert_eq!(k.meta().affine, Affine::None);
    assert_eq!(convert(20.0, c, k)?, 293.15);
    assert!((convert(300.0, k, c)? - 26.85).abs() < 1e-12);
    assert_eq!(convert(10.0, dc, k)?, 10.0);
    assert_eq!(convert(10.0, k, dc)?, 10.0);
    assert_eq!(convert(10.0, dc, df)?, 18.0);
    let (hot, hot_meta) = from_unit(30.0, c)?;
    let (cold, cold_meta) = from_unit(20.0, c)?;
    let diff = hot_meta.sub(&cold_meta)?;
    assert_eq!(diff.affine, Affine::Interval);
    assert_eq!(to_unit(hot - cold, &diff, dc)?, 10.0);
    assert_eq!(
        to_unit(hot - cold, &diff, c),
        Err(UnitError::TemperatureKindMismatch)
    );
    assert_eq!(
        diff.scale(2.0, ScalarOp::Mul)?.conversion(&c.meta()),
        Err(UnitError::TemperatureKindMismatch)
    );
    let message = UnitError::TemperatureKindMismatch.to_string();
    assert!(message.contains("온도 차이") && message.contains("절대 온도"));
    Ok(())
}

#[test]
fn edge_interval_arithmetic_preserves_only_temperature_dimension() -> TestResult {
    let t = UnitTable::builtin();
    let interval = t.lookup("Δ°C")?.meta();
    let absolute = t.lookup("°C")?.meta();
    let kelvin = t.lookup("K")?.meta();
    let scalar = Meta::default();
    let length = t.lookup("m")?.meta();
    for rhs in [&interval, &kelvin] {
        assert_eq!(interval.add(rhs)?, interval);
        assert_eq!(rhs.add(&interval)?, interval);
        assert_eq!(interval.sub(rhs)?, interval);
        assert_eq!(rhs.sub(&interval)?, interval);
        assert_eq!(absolute.add(rhs)?, absolute);
        assert_eq!(rhs.add(&absolute)?, absolute);
        assert_eq!(absolute.sub(rhs)?, absolute);
        // [사용자 2026-11-04] 왼쪽 K는 절대, Δ°C는 차이다.
        if rhs.affine == Affine::None {
            assert_eq!(rhs.sub(&absolute)?, interval);
        } else {
            assert_eq!(rhs.sub(&absolute), Err(UnitError::AbsoluteTemperature));
        }
    }
    assert_eq!(interval.mul(&scalar)?, interval);
    assert_eq!(scalar.mul(&interval)?, interval);
    assert_eq!(interval.div(&scalar)?, interval);
    for op in [ScalarOp::Mul, ScalarOp::Div] {
        assert_eq!(interval.scale(2.0, op)?, interval);
    }
    assert_eq!(interval.pow(exponent(1, 1)?)?, interval);
    for changed in [
        interval.mul(&length)?,
        length.mul(&interval)?,
        interval.div(&length)?,
        length.div(&interval)?,
        scalar.div(&interval)?,
        interval.mul(&interval)?,
        interval.div(&interval)?,
        interval.pow(exponent(2, 1)?)?,
        interval.pow(exponent(0, 1)?)?,
        interval.pow(exponent(-1, 1)?)?,
    ] {
        assert_eq!(changed.affine, Affine::None);
        changed.validate()?;
    }
    let invalid = Meta {
        affine: Affine::Interval,
        ..length
    };
    assert_eq!(invalid.validate(), Err(UnitError::InvalidMeta));
    let mut offset_interval = t.lookup("Δ°C")?.clone();
    offset_interval.offset = 1.0;
    assert_eq!(offset_interval.validate(), Err(UnitError::InvalidFactor));
    // 단위 식과 사용자 별칭을 지나도 차이 표지가 남고 복합 차원에서는 사라진다.
    let one = Unit::linear("1", 1.0, Dim::default())?;
    let dc = t.lookup("Δ°C")?;
    assert_eq!(dc.checked_mul(&one)?.affine, Affine::Interval);
    assert_eq!(dc.checked_div(&one)?.affine, Affine::Interval);
    assert_eq!(dc.checked_pow(exponent(1, 1)?)?.affine, Affine::Interval);
    assert_eq!(dc.checked_div(t.lookup("m")?)?.affine, Affine::None);
    let mut aliases = t.clone();
    aliases.define("temperature_difference", dc.clone())?;
    assert_eq!(
        convert(
            10.0,
            aliases.lookup("temperature_difference")?,
            t.lookup("°C")?
        ),
        Err(UnitError::TemperatureKindMismatch)
    );
    Ok(())
}

#[test]
fn golden_added_units_and_spelling_aliases() -> TestResult {
    let t = UnitTable::builtin();
    // NIST SP811 B.8와 SI Brochure 9판 v4.01 표 8의 원문 정의값.
    for (name, factor, dimension) in [
        ("ha", 1e4, [2, 0, 0, 0, 0, 0, 0, 0]),
        ("au", 149_597_870_700.0, [1, 0, 0, 0, 0, 0, 0, 0]),
        ("eV", 1.602_176_634e-19, [2, 1, -2, 0, 0, 0, 0, 0]),
        ("Da", 1.660_539_068_92e-27, [0, 1, 0, 0, 0, 0, 0, 0]),
        ("tonne", 1000.0, [0, 1, 0, 0, 0, 0, 0, 0]),
        ("bar", 1e5, [-1, 1, -2, 0, 0, 0, 0, 0]),
        ("mbar", 100.0, [-1, 1, -2, 0, 0, 0, 0, 0]),
        ("atm", 101_325.0, [-1, 1, -2, 0, 0, 0, 0, 0]),
        ("kgf", 9.80665, [1, 1, -2, 0, 0, 0, 0, 0]),
        ("Wh", 3600.0, [2, 1, -2, 0, 0, 0, 0, 0]),
        ("kWh", 3.6e6, [2, 1, -2, 0, 0, 0, 0, 0]),
        ("cal", 4.184, [2, 1, -2, 0, 0, 0, 0, 0]),
        ("cP", 1e-3, [-1, 1, -1, 0, 0, 0, 0, 0]),
        ("cSt", 1e-6, [2, 0, -1, 0, 0, 0, 0, 0]),
    ] {
        assert_eq!(t.lookup(name)?.factor, factor, "{name}");
        assert_eq!(t.lookup(name)?.dim, Dim::from_integers(dimension), "{name}");
    }
    for (alias, canonical) in [
        ("Ω", "Ω"),
        ("kΩ", "kΩ"),
        ("μΩ", "μΩ"),
        ("∆°C", "Δ°C"),
        ("∆°F", "Δ°F"),
    ] {
        assert_eq!(t.lookup(alias)?.meta(), t.lookup(canonical)?.meta());
        assert_eq!(convert(10.0, t.lookup(alias)?, t.lookup(canonical)?)?, 10.0);
    }
    for absent in [
        "d", "l", "t", "Np", "B", "dB", "keV", "kDa", "kbar", "mWh", "k∆°C",
    ] {
        assert!(!t.is_unit(absent), "의도하지 않은 이름: {absent}");
    }
    Ok(())
}

#[test]
fn edge_invisible_names_and_conversion_underflow() -> TestResult {
    let mut t = UnitTable::builtin();
    let count = t.len();
    for code in [0x00ad, 0xfeff]
        .into_iter()
        .chain(0x200b..=0x200f)
        .chain(0x202a..=0x202e)
        .chain(0x2060..=0x206f)
    {
        let invisible = char::from_u32(code).ok_or("유니코드 범위 오류")?;
        for name in [invisible.to_string(), format!("a{invisible}b")] {
            assert_eq!(
                t.define(&name, (1.0, Dim::default())),
                Err(UnitError::InvalidName)
            );
            assert_eq!(
                t.define(&name, t.lookup("m")?.clone()),
                Err(UnitError::InvalidName)
            );
        }
    }
    assert_eq!(t.len(), count);
    for value in [1e-300, -1e-300] {
        assert_eq!(from_unit(value, t.lookup("qm")?), Err(UnitError::Underflow));
        assert_eq!(
            to_unit(value, &t.lookup("m")?.meta(), t.lookup("Qm")?),
            Err(UnitError::Underflow)
        );
    }
    assert_eq!(
        from_unit(f64::from_bits(1), t.lookup("mm")?),
        Err(UnitError::Underflow)
    );
    for zero in [0.0, -0.0] {
        assert_eq!(from_unit(zero, t.lookup("qm")?)?.0, 0.0);
        assert_eq!(to_unit(zero, &t.lookup("m")?.meta(), t.lookup("Qm")?)?, 0.0);
    }
    assert_eq!(
        from_unit(f64::from_bits(1), t.lookup("m")?)?.0,
        f64::from_bits(1)
    );
    // 오프셋 상쇄에 따른 0은 언더플로가 아니다.
    assert_eq!(convert(-273.15, t.lookup("°C")?, t.lookup("K")?)?, 0.0);
    assert_eq!(convert(273.15, t.lookup("K")?, t.lookup("°C")?)?, 0.0);
    Ok(())
}

#[test]
fn integration_unit_expressions_and_custom_currency() -> TestResult {
    let mut t = UnitTable::builtin();
    let stress = t
        .lookup("N")?
        .checked_div(&t.lookup("mm")?.checked_pow(exponent(2, 1)?)?)?;
    t.define("N_per_mm2", stress)?;
    assert_eq!(convert(1.0, t.lookup("N_per_mm2")?, t.lookup("MPa")?)?, 1.0);
    let fracture = t
        .lookup("MPa")?
        .checked_mul(&t.lookup("m")?.checked_pow(exponent(1, 2)?)?)?;
    assert_eq!(fracture.dim.exponents()[0], exponent(-1, 2)?);
    assert_eq!(fracture.factor, 1e6);
    let rad_s = t.lookup("rad")?.checked_div(t.lookup("s")?)?;
    assert_eq!(rad_s.period, Period::Angle);
    assert_eq!(
        convert(1500.0, t.lookup("rpm")?, &rad_s)?,
        1500.0 * std::f64::consts::TAU / 60.0
    );
    let degrees_s = t.lookup("deg")?.checked_div(t.lookup("s")?)?;
    assert_eq!(degrees_s.period, Period::Angle);
    assert_eq!(t.lookup("rad")?.meta(), Meta::default());
    t.define("angle_alias", t.lookup("rad")?.clone())?;
    assert_eq!(
        t.lookup("angle_alias")?.checked_div(t.lookup("s")?)?.period,
        Period::Angle
    );
    t.define("KRW", (0.0007, Dim::base(Axis::Currency)))?;
    assert_eq!(convert(1000.0, t.lookup("KRW")?, t.lookup("$")?)?, 0.7);
    assert!(!t.is_unit("rev"));
    assert!(!t.is_unit("USD"));
    Ok(())
}

#[test]
fn golden_table_coefficients_and_dimensions() -> TestResult {
    let t = UnitTable::builtin();
    for (_, u) in t.iter() {
        u.validate()?;
    }
    // NIST SP811 B.8의 정확한 정의와 BIPM 표 7의 십진 접두.
    for (name, expected) in [
        ("ft", 0.3048),
        ("in", 0.0254),
        ("lb", 0.45359237),
        ("MPa", 1e6),
        ("GPa", 1e9),
        ("mA", 1e-3),
        ("kW", 1e3),
        ("mm", 1e-3),
        ("μm", 1e-6),
        ("um", 1e-6),
        ("dyn", 1e-5),
        ("erg", 1e-7),
        ("P", 0.1),
        ("St", 1e-4),
        ("G", 1e-4),
        ("gal", 0.003785411784),
        ("BTU", 1055.05585262),
        ("%", 0.01),
        ("ppm", 1e-6),
    ] {
        assert_eq!(t.lookup(name)?.factor, expected, "{name}");
    }
    assert_eq!(t.lookup("lbf")?.factor, 0.45359237 * 9.80665);
    assert_eq!(t.lookup("slug")?.factor, (0.45359237 * 9.80665) / 0.3048);
    assert_eq!(
        t.lookup("hp")?.factor,
        550.0 * 0.3048 * (0.45359237 * 9.80665)
    );
    assert_eq!(
        t.lookup("psi")?.factor,
        (0.45359237 * 9.80665) / (0.0254 * 0.0254)
    );
    // SP811 B.8 kip/in². 1000 배율을 적용하는 순서 차이는 최종 1 ulp 이내다.
    let ksi_reference = 1000.0 * t.lookup("psi")?.factor;
    assert!(ulps(t.lookup("ksi")?.factor, ksi_reference) <= 1);
    assert_eq!(t.lookup("rpm")?.factor, std::f64::consts::TAU / 60.0);
    assert_eq!(t.lookup("Hza")?.factor, std::f64::consts::TAU);
    assert_eq!(t.lookup("mA")?.dim, Dim::base(Axis::Current));
    assert_eq!(t.lookup("$")?.dim, Dim::base(Axis::Currency));
    assert_eq!(t.lookup("Bq")?.period, Period::None);
    println!("내장 단위 수(접두·별칭 포함): {}", t.len());
    Ok(())
}

#[test]
fn edge_overflow_invalid_raw_ratios_and_nonfinite() -> TestResult {
    let max = Dim::from_integers([i32::MAX, 0, 0, 0, 0, 0, 0, 0]);
    let min = Dim::from_integers([i32::MIN, 0, 0, 0, 0, 0, 0, 0]);
    let l = Dim::base(Axis::Length);
    assert_eq!(max.checked_mul(&l), Err(UnitError::ExponentOverflow));
    assert_eq!(min.checked_div(&l), Err(UnitError::ExponentOverflow));
    assert_eq!(
        max.checked_pow(exponent(2, 1)?),
        Err(UnitError::ExponentOverflow)
    );
    assert_eq!(min.checked_div(&min)?, Dim::default());
    assert_eq!(min.checked_mul(&max)?, l.checked_pow(exponent(-1, 1)?)?);
    assert_eq!(exponent(0, i32::MIN)?, Ratio::from_integer(0));
    assert_eq!(exponent(i32::MIN, i32::MIN)?, Ratio::from_integer(1));
    assert_eq!(exponent(1, i32::MIN), Err(UnitError::ExponentOverflow));
    assert_eq!(exponent(i32::MIN, -1), Err(UnitError::ExponentOverflow));
    assert_eq!(exponent(1, 0), Err(UnitError::InvalidExponent));
    assert_eq!(
        l.checked_pow(Ratio::new_raw(1, 0)),
        Err(UnitError::InvalidExponent)
    );
    assert_eq!(
        Dim::new([Ratio::new_raw(1, 0); 8]),
        Err(UnitError::InvalidExponent)
    );
    assert_eq!(
        Dim::new([Ratio::new_raw(2, -4); 8])?.exponents(),
        &[exponent(-1, 2)?; 8]
    );
    let t = UnitTable::builtin();
    assert_eq!(
        convert(1.0, t.lookup("m")?, t.lookup("s")?),
        Err(UnitError::DimensionMismatch)
    );
    assert_eq!(
        from_unit(f64::INFINITY, t.lookup("m")?),
        Err(UnitError::NonFiniteValue)
    );
    assert_eq!(
        from_unit(f64::MAX, t.lookup("GPa")?),
        Err(UnitError::NonFiniteValue)
    );
    assert_eq!(
        Unit::linear("bad", 0.0, Dim::default()),
        Err(UnitError::InvalidFactor)
    );
    assert_eq!(
        Unit::linear("large", 1e9, Dim::default())?.checked_pow(exponent(i32::MAX, 1)?),
        Err(UnitError::InvalidFactor)
    );
    let invalid = Meta {
        period: Period::Cycle,
        ..Meta::default()
    };
    assert_eq!(invalid.add(&invalid), Err(UnitError::InvalidMeta));
    Ok(())
}

#[test]
fn edge_definition_is_atomic_and_case_sensitive() -> TestResult {
    let mut t = UnitTable::builtin();
    let count = t.len();
    assert_eq!(
        t.define("m", (2.0, Dim::default())),
        Err(UnitError::DuplicateUnit("m".into()))
    );
    assert_eq!(
        t.define("", (1.0, Dim::default())),
        Err(UnitError::InvalidName)
    );
    assert_eq!(
        t.define("bad", (f64::NAN, Dim::default())),
        Err(UnitError::InvalidFactor)
    );
    assert_eq!(t.len(), count);
    assert!(t.is_unit("MPa"));
    assert!(!t.is_unit("mpa"));
    assert_eq!(
        t.lookup("unknown"),
        Err(UnitError::UnknownUnit("unknown".into()))
    );
    Ok(())
}

/// 사용자 2026-11-08 + 리더 2026-11-08 오염 규칙: Cycle÷Angle 은 오류, 같은 종류끼리의 비율만 표지 없음.
/// 표지를 가진 입력이 있는 연산은 보존 연산(표지 없는 무차원 수와의 곱·나눗셈, 같은 표지끼리의 합, 단위 변환) 말고는 결과가 무차원이어도 Lost.
#[test]
fn regression_period_ratio_mixed_is_error_and_lost_marker_is_kept() -> TestResult {
    let t = UnitTable::builtin();
    let (hz, rpm, m, s) = (t.lookup("Hz")?.meta(), t.lookup("rpm")?.meta(), t.lookup("m")?.meta(), t.lookup("s")?.meta());
    assert_eq!(hz.div(&rpm), Err(UnitError::PeriodMismatch));
    assert_eq!(rpm.div(&hz), Err(UnitError::PeriodMismatch));
    assert_eq!(hz.div(&hz)?.period, Period::None);
    assert_eq!(rpm.div(&rpm)?.period, Period::None);
    let unmarked = Meta::linear(hz.dim.clone());
    assert_eq!(unmarked.div(&unmarked)?.period, Period::None);
    // 표지 없는 시간 역수와의 비율은 같은 종류가 아니라 Lost(차원은 무차원)
    let ratio = rpm.div(&unmarked)?;
    assert_eq!((ratio.period, ratio.dim.is_dimensionless()), (Period::Lost, true));
    // 표지 없는 무차원 수와의 곱·나눗셈은 표지 유지
    assert_eq!(rpm.mul(&Meta::default())?.period, Period::Angle);
    assert_eq!(rpm.div(&Meta::default())?.period, Period::Angle);
    // rpm × m, rpm × s(무차원), 거듭제곱: Lost. 되돌아와도 복구되지 않는다.
    let rpm_m = rpm.mul(&m)?;
    assert_eq!(rpm_m.period, Period::Lost);
    let lost = rpm_m.div(&m)?;
    assert_eq!((lost.period, lost.dim.is_frequency()), (Period::Lost, true));
    let angle = rpm.mul(&s)?;
    assert_eq!((angle.period, angle.dim.is_dimensionless()), (Period::Lost, true));
    assert_eq!(angle.div(&s)?.period, Period::Lost);
    assert_eq!(rpm.pow(exponent(2, 1)?)?.period, Period::Lost);
    assert_eq!(rpm.pow(exponent(2, 1)?)?.pow(exponent(1, 2)?)?.period, Period::Lost);
    assert_eq!(unmarked.mul(&m)?.div(&m)?.period, Period::None);
    // Lost 는 Lost 끼리·표지 없음·표지와 합해도 Lost, 비교·환산은 오류 없이, 비율은 Lost.
    assert_eq!(lost.add(&hz)?.period, Period::Lost);
    assert_eq!(lost.add(&rpm)?.period, Period::Lost);
    assert_eq!(hz.add(&unmarked)?.period, Period::Lost);
    assert_eq!(rpm.add(&rpm)?.period, Period::Angle);
    assert!(lost.compare(&rpm).is_ok());
    assert!(lost.conversion(&rpm).is_ok());
    assert_eq!(lost.div(&rpm)?.period, Period::Lost);
    // 병합: 같으면 그 표지, 다르면 Lost
    assert_eq!(Period::Angle.merge(Period::Angle), Period::Angle);
    assert_eq!(Period::None.merge(Period::Angle), Period::Lost);
    assert_eq!(Period::Cycle.merge(Period::Angle), Period::Lost);
    Ok(())
}
