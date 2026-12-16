use std::f64::consts::PI;
use std::sync::atomic::AtomicBool;

use faer::Mat;

use super::*;
use crate::{Cancel, NumError, ode::OdeTol};

fn zero(_: f64) -> f64 {
    0.0
}

fn tol() -> OdeTol {
    OdeTol::default()
}

fn heat(_x: f64, _t: f64, _u: f64, _ux: f64, uxx: f64) -> crate::Result<f64> {
    Ok(0.1 * uxx)
}

// ---- 1D: numol·pdesolve ----

/// 해석해: 열방정식 u_t = D u_xx, u(0)=u(1)=0, u(x,0)=sin(πx) → u = sin(πx)·exp(-π²·D·t).
/// 출처: Carslaw–Jaeger, *Conduction of Heat in Solids* 2판 §3.3 (변수 분리 해); 격자 h=0.01 의 2차 오차 ~1e-4.
#[test]
fn golden_heat_sine_mode_matches_closed_form() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 101, t0: 0.0, t1: 1.0, tpts: 5 };
    let s = pdesolve(&grid, &heat, &|x| Ok((PI * x).sin()), Bc::Dirichlet(&zero), Bc::Dirichlet(&zero), tol(), Cancel::NONE).unwrap();
    for (j, &t) in s.t.iter().enumerate() {
        for (i, &x) in s.x.iter().enumerate() {
            let exact = (PI * x).sin() * (-PI * PI * 0.1 * t).exp();
            assert!((s.u[(j, i)] - exact).abs() < 3e-4, "t={t} x={x}: {} vs {exact}", s.u[(j, i)]);
        }
    }
}

/// 해석해: 무한 영역 가우스 열핵. u_t = D u_xx, u(x,0)=exp(-x²/(4D·s)) → u = sqrt(s/(s+t))·exp(-x²/(4D(s+t))).
/// 출처: Evans, *Partial Differential Equations* 2판 §2.3.1 (열핵); 영역 [-5,5] 끝 값은 해석해로 고정.
#[test]
fn golden_gaussian_decay_matches_heat_kernel() {
    let (d, s) = (0.5, 0.5);
    let exact = move |x: f64, t: f64| (s / (s + t)).sqrt() * (-x * x / (4.0 * d * (s + t))).exp();
    let g_l = move |t: f64| exact(-5.0, t);
    let g_r = move |t: f64| exact(5.0, t);
    let grid = Grid { x0: -5.0, x1: 5.0, xpts: 201, t0: 0.0, t1: 2.0, tpts: 5 };
    let sol = numol(
        &grid,
        1,
        &move |_, _, _, _, uxx: &[f64]| Ok(vec![d * uxx[0]]),
        &move |x| Ok(vec![exact(x, 0.0)]),
        &[(Bc::Dirichlet(&g_l), Bc::Dirichlet(&g_r))],
        tol(),
        Cancel::NONE,
    )
    .unwrap();
    for (j, &t) in sol.t.iter().enumerate() {
        for (i, &x) in sol.x.iter().enumerate() {
            assert!((sol.u[0][(j, i)] - exact(x, t)).abs() < 1e-3, "t={t} x={x}");
        }
    }
}

/// 노이만: u_x=0 양끝, u(x,0)=cos(πx) → u = cos(πx)·exp(-π²·D·t).
#[test]
fn golden_neumann_cosine_mode() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 101, t0: 0.0, t1: 1.0, tpts: 3 };
    let s = pdesolve(&grid, &heat, &|x| Ok((PI * x).cos()), Bc::Neumann(&zero), Bc::Neumann(&zero), tol(), Cancel::NONE).unwrap();
    let t = 1.0;
    for (i, &x) in s.x.iter().enumerate() {
        let exact = (PI * x).cos() * (-PI * PI * 0.1 * t).exp();
        assert!((s.u[(2, i)] - exact).abs() < 3e-4, "x={x}");
    }
}

