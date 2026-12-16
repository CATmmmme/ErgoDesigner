//! 곡선 맞춤 (W2-8): `linfit`(faer 최소제곱)·`polyfit`·`line`·`genfit`(levenberg-marquardt)·`loess`.
//! 함수 이름과 인수 순서는 features.md 7절 Mathcad 곡선 맞춤 행(line·polyfit·linfit·genfit·loess)을 따른다.

use crate::{Cancel, NumError, Result};
use faer::prelude::*;
use faer::{Col, Mat};
use levenberg_marquardt::{LeastSquaresProblem, LevenbergMarquardt};
use nalgebra::{DVector, Dyn, storage::Owned};
use std::cell::Cell;

/// 열 크기를 1 로 맞춘 뒤 QR 최소제곱. R 대각이 `RANK_TOL` 이하면 열이 종속이라 [`NumError::Singular`].
/// 행 수 >= 열 수 여야 한다. 모양 검사는 부르는 쪽 몫.
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/linear_combination_of_functions.html (조회 2026-11-09).
/// RANK_TOL: [사용자 2026-11-09] 1e-10 (열을 단위 길이로 맞춘 R 대각의 하한, 정확히 종속이면 ~1e-16). 구체적 임계값은 Mathcad 도움말에 없음.
const RANK_TOL: f64 = 1e-10;

fn lstsq(a: &Mat<f64>, b: &[f64]) -> Result<Vec<f64>> {
    let (m, n) = (a.nrows(), a.ncols());
    let scale: Vec<f64> = (0..n)
        .map(|j| (0..m).map(|i| a[(i, j)].powi(2)).sum::<f64>().sqrt())
        .collect();
    if scale.iter().any(|&s| s == 0.0 || !s.is_finite()) {
        return Err(NumError::Singular(
            "영 열 또는 유한하지 않은 값이 있어 최소제곱을 풀 수 없다".into(),
        ));
    }
    let an = Mat::from_fn(m, n, |i, j| a[(i, j)] / scale[j]);
    let qr = an.qr();
    let r = qr.R();
    if (0..n).any(|j| r[(j, j)].abs() <= RANK_TOL) {
        return Err(NumError::Singular(
            "기저 함수들이 서로 종속이다(계수 행렬의 랭크 부족)".into(),
        ));
    }
    let rhs = Col::from_fn(m, |i| b[i]);
    let sol = qr.solve_lstsq(&rhs);
    let c: Vec<f64> = (0..n).map(|j| sol[j] / scale[j]).collect();
    if c.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Singular("최소제곱 해가 유한하지 않다".into()));
    }
    Ok(c)
}

fn check_xy(x: &[f64], y: &[f64], min_points: usize) -> Result<()> {
    if x.len() != y.len() {
        return Err(NumError::Domain(format!(
            "x 와 y 의 길이가 다르다: {} ≠ {}",
            x.len(),
            y.len()
        )));
    }
    if x.len() < min_points {
        return Err(NumError::Domain(format!(
            "점이 {min_points}개 이상 필요하다: {}개",
            x.len()
        )));
    }
    if x.iter().chain(y).any(|v| !v.is_finite()) {
        return Err(NumError::Domain("x, y 에 유한하지 않은 값이 있다".into()));
    }
    Ok(())
}

/// `linfit(vx, vy, F)`: `y ≈ Σ c_k F_k(x)` 의 계수 c (최소제곱). 점 수 >= 기저 수.
pub fn linfit(x: &[f64], y: &[f64], basis: &[&dyn Fn(f64) -> f64]) -> Result<Vec<f64>> {
    check_xy(x, y, 1)?;
    if basis.is_empty() || x.len() < basis.len() {
        return Err(NumError::Domain(format!(
            "기저 {}개에 점 {}개로는 맞출 수 없다",
            basis.len(),
            x.len()
        )));
    }
    let a = Mat::from_fn(x.len(), basis.len(), |i, j| basis[j](x[i]));
    lstsq(&a, y)
}

