//! `find`(방정식 풀이)·`minerr`(최소 잔차)·수치 야코비안/기울기.
//!
//! 알고리즘(설계 3.4 표):
//! - 정사각 계(식 수 = 변수 수): 감쇠 Newton — 걸음은 faer 부분 피벗 LU, 줄 탐색은 `‖r‖²` Armijo 후퇴
//!   (Dennis & Schnabel 1996, 6.3절 감쇠 Newton·α=1e-4). 막히면 LM 으로 넘어간다.
//! - 과·부족 결정 계: `levenberg-marquardt` 0.15 (MINPACK lmder 계열, Moré 1978).
//! - 잔차는 식마다 `scale` 로 나눠 무차원화한 뒤 판정한다(`max|rᵢ/sᵢ| ≤ ctol`).
//!
//! 미수렴 계약: `find` 는 오류, `minerr` 는 마지막 값 + `partial=true`.

use super::{check_start, Options};
use crate::{Cancel, NumError, Result};
use faer::linalg::solvers::Solve;
use faer::{Col, Mat};
use levenberg_marquardt::{LeastSquaresProblem, LevenbergMarquardt};
use nalgebra::{DMatrix, DVector, Dyn, VecStorage, U1};

/// `find` 결과.
#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    pub x: Vec<f64>,
    /// 무차원화한 잔차의 최대 절댓값 `max|rᵢ/sᵢ|`.
    pub residual: f64,
    /// Newton 이면 반복 수, LM 이면 잔차 평가 수.
    pub iterations: usize,
}

/// `minerr` 결과. `partial` 이 참이면 허용 오차에 닿지 못한 마지막 값이다(설계 3.4).
#[derive(Debug, Clone, PartialEq)]
pub struct MinErr {
    pub x: Vec<f64>,
    pub residual: f64,
    pub iterations: usize,
    pub partial: bool,
}

type Fun<'a> = &'a dyn Fn(&[f64]) -> Vec<f64>;

/// 5점 중심차분 걸음 `h = ε^(1/5)·max(|x|,1)` (반올림 오차 ~ε/h 와 절단 오차 ~h⁴ 가 같아지는 값, ≈7e-4).
fn step(x: f64) -> f64 {
    f64::EPSILON.powf(0.2) * x.abs().max(1.0)
}

/// 수치 야코비안(5점 중심차분, `m×n`, 행 = 식, 열 = 변수). 평가 수 `4n+1`.
/// 식: `f' ≈ [f(x−2h) − 8f(x−h) + 8f(x+h) − f(x+2h)] / (12h)`, 절단 오차 `h⁴f⁽⁵⁾/30`
/// (Abramowitz & Stegun §25.3 의 5점 중심 공식; 공개 표준 공식). 선형·2차 함수에서는 절단 오차가 0 이다.
pub fn jacobian(f: Fun, x: &[f64], cancel: Cancel) -> Result<Mat<f64>> {
    check_start(x)?;
    let m = f(x).len();
    if m == 0 {
        return Err(NumError::Domain("식이 없다(빈 잔차)".into()));
    }
    let mut j = Mat::zeros(m, x.len());
    let mut xp = x.to_vec();
    for c in 0..x.len() {
        cancel.check()?;
        let h = step(x[c]);
        let mut at = |k: f64| {
            xp[c] = x[c] + k * h;
            f(&xp)
        };
        let (fm2, fm1, fp1, fp2) = (at(-2.0), at(-1.0), at(1.0), at(2.0));
        xp[c] = x[c];
        if [&fm2, &fm1, &fp1, &fp2].iter().any(|v| v.len() != m) {
            return Err(NumError::Domain("식 수가 바뀌었다".into()));
        }
        for r in 0..m {
            j[(r, c)] = (fm2[r] - 8.0 * fm1[r] + 8.0 * fp1[r] - fp2[r]) / (12.0 * h);
        }
    }
    Ok(j)
}

/// 스칼라 함수의 수치 기울기(5점 중심차분, [`jacobian`] 과 같은 식).
pub fn gradient(f: &dyn Fn(&[f64]) -> f64, x: &[f64], cancel: Cancel) -> Result<Vec<f64>> {
    let j = jacobian(&|v| vec![f(v)], x, cancel)?;
    Ok((0..x.len()).map(|c| j[(0, c)]).collect())
}

/// 식마다 크기 `scale`(양의 유한수; `None` 이면 모두 1)로 나눈 잔차.
struct Scaled<'a> {
    f: Fun<'a>,
    s: Vec<f64>,
}

