//! 강성 풀이기: `radau`(Radau IIA 5차, `russell_ode` Radau5). Mathcad `Radau` 대응이고
//! `BDF`·`AdamsBDF` 도 이것으로 대체한다(같은 알고리즘이 아님 — 도움말에 명시).

use faer::Mat;
use russell_ode::prelude::{Method, NoArgs, OdeSolver, Params, Samples, System};

use super::{Eval, OdeTol, tabulate};
use crate::{Cancel, NumError, Result};

/// 적응 스텝 Radau5(암시적, 야코비안은 수치 차분). 표 모양은 [`super::rkfixed`] 와 같고 출력은 x1..x2 를
/// `npoints` 등분한 점이다. 구간마다 새로 풀어 끝점은 풀이기 값 그대로다.
/// Newton 이 수렴하지 못하거나 스텝이 너무 작아지면 `NoConvergence`, 행렬 분해 실패면 `Singular`.
/// 근거: Hairer–Wanner, *Solving ODEs II* 2판(2002) IV.8 의 RADAU5.
pub fn radau<F>(y0: &[f64], x1: f64, x2: f64, npoints: usize, d: &F, tol: OdeTol, cancel: Cancel<'_>) -> Result<Mat<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>> + Sync,
{
    tol.validate()?;
    let ev = Eval::new(d, y0.len(), cancel);
    tabulate(y0, x1, x2, npoints, cancel, |y, xa, xb| radau_span(&ev, y, xa, xb, tol))
}

/// russell_ode 는 x1 > x0 만 받으므로 거꾸로 풀 때는 t=-x 로 바꾼다(dz/dt = -f(-t, z)).
fn radau_span<F>(ev: &Eval<'_, F>, y0: &[f64], xa: f64, xb: f64, tol: OdeTol) -> Result<Vec<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>> + Sync,
{
    let n = y0.len();
    let sgn = if xb >= xa { 1.0 } else { -1.0 };
    let mut params = Params::new(Method::Radau5);
    params.set_tolerances(tol.atol, tol.rtol, None).map_err(|e| NumError::Domain(e.into()))?;
    let system = System::new(n, |f, t, y, _: &mut NoArgs| {
        let mut out = vec![0.0; n];
        ev.call(sgn * t, y.as_data(), &mut out);
        if ev.failed() {
            return Err("stop");
        }
        for (fi, o) in f.as_mut_data().iter_mut().zip(&out) {
            *fi = sgn * o;
        }
        Ok(())
    });
    let mut solver = OdeSolver::new(params, system).map_err(|e| NumError::Domain(e.into()))?;
    // Vector 형은 russell_lab 소속이라 이름을 쓰려면 직접 의존성이 필요하다(새 의존성 금지) — 표본의
    // 벡터를 받아 내용만 바꿔 쓴다.
    let (_, _, mut y, _) = Samples::robertson();
    *y.as_mut_data() = y0.to_vec();
    let r = solver.solve(&mut y, sgn * xa, sgn * xb, None, &mut 0, None);
    if let Some(e) = ev.take_err() {
        return Err(e);
    }
    r.map_err(|msg| {
        if msg.contains("factorization") {
            NumError::Singular(msg.into())
        } else {
            NumError::NoConvergence { iterations: solver.stats().n_steps, residual: f64::NAN }
        }
    })?;
    let out = y.as_data().clone();
    if out.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain(format!("x={xb} 에서 해가 유한하지 않음")));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn stiff_linear_problem_has_exact_solution() {
        // y' = -1000(y - cos x) - sin x, y(0)=1 의 해는 y=cos x (대입하면 우변 = -sin x = y').
        let d = |x: f64, y: &[f64]| Ok(vec![-1000.0 * (y[0] - x.cos()) - x.sin()]);
        let t = radau(&[1.0], 0.0, 1.0, 5, &d, OdeTol { rtol: 1e-8, atol: 1e-10 }, Cancel::NONE).unwrap();
        assert_eq!(t.nrows(), 6);
        for i in 0..=5 {
            assert!((t[(i, 1)] - t[(i, 0)].cos()).abs() < 1e-6, "row {i}");
        }
    }

    #[test]
    fn robertson_matches_published_reference() {
        // Robertson (Hairer–Wanner II, 식 (1.4)), t=40. 기준값 y1=0.7158270687, y3=0.2841637457
        // (IVP 시험 모음 공개 기준값, P0 실측과 같은 4자리 y1≈0.7158). 질량 보존 Σy=1 은 손으로 확인되는 항등식.
        let d = |_x: f64, y: &[f64]| {
            Ok(vec![
                -0.04 * y[0] + 1.0e4 * y[1] * y[2],
                0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1],
                3.0e7 * y[1] * y[1],
            ])
        };
        let t = radau(&[1.0, 0.0, 0.0], 0.0, 40.0, 1, &d, OdeTol { rtol: 1e-8, atol: 1e-10 }, Cancel::NONE).unwrap();
        assert!((t[(1, 1)] - 0.7158270687).abs() < 1e-6);
        assert!((t[(1, 3)] - 0.2841637457).abs() < 1e-6);
        assert!((t[(1, 1)] + t[(1, 2)] + t[(1, 3)] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn backward_integration_uses_sign_change() {
        // y'=y, y(1)=e → y(0)=1.
        let d = |_x: f64, y: &[f64]| Ok(vec![y[0]]);
        let t = radau(&[std::f64::consts::E], 1.0, 0.0, 2, &d, OdeTol::default(), Cancel::NONE).unwrap();
        assert!((t[(2, 1)] - 1.0).abs() < 1e-6);
        assert!((t[(1, 1)] - 0.5f64.exp()).abs() < 1e-6);
    }

    #[test]
    fn bad_arguments_and_blowup_are_errors() {
        let d = |_x: f64, y: &[f64]| Ok(vec![y[0]]);
        let tol = OdeTol::default();
        let c = Cancel::NONE;
        assert!(matches!(radau(&[], 0.0, 1.0, 3, &d, tol, c), Err(NumError::Domain(_))));
        assert!(matches!(radau(&[1.0], 0.0, 1.0, 0, &d, tol, c), Err(NumError::Domain(_))));
        assert!(matches!(radau(&[1.0], 2.0, 2.0, 3, &d, tol, c), Err(NumError::Domain(_))));
        assert!(matches!(radau(&[1.0], 0.0, 1.0, 3, &d, OdeTol { rtol: 1e-8, atol: 0.0 }, c), Err(NumError::Domain(_))));
        let bad_len = |_x: f64, _y: &[f64]| Ok(vec![0.0, 0.0]);
        assert!(matches!(radau(&[1.0], 0.0, 1.0, 3, &bad_len, tol, c), Err(NumError::Domain(_))));
        // y'=y² 는 x=1 에서 발산.
        let blow = |_x: f64, y: &[f64]| Ok(vec![y[0] * y[0]]);
        assert!(radau(&[1.0], 0.0, 2.0, 2, &blow, tol, c).is_err());
    }

    #[test]
    fn cancel_stops_stiff_solve() {
        let flag = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let d = |x: f64, y: &[f64]| {
            if calls.fetch_add(1, Ordering::Relaxed) == 30 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(vec![-1000.0 * (y[0] - x.cos()) - x.sin()])
        };
        let r = radau(&[1.0], 0.0, 1.0e6, 1000, &d, OdeTol::default(), Cancel::new(&flag));
        assert_eq!(r.unwrap_err(), NumError::Cancelled);
        assert!(calls.load(Ordering::Relaxed) < 500);
    }
}
