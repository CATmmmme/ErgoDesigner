//! 파이썬 예외에 해당하는 오류. 조용한 `inf`·`NaN` 대신 `Result` 로 돌려준다.
//!
//! 메시지는 CPython 3.14 의 문구 그대로다 — 엔진이 `f"…: {e}"` 로 한국어 오류 문장에 끼워 넣는 곳이 많아
//! 글자까지 같아야 한다. 이름(`class_name`)은 `type(e).__name__` 에 해당한다.

use core::fmt;

/// 파이썬 예외 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PyErrorKind {
    /// `ZeroDivisionError`
    ZeroDivision,
    /// `ValueError`
    Value,
    /// `OverflowError`
    Overflow,
    /// `TypeError`
    Type,
    /// `IndexError`
    Index,
    /// `RecursionError`
    Recursion,
    /// 파이썬은 성공하지만(임의 정밀도 정수·복소수 결과) 이 크레이트의 `i64`·`f64` 에는 안 맞는 경우(Rust 쪽 한계).
    /// 호출한 쪽은 이를 정상 값으로 취급하지 않고 내부 오류로 올린다 — 차분 시험이 이 경우를 따로 센다.
    Unsupported,
}

/// 오류 값(종류 + 파이썬과 같은 메시지).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PyError {
    pub kind: PyErrorKind,
    pub message: String,
}

/// 이 크레이트의 결과형.
pub type PyResult<T> = Result<T, PyError>;

impl PyError {
    pub fn new(kind: PyErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn zero_division(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::ZeroDivision, message)
    }
    pub fn value(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::Value, message)
    }
    pub fn overflow(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::Overflow, message)
    }
    pub fn type_error(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::Type, message)
    }
    pub fn index(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::Index, message)
    }
    pub fn recursion(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::Recursion, message)
    }
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(PyErrorKind::Unsupported, message)
    }
    /// `type(e).__name__` 에 해당하는 이름. `Unsupported` 는 파이썬에 없는 Rust 한계라 `"Unsupported"`.
    pub fn class_name(&self) -> &'static str {
        match self.kind {
            PyErrorKind::ZeroDivision => "ZeroDivisionError",
            PyErrorKind::Value => "ValueError",
            PyErrorKind::Overflow => "OverflowError",
            PyErrorKind::Type => "TypeError",
            PyErrorKind::Index => "IndexError",
            PyErrorKind::Recursion => "RecursionError",
            PyErrorKind::Unsupported => "Unsupported",
        }
    }
}

/// `str(e)` 와 같은 글자(메시지만).
impl fmt::Display for PyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl core::error::Error for PyError {}
