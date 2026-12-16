//! 1변수 근: `polyroots`(동반 행렬 고유값, faer)·`root`(구간 Brent·Newton·할선, `roots` 0.0.8). W2-3.
//!
//! 미수렴은 값이 아니라 오류(설계 3.5). 반복마다 [`Cancel::check`] 를 부른다(함수 값 한 번이 ~1 ms 보다 길면 그만큼 늦게 선다).

use std::cell::Cell;

use faer::{Mat, c64};
use roots::{Convergency, SearchError, find_root_brent, find_root_newton_raphson, find_root_secant};

use crate::{Cancel, NumError, Result};

/// 다항식 `c[0] + c[1] x + … + c[n] x^n` 의 모든 복소근(`c` 는 낮은 차수부터 — Mathcad `polyroots` 도움말의 계수 순서).
/// 가장 높은 차수의 0 계수는 떼고, 결과는 (실수부, 허수부) 순으로 정렬한다.
/// 방법: 동반 행렬의 고유값 — 모닉 `x^n + Σ a_i x^i` (`a_i = c_i/c_n`) 에 대해 부대각 1, 마지막 열 `−a_i` 인 n×n 행렬
/// (Horn & Johnson, *Matrix Analysis* 3.3.14; Edelman & Murakami 1995 의 동반 행렬 방법).
pub fn polyroots(c: &[f64]) -> Result<Vec<c64>> {
    if c.iter().any(|v| !v.is_finite()) {
        return Err(NumError::Domain("계수에 NaN 또는 무한이 있음".into()));
    }
    let top = c
        .iter()
        .rposition(|&v| v != 0.0)
        .ok_or_else(|| NumError::Domain("계수가 비었거나 모두 0".into()))?;
    if top == 0 {
        return Err(NumError::Domain("상수식은 근을 정의할 수 없음(차수 0)".into()));
    }
    let lead = c[top];
    let comp = Mat::from_fn(top, top, |i, j| {
        if j == top - 1 {
            -c[i] / lead
        } else if i == j + 1 {
            1.0
        } else {
            0.0
        }
    });
    let mut r = comp
        .eigenvalues()
        .map_err(|_| NumError::NoConvergence { iterations: 0, residual: f64::NAN })?;
    r.sort_by(|a, b| a.re.total_cmp(&b.re).then(a.im.total_cmp(&b.im)));
    Ok(r)
}

/// `root` 계열 공통 인수.
#[derive(Debug, Clone, Copy)]
pub struct RootOpts {
    /// x 의 상대 허용 오차: 두 점 사이가 `tol × max(|x1|, |x2|)` 안이면 끝난다(근이 0 일 때만 쓰는 바닥값은 [`Conv`]).
    /// f 의 크기로는 근을 판정하지 않는다 — |f| 의 절대 기준은 SI 원값이 작은 문제(I = b·h³/12 ≈ 1e-11 m⁴)에서 먼 x 를,
    /// 처음 |f| 를 기준 삼는 상대 기준은 구간 양끝 |f| 가 크게 다를 때 끝점을 근으로 냈다(결함 찾기 2026-11-19).
    pub tol: f64,
    pub max_iter: usize,
}

/// 기본 허용 오차 1e-12, 최대 반복 100 `[사용자 2026-11-09]`(note-0374: 엄격한 기본, Mathcad 의 TOL=1e-3 보다 엄격 — 문서 옵션 TOL 로 바꿈, 연결은 F1 이후).
impl Default for RootOpts {
    fn default() -> Self {
        RootOpts { tol: 1e-12, max_iter: 100 }
    }
}

/// roots 크레이트의 수렴 규칙에 취소 확인을 끼운다. 취소되면 반복 한도에 닿은 것으로 알려 루프를 끝내고 `cancelled` 를 남긴다.
struct Conv<'a> {
    opts: RootOpts,
    cancel: Cancel<'a>,
    cancelled: Cell<bool>,
    iters: Cell<usize>,
    /// 근이 0 일 때 끝내는 x 의 바닥값 `tol² × xscale`.
    floor: f64,
}