/// `polyfit(vx, vy, n)`: n 차 다항식 계수 `[c0, c1, …, cn]` (낮은 차수부터).
pub fn polyfit(x: &[f64], y: &[f64], degree: usize) -> Result<Vec<f64>> {
    check_xy(x, y, 1)?;
    if x.len() <= degree {
        return Err(NumError::Domain(format!(
            "{degree}차에는 점이 {}개 이상 필요하다: {}개",
            degree + 1,
            x.len()
        )));
    }
    lstsq(
        &Mat::from_fn(x.len(), degree + 1, |i, j| x[i].powi(j as i32)),
        y,
    )
}

/// `line(vx, vy)`: 최소제곱 직선 `(절편, 기울기)`.
pub fn line(x: &[f64], y: &[f64]) -> Result<(f64, f64)> {
    let c = polyfit(x, y, 1)?;
    Ok((c[0], c[1]))
}

/// `genfit` 설정. `tol` 은 ftol·xtol·gtol 에 모두 쓰이고, `patience` 는 평가 횟수 상한의 배수
/// (최대 평가 `patience × (매개변수 수 + 1)`, levenberg-marquardt 0.15 `with_patience`).
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/nonlinear_regression.html (조회 2026-11-09).
/// 기본값 tol=1.49012e-8 (MINPACK `lmder` 기본 √ε), patience=100 은 둘 다 [사용자 2026-11-09]. 두 기본값은 Mathcad 도움말에 없음.
#[derive(Debug, Clone, Copy)]
pub struct GenFitOptions {
    pub tol: f64,
    pub patience: usize,
}

impl Default for GenFitOptions {
    fn default() -> Self {
        Self {
            tol: 1.49012e-8,
            patience: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenFitResult {
    pub params: Vec<f64>,
    /// 잔차 2-노름 ‖f(x,p) − y‖₂.
    pub residual_norm: f64,
    pub evaluations: usize,
}

struct Problem<'a, F> {
    x: &'a [f64],
    y: &'a [f64],
    model: F,
    p: DVector<f64>,
    cancel: Cancel<'a>,
    cancelled: Cell<bool>,
}

impl<F: Fn(f64, &[f64]) -> f64> Problem<'_, F> {
    fn residual_at(&self, p: &[f64]) -> DVector<f64> {
        DVector::from_fn(self.x.len(), |i, _| (self.model)(self.x[i], p) - self.y[i])
    }

    /// 취소가 서 있으면 표시하고 true.
    fn stop(&self) -> bool {
        if self.cancel.check().is_err() {
            self.cancelled.set(true);
        }
        self.cancelled.get()
    }
}

impl<F: Fn(f64, &[f64]) -> f64> LeastSquaresProblem<f64, Dyn, Dyn> for Problem<'_, F> {
    type ParameterStorage = Owned<f64, Dyn>;
    type ResidualStorage = Owned<f64, Dyn>;
    type JacobianStorage = Owned<f64, Dyn, Dyn>;

    fn set_params(&mut self, x: &DVector<f64>) {
        self.p.copy_from(x);
    }

    fn params(&self) -> DVector<f64> {
        self.p.clone()
    }

    fn residuals(&self) -> Option<DVector<f64>> {
        if self.stop() {
            return None;
        }
        Some(self.residual_at(self.p.as_slice()))
    }

    /// 중심 차분 J_ij = (r_i(p + h e_j) − r_i(p − h e_j)) / 2h, h = ∛ε·max(|p_j|, 1)
    /// (Numerical Recipes 5.7 식 5.7.8 의 h ≈ ε^{1/3}·x 권고).
    fn jacobian(&self) -> Option<nalgebra::DMatrix<f64>> {
        if self.stop() {
            return None;
        }
        let (m, n) = (self.x.len(), self.p.len());
        let mut j = nalgebra::DMatrix::zeros(m, n);
        let mut q = self.p.clone();
        for c in 0..n {
            let h = f64::EPSILON.cbrt() * self.p[c].abs().max(1.0);
            q[c] = self.p[c] + h;
            let hi = self.residual_at(q.as_slice());
            q[c] = self.p[c] - h;
            let lo = self.residual_at(q.as_slice());
            q[c] = self.p[c];
            j.set_column(c, &((hi - lo) / (2.0 * h)));
        }
        Some(j)
    }
}

