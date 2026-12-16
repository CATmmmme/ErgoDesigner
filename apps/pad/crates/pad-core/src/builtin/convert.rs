//! 함수 연결 계약(F1): pad-num ↔ Value 변환. 분류 파일은 pad-num 을 부를 때 이 파일만 거친다.
//!
//! - 단위: 값은 이미 SI 로 보관되므로 "단위 떼기" = 수치만 꺼내고 [`Meta`] 를 따로 쥐는 것, "붙이기" = 결과에 맞는 [`Meta`] 를 얹는 것이다.
//!   결과 단위는 호출하는 쪽이 정한다(예: det 는 단위^n, lsolve 는 b 단위 / A 단위).
//! - 행렬: `Value::Matrix`(행 우선, 원소 복소) ↔ `faer::Mat<f64>`/`Mat<c64>`. 실수 입력에 허수부가 있으면 `type_error`.
//! - 오류: [`NumError`] 네 종류를 오류 값 code 로(설계 3.5 — 미수렴은 값이 아니라 오류).
//! - 취소: 환경의 `cancelled()` 를 [`CancelBridge`] 로 pad-num [`Cancel`] 토큰에 옮긴다. 콜백이 있는 함수는 [`Callback`] 이 호출마다 옮긴다.

use super::call;
use crate::{
    Function, Value,
    value::{Work, buffer, error, numeric},
};
use faer::{Mat, c64};
use num_complex::Complex64;
use pad_num::{Cancel, NumError};
use pad_units::Meta;
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, Ordering},
};

/// 행렬 값의 모양과 수치 검사(`matrix::view`)를 거친 입력을 `(rows, cols, 원소, 단위)` 로 푼다.
fn parts(work: &Work<'_>, v: &Value) -> Result<(usize, usize, Vec<Complex64>, Meta), Value> {
    let m = crate::matrix::view(work, v)?;
    Ok((m.rows, m.cols, m.data.to_vec(), m.meta.clone()))
}

/// 실수 행렬 → (`Mat<f64>`, 단위). 허수부가 있으면 `type_error`.
pub(super) fn real_mat(work: &Work<'_>, v: &Value) -> Result<(Mat<f64>, Meta), Value> {
    let (rows, cols, data, meta) = parts(work, v)?;
    if data.iter().any(|z| z.im != 0.0) {
        return Err(error("type_error", "실수 행렬이 필요합니다"));
    }
    Ok((Mat::from_fn(rows, cols, |i, j| data[i * cols + j].re), meta))
}

/// 복소 행렬 → (`Mat<c64>`, 단위). `c64` 는 `num_complex::Complex<f64>` 와 같은 형이다.
pub(super) fn complex_mat(work: &Work<'_>, v: &Value) -> Result<(Mat<c64>, Meta), Value> {
    let (rows, cols, data, meta) = parts(work, v)?;
    Ok((Mat::from_fn(rows, cols, |i, j| data[i * cols + j]), meta))
}

/// 행 또는 열 벡터(한 변이 1인 행렬) → (`Vec<f64>`, 단위).
pub(super) fn real_vec(work: &Work<'_>, v: &Value) -> Result<(Vec<f64>, Meta), Value> {
    let (m, meta) = real_mat(work, v)?;
    if m.nrows() != 1 && m.ncols() != 1 {
        return Err(error("shape_error", "벡터(행 또는 열 하나)가 필요합니다"));
    }
    let n = m.nrows() * m.ncols();
    let mut out = buffer(n)?;
    for k in 0..n {
        out.push(if m.nrows() == 1 { m[(0, k)] } else { m[(k, 0)] });
    }
    Ok((out, meta))
}

fn build(
    work: &Work<'_>,
    rows: usize,
    cols: usize,
    meta: Meta,
    at: impl Fn(usize, usize) -> Complex64,
) -> Value {
    let Some(size) = rows.checked_mul(cols) else {
        return crate::value::resource_limit();
    };
    let mut data = match buffer(size) {
        Ok(d) => d,
        Err(e) => return e,
    };
    for i in 0..rows {
        for j in 0..cols {
            if let Err(e) = work.tick() {
                return e;
            }
            data.push(at(i, j));
        }
    }
    // checked: 모양(빈 행렬 거부)·유한성·단위 값 검사.
    Value::Matrix { rows, cols, data: data.into(), meta, validity: crate::Validity::Complete }.checked(work)
}

