//! 파이썬 `unicodedata.normalize("NFKC", s)` — 호환 분해 → 정규 순서 → 정규 합성.
//!
//! 표는 `nfkc_data.rs`(스크립트 `scripts/rust_gen_nfkc.py` 가 파이썬 `unicodedata` 에서 만든다). 한글 음절은 표 없이 알고리즘으로 처리한다.
//! 파이썬이 같은 글자에 같은 답을 내는지는 표본 대조(`tests/nfkc.rs`)로 본다.

use crate::nfkc_data::{CCC, COMP, ND_STARTS, NFKD};

const S_BASE: u32 = 0xAC00;
const L_BASE: u32 = 0x1100;
const V_BASE: u32 = 0x1161;
const T_BASE: u32 = 0x11A7;
const L_COUNT: u32 = 19;
const V_COUNT: u32 = 21;
const T_COUNT: u32 = 28;
const N_COUNT: u32 = V_COUNT * T_COUNT;
const S_COUNT: u32 = L_COUNT * N_COUNT;

fn ccc(c: char) -> u8 {
    let cp = c as u32;
    if cp < 0x300 {
        return 0;
    }
    CCC.binary_search_by_key(&cp, |e| e.0).map_or(0, |i| CCC[i].1)
}

fn decompose_into(c: char, out: &mut Vec<char>) {
    let cp = c as u32;
    if cp < 0xA0 {
        out.push(c);
    } else if (S_BASE..S_BASE + S_COUNT).contains(&cp) {
        let s = cp - S_BASE;
        out.extend(char::from_u32(L_BASE + s / N_COUNT));
        out.extend(char::from_u32(V_BASE + (s % N_COUNT) / T_COUNT));
        if !s.is_multiple_of(T_COUNT) {
            out.extend(char::from_u32(T_BASE + s % T_COUNT));
        }
    } else if let Ok(i) = NFKD.binary_search_by_key(&cp, |e| e.0) {
        out.extend(NFKD[i].1.chars());
    } else {
        out.push(c);
    }
}

fn compose_pair(a: char, b: char) -> Option<char> {
    let (x, y) = (a as u32, b as u32);
    if (L_BASE..L_BASE + L_COUNT).contains(&x) && (V_BASE..V_BASE + V_COUNT).contains(&y) {
        return char::from_u32(S_BASE + ((x - L_BASE) * V_COUNT + (y - V_BASE)) * T_COUNT);
    }
    if (S_BASE..S_BASE + S_COUNT).contains(&x)
        && (x - S_BASE).is_multiple_of(T_COUNT)
        && (T_BASE + 1..T_BASE + T_COUNT).contains(&y)
    {
        return char::from_u32(x + (y - T_BASE));
    }
    COMP.binary_search_by(|e| (e.0, e.1).cmp(&(x, y)))
        .ok()
        .and_then(|i| char::from_u32(COMP[i].2))
}

/// `unicodedata.normalize("NFKC", s)`.
pub fn nfkc(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    let mut d: Vec<char> = Vec::with_capacity(s.len());
    for c in s.chars() {
        decompose_into(c, &mut d);
    }
    // 정규 순서: 결합 클래스가 0 이 아닌 이어진 글자들을 클래스 순으로(같으면 원래 순서).
    let mut i = 0;
    while i < d.len() {
        if ccc(d[i]) == 0 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < d.len() && ccc(d[j]) != 0 {
            j += 1;
        }
        d[i..j].sort_by_key(|c| ccc(*c));
        i = j;
    }
    // 정규 합성
    let mut out: Vec<char> = Vec::with_capacity(d.len());
    let mut starter: Option<usize> = None;
    let mut last_cc: u8 = 0;
    for ch in d {
        let cc = ccc(ch);
        if let Some(si) = starter {
            let adjacent = out.len() == si + 1;
            let blocked = !adjacent && (last_cc == 0 || last_cc >= cc);
            if !blocked && let Some(c) = compose_pair(out[si], ch) {
                out[si] = c;
                continue;
            }
        }
        if cc == 0 {
            starter = Some(out.len());
        }
        last_cc = cc;
        out.push(ch);
    }
    out.into_iter().collect()
}

/// 파이썬 `unicodedata.decimal(c, None)` — 십진 숫자(Nd, 정규식 `\\d`·`float()` 가 받는 글자)의 값 0~9. 아니면 `None`.
pub fn decimal_value(c: char) -> Option<u32> {
    let cp = c as u32;
    if cp < 0x80 {
        return c.to_digit(10);
    }
    let i = ND_STARTS.partition_point(|&s| s <= cp).checked_sub(1)?;
    (cp - ND_STARTS[i] < 10).then(|| cp - ND_STARTS[i])
}

/// 십진 숫자(Nd)를 ASCII 숫자로 바꾼 글자 — 파이썬 `float()`·`int()` 가 받는 유니코드 숫자를 `float_from_str` 에 넘기기 위한 변환.
pub fn ascii_digits(s: &str) -> String {
    s.chars()
        .map(|c| match decimal_value(c) {
            Some(d) if !c.is_ascii() => char::from_digit(d, 10).unwrap_or(c),
            _ => c,
        })
        .collect()
}
