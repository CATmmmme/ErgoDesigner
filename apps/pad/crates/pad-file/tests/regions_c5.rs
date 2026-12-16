//! P5-C5 파일 계약(판 1.6, W7-1 — 지금 현재 판은 1.7): 1.0~1.7(1.5 = 배포용 사본 포함) 왕복·다음 판(1.11) 보존·sheet·plot z·include xref 왕복·저널 7판(batch)과 옛 6판 복구.
use pad_core::{EditOp, Engine, KindOp, RawSpec, RegionBody, SetSpec, Value as Val, apply_op};
use pad_file::{FORMAT_VERSION, Journal, JournalWarning, Warning, from_str, to_string};
use pad_units::UnitTable;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn pretty(v: &Value) -> Result<String, serde_json::Error> {
    Ok(serde_json::to_string_pretty(v)? + "\n")
}

fn doc_json(minor: u64, regions: Value) -> Value {
    json!({
        "id": "d1",
        "meta": {"title": "t", "format_version": {"major": 1, "minor": minor}, "units_system": "SI", "page": {"size": "A4", "orientation": "portrait"}},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]
    })
}

/// 어느 판에도 있던 영역(수식·글, 모르는 키 포함).
fn base_regions() -> Value {
    json!([
        {"id": "m1", "type": "math", "calc_on": true, "source": "k := 2", "zz": [1, 2.50]},
        {"id": "t1", "type": "text", "calc_on": true, "body": {"type": "doc"}}
    ])
}

/// 1.6 에서 생긴 것: sheet, plot 새 종류와 z 칸, include xref(알려진 키 + 모르는 키 `zz`).
fn p5_regions() -> Value {
    json!([
        {"id": "m1", "type": "math", "calc_on": true, "source": "k := 2"},
        {"id": "sh", "type": "sheet", "calc_on": true, "cells": {"A1": "3 m", "B2": "=A1*2"}, "names": {"L": "A1:B2"}, "cols": {"A": 80}, "rows": {"1": 24.5}, "zz": {"b": 1, "a": [2.50]}},
        {"id": "g1", "type": "plot", "calc_on": true, "kind": "surface", "traces": [{"x": "u", "y": "v", "z": "u*v"}], "axes": {}, "zz": null},
        {"id": "g2", "type": "plot", "calc_on": true, "kind": "polar", "traces": [{"x": "t", "y": "2*t"}]},
        {"id": "i1", "type": "include", "calc_on": true, "path": "a.odpad", "mode": "values", "cached_at": {"at": "t", "values": {}}, "xref": {"watch": true, "cache": {"at": "2026-11-14T00:00:00Z", "hash": "ab12"}}, "zz": 1}
    ])
}

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-regions-c5", name)
}

fn raw(fields: &[(&str, &str)]) -> RawSpec {
    RawSpec { fields: fields.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect() }
}

