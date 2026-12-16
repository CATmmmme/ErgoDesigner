//! 특수 함수(Bessel·Γ·B·조합·gcd/lcm)·GCI·증기표 연결(W4-6 F4). 기존 erf·erfc 는 builtin_p1.rs.
//! 이름은 Mathcad 도움말을 따른다: J0 J1 Jn Y0 Y1 Yn I0 I1 In K0 K1 Kn (about_bessel_functions), combin permut gcd lcm (about_combinatorial_analysis).
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_bessel_functions.html (조회 2026-11-09)
//! 도움말에 없는 이름은 `[사용자 2026-11-09]`: Gamma lnGamma Beta GammaP GammaQ BetaInc, gci, steam psat Tsat.
//! 인자·결과 변환과 오류·취소는 [`super::convert`] 를 쓴다.
use super::{
    arity,
    convert::{CancelBridge, num, real_vec, scalar_value},
};
use crate::{
    Value,
    value::{Work, error},
};
use indexmap::IndexMap;
use pad_num::{gci, special as sp, steam};
use pad_units::{Affine, Axis, Dim, Meta};

pub(super) const NAMES: &[&str] = &[
    "J0", "J1", "Jn", "Y0", "Y1", "Yn", "I0", "I1", "In", "K0", "K1", "Kn", "Gamma", "lnGamma",
    "Beta", "GammaP", "GammaQ", "BetaInc", "combin", "permut", "gcd", "lcm", "gci", "steam",
    "psat", "Tsat",
];

type Bessel = fn(f64, f64) -> pad_num::Result<f64>;

fn bessel(name: &str) -> Option<Bessel> {
    match name.as_bytes().first() {
        Some(b'J') => Some(sp::bessel_j),
        Some(b'Y') => Some(sp::bessel_y),
        Some(b'I') => Some(sp::bessel_i),
        Some(b'K') => Some(sp::bessel_k),
        _ => None,
    }
}

/// 0 이상의 정수(f64 가 정확히 세는 2^53 까지).
fn count(v: &Value) -> Result<u64, Value> {
    let x = v.real_number()?;
    if x.fract() != 0.0 || !(0.0..=9_007_199_254_740_992.0).contains(&x) {
        return Err(error("domain_error", "0 이상의 정수가 필요합니다"));
    }
    Ok(x as u64)
}

fn plain(r: pad_num::Result<f64>) -> Result<Value, Value> {
    Ok(scalar_value(num(r)?, Meta::default()))
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    work.check()?;
    match (name, args) {
        ("J0" | "J1" | "Y0" | "Y1" | "I0" | "I1" | "K0" | "K1", [x]) => {
            let f = bessel(name).ok_or_else(|| arity(name))?;
            plain(f(
                if name.ends_with('1') { 1.0 } else { 0.0 },
                x.real_number()?,
            ))
        }
        ("Jn" | "Yn" | "In" | "Kn", [n, x]) => {
            let f = bessel(name).ok_or_else(|| arity(name))?;
            plain(f(n.real_number()?, x.real_number()?))
        }
        ("Gamma", [z]) => plain(sp::gamma(z.real_number()?)),
        ("Gamma", [a, x]) => plain(sp::upper_gamma(a.real_number()?, x.real_number()?)),
        ("lnGamma", [z]) => plain(sp::ln_gamma(z.real_number()?)),
        ("Beta", [a, b]) => plain(sp::beta(a.real_number()?, b.real_number()?)),
        ("GammaP", [a, x]) => plain(sp::gamma_p(a.real_number()?, x.real_number()?)),
        ("GammaQ", [a, x]) => plain(sp::gamma_q(a.real_number()?, x.real_number()?)),
        ("BetaInc", [a, b, x]) => plain(sp::beta_inc(
            a.real_number()?,
            b.real_number()?,
            x.real_number()?,
        )),
        ("combin", [n, k]) => plain(sp::ncr(count(n)?, count(k)?)),
        ("permut", [n, k]) => plain(sp::npr(count(n)?, count(k)?)),
        ("gcd" | "lcm", [first, rest @ ..]) if !rest.is_empty() => {
            let mut acc = count(first)?;
            for v in rest {
                let b = count(v)?;
                acc = if name == "gcd" {
                    sp::gcd(acc, b)
                } else {
                    num(sp::lcm(acc, b))?
                };
            }
            if acc > 9_007_199_254_740_992 {
                return Err(error("domain_error", "lcm 이 2^53 을 넘습니다"));
            }
            Ok(Value::number(acc as f64))
        }
        ("gci", [values, sizes]) => grid_convergence(work, values, sizes),
        ("steam", [prop, pair, a, b]) => steam_props(work, prop, pair, a, b),
        ("psat", [t]) => {
            let p = num(steam::psat(temperature(t)?))?;
            Ok(scalar_value(p * 1e6, Meta::linear(PRESSURE.dim())))
        }
        ("Tsat", [p]) => {
            let t = num(steam::tsat(pressure(p)?))?;
            Ok(scalar_value(t, Meta::linear(Dim::base(Axis::Temperature))))
        }
        _ => Err(arity(name)),
    }
}

