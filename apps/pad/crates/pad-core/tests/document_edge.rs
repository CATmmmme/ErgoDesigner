//! Core-B1 의미 수정(A: Kahn+문서순서, B: B-ii 가림·형제 내보냄 모호성) 독립 엣지 시험.
//! 기대값 근거: briefs/core-b1-fix.md(note-0357)와 core-b1-semantics-codex.md. 공개 API만 쓴다.
use pad_core::{
    DocDiagnostic, DocResults, Document, Region, RegionBody, Section, SectionKind, Value,
    build_graph, evaluate_document, resolve_document,
};
use pad_units::UnitTable;
use std::error::Error;

type R = Result<(), Box<dyn Error>>;

fn reg(id: &str, src: &str) -> Region {
    Region {
        id: id.into(),
        calc_on: true, show_steps: false,
        body: RegionBody::Math {
            source: src.into(),
        },
        extra: String::new(), ..Default::default()
    }
}

fn sec(id: &str, kind: SectionKind, regions: &[(&str, &str)], children: Vec<Section>) -> Section {
    Section {
        id: id.into(),
        name: None,
        kind,
        regions: regions.iter().map(|(i, s)| reg(i, s)).collect(),
        children,
        extra: String::new(), ..Default::default()
    }
}

fn doc(sections: Vec<Section>) -> Document {
    Document {
        id: "d".into(),
        sections,
        ..Default::default()
    }
}

fn run(sections: Vec<Section>) -> DocResults {
    evaluate_document(&doc(sections), &(), &UnitTable::builtin())
}

fn num(r: &DocResults, id: &str) -> Result<f64, Box<dyn Error>> {
    match r.regions.get(id).map(|e| &e.value) {
        Some(Value::Quantity { v, .. }) => Ok(*v),
        other => Err(format!("{id}: 수치 아님 {other:?}").into()),
    }
}

fn code(r: &DocResults, id: &str) -> Option<String> {
    match r.regions.get(id).map(|e| &e.value) {
        Some(Value::Error { code, .. }) => Some(code.clone()),
        _ => None,
    }
}

fn expect(r: &DocResults, id: &str, v: f64) -> R {
    let got = num(r, id)?;
    if (got - v).abs() < 1e-9 {
        Ok(())
    } else {
        Err(format!("{id}: 기대 {v}, 실제 {got}").into())
    }
}

fn dup_count(r: &DocResults) -> usize {
    r.diagnostics
        .iter()
        .filter(|d| matches!(d, DocDiagnostic::DuplicateName { .. }))
        .count()
}

fn amb_count(r: &DocResults) -> usize {
    r.diagnostics
        .iter()
        .filter(|d| matches!(d, DocDiagnostic::AmbiguousName { .. }))
        .count()
}

use SectionKind::{Flow, Sequential};

// ---- A-1 ----

#[test]
fn a1_function_free_var_sequential_no_uncomputed_read() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("g", "g:=2")],
        vec![sec(
            "q",
            Sequential,
            &[
                ("k1", "k:=1"),
                ("f", "f(t):=t+k"),
                ("k2", "k:=5*g"),
                ("y", "y:=f(0)"),
            ],
            vec![],
        )],
    )]);
    // 동적 범위 현재 의미: y=10. Mathcad(정의시점 1)를 단언하지 않는다. 핵심은 미계산 읽기 없음.
    expect(&r, "y", 10.0)?;
    expect(&r, "k2", 10.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

#[test]
fn a1_function_free_var_flow() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[
            ("f", "f(t):=t+k"),
            ("k", "k:=5*g"),
            ("y", "y:=f(0)"),
            ("g", "g:=2"),
        ],
        vec![],
    )]);
    expect(&r, "y", 10.0)?;
    assert!(r.diagnostics.is_empty());
    Ok(())
}

#[test]
fn a1_origin_implicit_dependency_sequential() -> R {
    // 인덱싱이 ORIGIN 을 읽는 암묵 의존: 문서 순서 Kahn 이면 o 가 u 앞.
    let r = run(vec![sec(
        "q",
        Sequential,
        &[("o", "ORIGIN:=1"), ("u", "y:=[10;20][1]")],
        vec![],
    )]);
    expect(&r, "u", 10.0)?;
    Ok(())
}

// ---- Kahn 결정성 ----

#[test]
fn kahn_order_is_document_order_among_ready() -> R {
    let d = doc(vec![sec(
        "p",
        Flow,
        &[("c", "c:=b+1"), ("b", "b:=1"), ("d", "d:=2")],
        vec![],
    )]);
    let resolved = resolve_document(&d, &UnitTable::builtin());
    let g = build_graph(&resolved);
    // 변 b(1)->c(0) 하나. 준비 {1,2} -> 1 -> 준비 {0,2} -> 0 -> 2
    assert_eq!(g.order, vec![1, 0, 2]);
    assert!(g.cycles.is_empty());
    assert_eq!(g.order, build_graph(&resolved).order);
    Ok(())
}

