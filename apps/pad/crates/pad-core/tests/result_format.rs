//! 결과 서식(W6-5 P2-X7a): 표시 글만 바뀌고 계산 값은 불변, 복소·행렬 원소·단위 붙은 값, `result_format` JSON 읽기.
//! 정답은 손으로 낸 글이다(구현값이 아님).
use pad_core::{Document, Engine, Region, RegionBody, Section, SectionKind, Value};
use pad_units::{Notation, ResultFormat, UnitTable};
use serde_json::json;

fn run(source: &str) -> Value {
    let doc = Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: vec![Region { id: "r".into(), calc_on: true, body: RegionBody::Math { source: source.into() }, ..Default::default() }],
            ..Section::default()
        }],
        ..Document::default()
    };
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &UnitTable::builtin());
    engine.results().regions.get("r").map(|e| e.value.clone()).unwrap_or_else(|| Value::number(f64::NAN))
}

fn fmt(notation: Notation, digits: usize) -> ResultFormat {
    ResultFormat { notation, digits, ..ResultFormat::default() }
}

#[test]
fn golden_scalar_complex_matrix_elements() {
    let sci3 = fmt(Notation::Sci, 3);
    assert_eq!(run("12345.6789").format_with(&sci3).as_deref(), Some("1.23e4"));
    assert_eq!(run("1234.5678 + 0.5i").format_with(&fmt(Notation::Sig, 3)).as_deref(), Some("1.23e3+0.500i"));
    assert_eq!(run("1234.5678 - 2i").format_with(&fmt(Notation::Fixed, 1)).as_deref(), Some("1234.6-2.0i"));
    assert_eq!(run("[1, 2.5; 3, 4]").format_with(&fmt(Notation::Fixed, 2)).as_deref(), Some("[1.00, 2.50; 3.00, 4.00]"));
    assert_eq!(run("[0.5, 0.25]").format_with(&fmt(Notation::Fraction, 0)).as_deref(), Some("[1/2, 1/4]"));
}

#[test]
fn edge_zero_negative_big_small_and_unit_values() {
    let eng3 = fmt(Notation::Eng, 3);
    assert_eq!(run("0").format_with(&eng3).as_deref(), Some("0.00e0"));
    assert_eq!(run("-0.00123").format_with(&eng3).as_deref(), Some("-1.23e-3"));
    assert_eq!(run("1e20").format_with(&eng3).as_deref(), Some("100e18"));
    assert_eq!(run("1e-20").format_with(&eng3).as_deref(), Some("10.0e-21"));
    // 값은 SI 로 보관된다(5 mm = 0.005 m). 서식은 그 수치 글만 만들고 단위 글은 호출자 몫이다.
    assert_eq!(run("5 mm").format_with(&fmt(Notation::Sig, 2)).as_deref(), Some("0.0050"));
    let z = ResultFormat { zero_below: 1e-6, ..ResultFormat::default() };
    assert_eq!(run("1e-9 + 2i").format_with(&z).as_deref(), Some("0+2i")); // 부분별 임계값: 실수부만 0
    // 수치가 아닌 값은 None(호출자가 기존 글을 쓴다)
    assert_eq!(run("\"글\"").format_with(&z), None);
    assert_eq!(run("true").format_with(&z), None);
}

#[test]
fn regression_formatting_never_changes_the_value() {
    for src in ["12345.6789", "1/3", "[1, 2.5; 3, 4]", "1234.5678 + 0.5i", "5 mm"] {
        let before = run(src);
        let copy = before.clone();
        for n in [Notation::Fixed, Notation::Sig, Notation::Sci, Notation::Eng, Notation::Fraction, Notation::Radix] {
            let _ = before.format_with(&ResultFormat { notation: n, digits: 2, zero_below: 1.0, ..ResultFormat::default() });
            assert_eq!(before, copy, "{src} {n:?}");
        }
    }
}

#[test]
fn golden_parse_result_format_json() {
    let f = Value::parse_result_format(&json!({"notation": "eng", "digits": 4, "zero_below": 1e-9, "unknown": [1]})).expect("읽힘");
    assert_eq!((f.notation, f.digits, f.zero_below), (Notation::Eng, 4, 1e-9));
    let r = Value::parse_result_format(&json!({"notation": "radix", "base": 2})).expect("읽힘");
    assert_eq!((r.notation, r.base), (Notation::Radix, 2));
    assert_eq!(Value::parse_result_format(&json!({})).expect("빈 객체"), ResultFormat::default());
}

#[test]
fn edge_bad_result_format_json_is_an_error() {
    for bad in [json!(3), json!({"notation": "hex"}), json!({"digits": -1}), json!({"digits": 41}), json!({"base": 10}), json!({"max_den": 0}), json!({"zero_below": -1}), json!({"zero_below": "1e-9"})] {
        assert!(Value::parse_result_format(&bad).is_err(), "{bad}");
    }
}
