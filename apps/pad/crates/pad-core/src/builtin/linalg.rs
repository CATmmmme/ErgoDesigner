//! 선형대수 함수: pad-num `linalg`(faer) 연결. 새 함수는 `NAMES` 와 `call` 에 더한다.
//!
//! 단위 규칙(차원 해석): A 가 n×n 이고 단위 u 이면 det(A) = u^n(n개 원소의 곱), A^-1 = u^-1, A x = b 의 해 x = b 단위 / A 단위,
//! 고유값·특이값·노름·tr 은 u, cholesky 의 L 은 u^(1/2), 고유벡터는 무차원(길이 1로 맞춤), convolve 는 두 입력 단위의 곱.
//! 이름·인수는 PTC Mathcad 를 따른다: `lsolve(M, v)`·`determinant`(|M|)·역행렬, `eigenvals(M)`·`eigenvecs(M)`(열 = 고유벡터),
//! `rank(A)`, `svds(A)`(특이값), `cholesky(M)`(M = L Lᵀ 의 하삼각 L), `polyroots(v)`(낮은 차수부터), `tr(M)`,
//! `norm1`(최대 열 합)·`norm2`(최대 특이값)·`norme`(Frobenius)·`normi`(최대 행 합), `convolve(A, B[, 1])`(선형, 셋째 인수 1 이면 원형).
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_root_and_linear_system_solvers.html
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/convolution_operators.html
//! 아직 없는 것(단위가 한 행렬에 섞이는 묶음 반환): `lu`·`qr`·`svd`.
use super::convert::{complex_mat, complex_mat_value, complex_vec_value, mat_value, num, real_mat, real_vec, scalar_value, vec_value};
use crate::{
    Value,
    value::{Work, buffer, error, numeric, resource_limit, unit_result},
};
use faer::{Mat, c64};
use num_complex::Complex64;
use pad_units::{Meta, Ratio};

pub(super) const NAMES: &[&str] = &[
    "lsolve", "det", "inverse", "eigenvals", "eigenvecs", "rank", "svds", "cholesky", "polyroots", "tr", "norm1", "norm2", "norme",
    "normi", "convolve",
];

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    match (name, args) {
        ("lsolve", [a, b]) => {
            let ((a, am), (b, bm)) = (real_mat(work, a)?, real_vec(work, b)?);
            work.check()?; // faer 분해 한 번은 쪼갤 수 없다(설계 3.5) — 시작 전에만 확인한다
            let x = num(pad_num::linalg::lsolve(&a, &b))?;
            Ok(vec_value(work, &x, unit_result(bm.div(&am))?))
        }
        ("det", [a]) => {
            let (m, meta) = real_mat(work, a)?;
            work.check()?;
            let d = num(pad_num::linalg::det(&m))?;
            Ok(scalar_value(d, power(&meta, m.nrows(), 1)?))
        }
        ("inverse", [a]) => {
            let (m, meta) = real_mat(work, a)?;
            work.check()?;
            let inv = num(pad_num::linalg::inv(&m))?;
            Ok(mat_value(work, &inv, power(&meta, 1, -1)?))
        }
        ("eigenvals", [a]) => {
            let (values, _, meta) = spectrum(work, a)?;
            Ok(complex_vec_value(work, &values, meta))
        }
        ("eigenvecs", [a]) => {
            let (_, mut vecs, _) = spectrum(work, a)?;
            for j in 0..vecs.ncols() {
                let len = (0..vecs.nrows()).map(|i| vecs[(i, j)].norm_sqr()).sum::<f64>().sqrt();
                if len > 0.0 {
                    (0..vecs.nrows()).for_each(|i| vecs[(i, j)] /= len);
                }
            }
            Ok(complex_mat_value(work, &vecs, Meta::default()))
        }
        ("rank", [a]) => {
            let (m, _) = real_mat(work, a)?;
            work.check()?;
            Ok(scalar_value(num(pad_num::linalg::rank(&m, None))? as f64, Meta::default()))
        }
        ("svds", [a]) => {
            let (m, meta) = real_mat(work, a)?;
            work.check()?;
            Ok(vec_value(work, &num(pad_num::linalg::svd(&m))?.s, meta))
        }
        ("cholesky", [a]) => {
            let (m, meta) = real_mat(work, a)?;
            work.check()?;
            let l = num(pad_num::linalg::cholesky(&m))?;
            Ok(mat_value(work, &l, unit_result(meta.pow(Ratio::new(1, 2)))?))
        }
        ("polyroots", [v]) => {
            let (c, meta) = real_vec(work, v)?;
            if !meta.dim.is_dimensionless() {
                return Err(error("unit_mismatch", "다항식 계수는 무차원이어야 합니다"));
            }
            work.check()?;
            Ok(complex_vec_value(work, &num(pad_num::roots::polyroots(&c))?, Meta::default()))
        }
        ("tr", [a]) => {
            let (m, meta) = complex_mat(work, a)?;
            if m.nrows() != m.ncols() {
                return Err(error("shape_error", "정사각 행렬이 필요합니다"));
            }
            Ok(numeric((0..m.nrows()).map(|i| m[(i, i)]).sum::<Complex64>(), meta))
        }
        ("norm1" | "normi" | "norme", [a]) => {
            let (m, meta) = complex_mat(work, a)?;
            let abs = |i: usize, j: usize| m[(i, j)].norm();
            let v = match name {
                "norm1" => (0..m.ncols()).map(|j| (0..m.nrows()).map(|i| abs(i, j)).sum::<f64>()).fold(0.0, f64::max),
                "normi" => (0..m.nrows()).map(|i| (0..m.ncols()).map(|j| abs(i, j)).sum::<f64>()).fold(0.0, f64::max),
                _ => (0..m.nrows()).flat_map(|i| (0..m.ncols()).map(move |j| (i, j))).map(|(i, j)| m[(i, j)].norm_sqr()).sum::<f64>().sqrt(),
            };
            Ok(scalar_value(v, meta))
        }
        ("norm2", [a]) => {
            let (m, meta) = real_mat(work, a)?;
            work.check()?;
            Ok(scalar_value(num(pad_num::linalg::svd(&m))?.s.first().copied().unwrap_or(0.0), meta))
        }
        ("convolve", [a, b]) => convolve(work, a, b, false),
        ("convolve", [a, b, circular]) => convolve(work, a, b, circular.real_number()? == 1.0),
        _ => Err(super::arity(name)),
    }
}

