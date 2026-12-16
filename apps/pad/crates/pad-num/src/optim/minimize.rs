//! 무제약 `minimize`/`maximize` — `argmin` 0.11 (L-BFGS + More-Thuente 줄 탐색 · Nelder-Mead).
//! 기울기는 수치 중심차분([`gradient`]). 경계·부등식이 있으면 [`super::constrained`] 로 간다.

use super::solve::gradient;
use super::{check_start, Options};
use crate::{Cancel, NumError, Result};
use argmin::core::{CostFunction, Error, Executor, Gradient, State, TerminationReason, TerminationStatus};
use argmin::solver::linesearch::MoreThuenteLineSearch;
use argmin::solver::neldermead::NelderMead;
use argmin::solver::quasinewton::LBFGS;

/// 무제약 방법. `Lbfgs` 가 기본 권장(매끄러운 함수), `NelderMead` 는 도함수 없는 대비책.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/optimization_functions.html (조회 2026-11-09).
    /// L-BFGS, 기억 길이 m=7 (Nocedal & Wright 2판 7.2절은 3~20 권장; argmin 예제 값) `[사용자 2026-11-09]`. 기억 길이는 Mathcad 도움말에 없음.
    Lbfgs,
    /// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/optimization_functions.html (조회 2026-11-09).
    /// Nelder-Mead 단체법. 반복 상한은 `max_iter × 10` (단체법은 반복당 개선이 작다) `[사용자 2026-11-09]`. 이 배수는 Mathcad 도움말에 없음.
    NelderMead,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Minimum {
    pub x: Vec<f64>,
    /// 목적 함수 값(`maximize` 는 최댓값 그대로).
    pub fx: f64,
    pub iterations: usize,
}

struct Obj<'a> {
    f: &'a dyn Fn(&[f64]) -> f64,
    cancel: Cancel<'a>,
    /// 참이면 비유한 값을 `+∞` 로 밀어낸다(Nelder-Mead 는 비용 오류에서 argmin 이 unwrap 패닉을 낸다).
    lenient: bool,
}

impl CostFunction for Obj<'_> {
    type Param = Vec<f64>;
    type Output = f64;

    fn cost(&self, p: &Vec<f64>) -> std::result::Result<f64, Error> {
        // 취소되면 상수를 돌려 곧 수렴시키고, 호출한 쪽이 끝난 뒤 `cancel.check()` 로 오류를 낸다(argmin 오류 전파는 일부 풀이기에서 패닉)
        if self.cancel.check().is_err() {
            return Ok(0.0);
        }
        let v = (self.f)(p);
        if v.is_finite() {
            Ok(v)
        } else if self.lenient {
            Ok(f64::INFINITY)
        } else {
            Err(Error::msg("목적 함수가 유한하지 않다"))
        }
    }
}

impl Gradient for Obj<'_> {
    type Param = Vec<f64>;
    type Gradient = Vec<f64>;

    fn gradient(&self, p: &Vec<f64>) -> std::result::Result<Vec<f64>, Error> {
        if self.cancel.check().is_err() {
            return Ok(vec![0.0; p.len()]);
        }
        gradient(self.f, p, self.cancel).map_err(|e| Error::msg(e.to_string()))
    }
}

/// `min f(x)`. 반복 상한·줄 탐색 실패 등 `SolverConverged` 가 아닌 종료는 [`NumError::NoConvergence`].
pub fn minimize(
    f: &dyn Fn(&[f64]) -> f64,
    x0: &[f64],
    method: Method,
    opt: &Options,
    cancel: Cancel,
) -> Result<Minimum> {
    opt.validate()?;
    check_start(x0)?;
    let obj = Obj { f, cancel, lenient: method == Method::NelderMead };
    let fail = |e: Error| match cancel.check() {
        Err(c) => c,
        Ok(()) => NumError::Domain(format!("argmin: {e}")),
    };
    let (x, fx, iterations, status) = match method {
        Method::Lbfgs => {
            let ls: MoreThuenteLineSearch<Vec<f64>, Vec<f64>, f64> = MoreThuenteLineSearch::new();
            let solver = LBFGS::new(ls, 7).with_tolerance_grad(opt.tol).map_err(fail)?;
            let res = Executor::new(obj, solver)
                .configure(|s| s.param(x0.to_vec()).max_iters(opt.max_iter as u64))
                .run()
                .map_err(fail)?;
            let s = res.state();
            (s.get_best_param().cloned(), s.get_best_cost(), s.get_iter() as usize, s.get_termination_status().clone())
        }
        Method::NelderMead => {
            // 초기 단체: x0 와 좌표마다 5 % 키운 점(0 이면 0.00025) — MATLAB fminsearch 공개 문서의 방식
            let mut simplex = vec![x0.to_vec()];
            for i in 0..x0.len() {
                let mut p = x0.to_vec();
                p[i] = if p[i] == 0.0 { 0.00025 } else { p[i] * 1.05 };
                simplex.push(p);
            }
            let solver = NelderMead::new(simplex).with_sd_tolerance(opt.tol * opt.tol).map_err(fail)?;
            let res = Executor::new(obj, solver)
                .configure(|s| s.max_iters(opt.max_iter as u64 * 10))
                .run()
                .map_err(fail)?;
            let s = res.state();
            (s.get_best_param().cloned(), s.get_best_cost(), s.get_iter() as usize, s.get_termination_status().clone())
        }
    };
    cancel.check()?;
    let x = x.ok_or_else(|| NumError::Domain("해를 얻지 못했다".into()))?;
    if !matches!(status, TerminationStatus::Terminated(TerminationReason::SolverConverged)) {
        let residual = gradient(f, &x, cancel)?.iter().fold(0.0, |a: f64, b| a.max(b.abs()));
        return Err(NumError::NoConvergence { iterations, residual });
    }
    Ok(Minimum { x, fx, iterations })
}