#[test]
fn golden_format_minor_is_7_and_p5_content_roundtrips_byte_for_byte() -> TestResult {
    assert_eq!(FORMAT_VERSION, (1, 7));
    let text = pretty(&doc_json(7, p5_regions()))?;
    let (doc, warnings) = from_str(&text)?;
    assert!(!warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { .. } | Warning::NewerMinor { .. } | Warning::OlderVersion { .. })), "{warnings:?}");
    assert_eq!(warnings.iter().filter(|w| matches!(w, Warning::UnknownKeys { .. })).count(), 3, "sheet·plot·include 의 zz: {warnings:?}");
    let names: Vec<_> = doc.sections[0].regions.iter().map(|r| pad_core::regions::name(&r.body)).collect();
    assert_eq!(names, ["math", "sheet", "plot", "plot", "include"]);
    assert_eq!(to_string(&doc)?, text, "저장 → 열기 → 저장이 원문 그대로(키 순서·숫자 표기·모르는 키 포함)");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등");
    let RegionBody::Sheet(sheet) = &doc.sections[0].regions[1].body else { return Err("sheet 가 아님".into()) };
    assert_eq!(sheet.get("names"), Some(r#"{"L":"A1:B2"}"#));
    assert_eq!(doc.sections[0].regions[1].extra, r#"{"zz":{"b":1,"a":[2.5]}}"#);
    Ok(())
}

#[test]
fn regression_every_minor_from_1_0_to_1_7_opens_and_resaves_with_only_the_version_changed() -> TestResult {
    let current = pretty(&doc_json(7, base_regions()))?;
    for minor in 0..=7 {
        let old = pretty(&doc_json(minor, base_regions()))?;
        let (doc, warnings) = from_str(&old)?;
        let older = warnings.iter().filter(|w| matches!(w, Warning::OlderVersion { .. })).count();
        assert_eq!(older, usize::from(minor < 7), "1.{minor}: {warnings:?}");
        assert!(!warnings.iter().any(|w| matches!(w, Warning::NewerMinor { .. } | Warning::UnknownRegion { .. })), "1.{minor}: {warnings:?}");
        assert_eq!(to_string(&doc)?, current, "1.{minor} 저장은 판 숫자만 7 로 올라간다");
        if minor == 7 {
            assert_eq!(to_string(&doc)?, old, "현재 판은 바이트 그대로");
        }
    }
    Ok(())
}

#[test]
fn regression_next_minor_1_11_keeps_unknown_regions_and_keys_and_downstream_is_unsupported() -> TestResult {
    // 1.11 이 더한 가상 영역·키: 모르는 영역 종류, sheet·plot·include 의 모르는 키와 모르는 plot 종류, 모르는 meta·root 키.
    let mut v = doc_json(11, json!([
        {"id": "m1", "type": "math", "calc_on": true, "source": "k := 2"},
        {"id": "m2", "type": "math", "calc_on": true, "source": "d := ghost + k"},
        {"id": "sh", "type": "sheet", "calc_on": true, "cells": {"A1": "1"}, "merge": [{"from": "A1", "to": "B1"}]},
        {"id": "g1", "type": "plot", "calc_on": true, "kind": "ribbon", "traces": "later", "heat": 3},
        {"id": "i1", "type": "include", "calc_on": true, "path": "a.odpad", "xref": {"watch": true, "poll_s": 5}},
        {"id": "h1", "type": "hologram", "calc_on": true, "defines": ["ghost"], "payload": {"x": [1.50, 2]}}
    ]));
    v["meta"]["future_meta"] = json!({"q": 1});
    v["future_root"] = json!([null, "x"]);
    let text = pretty(&v)?;
    let (doc, warnings) = from_str(&text)?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 11) }), "{warnings:?}");
    assert!(warnings.contains(&Warning::UnknownRegion { id: "h1".into(), kind: "hologram".into() }), "{warnings:?}");
    assert_eq!(to_string(&doc)?, text, "모르는 영역·키는 원문 그대로, 부 판 숫자도 유지");
    // 하류: 모르는 영역은 계산하지 않고, 이 앱이 아는 sheet 는 모르는 키를 둔 채 칸을 계산(W8-1, 옛 단언 unsupported 를 바꿈), 모르는 영역이 정의할 이름을 읽는 수식은 오류.
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units);
    let results = &engine.results().regions;
    assert!(matches!(results.get("sh").map(|e| &e.value), Some(Val::Record { .. })), "sheet 는 칸 결과 Record");
    assert!(results.get("h1").is_none(), "모르는 영역은 결과가 없다");
    assert!(matches!(results.get("m2").map(|e| &e.value), Some(Val::Error { .. })), "ghost 는 정의가 없다");
    assert!(!matches!(results.get("m1").map(|e| &e.value), Some(Val::Error { .. })));
    Ok(())
}

