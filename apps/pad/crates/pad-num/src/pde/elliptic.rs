//! 2D 타원 PDE: `relax`(SOR)·`multigrid`(FMG)·`stencil_direct`(faer 희소 LU, 검증·기준해).
//!
//! 격자는 정사각 n×n 행렬이고 행 j, 열 k 가 점 (j, k) 이다. 테두리 값은 경계 조건(고정), 안쪽 값은 시작 추정이다.
//! 근거: Mathcad `relax(a, b, c, d, e, f, u, rjac)` — 점마다
//! `a·u[j+1][k] + b·u[j-1][k] + c·u[j][k+1] + d·u[j][k-1] + e·u[j][k] = f[j][k]`;
//! `multigrid(M, ncycle)` — 푸아송 `u_xx + u_yy = ρ`, M 은 (2^m+1) 정사각, 테두리 = 경계값, 안쪽 = 원천 ρ, 단위 정사각(h = 1/(n-1)).
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/pde_solver.html
//! 알고리즘: Press 외, *Numerical Recipes* 3판 §20.5 `sor`(체비쇼프 가속 적-흑 SOR), §20.6 `mglin`(FMG, V 사이클 2+2 평활).

use faer::{
    Col, Mat,
    linalg::solvers::Solve,
    sparse::{SparseColMat, Triplet},
};

use crate::{Cancel, NumError, Result};

/// 상대 잔차 수렴 기준. `[사용자 2026-11-09]` 엄격한 기본(note-0374). 부동소수 바닥(~1e-15)보다 충분히 위.
const RELAX_EPS: f64 = 1e-12;

/// 같은 n×n(n≥3, 안쪽 점 하나 이상)·유한한 정사각 행렬 묶음 검사.
fn check_square(ms: &[&Mat<f64>]) -> Result<usize> {
    let n = ms[0].nrows();
    if n < 3 || ms.iter().any(|m| m.nrows() != n || m.ncols() != n) {
        return Err(NumError::Domain(format!("격자는 모두 같은 n×n 정사각이어야 하고 n≥3 이다 (첫 행렬 {}×{})", n, ms[0].ncols())));
    }
    if ms.iter().any(|m| (0..n).any(|i| (0..n).any(|j| !m[(i, j)].is_finite()))) {
        return Err(NumError::Domain("격자 값이 유한하지 않음".into()));
    }
    Ok(n)
}

fn finite(u: Mat<f64>) -> Result<Mat<f64>> {
    if (0..u.nrows()).all(|i| (0..u.ncols()).all(|j| u[(i, j)].is_finite())) {
        Ok(u)
    } else {
        Err(NumError::Domain("해가 유한하지 않음".into()))
    }
}

/// 체비쇼프 가속 적-흑 SOR. `rjac` 는 야코비 반복의 스펙트럼 반지름(0 이상 1 미만, 정방 푸아송 n×n 은 cos(π/(n-1))).
/// 잔차 합이 `1e-12`×(항 크기 합) 이하가 되면 끝. 못 미치면 `NoConvergence`, 안쪽 e 가 0 이면 `Singular`.
#[allow(clippy::too_many_arguments)]
pub fn relax(
    a: &Mat<f64>,
    b: &Mat<f64>,
    c: &Mat<f64>,
    d: &Mat<f64>,
    e: &Mat<f64>,
    f: &Mat<f64>,
    u: &Mat<f64>,
    rjac: f64,
    cancel: Cancel<'_>,
) -> Result<Mat<f64>> {
    let n = check_square(&[a, b, c, d, e, f, u])?;
    if (1..n - 1).any(|j| (1..n - 1).any(|k| e[(j, k)] == 0.0)) {
        return Err(NumError::Singular("안쪽 점에서 e(대각 계수)가 0".into()));
    }
    if !(0.0..1.0).contains(&rjac) {
        return Err(NumError::Domain(format!("rjac 는 0 이상 1 미만이어야 함 ({rjac})")));
    }
    let mut u = u.clone();
    let maxits = 10_000 + 100 * n;
    let rj2 = rjac * rjac;
    let mut omega = 1.0;
    let mut resid = f64::NAN;
    for it in 0..maxits {
        cancel.check()?;
        let (mut anorm, mut scale) = (0.0, 0.0);
        for pass in 0..2 {
            for j in 1..n - 1 {
                for k in 1..n - 1 {
                    if (j + k) % 2 != pass {
                        continue;
                    }
                    let terms = [
                        a[(j, k)] * u[(j + 1, k)],
                        b[(j, k)] * u[(j - 1, k)],
                        c[(j, k)] * u[(j, k + 1)],
                        d[(j, k)] * u[(j, k - 1)],
                        e[(j, k)] * u[(j, k)],
                    ];
                    let res = terms.iter().sum::<f64>() - f[(j, k)];
                    anorm += res.abs();
                    scale += terms.iter().map(|t| t.abs()).sum::<f64>() + f[(j, k)].abs();
                    u[(j, k)] -= omega * res / e[(j, k)];
                }
            }
            omega = if it == 0 && pass == 0 { 1.0 / (1.0 - 0.5 * rj2) } else { 1.0 / (1.0 - 0.25 * rj2 * omega) };
        }
        resid = anorm;
        if !(anorm.is_finite() && scale.is_finite()) {
            break; // 발산
        }
        if anorm <= RELAX_EPS * scale {
            return Ok(u);
        }
    }
    Err(NumError::NoConvergence { iterations: maxits, residual: resid })
}