impl Convergency<f64> for Conv<'_> {
    // 정확히 0 일 때만 참(roots 가 도함수·할선 차 y1−y2 도 이 함수로 봐서 '정확히 0' 이 곧 특이 판정이다).
    fn is_root_found(&mut self, y: f64) -> bool {
        y == 0.0
    }
    fn is_converged(&mut self, x1: f64, x2: f64) -> bool {
        (x1 - x2).abs() <= self.opts.tol * x1.abs().max(x2.abs()) + self.floor
    }
    fn is_iteration_limit_reached(&mut self, iter: usize) -> bool {
        self.iters.set(iter);
        if self.cancel.check().is_err() {
            self.cancelled.set(true);
            return true;
        }
        iter >= self.opts.max_iter
    }
}

/// 공통 실행: f 를 감싸 마지막 (x, f(x)) 와 비유한 값을 기록하고, roots 의 오류를 [`NumError`] 로 옮긴다.
/// `xscale` 는 시작 값의 크기(0 이면 1) — 근이 0 일 때 끝나게 하는 바닥값 `tol² × xscale` 의 기준.
fn run(
    opts: RootOpts,
    xscale: f64,
    cancel: Cancel<'_>,
    mut f: impl FnMut(f64) -> f64,
    solve: impl FnOnce(&mut dyn FnMut(f64) -> f64, &mut Conv<'_>) -> std::result::Result<f64, SearchError>,
) -> Result<f64> {
    if !(opts.tol > 0.0 && opts.tol.is_finite()) || opts.max_iter == 0 {
        return Err(NumError::Domain("tol 은 0 보다 큰 유한수, max_iter 는 1 이상".into()));
    }
    cancel.check()?;
    let last = Cell::new((f64::NAN, f64::NAN));
    let bad = Cell::new(false);
    let xscale = if xscale > 0.0 { xscale } else { 1.0 };
    let mut conv =
        Conv { opts, cancel, cancelled: Cell::new(false), iters: Cell::new(0), floor: opts.tol * opts.tol * xscale };
    let mut wrapped = |x: f64| {
        let y = f(x);
        last.set((x, y));
        if !y.is_finite() {
            bad.set(true);
            // 비유한 값이 들어가면 roots 가 NaN 비교로 헛돌므로 0 으로 바꿔 즉시 끝내고 아래에서 Domain 으로 보고한다.
            return 0.0;
        }
        y
    };
    let r = solve(&mut wrapped, &mut conv);
    if bad.get() {
        return Err(NumError::Domain(format!("f({}) 가 유한수가 아님", last.get().0)));
    }
    if conv.cancelled.get() {
        return Err(NumError::Cancelled);
    }
    match r {
        Ok(x) if x.is_finite() => Ok(x),
        Ok(_) => Err(NumError::NoConvergence { iterations: conv.iters.get(), residual: last.get().1.abs() }),
        Err(SearchError::NoBracketing) => Err(NumError::Domain("구간 양끝에서 f 의 부호가 같음(근을 둘러싸지 않음)".into())),
        Err(SearchError::ZeroDerivative) => Err(NumError::Singular("도함수가 0 이라 Newton 을 이어갈 수 없음".into())),
        Err(SearchError::NoConvergency) => {
            Err(NumError::NoConvergence { iterations: opts.max_iter, residual: last.get().1.abs() })
        }
    }
}

/// 구간 `[a, b]` 에서 Brent 법(역2차보간+이분)으로 근을 찾는다. `f(a)·f(b) ≤ 0` 이어야 한다.
/// 알고리즘: Brent 1973, *Algorithms for Minimization without Derivatives* ch.4 (roots 크레이트 `find_root_brent`).
pub fn root_brent(f: impl FnMut(f64) -> f64, a: f64, b: f64, opts: RootOpts, cancel: Cancel<'_>) -> Result<f64> {
    if !a.is_finite() || !b.is_finite() {
        return Err(NumError::Domain("구간 끝이 유한수가 아님".into()));
    }
    run(opts, a.abs().max(b.abs()), cancel, f, |g, conv| find_root_brent(a, b, g, conv))
}

/// 초기값 `x0` 에서 Newton-Raphson. `df` 는 도함수. 도함수가 0 이면 `Singular`.
pub fn root_newton(
    f: impl FnMut(f64) -> f64,
    df: impl FnMut(f64) -> f64,
    x0: f64,
    opts: RootOpts,
    cancel: Cancel<'_>,
) -> Result<f64> {
    if !x0.is_finite() {
        return Err(NumError::Domain("초기값이 유한수가 아님".into()));
    }
    run(opts, x0.abs(), cancel, f, |g, conv| find_root_newton_raphson(x0, g, df, conv))
}

/// 두 초기값 `x0`, `x1` 에서 할선법(도함수 없음).
pub fn root_secant(f: impl FnMut(f64) -> f64, x0: f64, x1: f64, opts: RootOpts, cancel: Cancel<'_>) -> Result<f64> {
    if !x0.is_finite() || !x1.is_finite() || x0 == x1 {
        return Err(NumError::Domain("초기값 두 개는 서로 다른 유한수여야 함".into()));
    }
    run(opts, x0.abs().max(x1.abs()), cancel, f, |g, conv| find_root_secant(x0, x1, g, conv))
}

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/finding_roots.html (조회 2026-11-09).
/// 초기값 하나만으로 할선법(Mathcad `root(f, x)` 형). 둘째 점은 `x0 + 1e-3·max(|x0|, 1)` — [사용자 2026-11-09]. 둘째 점 규칙은 Mathcad 도움말에 없음.
pub fn root_guess(f: impl FnMut(f64) -> f64, x0: f64, opts: RootOpts, cancel: Cancel<'_>) -> Result<f64> {
    if !x0.is_finite() {
        return Err(NumError::Domain("초기값이 유한수가 아님".into()));
    }
    root_secant(f, x0, x0 + 1e-3 * x0.abs().max(1.0), opts, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    // 손 계산: (x−1)(x−2)(x−3) = x³ − 6x² + 11x − 6 → 근 1·2·3.
    #[test]
    fn polyroots_real() {
        let r = polyroots(&[-6.0, 11.0, -6.0, 1.0]).unwrap();
        assert_eq!(r.len(), 3);
        for (z, e) in r.iter().zip([1.0, 2.0, 3.0]) {
            close(z.re, e, 1e-12);
            close(z.im, 0.0, 1e-12);
        }
    }

    // 손 계산: x² + 1 → ±i, x² + 2x + 5 → −1 ± 2i (근의 공식).
    #[test]
    fn polyroots_complex() {
        let r = polyroots(&[1.0, 0.0, 1.0]).unwrap();
        close(r[0].re, 0.0, 1e-14);
        close(r[0].im, -1.0, 1e-14);
        close(r[1].im, 1.0, 1e-14);
        let r = polyroots(&[5.0, 2.0, 1.0]).unwrap();
        close(r[0].re, -1.0, 1e-13);
        close(r[0].im, -2.0, 1e-13);
        close(r[1].im, 2.0, 1e-13);
    }

    // 최고차 0 은 떼고(2x−4 → 2), 낮은 차 0 은 근 0 으로 남는다(x²−x → 0, 1).
    #[test]
    fn polyroots_zero_coeffs() {
        let r = polyroots(&[-4.0, 2.0, 0.0, 0.0]).unwrap();
        assert_eq!(r.len(), 1);
        close(r[0].re, 2.0, 1e-14);
        let r = polyroots(&[0.0, -1.0, 1.0]).unwrap();
        close(r[0].re, 0.0, 1e-14);
        close(r[1].re, 1.0, 1e-14);
    }

    #[test]
    fn polyroots_edges() {
        assert!(matches!(polyroots(&[]), Err(NumError::Domain(_))));
        assert!(matches!(polyroots(&[0.0, 0.0]), Err(NumError::Domain(_))));
        assert!(matches!(polyroots(&[3.0]), Err(NumError::Domain(_))));
        assert!(matches!(polyroots(&[1.0, f64::NAN, 1.0]), Err(NumError::Domain(_))));
    }

    // 손 계산: x² − 2 = 0 → √2 (구간 [0,2]).
    #[test]
    fn brent_sqrt2() {
        let x = root_brent(|x| x * x - 2.0, 0.0, 2.0, RootOpts::default(), Cancel::NONE).unwrap();
        close(x, 2f64.sqrt(), 1e-11);
    }

    #[test]
    fn brent_edges() {
        let o = RootOpts::default();
        // x²+1 은 실근이 없어 구간 양끝 부호가 같다.
        assert!(matches!(root_brent(|x| x * x + 1.0, -1.0, 1.0, o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(root_brent(|x| x, f64::NAN, 1.0, o, Cancel::NONE), Err(NumError::Domain(_))));
        // 한도 2 회로는 닿지 못한다.
        let tight = RootOpts { tol: 1e-14, max_iter: 2 };
        assert!(matches!(
            root_brent(|x| x.cos() - x, 0.0, 1.0, tight, Cancel::NONE),
            Err(NumError::NoConvergence { .. })
        ));
        // f 가 NaN 을 내면 오류.
        assert!(matches!(root_brent(|_| f64::NAN, 0.0, 1.0, o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(
            root_brent(|x| x, -1.0, 1.0, RootOpts { tol: 0.0, max_iter: 10 }, Cancel::NONE),
            Err(NumError::Domain(_))
        ));
    }

    // 알려진 값: cos x = x 의 근 0.7390851332151607 (Dottie number, OEIS A003957).
    #[test]
    fn newton_dottie() {
        let x = root_newton(|x| x.cos() - x, |x| -x.sin() - 1.0, 1.0, RootOpts::default(), Cancel::NONE).unwrap();
        close(x, 0.739_085_133_215_160_7, 1e-11);
    }

    #[test]
    fn newton_edges() {
        let o = RootOpts::default();
        // f=x²+1 의 도함수 2x 는 x=0 에서 0 — 시작점 이동 뒤에도 0 이 되면 Singular. f=1 상수, f'=0.
        assert!(matches!(root_newton(|_| 1.0, |_| 0.0, 0.0, o, Cancel::NONE), Err(NumError::Singular(_))));
        assert!(matches!(root_newton(|x| x, |_| 1.0, f64::INFINITY, o, Cancel::NONE), Err(NumError::Domain(_))));
        // 실근 없는 x²+1 은 반복이 맴돌아 한도에서 미수렴.
        assert!(matches!(
            root_newton(|x| x * x + 1.0, |x| 2.0 * x, 0.5, RootOpts { tol: 1e-12, max_iter: 30 }, Cancel::NONE),
            Err(NumError::NoConvergence { .. })
        ));
    }

    // 손 계산: x³ − 8 = 0 → 2.
    #[test]
    fn secant_cube() {
        let x = root_secant(|x| x * x * x - 8.0, 1.0, 3.0, RootOpts::default(), Cancel::NONE).unwrap();
        close(x, 2.0, 1e-10);
        let x = root_guess(|x| x * x * x - 8.0, 1.5, RootOpts::default(), Cancel::NONE).unwrap();
        close(x, 2.0, 1e-10);
    }

    // 손 계산: 사각 단면 I = b·h³/12, b = 0.01 m, I = 2e-11 m⁴ → h = ∛(12·2e-11/0.01) = ∛(2.4e-8) m.
    // f 값이 1e-11 안팎이라 절대 |f| < 1e-12 판정이면 먼 h 를 근으로 냈다(결함 찾기 2026-11-19).
    #[test]
    fn small_si_values_relative() {
        let (b, i) = (0.01, 2e-11);
        let want = 2.4e-8f64.cbrt();
        let f = |h: f64| b * h.powi(3) / 12.0 - i;
        let rel = |x: f64| (x / want - 1.0).abs();
        let x = root_brent(f, 1e-4, 0.1, RootOpts::default(), Cancel::NONE).unwrap();
        assert!(rel(x) < 1e-9, "brent {x} vs {want}");
        let x = root_guess(f, 0.01, RootOpts::default(), Cancel::NONE).unwrap();
        assert!(rel(x) < 1e-9, "secant {x} vs {want}");
        let x = root_newton(f, |h| b * h * h / 4.0, 0.01, RootOpts::default(), Cancel::NONE).unwrap();
        assert!(rel(x) < 1e-9, "newton {x} vs {want}");
    }

    // 구간 양끝 |f| 크기가 크게 다른 입력(결함 찾기 2026-11-19 회귀): |f| 크기로 근을 판정하면 작은 쪽 끝점이 근으로 나왔다.
    // 손 계산·닫힌 식: x³−8 → 2, exp(x)−2 → ln 2, x²−2 → √2.
    #[test]
    fn brent_wide_brackets() {
        let o = RootOpts::default();
        let rel = |x: f64, want: f64| (x / want - 1.0).abs();
        let x = root_brent(|x| x * x * x - 8.0, 0.0, 1e5, o, Cancel::NONE).unwrap();
        assert!(rel(x, 2.0) < 1e-9, "{x}");
        for hi in [30.0, 20.0] {
            let x = root_brent(|x| x.exp() - 2.0, 0.0, hi, o, Cancel::NONE).unwrap();
            assert!(rel(x, 2f64.ln()) < 1e-9, "exp [0,{hi}] {x}");
        }
        let x = root_brent(|x| x * x - 2.0, 0.0, 1e6, o, Cancel::NONE).unwrap();
        assert!(rel(x, 2f64.sqrt()) < 1e-9, "{x}");
    }

    // 근이 0 이면 상대 기준만으로는 끝나지 않는다 — 바닥값(시작 크기에 비례)으로 끝낸다.
    #[test]
    fn root_at_zero_terminates() {
        let o = RootOpts::default();
        let x = root_brent(|x| x.sin(), -1.0, 2.0, o, Cancel::NONE).unwrap();
        assert!(x.abs() < 1e-12, "sin {x}");
        let x = root_brent(|x| x, -1.0, 2.0, o, Cancel::NONE).unwrap();
        assert!(x.abs() < 1e-12, "x {x}");
        let x = root_guess(|x| x.sin(), 0.5, o, Cancel::NONE).unwrap();
        assert!(x.abs() < 1e-12, "guess {x}");
        let x = root_newton(|x| x.sin(), |x| x.cos(), 0.5, o, Cancel::NONE).unwrap();
        assert!(x.abs() < 1e-12, "newton {x}");
    }

    #[test]
    fn guess_and_newton_far_start() {
        let o = RootOpts::default();
        let x = root_guess(|x| x * x - 2.0, 1000.0, o, Cancel::NONE).unwrap();
        assert!((x / 2f64.sqrt() - 1.0).abs() < 1e-9, "guess {x}");
        // 큰 |f| 에서 시작해도 도함수 2x = 2 를 '0' 으로 보지 않는다(Singular 아님). 해석해 1e10.
        let x = root_newton(|x| x * x - 1e20, |x| 2.0 * x, 1.0, o, Cancel::NONE).unwrap();
        assert!((x / 1e10 - 1.0).abs() < 1e-9, "newton {x}");
    }

    // 문서 TOL = 1e-3 (Mathcad 기본): x 가 상대 1e-3 안.
    #[test]
    fn doc_tol_1e3_relative() {
        let o = RootOpts { tol: 1e-3, max_iter: 100 };
        let x = root_brent(|x| x * x * x - 8.0, 0.0, 100.0, o, Cancel::NONE).unwrap();
        assert!((x / 2.0 - 1.0).abs() < 1e-3, "cube {x}");
        let x = root_brent(|x| x * x - 2.0, 0.0, 10.0, o, Cancel::NONE).unwrap();
        assert!((x / 2f64.sqrt() - 1.0).abs() < 1e-3, "sq {x}");
    }

    #[test]
    fn secant_edges() {
        let o = RootOpts::default();
        assert!(matches!(root_secant(|x| x, 1.0, 1.0, o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(root_guess(|x| x, f64::NAN, o, Cancel::NONE), Err(NumError::Domain(_))));
    }

    // 취소 토큰: f 가 세 번 불린 뒤 깃발을 세우면 Cancelled. 미리 서 있으면 f 를 한 번도 부르지 않는다.
    #[test]
    fn cancel_stops_iteration() {
        let flag = AtomicBool::new(false);
        let mut calls = 0;
        let r = root_newton(
            |x| {
                calls += 1;
                if calls == 3 {
                    flag.store(true, Ordering::Relaxed);
                }
                x * x + 1.0
            },
            |x| 2.0 * x,
            0.5,
            RootOpts { tol: 1e-12, max_iter: 1_000_000 },
            Cancel::new(&flag),
        );
        assert_eq!(r, Err(NumError::Cancelled));
        assert!(calls < 10);

        let mut called = false;
        let r = root_brent(|x| { called = true; x }, -1.0, 1.0, RootOpts::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
        assert!(!called);
    }
}
