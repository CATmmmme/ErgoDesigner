//! 보간 (W2-8): 선형·자연 3차 스플라인·B-스플라인·Thiele 연분수·유리(Floater–Hormann).
//!
//! 공통 약속: x 는 (Thiele 만 빼고) 엄격히 증가해야 하고 점 수가 맞아야 한다. 어기면 [`NumError::Domain`].
//! 범위 밖 값: 선형·자연 3차는 끝 구간의 직선으로 연장(Mathcad `linterp` 도움말의 외삽 설명과 같은 쪽),
//! B-스플라인은 정의역 밖이면 오류, Thiele·유리는 식 그대로 계산한다.
//! 함수 이름은 features.md 7절 Mathcad 보간 행(linterp·cspline·bspline·Thiele)을 따른다.

use crate::{NumError, Result};
use faer::prelude::*;
use faer::{Col, Mat};

fn check_xy(x: &[f64], y: &[f64], min: usize) -> Result<()> {
    if x.len() != y.len() {
        return Err(NumError::Domain(format!(
            "x 와 y 의 길이가 다르다: {} ≠ {}",
            x.len(),
            y.len()
        )));
    }
    if x.len() < min {
        return Err(NumError::Domain(format!(
            "점이 {min}개 이상 필요하다: {}개",
            x.len()
        )));
    }
    if x.iter().chain(y).any(|v| !v.is_finite()) {
        return Err(NumError::Domain("x, y 에 유한하지 않은 값이 있다".into()));
    }
    Ok(())
}

fn check_increasing(x: &[f64]) -> Result<()> {
    if x.windows(2).any(|w| w[1] <= w[0]) {
        return Err(NumError::Domain("x 가 엄격히 증가하지 않는다".into()));
    }
    Ok(())
}

/// t 를 품은 구간 번호 i (x[i] <= t < x[i+1], 범위 밖이면 양끝 구간). x 는 점 2개 이상, 증가.
fn segment(x: &[f64], t: f64) -> usize {
    x.partition_point(|&v| v <= t).clamp(1, x.len() - 1) - 1
}

/// 구간별 선형 보간 `linterp`. 범위 밖은 끝 구간 직선 연장.
pub fn linterp(x: &[f64], y: &[f64], t: f64) -> Result<f64> {
    check_xy(x, y, 2)?;
    check_increasing(x)?;
    let i = segment(x, t);
    Ok(y[i] + (y[i + 1] - y[i]) * (t - x[i]) / (x[i + 1] - x[i]))
}

/// 자연 3차 스플라인(양끝 2계 도함수 0, Mathcad `lspline` 이 아니라 교과서 natural). 2계 도함수 M 의
/// 삼중대각 연립은 Burden & Faires, Numerical Analysis 알고리즘 3.4 / Numerical Recipes 3.3(식 3.3.7).
#[derive(Debug, Clone)]
pub struct CubicSpline {
    x: Vec<f64>,
    y: Vec<f64>,
    m: Vec<f64>,
}

impl CubicSpline {
    /// 점 2개 이상. 2개면 직선.
    pub fn natural(x: &[f64], y: &[f64]) -> Result<Self> {
        check_xy(x, y, 2)?;
        check_increasing(x)?;
        let n = x.len();
        let mut m = vec![0.0; n];
        if n > 2 {
            // h[i-1] M[i-1] + 2(h[i-1]+h[i]) M[i] + h[i] M[i+1] = 6((y[i+1]-y[i])/h[i] - (y[i]-y[i-1])/h[i-1])
            // Thomas 알고리즘(대각 우세라 피벗 없이 안정).
            let h: Vec<f64> = x.windows(2).map(|w| w[1] - w[0]).collect();
            let k = n - 2;
            let mut diag = vec![0.0; k];
            let mut rhs = vec![0.0; k];
            for i in 1..=k {
                diag[i - 1] = 2.0 * (h[i - 1] + h[i]);
                rhs[i - 1] = 6.0 * ((y[i + 1] - y[i]) / h[i] - (y[i] - y[i - 1]) / h[i - 1]);
            }
            for i in 1..k {
                let w = h[i] / diag[i - 1]; // 아래 대각 = 위 대각 = h[i] (대칭)
                diag[i] -= w * h[i];
                rhs[i] -= w * rhs[i - 1];
            }
            m[k] = rhs[k - 1] / diag[k - 1];
            for i in (1..k).rev() {
                m[i] = (rhs[i - 1] - h[i] * m[i + 1]) / diag[i - 1];
            }
        }
        Ok(Self {
            x: x.to_vec(),
            y: y.to_vec(),
            m,
        })
    }