/// 같은 식을 faer 희소 LU 로 한 번에 푼다(안쪽 점 (n-2)² 개, 테두리는 우변으로 옮김). 반복이 아니라 직접해라 기준해로 쓴다.
pub fn stencil_direct(
    a: &Mat<f64>,
    b: &Mat<f64>,
    c: &Mat<f64>,
    d: &Mat<f64>,
    e: &Mat<f64>,
    f: &Mat<f64>,
    u: &Mat<f64>,
) -> Result<Mat<f64>> {
    let n = check_square(&[a, b, c, d, e, f, u])?;
    let m = n - 2;
    let id = |j: usize, k: usize| (j - 1) * m + (k - 1);
    let mut rhs = Col::<f64>::zeros(m * m);
    let mut trip = Vec::with_capacity(5 * m * m);
    for j in 1..n - 1 {
        for k in 1..n - 1 {
            let row = id(j, k);
            rhs[row] = f[(j, k)];
            for (coef, jj, kk) in [
                (a[(j, k)], j + 1, k),
                (b[(j, k)], j - 1, k),
                (c[(j, k)], j, k + 1),
                (d[(j, k)], j, k - 1),
                (e[(j, k)], j, k),
            ] {
                if jj == 0 || kk == 0 || jj == n - 1 || kk == n - 1 {
                    rhs[row] -= coef * u[(jj, kk)];
                } else {
                    trip.push(Triplet { row, col: id(jj, kk), val: coef });
                }
            }
        }
    }
    let mat = SparseColMat::<usize, f64>::try_new_from_triplets(m * m, m * m, &trip)
        .map_err(|e| NumError::Domain(format!("희소 행렬 조립 실패: {e:?}")))?;
    let lu = mat.sp_lu().map_err(|e| NumError::Singular(format!("희소 LU 실패: {e:?}")))?;
    let x = lu.solve(&rhs);
    let mut out = u.clone();
    for j in 1..n - 1 {
        for k in 1..n - 1 {
            out[(j, k)] = x[id(j, k)];
        }
    }
    finite(out)
}

// ---- multigrid ----

/// 가우스–자이델 적-흑 평활 `sweeps` 번. 방정식 `(Σ이웃 - 4u)/h² = f`, 테두리 고정.
fn smooth(u: &mut Mat<f64>, f: &Mat<f64>, h: f64, sweeps: usize) {
    let n = u.nrows();
    for _ in 0..sweeps {
        for color in 0..2 {
            for j in 1..n - 1 {
                for k in 1..n - 1 {
                    if (j + k) % 2 == color {
                        u[(j, k)] = 0.25 * (u[(j + 1, k)] + u[(j - 1, k)] + u[(j, k + 1)] + u[(j, k - 1)] - h * h * f[(j, k)]);
                    }
                }
            }
        }
    }
}

/// 안쪽 점 잔차 r = f - Lu (테두리 0).
fn residual(u: &Mat<f64>, f: &Mat<f64>, h: f64) -> Mat<f64> {
    let n = u.nrows();
    let mut r = Mat::<f64>::zeros(n, n);
    for j in 1..n - 1 {
        for k in 1..n - 1 {
            let lap = (u[(j + 1, k)] + u[(j - 1, k)] + u[(j, k + 1)] + u[(j, k - 1)] - 4.0 * u[(j, k)]) / (h * h);
            r[(j, k)] = f[(j, k)] - lap;
        }
    }
    r
}

