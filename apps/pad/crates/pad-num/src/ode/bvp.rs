//! 경계값 문제: 사격법 `sbval`(한쪽 끝에서 쏨), `bvalfit`(양끝에서 쏴 중간점에서 맞춤).
//! 풀이는 DoPri5([`super::explicit`])로 하고 모르는 초기값은 근 찾기로 맞춘다: 미지수 1개는 `roots` 크레이트의
//! 할선법, 2개 이상은 유한 차분 야코비안 + `faer` 부분 피벗 LU 감쇠 Newton.
//! 동작 설명 근거: Mathcad 공개 도움말 "Deriving Initial Conditions for an ODE"
//! (<https://support.ptc.com/help/mathcad/r10.0/en/PTC_Mathcad_Help/deriving_initial_conditions_for_an_ode.html>) —
//! 인수 의미와 반환(x1 에서 정해지지 않은 초기값 벡터)만 따르고 코드는 가져오지 않았다.

use std::cell::RefCell;

use faer::Mat;
use faer::linalg::solvers::Solve;
use roots::{Convergency, SearchError, find_root_secant};

use super::explicit::dopri5_span;
use super::{Eval, OdeTol};
use crate::{Cancel, NumError, Result};

/// 사격법 설정.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootOpts {
    /// 안쪽 ODE 허용 오차.
    pub tol: OdeTol,
    /// 목표 벡터의 무한 노름 허용 오차(절대).
    pub f_tol: f64,
    /// 근 찾기 최대 반복.
    pub max_iter: usize,
}

impl Default for ShootOpts {
    /// `[사용자 2026-11-09]`(note-0374: 엄격한 기본, 문서 옵션 TOL 로 바꿈 — 연결은 F1 이후) 기본값. 안쪽 ODE 는 유한 차분 야코비안이 믿을 만하도록 본 풀이보다 두 자리 촘촘하게 둔다.
    fn default() -> Self {
        ShootOpts { tol: OdeTol { rtol: 1e-10, atol: 1e-12 }, f_tol: 1e-8, max_iter: 50 }
    }
}

/// `sbval(v, x1, x2, D, load, score)`: x1 에서 정해지지 않은 초기값 `v`(추정값으로 시작)를 찾는다.
/// `load(x1, v)` 가 x1 의 전체 초기 벡터를, `score(x2, y)` 가 x2 에서 경계 조건과의 차이(v 와 같은 길이,
/// 맞으면 0)를 돌려준다. 수렴하지 못하면 `NoConvergence`/`Singular`.
#[allow(clippy::too_many_arguments)]
pub fn sbval<F, L, S>(
    v: &[f64],
    x1: f64,
    x2: f64,
    d: &F,
    load: &L,
    score: &S,
    opts: &ShootOpts,
    cancel: Cancel<'_>,
) -> Result<Vec<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    L: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    S: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    check_shoot(v, &[x1, x2], opts)?;
    if x1 == x2 {
        return Err(NumError::Domain("x1 과 x2 가 같음".into()));
    }
    let g = |w: &[f64]| -> Result<Vec<f64>> {
        let y = shoot_to(d, load, x1, w, x1, x2, opts, cancel)?;
        vec_checked(score(x2, &y)?, w.len(), "score")
    };
    solve_unknowns(v, g, opts, cancel)
}

