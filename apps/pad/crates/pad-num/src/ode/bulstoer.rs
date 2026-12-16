//! Gragg–Bulirsch–Stoer 외삽 (Mathcad `Bulstoer` 대응, W3-11). 직접 구현이다.
//!
//! 근거: Hairer–Nørsett–Wanner, *Solving ODEs I* 2판(2008) II.9 '외삽 방법' — 절 번호만 적는다(식 번호는
//! 책을 못 펴 확인 못 함). 구성:
//!  - 기본 방법: Gragg 의 변형 중점 규칙. y_1 = y_0 + h f(x_0,y_0), y_{i+1} = y_{i-1} + 2h f(x_i,y_i)
//!    (h = H/n, n 짝수). Gragg 정리(II.9, Theorem 9.1)로 y_n 의 오차는 h² 의 거듭제곱 전개다.
//!  - 평활 단계 S = ¼(y_{n-1} + 2y_n + y_{n+1}) = ½(y_{n-1} + y_n + h f(x_n,y_n)) (II.9 Gragg 평활): 약한 불안정을 누른다.
//!  - 스텝 수열: 조화 수열 n_j = 2, 4, 6, 8, … (II.9 'ODEX' 가 쓰는 수열).
//!  - 외삽: Aitken–Neville, h² 전개이므로 T_{j,k+1} = T_{j,k} + (T_{j,k} - T_{j-1,k}) / ((n_j/n_{j-k})² - 1).
//!  - 오차 추정 err_j = ‖T_{j,j} - T_{j,j-1}‖(II.4 척도 rms 노름), err_j ≤ 1 이면 채택(j ≥ 2).
//!  - 스텝 제어: H_new = H · 0.94 · (0.65/err_j)^{1/(2j-1)} (II.9 의 ODEX 상수; 공개 구현 문서
//!    https://hipparchus.org/apidocs-3.1/org/hipparchus/ode/nonstiff/GraggBulirschStoerIntegrator.html 의
//!    기본값 stepControl1=0.65·stepControl2=0.94 와 같은 값으로 대조).
//!  - 차수: 목표 열 kt 를 이어 가며 한 스텝은 열 kt+1 까지(수렴한 열이 kt 이상이면 한 열 더) 본다. 본 열들 중 (일량 A_j / 스텝 배율)이 가장
//!    작은 열을 다음 목표로 삼는다(II.9 '스텝당 일량 최소' 의 단순판 — ODEX 의 수렴 감시 창은 생략, 다듬을 곳).

use faer::Mat;

use super::adams::{err_norm, start_step};
use super::{Eval, OdeTol, tabulate};
use crate::{Cancel, NumError, Result};

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html (조회 2026-11-09).
/// 외삽 표의 최대 열 수. `[사용자 2026-11-09]` 8 — 최대 n=16, 스텝당 우변 최대 72 번(ODEX 기본 9 보다 하나 적게). 열 수 상한은 Mathcad 도움말에 없음.
const KMAX: usize = 8;
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html (조회 2026-11-09).
/// 한 출력 구간의 최대 시도(채택+거절) 수. `[사용자 2026-11-09]` 10만 — `rkadapt` 의 스텝 상한과 같은 크기. 시도 상한은 Mathcad 도움말에 없음.
const MAX_STEPS: usize = 100_000;

/// Gragg–Bulirsch–Stoer 외삽. 표 모양·인수는 [`super::rkadapt`] 와 같다(출력은 x1..x2 를 `npoints` 등분한 점,
/// 구간 사이에는 스텝 제안만 이어 쓴다). 스텝 수 초과·스텝이 x 에 비해 사라지면 `NoConvergence`,
/// 우변 오류·비유한 값은 `Domain`. 비강성 전용이다.
pub fn bulstoer<F>(y0: &[f64], x1: f64, x2: f64, npoints: usize, d: &F, tol: OdeTol, cancel: Cancel<'_>) -> Result<Mat<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    tol.validate()?;
    let ev = Eval::new(d, y0.len(), cancel);
    let mut carry: Option<Ctl> = None;
    tabulate(y0, x1, x2, npoints, cancel, |y, xa, xb| {
        let ctl = match carry {
            Some(c) => c,
            None => Ctl { h: start_step(&ev, y, &ev.try_call(xa, y)?, xa, xb - xa, tol)?, kt: start_target(tol) },
        };
        let (yb, ctl) = integrate(&ev, y, xa, xb, ctl, tol)?;
        carry = Some(ctl);
        Ok(yb)
    })
}