/// 완전 가중 제한(9점). 테두리 0.
fn restrict(r: &Mat<f64>) -> Mat<f64> {
    let nc = (r.nrows() - 1) / 2 + 1;
    let mut c = Mat::<f64>::zeros(nc, nc);
    for j in 1..nc - 1 {
        for k in 1..nc - 1 {
            let (fj, fk) = (2 * j, 2 * k);
            c[(j, k)] = 0.25 * r[(fj, fk)]
                + 0.125 * (r[(fj + 1, fk)] + r[(fj - 1, fk)] + r[(fj, fk + 1)] + r[(fj, fk - 1)])
                + 0.0625 * (r[(fj + 1, fk + 1)] + r[(fj + 1, fk - 1)] + r[(fj - 1, fk + 1)] + r[(fj - 1, fk - 1)]);
        }
    }
    c
}

/// 쌍선형 연장(성긴 점은 그대로, 사이 점은 이웃 평균).
fn prolong(c: &Mat<f64>) -> Mat<f64> {
    let (nc, n) = (c.nrows(), 2 * (c.nrows() - 1) + 1);
    Mat::from_fn(n, n, |j, k| {
        let at = |dj: usize, dk: usize| c[(((j / 2) + dj).min(nc - 1), ((k / 2) + dk).min(nc - 1))];
        match (j % 2, k % 2) {
            (0, 0) => at(0, 0),
            (1, 0) => 0.5 * (at(0, 0) + at(1, 0)),
            (0, 1) => 0.5 * (at(0, 0) + at(0, 1)),
            _ => 0.25 * (at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)),
        }
    })
}

/// V 사이클 한 번: 영 경계의 `L u = f`.
fn vcycle(u: &mut Mat<f64>, f: &Mat<f64>, h: f64) {
    let n = u.nrows();
    if n == 3 {
        smooth(u, f, h, 1); // 안쪽 점 하나라 한 번이면 정확
        return;
    }
    smooth(u, f, h, 2);
    let rc = restrict(&residual(u, f, h));
    let mut ec = Mat::<f64>::zeros(rc.nrows(), rc.ncols());
    vcycle(&mut ec, &rc, 2.0 * h);
    let e = prolong(&ec);
    for j in 1..n - 1 {
        for k in 1..n - 1 {
            u[(j, k)] += e[(j, k)];
        }
    }
    smooth(u, f, h, 2);
}

/// Mathcad `multigrid(M, ncycle)`: `u_xx + u_yy = ρ` 를 단위 정사각에서 푼다. 완전 다중격자(FMG): 가장 성긴 격자에서 풀고
/// 한 단계씩 연장하며 단계마다 V 사이클을 `ncycle` 번 돈다(NR `mglin` 의 `ncycle`, 보통 2). 해는 5점 차분 O(h²).
/// 비영(0) 경계값은 u = g + w (g = 테두리 값, 안쪽 0)로 나눠 w 의 영 경계 문제(우변 ρ - L g)로 푼다.
pub fn multigrid(m: &Mat<f64>, ncycle: usize, cancel: Cancel<'_>) -> Result<Mat<f64>> {
    let n = check_square(&[m])?;
    if !(n - 1).is_power_of_two() {
        return Err(NumError::Domain(format!("multigrid 격자는 2^m+1 (3, 5, 9, 17, …) 이어야 함 (n={n})")));
    }
    if ncycle == 0 {
        return Err(NumError::Domain("ncycle 은 1 이상이어야 함".into()));
    }
    let h = 1.0 / (n - 1) as f64;
    let g = Mat::from_fn(n, n, |j, k| if j == 0 || k == 0 || j == n - 1 || k == n - 1 { m[(j, k)] } else { 0.0 });
    let lg = residual(&g, &Mat::zeros(n, n), h); // 안쪽 = -L g
    let mut f = Mat::from_fn(n, n, |j, k| m[(j, k)] + lg[(j, k)]);
    for k in 0..n {
        (f[(0, k)], f[(n - 1, k)], f[(k, 0)], f[(k, n - 1)]) = (0.0, 0.0, 0.0, 0.0);
    }
    let mut levels = vec![f];
    while levels.last().is_some_and(|x| x.nrows() > 3) {
        let next = levels.last().map(restrict);
        levels.extend(next);
    }
    let mut w = Mat::<f64>::zeros(3, 3);
    let mut hl = 0.5;
    for (i, f) in levels.iter().rev().enumerate() {
        if i > 0 {
            w = prolong(&w);
            hl /= 2.0;
        }
        for _ in 0..ncycle {
            cancel.check()?;
            vcycle(&mut w, f, hl);
        }
    }
    finite(Mat::from_fn(n, n, |j, k| g[(j, k)] + w[(j, k)]))
}
