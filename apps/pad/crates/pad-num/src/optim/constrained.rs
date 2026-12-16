//! 제약 최적화(설계 3.4 표 '제약 최적화' 행, KNITRO 대체).
//! - [`slsqp`]: `slsqp` 1.0.2 (NLopt SLSQP 이식, Kraft 1988) — 매끄러운 함수, 기울기는 수치 중심차분.
//! - [`cobyla`]: `cobyla` 1.0.4 (NLopt COBYLA 이식, Powell 1994) — 도함수 없는 선형 근사.
//! - [`qp`]: 볼록 QP — `clarabel` 0.11 (Apache-2.0, 내부점법).
//!
//! 제약 부호는 모두 `g(x) ≤ 0`(부등식), `h(x) = 0`(등식)이다. 등식은 `h ≤ 0` 과 `−h ≤ 0` 두 부등식으로 넘긴다
//! (slsqp·cobyla 크레이트가 등식 칸을 열어 두지 않음 — `lib.rs` 의 `nlopt_slsqp` 호출에서 eq 개수가 0 고정).
//! NLopt 저작권 고지 의무는 `docs/licenses.md`(설계 3.4).

use super::solve::gradient;
use super::{check_start, Options};
use crate::{Cancel, NumError, Result};
use clarabel::algebra::CscMatrix;
use clarabel::solver::{DefaultSettingsBuilder, DefaultSolver, IPSolver, SolverStatus, SupportedConeT};
use faer::Mat;
use std::cell::Cell;

use super::minimize::Minimum;

type Scalar<'a> = &'a dyn Fn(&[f64]) -> f64;

/// 변수 경계·부등식·등식. 빈 값이면 해당 제약 없음.
#[derive(Default, Clone, Copy)]
pub struct Constraints<'a> {
    /// 변수별 `(하한, 상한)`; `None` 이면 경계 없음.
    pub bounds: Option<&'a [(f64, f64)]>,
    /// `g(x) ≤ 0`
    pub ineq: &'a [Scalar<'a>],
    /// `h(x) = 0`
    pub eq: &'a [Scalar<'a>],
}

type Cb<'a> = Box<dyn Fn(&[f64], Option<&mut [f64]>, &mut ()) -> f64 + 'a>;

type Cb2<'a> = Box<dyn Fn(&[f64], &mut ()) -> f64 + 'a>;

/// 값만 계산하는 콜백(COBYLA 용, 도함수 칸 없음). 취소되면 0 을 돌려 곧 끝나게 하고, 끝난 뒤 `finish` 가 `cancel.check()` 로 오류를 낸다.
fn value<'a>(f: Scalar<'a>, sign: f64, cancel: Cancel<'a>) -> Cb2<'a> {
    Box::new(move |x, _| {
        if cancel.check().is_err() {
            return 0.0;
        }
        sign * f(x)
    })
}

/// 값 + (요청 시) 수치 기울기를 채우는 NLopt 형 콜백(SLSQP 용). 취소되면 0 을 돌려 곧 끝나게 하고, 끝난 뒤 `finish` 가 `cancel.check()` 로 오류를 낸다.
fn callback<'a>(f: Scalar<'a>, sign: f64, cancel: Cancel<'a>) -> Cb<'a> {
    Box::new(move |x, g, _| {
        if cancel.check().is_err() {
            if let Some(g) = g {
                g.fill(0.0);
            }
            return 0.0;
        }
        if let Some(g) = g {
            // 기울기 실패(빈 입력)는 위에서 걸러 두었으므로 여기선 0 으로 둔다
            let d = gradient(f, x, cancel).unwrap_or_else(|_| vec![0.0; x.len()]);
            g.iter_mut().zip(d).for_each(|(a, b)| *a = sign * b);
        }
        sign * f(x)
    })
}

/// 경계 검사 + 제약 목록(부등식 `g ≤ 0`, 등식은 `h ≤ 0`·`−h ≤ 0` 두 개)을 `mk(함수, 부호)` 로 콜백화한다.
type Prepared<T> = (Vec<(f64, f64)>, Vec<T>);

