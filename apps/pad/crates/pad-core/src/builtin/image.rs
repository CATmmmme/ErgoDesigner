//! 영상 함수(P5-IM1): pad-num `image` 연결 — 색 변환·필터·에지만. 영상은 행렬 값이다.
//! 색 영상은 Mathcad 포장 행렬처럼 R·G·B 세 판을 가로로 이은 `rows × 3n` 행렬, 회색조는 `rows × n`(식 출처는 pad-num `image`).
//! 이름은 Mathcad 도움말 규약을 따른다(`rgb_to_gray`·`gray_to_rgb`·`rgb_to_hsv`·`hsv_to_rgb`·`sobel`·`prewitt`·`roberts`·`canny`).
//! `medfilt`·`gaussfilt` 는 Mathcad 이름을 확인하지 못해 `[사용자 2026-11-09]`, 인수는 `medfilt(M, k)`(k 홀수 창)·`gaussfilt(M, σ)`·`canny(M, σ, low, high)` `[사용자 2026-11-09]`.
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_image_processing.html
//! 색 변환·canny 는 무차원 입력만(화소 0~255), 필터·기울기 에지는 입력 단위를 그대로 둔다. 취소는 호출 앞에서 한 번 확인한다.
use super::convert::{CancelBridge, mat_value, num, real_mat};
use crate::{
    Value,
    value::{Work, error},
};
use faer::Mat;
use pad_num::{Cancel, Result as NumResult, image};
use pad_units::Meta;

pub(super) const NAMES: &[&str] =
    &["rgb_to_gray", "gray_to_rgb", "rgb_to_hsv", "hsv_to_rgb", "sobel", "prewitt", "roberts", "canny", "medfilt", "gaussfilt"];

/// 색 변환·canny 용: 단위가 붙은 영상은 거부한다.
fn plain(work: &Work<'_>, v: &Value) -> Result<Mat<f64>, Value> {
    let (m, meta) = real_mat(work, v)?;
    if meta != Meta::default() {
        return Err(error("unit_mismatch", "영상 화소는 무차원이어야 합니다"));
    }
    Ok(m)
}

/// 정수 창 크기.
fn whole(v: &Value) -> Result<usize, Value> {
    let x = v.real_number()?;
    if x.fract() != 0.0 || !(1.0..=1e6).contains(&x) {
        return Err(error("domain_error", "창 크기는 1 이상의 정수여야 합니다"));
    }
    Ok(x as usize)
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    let bridge = CancelBridge::new();
    bridge.poll(work);
    let c: Cancel<'_> = bridge.token();
    let colour = |f: fn(&Mat<f64>) -> NumResult<Mat<f64>>, a: &Value| -> Result<Value, Value> {
        let m = plain(work, a)?;
        work.check()?;
        Ok(mat_value(work, &num(f(&m))?, Meta::default()))
    };
    let keep = |a: &Value, f: &dyn Fn(&Mat<f64>) -> NumResult<Mat<f64>>| -> Result<Value, Value> {
        let (m, meta) = real_mat(work, a)?;
        work.check()?;
        Ok(mat_value(work, &num(f(&m))?, meta))
    };
    match (name, args) {
        ("rgb_to_gray", [a]) => colour(image::rgb_to_gray, a),
        ("gray_to_rgb", [a]) => colour(image::gray_to_rgb, a),
        ("rgb_to_hsv", [a]) => colour(image::rgb_to_hsv, a),
        ("hsv_to_rgb", [a]) => colour(image::hsv_to_rgb, a),
        ("sobel", [a]) => keep(a, &|m| image::sobel(m, c)),
        ("prewitt", [a]) => keep(a, &|m| image::prewitt(m, c)),
        ("roberts", [a]) => keep(a, &|m| image::roberts(m, c)),
        ("medfilt", [a, k]) => {
            let k = whole(k)?;
            keep(a, &|m| image::median_filter(m, k, c))
        }
        ("gaussfilt", [a, s]) => {
            let s = s.real_number()?;
            keep(a, &|m| image::gaussian_filter(m, s, c))
        }
        ("canny", [a, s, lo, hi]) => {
            let (s, lo, hi) = (s.real_number()?, lo.real_number()?, hi.real_number()?);
            let m = plain(work, a)?;
            work.check()?;
            Ok(mat_value(work, &num(image::canny(&m, s, lo, hi, c))?, Meta::default()))
        }
        _ => Err(super::arity(name)),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::UnitTable;

    fn run(text: &str) -> Result<Value, Box<dyn std::error::Error>> {
        let source = pad_parse::parse(text, Kind::Fragment)?;
        Ok(evaluate(&source, &(), &UnitTable::builtin()).value)
    }
    fn entries(v: &Value) -> Vec<f64> {
        match v {
            Value::Matrix { data, .. } => data.iter().map(|z| z.re).collect(),
            _ => Vec::new(), // 행렬이 아니면 빈 목록 — 단언이 실패한다
        }
    }
    fn code(v: &Value) -> &str {
        match v {
            Value::Error { code, .. } => code,
            _ => "",
        }
    }

    #[test]
    fn golden_hsv_primaries_through_evaluator() -> Result<(), Box<dyn std::error::Error>> {
        // Mathcad 도움말: 빨강 (255,0,0)→(0,255,255), 초록→(120,255,255), 파랑→(240,255,255). 가로 이음 R|G|B.
        let hsv = run("rgb_to_hsv([255,0,0,0,255,0,0,0,255])")?;
        assert_eq!(entries(&hsv), [0.0, 120.0, 240.0, 255.0, 255.0, 255.0, 255.0, 255.0, 255.0]);
        Ok(())
    }

    #[test]
    fn regression_median_and_sobel_link() -> Result<(), Box<dyn std::error::Error>> {
        // 가운데 소금 하나는 3×3 중앙값으로 사라진다.
        let m = run("medfilt([10,10,10;10,255,10;10,10,10], 3)")?;
        assert!(entries(&m).iter().all(|&x| x == 10.0));
        // 단위는 보존: 5×5 계단 Sobel 400 m, 외곽 0.
        let e = run("sobel([0 m,0 m,0 m,100 m,100 m;0 m,0 m,0 m,100 m,100 m;0 m,0 m,0 m,100 m,100 m;0 m,0 m,0 m,100 m,100 m;0 m,0 m,0 m,100 m,100 m])")?;
        let Value::Matrix { meta, .. } = &e else { return Err(format!("{e:?}").into()) };
        assert_eq!(meta, &run("1 m").map(|v| if let Value::Quantity { meta, .. } = v { meta } else { Default::default() })?);
        assert_eq!(entries(&e)[7..9], [400.0, 400.0]);
        Ok(())
    }

    #[test]
    fn edge_errors_arity_shape_units() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(code(&run("rgb_to_gray([1,2])")?), "domain_error"); // 열이 3의 배수가 아님(채널 수 불일치)
        assert_eq!(code(&run("rgb_to_gray([1 m,2 m,3 m])")?), "unit_mismatch");
        assert_eq!(code(&run("medfilt([1,2;3,4], 2)")?), "domain_error"); // 짝수 창
        assert_eq!(code(&run("medfilt([1,2;3,4], 1.5)")?), "domain_error");
        assert_eq!(code(&run("gaussfilt([1,2;3,4], -1)")?), "domain_error");
        assert_eq!(code(&run("canny([1,2;3,4], 1, 5, 2)")?), "domain_error"); // low > high
        assert_eq!(code(&run("sobel([1,2;3,4], 3)")?), "arity_error");
        assert_eq!(code(&run("sobel(3)")?), "type_error"); // 영상 아님
        Ok(())
    }
}
