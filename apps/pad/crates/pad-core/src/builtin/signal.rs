//! 보간·곡선 맞춤·변환·필터·웨이블릿 함수(W4-5 F3): pad-num `interp`·`fit`·`signal` 연결.
//!
//! Mathcad 이름·인수: `linterp(vx,vy,t)`, `line`·`intercept`·`slope`·`polyfit`, `loess`, `dft`·`idft`·`dftr`·`idftr`, `wave`·`iwave`
//! (https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_interpolation_and_prediction_functions.html ·
//! about_curve_fitting_functions.html · about_transform_and_filter_functions.html, 조회 2026-11-09).
//! FFT 규약은 note-0374(Mathcad `dft`): 정방향 비례 없음·지수 음수, 역방향 1/N·지수 양수, 길이 제한 없음. 폐기된 `fft`·`cfft` 는 두지 않는다.
//! 값 출처 `[사용자 2026-11-09]`(Mathcad 는 `cspline`+`interp` 두 단계라 직접 부르는 이름으로 정함): `splinterp`(자연 3차)·`bsplinterp`·`thiele`·`ratinterp`·
//! `movavg`·`firfilter`·`iirfilter` 의 이름과 인수 순서, `loess(vx,vy,span,t[,degree])` 기본 차수 2, `polyfit`·`line` 은 x 가 무차원일 때만 한 벡터로 낸다.
//! 사용자 함수를 인수로 받는 `linfit`·`genfit`·`expfit` 류는 F2 의 eval.rs 콜백이 생긴 뒤에 잇는다.
use super::convert::{CancelBridge, complex_mat, complex_vec_value, mat_value, num, real_vec, scalar_value, vec_value};
use super::stats::count;
use crate::{
    Value,
    value::{Work, buffer, error, unit_error, unit_result},
};
use faer::{Mat, c64};
use pad_num::{
    fit,
    interp::{self, BSpline, CubicSpline, Rational, Thiele},
    signal::{self, FftNorm, Wavelet},
};
use pad_units::{Meta, UnitError};

pub(super) const NAMES: &[&str] = &[
    "linterp", "splinterp", "bsplinterp", "thiele", "ratinterp", "line", "intercept", "slope", "polyfit", "loess", "dft", "idft", "dftr", "idftr",
    "movavg", "firfilter", "iirfilter", "wave", "iwave",
];

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    match (name, args) {
        ("linterp", [x, y, t]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            at(work, t, &xm, &ym, &|t| interp::linterp(&x, &y, t))
        }
        ("splinterp", [x, y, t]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            let s = num(CubicSpline::natural(&x, &y))?;
            at(work, t, &xm, &ym, &|t| Ok(s.eval(t)))
        }
        ("bsplinterp", [x, y, degree, t]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            let s = num(BSpline::interpolate(&x, &y, count(degree, "차수", 1.0)?))?;
            at(work, t, &xm, &ym, &|t| s.eval(t))
        }
        ("thiele", [x, y, t]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            let s = num(Thiele::new(&x, &y))?;
            at(work, t, &xm, &ym, &|t| s.eval(t))
        }
        ("ratinterp", [x, y, d, t]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            let s = num(Rational::new(&x, &y, count(d, "혼합 차수", 0.0)?))?;
            at(work, t, &xm, &ym, &|t| Ok(s.eval(t)))
        }
        ("loess", [x, y, span, t]) | ("loess", [x, y, span, t, _]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            let (span, degree) = (span.real_number()?, args.get(4).map_or(Ok(2), |d| count(d, "차수", 0.0))?);
            at(work, t, &xm, &ym, &|t| fit::loess_at(&x, &y, span, degree, t))
        }
        ("line", [x, y]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            if !xm.dim.is_dimensionless() {
                return Err(error("unit_mismatch", "line: x 에 단위가 있으면 절편과 기울기 단위가 달라 한 벡터로 못 냅니다 — intercept·slope 를 쓰세요"));
            }
            let (b0, b1) = num(fit::line(&x, &y))?;
            Ok(vec_value(work, &[b0, b1], ym))
        }
        ("intercept", [x, y]) => {
            let (x, y, _, ym) = xy(work, x, y)?;
            Ok(scalar_value(num(fit::line(&x, &y))?.0, ym))
        }
        ("slope", [x, y]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            Ok(scalar_value(num(fit::line(&x, &y))?.1, unit_result(ym.div(&xm))?))
        }
        ("polyfit", [x, y, n]) => {
            let (x, y, xm, ym) = xy(work, x, y)?;
            if !xm.dim.is_dimensionless() {
                return Err(error("unit_mismatch", "polyfit: x 가 무차원이어야 합니다(항마다 단위가 달라 한 벡터로 못 냄)"));
            }
            Ok(vec_value(work, &num(fit::polyfit(&x, &y, count(n, "차수", 0.0)?))?, ym))
        }
        ("dft" | "idft", [v]) => {
            let (z, meta) = cvec(work, v)?;
            work.check()?;
            let out = num(if name == "dft" { signal::fft(&z, FftNorm::Backward) } else { signal::ifft(&z, FftNorm::Backward) })?;
            Ok(complex_vec_value(work, &out, meta))
        }
        ("dftr", [v]) => {
            let (x, meta) = real_vec(work, v)?;
            work.check()?;
            Ok(complex_vec_value(work, &num(signal::dftr(&x))?, meta))
        }
        ("idftr", [v]) => {
            let (z, meta) = cvec(work, v)?;
            work.check()?;
            Ok(vec_value(work, &num(signal::idftr(&z))?, meta))
        }
        ("movavg", [v, w]) => {
            let (x, meta) = real_vec(work, v)?;
            work.check()?;
            Ok(vec_value(work, &num(signal::moving_average(&x, count(w, "창 길이", 1.0)?))?, meta))
        }
        ("firfilter", [v, h]) => {
            let ((x, meta), h) = (real_vec(work, v)?, dimless_vec(work, h)?);
            let bridge = CancelBridge::new();
            work.check()?;
            Ok(vec_value(work, &num(signal::fir_filter(&x, &h, bridge.token()))?, meta))
        }
        ("iirfilter", [v, b, a]) => {
            let ((x, meta), b, a) = (real_vec(work, v)?, dimless_vec(work, b)?, dimless_vec(work, a)?);
            let bridge = CancelBridge::new();
            work.check()?;
            Ok(vec_value(work, &num(signal::iir_filter(&x, &b, &a, bridge.token()))?, meta))
        }
        ("wave" | "iwave", [v]) => {
            let (x, meta) = real_vec(work, v)?;
            work.check()?;
            Ok(vec_value(work, &num(if name == "wave" { signal::wave(&x, Wavelet::Db4) } else { signal::iwave(&x, Wavelet::Db4) })?, meta))
        }
        _ => Err(super::arity(name)),
    }
}

