//! 결과 서식(W6-5 P2-X7a, features.md 77·78줄): 수 하나를 유효숫자·공학/과학 표기·분수·진법·0 임계값으로 보이는 글로 바꾼다.
//! 표시 전용 — 값은 바꾸지 않고 글만 만든다. 기본(`Auto`)은 호출자의 기존 글(pad-core `number_text`)을 그대로 쓴다.
//! 반올림은 Rust `format!` 의 정확한 십진 전개(이진 값 그대로, 동률은 짝수 쪽)를 쓴다.
//! 근거: 항목은 Mathcad 결과 서식(https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/formatting_results.html)의
//! 소수 자리·유효숫자·공학/과학·분수·진법·임계값과 같은 갈래이며, 글 모양과 기본값은 모두 `[AI 제안]` 이다.

/// 표기 방식. `Auto` 는 서식 없음(호출자의 기존 글).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Notation {
    #[default]
    Auto,
    /// 소수 자리 `digits` 개(고정 소수점).
    Fixed,
    /// 유효숫자 `digits` 개(끝 0 을 남김).
    Sig,
    /// 과학 표기: 유효숫자 `digits` 개, `d.ddde±n`.
    Sci,
    /// 공학 표기: 지수가 3 의 배수, 유효숫자 `digits` 개.
    Eng,
    /// 분수 `p/q`(분모 `max_den` 이하, 상대 오차 1e-9 안일 때만).
    Fraction,
    /// 정수를 `0b`·`0o`·`0x` 로(`base` 2·8·16).
    Radix,
}

/// `[AI 제안]` 기본값: 자릿수 6, 진법 16, 분모 상한 1000, 임계값 0(끔).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResultFormat {
    pub notation: Notation,
    pub digits: usize,
    pub base: u32,
    pub max_den: u64,
    /// 절댓값이 이보다 작은 유한 수는 `0` 으로 보인다(Mathcad 0 표시 임계값 갈래). 0 이면 끔.
    pub zero_below: f64,
}

impl Default for ResultFormat {
    fn default() -> Self {
        Self { notation: Notation::Auto, digits: 6, base: 16, max_den: 1000, zero_below: 0.0 }
    }
}

const MAX_SIG: usize = 17; // f64 가 가르는 십진 유효숫자 상한
const MAX_FIXED: usize = 20;
const MAX_DEN: u64 = 1_000_000;

/// 유효숫자 `n` 개로 반올림한 (음수인가, 숫자 글, 10 지수). 값 = d₁.d₂…×10^지수.
fn sci_parts(x: f64, n: usize) -> (bool, String, i32) {
    let s = format!("{:.*e}", n - 1, x.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    (x.is_sign_negative() && x != 0.0, m.replace('.', ""), e.parse().unwrap_or(0))
}

fn point(digits: &str, int_len: usize) -> String {
    match digits.split_at_checked(int_len) {
        Some((i, f)) if !f.is_empty() => format!("{i}.{f}"),
        _ => digits.to_owned(),
    }
}

fn signed(neg: bool, body: String) -> String {
    if neg { format!("-{body}") } else { body }
}

fn sig(x: f64, n: usize) -> String {
    if x == 0.0 {
        return "0".into();
    }
    let (neg, d, e) = sci_parts(x, n);
    let body = if (-5..n as i32).contains(&e) {
        if e >= 0 { point(&d, e as usize + 1) } else { format!("0.{}{d}", "0".repeat((-e - 1) as usize)) }
    } else {
        format!("{}e{e}", point(&d, 1))
    };
    signed(neg, body)
}

fn sci(x: f64, n: usize) -> String {
    let (neg, d, e) = sci_parts(x, n);
    signed(neg, format!("{}e{e}", point(&d, 1)))
}

fn eng(x: f64, n: usize) -> String {
    let (neg, mut d, e) = sci_parts(x, n);
    let shift = e.rem_euclid(3) as usize;
    while d.len() < shift + 1 {
        d.push('0');
    }
    signed(neg, format!("{}e{}", point(&d, shift + 1), e - shift as i32))
}

fn fixed(x: f64, n: usize) -> String {
    if x.abs() >= 1e21 {
        return sci(x, (n + 1).min(MAX_SIG)); // 아주 큰 값의 수백 자리 전개를 막는다
    }
    let s = format!("{x:.n$}");
    // 반올림해 0 이 된 음수(-0.00)는 부호를 뗀다.
    match s.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| c == '0' || c == '.') => rest.to_owned(),
        _ => s,
    }
}

/// 연분수 수렴분수 중 분모가 `max_den` 이하이고 상대 오차 1e-9 안인 가장 작은 분모. 없으면 None.
fn fraction(x: f64, max_den: u64) -> Option<String> {
    if x == 0.0 {
        return Some("0".into());
    }
    let a = x.abs();
    if a >= 1e12 {
        return None; // p 가 f64 정밀도를 넘어 분수가 뜻이 없다
    }
    let max_den = u128::from(max_den.clamp(1, MAX_DEN));
    let (mut h1, mut h2, mut k1, mut k2) = (1_u128, 0_u128, 0_u128, 1_u128);
    let mut r = a;
    for _ in 0..64 {
        let t = r.floor();
        let (h, k) = (t as u128 * h1 + h2, t as u128 * k1 + k2);
        if k > max_den {
            return None;
        }
        if ((h as f64 / k as f64) - a).abs() <= a * 1e-9 {
            let body = if k == 1 { h.to_string() } else { format!("{h}/{k}") };
            return Some(signed(x < 0.0, body));
        }
        (h2, h1, k2, k1) = (h1, h, k1, k);
        let frac = r - t;
        if frac < 1e-15 {
            return None;
        }
        r = 1.0 / frac;
    }
    None
}

fn radix(x: f64, base: u32) -> Option<String> {
    if x.fract() != 0.0 || x.abs() > 9_007_199_254_740_992.0 {
        return None;
    }
    let n = x.abs() as u64;
    let body = match base {
        2 => format!("{n:#b}"),
        8 => format!("{n:#o}"),
        16 => format!("{n:#X}"),
        _ => return None,
    };
    Some(signed(x < 0.0, body))
}

/// 수 하나의 서식 글. None 이면 이 서식이 다루지 않는 값(`Auto`, 비유한 수, 분수·진법에 안 맞는 값)이라
/// 호출자가 기존 글을 쓴다. 임계값 미만은 `0`.
pub fn format_number(x: f64, f: &ResultFormat) -> Option<String> {
    if !x.is_finite() {
        return None;
    }
    if x.abs() < f.zero_below {
        return Some("0".into());
    }
    let n = f.digits.clamp(1, MAX_SIG);
    match f.notation {
        Notation::Auto => None,
        Notation::Fixed => Some(fixed(x, f.digits.min(MAX_FIXED))),
        Notation::Sig => Some(sig(x, n)),
        Notation::Sci => Some(sci(x, n)),
        Notation::Eng => Some(eng(x, n)),
        Notation::Fraction => fraction(x, f.max_den),
        Notation::Radix => radix(x, f.base),
    }
}