    /// 값. 범위 밖은 끝 접선으로 연장(자연 스플라인의 2계 도함수 0 과 이어짐).
    pub fn eval(&self, t: f64) -> f64 {
        let (lo, hi) = (self.x[0], self.x[self.x.len() - 1]);
        if t < lo || t > hi {
            let e = t.clamp(lo, hi);
            return self.eval(e) + self.deriv(e) * (t - e);
        }
        let i = segment(&self.x, t);
        let h = self.x[i + 1] - self.x[i];
        let (a, b) = (self.x[i + 1] - t, t - self.x[i]);
        self.m[i] * a.powi(3) / (6.0 * h)
            + self.m[i + 1] * b.powi(3) / (6.0 * h)
            + (self.y[i] / h - self.m[i] * h / 6.0) * a
            + (self.y[i + 1] / h - self.m[i + 1] * h / 6.0) * b
    }

    /// 1계 도함수. 범위 밖은 끝 기울기.
    pub fn deriv(&self, t: f64) -> f64 {
        let t = t.clamp(self.x[0], self.x[self.x.len() - 1]);
        let i = segment(&self.x, t);
        let h = self.x[i + 1] - self.x[i];
        let (a, b) = (self.x[i + 1] - t, t - self.x[i]);
        -self.m[i] * a * a / (2.0 * h) + self.m[i + 1] * b * b / (2.0 * h)
            - (self.y[i] / h - self.m[i] * h / 6.0)
            + (self.y[i + 1] / h - self.m[i + 1] * h / 6.0)
    }
}

/// B-스플라인 `s(t) = Σ P_i N_{i,p}(t)`. 마디 `knots` 는 비감소, 개수 = 제어점 수 + 차수 + 1.
/// 기저는 Piegl & Tiller, The NURBS Book, 알고리즘 A2.1·A2.2.
#[derive(Debug, Clone)]
pub struct BSpline {
    degree: usize,
    knots: Vec<f64>,
    ctrl: Vec<f64>,
}

impl BSpline {
    pub fn new(degree: usize, knots: Vec<f64>, ctrl: Vec<f64>) -> Result<Self> {
        if degree == 0 || ctrl.len() <= degree {
            return Err(NumError::Domain(
                "차수는 1 이상, 제어점은 차수+1 개 이상이어야 한다".into(),
            ));
        }
        if knots.len() != ctrl.len() + degree + 1 {
            return Err(NumError::Domain(format!(
                "마디 수는 제어점 수+차수+1 = {} 이어야 한다: {}",
                ctrl.len() + degree + 1,
                knots.len()
            )));
        }
        if knots.windows(2).any(|w| w[1] < w[0]) || knots.iter().any(|v| !v.is_finite()) {
            return Err(NumError::Domain("마디가 비감소가 아니다".into()));
        }
        if knots[degree] >= knots[ctrl.len()] {
            return Err(NumError::Domain("정의역 길이가 0 이다".into()));
        }
        Ok(Self {
            degree,
            knots,
            ctrl,
        })
    }

    /// 정의역 `[knots[p], knots[n]]` (n = 제어점 수).
    pub fn domain(&self) -> (f64, f64) {
        (self.knots[self.degree], self.knots[self.ctrl.len()])
    }

    /// 0 이 아닌 p+1 개 기저값과 그 첫 번호(A2.1 span + A2.2). 정의역 밖이면 오류.
    fn basis(&self, t: f64) -> Result<(usize, Vec<f64>)> {
        let (p, u) = (self.degree, &self.knots);
        let (lo, hi) = self.domain();
        if !(lo..=hi).contains(&t) {
            return Err(NumError::Domain(format!(
                "t={t} 가 정의역 [{lo}, {hi}] 밖이다"
            )));
        }
        let n = self.ctrl.len();
        let span = if t >= hi {
            // 오른쪽 끝은 마지막 비어 있지 않은 구간.
            (p..n).rev().find(|&i| u[i] < u[i + 1]).unwrap_or(p)
        } else {
            u.partition_point(|&v| v <= t) - 1
        };
        let mut b = vec![0.0; p + 1];
        let (mut left, mut right) = (vec![0.0; p + 1], vec![0.0; p + 1]);
        b[0] = 1.0;
        for j in 1..=p {
            left[j] = t - u[span + 1 - j];
            right[j] = u[span + j] - t;
            let mut saved = 0.0;
            for r in 0..j {
                let tmp = b[r] / (right[r + 1] + left[j - r]);
                b[r] = saved + right[r + 1] * tmp;
                saved = left[j - r] * tmp;
            }
            b[j] = saved;
        }
        Ok((span - p, b))
    }

