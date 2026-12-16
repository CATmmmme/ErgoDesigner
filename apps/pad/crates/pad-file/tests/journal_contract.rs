//! op 저널 계약 시험 — design-plan 44줄(abort 뒤 복구)·2.2절(저장 안 한 편집을 덧붙이고 저장·닫기 때 지움)·P1 '저널 복구'에서 출발.
use pad_core::{DocMeta, Document, EditOp, Region, RegionBody, Section, SectionKind, apply_op};
use pad_file::{Journal, JournalWarning, write};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-jcontract", name)
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: source.into() }, extra: String::new(), ..Default::default() }
}

fn section(id: &str, regions: Vec<Region>) -> Section {
    Section { id: id.into(), name: None, kind: SectionKind::Flow, regions, children: vec![], extra: String::new(), ..Default::default() }
}

fn meta() -> DocMeta {
    DocMeta { title: "t".into(), format_version: pad_file::FORMAT_VERSION, units_system: "SI".into(), ..DocMeta::default() }
}

fn base() -> Document {
    Document {
        id: "d".into(),
        meta: meta(),
        sections: vec![section("s1", vec![math("a", "x := 1"), math("b", "y := 2")]), section("s2", vec![math("c", "z := 3")])],
        board: String::new(),
    }
}

fn set(region: &str, source: &str) -> EditOp {
    EditOp::SetSource { region: region.into(), source: source.into() }
}

/// 같은 id 삭제 뒤 재삽입·섹션 이동·맨 앞 삽입(after null)·특수 문자 source 가 섞인 순서.
fn mixed_ops() -> Vec<EditOp> {
    vec![
        set("a", "x := \"한글 😀\\n줄\n‘따옴표’\""),
        EditOp::DeleteRegion { region: "b".into() },
        EditOp::InsertRegion { section: "s1".into(), after: None, region: math("b", "y := 20") },
        EditOp::MoveRegion { region: "a".into(), to_section: "s2".into(), after: Some("c".into()) },
        EditOp::MoveRegion { region: "c".into(), to_section: "s1".into(), after: None },
        EditOp::InsertRegion { section: "s2".into(), after: None, region: math("n", "q := \"\"\"") },
        EditOp::DeleteRegion { region: "n".into() },
        EditOp::InsertRegion { section: "s2".into(), after: Some("a".into()), region: math("n", "q := 1") },
        set("n", ""),
        EditOp::MoveRegion { region: "b".into(), to_section: "s2".into(), after: Some("n".into()) },
    ]
}

fn apply_all(doc: &mut Document, ops: &[EditOp]) -> TestResult {
    for op in ops {
        apply_op(doc, op.clone()).map_err(|e| format!("{e}"))?;
    }
    Ok(())
}

#[test]
fn abandoned_journal_recovers_all_unsaved_edits_independent_of_original_file() -> TestResult {
    let d = dir("abandon")?;
    let (odpad, jp) = (d.join("a.odpad"), d.join("a.odpad.journal"));
    let mut mem = base();
    write(&odpad, &mem)?;
    let mut j = Journal::start(&jp, &mem)?;
    let ops = mixed_ops();
    // 하나씩, 묶음으로, 빈 묶음을 섞어 덧붙인다.
    j.append(&ops[..1])?;
    j.append(&[])?;
    j.append(&ops[1..4])?;
    for op in &ops[4..] {
        j.append(std::slice::from_ref(op))?;
    }
    apply_all(&mut mem, &ops)?;
    drop(j); // clear 없이 버림(강제 종료 흉내)

    let rec = Journal::recover(&jp)?.ok_or("저널이 있어야 함")?;
    assert_eq!((&rec.doc, rec.applied, rec.warnings.is_empty()), (&mem, ops.len(), true));

    fs::write(&odpad, "garbage")?;
    assert_eq!(Journal::recover(&jp)?.ok_or("저널")?.doc, mem, "원본이 바뀌어도");
    fs::remove_file(&odpad)?;
    assert_eq!(Journal::recover(&jp)?.ok_or("저널")?.doc, mem, "원본이 지워져도");
    Ok(())
}

#[test]
fn clear_removes_journal_and_restart_does_not_replay_old_ops() -> TestResult {
    let d = dir("clear")?;
    let jp = d.join("a.odpad.journal");
    let mut mem = base();
    let mut j = Journal::start(&jp, &mem)?;
    let ops = mixed_ops();
    j.append(&ops)?;
    apply_all(&mut mem, &ops)?;
    j.clear()?;
    assert!(!jp.exists());
    assert!(Journal::recover(&jp)?.is_none());

    // 저장된 문서(mem)를 바탕으로 새로 시작 — 이전 op 가 다시 적용되면 안 된다.
    let _j2 = Journal::start(&jp, &mem)?;
    let rec = Journal::recover(&jp)?.ok_or("저널")?;
    assert_eq!((rec.doc, rec.applied, rec.warnings.is_empty()), (mem, 0, true));
    Ok(())
}

