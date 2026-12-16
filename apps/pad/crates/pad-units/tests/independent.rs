// 독립 기대값 시험(반대 계열 작성). 기대값 출처는 구현 표가 아니라 아래 문헌이다.
//   [NIST811-B8] NIST SP 811 Appendix B.8 "Factors for units listed alphabetically"
//     https://www.nist.gov/pml/special-publication-811/nist-guide-si-appendix-b-conversion-factors/nist-guide-si-appendix-b8
//   [SI9] BIPM SI Brochure 9판: 표 2(기본)·표 4(22 유도 단위)·표 7(접두)·표 8(병용 단위)
// NIST 는 소수 6~7자리까지 인쇄하므로 인쇄 자릿수의 반(마지막 자리 ±0.5)을 허용오차로 쓴다.
// 정의상 정확한 값(NIST 가 exact 로 밝힌 값)은 4 ulp 이내를 요구한다.
use pad_units::{
    Affine, Axis, Dim, Meta, Period, Ratio, ScalarOp, Unit, UnitError, UnitTable, convert,
    exponent, from_unit, scale_period, to_unit,
};
use proptest::prelude::*;
use std::f64::consts::{PI, TAU};

type R<T = ()> = Result<T, UnitError>;

fn d(e: [i32; 8]) -> Dim {
    Dim::from_integers(e)
}
fn u(t: &UnitTable, n: &str) -> Unit {
    t.lookup(n).unwrap_or_else(|e| panic!("{n}: {e}")).clone()
}
fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs()).max(1e-300)
}
fn one() -> Unit {
    Unit::linear("1", 1.0, Dim::default()).expect("1")
}

#[derive(Clone, Debug)]
struct Q {
    v: f64,
    m: Meta,
}
impl Q {
    fn new(x: f64, un: &Unit) -> Q {
        let (v, m) = from_unit(x, un).expect("from_unit");
        Q { v, m }
    }
    fn add(&self, o: &Q) -> R<Q> {
        Ok(Q { v: self.v + o.v, m: self.m.add(&o.m)? })
    }
    fn sub(&self, o: &Q) -> R<Q> {
        Ok(Q { v: self.v - o.v, m: self.m.sub(&o.m)? })
    }
    fn mul(&self, o: &Q) -> R<Q> {
        Ok(Q { v: self.v * o.v, m: self.m.mul(&o.m)? })
    }
    fn scale(&self, s: f64, op: ScalarOp) -> R<Q> {
        let v = if op == ScalarOp::Mul { self.v * s } else { self.v / s };
        Ok(Q { v, m: self.m.scale(s, op)? })
    }
    fn to(&self, un: &Unit) -> R<f64> {
        to_unit(self.v, &self.m, un)
    }
}

// ---------------------------------------------------------------- NIST B.8 표 대조
const L: [i32; 8] = [1, 0, 0, 0, 0, 0, 0, 0];
const M: [i32; 8] = [0, 1, 0, 0, 0, 0, 0, 0];
const FORCE: [i32; 8] = [1, 1, -2, 0, 0, 0, 0, 0];
const PRESS: [i32; 8] = [-1, 1, -2, 0, 0, 0, 0, 0];
const ENERGY: [i32; 8] = [2, 1, -2, 0, 0, 0, 0, 0];
const POWER: [i32; 8] = [2, 1, -3, 0, 0, 0, 0, 0];
const TIME: [i32; 8] = [0, 0, 1, 0, 0, 0, 0, 0];
const FREQ: [i32; 8] = [0, 0, -1, 0, 0, 0, 0, 0];
const DIMLESS: [i32; 8] = [0; 8];

/// (표 이름, 차원, NIST 가수, NIST 지수, NIST 가 정확하다고 밝혔는가)
#[allow(clippy::type_complexity)]
fn nist_rows() -> Vec<(&'static str, [i32; 8], &'static str, i32, bool)> {
    vec![
        ("in", L, "2.54", -2, true),                      // B.8 inch → m
        ("ft", L, "3.048", -1, true),                     // B.8 foot → m
        ("yd", L, "9.144", -1, true),                     // B.8 yard → m
        ("mi", L, "1.609 344", 3, true),                  // B.8 mile → m (정확)
        ("lb", M, "4.535 924", -1, false),                // B.8 pound(avoirdupois) → kg (각주 22 정확 0.45359237)
        ("oz", M, "2.834 952", -2, false),                // B.8 ounce(avoirdupois) → kg
        ("lbf", FORCE, "4.448 222", 0, false),            // B.8 pound-force → N
        ("kip", FORCE, "4.448 222", 3, false),            // B.8 kip → N
        ("psi", PRESS, "6.894 757", 3, false),            // B.8 psi → Pa
        ("ksi", PRESS, "6.894 757", 6, false),            // B.8 kip per square inch → Pa
        ("slug", M, "1.459 390", 1, false),               // B.8 slug → kg
        ("mph", [1, 0, -1, 0, 0, 0, 0, 0], "4.4704", -1, true), // B.8 mile per hour → m/s (정확)
        ("BTU", ENERGY, "1.055 056", 3, false),           // B.8 British thermal unit_IT → J
        ("hp", POWER, "7.456 999", 2, false),             // B.8 horsepower (550 ft·lbf/s) → W
        ("gal", [3, 0, 0, 0, 0, 0, 0, 0], "3.785 412", -3, false), // B.8 gallon (U.S.) → m^3
        ("dyn", FORCE, "1.0", -5, true),                  // B.8 dyne → N
        ("erg", ENERGY, "1.0", -7, true),                 // B.8 erg → J
        ("P", [-1, 1, -1, 0, 0, 0, 0, 0], "1.0", -1, true), // B.8 poise → Pa·s
        ("St", [2, 0, -1, 0, 0, 0, 0, 0], "1.0", -4, true), // B.8 stokes → m^2/s
        ("G", [0, 1, -2, 0, -1, 0, 0, 0], "1.0", -4, true), // B.8 gauss → T
        ("deg", DIMLESS, "1.745 329", -2, false),         // B.8 degree(angle) → rad
        ("min", TIME, "6.0", 1, true),                    // B.8 minute → s
        ("h", TIME, "3.6", 3, true),                      // B.8 hour → s
        ("day", TIME, "8.64", 4, true),                   // B.8 day → s
        ("L", [3, 0, 0, 0, 0, 0, 0, 0], "1.0", -3, true), // B.8 liter → m^3
        ("rpm", FREQ, "1.047 198", -1, false),            // B.8 revolution per minute → rad/s
    ]
}

fn printed(mant: &str, exp: i32) -> (f64, f64) {
    let m: String = mant.split_whitespace().collect();
    let decimals = m.split('.').nth(1).map_or(0, str::len) as i32;
    let value: f64 = format!("{m}e{exp}").parse().expect("number");
    (value, 0.5 * 10f64.powi(exp - decimals))
}