    pub fn eval(&self, t: f64) -> Result<f64> {
        let (first, b) = self.basis(t)?;
        Ok(b.iter().zip(&self.ctrl[first..]).map(|(n, p)| n * p).sum())
    }

    /// (x, y) 를 지나는 B-스플라인 보간. x 가 매개변수(스칼라 함수 y(x)), 양끝 고정 마디는
    /// 마디 평균법(Piegl & Tiller 식 9.8)이고 제어점은 배치 연립(식 9.9)을 faer LU 로 푼다.
    /// 점은 차수+1 개 이상.
    pub fn interpolate(x: &[f64], y: &[f64], degree: usize) -> Result<Self> {
        if degree == 0 {
            return Err(NumError::Domain("차수는 1 이상이어야 한다".into()));
        }
        check_xy(x, y, degree + 1)?;
        check_increasing(x)?;
        let (n, p) = (x.len(), degree);
        let mut knots = vec![x[0]; p + 1];
        for j in 1..n - p {
            knots.push(x[j..j + p].iter().sum::<f64>() / p as f64);
        }
        knots.extend(std::iter::repeat_n(x[n - 1], p + 1));
        let proto = Self {
            degree,
            knots,
            ctrl: vec![0.0; n],
        };
        let mut a = Mat::<f64>::zeros(n, n);
        for (k, &t) in x.iter().enumerate() {
            let (first, b) = proto.basis(t)?;
            for (j, v) in b.iter().enumerate() {
                a[(k, first + j)] = *v;
            }
        }
        let rhs = Col::from_fn(n, |i| y[i]);
        let sol = a.partial_piv_lu().solve(&rhs);
        let ctrl: Vec<f64> = (0..n).map(|i| sol[i]).collect();
        if ctrl.iter().any(|v| !v.is_finite()) {
            return Err(NumError::Singular("B-스플라인 배치 행렬이 특이하다".into()));
        }
        Ok(Self { ctrl, ..proto })
    }
}

/// Thiele 연분수 보간(역차분). 계수 a_k 는 역차분
/// φ_k(x0..x_{k-1}, x_i) = (x_i − x_{k-1}) / (φ_{k-1}(x0..x_{k-2}, x_i) − φ_{k-1}(x0..x_{k-2}, x_{k-1}))
/// (Milne-Thomson, The Calculus of Finite Differences 1933, 5장; Wikipedia "Thiele's interpolation formula"),
/// 식은 `f(t) = a0 + (t−x0)/(a1 + (t−x1)/(a2 + …))`. x 는 서로 다르기만 하면 된다.
/// 단계 k 에서 남은 점의 분모가 모두 0 이면 연분수를 끊는다(앞 항이 이미 남은 점을 지난다).
/// shortcut: 분모가 일부만 0 이면 점 순서를 바꿔 주지 않고 Singular 로 돌려준다, 그런 자료가 흔하면 피벗 선택 추가.
#[derive(Debug, Clone)]
pub struct Thiele {
    x: Vec<f64>,
    a: Vec<f64>,
}

impl Thiele {
    pub fn new(x: &[f64], y: &[f64]) -> Result<Self> {
        check_xy(x, y, 1)?;
        for (i, xi) in x.iter().enumerate() {
            if x[..i].contains(xi) {
                return Err(NumError::Domain("x 에 같은 값이 있다".into()));
            }
        }
        let n = x.len();
        let mut phi = y.to_vec(); // 단계 k 에서 phi[i] = φ_{k-1}(x0..x_{k-2}, x_i), i >= k-1
        let mut a = vec![y[0]];
        for k in 1..n {
            let pivot = phi[k - 1];
            let d: Vec<f64> = (k..n).map(|i| phi[i] - pivot).collect();
            if d.iter().all(|&v| v == 0.0) {
                break;
            }
            if d.contains(&0.0) {
                return Err(NumError::Singular("Thiele 역차분의 분모가 0 이다".into()));
            }
            for (j, i) in (k..n).enumerate() {
                phi[i] = (x[i] - x[k - 1]) / d[j];
            }
            a.push(phi[k]);
        }
        Ok(Self { x: x.to_vec(), a })
    }