#[test]
fn every_truncation_point_recovers_complete_ops_without_panic() -> TestResult {
    let d = dir("trunc")?;
    let (jp, cut) = (d.join("a.odpad.journal"), d.join("cut.journal"));
    let mut j = Journal::start(&jp, &base())?;
    let ops = mixed_ops();
    j.append(&ops)?;
    drop(j);
    let bytes = fs::read(&jp)?;
    let head_end = bytes.iter().position(|b| *b == b'\n').ok_or("머리 줄")? + 1;

    // 기대 문서: ops 앞 k 개를 적용한 것.
    let mut expect = vec![base()];
    for op in &ops {
        let mut next = expect.last().cloned().ok_or("expect")?;
        apply_all(&mut next, std::slice::from_ref(op))?;
        expect.push(next);
    }
    for p in 0..=bytes.len() {
        fs::write(&cut, &bytes[..p])?;
        let r = Journal::recover(&cut);
        if p < head_end {
            assert!(r.is_err(), "머리가 끊긴 p={p} 는 오류여야 함");
            continue;
        }
        let rec = r?.ok_or("저널")?;
        let complete = bytes[head_end..p].iter().filter(|b| **b == b'\n').count();
        let at_boundary = p == head_end || bytes[p - 1] == b'\n';
        assert_eq!(rec.applied, complete, "p={p}");
        assert_eq!(rec.doc, expect[complete], "p={p}");
        assert_eq!(rec.warnings, if at_boundary { vec![] } else { vec![JournalWarning::TornTail] }, "p={p}");
    }
    Ok(())
}

#[test]
fn empty_base_zero_ops_and_special_characters() -> TestResult {
    let d = dir("edge")?;
    let jp = d.join("e.journal");
    let empty = Document { meta: meta(), ..Document::default() };
    drop(Journal::start(&jp, &empty)?);
    let rec = Journal::recover(&jp)?.ok_or("저널")?;
    assert_eq!((rec.doc, rec.applied, rec.warnings.is_empty()), (empty, 0, true));

    let tricky = "라벨 := \"안녕 😀\\\"\"\n다음줄\t\u{1}\r\n끝";
    let mut mem = base();
    let mut j = Journal::start(&jp, &mem)?;
    let op = set("a", tricky);
    j.append(std::slice::from_ref(&op))?;
    apply_all(&mut mem, &[op])?;
    assert_eq!(Journal::recover(&jp)?.ok_or("저널")?.doc, mem);
    Ok(())
}

#[test]
fn large_journal_of_5000_ops_recovers() -> TestResult {
    let d = dir("big")?;
    let jp = d.join("big.journal");
    let mut mem = base();
    let mut j = Journal::start(&jp, &mem)?;
    let ops: Vec<EditOp> = (0..5000).map(|i| set(["a", "b", "c"][i % 3], &format!("v{i} := {i}"))).collect();
    for chunk in ops.chunks(250) {
        j.append(chunk)?;
    }
    apply_all(&mut mem, &ops)?;
    let rec = Journal::recover(&jp)?.ok_or("저널")?;
    assert_eq!((rec.doc, rec.applied, rec.warnings.is_empty()), (mem, 5000, true));
    Ok(())
}

#[test]
fn invalid_inputs_never_panic() -> TestResult {
    let d = dir("invalid")?;
    let p = d.join("x.journal");
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("빈 파일", vec![]),
        ("다른 판", b"{\"journal\":12,\"base\":\"{}\"}\n".to_vec()),
        ("머리 없음(op 만)", b"{\"op\":\"delete_region\",\"region\":\"a\"}\n".to_vec()),
        ("LF 만", b"\n".to_vec()),
        ("바이너리 쓰레기", (0..=255u8).cycle().take(2000).collect()),
        ("잘못된 UTF-8", vec![0xff, 0xfe, b'\n', 0xc3]),
        ("머리에 base 없음", b"{\"journal\":1}\n".to_vec()),
        ("base 가 문서 아님", b"{\"journal\":1,\"base\":\"not json\"}\n".to_vec()),
    ];
    for (name, bytes) in cases {
        fs::write(&p, &bytes)?;
        let r = std::panic::catch_unwind(|| Journal::recover(&p)).map_err(|_| format!("{name}: 패닉"))?;
        assert!(r.is_err(), "{name}: 오류여야 함");
    }
    Ok(())
}
