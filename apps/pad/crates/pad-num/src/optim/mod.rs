//! 최적화: find·minerr·minimize/maximize·제약·MultiStart (W2-6, 설계 3.4 표).
//!
//! 함수는 모두 단위 없는 `&[f64]` 를 받는 닫힘식이다(단위 떼기는 F1). 미수렴은 [`NumError::NoConvergence`] 오류이고,
//! 값과 함께 돌려주는 경우는 [`minerr`] 의 `partial` 표지뿐이다(설계 3.4 `minerr` 행 — find 와 다른 계약).
//!
//! - [`solve`]: `find`(정사각 감쇠 Newton + LM 대체)·`minerr`(LM)·수치 야코비안
//! - [`minimize`]: 무제약 `minimize`/`maximize`(argmin L-BFGS·Nelder-Mead)
//! - [`constrained`]: 제약 최적화(slsqp·cobyla) · 볼록 QP(clarabel)
//! - [`multistart`]: 가정값 격자

pub mod constrained;
pub mod minimize;
pub mod multistart;
pub mod solve;

pub use constrained::{cobyla, qp, slsqp, Constraints, Qp};
pub use minimize::{maximize, minimize, Method, Minimum};
pub use multistart::{grid, multistart};
pub use solve::{find, gradient, jacobian, minerr, MinErr, Solution};

use crate::NumError;

/// 수렴 판정 값. 기본값은 `[사용자 2026-11-09]`(note-0374: 엄격한 기본, 문서 옵션 TOL·CTOL 로 바꿈 — 연결은 F1 이후).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// 걸음 크기 허용치: `‖Δx‖ ≤ tol·(1+‖x‖)` (Mathcad TOL 에 해당) `[사용자 2026-11-09]` 1e-8
    pub tol: f64,
    /// 제약·잔차 허용치: 무차원화한 `max|rᵢ| ≤ ctol` (Mathcad CTOL 에 해당) `[사용자 2026-11-09]` 1e-8
    pub ctol: f64,
    /// 최대 반복(함수 평가 상한의 바탕) `[사용자 2026-11-09]` 200
    pub max_iter: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options { tol: 1e-8, ctol: 1e-8, max_iter: 200 }
    }
}

impl Options {
    pub(crate) fn validate(&self) -> crate::Result<()> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if !(ok(self.tol) && ok(self.ctol) && self.max_iter > 0) {
            return Err(NumError::Domain("tol·ctol 은 0 보다 큰 유한수, max_iter 는 1 이상".into()));
        }
        Ok(())
    }
}

/// 비어 있지 않고 유한한 시작점인지 확인한다.
pub(crate) fn check_start(x0: &[f64]) -> crate::Result<()> {
    if x0.is_empty() {
        return Err(NumError::Domain("변수가 없다(빈 가정값)".into()));
    }
    if x0.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain("가정값에 유한하지 않은 수가 있다".into()));
    }
    Ok(())
}