/// 이류: u_t = -u_x, 시간 의존 디리클레 → u = sin(2π(x-t)). 1차 도함수 인수와 g(t) 를 같이 확인.
#[test]
fn golden_advection_with_time_dependent_dirichlet() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 201, t0: 0.0, t1: 0.5, tpts: 6 };
    let (gl, gr) = (|t: f64| (2.0 * PI * (0.0 - t)).sin(), |t: f64| (2.0 * PI * (1.0 - t)).sin());
    let s = pdesolve(&grid, &|_, _, _, ux, _| Ok(-ux), &|x| Ok((2.0 * PI * x).sin()), Bc::Dirichlet(&gl), Bc::Dirichlet(&gr), tol(), Cancel::NONE).unwrap();
    assert!((s.at(0.37, 0.31).unwrap() - (2.0 * PI * (0.37 - 0.31)).sin()).abs() < 5e-3);
}

/// 연립 둘: 확산계수가 다른 사인 모드가 서로 섞이지 않는다.
#[test]
fn regression_system_of_two_equations_stays_decoupled() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 61, t0: 0.0, t1: 0.5, tpts: 2 };
    let sol = numol(
        &grid,
        2,
        &|_, _, _, _, uxx: &[f64]| Ok(vec![0.1 * uxx[0], 0.3 * uxx[1]]),
        &|x| Ok(vec![(PI * x).sin(), (2.0 * PI * x).sin()]),
        &[(Bc::Dirichlet(&zero), Bc::Dirichlet(&zero)); 2],
        tol(),
        Cancel::NONE,
    )
    .unwrap();
    let i = 15; // x = 0.25
    assert!((sol.u[0][(1, i)] - (PI * 0.25).sin() * (-PI * PI * 0.1 * 0.5).exp()).abs() < 1e-3);
    assert!((sol.u[1][(1, i)] - (2.0 * PI * 0.25).sin() * (-4.0 * PI * PI * 0.3 * 0.5).exp()).abs() < 1e-3);
}

/// 회귀: 노이만 기울기의 부호·위치. u = t + x²/2 는 u_t=u_xx=1, u_x(0)=0, u_x(1)=+1 이고 2차 차분이 정확히 푼다.
#[test]
fn regression_neumann_sign_and_value() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 11, t0: 0.0, t1: 1.0, tpts: 2 };
    let one = |_: f64| 1.0;
    let s = pdesolve(&grid, &|_, _, _, _, uxx| Ok(uxx), &|x| Ok(x * x / 2.0), Bc::Neumann(&zero), Bc::Neumann(&one), tol(), Cancel::NONE).unwrap();
    for (i, &x) in s.x.iter().enumerate() {
        assert!((s.u[(1, i)] - (1.0 + x * x / 2.0)).abs() < 1e-6, "x={x}");
    }
}

#[test]
fn edge_bad_grid_and_shapes_are_domain_errors() {
    let ok = Grid { x0: 0.0, x1: 1.0, xpts: 11, t0: 0.0, t1: 1.0, tpts: 3 };
    let run = |grid: &Grid, n: usize| {
        numol(grid, n, &|_, _, u: &[f64], _, _| Ok(u.to_vec()), &|_| Ok(vec![1.0]), &[(Bc::Dirichlet(&zero), Bc::Dirichlet(&zero))], tol(), Cancel::NONE)
    };
    assert!(run(&ok, 1).is_ok());
    for bad in [
        Grid { xpts: 2, ..ok },
        Grid { tpts: 1, ..ok },
        Grid { x1: 0.0, ..ok },
        Grid { t1: 0.0, ..ok },
        Grid { x1: f64::NAN, ..ok },
    ] {
        assert!(matches!(run(&bad, 1), Err(NumError::Domain(_))), "{bad:?}");
    }
    assert!(matches!(run(&ok, 0), Err(NumError::Domain(_)))); // 방정식 0
    assert!(matches!(run(&ok, 2), Err(NumError::Domain(_)))); // 경계 쌍 수 불일치
}