fn prepare<'a, T>(x0: &[f64], c: &Constraints<'a>, mk: impl Fn(Scalar<'a>, f64) -> T) -> Result<Prepared<T>> {
    check_start(x0)?;
    let bounds = match c.bounds {
        None => vec![(f64::NEG_INFINITY, f64::INFINITY); x0.len()],
        Some(b) if b.len() == x0.len() && b.iter().all(|(l, u)| l <= u) => b.to_vec(),
        Some(_) => return Err(NumError::Domain("bounds 는 변수와 같은 길이여야 하고 하한 ≤ 상한".into())),
    };
    if x0.iter().zip(&bounds).any(|(v, (l, u))| v < l || v > u) {
        return Err(NumError::Domain("가정값이 경계 밖에 있다".into()));
    }
    let mut cons: Vec<T> = c.ineq.iter().map(|g| mk(*g, 1.0)).collect();
    for h in c.eq {
        cons.push(mk(*h, 1.0));
        cons.push(mk(*h, -1.0));
    }
    Ok((bounds, cons))
}

/// 두 크레이트의 종료 상태를 하나로 줄인 것.
enum End {
    Done,
    MaxEval,
    Invalid,
    Failed,
}

/// 종료 뒤 점검: 취소 → 오류, 제약 위반(`> ctol`)·평가 상한·실패 → 미수렴, 그 밖에 성공.
/// `RoundoffLimited`(반올림 한계)는 NLopt 문서상 점이 이미 최적에 가깝다는 뜻이라 위반 검사만 통과하면 성공으로 본다.
fn finish(end: End, x: Vec<f64>, fx: f64, evals: usize, c: &Constraints, opt: &Options, cancel: Cancel) -> Result<Minimum> {
    cancel.check()?;
    if matches!(end, End::Invalid) {
        return Err(NumError::Domain("제약 최적화: 인수 오류".into()));
    }
    let mut viol: f64 = 0.0;
    c.ineq.iter().for_each(|g| viol = viol.max(g(&x)));
    c.eq.iter().for_each(|h| viol = viol.max(h(&x).abs()));
    if let Some(b) = c.bounds {
        x.iter().zip(b).for_each(|(v, (l, u))| viol = viol.max(l - v).max(v - u));
    }
    if matches!(end, End::Done) && viol <= opt.ctol {
        Ok(Minimum { x, fx, iterations: evals })
    } else {
        Err(NumError::NoConvergence { iterations: evals, residual: viol })
    }
}

/// SLSQP. 평가 상한 `max_iter`, 종료 판정 `xtol_rel = ftol_rel = tol`. 제약 부호는 `g ≤ 0`.
/// 평가 상한에 닿거나 제약 위반이 `ctol` 보다 크면 [`NumError::NoConvergence`].
pub fn slsqp(f: Scalar, x0: &[f64], c: &Constraints, opt: &Options, cancel: Cancel) -> Result<Minimum> {
    use slsqp::{FailStatus as F, SuccessStatus as S};
    opt.validate()?;
    let (bounds, cons) = prepare(x0, c, |g, s| callback(g, s, cancel))?;
    let tols = slsqp::StopTols { xtol_rel: opt.tol, ftol_rel: opt.tol, ..Default::default() };
    let inner = callback(f, 1.0, cancel);
    let evals = Cell::new(0usize);
    let obj = |x: &[f64], g: Option<&mut [f64]>, u: &mut ()| {
        evals.set(evals.get() + 1);
        inner(x, g, u)
    };
    let (end, x, fx) = match slsqp::minimize(obj, x0, &bounds, &cons, (), opt.max_iter, Some(tols)) {
        Ok((S::MaxEvalReached | S::MaxTimeReached, x, fx)) => (End::MaxEval, x, fx),
        Ok((_, x, fx)) | Err((F::RoundoffLimited, x, fx)) => (End::Done, x, fx),
        Err((F::InvalidArgs, x, fx)) => (End::Invalid, x, fx),
        Err((_, x, fx)) => (End::Failed, x, fx),
    };
    finish(end, x, fx, evals.get(), c, opt, cancel)
}