#[test]
fn golden_nist_b8_factors_and_dims() {
    let t = UnitTable::builtin();
    let mut bad = Vec::new();
    for (name, dim, mant, exp, exact) in nist_rows() {
        let Ok(un) = t.lookup(name) else {
            bad.push(format!("{name}: 표에 없음"));
            continue;
        };
        let (want, tol) = printed(mant, exp);
        let ok = if exact { close(un.factor, want, 1e-15) } else { (un.factor - want).abs() <= tol * 1.0001 };
        if !ok {
            bad.push(format!("{name}: 계수 {:e} 기대 {want:e}(NIST {mant} E{exp})", un.factor));
        }
        if un.dim != d(dim) {
            bad.push(format!("{name}: 차원 {:?} 기대 {dim:?}", un.dim));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn golden_uscs_exact_derivations() {
    // 정의에서 유도한 정확값(NIST B.8: lb=0.45359237 kg, gn=9.80665, in=0.0254, ft=0.3048,
    // gal(U.S.)=231 in^3, BtuIT = calIT/(g·K)=4.1868E+03 J/(kg·K) × lb × (5/9) K).
    // 리터럴은 유리수 계산(Fraction)으로 얻은 값이다.
    let t = UnitTable::builtin();
    let lit = [
        ("lbf", 4.4482216152605),
        ("kip", 4448.2216152605),
        ("psi", 6894.757293168361),
        ("ksi", 6894757.293168361),
        ("slug", 14.593902937206364),
        ("hp", 745.6998715822702),
        ("oz", 0.028349523125),
        ("gal", 0.003785411784),
        ("BTU", 1055.05585262),
        ("mph", 0.44704),
        ("lb", 0.45359237),
    ];
    let mut bad = Vec::new();
    for (n, want) in lit {
        let got = u(&t, n).factor;
        if !close(got, want, 3e-15) {
            bad.push(format!("{n}: {got:e} 기대 {want:e}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
    // 같은 BTU 를 NIST 'BtuIT/lb = 2.326E+03 J/kg'(정확) × lb 로도 확인
    assert!(close(u(&t, "BTU").factor, 2326.0 * 0.45359237, 3e-15));
}

#[test]
fn golden_si_coherent_derived_dims() {
    // SI9 표 4(22 유도 단위) + 표 2. 모두 coherent 이므로 배율 1.
    let t = UnitTable::builtin();
    let rows: [(&str, [i32; 8]); 28] = [
        ("m", L), ("kg", M), ("s", TIME), ("K", [0, 0, 0, 1, 0, 0, 0, 0]), ("A", [0, 0, 0, 0, 1, 0, 0, 0]),
        ("mol", [0, 0, 0, 0, 0, 1, 0, 0]), ("cd", [0, 0, 0, 0, 0, 0, 1, 0]),
        ("rad", DIMLESS), ("sr", DIMLESS), ("Hz", FREQ), ("N", FORCE), ("Pa", PRESS),
        ("J", ENERGY), ("W", POWER), ("C", [0, 0, 1, 0, 1, 0, 0, 0]),
        ("V", [2, 1, -3, 0, -1, 0, 0, 0]), ("F", [-2, -1, 4, 0, 2, 0, 0, 0]),
        ("Ω", [2, 1, -3, 0, -2, 0, 0, 0]), ("S", [-2, -1, 3, 0, 2, 0, 0, 0]),
        ("Wb", [2, 1, -2, 0, -1, 0, 0, 0]), ("T", [0, 1, -2, 0, -1, 0, 0, 0]),
        ("H", [2, 1, -2, 0, -2, 0, 0, 0]), ("lm", [0, 0, 0, 0, 0, 0, 1, 0]),
        ("lx", [-2, 0, 0, 0, 0, 0, 1, 0]), ("Bq", FREQ), ("Gy", [2, 0, -2, 0, 0, 0, 0, 0]),
        ("Sv", [2, 0, -2, 0, 0, 0, 0, 0]), ("kat", [0, 0, -1, 0, 0, 1, 0, 0]),
    ];
    for (n, dim) in rows {
        let un = u(&t, n);
        assert_eq!(un.dim, d(dim), "{n}");
        assert_eq!(un.factor, 1.0, "{n}");
    }
    assert!(close(u(&t, "g").factor, 1e-3, 1e-15)); // SI9 §3.2 kg 가 기본, g = 1e-3 kg
    assert_eq!(u(&t, "%").factor, 0.01); // SI9 §5.4.7
    assert_eq!(u(&t, "ppm").factor, 1e-6);
    assert_eq!(u(&t, "$").dim, d([0, 0, 0, 0, 0, 0, 0, 1]));
}

#[test]
fn golden_si_prefixes_on_every_si_base() {
    // SI9 표 7: 26 접두(Q R Y Z E P T G M k h da d c m µ n p f a z y r q).
    let t = UnitTable::builtin();
    let prefixes: [(&str, f64); 25] = [
        ("Q", 1e30), ("R", 1e27), ("Y", 1e24), ("Z", 1e21), ("E", 1e18), ("P", 1e15), ("T", 1e12),
        ("G", 1e9), ("M", 1e6), ("k", 1e3), ("h", 1e2), ("da", 1e1), ("d", 1e-1), ("c", 1e-2),
        ("m", 1e-3), ("µ", 1e-6), ("n", 1e-9), ("p", 1e-12), ("f", 1e-15), ("a", 1e-18),
        ("z", 1e-21), ("y", 1e-24), ("r", 1e-27), ("q", 1e-30), ("μ", 1e-6),
    ];
    let bases: [(&str, f64); 29] = [
        ("m", 1.0), ("g", 1e-3), ("s", 1.0), ("A", 1.0), ("K", 1.0), ("mol", 1.0), ("cd", 1.0),
        ("Hz", 1.0), ("N", 1.0), ("Pa", 1.0), ("J", 1.0), ("W", 1.0), ("C", 1.0), ("V", 1.0),
        ("F", 1.0), ("Ω", 1.0), ("S", 1.0), ("Wb", 1.0), ("T", 1.0), ("H", 1.0), ("lm", 1.0),
        ("lx", 1.0), ("Bq", 1.0), ("Gy", 1.0), ("Sv", 1.0), ("kat", 1.0), ("rad", 1.0), ("sr", 1.0),
        ("L", 1e-3),
    ];
    let mut bad = Vec::new();
    for (bn, bf) in bases {
        let base = u(&t, bn);
        for (pn, pf) in prefixes {
            let name = format!("{pn}{bn}");
            match t.lookup(&name) {
                Err(_) => bad.push(format!("{name}: 없음")),
                Ok(x) => {
                    if !close(x.factor, pf * bf, 4e-16 * 4.0) {
                        bad.push(format!("{name}: {:e} 기대 {:e}", x.factor, pf * bf));
                    }
                    if x.dim != base.dim || x.period != base.period || x.affine != base.affine {
                        bad.push(format!("{name}: 차원·표지 상속 어긋남"));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} 건 {:#?}", bad.len(), &bad[..bad.len().min(20)]);
}

#[test]
fn edge_name_table_hygiene_and_case() {
    let t = UnitTable::builtin();
    assert!(t.len() >= 800, "표 이름 수 {}", t.len());
    for (key, un) in t.iter() {
        assert_eq!(key, un.name, "키와 이름 불일치");
        assert!(un.validate().is_ok(), "{key} 검증 실패");
        assert!(un.factor.is_finite() && un.factor > 0.0, "{key}");
        assert!(!key.chars().any(|c| c.is_whitespace() || c.is_control()), "{key}");
        if un.period != Period::None {
            assert_eq!(un.dim, d(FREQ), "{key} 표지는 1/T 에만");
        }
    }
    // 대소문자 구분: Mm(1e6 m) ≠ mm(1e-3 m), mS(밀리지멘스) ≠ ms(밀리초), 모르는 철자는 오류.
    assert!(close(u(&t, "Mm").factor, 1e6, 1e-15));
    assert!(close(u(&t, "mm").factor, 1e-3, 1e-15));
    assert_eq!(u(&t, "mS").dim, d([-2, -1, 3, 0, 2, 0, 0, 0]));
    assert_eq!(u(&t, "ms").dim, d(TIME));
    for bad in ["MM", "hz", "KG", "Kg", "mpa", "MPA", "Gpa", "kn", "KN", "ft2", "", "m s"] {
        assert!(t.lookup(bad).is_err(), "{bad:?} 가 표에 있음");
    }
}

#[test]
fn edge_prefix_split_ambiguity_only_known() {
    // 이름 N = 접두 p + 표의 다른 단위 r 로도 읽히는데 표의 N 이 p·r 과 다르면 뜻이 겹친다.
    // 알려진 합의: min(분)만 milli-inch 와 겹침. 그 밖에 생기면 결함.
    let t = UnitTable::builtin();
    let prefixes = [
        "Q", "R", "Y", "Z", "E", "P", "T", "G", "M", "k", "h", "da", "d", "c", "m", "µ", "μ", "u", "n", "p",
        "f", "a", "z", "y", "r", "q",
    ];
    let pf = |p: &str| match p {
        "Q" => 1e30, "R" => 1e27, "Y" => 1e24, "Z" => 1e21, "E" => 1e18, "P" => 1e15, "T" => 1e12,
        "G" => 1e9, "M" => 1e6, "k" => 1e3, "h" => 1e2, "da" => 1e1, "d" => 1e-1, "c" => 1e-2,
        "m" => 1e-3, "µ" | "μ" | "u" => 1e-6, "n" => 1e-9, "p" => 1e-12, "f" => 1e-15, "a" => 1e-18,
        "z" => 1e-21, "y" => 1e-24, "r" => 1e-27, _ => 1e-30,
    };
    let atoms = [
        "m", "g", "s", "A", "K", "mol", "cd", "Hz", "N", "Pa", "J", "W", "C", "V", "F", "Ω", "S", "Wb", "T", "H",
        "lm", "lx", "Bq", "Gy", "Sv", "kat", "rad", "sr", "L", "in", "ft", "yd", "mi", "lb", "oz", "lbf", "psi",
        "ksi", "kip", "slug", "mph", "BTU", "hp", "gal", "dyn", "erg", "P", "St", "G", "deg", "min", "h", "day",
        "rpm", "Hza", "%", "ppm", "$", "°",
    ];
    let mut found = Vec::new();
    for (n, un) in t.iter() {
        for p in prefixes {
            let Some(rest) = n.strip_prefix(p) else { continue };
            if !atoms.contains(&rest) {
                continue;
            }
            let r = u(&t, rest);
            if un.dim != r.dim || !close(un.factor, pf(p) * r.factor, 1e-14) {
                found.push(format!("{n} = {p}+{rest}"));
            }
        }
    }
    found.retain(|s| s != "min = m+in");
    assert!(found.is_empty(), "뜻이 겹치는 이름: {found:#?}");
}

#[test]
fn golden_si_table8_accepted_units_present() {
    // SI9 표 8 병용 단위 기호: d, h, min, ha, L(l), t, au, °, ′, ″, eV, Da, Np, B, dB.
    // 뺀 것(리더 2026-11-04): d·l·t 는 한 글자 변수 오타가 단위로 조용히 풀리므로 day·L·tonne 로만.
    // Np·B·dB 는 로그 단위라 배율 표로 나타낼 수 없다.
    let t = UnitTable::builtin();
    let missing: Vec<_> = ["h", "min", "ha", "L", "tonne", "au", "°", "eV", "Da"]
        .into_iter()
        .filter(|n| t.lookup(*n).is_err())
        .collect();
    assert!(missing.is_empty(), "SI9 표 8 병용 단위 누락: {missing:?}");
}

#[test]
fn golden_nist_common_cgs_uscs_missing() {
    // NIST B.8 에 실린 흔한 항목 중 접두 조합이 필요한 CGS 단위(cP, cSt)와 일반 압력·힘.
    // cP = 1.0E-03 Pa·s, cSt = 1.0E-06 m²/s (poise·stokes 의 centi).
    let t = UnitTable::builtin();
    let mut bad = Vec::new();
    let rows: [(&str, f64, [i32; 8]); 9] = [
        ("cP", 1e-3, [-1, 1, -1, 0, 0, 0, 0, 0]),
        ("cSt", 1e-6, [2, 0, -1, 0, 0, 0, 0, 0]),
        ("bar", 1e5, PRESS),       // B.8 bar → Pa 1.0E+05
        ("atm", 101325.0, PRESS),  // B.8 atmosphere, standard 1.013 25E+05
        ("kgf", 9.80665, FORCE),   // B.8 kilogram-force 9.806 65E+00
        ("Wh", 3600.0, ENERGY),    // B.8 watt hour 3.6E+03
        ("cal", 4.184, ENERGY),    // B.8 calorie_th 4.184E+00
        ("ha", 1e4, [2, 0, 0, 0, 0, 0, 0, 0]), // B.8 hectare
        ("eV", 1.602177e-19, ENERGY), // B.8 electronvolt 1.602 177E-19
    ];
    for (n, f, dim) in rows {
        match t.lookup(n) {
            Err(_) => bad.push(format!("{n}: 없음")),
            Ok(x) => {
                if x.dim != d(dim) || !close(x.factor, f, 1e-5) {
                    bad.push(format!("{n}: 값/차원 불일치 {:e}", x.factor));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn edge_ohm_sign_alias() {
    // SI 문서에서 복사하면 Ω 는 U+2126(OHM SIGN)일 수 있다. 표는 U+03A9 만 안다.
    let t = UnitTable::builtin();
    assert!(t.lookup("\u{3A9}").is_ok());
    assert!(t.lookup("\u{2126}").is_ok(), "U+2126 OHM SIGN 이 모르는 단위");
    assert!(t.lookup("k\u{2126}").is_ok());
}

// ---------------------------------------------------------------- 주기 표지
fn hz_q(t: &UnitTable, x: f64, n: &str) -> Q {
    Q::new(x, &u(t, n))
}

#[test]
fn golden_period_rpm_rad_per_s() -> R {
    let t = UnitTable::builtin();
    // 정의: 1 rpm = 2π/60 rad/s ([NIST811-B8] revolution per minute 1.047 198E-01 rad/s)
    let w = hz_q(&t, 1500.0, "rpm");
    assert!(close(w.to(&u(&t, "rad/s"))?, 50.0 * PI, 2e-16 * 4.0)); // 157.0796...
    assert!((w.to(&u(&t, "rad/s"))? - 157.0796326794897).abs() < 1e-12);
    // rad/s 를 단위 식 rad ÷ s 로 만들어도 Angle
    let rad_per_s = u(&t, "rad").checked_div(&u(&t, "s"))?;
    assert_eq!(rad_per_s.period, Period::Angle);
    assert!(close(w.to(&rad_per_s)?, 157.07963267948966, 1e-15));
    // 되돌리기
    let back = hz_q(&t, 157.07963267948966, "rad/s").to(&u(&t, "rpm"))?;
    assert!(close(back, 1500.0, 1e-14));
    // Hza = 2π /s (Angle)
    assert!(close(hz_q(&t, 1.0, "Hza").to(&u(&t, "rad/s"))?, TAU, 1e-15));
    assert!(close(hz_q(&t, 1.0, "Hza").to(&u(&t, "rpm"))?, 60.0, 1e-14));
    // deg/s, mrad/s, rad/min 도 Angle 쪽
    for expr in [
        u(&t, "deg").checked_div(&u(&t, "s"))?,
        u(&t, "mrad").checked_div(&u(&t, "s"))?,
        u(&t, "rad").checked_div(&u(&t, "min"))?,
        u(&t, "°").checked_div(&u(&t, "s"))?,
    ] {
        assert_eq!(expr.period, Period::Angle, "{}", expr.name);
        assert_eq!(expr.dim, d(FREQ));
    }
    // 표지 없는 10 1/s → rad/s = 10
    let per_s = one().checked_div(&u(&t, "s"))?;
    assert_eq!(per_s.period, Period::None);
    assert!(close(Q::new(10.0, &per_s).to(&u(&t, "rad/s"))?, 10.0, 1e-15));
    // rad*s^-1, s^-1*rad 도 Angle
    let inv_s = u(&t, "s").checked_pow(exponent(-1, 1)?)?;
    assert_eq!(u(&t, "rad").checked_mul(&inv_s)?.period, Period::Angle);
    assert_eq!(inv_s.checked_mul(&u(&t, "rad"))?.period, Period::Angle);
    // rad^2/s 는 각속도가 아니다(sr/s 와 같음)
    let r2 = u(&t, "rad").checked_pow(exponent(2, 1)?)?;
    assert_eq!(r2.checked_div(&u(&t, "s"))?.period, Period::None);
    Ok(())
}

#[test]
fn golden_period_cycle_to_angle_by_exact_two_pi() -> R {
    let t = UnitTable::builtin();
    // 2*π*50 Hz to rad/s = 314.159...
    let f = hz_q(&t, 50.0, "Hz");
    let w = f.scale(2.0 * PI, ScalarOp::Mul)?;
    assert_eq!(w.m.period, Period::Angle);
    assert!(close(w.to(&u(&t, "rad/s"))?, 100.0 * PI, 1e-15));
    assert!(close(w.to(&u(&t, "rpm"))?, 3000.0 * 1.0, 1e-14) || close(w.to(&u(&t, "rpm"))?, 3000.0, 1e-14));
    // ω/(2π) → Cycle → Hz
    let back = w.scale(2.0 * PI, ScalarOp::Div)?;
    assert_eq!(back.m.period, Period::Cycle);
    assert!(close(back.to(&u(&t, "Hz"))?, 50.0, 1e-14));
    // 2*f*π: 곱을 나눠 하면 전환 안 됨 → 뒤의 to 가 오류
    let wrong = f.scale(2.0, ScalarOp::Mul)?.scale(PI, ScalarOp::Mul)?;
    assert_eq!(wrong.m.period, Period::Cycle);
    assert_eq!(wrong.to(&u(&t, "rad/s")).unwrap_err(), UnitError::PeriodMismatch);
    // 다른 수는 유지
    for s in [1.0, 2.0, 6.0, f64::from_bits(TAU.to_bits() + 1), f64::from_bits(TAU.to_bits() - 1), 100.0, 0.5] {
        assert_eq!(scale_period(Period::Cycle, s, ScalarOp::Mul), Period::Cycle, "{s}");
        assert_eq!(scale_period(Period::Angle, s, ScalarOp::Div), Period::Angle, "{s}");
    }
    // 반대 방향은 유지(Cycle÷2π, Angle×2π)
    assert_eq!(scale_period(Period::Cycle, TAU, ScalarOp::Div), Period::Cycle);
    assert_eq!(scale_period(Period::Angle, TAU, ScalarOp::Mul), Period::Angle);
    assert_eq!(scale_period(Period::None, TAU, ScalarOp::Mul), Period::None);
    // 단위 식에서 2π·Hz 의 배율은 Hza 와 같고 Angle
    let two_pi = Unit::linear("2π", TAU, Dim::default())?;
    let unit = two_pi.checked_mul(&u(&t, "Hz"))?;
    assert_eq!(unit.period, Period::Angle);
    assert!(close(unit.factor, u(&t, "Hza").factor, 1e-15));
    // 표지가 없는 값은 TAU 곱해도 표지 없음
    let per_s = one().checked_div(&u(&t, "s"))?;
    assert_eq!(Q::new(3.0, &per_s).scale(TAU, ScalarOp::Mul)?.m.period, Period::None);
    Ok(())
}

#[test]
fn golden_period_mismatch_rejected_and_free_with_unmarked() -> R {
    let t = UnitTable::builtin();
    let (hz, rpm, rad_s) = (u(&t, "Hz"), u(&t, "rpm"), u(&t, "rad/s"));
    for (a, b) in [(&hz, &rpm), (&hz, &rad_s), (&hz, &u(&t, "Hza")), (&rpm, &hz), (&rad_s, &hz)] {
        let err = convert(1.0, a, b).unwrap_err();
        assert_eq!(err, UnitError::PeriodMismatch, "{} → {}", a.name, b.name);
        let (qa, qb) = (Q::new(1.0, a), Q::new(1.0, b));
        assert_eq!(qa.add(&qb).unwrap_err(), UnitError::PeriodMismatch);
        assert_eq!(qa.sub(&qb).unwrap_err(), UnitError::PeriodMismatch);
        assert_eq!(qa.m.compare(&qb.m).unwrap_err(), UnitError::PeriodMismatch);
    }
    assert!(UnitError::PeriodMismatch.to_string().contains("2π"));
    // 같은 표지끼리는 허용
    assert!(Q::new(50.0, &hz).add(&Q::new(10.0, &u(&t, "kHz"))).is_ok());
    assert!(Q::new(1.0, &rpm).add(&Q::new(1.0, &rad_s)).is_ok());
    // 표지 없는 1/s 와도 더할 수 있으나(리더 2026-11-08) 표지가 섞였으므로 결과는 Lost
    let per_s = one().checked_div(&u(&t, "s"))?;
    let sum = Q::new(50.0, &hz).add(&Q::new(10.0, &per_s))?;
    assert_eq!((sum.v, sum.m.period), (60.0, Period::Lost));
    let sum = Q::new(10.0, &per_s).add(&Q::new(1500.0, &rpm))?;
    assert_eq!(sum.m.period, Period::Lost);
    assert!(close(sum.v, 10.0 + 50.0 * PI, 1e-15));
    assert!(close(Q::new(50.0, &hz).to(&per_s)?, 50.0, 1e-15));
    Ok(())
}

#[test]
fn golden_period_lost_when_dimension_changes() -> R {
    let t = UnitTable::builtin();
    let w = hz_q(&t, 10.0, "rad/s");
    let r = hz_q(&t, 0.5, "m");
    let v = w.mul(&r)?;
    assert_eq!(v.m.period, Period::Lost); // 사용자 2026-11-08: 차원이 바뀌면 None 이 아니라 Lost(무차원이면 None)
    let f = hz_q(&t, 50.0, "Hz");
    assert_eq!(f.mul(&r)?.m.period, Period::Lost);
    assert_eq!(f.m.mul(&f.m)?.period, Period::Lost); // Hz² 차원도 -2
    assert_eq!(f.m.pow(Ratio::new(2, 1))?.period, Period::Lost); // 리더 2026-11-08 오염 규칙: 표지를 가진 입력이 있는 연산은 보존 연산(표지 없는 무차원 수와의 곱·나눗셈, 같은 표지끼리의 합·비교, 같은 종류 비율, 단위 변환) 말고는 모두 Lost.
    assert_eq!(f.m.pow(Ratio::new(1, 2))?.period, Period::Lost);
    assert_eq!(f.m.pow(Ratio::new(-1, 1))?.period, Period::Lost);
    assert_eq!(f.m.pow(Ratio::new(1, 1))?.period, Period::Cycle);
    assert_eq!(f.m.pow(Ratio::new(0, 1))?.period, Period::Lost);
    assert_eq!(f.m.div(&f.m)?.period, Period::None); // 무차원
    // Hz·s 는 무차원이지만 오염 규칙대로 Lost(다시 시간으로 나눠도 표지를 되찾지 않는다)
    let cycles = f.mul(&hz_q(&t, 2.0, "s"))?;
    assert_eq!(cycles.m.period, Period::Lost);
    assert!(cycles.m.dim.is_dimensionless());
    // (표지 있는 값)·수 / 수 는 표지 유지
    let dimless = hz_q(&t, 3.0, "%");
    assert_eq!(f.mul(&dimless)?.m.period, Period::Cycle);
    assert_eq!(f.m.div(&dimless.m)?.period, Period::Cycle);
    // 표지가 있는 값끼리 곱하면 (자기 차원이 -2) 표지가 없다
    Ok(())
}

// ---------------------------------------------------------------- 각도 골든(design-plan §12 P1)
#[test]
fn golden_angle_formulas() -> R {
    let t = UnitTable::builtin();
    // v = ω·r : 10 rad/s × 0.5 m = 5 m/s
    let v = hz_q(&t, 10.0, "rad/s").mul(&hz_q(&t, 0.5, "m"))?;
    assert_eq!(v.m.dim, d([1, 0, -1, 0, 0, 0, 0, 0]));
    assert!(close(v.to(&u(&t, "m").checked_div(&u(&t, "s"))?)?, 5.0, 1e-15));
    // 1500 rpm, r = 0.5 m → v = 25π m/s
    let v2 = hz_q(&t, 1500.0, "rpm").mul(&hz_q(&t, 0.5, "m"))?;
    assert!(close(v2.v, 25.0 * PI, 1e-14));
    // P = T·ω : 20 N·m × 1500 rpm = 1000π W = 3.14159 kW
    let torque = Q::new(20.0, &u(&t, "N").checked_mul(&u(&t, "m"))?);
    let p = torque.mul(&hz_q(&t, 1500.0, "rpm"))?;
    assert_eq!(p.m.dim, d(POWER));
    assert_eq!(p.m.period, Period::Lost); // 사용자 2026-11-08
    assert!(close(p.to(&u(&t, "W"))?, 1000.0 * PI, 1e-14));
    assert!(close(p.to(&u(&t, "kW"))?, PI, 1e-14));
    assert!(close(p.to(&u(&t, "hp"))?, 1000.0 * PI / 745.6998715822702, 1e-14));
    // ω = 2π·f : 50 Hz → 314.159.. rad/s = 3000 rpm
    let w = hz_q(&t, 50.0, "Hz").scale(TAU, ScalarOp::Mul)?;
    assert!((w.to(&u(&t, "rad/s"))? - 314.1592653589793).abs() < 1e-11);
    // s = r·θ : 0.5 m × 90° = π/4 m, θ 는 무차원
    let theta = hz_q(&t, 90.0, "deg");
    assert!(theta.m.dim.is_dimensionless());
    let s = hz_q(&t, 0.5, "m").mul(&theta)?;
    assert_eq!(s.m.dim, d(L));
    assert!(close(s.v, PI / 4.0, 1e-15));
    assert!(close(hz_q(&t, 0.5, "m").mul(&hz_q(&t, 2.0, "rad"))?.v, 1.0, 1e-15));
    // θ = ω·t : 10 rad/s × 3 s = 30 rad (무차원) = 1718.87°
    let th = hz_q(&t, 10.0, "rad/s").mul(&hz_q(&t, 3.0, "s"))?;
    assert!(th.m.dim.is_dimensionless());
    assert!(close(th.to(&u(&t, "deg"))?, 30.0 * 180.0 / PI, 1e-14));
    // 180° = π rad, 1° = '°' 이름과 deg 가 같다
    assert!(close(hz_q(&t, 180.0, "°").v, PI, 1e-15));
    assert_eq!(u(&t, "°").factor, u(&t, "deg").factor);
    Ok(())
}

// ---------------------------------------------------------------- 온도
#[test]
fn golden_temperature_conversions() -> R {
    // [NIST811-B8] T/K = t/°C + 273.15 ; t/°C = (t/°F − 32)/1.8 ; T/K = (t/°F + 459.67)/1.8
    let t = UnitTable::builtin();
    let (c, f, k) = (u(&t, "°C"), u(&t, "°F"), u(&t, "K"));
    let cases = [
        (0.0, &c, &k, 273.15), (100.0, &c, &k, 373.15), (-273.15, &c, &k, 0.0),
        (32.0, &f, &c, 0.0), (212.0, &f, &c, 100.0), (-40.0, &f, &c, -40.0),
        (0.0, &k, &c, -273.15), (300.0, &k, &f, 80.33), (-459.67, &f, &k, 0.0),
        (-273.15, &c, &f, -459.67), (20.0, &c, &f, 68.0), (98.6, &f, &c, 37.0),
        (32.0, &f, &k, 273.15), (-40.0, &c, &f, -40.0),
    ];
    for (x, a, b, want) in cases {
        let got = convert(x, a, b)?;
        assert!((got - want).abs() < 1e-11, "{x} {} → {}: {got} 기대 {want}", a.name, b.name);
    }
    // 차이: Δ°C → K 1.0E+00, Δ°F → K 5.555 556E-01, Δ°F → Δ°C
    let (dc, df) = (u(&t, "Δ°C"), u(&t, "Δ°F"));
    assert!((convert(10.0, &dc, &k)? - 10.0).abs() < 1e-12);
    assert!((convert(18.0, &df, &dc)? - 10.0).abs() < 1e-12);
    assert!((convert(10.0, &dc, &df)? - 18.0).abs() < 1e-12);
    assert!((convert(10.0, &df, &k)? - 5.555556).abs() < 5e-7);
    // 절대 °C 메타
    assert_eq!(c.meta().affine, Affine::AbsTemp);
    assert_eq!(f.meta().affine, Affine::AbsTemp);
    assert_eq!(dc.meta().affine, Affine::Interval);
    Ok(())
}

#[test]
fn golden_temperature_meta_rules() -> R {
    let t = UnitTable::builtin();
    let a = Q::new(20.0, &u(&t, "°C"));
    let b = Q::new(30.0, &u(&t, "°C"));
    let dt = Q::new(5.0, &u(&t, "Δ°C"));
    let df = Q::new(9.0, &u(&t, "Δ°F"));
    // 절대 + 절대 오류
    assert_eq!(a.add(&b).unwrap_err(), UnitError::AbsoluteTemperature);
    assert_eq!(Q::new(1.0, &u(&t, "°F")).add(&a).unwrap_err(), UnitError::AbsoluteTemperature);
    // 절대 − 절대 = 차이 (30 °C − 20 °C = 10 Δ)
    let diff = b.sub(&a)?;
    assert_eq!(diff.m.affine, Affine::Interval);
    assert!(close(diff.to(&u(&t, "Δ°C"))?, 10.0, 1e-12));
    assert!(close(diff.to(&u(&t, "Δ°F"))?, 18.0, 1e-12));
    // 절대 ± 차이 = 절대 (20 °C + 5 Δ°C = 25 °C, 20 °C − 5 = 15 °C, 20 °C + 9 Δ°F = 25 °C)
    let s = a.add(&dt)?;
    assert_eq!(s.m.affine, Affine::AbsTemp);
    assert!((s.to(&u(&t, "°C"))? - 25.0).abs() < 1e-11);
    assert!((a.sub(&dt)?.to(&u(&t, "°C"))? - 15.0).abs() < 1e-11);
    assert!((dt.add(&a)?.to(&u(&t, "°C"))? - 25.0).abs() < 1e-11);
    assert!((a.add(&df)?.to(&u(&t, "°C"))? - 25.0).abs() < 1e-11);
    assert!((Q::new(68.0, &u(&t, "°F")).add(&dt)?.to(&u(&t, "°F"))? - 77.0).abs() < 1e-10);
    // 차이 − 절대 오류, 차이 ± 차이 = 차이
    assert!(dt.sub(&a).is_err());
    assert_eq!(dt.add(&dt)?.m.affine, Affine::Interval);
    // 절대에 수 곱하기·나누기·거듭제곱·다른 값과 곱하기 거부
    for r in [
        a.scale(2.0, ScalarOp::Mul),
        a.scale(2.0, ScalarOp::Div),
        a.mul(&Q::new(2.0, &u(&t, "m"))),
        a.mul(&dt),
    ] {
        assert_eq!(r.unwrap_err(), UnitError::AbsoluteTemperature);
    }
    assert!(a.m.pow(Ratio::new(2, 1)).is_err());
    assert!(a.m.div(&b.m).is_err());
    // 비교: 절대끼리만, 차이와 비교는 오류
    assert!(a.m.compare(&b.m).is_ok());
    assert!(a.m.compare(&dt.m).is_err());
    // 차원 불일치는 온도가 아닌 것과
    assert_eq!(a.add(&Q::new(1.0, &u(&t, "m"))).unwrap_err(), UnitError::DimensionMismatch);
    // 차이에 수 곱하기는 허용(Δ 는 선형)
    assert_eq!(dt.scale(2.0, ScalarOp::Mul)?.m.affine, Affine::Interval);
    Ok(())
}

#[test]
fn edge_temperature_delta_to_absolute_is_not_silent() {
    // Δ°C 값을 °C 절대 눈금으로 'to' 하면 273.15 가 섞인 값이 나오면 안 된다.
    // 허용: 오류, 또는 NIST 의 interval 행처럼 눈금 간격만 환산(Δ°F → °C ×5/9, Δ°C → °C ×1).
    let t = UnitTable::builtin();
    let (c, f, dc, df) = (u(&t, "°C"), u(&t, "°F"), u(&t, "Δ°C"), u(&t, "Δ°F"));
    let ok = |r: R<f64>, want: f64| r.is_err() || r.is_ok_and(|v| (v - want).abs() < 1e-9);
    let (r1, r2, r3, r4) = (convert(10.0, &dc, &c), convert(18.0, &df, &c), convert(10.0, &dc, &f), convert(18.0, &df, &f));
    assert!(ok(r1.clone(), 10.0), "10 Δ°C to °C = {r1:?}");
    assert!(ok(r2.clone(), 10.0), "18 Δ°F to °C = {r2:?}");
    assert!(ok(r3.clone(), 18.0), "10 Δ°C to °F = {r3:?}");
    assert!(ok(r4.clone(), 18.0), "18 Δ°F to °F = {r4:?}");
}

#[test]
fn edge_temperature_absolute_to_delta_is_not_silent() {
    // 절대 20 °C 를 Δ°C 로 'to' 하면 293.15 같은 값이 나오면 안 된다. 허용: 오류.
    let t = UnitTable::builtin();
    let r1 = convert(20.0, &u(&t, "°C"), &u(&t, "Δ°C"));
    let r2 = convert(68.0, &u(&t, "°F"), &u(&t, "Δ°F"));
    assert!(r1.is_err(), "20 °C to Δ°C = {r1:?}");
    assert!(r2.is_err(), "68 °F to Δ°F = {r2:?}");
}

#[test]
fn edge_kelvin_stays_free_with_absolute_and_interval() {
    // K 는 절대·차이 양쪽으로 받는다(NIST B.8 interval 행 ×1, °C = K − 273.15). 표지 오류가 나면 안 된다.
    let t = UnitTable::builtin();
    let (k, c, dc) = (u(&t, "K"), u(&t, "°C"), u(&t, "Δ°C"));
    assert!(close(convert(20.0, &c, &k).unwrap(), 293.15, 1e-12));
    assert!(close(convert(300.0, &k, &c).unwrap(), 26.85, 1e-12));
    assert!(close(convert(10.0, &dc, &k).unwrap(), 10.0, 1e-12));
    assert!(close(convert(10.0, &k, &dc).unwrap(), 10.0, 1e-12));
}

// ---------------------------------------------------------------- 유리수 지수·차원
#[test]
fn golden_rational_exponents() -> R {
    let t = UnitTable::builtin();
    let half = exponent(1, 2)?;
    let kic = u(&t, "MPa").checked_mul(&u(&t, "m").checked_pow(half)?)?;
    // Pa = [-1,1,-2] · m^(1/2)
    let want = Dim::new([Ratio::new(-1, 2), Ratio::new(1, 1), Ratio::new(-2, 1), 0.into(), 0.into(), 0.into(), 0.into(), 0.into()])?;
    assert_eq!(kic.dim, want);
    assert!(close(kic.factor, 1e6, 1e-15));
    // 0.5 와 (1/2), 2/4, 사각 거듭제곱 뒤 제곱근이 같은 차원·배율
    let alt = u(&t, "MPa").checked_mul(&u(&t, "m").checked_pow(exponent(2, 4)?)?)?;
    let alt2 = u(&t, "MPa").checked_pow(exponent(2, 1)?)?.checked_mul(&u(&t, "m"))?.checked_pow(half)?;
    assert_eq!(kic.dim, alt.dim);
    assert_eq!(kic.dim, alt2.dim);
    assert!(close(kic.factor, alt2.factor, 1e-14));
    // 1 MPa√m → ksi√in = 1e6/6.894757293168361e6 / sqrt(0.0254) ... = 0.9100...
    let ksi_rt_in = u(&t, "ksi").checked_mul(&u(&t, "in").checked_pow(half)?)?;
    let got = convert(1.0, &kic, &ksi_rt_in)?;
    let want = 1e6 / 6894757.293168361 / 0.0254f64.sqrt();
    assert!(close(got, want, 1e-13), "{got} {want}");
    assert!((got - 0.9101).abs() < 1e-4); // 널리 쓰이는 값 1 ksi√in = 1.0988 MPa√m
    // 부호·0 지수·음의 분모·(m^(1/3))^3
    assert_eq!(exponent(1, -2)?, Ratio::new(-1, 2));
    assert_eq!(exponent(0, -7)?, Ratio::new(0, 1));
    assert_eq!(*exponent(0, -7)?.denom(), 1);
    assert_eq!(exponent(6, 4)?, Ratio::new(3, 2));
    let cube = u(&t, "m").checked_pow(exponent(1, 3)?)?.checked_pow(exponent(3, 1)?)?;
    assert_eq!(cube.dim, d(L));
    assert!(close(cube.factor, 1.0, 1e-15));
    let zero = u(&t, "km").checked_pow(exponent(0, 1)?)?;
    assert!(zero.dim.is_dimensionless() && zero.factor == 1.0);
    let inv = u(&t, "mm").checked_pow(exponent(-1, 2)?)?;
    assert_eq!(inv.dim, Dim::new([Ratio::new(-1, 2), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into()])?);
    assert!(close(inv.factor, 1e-3f64.powf(-0.5), 1e-14));
    // 같은 Dim 은 정규형이라 ==·해시가 맞는다
    assert_eq!(
        Dim::new([Ratio::new_raw(2, 4), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into()])?,
        Dim::new([Ratio::new(1, 2), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into()])?
    );
    Ok(())
}

#[test]
fn edge_exponent_overflow_is_err_not_panic() -> R {
    let t = UnitTable::builtin();
    assert_eq!(exponent(1, 0).unwrap_err(), UnitError::InvalidExponent);
    assert_eq!(exponent(0, 0).unwrap_err(), UnitError::InvalidExponent);
    assert_eq!(exponent(i32::MIN, -1).unwrap_err(), UnitError::ExponentOverflow);
    assert!(exponent(i32::MIN, 1).is_ok());
    assert!(exponent(i32::MAX, i32::MIN).is_ok() || exponent(i32::MAX, i32::MIN).is_err());
    assert!(exponent(i32::MIN, i32::MIN)? == Ratio::new(1, 1));
    // raw Ratio 유입
    assert!(Dim::new([Ratio::new_raw(1, 0), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into()]).is_err());
    assert!(Dim::new([Ratio::new_raw(i32::MIN, -1), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into(), 0.into()]).is_err());
    let m = u(&t, "m");
    assert!(m.checked_pow(Ratio::new_raw(1, 0)).is_err());
    assert!(m.checked_pow(Ratio::new_raw(i32::MIN, -1)).is_err());
    // 곱·나눗셈·거듭제곱 오버플로
    let big = Dim::from_integers([i32::MAX; 8]);
    assert_eq!(big.checked_mul(&big).unwrap_err(), UnitError::ExponentOverflow);
    assert_eq!(big.checked_pow(Ratio::new(2, 1)).unwrap_err(), UnitError::ExponentOverflow);
    let neg = Dim::from_integers([i32::MIN; 8]);
    assert_eq!(neg.checked_div(&big).unwrap_err(), UnitError::ExponentOverflow);
    assert!(neg.checked_pow(Ratio::new(-1, 1)).is_err());
    assert!(big.checked_div(&big)?.is_dimensionless());
    assert!(neg.checked_div(&neg)?.is_dimensionless());
    let m_big = m.checked_pow(exponent(i32::MAX, 1)?)?;
    assert!(m_big.checked_pow(exponent(i32::MAX, 1)?).is_err());
    assert!(m_big.checked_mul(&m_big).is_err());
    // 분모 오버플로
    let third = m.checked_pow(exponent(1, 3)?)?;
    assert!(third.checked_pow(exponent(1, i32::MAX)?).is_err());
    // 배율 오버플로/언더플로: Err, 패닉 없음
    assert!(u(&t, "Qm").checked_pow(exponent(i32::MAX, 1)?).is_err());
    assert!(u(&t, "qm").checked_pow(exponent(i32::MAX, 1)?).is_err());
    assert!(u(&t, "Qm").checked_mul(&u(&t, "Qm"))?.factor.is_finite());
    let mut x = u(&t, "Qm");
    for _ in 0..12 {
        match x.checked_mul(&x) {
            Ok(y) => x = y,
            Err(e) => {
                assert!(matches!(e, UnitError::InvalidFactor | UnitError::ExponentOverflow));
                break;
            }
        }
    }
    // Meta 쪽
    let mm = Meta::linear(big.clone());
    assert!(mm.mul(&mm).is_err() && mm.pow(Ratio::new(2, 1)).is_err());
    Ok(())
}

#[test]
fn property_dim_axes_order() {
    // 파일·IPC 계약 L M T Θ I N J $
    let order = [
        Axis::Length, Axis::Mass, Axis::Time, Axis::Temperature, Axis::Current, Axis::Amount,
        Axis::LuminousIntensity, Axis::Currency,
    ];
    for (i, ax) in order.into_iter().enumerate() {
        let mut e = [0; 8];
        e[i] = 1;
        assert_eq!(Dim::base(ax), d(e));
    }
}

// ---------------------------------------------------------------- 경계·화폐·사용자 정의
#[test]
fn golden_currency_and_user_units() -> R {
    let mut t = UnitTable::builtin();
    let dollar = u(&t, "$");
    // 5 $/kg
    let per_kg = dollar.checked_div(&u(&t, "kg"))?;
    assert_eq!(per_kg.dim, d([0, -1, 0, 0, 0, 0, 0, 1]));
    let price = Q::new(5.0, &per_kg);
    assert_eq!(price.v, 5.0);
    // unit KRW := 0.0007 $ (두 경로 모두)
    t.define("KRW", (0.0007, d([0, 0, 0, 0, 0, 0, 0, 1])))?;
    let jpy = Unit::linear("0.0065", 0.0065, Dim::default())?.checked_mul(&dollar)?;
    t.define("JPY", jpy)?;
    assert_eq!(u(&t, "JPY").name, "JPY");
    assert_eq!(u(&t, "JPY").dim, dollar.dim);
    assert!(close(convert(1000.0, &u(&t, "KRW"), &dollar)?, 0.7, 1e-15));
    assert!(close(convert(1.0, &dollar, &u(&t, "KRW"))?, 1.0 / 0.0007, 1e-15));
    // 5 KRW/kg = 0.0035 $/kg ; 화폐는 다른 차원과 섞이지 않음
    let krw_kg = u(&t, "KRW").checked_div(&u(&t, "kg"))?;
    assert!(close(convert(5.0, &krw_kg, &per_kg)?, 0.0035, 1e-15));
    assert_eq!(convert(1.0, &u(&t, "KRW"), &u(&t, "kg")).unwrap_err(), UnitError::DimensionMismatch);
    assert_eq!(Q::new(1.0, &u(&t, "KRW")).add(&Q::new(1.0, &u(&t, "m"))).unwrap_err(), UnitError::DimensionMismatch);
    // 내장 환율은 없다
    for n in ["KRW", "USD", "EUR", "JPY", "₩", "€", "￦"] {
        assert!(UnitTable::builtin().lookup(n).is_err(), "{n} 내장");
    }
    // 접두: k$ 는 없어도 되지만 정의하면 된다
    t.define("k$", (1000.0, dollar.dim.clone()))?;
    Ok(())
}

#[test]
fn edge_define_validation_and_atomicity() {
    let mut t = UnitTable::builtin();
    let n0 = t.len();
    let len = d(L);
    // 중복(내장·접두 조합·특수 이름)
    for name in ["m", "km", "Pa", "ft", "°C", "Δ°C", "rad/s", "min", "$", "µm", "μm", "um", "%", "°"] {
        assert_eq!(t.define(name, (1.0, len.clone())).unwrap_err(), UnitError::DuplicateUnit(name.into()), "{name}");
    }
    // 이름 검증
    for name in ["", " ", "a b", "a\tb", "x\n", "\u{0}", "\u{7f}", " m"] {
        assert_eq!(t.define(name, (1.0, len.clone())).unwrap_err(), UnitError::InvalidName, "{name:?}");
    }
    // 배율 검증
    for f in [0.0, -1.0, -0.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(t.define("bad", (f, len.clone())).unwrap_err(), UnitError::InvalidFactor, "{f}");
    }
    assert_eq!(t.len(), n0, "실패한 정의가 표를 바꿈");
    assert!(t.lookup("bad").is_err());
    // 성공 뒤 같은 이름 재정의 오류, 대소문자 다른 이름은 별개
    t.define("stadium", (201.168, len.clone())).expect("define");
    assert!(close(u(&t, "stadium").factor, 201.168, 1e-15));
    assert!(t.define("stadium", (1.0, len.clone())).is_err());
    assert!(t.define("Furlong", (1.0, len.clone())).is_ok());
    assert!(t.is_unit("stadium") && !t.is_unit("stadiums"));
    // 아주 작은/큰 유한 배율
    assert!(t.define("tiny", (f64::MIN_POSITIVE, len.clone())).is_ok());
    assert!(t.define("huge", (f64::MAX, len.clone())).is_ok());
    // 정의된 단위로 곱하면 오버플로 → Err
    let huge = u(&t, "huge");
    assert!(huge.checked_mul(&huge).is_err());
    assert!(from_unit(2.0, &huge).is_err());
}

#[test]
fn edge_invisible_and_confusable_names_rejected() {
    // 눈에 안 보이는 글자가 든 이름은 같아 보이는 이름을 낳는다.
    let mut t = UnitTable::builtin();
    for name in ["m\u{200B}", "\u{200B}", "m\u{FEFF}", "ft\u{200D}", "a\u{202E}b"] {
        assert!(t.define(name, (1.0, d(L))).is_err(), "{name:?} 정의가 받아들여짐");
    }
}

#[test]
fn edge_nonfinite_and_extreme_values() -> R {
    let t = UnitTable::builtin();
    let (m, km) = (u(&t, "m"), u(&t, "km"));
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(from_unit(x, &m).unwrap_err(), UnitError::NonFiniteValue);
        assert!(convert(x, &m, &km).is_err());
        assert!(to_unit(x, &m.meta(), &km).is_err());
    }
    assert!(from_unit(f64::MAX, &m).is_ok());
    assert!(from_unit(f64::MAX, &km).is_err()); // 곱이 오버플로
    assert!(from_unit(1e300, &u(&t, "Qm")).is_err());
    assert!(convert(f64::MAX, &m, &u(&t, "qm")).is_err()); // 나눗셈 오버플로
    assert!(convert(f64::MAX, &km, &m).is_err());
    // 0·음수·-0
    assert_eq!(convert(0.0, &m, &km)?, 0.0);
    assert!(close(convert(-1500.0, &m, &km)?, -1.5, 1e-15));
    assert_eq!(from_unit(-0.0, &m)?.0, 0.0);
    // 0 Hz·0 rpm 도 표지가 있다
    assert_eq!(from_unit(0.0, &u(&t, "Hz"))?.1.period, Period::Cycle);
    // 스칼라 연산 입력 검사
    let f = Q::new(1.0, &u(&t, "Hz"));
    for s in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(f.scale(s, ScalarOp::Mul).is_err() && f.scale(s, ScalarOp::Div).is_err(), "{s}");
    }
    assert!(f.scale(0.0, ScalarOp::Div).is_err());
    assert!(f.scale(-0.0, ScalarOp::Div).is_err());
    assert!(f.scale(0.0, ScalarOp::Mul).is_ok());
    // 아주 큰 값이 든 표지 연산
    assert!(Q::new(1e300, &u(&t, "Hz")).scale(TAU, ScalarOp::Mul).is_ok()); // v 는 inf 일 수 있다(호출자 몫)
    Ok(())
}

#[test]
fn edge_underflow_to_zero_is_not_silent() {
    // 0 이 아닌 입력이 단위 환산으로 0 이 되면 값이 조용히 사라진다. 허용: 오류.
    let t = UnitTable::builtin();
    let r = from_unit(1e-300, &u(&t, "qm"));
    assert!(r.is_err() || r.as_ref().is_ok_and(|(v, _)| *v != 0.0), "1e-300 qm → {r:?}");
    let r = from_unit(5e-324, &u(&t, "mm"));
    assert!(r.is_err() || r.as_ref().is_ok_and(|(v, _)| *v != 0.0), "5e-324 mm → {r:?}");
}

#[test]
fn edge_invalid_meta_never_panics() {
    // 밖에서 만든 어긋난 Meta 도 오류로 끝나야 한다.
    let bad = [
        Meta { dim: d(L), period: Period::Cycle, affine: Affine::None },
        Meta { dim: d(L), period: Period::None, affine: Affine::AbsTemp },
        Meta { dim: d(FREQ), period: Period::Angle, affine: Affine::AbsTemp },
    ];
    let ok = Meta::linear(d(L));
    for m in &bad {
        assert!(m.validate().is_err());
        assert!(m.add(&ok).is_err() && ok.add(m).is_err());
        assert!(m.sub(&ok).is_err());
        assert!(m.mul(&ok).is_err() && ok.mul(m).is_err());
        assert!(m.div(&ok).is_err());
        assert!(m.pow(Ratio::new(2, 1)).is_err());
        assert!(m.scale(2.0, ScalarOp::Mul).is_err());
        assert!(m.compare(&ok).is_err());
        assert!(m.conversion(&ok).is_err());
    }
}

#[test]
fn edge_every_table_unit_survives_extreme_inputs() {
    let t = UnitTable::builtin();
    let xs = [0.0, -0.0, 1.0, -1.0, 1e-300, 1e300, -1e300, f64::MAX, f64::MIN, f64::MIN_POSITIVE, 5e-324, f64::NAN, f64::INFINITY, 123.456];
    let mut bad = Vec::new();
    for (name, un) in t.iter() {
        for x in xs {
            if let Ok((si, meta)) = from_unit(x, un) {
                    if !si.is_finite() {
                        bad.push(format!("{name} {x}: 비유한 {si}"));
                    }
                    if let Ok(back) = to_unit(si, &meta, un) {
                        // 선형 단위는 정상 범위에서 왕복 오차가 4 ulp 안
                        if un.affine != Affine::AbsTemp && x.is_normal() && si.is_normal() && !close(back, x, 1e-15) {
                            bad.push(format!("{name} {x}: 왕복 {back}"));
                        }
                    }
            }
        }
    }
    assert!(bad.is_empty(), "{} 건 {:#?}", bad.len(), &bad[..bad.len().min(10)]);
}

#[test]
fn property_pairwise_consistency_across_table() -> R {
    // 같은 차원·호환 표지 단위 쌍에서 a→b→a 와 a→b→c = a→c (선형 단위, 4 ulp×n).
    let t = UnitTable::builtin();
    let all: Vec<&Unit> = t.iter().map(|(_, un)| un).filter(|un| un.affine != Affine::AbsTemp).collect();
    let mut bad = Vec::new();
    for (i, a) in all.iter().enumerate().step_by(3) {
        for b in all.iter().skip(i % 5).step_by(11) {
            if a.dim != b.dim || a.period.compatible(b.period).is_err() {
                continue;
            }
            let (Ok(ab), Ok(ba)) = (convert(1.0, a, b), convert(1.0, b, a)) else { continue };
            if !close(ab * ba, 1.0, 1e-14) {
                bad.push(format!("{}↔{}: {}", a.name, b.name, ab * ba));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
    Ok(())
}

// ---------------------------------------------------------------- 속성(독립 오라클)
proptest! {
    #[test]
    fn property_fahrenheit_celsius_kelvin_oracle(x in -450.0f64..5000.0) {
        let t = UnitTable::builtin();
        let (c, f, k) = (u(&t, "°C"), u(&t, "°F"), u(&t, "K"));
        // [NIST811-B8] t/°C = (t/°F − 32)/1.8, T/K = t/°C + 273.15
        let want_c = (x - 32.0) / 1.8;
        prop_assert!((convert(x, &f, &c).unwrap() - want_c).abs() < 1e-10);
        prop_assert!((convert(x, &f, &k).unwrap() - (want_c + 273.15)).abs() < 1e-10);
        prop_assert!((convert(convert(x, &f, &c).unwrap(), &c, &f).unwrap() - x).abs() < 1e-9);
    }

    #[test]
    fn property_length_round_trip_against_exact_ratios(x in -1e12f64..1e12) {
        let t = UnitTable::builtin();
        // 1 in = 0.0254 m, 1 ft = 12 in, 1 yd = 3 ft, 1 mi = 1760 yd (모두 정확, NIST B.8)
        let (inch, ft, yd, mi) = (u(&t, "in"), u(&t, "ft"), u(&t, "yd"), u(&t, "mi"));
        prop_assert!(close(convert(x, &ft, &inch).unwrap(), x * 12.0, 1e-14));
        prop_assert!(close(convert(x, &yd, &ft).unwrap(), x * 3.0, 1e-14));
        prop_assert!(close(convert(x, &mi, &yd).unwrap(), x * 1760.0, 1e-14));
        prop_assert!(close(convert(x, &u(&t, "h"), &u(&t, "min")).unwrap(), x * 60.0, 1e-14));
        prop_assert!(close(convert(x, &u(&t, "psi"), &u(&t, "ksi")).unwrap(), x / 1000.0, 1e-14));
    }

    #[test]
    fn property_exponent_normalization(n in -50000i32..50000, dd in prop_oneof![-50000i32..-1, 1i32..50000], k in 1i32..1000) {
        let a = exponent(n, dd).unwrap();
        let b = exponent(n.saturating_mul(k) , dd.saturating_mul(k));
        if n.checked_mul(k).is_some() && dd.checked_mul(k).is_some() {
            prop_assert_eq!(a, b.unwrap());
        }
        prop_assert!(*a.denom() > 0);
    }

    #[test]
    fn property_period_only_changes_at_exact_tau(s in -1e6f64..1e6) {
        prop_assume!(s != TAU);
        prop_assert_eq!(scale_period(Period::Cycle, s, ScalarOp::Mul), Period::Cycle);
        prop_assert_eq!(scale_period(Period::Angle, s, ScalarOp::Div), Period::Angle);
    }
}