#[test]
fn edge_user_function_errors_and_wrong_lengths_propagate() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 5, t0: 0.0, t1: 1.0, tpts: 2 };
    let bc = [(Bc::Dirichlet(&zero), Bc::Dirichlet(&zero))];
    let boom = |_: f64, _: f64, _: &[f64], _: &[f64], _: &[f64]| Err(NumError::Domain("우변 오류".into()));
    assert_eq!(numol(&grid, 1, &boom, &|_| Ok(vec![1.0]), &bc, tol(), Cancel::NONE).unwrap_err(), NumError::Domain("우변 오류".into()));
    let short = |_: f64, _: f64, _: &[f64], _: &[f64], _: &[f64]| Ok(vec![]);
    assert!(matches!(numol(&grid, 1, &short, &|_| Ok(vec![1.0]), &bc, tol(), Cancel::NONE), Err(NumError::Domain(_))));
    let id = |_: f64, _: f64, u: &[f64], _: &[f64], _: &[f64]| Ok(u.to_vec());
    assert!(matches!(numol(&grid, 1, &id, &|_| Ok(vec![1.0, 2.0]), &bc, tol(), Cancel::NONE), Err(NumError::Domain(_)))); // init 길이
    assert!(matches!(numol(&grid, 1, &id, &|_| Ok(vec![f64::NAN]), &bc, tol(), Cancel::NONE), Err(NumError::Domain(_)))); // init NaN
}

#[test]
fn edge_surface_outside_domain_and_cancel() {
    let grid = Grid { x0: 0.0, x1: 1.0, xpts: 11, t0: 0.0, t1: 1.0, tpts: 3 };
    let s = pdesolve(&grid, &heat, &|x| Ok((PI * x).sin()), Bc::Dirichlet(&zero), Bc::Dirichlet(&zero), tol(), Cancel::NONE).unwrap();
    assert!(s.at(0.5, 0.5).is_ok());
    assert!(s.at(1.0, 1.0).is_ok()); // 끝점 포함
    assert!(matches!(s.at(1.1, 0.5), Err(NumError::Domain(_))));
    assert!(matches!(s.at(0.5, f64::NAN), Err(NumError::Domain(_))));
    let flag = AtomicBool::new(true);
    let r = pdesolve(&grid, &heat, &|x| Ok((PI * x).sin()), Bc::Dirichlet(&zero), Bc::Dirichlet(&zero), tol(), Cancel::new(&flag));
    assert_eq!(r.unwrap_err(), NumError::Cancelled);
}

// ---- 2D: relax·multigrid ----

fn ones(n: usize) -> Mat<f64> {
    Mat::from_fn(n, n, |_, _| 1.0)
}

/// 라플라스 5점 계수: a=b=c=d=1, e=-4, f=h²ρ.
fn poisson_args(n: usize, rho: impl Fn(f64, f64) -> f64) -> (Mat<f64>, Mat<f64>) {
    let h = 1.0 / (n - 1) as f64;
    (Mat::from_fn(n, n, |_, _| -4.0), Mat::from_fn(n, n, |j, k| h * h * rho(j as f64 * h, k as f64 * h)))
}

/// 조화함수 u = x² - y² 는 5점 차분이 정확히 만족하므로 경계값만 주고 relax·multigrid·희소 직접해가 모두 정확해와 같다.
/// 출처: 라플라스 방정식의 2차 다항 해(해석), 5점 스텐실의 정확도 O(h²)·이차식 정확 — LeVeque, *Finite Difference Methods* (2007) §3.1.
#[test]
fn golden_laplace_harmonic_polynomial_all_solvers_agree() {
    let n = 17;
    let h = 1.0 / (n - 1) as f64;
    let exact = |j: usize, k: usize| (j as f64 * h).powi(2) - (k as f64 * h).powi(2);
    let bnd = Mat::from_fn(n, n, |j, k| if j == 0 || k == 0 || j == n - 1 || k == n - 1 { exact(j, k) } else { 0.0 });
    let (e, f) = poisson_args(n, |_, _| 0.0);
    let rj = (PI / (n - 1) as f64).cos();
    let r = relax(&ones(n), &ones(n), &ones(n), &ones(n), &e, &f, &bnd, rj, Cancel::NONE).unwrap();
    let d = stencil_direct(&ones(n), &ones(n), &ones(n), &ones(n), &e, &f, &bnd).unwrap();
    let m = multigrid(&bnd, 8, Cancel::NONE).unwrap();
    for j in 0..n {
        for k in 0..n {
            for (name, v) in [("relax", r[(j, k)]), ("sparse", d[(j, k)]), ("multigrid", m[(j, k)])] {
                assert!((v - exact(j, k)).abs() < 1e-9, "{name} ({j},{k}): {v} vs {}", exact(j, k));
            }
        }
    }
}