/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/optimization_functions.html (조회 2026-11-09).
/// COBYLA(도함수 없음). 평가 상한 `max_iter × 10`, 처음 걸음 `rhobeg = 0.5` `[사용자 2026-11-09]`(크레이트 예제 값). 두 값은 Mathcad 도움말에 없음.
/// 종료 판정 `xtol_rel = ftol_rel = tol`. 제약 부호는 [`slsqp`] 와 같은 `g ≤ 0`
/// (이 크레이트 자체는 `c ≥ 0` 을 받으므로 부호를 뒤집어 넘긴다 — 시험 `cobyla_inequality` 가 확인).
pub fn cobyla(f: Scalar, x0: &[f64], c: &Constraints, opt: &Options, cancel: Cancel) -> Result<Minimum> {
    use cobyla::{FailStatus as F, SuccessStatus as S};
    opt.validate()?;
    let (bounds, cons) = prepare(x0, c, |g, s| value(g, -s, cancel))?;
    let tols = cobyla::StopTols { xtol_rel: opt.tol, ftol_rel: opt.tol, ..Default::default() };
    let maxeval = opt.max_iter * 10;
    let inner = value(f, 1.0, cancel);
    let evals = Cell::new(0usize);
    let obj = |x: &[f64], u: &mut ()| {
        evals.set(evals.get() + 1);
        inner(x, u)
    };
    let (end, x, fx) = match cobyla::minimize(obj, x0, &bounds, &cons, (), maxeval, cobyla::RhoBeg::All(0.5), Some(tols)) {
        Ok((S::MaxEvalReached | S::MaxTimeReached, x, fx)) => (End::MaxEval, x, fx),
        Ok((_, x, fx)) | Err((F::RoundoffLimited, x, fx)) => (End::Done, x, fx),
        Err((F::InvalidArgs, x, fx)) => (End::Invalid, x, fx),
        Err((_, x, fx)) => (End::Failed, x, fx),
    };
    finish(end, x, fx, evals.get(), c, opt, cancel)
}

/// 볼록 QP: `min ½xᵀPx + qᵀx  s.t.  A x ≤ b,  E x = d` (P 대칭 반양정).
#[derive(Clone, Copy)]
pub struct Qp<'a> {
    pub p: &'a Mat<f64>,
    pub q: &'a [f64],
    pub a_ineq: Option<(&'a Mat<f64>, &'a [f64])>,
    pub a_eq: Option<(&'a Mat<f64>, &'a [f64])>,
}

fn rows(m: &Mat<f64>) -> Vec<Vec<f64>> {
    (0..m.nrows()).map(|r| (0..m.ncols()).map(|c| m[(r, c)]).collect()).collect()
}

