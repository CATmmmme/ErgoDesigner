//! 선형대수: lsolve·det·inv·eigen·SVD·QR·LU·Cholesky·rank (W2-3, faer 0.24.4).
//!
//! 행렬은 `faer::Mat<f64>`, 벡터는 `&[f64]`. 입력에 NaN·무한이 있으면 `Domain`, 풀 수 없는 행렬은 `Singular`,
//! 분해가 수렴하지 못하면 `NoConvergence`(반복 수·잔차를 faer 가 알려주지 않아 `iterations: 0`, `residual: NaN`).
//! faer 분해 한 번은 쪼갤 수 없어 취소 확인 지점이 없다(설계 3.5) — 대신 [`size_warning`] 으로 큰 행렬을 미리 알린다.

use faer::linalg::solvers::{DenseSolveCore, Solve};
use faer::{Mat, Side, c64};

use crate::{NumError, Result};

/// 크기 상한 경고 기준(한 변). 설계 3.5 의 '2,000×2,000 LU = 수백 ms' 에서 잡은 값.
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverting_matrices.html (조회 2026-11-09).
/// [사용자 2026-11-09] 계산 결과는 바꾸지 않고 경고만 낸다. 크기 경고 기준은 Mathcad 도움말에 없음.
pub const WARN_DIM: usize = 2000;

/// 행렬이 [`WARN_DIM`] 을 넘으면 사용자에게 보일 경고 문장을 돌려준다(분해는 막지 않는다).
pub fn size_warning(m: &Mat<f64>) -> Option<String> {
    let (r, c) = (m.nrows(), m.ncols());
    (r.max(c) > WARN_DIM).then(|| {
        format!("행렬이 {r}×{c} 로 커서 분해에 시간이 오래 걸릴 수 있고 중간에 취소할 수 없습니다(기준 {WARN_DIM})")
    })
}

fn dom(msg: &str) -> NumError {
    NumError::Domain(msg.into())
}

fn check_finite(a: &Mat<f64>) -> Result<()> {
    if a.nrows() == 0 || a.ncols() == 0 {
        return Err(dom("빈 행렬"));
    }
    if !a.as_ref().is_all_finite() {
        return Err(dom("행렬에 NaN 또는 무한이 있음"));
    }
    Ok(())
}

fn check_square(a: &Mat<f64>) -> Result<usize> {
    check_finite(a)?;
    if a.nrows() != a.ncols() {
        return Err(dom("정사각 행렬이 아님"));
    }
    Ok(a.nrows())
}

fn nan_err() -> NumError {
    NumError::NoConvergence { iterations: 0, residual: f64::NAN }
}

/// 부분 피벗 LU 를 만들고 U 의 대각이 `n·eps·max|u_ii|` 이하면 특이로 본다.
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverting_matrices.html (조회 2026-11-09).
/// 기준은 LAPACK 의 rcond 추정이 아니라 단순 대각비 검사 — [사용자 2026-11-09]. 구체적 임계값은 Mathcad 도움말에 없음.
fn lu_checked(a: &Mat<f64>) -> Result<faer::linalg::solvers::PartialPivLu<f64>> {
    let n = check_square(a)?;
    let lu = a.partial_piv_lu();
    let u = lu.U();
    let max = (0..n).map(|i| u[(i, i)].abs()).fold(0.0, f64::max);
    let tol = n as f64 * f64::EPSILON * max;
    if (0..n).any(|i| u[(i, i)].abs() <= tol) {
        return Err(NumError::Singular("행렬이 특이함(피벗이 0 에 가까움)".into()));
    }
    Ok(lu)
}

/// 연립 일차방정식 `A x = b` (Mathcad `lsolve`). A 는 정사각, `b.len() == n`.
pub fn lsolve(a: &Mat<f64>, b: &[f64]) -> Result<Vec<f64>> {
    let lu = lu_checked(a)?;
    if b.len() != a.nrows() {
        return Err(dom("b 길이가 A 의 행 수와 다름"));
    }
    if b.iter().any(|v| !v.is_finite()) {
        return Err(dom("b 에 NaN 또는 무한이 있음"));
    }
    let rhs = Mat::from_fn(b.len(), 1, |i, _| b[i]);
    let x = lu.solve(&rhs);
    Ok((0..b.len()).map(|i| x[(i, 0)]).collect())
}

/// 행렬식.
pub fn det(a: &Mat<f64>) -> Result<f64> {
    check_square(a)?;
    Ok(a.determinant())
}