/// 푸아송: u_xx+u_yy = -2π² sin(πx) sin(πy), u=0 테두리 → u = sin(πx) sin(πy). 격자 오차 ~π²h²/12·u.
/// 출처: Press 외 *Numerical Recipes* 3판 §20.6 의 시험 문제와 같은 형(사인 원천); multigrid 는 NR 규약 ncycle=2.
#[test]
fn golden_poisson_sine_source_multigrid_and_relax() {
    let n = 33;
    let rho = |x: f64, y: f64| -2.0 * PI * PI * (PI * x).sin() * (PI * y).sin();
    let h = 1.0 / (n - 1) as f64;
    let exact = |j: usize, k: usize| (PI * j as f64 * h).sin() * (PI * k as f64 * h).sin();
    let mut m = Mat::<f64>::zeros(n, n);
    for j in 1..n - 1 {
        for k in 1..n - 1 {
            m[(j, k)] = rho(j as f64 * h, k as f64 * h);
        }
    }
    let mg = multigrid(&m, 2, Cancel::NONE).unwrap();
    let (e, f) = poisson_args(n, rho);
    let rj = (PI / (n - 1) as f64).cos();
    let rl = relax(&ones(n), &ones(n), &ones(n), &ones(n), &e, &f, &Mat::zeros(n, n), rj, Cancel::NONE).unwrap();
    for j in 0..n {
        for k in 0..n {
            assert!((mg[(j, k)] - exact(j, k)).abs() < 1.5e-3, "multigrid ({j},{k})");
            assert!((rl[(j, k)] - exact(j, k)).abs() < 1.5e-3, "relax ({j},{k})");
            assert!((mg[(j, k)] - rl[(j, k)]).abs() < 5e-4, "두 해 차이 ({j},{k})");
        }
    }
}

/// 계수가 위치마다 다른 식에서도 relax 가 희소 LU 직접해와 같다.
#[test]
fn regression_relax_matches_sparse_direct_with_variable_coefficients() {
    let n = 9;
    let var = |s: f64| Mat::from_fn(n, n, |j, k| s + 0.1 * (j as f64) * (1.0 + 0.05 * k as f64));
    let (a, b, c, d) = (var(1.0), var(1.2), var(0.9), var(1.1));
    let e = Mat::from_fn(n, n, |j, k| -(a[(j, k)] + b[(j, k)] + c[(j, k)] + d[(j, k)]) - 0.5);
    let f = Mat::from_fn(n, n, |j, k| (j as f64 - k as f64).sin());
    let u = Mat::from_fn(n, n, |j, k| if j == 0 || k == 0 || j == n - 1 || k == n - 1 { 0.3 * (j + 2 * k) as f64 } else { 0.0 });
    let direct = stencil_direct(&a, &b, &c, &d, &e, &f, &u).unwrap();
    let r = relax(&a, &b, &c, &d, &e, &f, &u, 0.95, Cancel::NONE).unwrap();
    for j in 0..n {
        for k in 0..n {
            assert!((r[(j, k)] - direct[(j, k)]).abs() < 1e-8, "({j},{k})");
        }
    }
}