#[test]
fn regression_old_journal_v6_recovers_and_new_journal_is_v10_with_batch() -> TestResult {
    let d = dir("journal")?;
    let (base, _) = from_str(&pretty(&doc_json(7, p5_regions()))?)?;
    // 옛 6판 머리 + 옛 op 줄(이 앱이 7판에서 쓰는 줄과 같은 모양).
    let head6 = json!({"journal": 6, "base": to_string(&base)?}).to_string();
    let old = d.join("old.journal");
    fs::write(&old, format!("{head6}\n{}\n{}\n", json!({"op": "set_source", "region": "m1", "source": "k := 9"}), json!({"op": "set_metadata", "region": "m1", "tags": ["a"], "memo": "m"})))?;
    let rec = Journal::recover(&old)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (2, true), "{:?}", rec.warnings);
    assert!(matches!(&rec.doc.sections[0].regions[0].body, RegionBody::Math { source } if source == "k := 9"));
    // 새 저널은 9판이고 묶음은 한 줄이다.
    let path = d.join("new.journal");
    let batch = EditOp::Batch {
        ops: vec![
            EditOp::SetSource { region: "m1".into(), source: "k := 7".into() },
            EditOp::Kind { region: "sh".into(), op: KindOp::Sheet(SetSpec(raw(&[("cells", r#"{"A1":"5"}"#)]))) },
        ],
    };
    let mut expected = base.clone();
    apply_op(&mut expected, batch.clone())?;
    let mut journal = Journal::start(&path, &base)?;
    journal.append(std::slice::from_ref(&batch))?;
    drop(journal);
    let text = fs::read_to_string(&path)?;
    assert!(text.starts_with("{\"journal\":12,"), "{}", &text[..40]);
    assert_eq!(text.lines().count(), 2, "머리 + 묶음 한 줄");
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (1, true), "{:?}", rec.warnings);
    assert_eq!(rec.doc, expected);
    // 판 13 머리는 거절.
    let future = d.join("future.journal");
    fs::write(&future, text.replacen("{\"journal\":12,", "{\"journal\":13,", 1))?;
    assert!(Journal::recover(&future).is_err());
    Ok(())
}

#[test]
fn edge_journal_batch_lines_that_are_empty_nested_or_malformed_are_not_replayed() -> TestResult {
    let d = dir("batch-bad")?;
    let (base, _) = from_str(&pretty(&doc_json(7, p5_regions()))?)?;
    let path = d.join("a.journal");
    drop(Journal::start(&path, &base)?);
    let head = fs::read_to_string(&path)?;
    let set = json!({"op": "set_source", "region": "m1", "source": "k := 9"});
    let cases = [
        ("empty", json!({"op": "batch", "ops": []})),
        ("nested", json!({"op": "batch", "ops": [set.clone(), {"op": "batch", "ops": [set.clone()]}]})),
        ("no_ops", json!({"op": "batch"})),
        ("ops_not_array", json!({"op": "batch", "ops": {"op": "set_source"}})),
        ("bad_item", json!({"op": "batch", "ops": [set.clone(), {"op": "nope"}]})),
        ("rejected_item", json!({"op": "batch", "ops": [set.clone(), {"op": "set_source", "region": "없음", "source": "x := 1"}]})),
    ];
    for (name, line) in cases {
        let p = d.join(format!("{name}.journal"));
        fs::write(&p, format!("{head}{line}\n"))?;
        let rec = Journal::recover(&p)?.ok_or("저널 없음")?;
        assert_eq!(rec.applied, 0, "{name}");
        assert!(matches!(rec.warnings.as_slice(), [JournalWarning::CorruptLine { .. } | JournalWarning::OpRejected { .. }]), "{name}: {:?}", rec.warnings);
        assert_eq!(rec.doc, base, "{name}: 문서는 그대로(원자적)");
    }
    Ok(())
}

fn include_doc(minor: u64, xref: Value) -> Value {
    doc_json(minor, json!([
        {"id": "m1", "type": "math", "calc_on": true, "source": "k := 2"},
        {"id": "i1", "type": "include", "calc_on": true, "path": "a.odpad", "xref": xref}
    ]))
}

fn set_include(path: &str) -> EditOp {
    EditOp::Kind { region: "i1".into(), op: KindOp::Include(SetSpec(raw(&[("path", &serde_json::to_string(path).unwrap_or_default())]))) }
}

/// w7-c5 검토 1: 1.11 이 더한 xref 안쪽 키(`poll_s`)를 가진 include 를 아는 모양으로 고친 뒤 undo → redo → 저널 복구해도 원래 xref 가 원문 그대로 돌아온다.
#[test]
fn regression_w7_include_edit_undo_redo_journal_keeps_future_xref() -> TestResult {
    let d = dir("xref-undo")?;
    let units = UnitTable::builtin();
    let text = pretty(&include_doc(8, json!({"watch": true, "poll_s": 5})))?;
    let (doc, _) = from_str(&text)?;
    let base = doc.clone();
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units);
    let source = EditOp::SetSource { region: "m1".into(), source: "k := 3".into() };
    engine.apply(source.clone(), &(), &units)?;
    let before_include = to_string(engine.document())?;
    let edit = set_include("b.odpad");
    engine.apply(edit.clone(), &(), &units)?;
    let edited = to_string(engine.document())?;
    assert!(!edited.contains("poll_s"));

    let undo = engine.undo(&(), &units).ok_or("include undo 실패")?;
    assert_eq!(to_string(engine.document())?, before_include, "poll_s 포함 원래 xref 복원");
    assert!(engine.can_undo(), "그 앞에 쌓인 undo 이력 유지");
    let redo = engine.redo(&(), &units).ok_or("include redo 실패")?;
    assert_eq!(to_string(engine.document())?, edited);

    let path = d.join("x.journal");
    let mut journal = Journal::start(&path, &base)?;
    journal.append(&[source, edit.clone()])?;
    journal.append(std::slice::from_ref(&undo))?;
    journal.append(&[redo])?;
    drop(journal);
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (4, true), "{:?}", rec.warnings);
    assert_eq!(rec.doc, *engine.document());
    // 편집과 되돌리기만 기록한 저널도 원래 xref 를 되살린다.
    let path = d.join("y.journal");
    let mut journal = Journal::start(&path, &base)?;
    journal.append(&[edit, undo])?;
    drop(journal);
    assert_eq!(to_string(&Journal::recover(&path)?.ok_or("저널 없음")?.doc)?, text);
    Ok(())
}

/// w7-c5 검토 1: 1.5 문서의 모르는 xref 키는 영역 오류가 아니고 값 캐시·하류 계산은 그대로다.
#[test]
fn regression_w7_legacy_include_with_custom_xref_still_provides_cached_values() -> TestResult {
    let v = doc_json(5, json!([
        {"id": "i", "type": "include", "calc_on": true, "path": "a.odpad", "mode": "values", "cached_at": {"at": "t", "values": {"a": "2"}}, "xref": {"custom": true}},
        {"id": "m", "type": "math", "calc_on": true, "source": "b := a * 2"}
    ]));
    let (doc, _) = from_str(&v.to_string())?;
    let units = UnitTable::builtin();
    let mut engine = Engine::new(doc);
    engine.recompute_all(&(), &units);
    let results = &engine.results().regions;
    assert!(!matches!(results.get("i").map(|e| &e.value), Some(Val::Error { .. })), "{:?}", results.get("i"));
    let Some(Val::Quantity { v, .. }) = results.get("m").map(|e| &e.value) else { return Err(format!("b 가 수량이 아님: {:?}", results.get("m")).into()) };
    assert_eq!(*v, 4.0);
    Ok(())
}

/// w7-c5 검토 1: 파일로 읽은 모양이 이상한 xref 는 문서도 영역도 오류로 만들지 않고, 수정 없는 저장에서 그대로 남는다.
#[test]
fn edge_w7_include_xref_odd_shapes_open_and_resave_unchanged() -> TestResult {
    let units = UnitTable::builtin();
    // W7-11: 모르는 안쪽 키만 있는 모양(`{"zz":..}`·`cache.zz`)은 이제 아는 xref 다 — 아는 키의 형이 틀린 것만 xref 없는 include 로 읽는다. 둘 다 원문 그대로 되쓴다.
    for (xref, known) in [(json!(5), false), (json!("x"), false), (json!([true]), false), (json!({"watch": "yes"}), false), (json!({"cache": []}), false), (json!({"cache": {"at": "t", "hash": 1}}), false), (json!({"cache": {"at": "t", "hash": "h", "zz": 1}}), true), (json!({"zz": {"b": 1}}), true)] {
        let text = pretty(&include_doc(7, xref.clone()))?;
        let (doc, _) = from_str(&text)?;
        let RegionBody::Include(spec) = &doc.sections[0].regions[1].body else { return Err("include 가 아님".into()) };
        assert!(pad_core::regions::include::parse(spec).is_ok_and(|p| p.xref.is_some() == known), "{xref}");
        let mut engine = Engine::new(doc);
        engine.recompute_all(&(), &units);
        assert!(!matches!(engine.results().regions.get("i1").map(|e| &e.value), Some(Val::Error { .. })), "{xref}: {:?}", engine.results().regions.get("i1"));
        assert_eq!(to_string(engine.document())?, text, "{xref}");
    }
    Ok(())
}