impl<'a> Scaled<'a> {
    fn new(f: Fun<'a>, x0: &[f64], scale: Option<&[f64]>) -> Result<Self> {
        let m = f(x0).len();
        if m == 0 {
            return Err(NumError::Domain("식이 없다(빈 잔차)".into()));
        }
        let s = match scale {
            None => vec![1.0; m],
            Some(s) if s.len() == m && s.iter().all(|v| v.is_finite() && *v > 0.0) => s.to_vec(),
            Some(_) => return Err(NumError::Domain("scale 은 식 수와 같은 길이의 양의 유한수여야 한다".into())),
        };
        Ok(Scaled { f, s })
    }

    fn r(&self, x: &[f64]) -> Result<Vec<f64>> {
        let mut r = (self.f)(x);
        if r.len() != self.s.len() {
            return Err(NumError::Domain("식 수가 바뀌었다".into()));
        }
        r.iter_mut().zip(&self.s).for_each(|(v, s)| *v /= s);
        Ok(r)
    }

    fn jac(&self, x: &[f64], cancel: Cancel) -> Result<Mat<f64>> {
        let mut j = jacobian(self.f, x, cancel)?;
        for r in 0..j.nrows() {
            for c in 0..j.ncols() {
                j[(r, c)] /= self.s[r];
            }
        }
        Ok(j)
    }
}

fn norm2(v: &[f64]) -> f64 {
    v.iter().map(|a| a * a).sum::<f64>().sqrt()
}

fn norm_inf(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |a, b| a.max(b.abs()))
}

/// 정사각 계 감쇠 Newton. 미수렴·특이는 오류.
fn newton(p: &Scaled, x0: &[f64], opt: &Options, cancel: Cancel) -> Result<Solution> {
    let n = x0.len();
    let mut x = x0.to_vec();
    let mut r = p.r(&x)?;
    if r.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain("가정값에서 잔차가 유한하지 않다".into()));
    }
    let mut step_rel = f64::INFINITY;
    for it in 0..opt.max_iter {
        cancel.check()?;
        let res = norm_inf(&r);
        if res == 0.0 || (res <= opt.ctol && step_rel <= opt.tol) {
            return Ok(Solution { x, residual: res, iterations: it });
        }
        let j = p.jac(&x, cancel)?;
        let rhs = Col::from_fn(n, |i| -r[i]);
        let dx: Vec<f64> = j.partial_piv_lu().solve(&rhs).iter().copied().collect();
        if dx.iter().any(|v| !v.is_finite()) {
            return Err(NumError::Singular("야코비안이 특이하다".into()));
        }
        let rn2 = norm2(&r).powi(2);
        let mut t = 1.0;
        let (xn, rnew) = loop {
            let xn: Vec<f64> = x.iter().zip(&dx).map(|(a, d)| a + t * d).collect();
            let rnew = p.r(&xn)?;
            // ½‖r‖² 감소: ‖r_new‖² ≤ (1 − 2αt)‖r‖², α = 1e-4 (Newton 방향의 방향도함수 = −‖r‖²)
            if rnew.iter().all(|v| v.is_finite()) && norm2(&rnew).powi(2) <= (1.0 - 2e-4 * t) * rn2 {
                break (xn, rnew);
            }
            t *= 0.5;
            if t < 1e-12 {
                return Err(NumError::NoConvergence { iterations: it, residual: res });
            }
        };
        step_rel = t * norm2(&dx) / (1.0 + norm2(&x));
        x = xn;
        r = rnew;
    }
    Err(NumError::NoConvergence { iterations: opt.max_iter, residual: norm_inf(&r) })
}

/// `levenberg-marquardt` 에 물리는 잔차 문제.
struct Lsq<'a> {
    p: &'a Scaled<'a>,
    x: DVector<f64>,
    cancel: Cancel<'a>,
}

impl LeastSquaresProblem<f64, Dyn, Dyn> for Lsq<'_> {
    type ResidualStorage = VecStorage<f64, Dyn, U1>;
    type JacobianStorage = VecStorage<f64, Dyn, Dyn>;
    type ParameterStorage = VecStorage<f64, Dyn, U1>;

    fn set_params(&mut self, x: &DVector<f64>) {
        self.x = x.clone();
    }

    fn params(&self) -> DVector<f64> {
        self.x.clone()
    }

    fn residuals(&self) -> Option<DVector<f64>> {
        self.cancel.check().ok()?;
        let r = self.p.r(self.x.as_slice()).ok()?;
        r.iter().all(|v| v.is_finite()).then(|| DVector::from_vec(r))
    }

    fn jacobian(&self) -> Option<DMatrix<f64>> {
        let j = self.p.jac(self.x.as_slice(), self.cancel).ok()?;
        Some(DMatrix::from_fn(j.nrows(), j.ncols(), |r, c| j[(r, c)]))
    }
}