/// `gci(값들, 격자크기들)` — 거친 → 촘촘한 순 벡터. 결과는 Record: method(글), ratio·order·gci(무차원), extrap(값의 단위).
/// 재지 못한 칸은 필드를 뺀다(예: 격자 둘이면 order·extrap 없음).
fn grid_convergence(work: &Work<'_>, values: &Value, sizes: &Value) -> Result<Value, Value> {
    let ((v, vmeta), (h, _)) = (real_vec(work, values)?, real_vec(work, sizes)?);
    let g = gci::richardson(&v, &h);
    let method = match g.method {
        gci::Method::Richardson => "richardson",
        gci::Method::Oscillatory => "oscillatory",
        gci::Method::Diverging => "diverging",
        gci::Method::Stagnant => "stagnant",
        gci::Method::TwoGrid => "two_grid",
        gci::Method::Insufficient => "insufficient",
    };
    let mut fields = IndexMap::new();
    fields.insert("method".to_string(), Value::Str(method.into()));
    for (key, x, meta) in [
        ("ratio", g.r, Meta::default()),
        ("order", g.order, Meta::default()),
        ("extrap", g.extrap, vmeta),
        ("gci", g.gci, Meta::default()),
    ] {
        if let Some(x) = x {
            let value = scalar_value(x, meta);
            if value.is_error() {
                return Err(value);
            }
            fields.insert(key.to_string(), value);
        }
    }
    Ok(Value::Record {
        fields,
        validity: crate::Validity::Complete,
    })
}

// ---------------------------------------------------------------- 증기표(IAPWS-IF97)

/// 단위 있는 입력의 차원(L M T Θ 지수). 값은 이미 SI(Pa·K·J/kg·J/(kg·K))다.
struct Quantity(i32, i32, i32, i32);

const PRESSURE: Quantity = Quantity(-1, 1, -2, 0);
const ENERGY: Quantity = Quantity(2, 0, -2, 0);
const ENTROPY: Quantity = Quantity(2, 0, -2, -1);
const VOLUME: Quantity = Quantity(3, -1, 0, 0);
const DENSITY: Quantity = Quantity(-3, 1, 0, 0);
const SPEED: Quantity = Quantity(1, 0, -1, 0);
const TEMPERATURE: Quantity = Quantity(0, 0, 0, 1);

impl Quantity {
    fn dim(&self) -> Dim {
        Dim::from_integers([self.0, self.1, self.2, self.3, 0, 0, 0, 0])
    }

    fn read(&self, v: &Value, what: &str) -> Result<f64, Value> {
        let (z, meta) = v.scalar()?;
        if z.im != 0.0 {
            return Err(error("type_error", format!("{what}은 실수여야 합니다")));
        }
        if meta.dim != self.dim() {
            return Err(error(
                "unit_mismatch",
                format!("{what}의 단위가 맞지 않습니다"),
            ));
        }
        if meta.affine == Affine::Interval {
            return Err(error(
                "unit_mismatch",
                format!("{what}에 온도 차는 쓸 수 없습니다(절대 온도 필요)"),
            ));
        }
        Ok(z.re)
    }
}

