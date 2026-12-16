//! 가변 스텝·가변 차수 Adams–Bashforth–Moulton PECE (Mathcad `Adams` 대응, W3-11). 직접 구현이다.
//!
//! 근거: Hairer–Nørsett–Wanner, *Solving ODEs I* 2판(2008) — 절 번호만 적는다(식 번호는 책을 못 펴 확인 못 함)
//!  - III.1 Adams 방법(AB: 과거 f 의 보간 다항식을 적분, AM: 새 점 x_{n+1} 을 보간점에 더함),
//!  - III.5 가변 스텝 다중단계법 — 불규칙한 x_i 위의 뉴턴 나눈차분으로 쓰면 스텝이 바뀌어도 계수를 따로
//!    구할 필요가 없다(여기서는 스텝비를 [0.5, 2] 로 제한),
//!  - III.7 구현: 차수 k 의 오차 추정은 인접 차수 보정식의 차이, 차수는 추정이 더 작은 쪽으로 한 단계씩,
//!  - II.4 척도 rms 노름(식 (4.11) 꼴)·시작 스텝 어림(II.4 '시작 스텝').
//!
//! 식 (기호: d_j = f[x_n..x_{n-j}], e_q = f[x_{n+1}, x_n..x_{n-q+1}] 나눈차분, h = x_{n+1}-x_n,
//! σ_i = (x_{n-i}-x_n)/h, I_j = ∫₀¹ Π_{i<j}(s-σ_i) ds):
//!   AB_k : y_p    = y_n + Σ_{j<k} d_j h^{j+1} I_j
//!   AM_k : y_c(k) = y_n + Σ_{j<k-1} d_j h^{j+1} I_j + e_{k-1} h^k I_{k-1}   (k 개 점 보간, 국소오차 O(h^{k+1}))
//!   추정 : est_k = ‖AM_{k+1} - AM_k‖(척도 rms), est_k ≤ 1 이면 채택하고 y = AM_k.
//! 한 스텝 = P(AB_k) E C(AM_k) E, 즉 우변 두 번. 구간 사이에서 역사·차수·스텝을 이어 쓴다(`tabulate` 의 FnMut).

use faer::Mat;

use super::{Eval, OdeTol, tabulate};
use crate::{Cancel, NumError, Result};

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html (조회 2026-11-09).
/// 최대 차수. `[사용자 2026-11-09]` 12 — Shampine–Gordon DE/DEABM 상한. 최대 차수는 Mathcad 도움말에 없음.
const KMAX: usize = 12;
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html (조회 2026-11-09).
/// 한 출력 구간의 최대 시도(채택+거절) 수. `[사용자 2026-11-09]` 10만 — `rkadapt` 의 스텝 상한과 같은 크기. 시도 상한은 Mathcad 도움말에 없음.
const MAX_STEPS: usize = 100_000;

/// 적응 가변 차수 Adams–Bashforth–Moulton. 표 모양·인수는 [`super::rkadapt`] 와 같다
/// (출력은 x1..x2 를 `npoints` 등분한 점). 스텝 수 초과·스텝이 x 에 비해 사라지면 `NoConvergence`,
/// 우변 오류·비유한 값은 `Domain`. 비강성 전용 — 강성이면 스텝이 줄다가 `NoConvergence` 가 된다([`super::radau`]).
pub fn adams<F>(y0: &[f64], x1: f64, x2: f64, npoints: usize, d: &F, tol: OdeTol, cancel: Cancel<'_>) -> Result<Mat<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    tol.validate()?;
    let ev = Eval::new(d, y0.len(), cancel);
    let mut state: Option<Adams> = None;
    tabulate(y0, x1, x2, npoints, cancel, |y, xa, xb| {
        let s = match &mut state {
            Some(s) => s,
            None => state.insert(Adams::new(&ev, y, xa, xb, tol)?),
        };
        s.advance(&ev, xb, tol)?;
        Ok(s.y.clone())
    })
}