/// LM 실행. (마지막 x, 성공 종료 여부, 잔차 평가 수)
fn lm(p: &Scaled, x0: &[f64], opt: &Options, tol: f64, cancel: Cancel) -> Result<(Vec<f64>, bool, usize)> {
    if p.r(x0)?.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain("가정값에서 잔차가 유한하지 않다".into()));
    }
    let prob = Lsq { p, x: DVector::from_column_slice(x0), cancel };
    let solver = LevenbergMarquardt::new().with_tol(tol).with_patience(opt.max_iter);
    let (prob, report) = solver.minimize(prob);
    cancel.check()?;
    Ok((prob.x.as_slice().to_vec(), report.termination.was_successful(), report.number_of_evaluations))
}

/// 방정식 `f(x)=0` 풀이. 정사각 계는 감쇠 Newton(막히면 LM), 그 밖은 LM.
/// `scale` 은 식마다 크기(단위 뗀 값; `None` 이면 1) — 무차원화 잔차로 `ctol` 을 판정한다.
/// 허용 오차 안에 닿지 못하면 [`NumError::NoConvergence`](부분 값이 필요하면 [`minerr`]).
pub fn find(f: Fun, x0: &[f64], scale: Option<&[f64]>, opt: &Options, cancel: Cancel) -> Result<Solution> {
    opt.validate()?;
    check_start(x0)?;
    let p = Scaled::new(f, x0, scale)?;
    if p.s.len() == x0.len() {
        match newton(&p, x0, opt, cancel) {
            Err(NumError::Singular(_) | NumError::NoConvergence { .. }) => {}
            other => return other,
        }
    }
    let (x, _, evals) = lm(&p, x0, opt, opt.tol.min(opt.ctol) * 1e-2, cancel)?;
    let residual = norm_inf(&p.r(&x)?);
    if residual <= opt.ctol {
        Ok(Solution { x, residual, iterations: evals })
    } else {
        Err(NumError::NoConvergence { iterations: evals, residual })
    }
}