fn pressure(v: &Value) -> Result<f64, Value> {
    Ok(PRESSURE.read(v, "압력")? / 1e6) // Pa -> MPa
}

fn temperature(v: &Value) -> Result<f64, Value> {
    TEMPERATURE.read(v, "온도")
}

fn text(v: &Value) -> Result<&str, Value> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(error("type_error", "문자열이 필요합니다")),
    }
}

/// `steam(성질, 입력쌍, a, b)` — 성질 "p T v rho h s u cp cv w x region", 입력쌍 "pT ph ps Tx px"(a, b 순서).
/// 단위는 SI(Pa·K·m³/kg·J/kg…)로 돌려주고 보기 단위는 `to` 로 바꾼다. 범위 밖은 domain_error, 그 상태에 없는 성질(습증기의 cp·cv·w, 단상의 x)도 오류.
fn steam_props(
    work: &Work<'_>,
    prop: &Value,
    pair: &Value,
    a: &Value,
    b: &Value,
) -> Result<Value, Value> {
    let (prop, pair) = (text(prop)?, text(pair)?);
    let bridge = CancelBridge::new();
    bridge.poll(work);
    let token = bridge.token();
    let state = match pair {
        "pT" => steam::props_pt(pressure(a)?, temperature(b)?, token),
        "ph" => steam::props_ph(pressure(a)?, ENERGY.read(b, "엔탈피")? / 1e3, token),
        "ps" => steam::props_ps(pressure(a)?, ENTROPY.read(b, "엔트로피")? / 1e3, token),
        "Tx" => steam::props_tx(temperature(a)?, b.real_number()?, token),
        "px" => steam::props_px(pressure(a)?, b.real_number()?, token),
        _ => {
            return Err(error(
                "domain_error",
                format!("입력쌍은 pT·ph·ps·Tx·px 중 하나: {pair}"),
            ));
        }
    };
    let s = num(state)?;
    let missing = |v: Option<f64>| {
        v.ok_or_else(|| {
            error(
                "domain_error",
                format!(
                    "{prop} 는 이 상태(IF97 영역 {})에서 정의되지 않습니다",
                    s.region
                ),
            )
        })
    };
    // IF97 단위 MPa·kJ → SI.
    let (x, unit) = match prop {
        "p" => (s.p * 1e6, Some(PRESSURE)),
        "T" => (s.t, Some(TEMPERATURE)),
        "v" => (s.v, Some(VOLUME)),
        "rho" => (1.0 / s.v, Some(DENSITY)),
        "h" => (s.h * 1e3, Some(ENERGY)),
        "u" => (s.u * 1e3, Some(ENERGY)),
        "s" => (s.s * 1e3, Some(ENTROPY)),
        "cp" => (missing(s.cp)? * 1e3, Some(ENTROPY)),
        "cv" => (missing(s.cv)? * 1e3, Some(ENTROPY)),
        "w" => (missing(s.w)?, Some(SPEED)),
        "x" => (missing(s.x)?, None),
        "region" => (f64::from(s.region), None),
        _ => {
            return Err(error(
                "domain_error",
                format!("성질은 p T v rho h s u cp cv w x region 중 하나: {prop}"),
            ));
        }
    };
    Ok(scalar_value(
        x,
        unit.map_or_else(Meta::default, |q| Meta::linear(q.dim())),
    ))
}

#[cfg(test)]
mod tests {
    use crate::{Environment, Value, evaluate};
    use pad_parse::Kind;
    use pad_units::UnitTable;

    fn run(text: &str) -> Value {
        match pad_parse::parse(text, Kind::Fragment) {
            Ok(source) => evaluate(&source, &(), &UnitTable::builtin()).value,
            Err(e) => Value::Error {
                code: "parse_error".into(),
                msg: format!("{e:?}"),
                origin: None,
            },
        }
    }

    fn num(text: &str) -> f64 {
        let value = run(text);
        assert!(matches!(value, Value::Quantity { .. }), "{text}: {value:?}");
        if let Value::Quantity { v, .. } = value {
            v
        } else {
            f64::NAN
        }
    }

