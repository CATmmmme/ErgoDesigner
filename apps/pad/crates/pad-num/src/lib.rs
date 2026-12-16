//! ErgoPad 수치 해석 계층. 모듈은 자리만 있고 채우기는 W2 갈래가 맡는다(계획서 2절).
//!
//! 갈래 공통 약속: 단위 없는 f64 만 받는다(단위 떼고 붙이기는 F1). 행렬은 `faer::Mat<f64>`,
//! 벡터는 `&[f64]`/`Vec<f64>`, 복소는 `faer::c64`. 오류는 [`NumError`], 미수렴은 값이 아니라 오류(설계 3.5),
//! 오래 도는 루프는 [`Cancel::check`] 를 ~1 ms 마다 부른다.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

pub mod constraint;
pub mod date;
pub mod doe;
pub mod finance;
pub mod fit;
pub mod gci;
pub mod image;
pub mod interp;
pub mod linalg;
pub mod ode;
pub mod optim;
pub mod pde;
pub mod psychro;
pub mod quad;
pub mod roots;
pub mod signal;
pub mod special;
pub mod stats;
pub mod steam;

/// 수치 계산 오류.
#[derive(Debug, Clone, PartialEq)]
pub enum NumError {
    /// 정의역 밖·모양 불일치·빈 입력 등 잘못된 인수.
    Domain(String),
    /// 특이 행렬처럼 풀 수 없는 문제.
    Singular(String),
    /// 반복이 허용 오차에 닿지 못함.
    NoConvergence { iterations: usize, residual: f64 },
    /// 취소 토큰이 섰다.
    Cancelled,
}

impl fmt::Display for NumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NumError::Domain(m) => write!(f, "인수 오류: {m}"),
            NumError::Singular(m) => write!(f, "풀 수 없음: {m}"),
            NumError::NoConvergence { iterations, residual } => {
                write!(f, "수렴하지 않음: 반복 {iterations}회, 잔차 {residual:e}")
            }
            NumError::Cancelled => f.write_str("취소됨"),
        }
    }
}

impl std::error::Error for NumError {}

pub type Result<T> = std::result::Result<T, NumError>;

/// 협력적 취소 토큰(설계 3.5). `Cancel::NONE` 은 취소 없음.
#[derive(Clone, Copy, Default)]
pub struct Cancel<'a>(Option<&'a AtomicBool>);

impl<'a> Cancel<'a> {
    pub const NONE: Cancel<'static> = Cancel(None);

    pub fn new(flag: &'a AtomicBool) -> Self {
        Cancel(Some(flag))
    }

    pub fn check(&self) -> Result<()> {
        match self.0 {
            Some(f) if f.load(Ordering::Relaxed) => Err(NumError::Cancelled),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_token() {
        assert!(Cancel::NONE.check().is_ok());
        let flag = AtomicBool::new(false);
        let c = Cancel::new(&flag);
        assert!(c.check().is_ok());
        flag.store(true, Ordering::Relaxed);
        assert_eq!(c.check(), Err(NumError::Cancelled));
    }
}