/// 정사각 실수 행렬의 고유값과 고유벡터(열). 대칭이면 오름차순 실수(`eigen_sym`), 아니면 일반 고유분해(복소, 순서는 faer).
/// 고유값과 고유벡터가 같은 순서가 되도록 한 번의 분해에서 둘 다 꺼낸다.
fn spectrum(work: &Work<'_>, a: &Value) -> Result<(Vec<c64>, Mat<c64>, Meta), Value> {
    let (m, meta) = real_mat(work, a)?;
    work.check()?;
    let symmetric = m.nrows() == m.ncols() && (0..m.nrows()).all(|i| (0..i).all(|j| m[(i, j)] == m[(j, i)]));
    if symmetric {
        let (values, vecs) = num(pad_num::linalg::eigen_sym(&m))?;
        let n = m.nrows();
        Ok((values.into_iter().map(|x| c64::new(x, 0.0)).collect(), Mat::from_fn(n, n, |i, j| c64::new(vecs[(i, j)], 0.0)), meta))
    } else {
        let (values, vecs) = num(pad_num::linalg::eigen(&m))?;
        Ok((values, vecs, meta))
    }
}

/// 행 또는 열 벡터 → (원소, 단위, 행 벡터인가).
fn complex_vector(work: &Work<'_>, v: &Value) -> Result<(Vec<Complex64>, Meta, bool), Value> {
    let (m, meta) = complex_mat(work, v)?;
    if m.nrows() != 1 && m.ncols() != 1 {
        return Err(error("shape_error", "벡터(행 또는 열 하나)가 필요합니다"));
    }
    let n = m.nrows() * m.ncols();
    let mut out = buffer(n)?;
    out.extend((0..n).map(|k| if m.nrows() == 1 { m[(0, k)] } else { m[(k, 0)] }));
    Ok((out, meta, m.nrows() == 1 && m.ncols() > 1))
}

/// 벡터의 선형 합성곱 `c[k] = Σ a[i] b[k-i]`(길이 n+m-1), `circular` 이면 길이 max(n,m) 으로 영을 채운 원형 합성곱.
/// 원형에서 짧은 쪽을 영으로 채우는 규칙은 `[사용자 2026-11-09]`(Mathcad 도움말은 영 채움 방식만 말함). 결과 모양은 첫 인수를 따른다(행 벡터면 행).
fn convolve(work: &Work<'_>, a: &Value, b: &Value, circular: bool) -> Result<Value, Value> {
    let ((x, xm, row), (y, ym, _)) = (complex_vector(work, a)?, complex_vector(work, b)?);
    let len = if circular { x.len().max(y.len()) } else { x.len() + y.len() - 1 };
    if len > crate::value::MAX_ELEMENTS {
        return Err(resource_limit());
    }
    let mut out = buffer(len)?;
    for k in 0..len {
        work.tick()?;
        let mut s = Complex64::new(0.0, 0.0);
        for (i, xi) in x.iter().enumerate() {
            let j = if circular { (k + len - i) % len } else { k.wrapping_sub(i) };
            if let Some(yj) = y.get(j) {
                s += xi * yj;
            }
        }
        out.push(c64::new(s.re, s.im));
    }
    let meta = unit_result(xm.mul(&ym))?;
    let (rows, cols) = if row { (1, len) } else { (len, 1) };
    Ok(complex_mat_value(work, &Mat::from_fn(rows, cols, |i, j| out[i * cols + j]), meta))
}

/// `meta^(n * sign)`.
fn power(meta: &Meta, n: usize, sign: i32) -> Result<Meta, Value> {
    let n = i32::try_from(n).map_err(|_| resource_limit())?;
    n.checked_mul(sign)
        .ok_or_else(|| error("invalid_exponent", "단위 지수가 범위를 넘습니다"))
        .and_then(|k| unit_result(meta.pow(Ratio::from_integer(k))))
}