    /// 값. 극점에서 유한하지 않으면 [`NumError::Singular`].
    pub fn eval(&self, t: f64) -> Result<f64> {
        let mut v = self.a[self.a.len() - 1];
        for k in (0..self.a.len() - 1).rev() {
            v = self.a[k] + (t - self.x[k]) / v;
        }
        if v.is_finite() {
            Ok(v)
        } else {
            Err(NumError::Singular(format!(
                "t={t} 는 Thiele 보간의 극점이다"
            )))
        }
    }
}

/// 유리 보간: Floater–Hormann 무극점 중심 유리식(Numer. Math. 107 (2007) 315–331, 식 (18)·정리 2).
/// 혼합 차수 d(0..=n)면 차수 d 이하 다항식을 정확히 재현한다. d=0 은 Berrut, d=n 은 다항식 보간.
#[derive(Debug, Clone)]
pub struct Rational {
    x: Vec<f64>,
    y: Vec<f64>,
    w: Vec<f64>,
}

impl Rational {
    pub fn new(x: &[f64], y: &[f64], d: usize) -> Result<Self> {
        check_xy(x, y, 2)?;
        check_increasing(x)?;
        let n = x.len() - 1;
        if d > n {
            return Err(NumError::Domain(format!(
                "혼합 차수 d={d} 가 n={n} 보다 크다"
            )));
        }
        // w_k = (−1)^{k−d} Σ_{i=max(k−d,0)}^{min(k,n−d)} Π_{j=i, j≠k}^{i+d} 1/|x_k − x_j|
        let w = (0..=n)
            .map(|k| {
                let s: f64 = (k.saturating_sub(d)..=k.min(n - d))
                    .map(|i| {
                        (i..=i + d)
                            .filter(|&j| j != k)
                            .map(|j| 1.0 / (x[k] - x[j]).abs())
                            .product::<f64>()
                    })
                    .sum();
                if (k + d).is_multiple_of(2) { s } else { -s }
            })
            .collect();
        Ok(Self {
            x: x.to_vec(),
            y: y.to_vec(),
            w,
        })
    }

