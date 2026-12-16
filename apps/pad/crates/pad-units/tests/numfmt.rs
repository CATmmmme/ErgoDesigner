//! 결과 서식(W6-5 P2-X7a). 정답은 손으로 낸 글(구현값이 아님): 유효숫자·과학·공학 표기는 십진 반올림의 정의대로,
//! 분수는 π 의 연분수 수렴분수(3, 22/7, 333/106, 355/113, 103993/33102 — 표준 수론 사실)로 정한다.
use pad_units::{Notation, ResultFormat, format_number};

fn f(notation: Notation, digits: usize) -> ResultFormat {
    ResultFormat { notation, digits, ..ResultFormat::default() }
}
fn t(x: f64, fmt: &ResultFormat) -> String {
    format_number(x, fmt).unwrap_or_else(|| "<none>".into())
}

#[test]
fn golden_significant_digits() {
    let s3 = f(Notation::Sig, 3);
    assert_eq!(t(123.456, &s3), "123");
    assert_eq!(t(0.000123456, &s3), "0.000123");
    assert_eq!(t(1234.5, &s3), "1.23e3"); // 평문이면 1230 으로 유효숫자가 모호해진다
    assert_eq!(t(1e-10, &s3), "1.00e-10");
    assert_eq!(t(1.5, &f(Notation::Sig, 4)), "1.500"); // 끝 0 유지
    assert_eq!(t(-2.5, &f(Notation::Sig, 2)), "-2.5");
}

#[test]
fn golden_scientific_and_engineering() {
    assert_eq!(t(12345.6789, &f(Notation::Sci, 6)), "1.23457e4");
    assert_eq!(t(-0.00123, &f(Notation::Sci, 3)), "-1.23e-3");
    assert_eq!(t(12345.6789, &f(Notation::Eng, 4)), "12.35e3");
    assert_eq!(t(0.000123, &f(Notation::Eng, 3)), "123e-6"); // 음의 지수도 3 의 배수로
    assert_eq!(t(500.0, &f(Notation::Eng, 1)), "500e0"); // 자릿수보다 이동이 크면 0 으로 채움
    assert_eq!(t(999_999.0, &f(Notation::Eng, 3)), "1.00e6"); // 반올림 올림수가 지수를 넘김
}

#[test]
fn golden_fixed() {
    let d2 = f(Notation::Fixed, 2);
    assert_eq!(t(1.23456, &d2), "1.23");
    assert_eq!(t(-0.001, &d2), "0.00"); // 반올림해 0 이 된 음수는 부호를 뗀다
    assert_eq!(t(1e22, &d2), "1.00e22"); // 수백 자리 전개 대신 과학 표기
}

#[test]
fn golden_fraction() {
    let fr = f(Notation::Fraction, 6);
    assert_eq!(t(0.75, &fr), "3/4");
    assert_eq!(t(1.0 / 3.0, &fr), "1/3");
    assert_eq!(t(-2.5, &fr), "-5/2");
    assert_eq!(t(3.0, &fr), "3");
    assert_eq!(t(0.0, &fr), "0");
    assert_eq!(t(std::f64::consts::PI, &fr), "<none>"); // 355/113 은 1e-9 밖, 다음 수렴분수는 분모 상한 초과
    assert_eq!(t(355.0 / 113.0, &fr), "355/113"); // 분모 113 은 상한 안, 자기 값과 일치
    let small = ResultFormat { max_den: 100, ..fr };
    assert_eq!(t(355.0 / 113.0, &small), "<none>"); // 상한 밖
    assert_eq!(t(1e13, &fr), "<none>");
}

#[test]
fn golden_radix() {
    let r = |base| ResultFormat { notation: Notation::Radix, base, ..ResultFormat::default() };
    assert_eq!(t(255.0, &r(16)), "0xFF");
    assert_eq!(t(8.0, &r(8)), "0o10");
    assert_eq!(t(5.0, &r(2)), "0b101");
    assert_eq!(t(-10.0, &r(2)), "-0b1010");
    assert_eq!(t(0.0, &r(2)), "0b0");
    assert_eq!(t(2.5, &r(16)), "<none>"); // 정수가 아니면 기존 글
    assert_eq!(t(1e300, &r(16)), "<none>");
    assert_eq!(t(10.0, &r(10)), "<none>"); // 2·8·16 만
}

#[test]
fn edge_threshold_and_non_finite() {
    let z = ResultFormat { zero_below: 1e-9, ..ResultFormat::default() };
    assert_eq!(t(1e-12, &z), "0"); // Auto 여도 임계값은 적용
    assert_eq!(t(-1e-12, &z), "0");
    assert_eq!(t(1e-9, &z), "<none>"); // 경계값은 0 이 아니다(미만만)
    assert_eq!(t(1e-6, &z), "<none>");
    let s = ResultFormat { notation: Notation::Sci, zero_below: 1e-9, ..ResultFormat::default() };
    assert_eq!(t(5e-12, &s), "0");
    for x in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(t(x, &s), "<none>");
    }
    assert_eq!(t(1234.0, &ResultFormat::default()), "<none>"); // 기본은 서식 없음
}

#[test]
fn edge_zero_and_digit_clamp() {
    assert_eq!(t(0.0, &f(Notation::Sig, 3)), "0");
    assert_eq!(t(0.0, &f(Notation::Sci, 3)), "0.00e0");
    assert_eq!(t(0.0, &f(Notation::Fixed, 2)), "0.00");
    assert_eq!(t(1234.0, &f(Notation::Sig, 0)), "1e3"); // 0 은 1 로
    assert_eq!(t(1.0 / 3.0, &f(Notation::Sig, 99)), "0.33333333333333331"); // 17자리 상한
    assert_eq!(t(f64::MAX, &f(Notation::Sci, 3)), "1.80e308");
    assert_eq!(t(f64::MIN_POSITIVE, &f(Notation::Eng, 3)), "22.3e-309");
}