/// 같은 길이일 필요는 pad-num 이 검사한다. 단위는 (x, y) 각각.
fn xy(work: &Work<'_>, x: &Value, y: &Value) -> Result<(Vec<f64>, Vec<f64>, Meta, Meta), Value> {
    let ((x, xm), (y, ym)) = (real_vec(work, x)?, real_vec(work, y)?);
    Ok((x, y, xm, ym))
}

/// 무차원 실수 벡터(필터 계수용).
fn dimless_vec(work: &Work<'_>, v: &Value) -> Result<Vec<f64>, Value> {
    let (x, meta) = real_vec(work, v)?;
    if !meta.dim.is_dimensionless() {
        return Err(unit_error(UnitError::DimensionMismatch));
    }
    Ok(x)
}

/// 복소 벡터(행 또는 열 하나) → (원소, 단위).
fn cvec(work: &Work<'_>, v: &Value) -> Result<(Vec<c64>, Meta), Value> {
    let (m, meta) = complex_mat(work, v)?;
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

/// `t`(스칼라 또는 행렬 원소별)에서 `f` 를 계산한다. t 는 x 와 단위가 호환이어야 하고 결과 단위는 y 의 것이다.
fn at(work: &Work<'_>, t: &Value, xm: &Meta, ym: &Meta, f: &dyn Fn(f64) -> pad_num::Result<f64>) -> Result<Value, Value> {
    if matches!(t, Value::Matrix { .. }) {
        let (m, tm) = super::convert::real_mat(work, t)?;
        unit_result(xm.compare(&tm))?;
        let mut vals = buffer(m.nrows() * m.ncols())?;
        for i in 0..m.nrows() {
            for j in 0..m.ncols() {
                work.tick()?;
                vals.push(num(f(m[(i, j)]))?);
            }
        }
        let cols = m.ncols();
        return Ok(mat_value(work, &Mat::from_fn(m.nrows(), cols, |i, j| vals[i * cols + j]), ym.clone()));
    }
    let (tv, tm) = t.real()?;
    unit_result(xm.compare(&tm))?;
    Ok(scalar_value(num(f(tv))?, ym.clone()))
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::UnitTable;

    fn run(text: &str) -> Value {
        match pad_parse::parse(text, Kind::Fragment) {
            Ok(source) => evaluate(&source, &(), &UnitTable::builtin()).value,
            Err(e) => Value::Error { code: "parse".into(), msg: e.to_string(), origin: None },
        }
    }

    fn real(text: &str) -> f64 {
        match run(text) {
            Value::Quantity { v, .. } => v,
            _ => f64::NAN,
        }
    }

    fn entries(text: &str) -> Vec<f64> {
        match run(text) {
            Value::Matrix { data, .. } => data.iter().map(|z| z.re).collect(),
            _ => Vec::new(),
        }
    }

    fn imag(text: &str) -> Vec<f64> {
        match run(text) {
            Value::Matrix { data, .. } => data.iter().map(|z| z.im).collect(),
            _ => Vec::new(),
        }
    }

    fn code(text: &str) -> String {
        match run(text) {
            Value::Error { code, .. } => code,
            other => format!("오류 아님 {other:?}"),
        }
    }

    /// 스칼라·행렬 결과가 단위(무차원 아님)를 가졌는지.
    fn has_unit(text: &str) -> bool {
        match run(text) {
            Value::Quantity { meta, .. } | Value::Matrix { meta, .. } => !meta.dim.is_dimensionless(),
            _ => false,
        }
    }

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "{a} vs {b}");
    }

    #[test]
    fn golden_interpolation_hand_values() {
        // 손 계산: (0,0),(1,1),(2,4) 선형 t=1.5 → 2.5, 범위 밖 t=3 은 끝 직선 연장 → 7.
        close(real("linterp([0,1,2],[0,1,4],1.5)"), 2.5, 1e-15);
        close(real("linterp([0,1,2],[0,1,4],3)"), 7.0, 1e-15);
        // 자연 3차 스플라인은 직선 자료를 그대로 재현(2계 도함수 0), 점 3개 y=x² 는 노드를 지난다.
        close(real("splinterp([0,1,2,3],[1,3,5,7],1.5)"), 4.0, 1e-13);
        close(real("splinterp([0,1,2],[0,1,4],1)"), 1.0, 1e-14);
        // B-스플라인 3차 보간은 노드 통과, Thiele 은 1/(1+x²)(유리 함수)를 5점으로 정확히 재현할 수 있다.
        close(real("bsplinterp([0,1,2,3,4],[0,1,4,9,16],3,2)"), 4.0, 1e-12);
        close(real("thiele([0,1,2,3],[1,0.5,0.2,0.1],2)"), 0.2, 1e-13);
        // Floater-Hormann d=n 은 다항식 보간: y=x² 를 정확히 재현.
        close(real("ratinterp([0,1,2],[0,1,4],2,1.5)"), 2.25, 1e-12);
        // loess 차수 1, 전 구간 span=1 이면 직선 자료를 그대로(가중 최소제곱 직선).
        close(real("loess([0,1,2,3,4],[1,3,5,7,9],1,2.5,1)"), 6.0, 1e-9);
    }

    #[test]
    fn regression_interpolation_units_and_vector_t() {
        close(real("linterp([0 m,2 m],[0 N,10 N],1 m)/1 N"), 5.0, 1e-15);
        assert!(has_unit("linterp([0 m,2 m],[0 N,10 N],1 m)"));
        assert_eq!(code("linterp([0 m,2 m],[0 N,10 N],1 s)"), "unit_mismatch");
        let v = entries("linterp([0,1,2],[0,1,4],[0.5,1.5])");
        close(v[0], 0.5, 1e-15);
        close(v[1], 2.5, 1e-15);
    }

    #[test]
    fn edge_interpolation_errors() {
        assert_eq!(code("linterp([0,1],[0,1,2],0.5)"), "domain_error");
        assert_eq!(code("linterp([1,0],[0,1],0.5)"), "domain_error"); // x 가 증가하지 않음
        assert_eq!(code("linterp([0],[0],0.5)"), "domain_error");
        assert_eq!(code("bsplinterp([0,1],[0,1],3,0.5)"), "domain_error");
        assert_eq!(code("loess([0,1,2],[0,1,2],0,1)"), "domain_error");
    }

    #[test]
    fn golden_fit_least_squares() {
        // pad-num 시험과 같은 손 계산: (0,0),(1,0),(2,3) → 절편 -0.5, 기울기 1.5.
        let l = entries("line([0,1,2],[0,0,3])");
        close(l[0], -0.5, 1e-12);
        close(l[1], 1.5, 1e-12);
        close(real("intercept([0,1,2],[0,0,3])"), -0.5, 1e-12);
        close(real("slope([0,1,2],[0,0,3])"), 1.5, 1e-12);
        // y=1+x² 를 2차로 맞추면 [1,0,1].
        let c = entries("polyfit([0,1,2,3],[1,2,5,10],2)");
        for (g, w) in c.iter().zip([1.0, 0.0, 1.0]) {
            close(*g, w, 1e-10);
        }
    }

    #[test]
    fn regression_fit_units() {
        close(real("slope([0 s,1 s,2 s],[0 m,1 m,2 m])/(1 m/1 s)"), 1.0, 1e-12); // 단위 m/s
        assert!(has_unit("slope([0 s,1 s,2 s],[0 m,1 m,2 m])"));
        assert_eq!(code("line([0 s,1 s],[0 m,1 m])"), "unit_mismatch");
        assert_eq!(code("polyfit([0 s,1 s,2 s],[0,1,4],1)"), "unit_mismatch");
        assert_eq!(code("polyfit([0,1],[0,1],2)"), "domain_error"); // 2차에는 점 3개 필요
        assert_eq!(code("slope([1,1,1],[1,2,3])"), "singular");
    }

    #[test]
    fn golden_dft_conventions() {
        // Mathcad dft: 정방향 비례 없음 → dft([1,2,3,4]) = [10, -2+2i, -2, -2-2i] (손 계산), 역은 1/N.
        let re = entries("dft([1,2,3,4])");
        let im = imag("dft([1,2,3,4])");
        for (g, w) in re.iter().zip([10.0, -2.0, -2.0, -2.0]) {
            close(*g, w, 1e-13);
        }
        for (g, w) in im.iter().zip([0.0, 2.0, 0.0, -2.0]) {
            close(*g, w, 1e-13);
        }
        for (g, w) in entries("idft(dft([1,2,3,4]))").iter().zip([1.0, 2.0, 3.0, 4.0]) {
            close(*g, w, 1e-13);
        }
        // 길이 제한 없음: 길이 3.
        close(entries("dft([1,1,1])")[0], 3.0, 1e-13);
        // dftr 은 앞쪽 N/2+1 개, idftr 로 되돌린다.
        assert_eq!(entries("dftr([1,2,3,4])").len(), 3);
        for (g, w) in entries("idftr(dftr([1,2,3,4]))").iter().zip([1.0, 2.0, 3.0, 4.0]) {
            close(*g, w, 1e-13);
        }
    }

    #[test]
    fn edge_transform_errors_and_units() {
        assert_eq!(code("dftr([1,2,3])"), "domain_error"); // 홀수 길이
        assert_eq!(code("dft([1,2;3,4])"), "shape_error");
        assert_eq!(code("idftr([1])"), "domain_error");
        assert!(has_unit("dft([1 m,2 m])")); // 선형 변환이라 단위가 그대로
    }

    #[test]
    fn golden_filters_and_wavelets() {
        // 이동 평균(valid): [1,2,3,4] 창 2 → [1.5,2.5,3.5].
        assert_eq!(entries("movavg([1,2,3,4],2)"), [1.5, 2.5, 3.5]);
        // FIR [0.5,0.5] 처음 상태 0: [1,3,5,7] → [0.5,2,4,6].
        assert_eq!(entries("firfilter([1,3,5,7],[0.5,0.5])"), [0.5, 2.0, 4.0, 6.0]);
        // IIR 지수 평활 α=0.5: y0=0.5x0, y1=0.5x1+0.5y0 — 계단 입력 [1,1,1] → [0.5,0.75,0.875].
        assert_eq!(entries("iirfilter([1,1,1],[0.5],[1,-0.5])"), [0.5, 0.75, 0.875]);
        // Daubechies 4: 왕복 복원, 에너지 보존(직교 변환).
        let x = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0];
        let w = entries("wave([1,2,3,4,5,6,7,8])");
        close(w.iter().map(|v| v * v).sum::<f64>(), x.iter().map(|v| v * v).sum::<f64>(), 1e-10);
        for (g, want) in entries("iwave(wave([1,2,3,4,5,6,7,8]))").iter().zip(x) {
            close(*g, want, 1e-12);
        }
    }

    #[test]
    fn edge_filter_and_wavelet_errors() {
        assert_eq!(code("movavg([1,2],3)"), "domain_error");
        assert_eq!(code("iirfilter([1,2],[1],[0])"), "domain_error");
        assert_eq!(code("firfilter([1,2],[1 m])"), "unit_mismatch");
        assert_eq!(code("wave([1,2,3])"), "domain_error"); // 2의 거듭제곱이 아님
    }
}
