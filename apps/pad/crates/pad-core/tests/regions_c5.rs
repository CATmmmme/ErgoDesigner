//! P5-C5 영역 계약(파일 판 1.6, W7-1): sheet 영역·plot 종류 4개와 z 칸·include xref 키·`EditOp::Batch`(undo 한 번)·모듈 자리.
use pad_core::regions::{self, include, plot, sheet};
use pad_core::{Area, Document, EditError, EditOp, Engine, KindOp, MAX_BATCH_OPS, RawSpec, Region, RegionBody, Section, SetSpec, Value, apply_op};
use pad_units::UnitTable;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

fn raw(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() }
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Default::default() }
}

fn doc() -> Document {
    Document {
        id: "doc".into(),
        sections: vec![
            Section {
                id: "s1".into(),
                regions: vec![
                    math("m1", "k := 2"),
                    Region { id: "sh".into(), body: RegionBody::Sheet(raw(&[("cells", r#"{"A1":"=2*3"}"#)])), ..Default::default() },
                    Region { id: "g1".into(), body: RegionBody::Plot(raw(&[("kind", "\"xy\""), ("traces", r#"[{"x":"t","y":"k*t"}]"#)])), ..Default::default() },
                    Region { id: "i1".into(), body: RegionBody::Include(raw(&[("path", "\"a.odpad\"")])), ..Default::default() },
                ],
                ..Section::default()
            },
            Section { id: "locked".into(), area: Area { protected: true, ..Area::default() }, regions: vec![math("p1", "z := 1")], ..Section::default() },
        ],
        ..Document::default()
    }
}

fn set(region: &str, op: KindOp) -> EditOp {
    EditOp::Kind { region: region.into(), op }
}

fn source(id: &str, source: &str) -> EditOp {
    EditOp::SetSource { region: id.into(), source: source.into() }
}

fn rejected(d: &mut Document, op: EditOp) {
    let before = d.clone();
    assert!(matches!(apply_op(d, op.clone()), Err(EditError::KindMismatch(..))), "{op:?}");
    assert_eq!(*d, before, "거절한 편집은 문서를 바꾸지 않는다");
}

// ---- sheet ----

#[test]
fn regression_sheet_kind_is_registered_and_evaluates_cells() {
    let body = regions::empty_body("sheet").expect("sheet 빈 본문");
    assert_eq!(regions::name(&body), "sheet");
    assert!(regions::is_p2(&body) && regions::signature(&body).is_some());
    assert!(regions::P5_KINDS.contains(&"sheet") && regions::P5_KINDS.contains(&"frozen"));
    assert!(matches!(&set("sh", KindOp::Sheet(SetSpec(RawSpec::default()))), EditOp::Kind { op, .. } if op.kind() == "sheet"));
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    // W8-1 SH1: 시트는 이제 칸을 계산한다(옛 단언 `unsupported` 를 새 계약으로 바꿈) — A1 = 2*3 = 6.
    let value = engine.results().regions.get("sh").map(|e| &e.value).expect("sh 결과");
    let (cells, _) = sheet::results(value).unwrap_or_else(|| panic!("시트 값이 아님: {value:?}"));
    assert!(matches!(cells.get("A1"), Some(Value::Quantity { v, .. }) if *v == 6.0), "{cells:?}");
    assert!(!matches!(engine.results().regions.get("m1").map(|e| &e.value), Some(Value::Error { .. })), "수식 영역은 영향 없음");
}

#[test]
fn regression_sheet_set_spec_applies_and_inverse_restores() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let new = raw(&[("cells", r#"{"A1":"3","B2":"=A1*2"}"#), ("names", r#"{"L":"A1:B2"}"#), ("cols", r#"{"A":80}"#), ("rows", r#"{"1":24}"#)]);
    let inverse = apply_op(&mut d, set("sh", KindOp::Sheet(SetSpec(new))))?;
    assert_ne!(d, before);
    apply_op(&mut d, inverse)?;
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn edge_sheet_edits_reject_wrong_region_keys_and_shapes() {
    let mut d = doc();
    rejected(&mut d, set("m1", KindOp::Sheet(SetSpec(RawSpec::default()))));
    rejected(&mut d, set("sh", KindOp::Plot(SetSpec(RawSpec::default()))));
    for bad in [("zz", "1"), ("cells", r#"{"A0":"x"}"#), ("cells", r#"[1]"#), ("cells", r#"{"A1":1}"#), ("names", r#"{"L":"nope"}"#), ("cols", r#"{"1":5}"#), ("rows", r#"{"1":-5}"#), ("cells", "{broken")] {
        rejected(&mut d, set("sh", KindOp::Sheet(SetSpec(raw(&[bad])))));
    }
    assert_eq!((sheet::parse_addr("A1"), sheet::parse_addr("XFE1")), (Some((1, 1)), None));
}

// ---- plot ----

#[test]
fn regression_plot_accepts_the_four_new_kinds_and_z_traces() -> TestResult {
    let mut d = doc();
    for kind in ["polar", "contour", "surface", "scatter3d"] {
        assert!(plot::PLOT_KINDS.contains(&kind));
        let spec = raw(&[("kind", &format!("\"{kind}\"")), ("traces", r#"[{"x":"t","y":"k*t","z":"t^2"}]"#)]);
        let inverse = apply_op(&mut d, set("g1", KindOp::Plot(SetSpec(spec))))?;
        assert!(matches!(&inverse, EditOp::Kind { op: KindOp::Plot(_), .. }));
    }
    let spec = raw(&[("traces", r#"[{"x":"a","y":"b","z":"c+d"}]"#)]);
    assert_eq!(plot::reads(&spec, &|_| false), ["a", "b", "c", "d"], "z 가 읽는 이름도 의존으로 잡힌다");
    Ok(())
}

#[test]
fn edge_plot_rejects_unknown_kind_and_bad_z() {
    let mut d = doc();
    rejected(&mut d, set("g1", KindOp::Plot(SetSpec(raw(&[("kind", "\"hexbin\"")])))));
    rejected(&mut d, set("g1", KindOp::Plot(SetSpec(raw(&[("kind", "\"surface\""), ("traces", r#"[{"x":"t","y":"t","z":" "}]"#)])))));
    rejected(&mut d, set("g1", KindOp::Plot(SetSpec(raw(&[("traces", r#"[{"x":"t","y":"t","z":5}]"#)])))));
    rejected(&mut d, set("g1", KindOp::Plot(SetSpec(raw(&[("traces", r#"[{"x":"t","y":"t","z":"1 +"}]"#)])))));
}

// ---- include xref ----

#[test]
fn regression_include_xref_shapes_parse_and_apply() -> TestResult {
    let with = |xref: &str| raw(&[("path", "\"a.odpad\""), ("xref", xref)]);
    assert!(include::KEYS.contains(&"xref"));
    assert_eq!(include::parse(&raw(&[("path", "\"a.odpad\"")]))?.xref, None, "키가 없으면 외부 참조 아님");
    assert_eq!(include::parse(&with("null"))?.xref, None);
    let on = include::parse(&with(r#"{"watch":true,"cache":{"at":"2026-11-14T00:00:00Z","hash":"ab12"}}"#))?.xref.ok_or("xref")?;
    assert!(on.watch && on.cache.is_some_and(|c| (c.at.as_str(), c.hash.as_str()) == ("2026-11-14T00:00:00Z", "ab12")));
    assert_eq!(include::parse(&with("{}"))?.xref, Some(include::Xref::default()));
    let mut d = doc();
    let before = d.clone();
    let inverse = apply_op(&mut d, set("i1", KindOp::Include(SetSpec(with(r#"{"watch":false}"#)))))?;
    apply_op(&mut d, inverse)?;
    assert_eq!(d, before);
    // 새로고침이 만든 본문도 xref 를 지키고 키 순서를 유지한다.
    let refreshed = include::refreshed(&with(r#"{"watch":true}"#), "t", &[])?;
    assert_eq!(refreshed.fields.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["path", "cached_at", "xref"]);
    Ok(())
}

#[test]
fn edge_include_xref_bad_shapes_are_rejected() {
    let mut d = doc();
    // W7-11: 모르는 안쪽 키(`{"zz":1}`·`cache.zz`)는 더 이상 거절하지 않는다(아래 edge_xref_unknown_inner_keys_are_kept). 아는 키의 형이 틀린 것만 거절한다.
    for bad in ["5", r#""x""#, r#"{"watch":"yes"}"#, r#"{"cache":5}"#, r#"{"cache":{"at":"t"}}"#, r#"{"cache":{"at":"t","hash":1}}"#, "[true]"] {
        rejected(&mut d, set("i1", KindOp::Include(SetSpec(raw(&[("path", "\"a.odpad\""), ("xref", bad)])))));
    }
}

/// W7-11 XR1: 새 편집이 xref 의 모르는 안쪽 키를 받아들이고 undo 로 원문이 돌아온다. 아는 키의 형은 계속 본다.
#[test]
fn edge_xref_unknown_inner_keys_are_kept() -> TestResult {
    let future = r#"{"watch":true,"poll_s":5,"cache":{"at":"t","hash":"h","algo":"x"}}"#;
    let spec = raw(&[("path", "\"a.odpad\""), ("xref", future)]);
    assert!(include::check(&spec).is_ok());
    let x = include::xref_of(&spec).ok_or("xref")?;
    assert!(x.watch && x.cache.is_some_and(|c| c.hash == "h"));
    let mut d = doc();
    let before = d.clone();
    let inverse = apply_op(&mut d, set("i1", KindOp::Include(SetSpec(spec))))?;
    apply_op(&mut d, inverse)?;
    assert_eq!(d, before);
    // 아는 키의 형이 틀리면 모르는 키가 있어도 거절한다.
    rejected(&mut d, set("i1", KindOp::Include(SetSpec(raw(&[("path", "\"a.odpad\""), ("xref", r#"{"watch":1,"poll_s":5}"#)])))));
    Ok(())
}

fn xref_json(spec: &RawSpec) -> Result<serde_json::Value, Box<dyn Error>> {
    Ok(serde_json::from_str(spec.get("xref").ok_or("xref 키 없음")?)?)
}

/// W7-11 XR1: 지문 캐시를 넣어도 xref 의 다른 키·cache 안의 모르는 키가 남고, xref 가 없던 본문은 그대로다.
#[test]
fn regression_with_xref_cache_sets_at_hash_and_keeps_the_rest() -> TestResult {
    let spec = raw(&[("path", "\"a.odpad\""), ("xref", r#"{"watch":true,"poll_s":5,"cache":{"at":"old","hash":"h0","algo":"x"}}"#)]);
    let made = include::with_xref_cache(&spec, "2026-11-14T00:00:00Z", "ab12")?;
    assert_eq!(xref_json(&made)?, serde_json::json!({"watch": true, "poll_s": 5, "cache": {"at": "2026-11-14T00:00:00Z", "hash": "ab12", "algo": "x"}}));
    assert_eq!(made.get("path"), spec.get("path"));
    // 캐시가 없던 xref 에는 만들어 넣고, watch 는 켠 그대로.
    let made = include::with_xref_cache(&raw(&[("path", "\"a.odpad\""), ("xref", r#"{"watch":false}"#)]), "t", "h")?;
    assert_eq!(xref_json(&made)?, serde_json::json!({"watch": false, "cache": {"at": "t", "hash": "h"}}));
    // xref 가 없거나 모르는 모양이면 그대로(없던 xref 를 만들지 않는다).
    for xref in [None, Some("null"), Some(r#"{"watch":"yes"}"#), Some("5")] {
        let plain = match xref { Some(x) => raw(&[("path", "\"a.odpad\""), ("xref", x)]), None => raw(&[("path", "\"a.odpad\"")]) };
        assert_eq!(include::with_xref_cache(&plain, "t", "h")?, plain, "{xref:?}");
    }
    Ok(())
}

/// W7-11 XR1: 해시·시각이 지키는 계약(길이 상한) — 상한을 넘는 글은 만들지 않고 오류.
#[test]
fn golden_with_xref_cache_result_passes_the_new_edit_check() -> TestResult {
    let made = include::with_xref_cache(&raw(&[("path", "\"a.odpad\""), ("xref", "{}")]), "2026-11-14T00:00:00Z", &"a".repeat(64))?;
    assert!(include::check(&made).is_ok());
    assert_eq!(include::xref_of(&made).and_then(|x| x.cache).map(|c| c.hash.len()), Some(64));
    assert!(include::with_xref_cache(&raw(&[("path", "\"a.odpad\""), ("xref", "{}")]), "t", &"a".repeat(include::MAX_TEXT_BYTES + 1)).is_err());
    Ok(())
}

/// w7-c5 검토 1: 모양이 이상한 xref 를 가진(파일에서 읽은) include 도 영역 오류가 아니고, 그 본문으로 되돌리는 undo 는 검사 없이 통과한다. 새 편집만 xref 모양을 검사한다.
#[test]
fn edge_w7_include_xref_is_checked_only_at_the_new_edit_boundary() -> TestResult {
    let odd = raw(&[("path", "\"a.odpad\""), ("xref", r#"{"watch":"yes","poll_s":5}"#)]);
    assert_eq!(include::parse(&odd)?.xref, None, "읽을 때는 오류가 아니라 xref 없는 include");
    assert!(include::check(&odd).is_err() && include::check_stored(&odd).is_ok());
    let mut d = doc();
    d.sections[0].regions[3].body = RegionBody::Include(odd);
    let before = d.clone();
    let units = UnitTable::builtin();
    let mut engine = Engine::new(d);
    engine.apply(set("i1", KindOp::Include(SetSpec(raw(&[("path", "\"b.odpad\"")])))), &(), &units)?;
    assert!(engine.undo(&(), &units).is_some() && engine.can_redo());
    assert_eq!(*engine.document(), before, "원문 그대로 복원");
    let mut d = before;
    rejected(&mut d, set("i1", KindOp::Include(SetSpec(raw(&[("path", "\"a.odpad\""), ("xref", r#"{"watch":"yes"}"#)])))));
    Ok(())
}

// ---- Batch ----

#[test]
fn regression_batch_is_one_undo_step_and_one_redo_step() -> TestResult {
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc());
    engine.recompute_all(&(), &units);
    let before = engine.document().clone();
    let batch = EditOp::Batch {
        ops: vec![
            source("m1", "k := 5"),
            EditOp::SetMetadata { region: "m1".into(), tags: vec!["a".into()], memo: "메모".into() },
            set("sh", KindOp::Sheet(SetSpec(raw(&[("cells", r#"{"A1":"9"}"#)])))),
        ],
    };
    engine.apply(batch, &(), &units)?;
    let after = engine.document().clone();
    assert_ne!(after, before);
    assert!(matches!(engine.undo(&(), &units), Some(EditOp::Batch { ops }) if ops.len() == 3), "undo 가 돌려주는 것은 묶음 하나(저널 한 줄)");
    assert_eq!(*engine.document(), before, "undo 한 번에 전부 되돌아간다");
    assert!(!engine.can_undo());
    assert!(engine.redo(&(), &units).is_some());
    assert_eq!(*engine.document(), after, "redo 한 번에 전부 다시 적용");
    assert!(engine.undo(&(), &units).is_some() && engine.undo(&(), &units).is_none());
    Ok(())
}

#[test]
fn regression_batch_later_ops_see_earlier_ops() -> TestResult {
    let mut d = doc();
    let before = d.clone();
    let inverse = apply_op(
        &mut d,
        EditOp::Batch { ops: vec![EditOp::InsertRegion { section: "s1".into(), after: Some("m1".into()), region: math("n1", "a := 1") }, source("n1", "a := 2")] },
    )?;
    assert!(matches!(&d.sections[0].regions[1].body, RegionBody::Math { source } if source == "a := 2"));
    apply_op(&mut d, inverse)?;
    assert_eq!(d, before);
    Ok(())
}

#[test]
fn edge_batch_empty_nested_oversized_and_failing_leave_the_document() {
    let mut d = doc();
    rejected(&mut d, EditOp::Batch { ops: vec![] });
    rejected(&mut d, EditOp::Batch { ops: vec![EditOp::Batch { ops: vec![source("m1", "k := 9")] }] });
    rejected(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 9"), EditOp::Batch { ops: vec![] }] });
    rejected(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 9"); MAX_BATCH_OPS + 1] });
    // 둘째 op 가 새 편집 검사에 걸려도(보호 구역·sheet 모양) 첫째 op 의 변경이 남지 않는다.
    rejected(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 9"), source("p1", "z := 2")] });
    rejected(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 9"), set("sh", KindOp::Sheet(SetSpec(raw(&[("cells", r#"{"A0":"x"}"#)]))))] });
    assert!(matches!(apply_op(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 9"), source("없음", "x := 1")] }), Err(EditError::NotMath(_) | EditError::RegionNotFound(_))));
    assert_eq!(d, doc());
    assert!(apply_op(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 9"); MAX_BATCH_OPS] }).is_ok(), "상한 개수는 허용");
}

#[test]
fn regression_batch_of_one_inverse_is_a_batch_in_reverse_order() -> TestResult {
    let mut d = doc();
    let inverse = apply_op(&mut d, EditOp::Batch { ops: vec![source("m1", "k := 3"), source("m1", "k := 4")] })?;
    // 역 = 거꾸로 담긴 역 op(처음 값 복원이 마지막에 일어난다).
    let EditOp::Batch { ops } = inverse else { return Err("묶음이 아님".into()) };
    assert_eq!(ops, vec![source("m1", "k := 3"), source("m1", "k := 2")]);
    Ok(())
}