/// 역행렬. 특이하면 `Singular`.
pub fn inv(a: &Mat<f64>) -> Result<Mat<f64>> {
    Ok(lu_checked(a)?.inverse())
}

/// 일반 정사각 행렬의 고유값(복소). 켤레쌍은 이어서 나온다.
pub fn eigenvalues(a: &Mat<f64>) -> Result<Vec<c64>> {
    check_square(a)?;
    a.eigenvalues().map_err(|_| nan_err())
}

/// 일반 정사각 행렬의 고유값과 고유벡터(복소): `A v_k = values[k] v_k`, 벡터는 `vectors` 의 k 번째 열.
pub fn eigen(a: &Mat<f64>) -> Result<(Vec<c64>, Mat<c64>)> {
    check_square(a)?;
    let e = a.eigen().map_err(|_| nan_err())?;
    let values = e.S().column_vector().iter().copied().collect();
    Ok((values, e.U().to_owned()))
}

/// 대칭 행렬(아래 삼각만 읽음)의 고유값(오름차순)과 고유벡터(열).
pub fn eigen_sym(a: &Mat<f64>) -> Result<(Vec<f64>, Mat<f64>)> {
    check_square(a)?;
    let e = a.self_adjoint_eigen(Side::Lower).map_err(|_| nan_err())?;
    let values = e.S().column_vector().iter().copied().collect();
    Ok((values, e.U().to_owned()))
}

/// 특이값 분해 `A = U diag(s) Vᵀ` (U: m×m, V: n×n, s: min(m,n) 개 내림차순).
pub struct Svd {
    pub u: Mat<f64>,
    pub s: Vec<f64>,
    pub v: Mat<f64>,
}

pub fn svd(a: &Mat<f64>) -> Result<Svd> {
    check_finite(a)?;
    let d = a.svd().map_err(|_| nan_err())?;
    Ok(Svd {
        u: d.U().to_owned(),
        s: d.S().column_vector().iter().copied().collect(),
        v: d.V().to_owned(),
    })
}

/// QR 분해 `A = Q R` (Q: m×m 직교, R: m×n 위 삼각).
pub fn qr(a: &Mat<f64>) -> Result<(Mat<f64>, Mat<f64>)> {
    check_finite(a)?;
    let f = a.qr();
    let r = Mat::from_fn(a.nrows(), a.ncols(), |i, j| if i > j { 0.0 } else { f.R()[(i, j)] });
    Ok((f.compute_Q(), r))
}

/// 부분 피벗 LU: `P A = L U` (Mathcad `lu` 와 같은 약속). P 는 순열 행렬, L 은 단위 하삼각(m×k), U 는 상삼각(k×n).
pub struct Lu {
    pub p: Mat<f64>,
    pub l: Mat<f64>,
    pub u: Mat<f64>,
}

pub fn lu(a: &Mat<f64>) -> Result<Lu> {
    check_finite(a)?;
    let f = a.partial_piv_lu();
    // faer: (P A)[i] = A[fwd[i]] 이면 P[i][fwd[i]] = 1. 시험이 P A = L U 로 닫는다.
    let (fwd, _) = f.P().arrays();
    let m = a.nrows();
    let p = Mat::from_fn(m, m, |i, j| if fwd[i] == j { 1.0 } else { 0.0 });
    Ok(Lu { p, l: f.L().to_owned(), u: f.U().to_owned() })
}

/// Cholesky `A = L Lᵀ` (L 하삼각). 아래 삼각만 읽는다. 양의 정부호가 아니면 `Singular`.
pub fn cholesky(a: &Mat<f64>) -> Result<Mat<f64>> {
    check_square(a)?;
    let f = a
        .llt(Side::Lower)
        .map_err(|_| NumError::Singular("양의 정부호 행렬이 아님".into()))?;
    let n = a.nrows();
    Ok(Mat::from_fn(n, n, |i, j| if i < j { 0.0 } else { f.L()[(i, j)] }))
}

