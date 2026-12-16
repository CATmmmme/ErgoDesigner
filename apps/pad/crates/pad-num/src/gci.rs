//! 격자 수렴 지수 GCI (W2-9) — OdysseySolver `orca_solver/convergence.py::richardson` 이식(우리 코드).
//!
//! Roache(1994) 방식: 마지막 세 격자(거침 f1, 중간 f2, 촘촘 f3, 격자 비 r = h2/h3 = h1/h2)로
//!   p = ln(|f2-f1|/|f3-f2|)/ln r,  f_ext = f3 + (f3-f2)/(r^p - 1),  GCI = Fs·|(f3-f2)/f3|/(r^p - 1),  Fs = 1.25.
//! 식 출처: NASA GRC 검증 튜토리얼 https://www.grc.nasa.gov/www/wind/valid/tutorial/spatconv.html.
//! 변화 방향이 바뀌면(진동) 차수·외삽 없이 범위를 Fs = 3 × 마지막 상대 변화로 둔다. 마지막 변화가 정확히 0 인데 앞 변화가 있었으면
//! `Stagnant` — 거짓 GCI 0 을 내지 않는다. GCI 는 "촘촘한 격자 값이 이 범위 안에 있을 것"이라는 추정이지 보증이 아니다.
//! 분류(`Method`)가 곧 결과의 일부라서 입력 부족·비정상도 오류가 아니라 `Method::Insufficient` 로 돌려준다(원본 동작 유지).

/// 세 격자로 차수를 잰 경우의 안전계수.
const FS_THREE: f64 = 1.25;
/// 차수를 못 잰 경우(진동·두 격자)의 안전계수.
const FS_TWO: f64 = 3.0;
/// 연속 격자 비가 같다고 보는 상대 허용(원본 0.02).
const RATIO_TOL: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Richardson,
    Oscillatory,
    Diverging,
    Stagnant,
    TwoGrid,
    Insufficient,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gci {
    pub method: Method,
    /// 격자 비 h2/h3.
    pub r: Option<f64>,
    /// 관측 차수 p.
    pub order: Option<f64>,
    /// 외삽값 f_ext.
    pub extrap: Option<f64>,
    /// GCI(촘촘한 값 기준 상대).
    pub gci: Option<f64>,
}

impl Gci {
    const INSUFFICIENT: Gci = Gci { method: Method::Insufficient, r: None, order: None, extrap: None, gci: None };

    fn stagnant(r: f64) -> Gci {
        Gci { method: Method::Stagnant, r: Some(r), order: None, extrap: None, gci: None }
    }
}