/// `bvalfit(v1, v2, x1, x2, xf, D, load1, load2, score)`: x1 쪽 미지 초기값 `v1` 과 x2 쪽 미지값 `v2` 를
/// 함께 찾아, x1 에서 xf 로 간 해와 x2 에서 xf 로 거꾸로 간 해가 xf 에서 `score` 기준으로 같게 한다
/// (`score(xf, y)` 의 두 결과가 같아야 하므로 길이는 v1+v2 개 — 보통 `score = y`). 돌려주는 값은 x1 쪽 `v1`.
/// xf 는 x1 과 x2 사이여야 한다.
#[allow(clippy::too_many_arguments)]
pub fn bvalfit<F, L1, L2, S>(
    v1: &[f64],
    v2: &[f64],
    x1: f64,
    x2: f64,
    xf: f64,
    d: &F,
    load1: &L1,
    load2: &L2,
    score: &S,
    opts: &ShootOpts,
    cancel: Cancel<'_>,
) -> Result<Vec<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    L1: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    L2: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    S: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    let w0: Vec<f64> = v1.iter().chain(v2).copied().collect();
    check_shoot(&w0, &[x1, x2, xf], opts)?;
    if !(xf >= x1.min(x2) && xf <= x1.max(x2)) {
        return Err(NumError::Domain("xf 는 x1 과 x2 사이여야 함".into()));
    }
    let k = v1.len();
    let g = |w: &[f64]| -> Result<Vec<f64>> {
        let ya = shoot_to(d, load1, x1, &w[..k], x1, xf, opts, cancel)?;
        let yb = shoot_to(d, load2, x2, &w[k..], x2, xf, opts, cancel)?;
        let (sa, sb) = (score(xf, &ya)?, score(xf, &yb)?);
        let diff: Vec<f64> = sa.iter().zip(&sb).map(|(a, b)| a - b).collect();
        if sa.len() != sb.len() {
            return Err(NumError::Domain("score 가 두 쪽에서 다른 길이를 돌려줌".into()));
        }
        vec_checked(diff, w.len(), "score")
    };
    let mut w = solve_unknowns(&w0, g, opts, cancel)?;
    w.truncate(k);
    Ok(w)
}

fn check_shoot(w: &[f64], xs: &[f64], o: &ShootOpts) -> Result<()> {
    if w.is_empty() {
        return Err(NumError::Domain("미지 초기값이 비어 있음".into()));
    }
    if !(w.iter().chain(xs).all(|v| v.is_finite()) && o.f_tol > 0.0 && o.f_tol.is_finite() && o.max_iter > 0) {
        return Err(NumError::Domain("추정값·구간·허용 오차가 유효하지 않음".into()));
    }
    o.tol.validate()
}

/// load(xl, w) 로 초기 벡터를 만들어 xa → xb 로 적분한 끝값.
#[allow(clippy::too_many_arguments)]
fn shoot_to<F, L>(d: &F, load: &L, xl: f64, w: &[f64], xa: f64, xb: f64, o: &ShootOpts, cancel: Cancel<'_>) -> Result<Vec<f64>>
where
    F: Fn(f64, &[f64]) -> Result<Vec<f64>>,
    L: Fn(f64, &[f64]) -> Result<Vec<f64>>,
{
    let y0 = load(xl, w)?;
    if y0.is_empty() || y0.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain("load 가 비었거나 유한하지 않은 초기 벡터를 돌려줌".into()));
    }
    dopri5_span(&Eval::new(d, y0.len(), cancel), &y0, xa, xb, o.tol)
}

fn vec_checked(v: Vec<f64>, want: usize, who: &str) -> Result<Vec<f64>> {
    if v.len() != want {
        return Err(NumError::Domain(format!("{who} 가 {}개를 돌려줌, 기대 {want}개 (미지수 개수와 같아야 함)", v.len())));
    }
    if v.iter().any(|x| !x.is_finite()) {
        return Err(NumError::Domain(format!("{who} 가 유한하지 않은 값을 돌려줌")));
    }
    Ok(v)
}

fn norm_inf(v: &[f64]) -> f64 {
    v.iter().fold(0.0, |m, x| m.max(x.abs()))
}

/// roots 크레이트용 수렴 판정: 잔차는 `f_tol`, x 는 기계 정밀도 근처에서만 '정체'로 본다
/// (정체인데 잔차가 크면 호출부가 미수렴으로 처리).
struct Conv {
    f_tol: f64,
    max_iter: usize,
}

impl Convergency<f64> for Conv {
    fn is_root_found(&mut self, y: f64) -> bool {
        y.abs() <= self.f_tol
    }
    fn is_converged(&mut self, x1: f64, x2: f64) -> bool {
        (x1 - x2).abs() <= 4.0 * f64::EPSILON * x1.abs().max(1.0)
    }
    fn is_iteration_limit_reached(&mut self, iter: usize) -> bool {
        iter >= self.max_iter
    }
}