    fn code(text: &str) -> String {
        let value = run(text);
        assert!(value.is_error(), "{text}: 오류 아님 {value:?}");
        if let Value::Error { code, .. } = value {
            code
        } else {
            String::new()
        }
    }

    fn close(a: f64, b: f64, rel: f64) {
        assert!((a - b).abs() <= rel * b.abs().max(1e-300), "{a} vs {b}");
    }

    fn field(text: &str, key: &str) -> Option<Value> {
        let value = run(text);
        assert!(matches!(value, Value::Record { .. }), "{text}: {value:?}");
        if let Value::Record { fields, .. } = value {
            fields.get(key).cloned()
        } else {
            None
        }
    }

    fn field_num(text: &str, key: &str) -> f64 {
        let value = field(text, key);
        assert!(
            matches!(value, Some(Value::Quantity { .. })),
            "{text}.{key}: {value:?}"
        );
        if let Some(Value::Quantity { v, .. }) = value {
            v
        } else {
            f64::NAN
        }
    }

    // golden: Abramowitz & Stegun 표 9.1·9.8(Bessel), 6.1.8(Γ) — 인쇄 자릿수.
    #[test]
    fn golden_p_bessel_and_gamma_match_as_tables() {
        close(num("J0(1)"), 0.7651976866, 1e-9);
        close(num("J1(1)"), 0.4400505857, 1e-9);
        close(num("Y0(1)"), 0.0882569642, 1e-8);
        close(num("I0(1)"), 1.266065878, 1e-9);
        close(num("K0(1)"), 0.4210244382, 1e-9);
        close(num("Jn(2, 1)"), 0.1149034849, 1e-8);
        close(num("Gamma(5)"), 24.0, 1e-12);
        close(num("Gamma(0.5)"), std::f64::consts::PI.sqrt(), 1e-10);
        close(num("combin(5, 2)"), 10.0, 1e-15);
        close(num("permut(5, 2)"), 20.0, 1e-15);
    }

    #[test]
    fn regression_gcd_lcm_take_many_integers() {
        assert_eq!(num("gcd(12, 18, 30)"), 6.0);
        assert_eq!(num("lcm(4, 6, 10)"), 60.0);
    }

    #[test]
    fn edge_domain_and_arity_errors() {
        assert_eq!(code("Gamma(0)"), "domain_error");
        assert_eq!(code("combin(2, 5)"), "domain_error");
        assert_eq!(code("combin(2.5, 1)"), "domain_error");
        assert_eq!(code("gcd(4)"), "arity_error");
        assert_eq!(code("J0(1, 2)"), "arity_error");
        assert_eq!(code("Y0(0)"), "domain_error");
        assert_eq!(code("J0(1 m)"), "unit_mismatch");
    }

    // golden: Roache 방식 — 오차가 h^2 로 줄면 관측 차수 2, 외삽값 = 정답(f = 1 + h^2).
    #[test]
    fn golden_gci_recovers_second_order() {
        let text = "gci([1.16; 1.04; 1.01], [0.4; 0.2; 0.1])";
        assert!(matches!(field(text, "method"), Some(Value::Str(s)) if &*s == "richardson"));
        close(field_num(text, "order"), 2.0, 1e-9);
        close(field_num(text, "extrap"), 1.0, 1e-9);
    }

    #[test]
    fn edge_gci_two_grids_has_no_order() {
        let text = "gci([1.2; 1.1], [0.2; 0.1])";
        assert!(matches!(field(text, "method"), Some(Value::Str(s)) if &*s == "two_grid"));
        assert!(field(text, "order").is_none());
        assert!(field(text, "gci").is_some());
    }