/// 최소 잔차 `min ‖f(x)/scale‖₂`. 수렴 못 해도 마지막 값을 `partial=true` 로 돌려준다
/// (`partial=false` 는 LM 이 수렴 종료한 경우). 취소·잘못된 인수만 오류.
pub fn minerr(f: Fun, x0: &[f64], scale: Option<&[f64]>, opt: &Options, cancel: Cancel) -> Result<MinErr> {
    opt.validate()?;
    check_start(x0)?;
    let p = Scaled::new(f, x0, scale)?;
    let (x, ok, evals) = lm(&p, x0, opt, opt.tol, cancel)?;
    let residual = norm_inf(&p.r(&x)?);
    Ok(MinErr { x, residual, iterations: evals, partial: !ok })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    // 손 계산: x²+y²=5, x·y=2 → (1,2),(2,1),(-1,-2),(-2,-1). (1.5,1.5) 에서 시작하면 (2,1) 또는 (1,2).
    fn circle_hyperbola(v: &[f64]) -> Vec<f64> {
        vec![v[0] * v[0] + v[1] * v[1] - 5.0, v[0] * v[1] - 2.0]
    }

    #[test]
    fn find_square_newton() {
        let s = find(&circle_hyperbola, &[2.5, 0.8], None, &Options::default(), Cancel::NONE).unwrap();
        close(s.x[0], 2.0, 1e-7);
        close(s.x[1], 1.0, 1e-7);
        assert!(s.residual <= 1e-8);
    }

    #[test]
    fn find_scaled_residual() {
        // 한 식은 크기 1e6 — 무차원화 없으면 ctol 1e-8 이 사실상 불가능
        let f = |v: &[f64]| vec![1e6 * (v[0] - 3.0), v[1] - 4.0];
        let s = find(&f, &[0.0, 0.0], Some(&[1e6, 1.0]), &Options::default(), Cancel::NONE).unwrap();
        close(s.x[0], 3.0, 1e-7);
        close(s.x[1], 4.0, 1e-7);
        assert!(find(&f, &[0.0, 0.0], Some(&[1.0, 0.0]), &Options::default(), Cancel::NONE).is_err());
    }

    #[test]
    fn find_underdetermined_lm() {
        // x+y=2 한 식, 변수 둘: 해 집합 위의 한 점
        let f = |v: &[f64]| vec![v[0] + v[1] - 2.0];
        let s = find(&f, &[5.0, -1.0], None, &Options::default(), Cancel::NONE).unwrap();
        close(s.x[0] + s.x[1], 2.0, 1e-7);
    }

    #[test]
    fn find_overdetermined_consistent_lm() {
        // 세 식 모두 (x,y)=(1,2) 를 지난다
        let f = |v: &[f64]| vec![v[0] - 1.0, v[1] - 2.0, v[0] + v[1] - 3.0];
        let s = find(&f, &[0.0, 0.0], None, &Options::default(), Cancel::NONE).unwrap();
        close(s.x[0], 1.0, 1e-7);
        close(s.x[1], 2.0, 1e-7);
    }

    #[test]
    fn find_boundaries() {
        let o = Options::default();
        let f = |v: &[f64]| vec![v[0] - 1.0];
        assert!(matches!(find(&f, &[], None, &o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(find(&f, &[f64::NAN], None, &o, Cancel::NONE), Err(NumError::Domain(_))));
        let empty = |_: &[f64]| Vec::new();
        assert!(matches!(find(&empty, &[1.0], None, &o, Cancel::NONE), Err(NumError::Domain(_))));
        let bad = Options { tol: 0.0, ..o };
        assert!(matches!(find(&f, &[0.0], None, &bad, Cancel::NONE), Err(NumError::Domain(_))));
        // 해 없음: x² + 1 = 0 → 오류
        let nosol = |v: &[f64]| vec![v[0] * v[0] + 1.0];
        assert!(matches!(
            find(&nosol, &[1.0], None, &o, Cancel::NONE),
            Err(NumError::NoConvergence { .. })
        ));
        // 특이·모순: x+y=2 와 x+y=3
        let inconsistent = |v: &[f64]| vec![v[0] + v[1] - 2.0, v[0] + v[1] - 3.0];
        assert!(find(&inconsistent, &[0.0, 0.0], None, &o, Cancel::NONE).is_err());
        // 이미 해
        let s = find(&f, &[1.0], None, &o, Cancel::NONE).unwrap();
        assert_eq!(s.iterations, 0);
    }

    #[test]
    fn find_cancel() {
        let flag = AtomicBool::new(true);
        let r = find(&circle_hyperbola, &[2.5, 0.8], None, &Options::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
        let r = minerr(&circle_hyperbola, &[2.5, 0.8], None, &Options::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
        flag.store(false, Ordering::Relaxed);
        assert!(find(&circle_hyperbola, &[2.5, 0.8], None, &Options::default(), Cancel::new(&flag)).is_ok());
    }

    #[test]
    fn minerr_converged_and_partial() {
        // 해 있는 계 → partial=false
        let m = minerr(&circle_hyperbola, &[2.5, 0.8], None, &Options::default(), Cancel::NONE).unwrap();
        assert!(!m.partial);
        assert!(m.residual < 1e-6);
        // 해 없는 계 x=1, x=3 : 최소 잔차 해는 x=2 (손 계산: 평균)
        let f = |v: &[f64]| vec![v[0] - 1.0, v[0] - 3.0];
        let m = minerr(&f, &[0.0], None, &Options::default(), Cancel::NONE).unwrap();
        close(m.x[0], 2.0, 1e-6);
        close(m.residual, 1.0, 1e-6);
        // 반복 상한 1 → 오류가 아니라 partial 값
        let o = Options { max_iter: 1, ..Options::default() };
        let rosen = |v: &[f64]| vec![10.0 * (v[1] - v[0] * v[0]), 1.0 - v[0]];
        let m = minerr(&rosen, &[-1.2, 1.0], None, &o, Cancel::NONE).unwrap();
        assert!(m.partial);
        assert!(m.x.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn minerr_boundaries() {
        let o = Options::default();
        let f = |v: &[f64]| vec![v[0]];
        assert!(matches!(minerr(&f, &[], None, &o, Cancel::NONE), Err(NumError::Domain(_))));
        let s = |v: &[f64]| vec![v[0] / 0.0];
        assert!(matches!(minerr(&s, &[1.0], None, &o, Cancel::NONE), Err(NumError::Domain(_))));
    }

    #[test]
    fn jacobian_and_gradient() {
        // J 해석값: [[2x, 2y],[y, x]] at (1,2) = [[2,4],[2,1]]
        let j = jacobian(&circle_hyperbola, &[1.0, 2.0], Cancel::NONE).unwrap();
        for (r, c, v) in [(0, 0, 2.0), (0, 1, 4.0), (1, 0, 2.0), (1, 1, 1.0)] {
            close(j[(r, c)], v, 1e-8);
        }
        // ∇(x²+3y) = (2x, 3)
        let g = gradient(&|v: &[f64]| v[0] * v[0] + 3.0 * v[1], &[1.5, 7.0], Cancel::NONE).unwrap();
        close(g[0], 3.0, 1e-8);
        close(g[1], 3.0, 1e-8);
        assert!(matches!(jacobian(&circle_hyperbola, &[], Cancel::NONE), Err(NumError::Domain(_))));
        let flag = AtomicBool::new(true);
        assert_eq!(jacobian(&circle_hyperbola, &[1.0, 2.0], Cancel::new(&flag)), Err(NumError::Cancelled));
    }
}
