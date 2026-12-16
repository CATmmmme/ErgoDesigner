//! P3-C3 영역 계약: program·solve·plot·analysis 의 편집 op·역 op·평가 unsupported·이름 추출(View defines·reads)·키 목록.
use pad_core::regions::{self, analysis, drawing, mechanism, plot, program, solve};
use pad_core::{Document, EditError, EditOp, Engine, KindOp, RawSpec, Region, RegionBody, Section, SetSpec, Value, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn raw(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() }
}

fn region(id: &str, body: RegionBody) -> Region {
    Region { id: id.into(), body, ..Default::default() }
}

fn doc() -> Document {
    let program = raw(&[("source", "\"s ← 0\\nfor i in 1..n\\n  s ← s + k * i\\nend\\nreturn s\""), ("name", "\"f(n)\"")]);
    Document {
        id: "doc".into(),
        sections: vec![Section {
            id: "s1".into(),
            regions: vec![
                region("m1", RegionBody::Math { source: "k := 2".into() }),
                region("p1", RegionBody::Program(program)),
                region("v1", RegionBody::Solve(raw(&[("source", "\"sol := find(x, y)\""), ("section", "\"s2\"")]))),
                region("g1", RegionBody::Plot(raw(&[("kind", "\"xy\""), ("traces", r#"[{"x":"t","y":"k*t","style":{"color":"red"}}]"#)]))),
                region("a1", RegionBody::Analysis(raw(&[("kind", "\"beam\""), ("engine", "\"orca-solver\"")]))),
            ],
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn set(id: &str, op: KindOp) -> EditOp {
    EditOp::Kind { region: id.into(), op }
}

#[test]
fn regression_new_kinds_have_names_and_empty_bodies() {
    for (name, expect) in [("program", "program"), ("solve", "solve"), ("plot", "plot")] {
        let body = regions::empty_body(name).expect("새 종류 빈 본문");
        assert_eq!(regions::name(&body), expect);
        assert!(regions::is_p2(&body), "평가는 unsupported");
        assert!(regions::signature(&body).is_some());
    }
    assert_eq!(regions::P3_KINDS, ["program", "solve", "plot", "analysis"], "analysis 는 파일 종류로는 남는다(옛 문서 보존)");
    assert!(regions::empty_body("analysis").is_none(), "새 해석 영역은 만들 수 없다(2026-11-25 해석 기능을 걷음)");
    assert!(regions::empty_body("nope").is_none());
}

#[test]
fn regression_kind_set_spec_applies_and_inverse_restores_for_each_new_kind() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let cases = [
        ("p1", KindOp::Program(SetSpec(raw(&[("source", "\"return 1\"")])))),
        ("v1", KindOp::Solve(SetSpec(raw(&[("source", "\"minimize(f, x)\"")])))),
        ("g1", KindOp::Plot(SetSpec(raw(&[("kind", "\"scatter\""), ("traces", r#"[{"x":"a","y":"b"}]"#)])))),
    ];
    let mut inverses = Vec::new();
    for (id, op) in &cases {
        inverses.push(apply_op(&mut d, set(id, op.clone()))?);
        assert_ne!(d, before, "{id}");
    }
    for ((id, _), inv) in cases.iter().zip(inverses).rev() {
        let redo = apply_op(&mut d, inv)?;
        assert!(matches!(&redo, EditOp::Kind { region, .. } if region == id));
    }
    assert_eq!(d, before, "역 op 를 거꾸로 적용하면 처음 문서");
    Ok(())
}

#[test]
fn edge_kind_op_rejects_wrong_kind_bad_keys_and_unknown_plot_or_analysis_kind() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let reject = |d: &mut Document, id: &str, op: KindOp| {
        assert!(matches!(apply_op(d, set(id, op)), Err(EditError::KindMismatch(..))), "{id}");
    };
    reject(&mut d, "m1", KindOp::Program(SetSpec(RawSpec::default())));
    reject(&mut d, "p1", KindOp::Solve(SetSpec(RawSpec::default())));
    reject(&mut d, "p1", KindOp::Program(SetSpec(raw(&[("nope", "1")]))));
    reject(&mut d, "v1", KindOp::Solve(SetSpec(raw(&[("source", "{broken")]))));
    reject(&mut d, "g1", KindOp::Plot(SetSpec(raw(&[("kind", "\"hexbin\"")]))));
    reject(&mut d, "g1", KindOp::Plot(SetSpec(raw(&[("traces", r#"{"x":1}"#)]))));
    reject(&mut d, "g1", KindOp::Plot(SetSpec(raw(&[("traces", r#"[{"x":"t"}]"#)]))));
    reject(&mut d, "g1", KindOp::Plot(SetSpec(raw(&[("traces", r#"[{"x":"t","y":"1 +"}]"#)]))));
    reject(&mut d, "a1", KindOp::Analysis(SetSpec(raw(&[("kind", "\"magic\"")]))));
    reject(&mut d, "a1", KindOp::Analysis(SetSpec(raw(&[("kind", "\"beam\""), ("kind", "\"frame\"")]))));
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn regression_new_kinds_evaluate_as_unsupported_and_math_is_unaffected() {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let results = &engine.results().regions;
    for id in ["g1", "a1"] {
        match results.get(id).map(|e| &e.value) {
            Some(Value::Error { code, .. }) => assert_eq!(code, "unsupported", "{id}"),
            other => panic!("{id}: unsupported 가 아님: {other:?}"),
        }
    }
    // 통합(물결 5): program 은 함수 값, solve 는 section 키가 가리키는 구역이 없어 section_not_found.
    assert!(matches!(results.get("p1").map(|e| &e.value), Some(Value::Function(_))));
    assert!(matches!(results.get("v1").map(|e| &e.value), Some(Value::Error { code, .. }) if code == "section_not_found"));
    assert!(!matches!(results.get("m1").map(|e| &e.value), Some(Value::Error { .. })));
}

#[test]
fn regression_signature_changes_with_the_body_so_edits_mark_dirty() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    engine.apply(set("p1", KindOp::Program(SetSpec(raw(&[("source", "\"return 2\"")])))), &(), &units)?;
    assert!(engine.last_dirty() > 0);
    assert!(engine.undo(&(), &units).is_some());
    Ok(())
}

#[test]
fn golden_view_names_from_the_kind_modules() {
    let d = doc();
    let none = |_: &str| false;
    let r = |i: usize| &d.sections[0].regions[i];
    // 프로그램: 정의 머리 f(n) 이 f 를 정의, 지역(s·i)·매개변수(n)를 뺀 바깥 읽음은 k 하나.
    assert_eq!(regions::defines(r(1), &none), vec!["f".to_owned()]);
    assert_eq!(regions::reads(r(1), &none), vec!["k".to_owned()]);
    // 솔브: 수식 영역과 같은 추출(정의 sol, 읽음 find·x·y).
    assert_eq!(regions::defines(r(2), &none), vec!["sol".to_owned()]);
    let mut reads = regions::reads(r(2), &none);
    reads.sort();
    assert_eq!(reads, ["find", "x", "y"]);
    // 그래프: traces 의 x·y 식이 읽는 이름(처음 나온 순서, 중복 없음).
    assert!(regions::defines(r(3), &none).is_empty());
    assert_eq!(regions::reads(r(3), &none), vec!["t".to_owned(), "k".to_owned()]);
    // 해석: model 식 추출은 AN1 몫이라 아직 비어 있다.
    assert!(regions::reads(r(4), &none).is_empty() && regions::defines(r(4), &none).is_empty());
}

#[test]
fn edge_names_from_broken_or_missing_fields_are_empty_not_panics() {
    let none = |_: &str| false;
    for body in [
        RegionBody::Program(raw(&[("source", "\"if\"")])),
        RegionBody::Program(raw(&[("source", "5"), ("name", "{}")])),
        RegionBody::Solve(raw(&[("source", "\"1 +\"")])),
        RegionBody::Plot(raw(&[("traces", "\"not an array\"")])),
        RegionBody::Plot(raw(&[("traces", r#"[1, {"x": 2}]"#)])),
        RegionBody::Program(RawSpec::default()),
    ] {
        let r = region("r", body);
        assert!(regions::defines(&r, &none).is_empty() && regions::reads(&r, &none).is_empty());
    }
    let ok = region("r", RegionBody::Program(raw(&[("source", "\"return x\"")])));
    assert_eq!(regions::reads(&ok, &none), vec!["x".to_owned()], "name 이 없으면 매개변수 제외 없음");
}

#[test]
fn regression_contract_key_lists_cover_the_p3_fields() {
    assert_eq!(program::KEYS, ["source", "name"]);
    assert_eq!(solve::KEYS, ["source", "section"]);
    assert_eq!(plot::KEYS, ["kind", "traces", "axes", "legend", "markers"]);
    assert_eq!(analysis::KEYS, ["kind", "engine", "model", "options", "result", "pins"]);
    // 도면 구속·내보내기 키와 기구 params 자리는 C1 이 이미 가졌고 C3 가 그대로 둔다.
    for key in ["shapes", "constraints", "exports"] {
        assert!(drawing::KEYS.contains(&key), "{key}");
    }
    assert!(mechanism::KEYS.contains(&"params"));
    assert_eq!(plot::PLOT_KINDS, ["xy", "scatter", "polar", "contour", "surface", "scatter3d", "bar", "histogram", "box"]);
}

/// pad-c3 1: 파일을 열 때는 허용하고 편집 검사는 거절하는 본문(plot hexbin)을 정상 값으로 바꾼 뒤에도
/// undo·redo 가 원래 본문과 앞선 편집 기록을 그대로 복원한다(역 op 는 새 편집 검사를 타지 않는다).
#[test]
fn regression_undo_restores_plot_bodies_the_file_allowed() -> TestResult {
    let mut d = doc();
    d.sections[0].regions[3].body = RegionBody::Plot(raw(&[("kind", "\"hexbin\"")]));
    d.sections[0].regions[4].body = RegionBody::Analysis(raw(&[("kind", "\"future\"")]));
    let first = d.clone();
    let units = UnitTable::builtin();
    let mut engine = Engine::new(d);
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "k := 3".into() }, &(), &units)?;
    let edited = engine.document().clone();
    engine.apply(set("g1", KindOp::Plot(SetSpec(raw(&[("kind", "\"xy\""), ("traces", "[]")])))), &(), &units)?;
    assert!(engine.undo(&(), &units).is_some(), "hexbin 으로 되돌리는 undo 가 거절됨");
    assert_eq!(engine.document(), &edited);
    assert!(engine.can_undo(), "앞선 편집 기록이 비워짐");
    assert!(engine.can_redo());
    assert!(engine.redo(&(), &units).is_some());
    assert!(engine.undo(&(), &units).is_some() && engine.undo(&(), &units).is_some());
    assert_eq!(engine.document(), &first);
    Ok(())
}

/// 해석 영역은 읽기 전용이다(2026-11-25 해석 기능을 걷음): 새 편집은 거절하고 문서·되돌리기 기록은 그대로, 열려 있던 본문(future 종류·결과)은 어떤 편집 뒤에도 그대로 남는다.
#[test]
fn regression_analysis_region_is_read_only_but_kept_byte_for_byte() -> TestResult {
    let mut d = doc();
    let saved = raw(&[("kind", "\"future\""), ("model", r#"{"L":"2 m"}"#), ("result", r#"{"data":{"summary":{"max_displacement_mm":1.5}}}"#), ("pins", r#"{"solver_tag":"0.4.0"}"#)]);
    d.sections[0].regions[4].body = RegionBody::Analysis(saved.clone());
    let units = UnitTable::builtin();
    let mut engine = Engine::new(d);
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "k := 3".into() }, &(), &units)?;
    let before = engine.document().clone();
    let err = engine.apply(set("a1", KindOp::Analysis(SetSpec(raw(&[("kind", "\"beam\"")])))), &(), &units);
    assert!(matches!(&err, Err(EditError::KindMismatch(id, why)) if id == "a1" && why.contains("뺐습니다")), "{err:?}");
    assert_eq!(engine.document(), &before, "거절한 편집은 문서를 바꾸지 않는다");
    assert!(engine.undo(&(), &units).is_some() && engine.undo(&(), &units).is_none(), "되돌리기 기록에 거절한 편집이 없다");
    assert_eq!(engine.document().sections[0].regions[4].body, RegionBody::Analysis(saved), "본문은 그대로");
    Ok(())
}
