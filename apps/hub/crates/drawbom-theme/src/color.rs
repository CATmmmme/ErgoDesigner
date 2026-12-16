//! 색 하나의 계산 — 원본 mix·luminance·contrast·is_light·norm_hex·readable·saturday_color.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// 0xRRGGBB
pub(crate) type Rgb = u32;
pub(crate) type Colors = BTreeMap<&'static str, Rgb>;

pub(crate) const BLACK: Rgb = 0x000000;
pub(crate) const WHITE: Rgb = 0xffffff;

pub(crate) fn hex(c: Rgb) -> String {
    format!("#{c:06x}")
}

pub(crate) fn hex_map(colors: &Colors) -> Map<String, Value> {
    colors.iter().map(|(k, c)| (k.to_string(), hex(*c).into())).collect()
}

fn channels(c: Rgb) -> [f64; 3] {
    [16, 8, 0].map(|shift| f64::from(c >> shift & 0xff))
}

/// 파이썬 round 와 같은 짝수 반올림
fn from_channels(v: [f64; 3]) -> Rgb {
    v.iter().fold(0, |c, x| c << 8 | x.round_ties_even() as Rgb)
}

/// 원본 mix — `t`(0 = a, 1 = b) 비율로 섞기
pub(crate) fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let (a, b) = (channels(a), channels(b));
    from_channels([0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t))
}

fn luminance(c: Rgb) -> f64 {
    let [r, g, b] = channels(c).map(|v| {
        let v = v / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub(crate) fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub(crate) fn is_light(c: Rgb) -> bool {
    luminance(c) > 0.4
}

/// 원본 readable — 바탕 모두에서 대비 `ratio` 이상이 되게 검정·흰색 중 나은 쪽으로 민다. 못 맞추면 그대로.
pub(crate) fn readable(color: Rgb, backgrounds: &[Rgb], ratio: f64) -> Rgb {
    let worst = |c| backgrounds.iter().map(|b| contrast(c, *b)).fold(f64::INFINITY, f64::min);
    if worst(color) >= ratio {
        return color;
    }
    let target = if worst(BLACK) >= worst(WHITE) { BLACK } else { WHITE };
    (1..=20).map(|i| mix(color, target, f64::from(i) / 20.0)).find(|c| worst(*c) >= ratio).unwrap_or(color)
}

/// 원본 saturday_color(SAT_BLUE)
pub(crate) fn saturday_color(bg: Rgb) -> Rgb {
    readable(if is_light(bg) { 0x1d5fd0 } else { 0x60a5fa }, &[bg], 4.5)
}

/// 파이썬 str.strip — 러스트 trim 이 안 지우는 0x1c~0x1f 도 지운다
pub(crate) fn strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}

pub(crate) fn parse(v: &Value) -> Option<Rgb> {
    match v {
        Value::String(s) => {
            let s = strip(s).trim_start_matches('#');
            if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) { Rgb::from_str_radix(s, 16).ok() } else { None }
        }
        Value::Array(a) if matches!(a.len(), 3 | 4) => {
            let mut out = [0.0; 3];
            for (o, x) in out.iter_mut().zip(a) {
                *o = to_float(x).filter(|x| (0.0..=255.0).contains(x))?;
            }
            Some(from_channels(out))
        }
        _ => None,
    }
}

/// 파이썬 float(x)
fn to_float(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(f64::from(*b)),
        Value::String(s) => strip(s).parse().ok(),
        _ => None,
    }
}

/// 원본 norm_hex — `"#rrggbb"`·`"rrggbb"`·`[r, g, b(, a)]`(0~255) → 소문자 `"#rrggbb"`, 아니면 None
pub fn norm_hex(v: &Value) -> Option<String> {
    parse(v).map(hex)
}
