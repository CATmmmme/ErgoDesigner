//! 비강성 명시적 풀이기: `rkfixed`(고정 스텝 RK4), `rkadapt`(적응 DoPri5).

use ode_solvers::dop_shared::IntegrationError;
use ode_solvers::{DVector, Dopri5, OutputType, System};

use super::{Eval, OdeTol, tabulate};
use crate::{Cancel, NumError, Result};
use faer::Mat;

/// 고정 스텝 4차 Runge–Kutta. `npoints` 스텝 뒤 (npoints+1)×(n+1) 표(열 0 = x). 한 행이 한 스텝이다.
/// 식: Hairer–Nørsett–Wanner, *Solving ODEs I* 2판(2008) p.138 의 고전 4단 RK
/// (k1=f(x,y), k2=f(x+h/2,y+h/2·k1), k3=f(x+h/2,y+h/2·k2), k4=f(x+h,y+h·k3), y+=h/6·(k1+2k2+2k3+k4)).
/// x2 < x1 이면 거꾸로 적분한다.
pub fn rkfixed<F>(y0: &[f64], x1: f64, x2: f64, npoints: usize, d: &F, cancel: Cancel<'_>) -> Result<Mat<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    let ev = Eval::new(d, y0.len(), cancel);
    tabulate(y0, x1, x2, npoints, cancel, |y, xa, xb| {
        let h = xb - xa;
        let step = |k: &[f64], s: f64| -> Vec<f64> { y.iter().zip(k).map(|(y, k)| y + s * k).collect() };
        let k1 = ev.try_call(xa, y)?;
        let k2 = ev.try_call(xa + h / 2.0, &step(&k1, h / 2.0))?;
        let k3 = ev.try_call(xa + h / 2.0, &step(&k2, h / 2.0))?;
        let k4 = ev.try_call(xb, &step(&k3, h))?;
        let next: Vec<f64> = (0..y.len()).map(|i| y[i] + h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i])).collect();
        if next.iter().any(|v| !v.is_finite()) {
            return Err(NumError::Domain(format!("x={xb} 에서 해가 유한하지 않음")));
        }
        Ok(next)
    })
}

/// 적응 스텝 Dormand–Prince 5(4)(`ode_solvers` Dopri5). 내부 스텝은 허용 오차로 고르고 출력은 x1..x2 를
/// `npoints` 등분한 점에서 낸다(표 모양은 [`rkfixed`] 와 같다). 한 구간 스텝 수가 10만을 넘거나 스텝이
/// 0 으로 줄거나 강성이 감지되면 오류(강성이면 [`super::radau`] 를 쓸 것).
/// Dense 출력의 끝점 오차(P0 실측 7.02e-3, `docs/spikes/p0-versions.md`)를 피하려고 구간마다 Sparse 출력으로
/// 따로 풀어 끝점을 풀이기 값 그대로 쓴다.
pub fn rkadapt<F>(y0: &[f64], x1: f64, x2: f64, npoints: usize, d: &F, tol: OdeTol, cancel: Cancel<'_>) -> Result<Mat<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    tol.validate()?;
    let ev = Eval::new(d, y0.len(), cancel);
    tabulate(y0, x1, x2, npoints, cancel, |y, xa, xb| dopri5_span(&ev, y, xa, xb, tol))
}

struct Sys<'a, F>(&'a Eval<'a, F>);

impl<F: Fn(f64, &[f64]) -> Result<Vec<f64>>> System<f64, DVector<f64>> for Sys<'_, F> {
    fn system(&self, x: f64, y: &DVector<f64>, dy: &mut DVector<f64>) {
        self.0.call(x, y.as_slice(), dy.as_mut_slice());
    }

    // 우변에서 오류·취소가 나면 이 스텝이 끝난 뒤 바로 멈춘다.
    fn solout(&mut self, _x: f64, _y: &DVector<f64>, _dy: &DVector<f64>) -> bool {
        self.0.failed()
    }
}

