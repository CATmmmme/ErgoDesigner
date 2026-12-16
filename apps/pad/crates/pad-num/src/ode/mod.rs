//! 상미분방정식: 명시적·강성·경계값(사격법) 풀이기 (W2-4).
//!
//! 우변은 `Fn(x, &y) -> Result<Vec<f64>>`(Mathcad `D(x, y)` 꼴). 풀이 표는 `faer::Mat<f64>`
//! (행 = 점, 열 0 = x, 열 1.. = y 성분)이고 첫 행이 초기값이다(Mathcad `rkfixed` 와 같은 모양).
//! 미수렴·스텝 수 초과·우변 오류·NaN/무한대는 값이 아니라 [`NumError`] 로 돌려준다(설계 3.5).
//! 취소 토큰은 우변을 부를 때마다 본다(~1 ms 안에 반응).
//!
//! 이름 대응(설계 3.4, `docs/design-plan.md`): `rkfixed`=RK4, `Rkadapt`=DoPri5(`ode_solvers`),
//! `Radau`=Radau5(`russell_ode`). Mathcad `BDF`·`AdamsBDF` 는 같은 알고리즘이 아니므로 **Radau5 로 대체**
//! 한다(도움말에 명시할 것) — 이 모듈에 따로 함수를 두지 않고 호출 쪽이 [`stiff::radau`] 로 잇는다.

use std::sync::Mutex;

use faer::Mat;

use crate::{Cancel, NumError, Result};

pub mod adams;
pub mod bulstoer;
pub mod bvp;
pub mod explicit;
pub mod stiff;

pub use adams::adams;
pub use bulstoer::bulstoer;
pub use bvp::{ShootOpts, bvalfit, sbval};
pub use explicit::{rkadapt, rkfixed};
pub use stiff::radau;

/// 적응형 풀이기의 상대·절대 허용 오차.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OdeTol {
    pub rtol: f64,
    pub atol: f64,
}

impl Default for OdeTol {
    /// `[사용자 2026-11-09]`(note-0374: 엄격한 기본, 문서 옵션 TOL 로 바꿈 — 연결은 F1 이후) 기본값. DoPri5·Radau5 모두 받는 범위이고(Radau5 는 > 10·eps), 공개 예제(Robertson)가
    /// 이 값으로 4자리 이상 맞는다.
    fn default() -> Self {
        OdeTol { rtol: 1e-8, atol: 1e-10 }
    }
}

impl OdeTol {
    fn validate(&self) -> Result<()> {
        // russell_ode 의 하한(10·eps)과 같게 둔다.
        let lo = 10.0 * f64::EPSILON;
        if !(self.rtol.is_finite() && self.atol.is_finite() && self.rtol > lo && self.atol > lo) {
            return Err(NumError::Domain(format!(
                "허용 오차는 {lo:e} 보다 큰 유한 수여야 함 (rtol={}, atol={})",
                self.rtol, self.atol
            )));
        }
        Ok(())
    }
}

/// 사용자 우변을 감싸 길이·유한성 검사와 취소를 한곳에서 한다. 외부 풀이기 콜백은 오류를 못 돌려주므로
/// 첫 오류를 여기 담고(이후 호출은 0 을 채워 빨리 끝냄) 풀이 뒤에 꺼낸다.
pub(crate) struct Eval<'a, F> {
    f: &'a F,
    n: usize,
    cancel: Cancel<'a>,
    err: Mutex<Option<NumError>>,
}

impl<'a, F: Fn(f64, &[f64]) -> Result<Vec<f64>>> Eval<'a, F> {
    pub(crate) fn new(f: &'a F, n: usize, cancel: Cancel<'a>) -> Self {
        Eval { f, n, cancel, err: Mutex::new(None) }
    }

    /// 오류를 바로 돌려주는 호출(직접 짠 RK4 등).
    pub(crate) fn try_call(&self, x: f64, y: &[f64]) -> Result<Vec<f64>> {
        self.cancel.check()?;
        let d = (self.f)(x, y)?;
        if d.len() != self.n {
            return Err(NumError::Domain(format!("우변이 {}개를 돌려줌, 기대 {}개", d.len(), self.n)));
        }
        if d.iter().any(|v| !v.is_finite()) {
            return Err(NumError::Domain(format!("x={x} 에서 우변이 유한하지 않음")));
        }
        Ok(d)
    }

    /// 외부 풀이기 콜백용: 오류는 담아 두고 0 을 채운다.
    pub(crate) fn call(&self, x: f64, y: &[f64], out: &mut [f64]) {
        if self.failed() {
            out.fill(0.0);
            return;
        }
        match self.try_call(x, y) {
            Ok(d) => out.copy_from_slice(&d),
            Err(e) => {
                *self.err.lock().unwrap() = Some(e);
                out.fill(0.0);
            }
        }
    }

    pub(crate) fn failed(&self) -> bool {
        self.err.lock().unwrap().is_some()
    }

    pub(crate) fn take_err(&self) -> Option<NumError> {
        self.err.lock().unwrap().take()
    }
}

/// 공통 인수 검사. 빈 입력·0 점·x1==x2·유한하지 않은 수는 `Domain`.
pub(crate) fn check_args(y0: &[f64], x1: f64, x2: f64, npoints: usize) -> Result<()> {
    if y0.is_empty() {
        return Err(NumError::Domain("초기값이 비어 있음".into()));
    }
    if npoints == 0 {
        return Err(NumError::Domain("점 수는 1 이상이어야 함".into()));
    }
    if !(x1.is_finite() && x2.is_finite() && y0.iter().all(|v| v.is_finite())) {
        return Err(NumError::Domain("구간 끝이나 초기값이 유한하지 않음".into()));
    }
    if x1 == x2 {
        return Err(NumError::Domain("x1 과 x2 가 같음".into()));
    }
    Ok(())
}

/// x1..x2 를 npoints 등분한 점마다 `span(y_prev, x_prev, x_next)` 로 한 구간씩 풀어 표를 만든다.
/// 구간마다 새로 시작하므로 끝점 값은 풀이기가 직접 낸 값이다(Dense 보간 끝점 결함을 피함, 설계 3.4).
pub(crate) fn tabulate(
    y0: &[f64],
    x1: f64,
    x2: f64,
    npoints: usize,
    cancel: Cancel<'_>,
    mut span: impl FnMut(&[f64], f64, f64) -> Result<Vec<f64>>,
) -> Result<Mat<f64>> {
    check_args(y0, x1, x2, npoints)?;
    let n = y0.len();
    let mut t = Mat::<f64>::zeros(npoints + 1, n + 1);
    t[(0, 0)] = x1;
    for (j, v) in y0.iter().enumerate() {
        t[(0, j + 1)] = *v;
    }
    let mut y = y0.to_vec();
    let mut xp = x1;
    for i in 1..=npoints {
        cancel.check()?;
        let xi = if i == npoints { x2 } else { x1 + (x2 - x1) * i as f64 / npoints as f64 };
        y = span(&y, xp, xi)?;
        t[(i, 0)] = xi;
        for (j, v) in y.iter().enumerate() {
            t[(i, j + 1)] = *v;
        }
        xp = xi;
    }
    Ok(t)
}
