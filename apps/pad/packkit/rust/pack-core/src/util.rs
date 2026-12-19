//! 오류 꼴·글자 도우미. 파이썬 예외를 어디서 잡느냐가 응답을 가르므로(State.recompute 는 ValueError·KeyError 만 잡는다) 종류를 지닌다.

use pycompat::{PyError, PyErrorKind, format_float, repr_str};

/// 파이썬 예외 한 개.
#[derive(Debug, Clone, PartialEq)]
pub enum E {
    /// `ValueError`
    Value(String),
    /// `KeyError(메시지)` — `str(e)` 는 메시지의 `repr` 이다.
    Key(String),
    /// `NotImplementedError`(정면조합)
    NotImpl(String),
    /// 그 밖의 예외(`ZeroDivisionError`·`OverflowError`·`TypeError`…): 다리가 `internal` 로 답한다. `클래스: 메시지`.
    Internal(String),
}

pub type R<T> = Result<T, E>;

impl E {
    pub fn value(msg: impl Into<String>) -> E {
        E::Value(msg.into())
    }
    /// `LookupError`(`str(e)` 가 메시지 그대로) — `Internal` 의 `클래스: 메시지` 꼴.
    pub fn lookup(msg: impl Into<String>) -> E {
        E::Internal(format!("LookupError: {}", msg.into()))
    }
    /// 예외의 메시지 `str(e)` 를 종류에 상관없이 — `Internal` 은 `클래스: 메시지` 에서 메시지만(`text` 는 `Internal` 에 클래스까지 돌려준다).
    pub fn message(&self) -> String {
        match self {
            E::Internal(m) => m.split_once(": ").map_or_else(|| m.clone(), |(_, rest)| rest.to_string()),
            other => other.text(),
        }
    }
    /// `str(e)`.
    pub fn text(&self) -> String {
        match self {
            E::Value(m) | E::NotImpl(m) | E::Internal(m) => m.clone(),
            E::Key(m) => repr_str(m),
        }
    }
}

impl From<PyError> for E {
    fn from(e: PyError) -> E {
        match e.kind {
            PyErrorKind::Value => E::Value(e.message),
            _ => E::Internal(format!("{}: {}", e.class_name(), e.message)),
        }
    }
}

/// `f"{x:g}"`.
pub fn g(x: f64) -> String {
    // 빠른 길: 6 자리 안의 정수값은 `g` 가 지수 없이 정수 그대로 낸다(-0.0 은 "-0" 이라 제외).
    // WASM 에서 일반 서식은 호출당 연료 약 4만이라, 제외 사유 글을 수백 개 만드는 길에서 크게 줄인다.
    if x.fract() == 0.0 && x.abs() < 1e6 && !(x == 0.0 && x.is_sign_negative()) {
        return (x as i64).to_string();
    }
    format_float(x, "g").unwrap_or_default()
}

/// `f"{x:{spec}}"` (spec 은 상수라 늘 올바르다).
pub fn ff(x: f64, spec: &str) -> String {
    format_float(x, spec).unwrap_or_default()
}

/// 파이썬 `str.isspace()` 에 해당하는 글자(U+001C~001F 포함).
pub fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// `str.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(py_space)
}

/// 파이썬 `x ** y`(실수) — 모든 오류 꼴은 `pycompat::math::pow` 가 낸다.
pub fn pow(x: f64, y: f64) -> R<f64> {
    Ok(pycompat::math::pow(x, y)?)
}

/// 목록에 없으면 넣는다(`_unique`: 첫 등장 순서).
pub fn unique(items: Vec<String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::with_capacity(items.len());
    for i in items {
        if !seen.contains(&i) {
            seen.push(i);
        }
    }
    seen
}

/// 다리(`bridge.calc`)까지 올라가는 실패. 입력 오류는 코드·문구가 정해져 있고, 그 밖의 예외는 `internal` 로 답한다.
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    Input { code: &'static str, message: String },
    Raise(E),
}

impl Fail {
    pub fn input(message: impl Into<String>) -> Fail {
        Fail::Input {
            code: "invalid_input",
            message: message.into(),
        }
    }
}

impl From<E> for Fail {
    fn from(e: E) -> Fail {
        Fail::Raise(e)
    }
}

impl From<PyError> for Fail {
    fn from(e: PyError) -> Fail {
        Fail::Raise(E::from(e))
    }
}

impl E {
    /// 파이썬 `OverflowError` 인가(도구가 아주 큰 입력의 넘침을 `internal` 대신 `out_of_range` 거절로 바꿀 때 쓴다).
    pub fn is_overflow(&self) -> bool {
        matches!(self, E::Internal(m) if m.starts_with("OverflowError"))
    }

    /// 다리가 `{type(e).__name__}: {e}` 로 쓰는 글자.
    pub fn class_text(&self) -> String {
        match self {
            E::Value(m) => format!("ValueError: {m}"),
            E::Key(_) => format!("KeyError: {}", self.text()),
            E::NotImpl(m) => format!("NotImplementedError: {m}"),
            E::Internal(m) => m.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g_fast_path_matches_general_format() {
        for i in -1_000_000i64..=1_000_000 {
            let x = i as f64;
            assert_eq!(g(x), format_float(x, "g").unwrap(), "{i}");
        }
        for x in [0.0, 5.0, 999_999.0, 1e6, 1_000_001.0, -0.0, 0.5, f64::NAN, f64::INFINITY] {
            assert_eq!(g(x), format_float(x, "g").unwrap());
        }
    }
}