/// xa 에서 xb(어느 쪽이든)까지 y 를 한 번에 적분한 끝값(Sparse 출력의 마지막 점).
pub(crate) fn dopri5_span<F>(ev: &Eval<'_, F>, y0: &[f64], xa: f64, xb: f64, tol: OdeTol) -> Result<Vec<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    if xa == xb {
        return Ok(y0.to_vec());
    }
    let mut s = Dopri5::new(Sys(ev), xa, xb, 0.0, DVector::from_column_slice(y0), tol.rtol, tol.atol);
    s.set_output(OutputType::Sparse);
    let r = s.integrate();
    if let Some(e) = ev.take_err() {
        return Err(e);
    }
    r.map_err(|e| match e {
        IntegrationError::MaxNumStepReached { n_step, .. } => {
            NumError::NoConvergence { iterations: n_step as usize, residual: f64::NAN }
        }
        other => NumError::Singular(other.to_string()),
    })?;
    let y = s.y_out().last().expect("Sparse 출력은 초기점을 담는다").as_slice().to_vec();
    if y.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain(format!("x={xb} 에서 해가 유한하지 않음")));
    }
    Ok(y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn exp_rhs(_x: f64, y: &[f64]) -> Result<Vec<f64>> {
        Ok(vec![y[0]])
    }

    #[test]
    fn rkfixed_matches_rk4_closed_form_for_linear_ode() {
        // y'=y 에 RK4 한 스텝은 y·(1+h+h²/2+h³/6+h⁴/24) (손 계산). h=0.1, 10 스텝.
        let t = rkfixed(&[1.0], 0.0, 1.0, 10, &exp_rhs, Cancel::NONE).unwrap();
        let h: f64 = 0.1;
        let g = 1.0 + h + h * h / 2.0 + h.powi(3) / 6.0 + h.powi(4) / 24.0;
        assert_eq!((t.nrows(), t.ncols()), (11, 2));
        assert_eq!((t[(0, 0)], t[(0, 1)], t[(10, 0)]), (0.0, 1.0, 1.0));
        assert!((t[(10, 1)] - g.powi(10)).abs() < 1e-13);
        // 해석해 e 와의 전역 오차는 ≈ e·h⁴/120 = 1.9e-6 수준.
        assert!((t[(10, 1)] - std::f64::consts::E).abs() < 3e-6);
    }

    #[test]
    fn rkfixed_backward_and_two_components() {
        // y''=-y, y(π)=-1, y'(π)=0 → cos x. x 를 π → 0 으로 거꾸로.
        let d = |_x: f64, y: &[f64]| Ok(vec![y[1], -y[0]]);
        let t = rkfixed(&[-1.0, 0.0], std::f64::consts::PI, 0.0, 200, &d, Cancel::NONE).unwrap();
        assert!((t[(200, 1)] - 1.0).abs() < 1e-6);
        assert!(t[(200, 2)].abs() < 1e-6);
    }

    #[test]
    fn rkadapt_oscillator_full_period_endpoint() {
        // y''=-y, y(0)=1, y'(0)=0 → cos. 끝점(2π)이 Dense 결함 없이 맞아야 한다.
        let d = |_x: f64, y: &[f64]| Ok(vec![y[1], -y[0]]);
        let tol = OdeTol { rtol: 1e-10, atol: 1e-12 };
        let t = rkadapt(&[1.0, 0.0], 0.0, 2.0 * std::f64::consts::PI, 8, &d, tol, Cancel::NONE).unwrap();
        assert_eq!(t.nrows(), 9);
        for i in 0..=8 {
            let x = t[(i, 0)];
            assert!((t[(i, 1)] - x.cos()).abs() < 1e-8, "row {i}");
            assert!((t[(i, 2)] + x.sin()).abs() < 1e-8, "row {i}");
        }
        assert_eq!(t[(8, 0)], 2.0 * std::f64::consts::PI);
    }

    #[test]
    fn rkadapt_negative_x_and_backward() {
        // y'=y, y(-1)=e⁻¹ → y(0)=1 (x 가 음수인 구간 — ode_solvers Dense 는 |x| 로 비교해 틀린다).
        let e1 = (-1.0f64).exp();
        let t = rkadapt(&[e1], -1.0, 0.0, 4, &exp_rhs, OdeTol::default(), Cancel::NONE).unwrap();
        assert!((t[(4, 1)] - 1.0).abs() < 1e-7);
        // 거꾸로: y(1)=e → y(0)=1.
        let t = rkadapt(&[std::f64::consts::E], 1.0, 0.0, 3, &exp_rhs, OdeTol::default(), Cancel::NONE).unwrap();
        assert!((t[(3, 1)] - 1.0).abs() < 1e-7);
    }

    #[test]
    fn bad_arguments_are_domain_errors() {
        let c = Cancel::NONE;
        let tol = OdeTol::default();
        let dom = |r: Result<Mat<f64>>| matches!(r, Err(NumError::Domain(_)));
        assert!(dom(rkfixed(&[], 0.0, 1.0, 5, &exp_rhs, c)));
        assert!(dom(rkfixed(&[1.0], 0.0, 1.0, 0, &exp_rhs, c)));
        assert!(dom(rkfixed(&[1.0], 1.0, 1.0, 5, &exp_rhs, c)));
        assert!(dom(rkfixed(&[f64::NAN], 0.0, 1.0, 5, &exp_rhs, c)));
        assert!(dom(rkadapt(&[], 0.0, 1.0, 5, &exp_rhs, tol, c)));
        assert!(dom(rkadapt(&[1.0], 0.0, 1.0, 0, &exp_rhs, tol, c)));
        assert!(dom(rkadapt(&[1.0], 0.0, 1.0, 5, &exp_rhs, OdeTol { rtol: 0.0, atol: 1e-9 }, c)));
        // 우변 길이 불일치·오류 전달.
        let bad_len = |_x: f64, _y: &[f64]| Ok(vec![0.0, 0.0]);
        assert!(dom(rkfixed(&[1.0], 0.0, 1.0, 5, &bad_len, c)));
        assert!(dom(rkadapt(&[1.0], 0.0, 1.0, 5, &bad_len, tol, c)));
        let fails = |_x: f64, _y: &[f64]| Err(NumError::Domain("정의역 밖".into()));
        assert_eq!(rkadapt(&[1.0], 0.0, 1.0, 5, &fails, tol, c).unwrap_err(), NumError::Domain("정의역 밖".into()));
    }

    #[test]
    fn finite_time_blowup_is_an_error_not_a_value() {
        // y'=y², y(0)=1 은 x=1 에서 발산. [0,2] 를 끝까지 풀었다고 하면 안 된다.
        let d = |_x: f64, y: &[f64]| Ok(vec![y[0] * y[0]]);
        assert!(rkadapt(&[1.0], 0.0, 2.0, 4, &d, OdeTol::default(), Cancel::NONE).is_err());
        assert!(rkfixed(&[1.0], 0.0, 2.0, 40, &d, Cancel::NONE).is_err());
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
        let c = Cancel::new(&flag);
        assert_eq!(rkfixed(&[1.0], 0.0, 1.0, 1_000_000, &d, c).unwrap_err(), NumError::Cancelled);
        assert!(calls.load(Ordering::Relaxed) < 100);
        flag.store(false, Ordering::Relaxed);
        calls.store(0, Ordering::Relaxed);
        assert_eq!(rkadapt(&[1.0], 0.0, 1.0, 100_000, &d, OdeTol::default(), c).unwrap_err(), NumError::Cancelled);
        assert!(calls.load(Ordering::Relaxed) < 1000);
    }
}