/// `Mat<f64>` + 단위 → 행렬 값.
pub(super) fn mat_value(work: &Work<'_>, m: &Mat<f64>, meta: Meta) -> Value {
    build(work, m.nrows(), m.ncols(), meta, |i, j| Complex64::new(m[(i, j)], 0.0))
}

/// `Mat<c64>` + 단위 → 행렬 값.
pub(super) fn complex_mat_value(work: &Work<'_>, m: &Mat<c64>, meta: Meta) -> Value {
    build(work, m.nrows(), m.ncols(), meta, |i, j| m[(i, j)])
}

/// 실수 벡터 + 단위 → 열벡터 값(n×1).
pub(super) fn vec_value(work: &Work<'_>, v: &[f64], meta: Meta) -> Value {
    build(work, v.len(), 1, meta, |i, _| Complex64::new(v[i], 0.0))
}

/// 복소 벡터 + 단위 → 열벡터 값(n×1).
pub(super) fn complex_vec_value(work: &Work<'_>, v: &[c64], meta: Meta) -> Value {
    build(work, v.len(), 1, meta, |i, _| v[i])
}

/// 스칼라 + 단위 → 값(유한성·단위 값 검사 포함).
pub(super) fn scalar_value(v: f64, meta: Meta) -> Value {
    numeric(Complex64::new(v, 0.0), meta)
}

/// [`NumError`] 네 종류 → 오류 값. code 이름은 `[사용자 2026-11-09]`(domain_error 만 기존 P1 이름).
pub(super) fn num_error(e: NumError) -> Value {
    match e {
        NumError::Domain(_) => error("domain_error", e.to_string()),
        NumError::Singular(_) => error("singular", e.to_string()),
        NumError::NoConvergence { .. } => error("no_convergence", e.to_string()),
        // Work::check 와 같은 code·문장.
        NumError::Cancelled => error("cancelled", "계산이 취소되었습니다"),
    }
}

/// pad-num 결과 → `Result<T, 오류 값>`(`?` 로 이어 쓰는 자리용).
pub(super) fn num<T>(r: pad_num::Result<T>) -> Result<T, Value> {
    r.map_err(num_error)
}

/// 환경 취소 → pad-num 취소 토큰. 환경은 `cancelled()` 를 묻는 방식이고 pad-num 은 `AtomicBool` 을 읽으므로,
/// 패드 쪽이 [`poll`](Self::poll) 로 환경을 읽어 깃발에 옮긴다. 콜백 없는 단발 호출(faer 분해)은 호출 앞에서 `work.check()?` 로 충분하다.
pub(super) struct CancelBridge(AtomicBool);

impl CancelBridge {
    pub(super) fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// 환경이 취소를 알리면 깃발을 세운다.
    pub(super) fn poll(&self, work: &Work<'_>) {
        if work.check().is_err() {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    /// pad-num 함수에 넘길 토큰.
    pub(super) fn token(&self) -> Cancel<'_> {
        Cancel::new(&self.0)
    }
}

/// 함수 값 인자(내장·사용자 정의)를 `&[Value] -> Value` 로 바꾼다. 내장은 바로 부르고 사용자 함수는 [`Work::apply`] 로 평가 기계를 다시 든다.
pub(super) fn func_value<'w>(
    work: &'w Work<'_>,
    f: &'w Value,
    origin: &'w Value,
) -> Result<impl Fn(&[Value]) -> Value + 'w, Value> {
    let Value::Function(fun) = f else {
        return Err(error("type_error", "함수 값이 필요합니다"));
    };
    Ok(move |xs: &[Value]| match fun {
        Function::Builtin(name) => call(work, name, xs, origin),
        Function::User(_) => work.apply(fun, xs.to_vec()),
    })
}