/// II.4 척도 rms 노름: sc_i = atol + rtol·max(|ya_i|, |yb_i|), ‖e‖ = sqrt(mean((e_i/sc_i)²)).
pub(crate) fn err_norm(e: &[f64], ya: &[f64], yb: &[f64], tol: OdeTol) -> f64 {
    let s: f64 = e
        .iter()
        .zip(ya.iter().zip(yb))
        .map(|(e, (a, b))| (e / (tol.atol + tol.rtol * a.abs().max(b.abs()))).powi(2))
        .sum();
    (s / e.len() as f64).sqrt()
}

/// 시작 스텝(부호 포함). Hairer II.4 '시작 스텝' 어림: h0 = 0.01·‖y0‖/‖f0‖(둘 중 하나가 1e-5 보다 작으면 1e-6),
/// 오일러 한 걸음으로 ‖f'‖ 를 재서 h1 = (0.01/max(‖f0‖,‖f'‖))^{1/(p+1)} (p=1), h = min(100·h0, h1),
/// 구간 길이 `span` 을 넘지 않는다. 상수 0.01·100·1e-5·1e-6 은 책 값 그대로(II.4)지만 책을 못 펴 확인 못 함.
pub(crate) fn start_step<F>(ev: &Eval<'_, F>, y0: &[f64], f0: &[f64], xa: f64, span: f64, tol: OdeTol) -> Result<f64>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    let sc: Vec<f64> = y0.iter().map(|y| tol.atol + tol.rtol * y.abs()).collect();
    let rms = |v: &[f64]| (v.iter().zip(&sc).map(|(v, s)| (v / s).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
    let (d0, d1) = (rms(y0), rms(f0));
    let dir = span.signum();
    let h0 = if d0 < 1e-5 || d1 < 1e-5 { 1e-6 } else { 0.01 * d0 / d1 }.min(span.abs());
    let y1: Vec<f64> = y0.iter().zip(f0).map(|(y, f)| y + dir * h0 * f).collect();
    let f1 = ev.try_call(xa + dir * h0, &y1)?;
    let diff: Vec<f64> = f1.iter().zip(f0).map(|(a, b)| a - b).collect();
    let d2 = rms(&diff) / h0;
    let big = d1.max(d2);
    let h1 = if big <= 1e-15 { (h0 * 1e-3).max(1e-6) } else { (0.01 / big).sqrt() };
    Ok(dir * (100.0 * h0).min(h1).min(span.abs()))
}

struct Adams {
    x: f64,
    y: Vec<f64>,
    /// 역사: 최신이 앞. `xs[0] == x`, `fs[i] = f(xs[i], y_i)`.
    xs: Vec<f64>,
    fs: Vec<Vec<f64>>,
    k: usize,
    /// 다음에 시도할 스텝(부호 포함).
    h: f64,
}

enum Outcome {
    Accept { y: Vec<f64>, k: usize, fac: f64 },
    Reject { fac: f64 },
}

impl Adams {
    fn new<F>(ev: &Eval<'_, F>, y0: &[f64], xa: f64, xb: f64, tol: OdeTol) -> Result<Self>
    where
        F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    {
        let f0 = ev.try_call(xa, y0)?;
        let h = start_step(ev, y0, &f0, xa, xb - xa, tol)?;
        Ok(Adams { x: xa, y: y0.to_vec(), xs: vec![xa], fs: vec![f0], k: 1, h })
    }

    fn advance<F>(&mut self, ev: &Eval<'_, F>, xb: f64, tol: OdeTol) -> Result<()>
    where
        F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    {
        let (mut steps, mut rejects) = (0usize, 0usize);
        while self.x != xb {
            steps += 1;
            if steps > MAX_STEPS {
                return Err(NumError::NoConvergence { iterations: steps, residual: f64::NAN });
            }
            let rem = xb - self.x;
            let clipped = self.h.abs() >= rem.abs();
            let h = if clipped { rem } else { self.h };
            if self.x + h == self.x {
                return Err(NumError::NoConvergence { iterations: steps, residual: f64::NAN });
            }
            match self.try_step(ev, h, tol)? {
                Outcome::Reject { fac } => {
                    rejects += 1;
                    self.h = h * fac;
                    if rejects >= 3 {
                        self.k = 1; // Shampine–Gordon: 거절이 겹치면 1차로 되돌려 다시 시작
                    }
                }
                Outcome::Accept { y, k, fac } => {
                    rejects = 0;
                    let xn = if clipped { xb } else { self.x + h };
                    let f = ev.try_call(xn, &y)?; // PECE 의 마지막 E
                    self.x = xn;
                    self.y = y;
                    self.xs.insert(0, xn);
                    self.fs.insert(0, f);
                    self.xs.truncate(KMAX + 1);
                    self.fs.truncate(KMAX + 1);
                    self.k = k;
                    // 끝점에 맞추려 줄인 스텝은 다음 제안을 줄이는 데만 쓴다.
                    self.h = if clipped { self.h * fac.min(1.0) } else { h * fac };
                }
            }
        }
        Ok(())
    }

    /// 현재 차수 k 로 스텝 h 한 번을 시도한다(상태는 바꾸지 않음).
    fn try_step<F>(&self, ev: &Eval<'_, F>, h: f64, tol: OdeTol) -> Result<Outcome>
    where
        F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    {
        let (n, k) = (self.y.len(), self.k);
        let m = (k + 1).min(self.xs.len()); // 쓰는 과거 점 수(≥ k)
        let xn1 = self.x + h;

        // 과거 나눈차분 d[j] = f[x_n..x_{n-j}] (III.5 의 뉴턴 보간).
        let mut t = self.fs[..m].to_vec();
        let mut d = vec![t[0].clone()];
        for j in 1..m {
            for i in 0..m - j {
                let dx = self.xs[i] - self.xs[i + j];
                let (lo, hi) = t.split_at_mut(i + 1);
                for (a, b) in lo[i].iter_mut().zip(&hi[0]) {
                    *a = (*a - b) / dx;
                }
            }
            d.push(t[0].clone());
        }

        // I_j = ∫₀¹ Π_{i<j}(s-σ_i) ds. σ_i ≤ 0 이므로 단항식 계수가 모두 양수라 상쇄가 없다.
        let mut poly = vec![1.0];
        let mut big_i = vec![1.0];
        for j in 0..m {
            let sigma = (self.xs[j] - self.x) / h;
            let mut next = vec![0.0; poly.len() + 1];
            for (i, p) in poly.iter().enumerate() {
                next[i + 1] += p;
                next[i] -= sigma * p;
            }
            poly = next;
            big_i.push(poly.iter().enumerate().map(|(i, c)| c / (i + 1) as f64).sum());
        }

        // s[j] = Σ_{i<j} d_i h^{i+1} I_i.
        let mut s = vec![vec![0.0; n]];
        let mut hp = h;
        for j in 0..m {
            let next: Vec<f64> = (0..n).map(|c| s[j][c] + d[j][c] * hp * big_i[j]).collect();
            s.push(next);
            hp *= h;
        }
        let y_p: Vec<f64> = (0..n).map(|c| self.y[c] + s[k][c]).collect();
        if y_p.iter().any(|v| !v.is_finite()) {
            return Ok(Outcome::Reject { fac: 0.25 });
        }
        let f_p = ev.try_call(xn1, &y_p)?;

        // 새 점을 낀 나눈차분 e[q] = f[x_{n+1}, x_n..x_{n-q+1}].
        let mut e = vec![f_p];
        for q in 1..=m {
            let dx = xn1 - self.xs[q - 1];
            let v: Vec<f64> = (0..n).map(|c| (e[q - 1][c] - d[q - 1][c]) / dx).collect();
            e.push(v);
        }
        // am[j-1] = AM_j (j = 1..=m+1).
        let mut am = Vec::with_capacity(m + 1);
        let mut hq = 1.0;
        for j in 1..=m + 1 {
            hq *= h;
            am.push((0..n).map(|c| self.y[c] + s[j - 1][c] + e[j - 1][c] * hq * big_i[j - 1]).collect::<Vec<f64>>());
        }
        let y_c = am[k - 1].clone();
        // est[j] = ‖AM_{j+1} - AM_j‖ (j = 1..=m), 척도는 모두 (y_n, y_c) 로 같게.
        let est: Vec<f64> = std::iter::once(0.0)
            .chain((1..=m).map(|j| {
                let diff: Vec<f64> = am[j].iter().zip(&am[j - 1]).map(|(a, b)| a - b).collect();
                err_norm(&diff, &self.y, &y_c, tol)
            }))
            .collect();
        let ek = est[k];
        if !ek.is_finite() || y_c.iter().any(|v| !v.is_finite()) {
            return Ok(Outcome::Reject { fac: 0.25 });
        }
        if ek > 1.0 {
            return Ok(Outcome::Reject { fac: (0.9 * ek.powf(-1.0 / (k as f64 + 1.0))).clamp(0.1, 0.9) });
        }
        // 차수: 한 단계 낮춘 추정이 더 작거나 같으면 낮추고, 높인 추정이 더 작으면 높인다(III.7).
        let (knew, enew) = if k > 1 && est[k - 1] <= ek {
            (k - 1, est[k - 1])
        } else if k < KMAX && k < m && est[k + 1] < ek {
            (k + 1, est[k + 1])
        } else {
            (k, ek)
        };
        // 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html (조회 2026-11-09).
        // 안전계수 0.9, 스텝 변화 [0.5, 2] — 둘 다 `[사용자 2026-11-09]`(DEABM 이 스텝을 2배 이하로 키우는 관례). 두 규칙은 Mathcad 도움말에 없음.
        let fac = (0.9 * enew.max(1e-10).powf(-1.0 / (knew as f64 + 1.0))).clamp(0.5, 2.0);
        Ok(Outcome::Accept { y: y_c, k: knew, fac })
    }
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
        let t = adams(&[1.0], 0.0, 1.0, 4, &|_x: f64, y: &[f64]| Ok(vec![y[0]]), tight(), Cancel::NONE).unwrap();
        assert_eq!((t.nrows(), t.ncols()), (5, 2));
        for i in 0..=4 {
            assert!((t[(i, 1)] - t[(i, 0)].exp()).abs() < 1e-8, "row {i}");
        }
        assert_eq!(t[(4, 0)], 1.0);
        // y''=-y, y(0)=1, y'(0)=0 → cos, 두 주기.
        let d = |_x: f64, y: &[f64]| Ok(vec![y[1], -y[0]]);
        let t = adams(&[1.0, 0.0], 0.0, 4.0 * PI, 16, &d, tight(), Cancel::NONE).unwrap();
        for i in 0..=16 {
            let x = t[(i, 0)];
            assert!((t[(i, 1)] - x.cos()).abs() < 1e-7, "row {i}");
            assert!((t[(i, 2)] + x.sin()).abs() < 1e-7, "row {i}");
        }
        assert_eq!(t[(16, 0)], 4.0 * PI);
    }

    #[test]
    fn polynomial_solution_is_reproduced_by_high_order() {
        // y'=3x², y(0)=1 → y=x³+1. 3차 이상 AB/AM 은 이 해를 반올림 오차까지 맞춘다.
        let d = |x: f64, _y: &[f64]| Ok(vec![3.0 * x * x]);
        let t = adams(&[1.0], 0.0, 2.0, 2, &d, tight(), Cancel::NONE).unwrap();
        assert!((t[(2, 1)] - 9.0).abs() < 1e-10);
    }

    #[test]
    fn backward_and_negative_x() {
        let e1 = (-1.0f64).exp();
        let t = adams(&[e1], -1.0, 0.0, 4, &|_x: f64, y: &[f64]| Ok(vec![y[0]]), tight(), Cancel::NONE).unwrap();
        assert!((t[(4, 1)] - 1.0).abs() < 1e-8);
        let t = adams(&[std::f64::consts::E], 1.0, 0.0, 3, &|_x: f64, y: &[f64]| Ok(vec![y[0]]), tight(), Cancel::NONE).unwrap();
        assert!((t[(3, 1)] - 1.0).abs() < 1e-8);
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
        let t = adams(&y0, 0.0, period, 1, &d, OdeTol { rtol: 1e-12, atol: 1e-13 }, Cancel::NONE).unwrap();
        for c in 0..4 {
            assert!((t[(1, c + 1)] - y0[c]).abs() < 1e-5, "성분 {c}: {}", t[(1, c + 1)]);
        }
    }

    #[test]
    fn adaptive_order_keeps_rhs_calls_low_on_smooth_problem() {
        // 부드러운 진동 10 주기를 rtol 1e-8 로: 가변 차수면 수천 번 안쪽(RK4 고정 스텝은 수만 번).
        let calls = AtomicUsize::new(0);
        let d = |_x: f64, y: &[f64]| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(vec![y[1], -y[0]])
        };
        let t = adams(&[1.0, 0.0], 0.0, 20.0 * PI, 1, &d, OdeTol { rtol: 1e-8, atol: 1e-10 }, Cancel::NONE).unwrap();
        assert!((t[(1, 1)] - 1.0).abs() < 1e-5);
        assert!(calls.load(Ordering::Relaxed) < 3000, "{}", calls.load(Ordering::Relaxed));
    }

    #[test]
    fn bad_arguments_are_domain_errors() {
        let c = Cancel::NONE;
        let tol = OdeTol::default();
        let e = |_x: f64, y: &[f64]| Ok(vec![y[0]]);
        let dom = |r: Result<Mat<f64>>| matches!(r, Err(NumError::Domain(_)));
        assert!(dom(adams(&[], 0.0, 1.0, 5, &e, tol, c)));
        assert!(dom(adams(&[1.0], 0.0, 1.0, 0, &e, tol, c)));
        assert!(dom(adams(&[1.0], 1.0, 1.0, 5, &e, tol, c)));
        assert!(dom(adams(&[f64::NAN], 0.0, 1.0, 5, &e, tol, c)));
        assert!(dom(adams(&[1.0], 0.0, 1.0, 5, &e, OdeTol { rtol: 0.0, atol: 1e-9 }, c)));
        let bad_len = |_x: f64, _y: &[f64]| Ok(vec![0.0, 0.0]);
        assert!(dom(adams(&[1.0], 0.0, 1.0, 5, &bad_len, tol, c)));
        let fails = |_x: f64, _y: &[f64]| Err(NumError::Domain("정의역 밖".into()));
        assert_eq!(adams(&[1.0], 0.0, 1.0, 5, &fails, tol, c).unwrap_err(), NumError::Domain("정의역 밖".into()));
    }

    #[test]
    fn blowup_and_step_limit_are_errors_not_values() {
        // y'=y², y(0)=1 은 x=1 에서 발산.
        let blow = |_x: f64, y: &[f64]| Ok(vec![y[0] * y[0]]);
        assert!(adams(&[1.0], 0.0, 2.0, 4, &blow, OdeTol::default(), Cancel::NONE).is_err());
        // 스텝 수 상한: 아주 긴 구간을 한 구간으로.
        let osc = |_x: f64, y: &[f64]| Ok(vec![y[1], -y[0]]);
        let r = adams(&[1.0, 0.0], 0.0, 1.0e8, 1, &osc, tight(), Cancel::NONE);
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
        let r = adams(&[1.0], 0.0, 1.0, 100_000, &d, OdeTol::default(), Cancel::new(&flag));
        assert_eq!(r.unwrap_err(), NumError::Cancelled);
        assert!(calls.load(Ordering::Relaxed) < 1000);
    }
}