/// clarabel 로 푼다. 제약 모순(원문제 불가능)·아래로 무한은 [`NumError::Domain`], 수치 실패는 [`NumError::NoConvergence`].
pub fn qp(prob: &Qp, opt: &Options, cancel: Cancel) -> Result<Minimum> {
    opt.validate()?;
    let n = prob.q.len();
    check_start(prob.q)?;
    if prob.p.nrows() != n || prob.p.ncols() != n {
        return Err(NumError::Domain("P 는 n×n, q 는 길이 n".into()));
    }
    for i in 0..n {
        for j in 0..i {
            if (prob.p[(i, j)] - prob.p[(j, i)]).abs() > 1e-12 * (1.0 + prob.p[(i, j)].abs()) {
                return Err(NumError::Domain("P 가 대칭이 아니다".into()));
            }
        }
    }
    // Ax + s = b, s ∈ K — 등식은 영 원뿔, 부등식은 비음 원뿔(Clarabel 문서의 표준형)
    let mut a_rows: Vec<Vec<f64>> = Vec::new();
    let mut b: Vec<f64> = Vec::new();
    let mut cones = Vec::new();
    for (blk, zero) in [(prob.a_eq, true), (prob.a_ineq, false)] {
        if let Some((m, rhs)) = blk {
            if m.ncols() != n || m.nrows() != rhs.len() {
                return Err(NumError::Domain("제약 행렬의 모양이 맞지 않다".into()));
            }
            if m.nrows() > 0 {
                a_rows.extend(rows(m));
                b.extend_from_slice(rhs);
                cones.push(if zero { SupportedConeT::ZeroConeT(m.nrows()) } else { SupportedConeT::NonnegativeConeT(m.nrows()) });
            }
        }
    }
    cancel.check()?;
    let pm = CscMatrix::from(&rows(prob.p)).to_triu();
    // A 가 0 행이면 CscMatrix::from 이 열 수를 못 읽으므로 0×n 을 직접 만든다
    let am = if a_rows.is_empty() { CscMatrix::zeros((0, n)) } else { CscMatrix::from(&a_rows) };
    let settings = DefaultSettingsBuilder::default()
        .verbose(false)
        .max_iter(opt.max_iter as u32)
        .build()
        .map_err(|e| NumError::Domain(format!("clarabel 설정: {e}")))?;
    let mut solver = DefaultSolver::new(&pm, prob.q, &am, &b, &cones, settings)
        .map_err(|e| NumError::Domain(format!("clarabel 입력: {e}")))?;
    solver.solve();
    let sol = &solver.solution;
    match sol.status {
        SolverStatus::Solved | SolverStatus::AlmostSolved => {
            Ok(Minimum { x: sol.x.clone(), fx: sol.obj_val, iterations: sol.iterations as usize })
        }
        SolverStatus::PrimalInfeasible | SolverStatus::AlmostPrimalInfeasible => {
            Err(NumError::Domain("QP 제약이 모순된다(가능한 점이 없음)".into()))
        }
        SolverStatus::DualInfeasible | SolverStatus::AlmostDualInfeasible => {
            Err(NumError::Domain("QP 가 아래로 한없이 내려간다".into()))
        }
        _ => Err(NumError::NoConvergence { iterations: sol.iterations as usize, residual: sol.r_prim }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn near(a: f64, b: f64, t: f64) {
        assert!((a - b).abs() <= t, "{a} vs {b}");
    }

    // 손 계산: min x²+y² s.t. x+y ≥ 1  (g = 1−x−y ≤ 0) → (0.5, 0.5), f=0.5
    fn obj(v: &[f64]) -> f64 {
        v[0] * v[0] + v[1] * v[1]
    }
    fn halfplane(v: &[f64]) -> f64 {
        1.0 - v[0] - v[1]
    }

    #[test]
    fn slsqp_inequality() {
        let c = Constraints { ineq: &[&halfplane], ..Default::default() };
        let m = slsqp(&obj, &[3.0, -2.0], &c, &Options::default(), Cancel::NONE).unwrap();
        near(m.x[0], 0.5, 1e-5);
        near(m.x[1], 0.5, 1e-5);
        near(m.fx, 0.5, 1e-8);
    }

    #[test]
    fn slsqp_equality_and_bounds() {
        // min x²+y² s.t. x+y=1, x ≤ 0.3 (경계) → (0.3, 0.7), f=0.58
        let h = |v: &[f64]| v[0] + v[1] - 1.0;
        let b = [(f64::NEG_INFINITY, 0.3), (f64::NEG_INFINITY, f64::INFINITY)];
        let c = Constraints { bounds: Some(&b), eq: &[&h], ..Default::default() };
        let m = slsqp(&obj, &[0.0, 0.0], &c, &Options::default(), Cancel::NONE).unwrap();
        near(m.x[0], 0.3, 1e-5);
        near(m.x[1], 0.7, 1e-5);
        near(m.fx, 0.58, 1e-7);
    }

    #[test]
    fn cobyla_inequality() {
        let c = Constraints { ineq: &[&halfplane], ..Default::default() };
        let m = cobyla(&obj, &[3.0, -2.0], &c, &Options { tol: 1e-6, ctol: 1e-6, ..Default::default() }, Cancel::NONE).unwrap();
        near(m.x[0], 0.5, 1e-3);
        near(m.x[1], 0.5, 1e-3);
    }

    #[test]
    fn constrained_boundaries() {
        let o = Options::default();
        let c = Constraints::default();
        assert!(matches!(slsqp(&obj, &[], &c, &o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(cobyla(&obj, &[], &c, &o, Cancel::NONE), Err(NumError::Domain(_))));
        // 경계 길이 불일치·가정값이 경계 밖
        let bad = [(0.0, 1.0)];
        let c1 = Constraints { bounds: Some(&bad), ..Default::default() };
        assert!(matches!(slsqp(&obj, &[0.5, 0.5], &c1, &o, Cancel::NONE), Err(NumError::Domain(_))));
        let out = [(0.0, 1.0), (0.0, 1.0)];
        let c2 = Constraints { bounds: Some(&out), ..Default::default() };
        assert!(matches!(slsqp(&obj, &[2.0, 0.5], &c2, &o, Cancel::NONE), Err(NumError::Domain(_))));
        // 모순 제약 x ≥ 2 와 x ≤ 1 → 가능해 없음 → 오류
        let g1 = |v: &[f64]| 2.0 - v[0];
        let g2 = |v: &[f64]| v[0] - 1.0;
        let c3 = Constraints { ineq: &[&g1, &g2], ..Default::default() };
        assert!(slsqp(&|v: &[f64]| v[0] * v[0], &[0.0], &c3, &o, Cancel::NONE).is_err());
    }

    #[test]
    fn constrained_cancel() {
        let flag = AtomicBool::new(true);
        let c = Constraints { ineq: &[&halfplane], ..Default::default() };
        let r = slsqp(&obj, &[3.0, -2.0], &c, &Options::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
        let r = cobyla(&obj, &[3.0, -2.0], &c, &Options::default(), Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
    }

    #[test]
    fn qp_clarabel_documented_example() {
        // Clarabel 문서 QP 예제(examples/rust/example_qp.rs): P=diag(6,4), q=(−1,−4),
        // x−2y=0, |x|≤1, |y|≤1  → 문서 해석: 최솟값은 등식선 x=2y 위, 목적 6(2y)²/2+4y²/2−2y+... 손 계산:
        // f(y)=½·6·4y²+½·4y²+(−2y−4y)=14y²−6y → y=3/14, x=3/7 (경계 안).
        let p = Mat::from_fn(2, 2, |i, j| if i == j { [6.0, 4.0][i] } else { 0.0 });
        let a = Mat::from_fn(4, 2, |i, j| [[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0], [0.0, -1.0]][i][j]);
        let e = Mat::from_fn(1, 2, |_, j| [1.0, -2.0][j]);
        let prob = Qp { p: &p, q: &[-1.0, -4.0], a_ineq: Some((&a, &[1.0; 4])), a_eq: Some((&e, &[0.0])) };
        let m = qp(&prob, &Options::default(), Cancel::NONE).unwrap();
        near(m.x[0], 3.0 / 7.0, 1e-6);
        near(m.x[1], 3.0 / 14.0, 1e-6);
        near(m.fx, 14.0 * (3.0f64 / 14.0).powi(2) - 6.0 * 3.0 / 14.0, 1e-6);
    }

    #[test]
    fn qp_boundaries() {
        let o = Options::default();
        let p = Mat::<f64>::identity(2, 2);
        // 무제약: min ½|x|²+q·x → x=−q
        let m = qp(&Qp { p: &p, q: &[1.0, -2.0], a_ineq: None, a_eq: None }, &o, Cancel::NONE).unwrap();
        near(m.x[0], -1.0, 1e-6);
        near(m.x[1], 2.0, 1e-6);
        // 빈 q·모양 불일치·비대칭
        assert!(matches!(qp(&Qp { p: &p, q: &[], a_ineq: None, a_eq: None }, &o, Cancel::NONE), Err(NumError::Domain(_))));
        assert!(matches!(qp(&Qp { p: &p, q: &[1.0], a_ineq: None, a_eq: None }, &o, Cancel::NONE), Err(NumError::Domain(_))));
        let asym = Mat::from_fn(2, 2, |i, j| (i * 2 + j) as f64);
        assert!(matches!(qp(&Qp { p: &asym, q: &[0.0, 0.0], a_ineq: None, a_eq: None }, &o, Cancel::NONE), Err(NumError::Domain(_))));
        // 모순: x ≤ −1 와 −x ≤ −1(x ≥ 1)
        let a = Mat::from_fn(2, 2, |i, j| if j == 0 { [1.0, -1.0][i] } else { 0.0 });
        let r = qp(&Qp { p: &p, q: &[0.0, 0.0], a_ineq: Some((&a, &[-1.0, -1.0])), a_eq: None }, &o, Cancel::NONE);
        assert!(matches!(r, Err(NumError::Domain(_))), "{r:?}");
        // 취소
        let flag = AtomicBool::new(true);
        let r = qp(&Qp { p: &p, q: &[1.0, 1.0], a_ineq: None, a_eq: None }, &o, Cancel::new(&flag));
        assert_eq!(r, Err(NumError::Cancelled));
    }
}