/// 변형 중점 규칙으로 x→x+H 를 n 등분(f0 = f(x,y) 는 호출 쪽이 준다). 중간값이 유한하지 않으면 `None`.
fn gragg<F>(ev: &Eval<'_, F>, x: f64, y: &[f64], f0: &[f64], big_h: f64, n: usize) -> Result<Option<Vec<f64>>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    let h = big_h / n as f64;
    let mut prev = y.to_vec();
    let mut cur: Vec<f64> = y.iter().zip(f0).map(|(y, f)| y + h * f).collect();
    for i in 1..n {
        let f = ev.try_call(x + i as f64 * h, &cur)?;
        let next: Vec<f64> = prev.iter().zip(&f).map(|(p, f)| p + 2.0 * h * f).collect();
        if next.iter().any(|v| !v.is_finite()) {
            return Ok(None);
        }
        prev = std::mem::replace(&mut cur, next);
    }
    let f = ev.try_call(x + big_h, &cur)?;
    let s: Vec<f64> = (0..y.len()).map(|c| 0.5 * (prev[c] + cur[c] + h * f[c])).collect();
    Ok(if s.iter().all(|v| v.is_finite()) { Some(s) } else { None })
}

/// 스텝마다 이어 쓰는 제어 상태: 다음 스텝 제안과 목표 열 수.
#[derive(Clone, Copy)]
struct Ctl {
    h: f64,
    kt: usize,
}

/// ODEX 식 시작 목표 열 수 k = clamp(⌊0.6·(-log10 rtol) + 1.5⌋, 2, KMAX-1) (Hairer 의 ODEX 초기 차수 어림,
/// 책 II.9 의 차수 제어 첫머리). 상수는 기억에 의존하므로 `[사용자 2026-11-09]`. 이 규칙은 Mathcad 도움말에 없음.
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html (조회 2026-11-09).
fn start_target(tol: OdeTol) -> usize {
    ((0.6 * -tol.rtol.log10() + 1.5).floor() as usize).clamp(2, KMAX - 1)
}

/// 스텝 H·열 j 의 오차 err 로 얻는 다음 스텝 배율 0.94·(0.65/err)^{1/(2j-1)} (II.9, 위 머리글 참고).
fn step_factor(err: f64, j: usize) -> f64 {
    (0.94 * (0.65 / err.max(1e-10)).powf(1.0 / (2 * j - 1) as f64)).clamp(0.02, 4.0)
}

/// 열 j 까지 쓰는 우변 호출 수 A_j = 1 + Σ_{i≤j} n_i (n_i = 2i; f0 한 번 + 열마다 n_i 번) — II.9 의 일량 A_k 꼴.
fn work(j: usize) -> f64 {
    (1 + j * (j + 1)) as f64
}