/// 피호출 함수 `f(Value) -> Value` 를 pad-num 의 `f64 -> f64` 로 바꾼다(root·integrate·derivative 의 피호출 함수, F2).
/// 입력은 `x_meta` 단위의 실수, 출력은 실수 하나이고 단위(`y_meta`)는 첫 호출이 정하며 이후 호출은 같은 차원이어야 한다.
/// 콜백 안에서 난 오류 값은 그대로 보관했다가 [`finish`](Self::finish) 가 돌려준다(pad-num 의 [`NumError`] 로는 오류 code 가 사라지기 때문).
/// 함수 값 인자는 [`func_value`], 식 본문(`root(f(x), x, a, b)`)은 eval.rs 가 만든 닫힘을 `f` 로 넘긴다 — F3·F4 도 같은 모양을 쓴다.
pub(super) struct Callback<'w, 'e> {
    work: &'w Work<'e>,
    f: &'w dyn Fn(&[Value]) -> Value,
    x_meta: Meta,
    y_meta: RefCell<Option<Meta>>,
    bridge: CancelBridge,
    err: RefCell<Option<Value>>,
}

impl<'w, 'e> Callback<'w, 'e> {
    pub(super) fn new(work: &'w Work<'e>, f: &'w dyn Fn(&[Value]) -> Value, x_meta: Meta) -> Self {
        Self { work, f, x_meta, y_meta: RefCell::new(None), bridge: CancelBridge::new(), err: RefCell::new(None) }
    }