    pub fn eval(&self, t: f64) -> f64 {
        let (mut num, mut den) = (0.0, 0.0);
        for k in 0..self.x.len() {
            if t == self.x[k] {
                return self.y[k];
            }
            let c = self.w[k] / (t - self.x[k]);
            num += c * self.y[k];
            den += c;
        }
        num / den
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} ≠ {b}");
    }

    #[test]
    fn linterp_midpoint_and_extrapolation() {
        let (x, y) = ([0.0, 1.0, 3.0], [0.0, 2.0, 4.0]);
        close(linterp(&x, &y, 0.5).unwrap(), 1.0, 1e-15);
        close(linterp(&x, &y, 2.0).unwrap(), 3.0, 1e-15);
        close(linterp(&x, &y, 4.0).unwrap(), 5.0, 1e-15); // 끝 구간 기울기 1
        close(linterp(&x, &y, -1.0).unwrap(), -2.0, 1e-15);
    }

    #[test]
    fn linterp_bad_input() {
        assert!(matches!(linterp(&[], &[], 0.0), Err(NumError::Domain(_))));
        assert!(matches!(
            linterp(&[0.0, 1.0], &[0.0], 0.0),
            Err(NumError::Domain(_))
        ));
        assert!(matches!(
            linterp(&[0.0, 0.0], &[1.0, 2.0], 0.0),
            Err(NumError::Domain(_))
        ));
        assert!(matches!(
            linterp(&[0.0, f64::NAN], &[1.0, 2.0], 0.0),
            Err(NumError::Domain(_))
        ));
    }

    #[test]
    fn natural_spline_hand_value() {
        // (0,0),(1,1),(2,0): M1 = 6(−1−1)/(2·(1+1)) = −3, 첫 구간 S(t) = −0.5 t³ + 1.5 t (손 계산).
        let s = CubicSpline::natural(&[0.0, 1.0, 2.0], &[0.0, 1.0, 0.0]).unwrap();
        close(s.eval(0.5), -0.5 * 0.125 + 0.75, 1e-14);
        close(s.eval(1.0), 1.0, 1e-14);
        close(s.deriv(0.0), 1.5, 1e-14);
        close(s.eval(-1.0), -1.5, 1e-14); // S(0) + S'(0)·(−1)
    }

    #[test]
    fn natural_spline_two_points_is_line_and_bad_input() {
        let s = CubicSpline::natural(&[0.0, 2.0], &[1.0, 5.0]).unwrap();
        close(s.eval(0.5), 2.0, 1e-15);
        assert!(CubicSpline::natural(&[0.0], &[1.0]).is_err());
        assert!(CubicSpline::natural(&[1.0, 0.0], &[1.0, 2.0]).is_err());
    }

    #[test]
    fn bspline_partition_of_unity_and_domain() {
        let b = BSpline::new(2, vec![0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0], vec![1.0; 4]).unwrap();
        for t in [0.0, 0.3, 1.0, 1.7, 2.0] {
            close(b.eval(t).unwrap(), 1.0, 1e-14);
        }
        assert!(b.eval(2.1).is_err());
        assert!(BSpline::new(2, vec![0.0, 1.0], vec![1.0; 4]).is_err());
    }

    #[test]
    fn bspline_interpolate_reproduces_quadratic() {
        // 2차 스플라인 공간은 y=x² 을 포함하므로 정확히 재현된다.
        let x = [0.0, 1.0, 2.0, 3.0, 4.0];
        let y: Vec<f64> = x.iter().map(|v| v * v).collect();
        let s = BSpline::interpolate(&x, &y, 2).unwrap();
        for (xi, yi) in x.iter().zip(&y) {
            close(s.eval(*xi).unwrap(), *yi, 1e-12);
        }
        close(s.eval(1.5).unwrap(), 2.25, 1e-12);
        let l = BSpline::interpolate(&x, &y, 1).unwrap(); // 1차는 linterp 와 같다
        close(l.eval(2.5).unwrap(), linterp(&x, &y, 2.5).unwrap(), 1e-13);
        assert!(BSpline::interpolate(&x[..2], &y[..2], 3).is_err());
        assert!(BSpline::interpolate(&x, &y, 0).is_err());
    }

    #[test]
    fn thiele_reproduces_rational_function() {
        // f=1/(1+x): 점 3개로 정확 → f(3)=0.25 (손 계산: a=[1,−2,−1]).
        let t = Thiele::new(&[0.0, 1.0, 2.0], &[1.0, 0.5, 1.0 / 3.0]).unwrap();
        close(t.eval(3.0).unwrap(), 0.25, 1e-14);
        close(t.eval(0.5).unwrap(), 1.0 / 1.5, 1e-14);
    }

    #[test]
    fn thiele_truncates_on_linear_data_and_rejects_duplicates() {
        let t = Thiele::new(&[0.0, 1.0, 2.0, 3.0], &[0.0, 1.0, 2.0, 3.0]).unwrap();
        close(t.eval(5.5).unwrap(), 5.5, 1e-13);
        assert!(Thiele::new(&[1.0, 1.0], &[1.0, 2.0]).is_err());
        assert!(Thiele::new(&[], &[]).is_err());
    }

    #[test]
    fn thiele_pole_is_error() {
        // f=1/(1+x), 점 x=0,1,3 (값이 정확히 표현되는 점): a=[1,−2,−1], 극점 x=−1 에서 분모가 정확히 0.
        let t = Thiele::new(&[0.0, 1.0, 3.0], &[1.0, 0.5, 0.25]).unwrap();
        assert!(matches!(t.eval(-1.0), Err(NumError::Singular(_))));
    }

    #[test]
    fn rational_reproduces_polynomials() {
        // d=1 → 직선 정확, d=2 → 포물선 정확 (FH 2007 정리).
        let x = [0.0, 0.5, 1.5, 2.0, 3.5, 4.0];
        let lin: Vec<f64> = x.iter().map(|v| 2.0 * v + 1.0).collect();
        close(Rational::new(&x, &lin, 1).unwrap().eval(1.3), 3.6, 1e-12);
        let par: Vec<f64> = x.iter().map(|v| v * v).collect();
        close(Rational::new(&x, &par, 2).unwrap().eval(2.7), 7.29, 1e-11);
        close(Rational::new(&x, &par, 0).unwrap().eval(1.5), 2.25, 0.0); // 절점은 값 그대로
    }

    #[test]
    fn rational_bad_input() {
        assert!(Rational::new(&[0.0, 1.0], &[0.0, 1.0], 2).is_err());
        assert!(Rational::new(&[0.0], &[0.0], 0).is_err());
        assert!(Rational::new(&[1.0, 0.0], &[0.0, 1.0], 0).is_err());
    }
}