/// `max f(x)` = `−min(−f)`. `fx` 는 최댓값.
pub fn maximize(
    f: &dyn Fn(&[f64]) -> f64,
    x0: &[f64],
    method: Method,
    opt: &Options,
    cancel: Cancel,
) -> Result<Minimum> {
    let mut m = minimize(&|x| -f(x), x0, method, opt, cancel)?;
    m.fx = -m.fx;
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    // Rosenbrock (1960): 최솟값 f(1,1)=0 (공개 표준 시험 함수)
    fn rosen(v: &[f64]) -> f64 {
        (1.0 - v[0]).powi(2) + 100.0 * (v[1] - v[0] * v[0]).powi(2)
    }

    #[test]
    fn minimize_lbfgs_rosenbrock() {
        let m = minimize(&rosen, &[-1.2, 1.0], Method::Lbfgs, &Options::default(), Cancel::NONE).unwrap();
        assert!((m.x[0] - 1.0).abs() < 1e-5 && (m.x[1] - 1.0).abs() < 1e-5, "{m:?}");
        assert!(m.fx < 1e-9);
    }

    #[test]
    fn minimize_nelder_mead_rosenbrock() {
        let o = Options { max_iter: 400, ..Options::default() };
        let m = minimize(&rosen, &[-1.2, 1.0], Method::NelderMead, &o, Cancel::NONE).unwrap();
        assert!((m.x[0] - 1.0).abs() < 1e-4 && (m.x[1] - 1.0).abs() < 1e-4, "{m:?}");
    }

    #[test]
    fn maximize_parabola() {
        // 손 계산: −(x−2)² − (y+1)² + 5 의 최댓값 5 at (2,−1)
        let f = |v: &[f64]| -(v[0] - 2.0).powi(2) - (v[1] + 1.0).powi(2) + 5.0;
        let m = maximize(&f, &[0.0, 0.0], Method::Lbfgs, &Options::default(), Cancel::NONE).unwrap();
        assert!((m.fx - 5.0).abs() < 1e-8);
        assert!((m.x[0] - 2.0).abs() < 1e-5 && (m.x[1] + 1.0).abs() < 1e-5);
    }

    #[test]
    fn minimize_boundaries() {
        let o = Options::default();
        assert!(matches!(minimize(&rosen, &[], Method::Lbfgs, &o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(minimize(&rosen, &[], Method::NelderMead, &o, Cancel::NONE), Err(NumError::Domain(_))));
        // 반복 상한 2 → 미수렴 오류
        let tight = Options { max_iter: 2, ..o };
        assert!(matches!(
            minimize(&rosen, &[-1.2, 1.0], Method::Lbfgs, &tight, Cancel::NONE),
            Err(NumError::NoConvergence { .. })
        ));
        // 아래로 무한한 함수는 오류(수렴하지 못함)
        let r = minimize(&|v: &[f64]| v[0], &[0.0], Method::Lbfgs, &o, Cancel::NONE);
        assert!(r.is_err(), "{r:?}");
    }

    #[test]
    fn minimize_cancel() {
        let flag = AtomicBool::new(true);
        let r = minimize(&rosen, &[-1.2, 1.0], Method::Lbfgs, &Options::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
        let r = minimize(&rosen, &[-1.2, 1.0], Method::NelderMead, &Options::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
    }
}