/// `genfit(vx, vy, vg, F)`: 모델 `model(x, p)` 의 매개변수 p 를 시작값 `p0` 에서 Levenberg–Marquardt 로 맞춘다.
/// 자코비안은 중심 차분. 점 수 >= 매개변수 수. 수렴 못 하면 [`NumError::NoConvergence`](값으로 돌려주지 않음, 설계 3.5),
/// 모델이 유한하지 않은 값을 내면 [`NumError::Domain`], 취소가 서면 [`NumError::Cancelled`].
pub fn genfit<F: Fn(f64, &[f64]) -> f64>(
    x: &[f64],
    y: &[f64],
    model: F,
    p0: &[f64],
    opt: &GenFitOptions,
    cancel: Cancel<'_>,
) -> Result<GenFitResult> {
    check_xy(x, y, 1)?;
    if p0.is_empty() || x.len() < p0.len() || p0.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain(format!(
            "매개변수 {}개에 점 {}개로는 맞출 수 없다",
            p0.len(),
            x.len()
        )));
    }
    if opt.tol.is_nan() || opt.tol <= 0.0 || opt.patience == 0 {
        return Err(NumError::Domain(
            "tol 은 양수, patience 는 1 이상이어야 한다".into(),
        ));
    }
    cancel.check()?;
    let problem = Problem {
        x,
        y,
        model,
        p: DVector::from_column_slice(p0),
        cancel,
        cancelled: Cell::new(false),
    };
    let lm = LevenbergMarquardt::new()
        .with_tol(opt.tol)
        .with_patience(opt.patience);
    let (problem, report) = lm.minimize(problem);
    if problem.cancelled.get() {
        return Err(NumError::Cancelled);
    }
    let residual_norm = (2.0 * report.objective_function).sqrt();
    use levenberg_marquardt::TerminationReason as T;
    match report.termination {
        t if t.was_successful() => Ok(GenFitResult {
            params: problem.p.as_slice().to_vec(),
            residual_norm,
            evaluations: report.number_of_evaluations,
        }),
        T::Numerical(m) => Err(NumError::Domain(format!("모델 값이 유한하지 않다: {m}"))),
        T::LostPatience | T::NoImprovementPossible(_) => Err(NumError::NoConvergence {
            iterations: report.number_of_evaluations,
            residual: residual_norm,
        }),
        t => Err(NumError::Domain(format!("맞춤을 시작할 수 없다: {t:?}"))),
    }
}

/// 국소 가중 회귀 `loess` 의 t 에서의 값. Cleveland, "Robust Locally Weighted Regression and Smoothing
/// Scatterplots", JASA 74 (1979) 829–836: 가까운 q = ⌊n·span + 1e-5⌋ 점(R `loess` 와 같은 반올림)에
/// 삼각세제곱 가중 w = (1 − (d/h)³)³ (h = q 번째로 가까운 거리, d >= h 면 0) 을 주고 `degree`(0~2) 차 다항식을
/// 가중 최소제곱으로 맞춘 값. 강건 반복(biweight)은 하지 않는다.
/// span 은 (0, 1], q 는 degree+1 이상 n 이하로 맞춘다. 가중치가 양수인 점이 degree+1 개 미만이면 Singular.
pub fn loess_at(x: &[f64], y: &[f64], span: f64, degree: usize, t: f64) -> Result<f64> {
    check_xy(x, y, 1)?;
    if !(span > 0.0 && span <= 1.0) || degree > 2 || !t.is_finite() {
        return Err(NumError::Domain(
            "span 은 (0,1], degree 는 0..=2, t 는 유한해야 한다".into(),
        ));
    }
    let n = x.len();
    if n < degree + 1 {
        return Err(NumError::Domain(format!(
            "{degree}차 loess 에는 점이 {}개 이상 필요하다",
            degree + 1
        )));
    }
    let q = ((n as f64 * span + 1e-5).floor() as usize).clamp(degree + 1, n);
    let mut dist: Vec<f64> = x.iter().map(|v| (v - t).abs()).collect();
    dist.sort_by(f64::total_cmp);
    let h = dist[q - 1];
    let idx: Vec<usize> = (0..n).filter(|&i| (x[i] - t).abs() < h).collect();
    if idx.len() < degree + 1 {
        return Err(NumError::Singular(
            "가중치가 양수인 이웃점이 부족하다(이웃점이 같은 x 에 몰림)".into(),
        ));
    }
    let sw: Vec<f64> = idx
        .iter()
        .map(|&i| (1.0 - ((x[i] - t).abs() / h).powi(3)).powi(3).sqrt())
        .collect();
    // (x − t)^j 기저면 t 에서의 값이 상수항 계수.
    let a = Mat::from_fn(idx.len(), degree + 1, |r, j| {
        sw[r] * (x[idx[r]] - t).powi(j as i32)
    });
    let b: Vec<f64> = idx.iter().zip(&sw).map(|(&i, s)| s * y[i]).collect();
    Ok(lstsq(&a, &b)?[0])
}

