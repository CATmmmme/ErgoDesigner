//! W8-5 P5-MC2 '의존성 순서로 바꾸기': `.mcdx` 가져오기(MC1) → `pad_core::convert::plan_reorder` → Batch 한 번 적용 → 되돌리기 한 번.
//! 시험용 `.mcdx` 는 mcdx_mc1.rs 와 같은 방식으로 이 파일이 zip 으로 직접 만든다(받은 예제 파일은 저장소에 없다, 아래 도우미는 그 파일의 것을 줄인 복사).
use std::{
    error::Error,
    io::{Cursor, Write},
};

use pad_core::{Document, EditOp, Engine, SectionKind, Value, convert::plan_reorder};
use pad_file::{Journal, mcdx, to_string};
use pad_units::UnitTable;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn Error>>;

const WS_NS: &str = r#"xmlns="http://schemas.mathsoft.com/worksheet50" xmlns:ml="http://schemas.mathsoft.com/math50" xmlns:u="http://schemas.mathsoft.com/units10""#;
const REL_TYPE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

fn mcdx_of(regions: &str) -> Vec<u8> {
    let ws = format!(r#"<?xml version="1.0" encoding="utf-8"?><worksheet msg-id="NoMessage" {WS_NS}><regions>{regions}</regions></worksheet>"#);
    let rels = format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Type="{REL_TYPE}" Target="/mathcad/worksheet.xml" Id="R0"/></Relationships>"#);
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [("_rels/.rels", rels.as_bytes()), ("mathcad/worksheet.xml", ws.as_bytes())] {
        w.start_file(name, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)).expect("start_file");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish").into_inner()
}

fn ident(name: &str) -> String {
    format!(r#"<ml:id labels="VARIABLE" xml:space="preserve">{name}</ml:id>"#)
}

/// `이름 := 정수` 또는 `이름 := 왼쪽*오른쪽` 같은 영역 하나(위치는 줄 번호 순서).
fn def(line: u32, name: &str, rhs: &str) -> String {
    let math = format!(r#"<math resultRef="0"><ml:define>{}{rhs}</ml:define></math>"#, ident(name));
    format!(r#"<region region-id="{line}" top="{}" left="0" actualWidth="90" actualHeight="25">{math}</region>"#, f64::from(line) * 19.2)
}

fn num(v: &str) -> String {
    format!("<ml:real>{v}</ml:real>")
}

fn op(name: &str, a: &str, b: &str) -> String {
    format!("<ml:apply><ml:{name} />{}{}</ml:apply>", term(a), term(b))
}

fn term(t: &str) -> String {
    if t.chars().all(|c| c.is_ascii_digit()) { num(t) } else { ident(t) }
}

/// z := w*2 (w 는 뒤에서 정의) · a := 2 · b := a*3 · a := 5 · c := a+b · w := 7 · d := c+w
fn order_dependent() -> Vec<u8> {
    let body = [
        def(1, "z", &op("mult", "w", "2")),
        def(2, "a", &num("2")),
        def(3, "b", &op("mult", "a", "3")),
        def(4, "a", &num("5")),
        def(5, "c", &op("plus", "a", "b")),
        def(6, "w", &num("7")),
        def(7, "d", &op("plus", "c", "w")),
    ]
    .concat();
    mcdx_of(&body)
}

fn units() -> UnitTable {
    UnitTable::builtin()
}

#[test]
fn golden_import_then_reorder_reports_changes_applies_in_one_batch_and_undoes_in_one() -> TestResult {
    let imported = mcdx::import(&order_dependent())?;
    let doc = imported.doc.clone();
    assert_eq!(doc.sections[0].kind, SectionKind::Sequential);
    let plan = plan_reorder(&doc, &(), &units())?;
    // 값이 달라지는 영역은 z 하나(오류 → 14). 단계 구간은 a 를 다시 정의한 r2~r5.
    assert_eq!(plan.changes.iter().map(|c| c.region.as_str()).collect::<Vec<_>>(), ["r1"]);
    assert_eq!(plan.changes[0].after, "14");
    assert_eq!(plan.kept.len(), 1);
    assert_eq!(plan.kept[0].regions, ["r2", "r3", "r4", "r5"]);
    assert_eq!(plan.moved, ["r1", "r6", "r7"]);
    assert_eq!(plan.forward.iter().map(|f| (f.region.as_str(), f.name.as_str(), f.defined_in.as_str())).collect::<Vec<_>>(), [("r1", "w", "r6")]);

    let u = units();
    let mut engine = Engine::new(doc.clone());
    engine.recompute_all(&(), &u);
    let before_c = engine.results().regions["r5"].value.clone();
    engine.apply(plan.op.clone().ok_or("op 없음")?, &(), &u)?;
    assert_eq!(engine.document().sections[0].kind, SectionKind::Flow);
    assert_eq!(engine.results().regions["r1"].value, Value::number(14.0));
    assert_eq!(engine.results().regions["r5"].value, before_c, "구간 안 값은 그대로(a := 5 → c = 11)");
    assert_eq!(engine.results().regions["r7"].value, Value::number(18.0));
    assert!(engine.undo(&(), &u).is_some());
    assert_eq!(engine.document(), &doc, "되돌리기 한 번에 원복");
    assert!(engine.undo(&(), &u).is_none());
    Ok(())
}

#[test]
fn golden_document_that_is_one_redefinition_span_has_nothing_to_convert() -> TestResult {
    // 규칙서 §11-1: a := 2, b := a*3, a := 5, c := a+b — 영역 전체가 재정의 구간이다.
    let body = [def(10, "a", &num("2")), def(11, "b", &op("mult", "a", "3")), def(12, "a", &num("5")), def(13, "c", &op("plus", "a", "b"))].concat();
    let doc = mcdx::import(&mcdx_of(&body))?.doc;
    let plan = plan_reorder(&doc, &(), &units())?;
    assert!(plan.op.is_none() && plan.changes.is_empty() && plan.moved.is_empty(), "{plan:?}");
    Ok(())
}

#[test]
fn golden_independent_regions_move_without_any_value_change() -> TestResult {
    let body = [def(1, "k", &num("4")), def(2, "a", &num("2")), def(3, "b", &op("mult", "a", "k")), def(4, "a", &num("5")), def(5, "c", &op("plus", "a", "b")), def(6, "m", &op("mult", "c", "2"))].concat();
    let doc = mcdx::import(&mcdx_of(&body))?.doc;
    let plan = plan_reorder(&doc, &(), &units())?;
    assert!(plan.op.is_some());
    assert!(plan.changes.is_empty(), "{:?}", plan.changes);
    assert_eq!(plan.moved, ["r1", "r6"]);
    Ok(())
}

#[test]
fn regression_batch_survives_the_journal_and_the_odpad_file() -> TestResult {
    let doc = mcdx::import(&order_dependent())?.doc;
    let plan = plan_reorder(&doc, &(), &units())?;
    let batch = plan.op.ok_or("op 없음")?;
    let mut expected = doc.clone();
    pad_core::apply_op(&mut expected, batch.clone())?;

    let dir = std::env::temp_dir().join(format!("pad-mc2-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("a.journal");
    let mut journal = Journal::start(&path, &doc)?;
    journal.append(std::slice::from_ref(&batch))?;
    drop(journal);
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (1, true), "{:?}", rec.warnings);
    assert_eq!(rec.doc, expected);
    std::fs::remove_dir_all(&dir)?;

    let (back, warnings) = pad_file::from_str(&to_string(&expected)?)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(back.sections[0].kind, SectionKind::Flow);
    assert_eq!(back.sections[0].children[0].kind, SectionKind::Sequential);
    assert!(matches!(&batch, EditOp::Batch { ops } if ops.len() == 1));
    Ok(())
}

#[test]
fn edge_empty_broken_and_regionless_inputs() -> TestResult {
    assert!(mcdx::import(&[]).is_err());
    assert!(mcdx::import(b"PK\x03\x04 not a zip").is_err());
    let empty = mcdx::import(&mcdx_of(""))?.doc;
    assert!(plan_reorder(&empty, &(), &units())?.op.is_none(), "영역이 없으면 바꿀 것이 없다");
    assert!(plan_reorder(&Document::default(), &(), &units())?.op.is_none());
    Ok(())
}