    pub(super) fn token(&self) -> Cancel<'_> {
        self.bridge.token()
    }

    /// 지금까지 본 출력 단위(호출이 없었으면 무차원).
    pub(super) fn y_meta(&self) -> Meta {
        self.y_meta.borrow().clone().unwrap_or_default()
    }

    fn fail(&self, e: Value) -> NumError {
        *self.err.borrow_mut() = Some(e);
        NumError::Domain("함수 값 오류".into())
    }

    /// `Result` 를 돌려주는 pad-num 피적분 함수 자리용.
    pub(super) fn at(&self, x: f64) -> pad_num::Result<f64> {
        self.bridge.poll(self.work);
        if self.err.borrow().is_some() {
            return Err(NumError::Domain("앞선 함수 값 오류".into()));
        }
        let (y, meta) = (self.f)(&[scalar_value(x, self.x_meta.clone())]).real().map_err(|e| self.fail(e))?;
        let mut first = self.y_meta.borrow_mut();
        match first.as_ref() {
            None => *first = Some(meta),
            Some(m) if m.dim != meta.dim => {
                return Err(self.fail(error("unit_mismatch", "함수 값의 단위가 호출마다 다릅니다")));
            }
            Some(_) => {}
        }
        Ok(y)
    }

    /// `f64` 를 돌려주는 pad-num 근 찾기 자리용. 오류면 NaN 을 돌려 pad-num 이 곧 Domain 으로 끝내게 한다.
    pub(super) fn at_or_nan(&self, x: f64) -> f64 {
        self.at(x).unwrap_or(f64::NAN)
    }

    /// pad-num 결과를 오류 값으로. 콜백 안에서 난 오류가 있으면 그것이 먼저다.
    pub(super) fn finish<T>(&self, r: pad_num::Result<T>) -> Result<T, Value> {
        if let Some(e) = self.err.borrow_mut().take() {
            return Err(e);
        }
        num(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Environment;
    use pad_parse::Name;
    use pad_units::{Axis, Dim};
    use std::sync::atomic::AtomicUsize;

    fn matrix(rows: usize, cols: usize, re: &[f64], meta: Meta) -> Value {
        let data = re.iter().map(|&r| Complex64::new(r, 0.0)).collect::<Vec<_>>();
        Value::Matrix { rows, cols, data: data.into(), meta, validity: crate::Validity::Complete }
    }

    fn metre() -> Meta {
        Meta { dim: Dim::base(Axis::Length), ..Meta::default() }
    }

    fn code(v: &Value) -> &str {
        match v {
            Value::Error { code, .. } => code,
            _ => "",
        }
    }

    fn err<T>(r: Result<T, Value>) -> Value {
        r.err().unwrap_or(Value::Bool(true))
    }

    #[test]
    fn matrix_with_unit_round_trips_through_faer() -> Result<(), Value> {
        let work = Work::new(&());
        let v = matrix(2, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], metre());
        let (m, meta) = real_mat(&work, &v)?;
        assert_eq!((m.nrows(), m.ncols()), (2, 3));
        assert_eq!((m[(0, 2)], m[(1, 0)]), (3.0, 4.0)); // 행 우선 -> faer (i, j)
        assert_eq!(meta, metre());
        assert_eq!(mat_value(&work, &m, meta), v);
        Ok(())
    }

    #[test]
    fn complex_matrix_and_vectors_round_trip() -> Result<(), Value> {
        let work = Work::new(&());
        let data = vec![Complex64::new(1.0, 2.0), Complex64::new(0.0, -1.0)];
        let v = Value::Matrix { rows: 2, cols: 1, data: data.clone().into(), meta: Meta::default(), validity: crate::Validity::Complete };
        assert_eq!(code(&err(real_mat(&work, &v))), "type_error");
        let (m, meta) = complex_mat(&work, &v)?;
        assert_eq!(complex_mat_value(&work, &m, meta.clone()), v);
        assert_eq!(complex_vec_value(&work, &data, meta), v);
        // 행 벡터도 받는다.
        let (x, _) = real_vec(&work, &matrix(1, 3, &[1.0, 2.0, 3.0], Meta::default()))?;
        assert_eq!(x, [1.0, 2.0, 3.0]);
        assert!(real_vec(&work, &matrix(2, 2, &[1.0; 4], Meta::default())).is_err());
        Ok(())
    }

    #[test]
    fn bad_shapes_and_non_matrix_become_error_values() {
        let work = Work::new(&());
        assert_eq!(code(&mat_value(&work, &Mat::<f64>::zeros(0, 3), Meta::default())), "shape_error");
        assert_eq!(code(&vec_value(&work, &[f64::NAN], Meta::default())), "non_finite");
        assert_eq!(code(&err(real_mat(&work, &Value::number(1.0)))), "type_error");
    }

    #[test]
    fn num_error_has_four_codes() {
        let codes = [
            NumError::Domain("x".into()),
            NumError::Singular("x".into()),
            NumError::NoConvergence { iterations: 3, residual: 0.5 },
            NumError::Cancelled,
        ]
        .map(|e| code(&num_error(e)).to_owned());
        assert_eq!(codes, ["domain_error", "singular", "no_convergence", "cancelled"]);
    }

    struct CancelAfter(AtomicUsize);
    impl Environment for CancelAfter {
        fn lookup(&self, _: &Name) -> Option<Value> {
            None
        }
        fn cancelled(&self) -> bool {
            self.0.fetch_add(1, Ordering::Relaxed) >= 5
        }
    }

    #[test]
    fn cancel_bridge_carries_environment_cancel_to_pad_num() {
        let env = CancelAfter(AtomicUsize::new(0));
        let work = Work::new(&env);
        let bridge = CancelBridge::new();
        for _ in 0..5 {
            bridge.poll(&work);
            assert!(bridge.token().check().is_ok());
        }
        bridge.poll(&work);
        assert_eq!(bridge.token().check(), Err(NumError::Cancelled));
        assert_eq!(code(&err(num(bridge.token().check()))), "cancelled");
    }

    #[test]
    fn callback_keeps_inner_error_code_and_fixes_output_unit() -> Result<(), Value> {
        let work = Work::new(&());
        let origin = Value::number(0.0);
        let ln = Value::Function(Function::Builtin("ln".into()));
        let f = func_value(&work, &ln, &origin)?;
        let cb = Callback::new(&work, &f, Meta::default());
        assert!(cb.at(std::f64::consts::E).is_ok_and(|y| (y - 1.0).abs() < 1e-15));
        assert!(cb.at(0.0).is_err()); // ln(0) -> domain_error
        assert_eq!(code(&err(cb.finish::<f64>(Ok(1.0)))), "domain_error");
        assert!(func_value(&work, &Value::number(1.0), &origin).is_err());
        // 단위 있는 입력은 SI 값으로 들어가고, 출력 단위는 첫 호출이 정한다.
        let g = |xs: &[Value]| xs[0].clone();
        let cb = Callback::new(&work, &g, metre());
        assert_eq!(cb.at(2.0).ok(), Some(2.0));
        assert_eq!(cb.y_meta(), metre());
        // 사용자 함수는 평가기 밖(units 없음)에서는 부를 수 없다.
        let user = Value::Function(Function::User(std::sync::Arc::new(crate::UserFunction {
            params: vec![],
            body: pad_parse::Rhs::Expr(pad_parse::Expr::Num("1".into())),
        })));
        assert_eq!(code(&func_value(&work, &user, &origin)?(&[Value::number(1.0)])), "unsupported");
        Ok(())
    }
}