/// 데이터 x 각각에서 loess 로 매끄럽게 한 값. 점마다 O(n log n) 이라 `cancel` 을 점마다 본다.
pub fn loess(
    x: &[f64],
    y: &[f64],
    span: f64,
    degree: usize,
    cancel: Cancel<'_>,
) -> Result<Vec<f64>> {
    x.iter()
        .map(|&t| {
            cancel.check()?;
            loess_at(x, y, span, degree, t)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} ≠ {b}");
    }

    #[test]
    fn line_and_polyfit_exact_data() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let (b0, b1) = line(&x, &[1.0, 3.0, 5.0, 7.0]).unwrap();
        close(b0, 1.0, 1e-12);
        close(b1, 2.0, 1e-12);
        let c = polyfit(&x, &[1.0, 2.0, 5.0, 10.0], 2).unwrap(); // 1 + x²
        for (got, want) in c.iter().zip([1.0, 0.0, 1.0]) {
            close(*got, want, 1e-11);
        }
    }

    #[test]
    fn line_least_squares_hand_value() {
        // (0,0),(1,0),(2,3): x̄=1, ȳ=1, Sxy=3, Sxx=2 → 기울기 1.5, 절편 −0.5 (손 계산).
        let (b0, b1) = line(&[0.0, 1.0, 2.0], &[0.0, 0.0, 3.0]).unwrap();
        close(b0, -0.5, 1e-12);
        close(b1, 1.5, 1e-12);
    }

    #[test]
    fn linfit_basis_combination() {
        // y = 2 sin x + 3 cos x 가 정확한 자료.
        let x: Vec<f64> = (0..6).map(|i| 0.4 * i as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| 2.0 * v.sin() + 3.0 * v.cos()).collect();
        let c = linfit(&x, &y, &[&f64::sin, &f64::cos]).unwrap();
        close(c[0], 2.0, 1e-11);
        close(c[1], 3.0, 1e-11);
    }

    #[test]
    fn fit_bad_input() {
        assert!(matches!(polyfit(&[], &[], 1), Err(NumError::Domain(_))));
        assert!(matches!(
            polyfit(&[1.0, 2.0], &[1.0, 2.0], 2),
            Err(NumError::Domain(_))
        ));
        assert!(matches!(
            line(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]),
            Err(NumError::Singular(_))
        ));
        assert!(matches!(
            linfit(&[1.0, 2.0], &[1.0], &[&f64::sin]),
            Err(NumError::Domain(_))
        ));
        // 같은 기저 두 번 → 종속
        assert!(matches!(
            linfit(&[0.0, 1.0, 2.0], &[0.0, 1.0, 2.0], &[&|x| x, &|x| 2.0 * x]),
            Err(NumError::Singular(_))
        ));
    }

    #[test]
    fn genfit_exponential() {
        let x: Vec<f64> = (0..8).map(|i| 0.25 * i as f64).collect();
        let y: Vec<f64> = x.iter().map(|v| 2.0 * (0.7 * v).exp()).collect();
        let opt = GenFitOptions {
            tol: 1e-12,
            ..Default::default()
        };
        let r = genfit(
            &x,
            &y,
            |x, p| p[0] * (p[1] * x).exp(),
            &[1.0, 1.0],
            &opt,
            Cancel::NONE,
        )
        .unwrap();
        close(r.params[0], 2.0, 1e-7);
        close(r.params[1], 0.7, 1e-7);
        assert!(r.residual_norm < 1e-7);
    }

    #[test]
    fn genfit_errors() {
        let (x, y) = ([0.0, 1.0, 2.0, 3.0], [1.0, 2.7, 7.4, 20.1]);
        let m = |x: f64, p: &[f64]| p[0] * (p[1] * x).exp();
        // 평가 횟수를 3 으로 묶으면 멀리서 시작한 맞춤은 끝나지 못한다.
        let tight = GenFitOptions {
            tol: 1e-14,
            patience: 1,
        };
        assert!(matches!(
            genfit(&x, &y, m, &[50.0, -3.0], &tight, Cancel::NONE),
            Err(NumError::NoConvergence { .. })
        ));
        // 모델이 NaN
        assert!(
            genfit(
                &x,
                &y,
                |_, _| f64::NAN,
                &[1.0],
                &GenFitOptions::default(),
                Cancel::NONE
            )
            .is_err()
        );
        // 매개변수가 점보다 많음, 빈 입력
        assert!(matches!(
            genfit(
                &x[..1],
                &y[..1],
                m,
                &[1.0, 1.0],
                &GenFitOptions::default(),
                Cancel::NONE
            ),
            Err(NumError::Domain(_))
        ));
        assert!(matches!(
            genfit(&[], &[], m, &[1.0], &GenFitOptions::default(), Cancel::NONE),
            Err(NumError::Domain(_))
        ));
    }

    #[test]
    fn genfit_cancelled() {
        let flag = AtomicBool::new(true);
        let x: Vec<f64> = (0..8).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|v| 3.0 * v).collect();
        let r = genfit(
            &x,
            &y,
            |x, p| p[0] * x,
            &[1.0],
            &GenFitOptions::default(),
            Cancel::new(&flag),
        );
        assert_eq!(r, Err(NumError::Cancelled));
    }

    #[test]
    fn loess_hand_weighted_mean() {
        // x=[0,1,2,3], span 0.75 → q=3, t=0: 거리 0,1,2 → h=2, 가중 1, (1−1/8)³, 0 (손 계산).
        // 0차(가중 평균) = (1·0 + 0.875³·1) / (1 + 0.875³)
        let w1 = 0.875_f64.powi(3);
        let v = loess_at(&[0.0, 1.0, 2.0, 3.0], &[0.0, 1.0, 2.0, 10.0], 0.75, 0, 0.0).unwrap();
        close(v, w1 / (1.0 + w1), 1e-13);
    }

    #[test]
    fn loess_reproduces_line_and_validates() {
        let x: Vec<f64> = (0..10).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|v| 2.0 * v + 1.0).collect();
        close(loess_at(&x, &y, 0.5, 2, 4.3).unwrap(), 9.6, 1e-10);
        let all = loess(&x, &y, 0.6, 1, Cancel::NONE).unwrap();
        close(all[7], 15.0, 1e-10);
        assert!(loess_at(&x, &y, 0.0, 1, 1.0).is_err());
        assert!(loess_at(&x, &y, 0.5, 3, 1.0).is_err());
        assert!(loess_at(&[], &[], 0.5, 1, 1.0).is_err());
        // 이웃점이 모두 같은 x → 특이
        assert!(matches!(
            loess_at(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0], 1.0, 1, 1.0),
            Err(NumError::Singular(_))
        ));
    }

    #[test]
    fn loess_cancelled() {
        let flag = AtomicBool::new(true);
        let x = [0.0, 1.0, 2.0, 3.0];
        assert_eq!(
            loess(&x, &x, 1.0, 1, Cancel::new(&flag)),
            Err(NumError::Cancelled)
        );
    }
}