#[test]
fn edge_smallest_grid_single_interior_point() {
    // n=3: 안쪽 점 하나. 라플라스 → 네 이웃 평균, 푸아송 → (Σ이웃 - h²ρ)/4 (h=0.5).
    let mut u = Mat::<f64>::zeros(3, 3);
    (u[(0, 1)], u[(2, 1)], u[(1, 0)], u[(1, 2)]) = (1.0, 2.0, 3.0, 6.0);
    let (e, f) = poisson_args(3, |_, _| 0.0);
    let r = relax(&ones(3), &ones(3), &ones(3), &ones(3), &e, &f, &u, 0.5, Cancel::NONE).unwrap();
    assert!((r[(1, 1)] - 3.0).abs() < 1e-12);
    assert!((multigrid(&u, 1, Cancel::NONE).unwrap()[(1, 1)] - 3.0).abs() < 1e-12);
    u[(1, 1)] = 4.0; // ρ = 4 -> (12 - 0.25·4)/4 = 2.75
    assert!((multigrid(&u, 1, Cancel::NONE).unwrap()[(1, 1)] - 2.75).abs() < 1e-12);
}

#[test]
fn edge_bad_shapes_and_parameters() {
    let none = Cancel::NONE;
    let (e3, f3) = poisson_args(3, |_, _| 0.0);
    let z = |n| Mat::<f64>::zeros(n, n);
    // 격자 1×1·2×2 (안쪽 점 없음), 비정사각, 크기 불일치
    assert!(matches!(relax(&ones(1), &ones(1), &ones(1), &ones(1), &z(1), &z(1), &z(1), 0.5, none), Err(NumError::Domain(_))));
    assert!(matches!(multigrid(&z(1), 1, none), Err(NumError::Domain(_))));
    assert!(matches!(multigrid(&z(2), 1, none), Err(NumError::Domain(_))));
    assert!(matches!(multigrid(&Mat::zeros(3, 4), 1, none), Err(NumError::Domain(_))));
    assert!(matches!(multigrid(&z(6), 1, none), Err(NumError::Domain(_)))); // 2^m+1 아님
    assert!(matches!(multigrid(&z(5), 0, none), Err(NumError::Domain(_)))); // ncycle 0
    assert!(matches!(relax(&ones(3), &ones(3), &ones(3), &ones(3), &e3, &f3, &z(4), 0.5, none), Err(NumError::Domain(_))));
    // rjac 범위, e=0, 유한하지 않은 값
    for rj in [1.0, -0.1, f64::NAN] {
        assert!(matches!(relax(&ones(3), &ones(3), &ones(3), &ones(3), &e3, &f3, &z(3), rj, none), Err(NumError::Domain(_))), "{rj}");
    }
    assert!(matches!(relax(&ones(3), &ones(3), &ones(3), &ones(3), &z(3), &f3, &z(3), 0.5, none), Err(NumError::Singular(_))));
    let mut bad = z(5);
    bad[(1, 1)] = f64::INFINITY;
    assert!(matches!(multigrid(&bad, 1, none), Err(NumError::Domain(_))));
}

#[test]
fn edge_diverging_system_reports_no_convergence_and_cancel() {
    let n = 9;
    let e = Mat::from_fn(n, n, |_, _| 1.0); // 대각 우세 아님: 반복이 발산
    let f = ones(n);
    let r = relax(&ones(n), &ones(n), &ones(n), &ones(n), &e, &f, &Mat::zeros(n, n), 0.9, Cancel::NONE);
    assert!(matches!(r, Err(NumError::NoConvergence { .. })), "{r:?}");
    let flag = AtomicBool::new(true);
    let (e, f) = poisson_args(n, |_, _| 1.0);
    assert_eq!(relax(&ones(n), &ones(n), &ones(n), &ones(n), &e, &f, &Mat::zeros(n, n), 0.9, Cancel::new(&flag)).unwrap_err(), NumError::Cancelled);
    assert_eq!(multigrid(&Mat::zeros(n, n), 2, Cancel::new(&flag)).unwrap_err(), NumError::Cancelled);
}