/// `values` (거친 → 촘촘한 순)과 같은 순서의 대표 격자 크기 `sizes` 로 Richardson 외삽·GCI.
pub fn richardson(values: &[f64], sizes: &[f64]) -> Gci {
    let n = values.len();
    if n < 2 || n != sizes.len() {
        return Gci::INSUFFICIENT;
    }
    let (f2, f3, h2, h3) = (values[n - 2], values[n - 1], sizes[n - 2], sizes[n - 1]);
    if ![f2, f3, h2, h3].iter().all(|v| v.is_finite()) || f3 == 0.0 || h3 <= 0.0 || h2 <= 0.0 {
        return Gci::INSUFFICIENT;
    }
    // 최대 크기 s 로 나눠 차분 — 유한한 값의 차가 넘쳐 차수 inf·GCI 0 이 되지 않게. r·p·GCI 는 배율과 무관.
    let f1 = if n >= 3 { values[n - 3] } else { f3 };
    let s = f2.abs().max(f3.abs()).max(if f1.is_finite() { f1.abs() } else { 0.0 });
    let g3 = f3 / s;
    let e23 = g3 - f2 / s;
    let r = h2 / h3;
    let two = Gci { method: Method::TwoGrid, r: Some(r), order: None, extrap: None, gci: Some(FS_TWO * (e23 / g3).abs()) };
    if n < 3 {
        return two;
    }
    let h1 = sizes[n - 3];
    let e12 = f2 / s - f1 / s;
    let r12 = h1 / h2;
    // 격자 비가 일정하지 않으면 차수를 내지 않는다.
    if !f1.is_finite() || !h1.is_finite() || h1 <= 0.0 || (r12 / r - 1.0).abs() > RATIO_TOL || r <= 1.0 {
        return two;
    }
    if f3 == f2 {
        if f2 != f1 {
            return Gci::stagnant(r); // 갑자기 멈춤 — 차수를 알 수 없다
        }
        return Gci { method: Method::Richardson, r: Some(r), order: None, extrap: Some(f3), gci: Some(0.0) }; // 세 값이 모두 같다
    }
    if e12 == 0.0 || (e12 > 0.0) != (e23 > 0.0) {
        return Gci { method: Method::Oscillatory, ..two };
    }
    let mut lr = (e12 / e23).abs().ln();
    // 차분비가 정규화 반올림 범위 안에서 1 이면 p = 0 — 0 에 가까운 r^p - 1 로 거대한 외삽을 내지 않는다.
    if lr.abs() <= 4.0 * f64::EPSILON * (1.0 / e12.abs() + 1.0 / e23.abs()) {
        lr = 0.0;
    }
    let p = lr / r.ln();
    if p <= 0.0 {
        return Gci { method: Method::Diverging, order: Some(p), ..two }; // 촘촘할수록 변화가 커짐 = 수렴 영역 밖
    }
    if p * r.ln() >= 700.0 {
        return Gci::stagnant(r); // r^p 넘침(e23 이 반올림 수준)
    }
    let rp = r.powf(p) - 1.0;
    let extrap = f3 + s * (e23 / rp);
    if !extrap.is_finite() {
        return Gci { method: Method::Insufficient, ..two };
    }
    Gci { method: Method::Richardson, r: Some(r), order: Some(p), extrap: Some(extrap), gci: Some(FS_THREE * (e23 / g3).abs() / rp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 정답: OdysseySolver tests/test_analytic.py::TestConvergenceAndValidation 의 값을 그대로.
    #[test]
    fn richardson_synthetic() {
        let f: Vec<f64> = [0.4, 0.2, 0.1].iter().map(|h| 1.0 + 0.3 * h * h).collect();
        let g = richardson(&f, &[0.4, 0.2, 0.1]);
        assert_eq!(g.method, Method::Richardson);
        assert!((g.order.unwrap() - 2.0).abs() < 1e-9);
        assert!((g.extrap.unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(richardson(&[1.0, 1.1, 1.05], &[4.0, 2.0, 1.0]).method, Method::Oscillatory);
        assert_eq!(richardson(&[1.0, 1.1, 1.3], &[4.0, 2.0, 1.0]).method, Method::Diverging);
        assert_eq!(richardson(&[1.0, 1.1], &[2.0, 1.0]).method, Method::TwoGrid);
        assert_eq!(richardson(&[1.0], &[1.0]).method, Method::Insufficient);
        assert_eq!(richardson(&[1.0, 1.1, 1.12], &[3.0, 2.0, 1.0]).method, Method::TwoGrid); // 격자 비 일정하지 않음
    }

    #[test]
    fn richardson_overflowing_differences() {
        // 차분이 넘쳐도 무차원 수열 [-1, 1, 1.5] 와 같은 결과. GCI = 1.25·(1/3)/3.
        let g = richardson(&[-1e308, 1e308, 1.5e308], &[1.0, 0.5, 0.25]);
        assert_eq!(g.method, Method::Richardson);
        assert!((g.order.unwrap() - 2.0).abs() < 1e-12);
        assert!((g.extrap.unwrap() / (1.5e308 / 9.0 * 10.0) - 1.0).abs() < 1e-12);
        assert!((g.gci.unwrap() - 1.25 * (1.0 / 3.0) / 3.0).abs() < 1e-12);
    }

    #[test]
    fn richardson_constant_difference_is_order_zero() {
        for v in [[3.0, 2.0, 1.0], [0.3, 0.2, 0.1], [1.0, 2.0, 3.0]] {
            let g = richardson(&v, &[4.0, 2.0, 1.0]);
            assert_eq!((g.method, g.order, g.extrap), (Method::Diverging, Some(0.0), None), "{v:?}");
        }
    }

    #[test]
    fn richardson_stagnant_and_bad_sizes() {
        let g = richardson(&[1.0, 1.1, 1.1], &[4.0, 2.0, 1.0]);
        assert_eq!((g.method, g.gci, g.extrap, g.order), (Method::Stagnant, None, None, None));
        let same = richardson(&[1.1, 1.1, 1.1], &[4.0, 2.0, 1.0]);
        assert_eq!((same.method, same.gci), (Method::Richardson, Some(0.0)));
        for sizes in [[4.0, 0.0, 1.0], [4.0, 2.0, 0.0], [0.0, 2.0, 1.0], [4.0, -2.0, 1.0], [4.0, 2.0, f64::INFINITY], [4.0, 2.0, f64::NAN]] {
            let g = richardson(&[1.0, 1.1, 1.3], &sizes);
            assert!(matches!(g.method, Method::Insufficient | Method::TwoGrid), "{sizes:?}");
            assert!(g.order.is_none());
        }
        assert_eq!(richardson(&[1.0, 1.1, 1.3], &[4.0, 2.0, 0.0]).method, Method::Insufficient);
        assert_eq!(richardson(&[1.0, 1.1, 1.3], &[4.0, 0.0, 1.0]).method, Method::Insufficient);
    }

    #[test]
    fn empty_and_mismatched() {
        assert_eq!(richardson(&[], &[]).method, Method::Insufficient);
        assert_eq!(richardson(&[1.0, 2.0, 3.0], &[1.0, 2.0]).method, Method::Insufficient);
        assert_eq!(richardson(&[1.0, 0.0], &[2.0, 1.0]).method, Method::Insufficient); // f3 = 0
    }
}