#[test]
fn evaluation_is_deterministic() -> R {
    let build = || {
        run(vec![sec(
            "p",
            Flow,
            &[("px", "x:=10"), ("pz", "z:=x+1")],
            vec![sec("r", Sequential, &[("r1", "x:=z*2")], vec![])],
        )])
    };
    assert_eq!(
        format!("{:?}", build().regions),
        format!("{:?}", build().regions)
    );
    Ok(())
}

// ---- B-1 (B-ii 가림) ----

#[test]
fn b1_parent_own_regions_see_parent_def() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("px", "x:=10"), ("pz", "z:=x+1"), ("pu", "u:=x*2")],
        vec![sec("r", Sequential, &[("r1", "x:=z*2")], vec![])],
    )]);
    expect(&r, "px", 10.0)?;
    expect(&r, "pz", 11.0)?;
    expect(&r, "pu", 20.0)?;
    expect(&r, "r1", 22.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

#[test]
fn b1_function_variant_not_cycle() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("px", "x:=10"), ("h", "h(t):=t+x")],
        vec![sec("r", Sequential, &[("r1", "x:=h(1)")], vec![])],
    )]);
    // h 의 자유변수 x 는 호출 영역(r1)의 환경에서 읽는다. r1 은 자기 내보냄을 제외하므로 부모 x=10.
    expect(&r, "px", 10.0)?;
    expect(&r, "r1", 11.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

#[test]
fn b1_child_flow_sees_export() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("px", "x:=10")],
        vec![
            sec("q", Sequential, &[("qx", "x:=x+1")], vec![]),
            sec("r", Flow, &[("ru", "y:=x")], vec![]),
        ],
    )]);
    expect(&r, "px", 10.0)?;
    expect(&r, "qx", 11.0)?;
    expect(&r, "ru", 11.0)?;
    assert!(r.diagnostics.is_empty());
    Ok(())
}

#[test]
fn real_data_cycle_through_two_exports_still_cycle() -> R {
    // q 가 x 를, r 이 z 를 부모 p 로 내보내고 서로 읽는다: 진짜 데이터 순환.
    let r = run(vec![sec(
        "p",
        Flow,
        &[("pk", "k:=3")],
        vec![
            sec("q", Sequential, &[("qx", "x:=z+1")], vec![]),
            sec("r", Sequential, &[("rz", "z:=x*2")], vec![]),
        ],
    )]);
    assert_eq!(code(&r, "qx").as_deref(), Some("cycle"));
    assert_eq!(code(&r, "rz").as_deref(), Some("cycle"));
    expect(&r, "pk", 3.0)?;
    Ok(())
}

// ---- B② 형제 Sequential ----

fn siblings(extra: &[(&str, &str)]) -> DocResults {
    run(vec![sec(
        "p",
        Flow,
        extra,
        vec![
            sec(
                "q1",
                Sequential,
                &[("a1", "t:=1"), ("a2", "t:=t+1"), ("y1", "y1:=t")],
                vec![],
            ),
            sec("q2", Sequential, &[("b1", "t:=5"), ("y2", "y2:=t")], vec![]),
        ],
    )])
}

#[test]
fn b2_siblings_without_use_are_fine() -> R {
    let r = siblings(&[]);
    expect(&r, "y1", 2.0)?;
    expect(&r, "y2", 5.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

#[test]
fn b2_siblings_with_parent_use_is_ambiguous_only_there() -> R {
    let r = siblings(&[("w", "w:=t")]);
    assert_eq!(code(&r, "w").as_deref(), Some("ambiguous_name"));
    assert_eq!(amb_count(&r), 1);
    assert_eq!(dup_count(&r), 0);
    expect(&r, "y1", 2.0)?;
    expect(&r, "y2", 5.0)?;
    expect(&r, "a2", 2.0)?;
    expect(&r, "b1", 5.0)?;
    Ok(())
}

#[test]
fn b2_ambiguity_propagates_downstream() -> R {
    let r = siblings(&[("w", "w:=t"), ("w2", "w2:=w+1")]);
    assert!(code(&r, "w2").is_some(), "하류는 오류 전파");
    expect(&r, "y1", 2.0)?;
    Ok(())
}

// ---- 본래 중복 유지 ----

#[test]
fn parent_direct_duplicate_still_error_even_with_alias() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("x1", "x:=10"), ("x2", "x:=20")],
        vec![sec("q", Sequential, &[("qx", "x:=30")], vec![])],
    )]);
    assert_eq!(dup_count(&r), 1);
    assert_eq!(code(&r, "x1").as_deref(), Some("duplicate_name"));
    assert_eq!(code(&r, "x2").as_deref(), Some("duplicate_name"));
    expect(&r, "qx", 30.0)?;
    Ok(())
}