/// g(w)=0 인 w 를 w0 에서 시작해 찾는다.
fn solve_unknowns(w0: &[f64], g: impl Fn(&[f64]) -> Result<Vec<f64>>, o: &ShootOpts, cancel: Cancel<'_>) -> Result<Vec<f64>> {
    if w0.len() == 1 { secant_1d(w0[0], g, o) } else { newton_nd(w0, g, o, cancel) }
}

fn secant_1d(v0: f64, g: impl Fn(&[f64]) -> Result<Vec<f64>>, o: &ShootOpts) -> Result<Vec<f64>> {
    // 첫 오류는 담아 두고(이후 호출은 NaN) 근 찾기가 끝난 뒤 돌려준다.
    let err: RefCell<Option<NumError>> = RefCell::new(None);
    let f = |v: f64| -> f64 {
        if err.borrow().is_some() {
            return f64::NAN;
        }
        match g(&[v]) {
            Ok(r) => r[0],
            Err(e) => {
                *err.borrow_mut() = Some(e);
                f64::NAN
            }
        }
    };
    // 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/deriving_initial_conditions_for_an_ode.html (조회 2026-11-09).
    // 둘째 시작점: 상대 1e-3 만큼 옮김 `[사용자 2026-11-09]` (선형이면 할선법이 한 번에 맞는다). 둘째 점 규칙은 Mathcad 도움말에 없음.
    let v1 = v0 + 1e-3 * v0.abs().max(1.0);
    let found = find_root_secant(v0, v1, f, &mut Conv { f_tol: o.f_tol, max_iter: o.max_iter });
    if let Some(e) = err.take() {
        return Err(e);
    }
    match found {
        Ok(v) => {
            let r = g(&[v])?[0].abs();
            if r <= o.f_tol {
                Ok(vec![v])
            } else {
                Err(NumError::NoConvergence { iterations: o.max_iter, residual: r })
            }
        }
        Err(SearchError::ZeroDerivative) => Err(NumError::Singular("목표가 미지 초기값에 둔감함(기울기 0)".into())),
        Err(_) => Err(NumError::NoConvergence { iterations: o.max_iter, residual: f64::NAN }),
    }
}