    // golden: IAPWS R7-97(2012) Table 5(영역 1)·Table 15(영역 2) — 인쇄 9자리, 압력은 MPa·온도 K 로 넣고 kJ → J 로 받는다.
    #[test]
    fn golden_steam_if97_tables_5_and_15() {
        close(
            num("steam(\"h\", \"pT\", 3 MPa, 300 K)"),
            0.115331273e3 * 1e3,
            1e-8,
        );
        close(
            num("steam(\"v\", \"pT\", 3 MPa, 300 K)"),
            0.100215168e-2,
            1e-8,
        );
        close(
            num("steam(\"s\", \"pT\", 3 MPa, 300 K)"),
            0.392294792e3,
            1e-8,
        );
        close(
            num("steam(\"w\", \"pT\", 3 MPa, 300 K)"),
            0.150773921e4,
            1e-8,
        );
        close(
            num("steam(\"h\", \"pT\", 0.0035 MPa, 300 K)"),
            0.254991145e4 * 1e3,
            1e-8,
        );
        close(
            num("steam(\"cp\", \"pT\", 0.0035 MPa, 300 K)"),
            0.191300162e1 * 1e3,
            1e-8,
        );
        close(num("steam(\"region\", \"pT\", 3 MPa, 300 K)"), 1.0, 0.0);
        // Table 35·36(포화), Table 7(역식 T(p,h))
        close(num("psat(300 K)"), 0.353658941e-2 * 1e6, 1e-8);
        close(num("Tsat(0.1 MPa)"), 0.372755919e3, 1e-8);
        close(
            num("steam(\"T\", \"ph\", 3 MPa, 500 kJ/kg)"),
            0.391798509e3,
            2e-4,
        );
    }

    #[test]
    fn regression_steam_accepts_celsius_and_bar_and_round_trips() {
        let kelvin = num("steam(\"h\", \"pT\", 3 MPa, 300 K)");
        close(num("steam(\"h\", \"pT\", 30 bar, 26.85 °C)"), kelvin, 1e-9);
        // 기본식 다듬기(note-0374): (p,h) 로 되돌리면 입력 온도가 12자리까지 돌아온다.
        close(
            num("steam(\"T\", \"ph\", 3 MPa, steam(\"h\", \"pT\", 3 MPa, 400 K))"),
            400.0,
            1e-11,
        );
    }

    #[test]
    fn edge_steam_out_of_range_units_and_undefined_properties() {
        assert_eq!(code("steam(\"h\", \"pT\", 3 MPa, 3000 K)"), "domain_error");
        assert_eq!(code("steam(\"h\", \"pT\", 200 MPa, 400 K)"), "domain_error");
        assert_eq!(code("steam(\"h\", \"pT\", 3, 300 K)"), "unit_mismatch"); // 압력에 단위가 없음
        assert_eq!(code("steam(\"h\", \"pT\", 3 K, 300 K)"), "unit_mismatch");
        assert_eq!(code("steam(\"h\", \"pT\", 3 MPa, 300)"), "unit_mismatch");
        assert_eq!(code("steam(\"h\", \"abc\", 3 MPa, 300 K)"), "domain_error");
        assert_eq!(code("steam(\"zz\", \"pT\", 3 MPa, 300 K)"), "domain_error");
        assert_eq!(code("steam(\"x\", \"pT\", 3 MPa, 300 K)"), "domain_error"); // 단상에는 건도 없음
        assert_eq!(code("steam(\"cp\", \"Tx\", 400 K, 0.5)"), "domain_error"); // 습증기 cp 없음
        assert_eq!(code("steam(\"h\", \"Tx\", 400 K, 1.5)"), "domain_error");
        close(num("steam(\"x\", \"Tx\", 400 K, 0.5)"), 0.5, 1e-15);
        assert_eq!(code("Tsat(30 MPa)"), "domain_error");
    }

    // 취소 상태 환경에서는 호출 앞에서 멈춘다.
    #[test]
    fn edge_cancelled_environment_stops_before_calling() {
        struct Cancelled;
        impl Environment for Cancelled {
            fn lookup(&self, _: &pad_parse::Name) -> Option<Value> {
                None
            }
            fn cancelled(&self) -> bool {
                true
            }
        }
        let out = pad_parse::parse("J0(1)", Kind::Fragment)
            .map(|source| evaluate(&source, &Cancelled, &UnitTable::builtin()).value);
        assert!(matches!(out, Ok(Value::Error { ref code, .. }) if code == "cancelled"));
    }
}