#[test]
fn global_duplicate_still_error() -> R {
    let r = run(vec![
        sec("a", Flow, &[("g1", "x≡1")], vec![]),
        sec("b", Flow, &[("g2", "x≡2")], vec![]),
    ]);
    assert_eq!(dup_count(&r), 1);
    assert_eq!(code(&r, "g1").as_deref(), Some("duplicate_name"));
    assert_eq!(code(&r, "g2").as_deref(), Some("duplicate_name"));
    Ok(())
}

#[test]
fn plain_flow_duplicate_still_error() -> R {
    let r = run(vec![sec("p", Flow, &[("a", "x:=1"), ("b", "x:=2")], vec![])]);
    assert_eq!(dup_count(&r), 1);
    Ok(())
}

// ---- 최상위 Sequential 별칭 vs 전역 ----

#[test]
fn top_level_sequential_alias_vs_global() -> R {
    let r = run(vec![
        sec("f0", Flow, &[("gx", "x≡100"), ("v", "v:=x")], vec![]),
        sec("s", Sequential, &[("sx", "x:=1"), ("sy", "sy:=x")], vec![]),
    ]);
    // 확인 필요: 전역과 최상위 Seq 내보냄 공존. 중복 진단은 없어야 한다.
    assert_eq!(dup_count(&r), 0, "{:?}", r.diagnostics);
    expect(&r, "gx", 100.0)?;
    expect(&r, "sx", 1.0)?;
    expect(&r, "sy", 1.0)?;
    // 확인 필요: f0 의 v 가 100(전역)인지 1(Seq 내보냄)인지는 구현 결과를 보고서에 기록. 오류만 아니면 통과.
    eprintln!("RECORD v={}", num(&r, "v")?);
    Ok(())
}

#[test]
fn top_level_sequential_before_def_sees_global() -> R {
    let r = run(vec![
        sec("f0", Flow, &[("gx", "x≡100")], vec![]),
        sec("s", Sequential, &[("u0", "u0:=x"), ("sx", "x:=1")], vec![]),
    ]);
    expect(&r, "u0", 100.0)?;
    Ok(())
}

// ---- Seq 안 Seq ----

#[test]
fn nested_sequential_reexports_last() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("v", "v:=x"), ("w", "w:=a")],
        vec![sec(
            "outer",
            Sequential,
            &[("o1", "a:=1")],
            vec![sec(
                "inner",
                Sequential,
                &[("i1", "x:=7"), ("i2", "yi:=x+a")],
                vec![],
            )],
        )],
    )]);
    expect(&r, "i2", 8.0)?;
    expect(&r, "v", 7.0)?;
    expect(&r, "w", 1.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

// ---- Seq 부모 밑 형제 Seq ----

#[test]
fn sequential_parent_sibling_sequentials_later_wins_no_dup() -> R {
    let r = run(vec![sec(
        "P",
        Sequential,
        &[],
        vec![
            sec("c1", Sequential, &[("x1", "x:=1")], vec![]),
            sec("c2", Sequential, &[("z", "z:=x"), ("x2", "x:=2")], vec![]),
            sec("c3", Sequential, &[("w", "w:=x")], vec![]),
        ],
    )]);
    assert_eq!(dup_count(&r), 0, "{:?}", r.diagnostics);
    assert_eq!(amb_count(&r), 0, "{:?}", r.diagnostics);
    expect(&r, "z", 1.0)?;
    expect(&r, "w", 2.0)?;
    Ok(())
}

// ---- 기존 유지 ----

#[test]
fn sequential_basic_and_use_before_def() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("px", "x:=10")],
        vec![sec(
            "q",
            Sequential,
            &[
                ("u0", "u0:=x"),
                ("a", "x:=1"),
                ("b", "x:=x+1"),
                ("u1", "u1:=x"),
            ],
            vec![],
        )],
    )]);
    expect(&r, "u0", 10.0)?;
    expect(&r, "u1", 2.0)?;
    expect(&r, "px", 10.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

#[test]
fn sequential_chain_no_false_cycle() -> R {
    let r = run(vec![sec(
        "p",
        Flow,
        &[("pz", "z:=x")],
        vec![sec(
            "q",
            Sequential,
            &[("qa", "a:=z"), ("qx", "x:=1")],
            vec![],
        )],
    )]);
    expect(&r, "qa", 1.0)?;
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    Ok(())
}

#[test]
fn sequential_forward_name_stays_undefined() -> R {
    let r = run(vec![sec(
        "q",
        Sequential,
        &[("u", "u:=x"), ("d", "x:=1")],
        vec![],
    )]);
    assert_eq!(code(&r, "u").as_deref(), Some("undefined_name"));
    Ok(())
}
