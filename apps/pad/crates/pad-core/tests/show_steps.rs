//! 대입값 보이기(format 1.2, 지시서 craft-items 3항): 변수 자리에 값(단위 포함)을 넣은 줄, 켜고 끄는 op 와 되돌리기, 계산 값 불변.
//! 정답은 정의한 값에서 손으로 낸 글이다(구현값이 아님). 값은 SI 로 보관되므로 5 mm 는 0.005 m 로 찍힌다(mm = 1e-3 m, SP 811 B.6).
use pad_core::{Document, EditError, EditOp, Engine, Region, RegionBody, Section, SectionKind, Value};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn doc(regions: &[(&str, &str, bool)]) -> Document {
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            kind: SectionKind::Flow,
            regions: regions
                .iter()
                .map(|(id, source, on)| Region {
                    id: (*id).into(),
                    calc_on: true,
                    show_steps: *on,
                    body: RegionBody::Math { source: (*source).into() },
                    extra: String::new(), ..Default::default()
                })
                .collect(),
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn steps_of(engine: &Engine, id: &str) -> Option<String> {
    engine.results().regions.get(id).and_then(|e| e.steps.clone())
}

fn value_of(engine: &Engine, id: &str) -> Option<Value> {
    engine.results().regions.get(id).map(|e| e.value.clone())
}

fn engine(regions: &[(&str, &str, bool)]) -> (Engine, UnitTable) {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc(regions));
    engine.recompute_all(&(), &units);
    (engine, units)
}

#[test]
fn golden_substitutes_values_with_si_units() {
    let (e, _) = engine(&[("w", "w := 2 kg", false), ("a", "a := 3 m/s^2", false), ("F", "F := w*a", true), ("L", "L := 5 mm", false), ("S", "S := L*2", true)]);
    assert_eq!(steps_of(&e, "F").as_deref(), Some("(2 kg)*(3 m/s^2)"));
    assert_eq!(steps_of(&e, "S").as_deref(), Some("(0.005 m)*2"), "5 mm = 0.005 m (SI 보관)");
}

#[test]
fn edge_negative_and_dimensionless_values() {
    let (e, _) = engine(&[("n", "n := -3", false), ("k", "k := n + 1", true), ("p", "p := 4", false), ("q", "q := p^2", true)]);
    assert_eq!(steps_of(&e, "k").as_deref(), Some("(-3) + 1"), "음수는 괄호로 감싼다");
    assert_eq!(steps_of(&e, "q").as_deref(), Some("4^2"));
}

#[test]
fn edge_nothing_to_substitute_or_error_or_off_gives_no_line() {
    let (e, _) = engine(&[("a", "a := 2 m", true), ("b", "b := a + 1 m", false), ("c", "c := zz + 1", true), ("v", "v := [1, 2]", false), ("t", "t := v[1] + 4", true), ("p", "p := 4", false), ("u", "u := v[1] + p", true)]);
    assert_eq!(steps_of(&e, "a"), None, "대입할 이름이 없다");
    assert_eq!(steps_of(&e, "b"), None, "꺼진 영역");
    assert_eq!(steps_of(&e, "c"), None, "오류 값에는 줄을 붙이지 않는다");
    assert!(matches!(value_of(&e, "c"), Some(Value::Error { .. })));
    assert_eq!(steps_of(&e, "t"), None, "행렬 v 는 이름 그대로라 바뀐 것이 없다");
    assert_eq!(steps_of(&e, "u").as_deref(), Some("v[1] + 4"), "행렬은 이름을 두고 스칼라만 바꾼다");
}

#[test]
fn regression_toggle_op_changes_only_the_line_and_undoes() -> TestResult {
    let (mut e, units) = engine(&[("w", "w := 2 kg", false), ("a", "a := 3 m/s^2", false), ("F", "F := w*a", false)]);
    let before = value_of(&e, "F");
    assert_eq!(steps_of(&e, "F"), None);
    e.apply(EditOp::SetShowSteps { region: "F".into(), on: true }, &(), &units)?;
    assert_eq!(steps_of(&e, "F").as_deref(), Some("(2 kg)*(3 m/s^2)"));
    assert_eq!(value_of(&e, "F"), before, "계산 값은 그대로");
    assert_eq!(e.undo(&(), &units), Some(EditOp::SetShowSteps { region: "F".into(), on: false }));
    assert_eq!(steps_of(&e, "F"), None);
    assert_eq!(e.redo(&(), &units), Some(EditOp::SetShowSteps { region: "F".into(), on: true }));
    assert!(steps_of(&e, "F").is_some());
    Ok(())
}

#[test]
fn regression_value_edit_refreshes_the_line_and_bad_targets_are_errors() -> TestResult {
    let (mut e, units) = engine(&[("w", "w := 2 kg", false), ("F", "F := w*9", true)]);
    assert_eq!(steps_of(&e, "F").as_deref(), Some("(2 kg)*9"));
    e.apply(EditOp::SetSource { region: "w".into(), source: "w := 5 kg".into() }, &(), &units)?;
    assert_eq!(steps_of(&e, "F").as_deref(), Some("(5 kg)*9"), "읽는 값이 바뀌면 줄도 새로");
    assert_eq!(e.apply(EditOp::SetShowSteps { region: "nope".into(), on: true }, &(), &units).err(), Some(EditError::RegionNotFound("nope".into())));
    Ok(())
}

#[test]
fn regression_most_negative_dimension_exponent_does_not_overflow() {
    // 차원 지수 i32::MIN 도 허용되는 값이다 — abs() 가 넘치면 디버그는 패닉(evaluation_panic), 릴리스는 부호가 틀린다.
    let (e, _) = engine(&[("x", "x := m^(-2147483648)", false), ("y", "y := x*2", true)]);
    assert!(!matches!(value_of(&e, "y"), Some(Value::Error { .. })), "{:?}", value_of(&e, "y"));
    assert_eq!(steps_of(&e, "y").as_deref(), Some("(1 1/m^2147483648)*2"));
}

#[test]
fn regression_function_parameters_are_not_substituted() {
    // f(x) := x+a 의 x 는 지역 매개변수라 문서 변수 x := 5 로 바꾸지 않는다. a 는 바깥 변수라 바꾼다.
    let (e, _) = engine(&[("x", "x := 5", false), ("a", "a := 2", false), ("f", "f(x) := x + a", true), ("g", "g := x + a", true)]);
    assert_eq!(steps_of(&e, "f").as_deref(), Some("x + 2"));
    assert_eq!(steps_of(&e, "g").as_deref(), Some("5 + 2"), "함수 밖에서는 그대로 바꾼다");
}

#[test]
fn regression_complex_with_unit_wraps_the_coefficient() {
    // (3+4i)*m 의 값 글은 `((3+4i) m)` — `(3+4i m)` 은 실수부의 단위가 빠진 식으로 읽힌다.
    let (e, _) = engine(&[("z", "z := (3+4i)*m", false), ("w", "w := z*2", true), ("c", "c := (3+4i)", false), ("d", "d := c*2", true)]);
    assert_eq!(steps_of(&e, "w").as_deref(), Some("((3+4i) m)*2"));
    assert_eq!(steps_of(&e, "d").as_deref(), Some("(3+4i)*2"), "무차원 복소수는 그대로");
}