fn newton_nd(w0: &[f64], g: impl Fn(&[f64]) -> Result<Vec<f64>>, o: &ShootOpts, cancel: Cancel<'_>) -> Result<Vec<f64>> {
    let m = w0.len();
    let mut w = w0.to_vec();
    let mut r = g(&w)?;
    for it in 0..o.max_iter {
        cancel.check()?;
        let rn = norm_inf(&r);
        if rn <= o.f_tol {
            return Ok(w);
        }
        // 유한 차분 야코비안(전진 차분, 보폭 √eps·max(1,|w_j|)) — Nocedal–Wright 2판 식 (8.1).
        let mut jac = Mat::<f64>::zeros(m, m);
        for j in 0..m {
            let h = f64::EPSILON.sqrt() * w[j].abs().max(1.0);
            let mut wp = w.clone();
            wp[j] += h;
            let rp = g(&wp)?;
            for i in 0..m {
                jac[(i, j)] = (rp[i] - r[i]) / h;
            }
        }
        let dw = jac.partial_piv_lu().solve(Mat::from_fn(m, 1, |i, _| -r[i]));
        if (0..m).any(|i| !dw[(i, 0)].is_finite()) {
            return Err(NumError::Singular("사격 야코비안이 특이함".into()));
        }
        // 되돌림 탐색: 잔차가 충분히 줄 때까지 보폭 절반씩(Armijo, c=1e-4). 시험 점에서 적분이 실패해도 보폭을 줄인다.
        let mut lam = 1.0;
        let mut accepted = false;
        for _ in 0..30 {
            let wn: Vec<f64> = (0..m).map(|i| w[i] + lam * dw[(i, 0)]).collect();
            match g(&wn) {
                Err(NumError::Cancelled) => return Err(NumError::Cancelled),
                Ok(rv) if norm_inf(&rv) < (1.0 - 1e-4 * lam) * rn => {
                    w = wn;
                    r = rv;
                    accepted = true;
                    break;
                }
                _ => {}
            }
            lam /= 2.0;
        }
        if !accepted {
            return Err(NumError::NoConvergence { iterations: it + 1, residual: rn });
        }
    }
    let rn = norm_inf(&r);
    if rn <= o.f_tol { Ok(w) } else { Err(NumError::NoConvergence { iterations: o.max_iter, residual: rn }) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    fn osc(_x: f64, y: &[f64]) -> Result<Vec<f64>> {
        Ok(vec![y[1], -y[0]])
    }

    #[test]
    fn sbval_linear_single_unknown() {
        // y''=-y, y(0)=0, y(π/2)=1 → y=v·sin x, v=y'(0)=1 (손 계산).
        let load = |_x: f64, v: &[f64]| Ok(vec![0.0, v[0]]);
        let score = |_x: f64, y: &[f64]| Ok(vec![y[0] - 1.0]);
        let v = sbval(&[0.5], 0.0, FRAC_PI_2, &osc, &load, &score, &ShootOpts::default(), Cancel::NONE).unwrap();
        assert!((v[0] - 1.0).abs() < 1e-8);
    }

    #[test]
    fn sbval_nonlinear_single_unknown() {
        // y'=-y², y(0)=v, y(1)=1/2. 해 y=v/(1+v·x) → v/(1+v)=1/2 → v=1.
        let d = |_x: f64, y: &[f64]| Ok(vec![-y[0] * y[0]]);
        let load = |_x: f64, v: &[f64]| Ok(vec![v[0]]);
        let score = |_x: f64, y: &[f64]| Ok(vec![y[0] - 0.5]);
        let v = sbval(&[2.0], 0.0, 1.0, &d, &load, &score, &ShootOpts::default(), Cancel::NONE).unwrap();
        assert!((v[0] - 1.0).abs() < 1e-7);
    }

    #[test]
    fn sbval_two_unknowns_cubic_beam() {
        // y''''=0, y(0)=y'(0)=0, y(1)=1, y'(1)=0 → y=3x²-2x³, y''(0)=6, y'''(0)=-12 (손 계산).
        let d = |_x: f64, y: &[f64]| Ok(vec![y[1], y[2], y[3], 0.0]);
        let load = |_x: f64, v: &[f64]| Ok(vec![0.0, 0.0, v[0], v[1]]);
        let score = |_x: f64, y: &[f64]| Ok(vec![y[0] - 1.0, y[1]]);
        let v = sbval(&[1.0, 1.0], 0.0, 1.0, &d, &load, &score, &ShootOpts::default(), Cancel::NONE).unwrap();
        assert!((v[0] - 6.0).abs() < 1e-6 && (v[1] + 12.0).abs() < 1e-5, "{v:?}");
    }

    #[test]
    fn bvalfit_matches_at_interior_point() {
        // y''=-y, y(0)=0, y(π/2)=1: x1 쪽 미지 y'(0)=1, x2 쪽 미지 y'(π/2)=0. 중간점 π/4 에서 y 전체가 맞아야 한다.
        let load1 = |_x: f64, v: &[f64]| Ok(vec![0.0, v[0]]);
        let load2 = |_x: f64, v: &[f64]| Ok(vec![1.0, v[0]]);
        let score = |_x: f64, y: &[f64]| Ok(y.to_vec());
        let v = bvalfit(&[0.3], &[0.3], 0.0, FRAC_PI_2, FRAC_PI_4, &osc, &load1, &load2, &score, &ShootOpts::default(), Cancel::NONE)
            .unwrap();
        assert_eq!(v.len(), 1);
        assert!((v[0] - 1.0).abs() < 1e-7);
    }

    #[test]
    fn bad_arguments_are_domain_errors() {
        let load = |_x: f64, v: &[f64]| Ok(vec![0.0, v[0]]);
        let score = |_x: f64, y: &[f64]| Ok(vec![y[0] - 1.0]);
        let o = ShootOpts::default();
        let c = Cancel::NONE;
        let dom = |r: Result<Vec<f64>>| matches!(r, Err(NumError::Domain(_)));
        assert!(dom(sbval(&[], 0.0, 1.0, &osc, &load, &score, &o, c)));
        assert!(dom(sbval(&[1.0], 1.0, 1.0, &osc, &load, &score, &o, c)));
        assert!(dom(sbval(&[f64::NAN], 0.0, 1.0, &osc, &load, &score, &o, c)));
        // score 길이가 미지수와 다름.
        let two = |_x: f64, y: &[f64]| Ok(vec![y[0], y[1]]);
        assert!(dom(sbval(&[1.0], 0.0, 1.0, &osc, &load, &two, &o, c)));
        // xf 가 구간 밖.
        let id = |_x: f64, y: &[f64]| Ok(y.to_vec());
        assert!(dom(bvalfit(&[1.0], &[0.0], 0.0, 1.0, 2.0, &osc, &load, &load, &id, &o, c)));
        assert!(dom(bvalfit(&[], &[], 0.0, 1.0, 0.5, &osc, &load, &load, &id, &o, c)));
    }

    #[test]
    fn insensitive_target_is_an_error_not_a_value() {
        // 목표가 미지수와 무관(y'=0, 초기 벡터 고정) → 1개든 2개든 근을 못 찾는다.
        let d = |_x: f64, _y: &[f64]| Ok(vec![0.0]);
        let load = |_x: f64, _v: &[f64]| Ok(vec![1.0]);
        let score1 = |_x: f64, y: &[f64]| Ok(vec![y[0] - 2.0]);
        let r = sbval(&[0.0], 0.0, 1.0, &d, &load, &score1, &ShootOpts::default(), Cancel::NONE);
        assert!(matches!(r, Err(NumError::Singular(_)) | Err(NumError::NoConvergence { .. })), "{r:?}");
        let score2 = |_x: f64, y: &[f64]| Ok(vec![y[0] - 2.0, y[0] - 3.0]);
        let r = sbval(&[0.0, 0.0], 0.0, 1.0, &d, &load, &score2, &ShootOpts::default(), Cancel::NONE);
        assert!(matches!(r, Err(NumError::Singular(_)) | Err(NumError::NoConvergence { .. })), "{r:?}");
    }

    #[test]
    fn no_solution_reports_error() {
        // y''=-y, y(0)=0, y(π)=1: 해가 없다(y=v sin x 는 x=π 에서 항상 0).
        let load = |_x: f64, v: &[f64]| Ok(vec![0.0, v[0]]);
        let score = |_x: f64, y: &[f64]| Ok(vec![y[0] - 1.0]);
        let r = sbval(&[1.0], 0.0, std::f64::consts::PI, &osc, &load, &score, &ShootOpts::default(), Cancel::NONE);
        assert!(r.is_err(), "{r:?}");
    }

    #[test]
    fn cancel_stops_shooting() {
        let flag = AtomicBool::new(false);
        let calls = AtomicUsize::new(0);
        let d = |_x: f64, y: &[f64]| {
            if calls.fetch_add(1, Ordering::Relaxed) == 50 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(vec![y[1], -y[0]])
        };
        let load = |_x: f64, v: &[f64]| Ok(vec![0.0, v[0]]);
        let score = |_x: f64, y: &[f64]| Ok(vec![y[0] - 1.0]);
        let c = Cancel::new(&flag);
        let r = sbval(&[0.5], 0.0, FRAC_PI_2, &d, &load, &score, &ShootOpts::default(), c);
        assert_eq!(r.unwrap_err(), NumError::Cancelled);
        flag.store(false, Ordering::Relaxed);
        calls.store(0, Ordering::Relaxed);
        let load2 = |_x: f64, v: &[f64]| Ok(vec![0.0, 0.0, v[0], v[1]]);
        let d4 = |_x: f64, y: &[f64]| {
            if calls.fetch_add(1, Ordering::Relaxed) == 50 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(vec![y[1], y[2], y[3], 0.0])
        };
        let score2 = |_x: f64, y: &[f64]| Ok(vec![y[0] - 1.0, y[1]]);
        let r = sbval(&[1.0, 1.0], 0.0, 1.0, &d4, &load2, &score2, &ShootOpts::default(), c);
        assert_eq!(r.unwrap_err(), NumError::Cancelled);
    }
}