/// xa→xb 를 적응 외삽 스텝으로 적분하고 (끝값, 다음 제어 상태)를 돌려준다.
/// 한 스텝은 열 `kt+1` 까지 보고, 처음 수렴한 열 j 가 kt 이상이면 j+1 열도 본다. 본 열들 가운데
/// (일량 A/스텝 배율)이 가장 작은 열을 다음 목표로 삼는다(II.9 '스텝당 일량 최소' 차수 선택의 단순판).
/// 결과는 처음 수렴한 열의 값이다.
fn integrate<F>(ev: &Eval<'_, F>, y0: &[f64], xa: f64, xb: f64, mut ctl: Ctl, tol: OdeTol) -> Result<(Vec<f64>, Ctl)>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    let n = y0.len();
    let (mut x, mut y) = (xa, y0.to_vec());
    let mut steps = 0usize;
    while x != xb {
        steps += 1;
        let no_conv = || NumError::NoConvergence { iterations: steps, residual: f64::NAN };
        if steps > MAX_STEPS {
            return Err(no_conv());
        }
        let rem = xb - x;
        let clipped = ctl.h.abs() >= rem.abs();
        let h = if clipped { rem } else { ctl.h };
        if x + h == x {
            return Err(no_conv());
        }
        let f0 = ev.try_call(x, &y)?;
        // 외삽 표 한 줄씩: row[k-1] = T_{j,k}.
        let mut prev_row: Vec<Vec<f64>> = Vec::new();
        let mut errs: Vec<(usize, f64)> = Vec::new();
        let mut accepted: Option<(usize, Vec<f64>)> = None;
        for j in 1..=KMAX {
            // 수렴 전에는 kt+1 열까지, 수렴한 열이 목표 이상이면 한 열 더 봐서 차수를 올릴 근거를 얻는다.
            match &accepted {
                None if j > ctl.kt + 1 => break,
                Some((cj, _)) if j > cj + 1 || *cj < ctl.kt => break,
                _ => {}
            }
            let nj = 2 * j;
            let Some(t1) = gragg(ev, x, &y, &f0, h, nj)? else {
                errs.push((j.max(2), f64::INFINITY));
                break;
            };
            let mut row = vec![t1];
            for k in 1..j {
                let r = (nj as f64 / (2 * (j - k)) as f64).powi(2) - 1.0;
                let v: Vec<f64> = (0..n).map(|c| row[k - 1][c] + (row[k - 1][c] - prev_row[k - 1][c]) / r).collect();
                row.push(v);
            }
            if j >= 2 {
                let diff: Vec<f64> = (0..n).map(|c| row[j - 1][c] - row[j - 2][c]).collect();
                let err = err_norm(&diff, &y, &row[j - 1], tol);
                errs.push((j, if err.is_finite() { err } else { f64::INFINITY }));
                if accepted.is_none() && err <= 1.0 {
                    accepted = Some((j, row[j - 1].clone()));
                }
            }
            prev_row = row;
        }
        match accepted {
            Some((_, ynew)) => {
                let (best_j, best_fac) = errs
                    .iter()
                    .map(|&(j, e)| (j, step_factor(e, j)))
                    .min_by(|a, b| (work(a.0) / a.1).total_cmp(&(work(b.0) / b.1)))
                    .expect("수렴한 열은 errs 에 있다");
                x = if clipped { xb } else { x + h };
                y = ynew;
                ctl.kt = best_j;
                // 끝점에 맞추려 줄인 스텝은 다음 제안을 줄이는 데만 쓴다.
                ctl.h = if clipped { ctl.h * best_fac.min(1.0) } else { h * best_fac };
            }
            None => {
                let &(jl, el) = errs.last().expect("열 2 이상까지 본다");
                let fac = if el.is_finite() { step_factor(el, jl).min(0.9) } else { 0.25 };
                ctl.h = h * fac;
            }
        }
    }
    Ok((y, ctl))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    const PI: f64 = std::f64::consts::PI;

    fn tight() -> OdeTol {
        OdeTol { rtol: 1e-10, atol: 1e-12 }
    }

    #[test]
    fn exponential_and_oscillator_match_closed_forms() {
        let t = bulstoer(&[1.0], 0.0, 1.0, 4, &|_x: f64, y: &[f64]| Ok(vec![y[0]]), tight(), Cancel::NONE).unwrap();
        assert_eq!((t.nrows(), t.ncols()), (5, 2));
        for i in 0..=4 {
            assert!((t[(i, 1)] - t[(i, 0)].exp()).abs() < 1e-8, "row {i}");
        }
        assert_eq!(t[(4, 0)], 1.0);
        let d = |_x: f64, y: &[f64]| Ok(vec![y[1], -y[0]]);
        let t = bulstoer(&[1.0, 0.0], 0.0, 4.0 * PI, 16, &d, tight(), Cancel::NONE).unwrap();
        for i in 0..=16 {
            let x = t[(i, 0)];
            assert!((t[(i, 1)] - x.cos()).abs() < 1e-7, "row {i}");
            assert!((t[(i, 2)] + x.sin()).abs() < 1e-7, "row {i}");
        }
        assert_eq!(t[(16, 0)], 4.0 * PI);
    }

    #[test]
    fn polynomial_solution_is_reproduced() {
        // y'=3x², y=x³+1: 외삽 표 두 열이면 3차 다항식 해는 반올림 오차까지 정확하다.
        let d = |x: f64, _y: &[f64]| Ok(vec![3.0 * x * x]);
        let t = bulstoer(&[1.0], 0.0, 2.0, 1, &d, tight(), Cancel::NONE).unwrap();
        assert!((t[(1, 1)] - 9.0).abs() < 1e-11);
    }

    #[test]
    fn backward_and_negative_x() {
        let e1 = (-1.0f64).exp();
        let e = |_x: f64, y: &[f64]| Ok(vec![y[0]]);
        let t = bulstoer(&[e1], -1.0, 0.0, 4, &e, tight(), Cancel::NONE).unwrap();
        assert!((t[(4, 1)] - 1.0).abs() < 1e-9);
        let t = bulstoer(&[std::f64::consts::E], 1.0, 0.0, 3, &e, tight(), Cancel::NONE).unwrap();
        assert!((t[(3, 1)] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn arenstorf_orbit_returns_after_one_period() {
        // Hairer I, 서장 (0.1)–(0.2) Arenstorf 궤도(제한 3체): μ=0.012277471, 한 주기 T 뒤 초기값으로 돌아온다.
        let (mu, mp) = (0.012_277_471_f64, 1.0 - 0.012_277_471_f64);
        let d = move |_x: f64, y: &[f64]| {
            let d1 = ((y[0] + mu).powi(2) + y[1] * y[1]).powf(1.5);
            let d2 = ((y[0] - mp).powi(2) + y[1] * y[1]).powf(1.5);
            Ok(vec![
                y[2],
                y[3],
                y[0] + 2.0 * y[3] - mp * (y[0] + mu) / d1 - mu * (y[0] - mp) / d2,
                y[1] - 2.0 * y[2] - mp * y[1] / d1 - mu * y[1] / d2,
            ])
        };
        let y0 = [0.994, 0.0, 0.0, -2.001_585_106_379_082_5];
        let period = 17.065_216_560_157_963;
        let t = bulstoer(&y0, 0.0, period, 1, &d, OdeTol { rtol: 1e-12, atol: 1e-13 }, Cancel::NONE).unwrap();
        for c in 0..4 {
            assert!((t[(1, c + 1)] - y0[c]).abs() < 1e-5, "성분 {c}: {}", t[(1, c + 1)]);
        }
    }

    #[test]
    fn rhs_calls_stay_low_on_smooth_problem() {
        let calls = AtomicUsize::new(0);
        let d = |_x: f64, y: &[f64]| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(vec![y[1], -y[0]])
        };
        let t = bulstoer(&[1.0, 0.0], 0.0, 20.0 * PI, 1, &d, OdeTol { rtol: 1e-8, atol: 1e-10 }, Cancel::NONE).unwrap();
        assert!((t[(1, 1)] - 1.0).abs() < 1e-5);
        assert!(calls.load(Ordering::Relaxed) < 5000, "{}", calls.load(Ordering::Relaxed));
    }

    #[test]
    fn bad_arguments_are_domain_errors() {
        let c = Cancel::NONE;
        let tol = OdeTol::default();
        let e = |_x: f64, y: &[f64]| Ok(vec![y[0]]);
        let dom = |r: Result<Mat<f64>>| matches!(r, Err(NumError::Domain(_)));
        assert!(dom(bulstoer(&[], 0.0, 1.0, 5, &e, tol, c)));
        assert!(dom(bulstoer(&[1.0], 0.0, 1.0, 0, &e, tol, c)));
        assert!(dom(bulstoer(&[1.0], 1.0, 1.0, 5, &e, tol, c)));
        assert!(dom(bulstoer(&[f64::NAN], 0.0, 1.0, 5, &e, tol, c)));
        assert!(dom(bulstoer(&[1.0], 0.0, 1.0, 5, &e, OdeTol { rtol: 0.0, atol: 1e-9 }, c)));
        let bad_len = |_x: f64, _y: &[f64]| Ok(vec![0.0, 0.0]);
        assert!(dom(bulstoer(&[1.0], 0.0, 1.0, 5, &bad_len, tol, c)));
        let fails = |_x: f64, _y: &[f64]| Err(NumError::Domain("정의역 밖".into()));
        assert_eq!(bulstoer(&[1.0], 0.0, 1.0, 5, &fails, tol, c).unwrap_err(), NumError::Domain("정의역 밖".into()));
    }

    #[test]
    fn blowup_and_step_limit_are_errors_not_values() {
        let blow = |_x: f64, y: &[f64]| Ok(vec![y[0] * y[0]]);
        assert!(bulstoer(&[1.0], 0.0, 2.0, 4, &blow, OdeTol::default(), Cancel::NONE).is_err());
        let osc = |_x: f64, y: &[f64]| Ok(vec![y[1], -y[0]]);
        let r = bulstoer(&[1.0, 0.0], 0.0, 1.0e8, 1, &osc, tight(), Cancel::NONE);
        assert!(matches!(r, Err(NumError::NoConvergence { .. })), "{r:?}");
    }

    #[test]
    fn cancel_stops_long_integration() {
        let flag = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let d = |_x: f64, y: &[f64]| {
            if calls.fetch_add(1, Ordering::Relaxed) == 20 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(vec![y[0]])
        };
        let r = bulstoer(&[1.0], 0.0, 1.0, 100_000, &d, OdeTol::default(), Cancel::new(&flag));
        assert_eq!(r.unwrap_err(), NumError::Cancelled);
        assert!(calls.load(Ordering::Relaxed) < 1000);
    }
}