/// 행렬 계수(rank): 특이값 중 `tol` 보다 큰 것의 수.
/// 확인: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/rank_and_linear_sys_prop_of_matrices.html (조회 2026-11-09).
/// `tol = None` 이면 `max(m,n)·σ_max·eps` (MATLAB `rank` 도움말, Numerical Recipes 의 표준 기준) — [사용자 2026-11-09]. 이 기본값은 Mathcad 도움말에 없음.
pub fn rank(a: &Mat<f64>, tol: Option<f64>) -> Result<usize> {
    check_finite(a)?;
    if let Some(t) = tol
        && !(t >= 0.0 && t.is_finite())
    {
        return Err(dom("tol 은 0 이상 유한수"));
    }
    let s = a.singular_values().map_err(|_| nan_err())?;
    let smax = s.first().copied().unwrap_or(0.0);
    let tol = tol.unwrap_or_else(|| a.nrows().max(a.ncols()) as f64 * smax * f64::EPSILON);
    Ok(s.iter().filter(|&&v| v > tol).count())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(rows: &[&[f64]]) -> Mat<f64> {
        Mat::from_fn(rows.len(), rows[0].len(), |i, j| rows[i][j])
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    fn max_diff(a: &Mat<f64>, b: &Mat<f64>) -> f64 {
        assert_eq!((a.nrows(), a.ncols()), (b.nrows(), b.ncols()));
        let mut d: f64 = 0.0;
        for i in 0..a.nrows() {
            for j in 0..a.ncols() {
                d = d.max((a[(i, j)] - b[(i, j)]).abs());
            }
        }
        d
    }

    // 손 계산: 2x+y=5, x+3y=10 → x=1, y=3 (행렬식 5, 크래머 규칙).
    #[test]
    fn lsolve_2x2() {
        let x = lsolve(&m(&[&[2.0, 1.0], &[1.0, 3.0]]), &[5.0, 10.0]).unwrap();
        close(x[0], 1.0, 1e-14);
        close(x[1], 3.0, 1e-14);
    }

    // 첫 피벗이 0 이어도 풀려야 한다(부분 피벗): [[0,1],[1,0]] x = [2,3] → x=[3,2].
    #[test]
    fn lsolve_needs_pivot() {
        let x = lsolve(&m(&[&[0.0, 1.0], &[1.0, 0.0]]), &[2.0, 3.0]).unwrap();
        close(x[0], 3.0, 1e-14);
        close(x[1], 2.0, 1e-14);
    }

    #[test]
    fn lsolve_edges() {
        let sing = m(&[&[1.0, 2.0], &[2.0, 4.0]]);
        assert!(matches!(lsolve(&sing, &[1.0, 2.0]), Err(NumError::Singular(_))));
        assert!(matches!(lsolve(&Mat::<f64>::zeros(0, 0), &[]), Err(NumError::Domain(_))));
        assert!(matches!(lsolve(&Mat::<f64>::zeros(2, 2), &[0.0, 0.0]), Err(NumError::Singular(_))));
        let id = m(&[&[1.0, 0.0], &[0.0, 1.0]]);
        assert!(matches!(lsolve(&id, &[1.0]), Err(NumError::Domain(_))));
        assert!(matches!(lsolve(&id, &[1.0, f64::NAN]), Err(NumError::Domain(_))));
        assert!(matches!(lsolve(&m(&[&[1.0, 0.0]]), &[1.0]), Err(NumError::Domain(_))));
        assert!(matches!(lsolve(&m(&[&[f64::INFINITY, 0.0], &[0.0, 1.0]]), &[1.0, 1.0]), Err(NumError::Domain(_))));
    }

    // 손 계산: det [[1,2],[3,4]] = 1·4 − 2·3 = −2. 3×3 [[2,0,1],[1,3,2],[1,1,1]] = 2(3−2) − 0 + 1(1−3) = 0.
    #[test]
    fn det_hand() {
        close(det(&m(&[&[1.0, 2.0], &[3.0, 4.0]])).unwrap(), -2.0, 1e-14);
        close(det(&m(&[&[2.0, 0.0, 1.0], &[1.0, 3.0, 2.0], &[1.0, 1.0, 1.0]])).unwrap(), 0.0, 1e-14);
        close(det(&m(&[&[7.0]])).unwrap(), 7.0, 0.0);
    }

    #[test]
    fn det_edges() {
        assert!(matches!(det(&Mat::<f64>::zeros(0, 0)), Err(NumError::Domain(_))));
        assert!(matches!(det(&m(&[&[1.0, 2.0, 3.0]])), Err(NumError::Domain(_))));
    }

    // 손 계산: inv [[4,7],[2,6]] = 1/10 · [[6,−7],[−2,4]].
    #[test]
    fn inv_2x2() {
        let r = inv(&m(&[&[4.0, 7.0], &[2.0, 6.0]])).unwrap();
        assert!(max_diff(&r, &m(&[&[0.6, -0.7], &[-0.2, 0.4]])) < 1e-14);
    }

    #[test]
    fn inv_edges() {
        assert!(matches!(inv(&m(&[&[1.0, 2.0], &[2.0, 4.0]])), Err(NumError::Singular(_))));
        assert!(matches!(inv(&Mat::<f64>::zeros(0, 0)), Err(NumError::Domain(_))));
    }

    // 손 계산: [[2,0],[0,3]] 고유값 2·3, [[0,−1],[1,0]](90° 회전) 고유값 ±i.
    #[test]
    fn eigenvalues_real_and_complex() {
        let mut v = eigenvalues(&m(&[&[2.0, 0.0], &[0.0, 3.0]])).unwrap();
        v.sort_by(|a, b| a.re.total_cmp(&b.re));
        close(v[0].re, 2.0, 1e-14);
        close(v[1].re, 3.0, 1e-14);
        let w = eigenvalues(&m(&[&[0.0, -1.0], &[1.0, 0.0]])).unwrap();
        for z in &w {
            close(z.re, 0.0, 1e-14);
            close(z.im.abs(), 1.0, 1e-14);
        }
        assert!((w[0].im + w[1].im).abs() < 1e-14);
    }

    // A v = λ v 를 각 열에서 닫는다(복소 고유쌍 포함).
    #[test]
    fn eigen_pairs_satisfy_definition() {
        let a = m(&[&[0.0, -1.0], &[1.0, 0.0]]);
        let (vals, vecs) = eigen(&a).unwrap();
        for k in 0..2 {
            for i in 0..2 {
                let av = vecs[(0, k)] * a[(i, 0)] + vecs[(1, k)] * a[(i, 1)];
                let lv = vals[k] * vecs[(i, k)];
                assert!((av - lv).norm() < 1e-13);
            }
        }
    }

    // 손 계산: [[2,1],[1,2]] 고유값 1·3, 고유벡터 (1,−1)/√2·(1,1)/√2.
    #[test]
    fn eigen_sym_hand() {
        let (v, u) = eigen_sym(&m(&[&[2.0, 1.0], &[1.0, 2.0]])).unwrap();
        close(v[0], 1.0, 1e-14);
        close(v[1], 3.0, 1e-14);
        let s = std::f64::consts::FRAC_1_SQRT_2;
        close(u[(0, 1)].abs(), s, 1e-14);
        close(u[(1, 1)].abs(), s, 1e-14);
        close(u[(0, 0)] * u[(0, 1)] + u[(1, 0)] * u[(1, 1)], 0.0, 1e-14);
    }

    #[test]
    fn eigen_edges() {
        assert!(matches!(eigenvalues(&Mat::<f64>::zeros(0, 0)), Err(NumError::Domain(_))));
        assert!(matches!(eigen(&m(&[&[1.0, 2.0, 3.0]])), Err(NumError::Domain(_))));
        assert!(matches!(eigen_sym(&m(&[&[f64::NAN]])), Err(NumError::Domain(_))));
    }

    // 손 계산: [[3,0],[0,−4],[0,0]] 의 특이값은 4·3. 곱 U diag(s) Vᵀ 가 원행렬로 닫힌다.
    #[test]
    fn svd_hand_and_reconstruct() {
        let a = m(&[&[3.0, 0.0], &[0.0, -4.0], &[0.0, 0.0]]);
        let d = svd(&a).unwrap();
        close(d.s[0], 4.0, 1e-14);
        close(d.s[1], 3.0, 1e-14);
        let rec = Mat::from_fn(3, 2, |i, j| (0..2).map(|k| d.u[(i, k)] * d.s[k] * d.v[(j, k)]).sum());
        assert!(max_diff(&rec, &a) < 1e-13);
    }

    #[test]
    fn svd_edges() {
        assert!(matches!(svd(&Mat::<f64>::zeros(0, 3)), Err(NumError::Domain(_))));
        let z = svd(&Mat::<f64>::zeros(2, 2)).unwrap();
        assert!(z.s.iter().all(|&v| v == 0.0));
    }

    // QR: Q R = A, QᵀQ = I, R 아래 삼각 0, |R00| = 첫 열 2-노름 = √(1+9+25) = √35.
    #[test]
    fn qr_reconstruct_and_orthogonal() {
        let a = m(&[&[1.0, 2.0], &[3.0, 4.0], &[5.0, 6.0]]);
        let (q, r) = qr(&a).unwrap();
        let qr_prod = Mat::from_fn(3, 2, |i, j| (0..3).map(|k| q[(i, k)] * r[(k, j)]).sum());
        assert!(max_diff(&qr_prod, &a) < 1e-13);
        let qtq = Mat::from_fn(3, 3, |i, j| (0..3).map(|k| q[(k, i)] * q[(k, j)]).sum());
        assert!(max_diff(&qtq, &Mat::identity(3, 3)) < 1e-13);
        assert_eq!(r[(1, 0)], 0.0);
        assert_eq!(r[(2, 0)], 0.0);
        close(r[(0, 0)].abs(), 35f64.sqrt(), 1e-13);
    }

    #[test]
    fn qr_edges() {
        assert!(matches!(qr(&Mat::<f64>::zeros(0, 0)), Err(NumError::Domain(_))));
    }

    // 손 계산: [[1,2],[3,4]] 에서 첫 피벗은 3 → L=[[1,0],[1/3,1]], U=[[3,4],[0,2/3]], P=[[0,1],[1,0]].
    #[test]
    fn lu_hand() {
        let f = lu(&m(&[&[1.0, 2.0], &[3.0, 4.0]])).unwrap();
        assert!(max_diff(&f.p, &m(&[&[0.0, 1.0], &[1.0, 0.0]])) == 0.0);
        assert!(max_diff(&f.l, &m(&[&[1.0, 0.0], &[1.0 / 3.0, 1.0]])) < 1e-15);
        assert!(max_diff(&f.u, &m(&[&[3.0, 4.0], &[0.0, 2.0 / 3.0]])) < 1e-15);
    }

    #[test]
    fn lu_rectangular_reconstructs_pa() {
        let a = m(&[&[1.0, 2.0, 3.0], &[4.0, 5.0, 6.0]]);
        let f = lu(&a).unwrap();
        let pa = Mat::from_fn(2, 3, |i, j| (0..2).map(|k| f.p[(i, k)] * a[(k, j)]).sum());
        let lu_prod = Mat::from_fn(2, 3, |i, j| (0..2).map(|k| f.l[(i, k)] * f.u[(k, j)]).sum());
        assert!(max_diff(&pa, &lu_prod) < 1e-14);
        assert!(matches!(lu(&Mat::<f64>::zeros(0, 2)), Err(NumError::Domain(_))));
    }

    // 손 계산: [[4,2],[2,5]] = L Lᵀ, L=[[2,0],[1,2]] (l11=2, l21=2/2=1, l22=√(5−1)=2).
    #[test]
    fn cholesky_hand() {
        let l = cholesky(&m(&[&[4.0, 2.0], &[2.0, 5.0]])).unwrap();
        assert!(max_diff(&l, &m(&[&[2.0, 0.0], &[1.0, 2.0]])) < 1e-14);
    }

    #[test]
    fn cholesky_edges() {
        // 고유값 3·−1 → 양의 정부호 아님.
        assert!(matches!(cholesky(&m(&[&[1.0, 2.0], &[2.0, 1.0]])), Err(NumError::Singular(_))));
        assert!(matches!(cholesky(&Mat::<f64>::zeros(0, 0)), Err(NumError::Domain(_))));
    }

    // 손 계산: 둘째 행 = 2×첫 행 → 계수 1, 단위행렬 3×3 → 3, 영행렬 → 0.
    #[test]
    fn rank_hand() {
        assert_eq!(rank(&m(&[&[1.0, 2.0], &[2.0, 4.0]]), None).unwrap(), 1);
        assert_eq!(rank(&Mat::identity(3, 3), None).unwrap(), 3);
        assert_eq!(rank(&Mat::<f64>::zeros(2, 3), None).unwrap(), 0);
        // 특이값 2·1e-3: tol 을 0.01 로 주면 1.
        assert_eq!(rank(&m(&[&[2.0, 0.0], &[0.0, 1e-3]]), Some(1e-2)).unwrap(), 1);
        assert_eq!(rank(&m(&[&[2.0, 0.0], &[0.0, 1e-3]]), Some(1e-4)).unwrap(), 2);
    }

    #[test]
    fn rank_edges() {
        assert!(matches!(rank(&Mat::<f64>::zeros(0, 0), None), Err(NumError::Domain(_))));
        assert!(matches!(rank(&Mat::<f64>::identity(2, 2), Some(-1.0)), Err(NumError::Domain(_))));
        assert!(matches!(rank(&Mat::<f64>::identity(2, 2), Some(f64::NAN)), Err(NumError::Domain(_))));
    }

    #[test]
    fn size_warning_threshold() {
        assert!(size_warning(&Mat::<f64>::zeros(WARN_DIM, 2)).is_none());
        assert!(size_warning(&Mat::<f64>::zeros(2, WARN_DIM + 1)).is_some());
    }
}
