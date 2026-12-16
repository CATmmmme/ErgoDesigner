//! op 저널 시험 — design-plan 2.2 '저장 안 한 편집은 op 저널에 덧붙이고 정상 저장·닫기 때 지운다'에서 출발한다.
use pad_core::{DocMeta, Document, EditOp, Region, RegionBody, Section, SectionKind, apply_op};
use pad_file::{Error, Journal, JournalWarning, from_str, to_string};
use std::{error::Error as StdError, fs, io::Write, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-journal", name)
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: source.into() }, extra: String::new(), ..Default::default() }
}

fn text(id: &str) -> Region {
    let body = r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"본문 \"x\""}]}]}"#;
    Region { id: id.into(), calc_on: false, show_steps: false, body: RegionBody::Text(body.into()), extra: String::new(), ..Default::default() }
}

fn section(id: &str, regions: Vec<Region>, children: Vec<Section>) -> Section {
    Section { id: id.into(), name: None, kind: SectionKind::Flow, regions, children, extra: String::new(), ..Default::default() }
}

fn base() -> Document {
    Document {
        id: "d".into(),
        meta: DocMeta { title: "t".into(), format_version: pad_file::FORMAT_VERSION, units_system: "SI".into(), ..DocMeta::default() },
        sections: vec![
            section("s1", vec![math("a", "x := 1"), math("b", "y := x + 1"), text("c")], vec![section("s1c", vec![math("d", "z := 2")], vec![])]),
            section("s2", vec![math("e", "w := 3")], vec![]),
        ],
        board: String::new(),
    }
}

/// 결정적 난수(외부 의존성 없음).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        usize::try_from(self.0 >> 33).unwrap_or(0) % n.max(1)
    }
}

fn region_ids(doc: &Document) -> Vec<String> {
    fn walk(s: &Section, out: &mut Vec<String>) {
        out.extend(s.regions.iter().map(|r| r.id.clone()));
        s.children.iter().for_each(|c| walk(c, out));
    }
    let mut out = Vec::new();
    doc.sections.iter().for_each(|s| walk(s, &mut out));
    out
}

fn random_op(rng: &mut Lcg, doc: &Document, fresh: &mut usize) -> EditOp {
    let ids = region_ids(doc);
    let pick = |rng: &mut Lcg, v: &[String]| v.get(rng.next(v.len())).cloned().unwrap_or_default();
    let sections = ["s1", "s1c", "s2"].map(String::from);
    let after = |rng: &mut Lcg| if rng.next(3) == 0 { None } else { Some(pick(rng, &ids)) };
    match rng.next(4) {
        0 => EditOp::SetSource { region: pick(rng, &ids), source: format!("v{} := {} \"é\\n\"", rng.next(9), rng.next(100)) },
        1 => {
            *fresh += 1;
            let region = if rng.next(2) == 0 { math(&format!("n{fresh}"), "q := 9") } else { text(&format!("n{fresh}")) };
            EditOp::InsertRegion { section: pick(rng, &sections), after: after(rng), region }
        }
        2 => EditOp::DeleteRegion { region: pick(rng, &ids) },
        _ => EditOp::MoveRegion { region: pick(rng, &ids), to_section: pick(rng, &sections), after: after(rng) },
    }
}

#[test]
fn random_ops_with_undo_recover_equals_memory() -> TestResult {
    for seed in 1..=5u64 {
        let path = dir(&format!("random{seed}"))?.join("a.odpad.journal");
        let mut doc = base();
        let mut journal = Journal::start(&path, &doc)?;
        let (mut rng, mut fresh) = (Lcg(seed), 0);
        let (mut undo, mut applied) = (Vec::<EditOp>::new(), Vec::<EditOp>::new());
        while applied.len() < 20 {
            // 다섯 번에 한 번은 undo: 그때 적용된 역 op 가 저널에 간다.
            let op = match undo.pop().filter(|_| rng.next(5) == 0) {
                Some(inverse) => inverse,
                None => random_op(&mut rng, &doc, &mut fresh),
            };
            let Ok(inverse) = apply_op(&mut doc, op.clone()) else { continue };
            undo.push(inverse);
            applied.push(op);
        }
        // 한 호출에 여러 op, 나머지는 하나씩.
        journal.append(&applied[..7])?;
        for op in &applied[7..] {
            journal.append(std::slice::from_ref(op))?;
        }
        drop(journal); // 지우지 않고 버림 = 비정상 종료

        let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
        assert_eq!(rec.doc, doc, "seed {seed}");
        assert_eq!((rec.applied, rec.warnings.is_empty()), (20, true));
    }
    Ok(())
}

fn started(name: &str, ops: &[EditOp]) -> Result<(PathBuf, Document), Box<dyn StdError>> {
    let path = dir(name)?.join("a.odpad.journal");
    let mut doc = base();
    let mut journal = Journal::start(&path, &doc)?;
    for op in ops {
        apply_op(&mut doc, op.clone())?;
    }
    journal.append(ops)?;
    Ok((path, doc))
}

fn set(region: &str, source: &str) -> EditOp {
    EditOp::SetSource { region: region.into(), source: source.into() }
}

#[test]
fn torn_last_line_is_dropped_with_warning() -> TestResult {
    let (path, expect) = started("torn", &[set("a", "x := 5")])?;
    // 둘째 op 를 LF 없이 반쯤 쓴 상태(쓰는 중 종료). 멀티바이트 글자 한가운데서 끊는다.
    let cut = br#"{"op":"set_source","region":"b","source":"\xea"#;
    let mut f = fs::OpenOptions::new().append(true).open(&path)?;
    f.write_all(&cut[..cut.len()])?;
    f.write_all(&[0xEC, 0x95])?; // '안' 의 앞 2바이트
    drop(f);
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, expect);
    assert_eq!((rec.applied, rec.warnings), (1, vec![JournalWarning::TornTail]));
    Ok(())
}

#[test]
fn complete_json_without_lf_is_still_torn() -> TestResult {
    let (path, expect) = started("nolf", &[set("a", "x := 5")])?;
    fs::OpenOptions::new().append(true).open(&path)?.write_all(br#"{"op":"delete_region","region":"b"}"#)?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!((rec.doc, rec.warnings), (expect, vec![JournalWarning::TornTail]));
    Ok(())
}

#[test]
fn corrupt_middle_line_recovers_up_to_it() -> TestResult {
    let (path, expect) = started("middle", &[set("a", "x := 5")])?;
    let mut f = fs::OpenOptions::new().append(true).open(&path)?;
    f.write_all(b"{\"op\":\"set_source\",\"reg}}}\n")?; // 3번째 줄 깨짐
    f.write_all(b"{\"op\":\"delete_region\",\"region\":\"b\"}\n")?; // 멀쩡해도 앞이 깨졌으니 적용 안 함
    drop(f);
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, expect);
    assert_eq!((rec.applied, rec.warnings), (1, vec![JournalWarning::CorruptLine { line: 3 }]));
    Ok(())
}

#[test]
fn unknown_op_and_rejected_op_stop_recovery() -> TestResult {
    let (path, expect) = started("rejected", &[set("a", "x := 5")])?;
    let mut f = fs::OpenOptions::new().append(true).open(&path)?;
    f.write_all(b"{\"op\":\"delete_region\",\"region\":\"nope\"}\n")?;
    f.write_all(b"{\"op\":\"delete_region\",\"region\":\"b\"}\n")?;
    drop(f);
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, expect);
    assert!(matches!(rec.warnings.as_slice(), [JournalWarning::OpRejected { line: 3, .. }]), "{:?}", rec.warnings);

    let (path, _) = started("unknownop", &[])?;
    fs::OpenOptions::new().append(true).open(&path)?.write_all(b"{\"op\":\"fly\"}\n")?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.warnings, vec![JournalWarning::CorruptLine { line: 2 }]);
    Ok(())
}

#[test]
fn broken_head_is_error() -> TestResult {
    let d = dir("head")?;
    let (path, _) = started("head-src", &[set("a", "x := 5")])?;
    let good = fs::read_to_string(&path)?;
    let cases: [(&str, String); 7] = [
        ("garbage", "not json\n".into()),
        ("no_lf", good.lines().next().unwrap_or_default().into()),
        ("not_object", "[1]\n".into()),
        ("bad_version", good.replacen("\"journal\":12", "\"journal\":13", 1)),
        ("no_base", "{\"journal\":1}\n".into()),
        ("bad_base", "{\"journal\":1,\"base\":\"{}\"}\n".into()),
        ("truncated_head", good[..good.len() / 2].into()),
    ];
    for (name, content) in cases {
        let p = d.join(format!("{name}.journal"));
        fs::write(&p, content)?;
        assert!(Journal::recover(&p).is_err(), "{name}");
    }
    let empty = d.join("empty.journal");
    fs::write(&empty, b"")?;
    assert!(matches!(Journal::recover(&empty), Err(Error::Empty)));
    Ok(())
}

// 4판 코드가 3판 저널(손으로 쓴 3판 op 줄)을 그대로 재생한다 — 판을 올려도 옛 저널을 잃지 않는다.
#[test]
fn regression_v3_journal_replays_under_v4_code() -> TestResult {
    let d = dir("v3-compat")?;
    let p = d.join("v3.journal");
    let lines = [
        r#"{"op":"set_source","region":"a","source":"x := 5"}"#,
        r#"{"op":"set_layout","region":"a","canvas":{"x":1.0,"y":2.0,"w":30.0,"h":4.0}}"#,
        r#"{"op":"move_region","region":"b","to_section":"s2","after":null}"#,
        r#"{"op":"delete_region","region":"e"}"#,
    ];
    let head = serde_json::json!({"journal": 3, "base": to_string(&base())?}).to_string();
    fs::write(&p, format!("{head}\n{}\n", lines.join("\n")))?;
    let mut want = base();
    for op in [
        set("a", "x := 5"),
        EditOp::SetLayout { region: "a".into(), canvas: Some(pad_core::Canvas { x: 1.0, y: 2.0, w: 30.0, h: 4.0 }) },
        EditOp::MoveRegion { region: "b".into(), to_section: "s2".into(), after: None },
        EditOp::DeleteRegion { region: "e".into() },
    ] {
        apply_op(&mut want, op)?;
    }
    let rec = Journal::recover(&p)?.ok_or("저널")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (4, true));
    assert_eq!(rec.doc, want);
    Ok(())
}

#[test]
fn clear_then_recover_is_none() -> TestResult {
    let path = dir("clear")?.join("a.odpad.journal");
    assert!(Journal::recover(&path)?.is_none(), "처음부터 없음");
    let mut journal = Journal::start(&path, &base())?;
    journal.append(&[set("a", "x := 5")])?;
    journal.clear()?;
    assert!(!path.exists());
    assert!(Journal::recover(&path)?.is_none());
    Journal::discard(&path)?; // 없어도 성공

    Journal::start(&path, &base())?;
    Journal::discard(&path)?;
    assert!(Journal::recover(&path)?.is_none());
    Ok(())
}

#[test]
fn start_replaces_existing_journal() -> TestResult {
    let (path, _) = started("replace", &[set("a", "x := 5")])?;
    Journal::start(&path, &base())?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!((rec.doc, rec.applied), (base(), 0));
    Ok(())
}

#[test]
fn unknown_regions_and_keys_in_base_and_ops_round_trip() -> TestResult {
    let text_in = r#"{
  "id": "d",
  "future_root": {"k": [1, 2.50, 1e5]},
  "meta": {"title": "t", "format_version": {"major": 1, "minor": 7, "f": true}, "units_system": "SI", "m_extra": 7},
  "sections": [{
    "id": "s1", "kind": "flow", "s_extra": "x",
    "regions": [
      {"id": "a", "type": "math", "calc_on": true, "source": "x := 1", "r_extra": {"z": 1}},
      {"id": "g", "type": "graph", "calc_on": false, "series": [1, 2], "z": null}
    ],
    "children": []
  }]
}"#;
    let (mut doc, _) = from_str(text_in)?;
    let path = dir("unknown")?.join("a.odpad.journal");
    let mut journal = Journal::start(&path, &doc)?;
    // 모르는 키가 있는 영역을 op 로 넣고(그 영역의 모르는 키도 보존), 기존 영역을 지우고 옮긴다.
    let (carrier, _) = from_str(&text_in.replace("\"id\": \"a\"", "\"id\": \"a2\"").replace("\"id\": \"g\"", "\"id\": \"g2\""))?;
    let extra_math = carrier.sections[0].regions[0].clone();
    let unknown = carrier.sections[0].regions[1].clone();
    let ops = [
        EditOp::InsertRegion { section: "s1".into(), after: None, region: extra_math },
        EditOp::InsertRegion { section: "s1".into(), after: Some("a".into()), region: unknown },
        EditOp::MoveRegion { region: "g".into(), to_section: "s1".into(), after: None },
        EditOp::DeleteRegion { region: "a".into() },
    ];
    for op in &ops {
        apply_op(&mut doc, op.clone())?;
    }
    journal.append(&ops)?;
    drop(journal);
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, doc);
    assert_eq!(to_string(&rec.doc)?, to_string(&doc)?);
    let out = to_string(&rec.doc)?;
    for needle in ["future_root", "m_extra", "s_extra", "r_extra", "\"series\"", "1e+5", "2.50", "\"minor\": 7"] {
        assert!(out.contains(needle), "{needle} 보존: {out}");
    }
    Ok(())
}

// pad-a2 2회차 2: 중간 상태만 깊이 한도(127단)를 넘는 옛 저널도 후속 편집까지 끝까지 복구한다.
#[test]
fn regression_recover_continues_past_transient_over_depth_state() -> TestResult {
    let body = |n: usize| format!("{}0{}", r#"{"a":"#.repeat(n), "}".repeat(n)); // 저널은 글 body 를 JSON 객체로만 받는다
    let t = |n: usize| Region { id: "t".into(), body: RegionBody::Text(body(n)), ..Default::default() };
    let deep = Document {
        sections: vec![section("s", vec![t(122), math("m", "x := 1")], vec![section("c", vec![], vec![])])],
        ..base()
    };
    to_string(&deep)?; // 시작 문서는 저장 가능
    let path = dir("transient-depth")?.join("a.odpad.journal");
    let ops = [
        EditOp::MoveRegion { region: "t".into(), to_section: "c".into(), after: None }, // 129단 — 중간 상태
        EditOp::SetBody { region: "t".into(), body: body(120) },                        // 127단
        EditOp::SetSource { region: "m".into(), source: "x := 2".into() },
    ];
    let mut journal = Journal::start(&path, &deep)?;
    journal.append(&ops)?;
    drop(journal);
    let rec = Journal::recover(&path)?.ok_or("저널")?;
    assert_eq!((rec.applied, rec.warnings.is_empty()), (3, true), "{:?}", rec.warnings);
    assert_eq!(from_str(&to_string(&rec.doc)?)?.0, rec.doc, "복구 문서가 저장 왕복");
    Ok(())
}

#[test]
fn deepest_allowed_document_survives_in_head() -> TestResult {
    // 파일에 담을 수 있는 최대 중첩(섹션 61단) 문서도 머리에 넣어 복구된다 — base 를 문자열로 둔 이유.
    let mut leaf = section("n61", vec![math("r", "x := 1")], vec![]);
    for i in (0..61).rev() {
        leaf = section(&format!("n{i}"), vec![], vec![leaf]);
    }
    let deep = Document { sections: vec![leaf], ..base() };
    to_string(&deep)?;
    let path = dir("deep")?.join("a.odpad.journal");
    Journal::start(&path, &deep)?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, deep);
    Ok(())
}

#[test]
fn second_start_on_same_path_is_refused_and_first_keeps_working() -> TestResult {
    let d = dir("twice")?;
    let path = d.join("a.odpad.journal");
    let mut first = Journal::start(&path, &base())?;
    // 철자만 다른 같은 경로도 같은 저널이다.
    let spelled = d.join(".").join("a.odpad.journal");
    for p in [&path, &spelled] {
        assert!(matches!(Journal::start(p, &base()), Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::AlreadyExists));
        assert!(Journal::discard(p).is_err(), "열린 저널은 discard 로 못 지움");
    }
    first.append(&[set("a", "x := 5")])?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.applied, 1, "첫 저널의 덧붙이기가 살아 있는 파일로 간다");
    first.clear()?;
    assert!(!path.exists());

    // 놓거나 지운 뒤에는 다시 시작할 수 있고, 앞 저널의 clear 가 뒤 저널을 지우지 않는다.
    let second = Journal::start(&path, &base())?;
    drop(second);
    let third = Journal::start(&path, &base())?;
    assert!(path.exists());
    third.clear()?;
    Ok(())
}

#[test]
fn recovery_passes_document_warnings_from_base_and_inserted_regions() -> TestResult {
    let newer = r#"{"id":"d","meta":{"format_version":{"major":1,"minor":11}},"sections":[{"id":"s1","kind":"flow","regions":[{"id":"g","type":"graph"}],"children":[],"s_extra":1}]}"#;
    let (mut doc, _) = from_str(newer)?;
    let path = dir("warnings")?.join("a.odpad.journal");
    let mut journal = Journal::start(&path, &doc)?;
    let (carrier, _) = from_str(r#"{"id":"d","meta":{"format_version":{"major":1,"minor":1}},"sections":[{"id":"s1","regions":[{"id":"h","type":"plot3"},{"id":"m","type":"math","source":"a","k":1}]}]}"#)?;
    let ops = [
        EditOp::InsertRegion { section: "s1".into(), after: None, region: carrier.sections[0].regions[0].clone() },
        EditOp::InsertRegion { section: "s1".into(), after: None, region: carrier.sections[0].regions[1].clone() },
        EditOp::DeleteRegion { region: "nope".into() }, // 적용 못 하는 줄의 경고는 싣지 않는다
    ];
    for op in &ops[..2] {
        apply_op(&mut doc, op.clone())?;
    }
    journal.append(&ops)?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    use pad_file::Warning;
    let w = &rec.doc_warnings;
    assert!(w.contains(&Warning::NewerMinor { file: (1, 11) }), "{w:?}");
    assert!(w.contains(&Warning::UnknownRegion { id: "g".into(), kind: "graph".into() }), "{w:?}");
    assert!(w.contains(&Warning::UnknownRegion { id: "h".into(), kind: "plot3".into() }), "{w:?}");
    assert!(w.iter().any(|x| matches!(x, Warning::UnknownKeys { keys, .. } if keys == &["k"])), "{w:?}");
    assert_eq!(w.len(), 5, "{w:?}"); // 위 넷 + 바탕 구역의 모르는 키 s_extra
    assert_eq!(rec.warnings.len(), 1);
    Ok(())
}

/// SetSelector 도 저널을 왕복한다: 셀렉터 영역을 넣고 핀·selection 을 바꾸고(한글·따옴표·핀 순서 포함) 그 역(undo 로 적용된 op)까지 덧붙여 복구하면 메모리와 같다.
#[test]
fn set_selector_round_trips_through_the_journal_with_pin_order() -> TestResult {
    use pad_core::SelectorSpec;
    let path = dir("set-selector")?.join("a.odpad.journal");
    let mut doc = base();
    let mut journal = Journal::start(&path, &doc)?;
    let region = Region { id: "R".into(), calc_on: true, show_steps: false, body: RegionBody::Selector(SelectorSpec { tool_id: "ballscrew".into(), ..SelectorSpec::default() }), extra: String::new(), ..Default::default() };
    let pairs = |l: &[(&str, &str)]| l.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect::<Vec<_>>();
    let ops = [
        EditOp::InsertRegion { section: "s2".into(), after: None, region },
        EditOp::SetSelector {
            region: "R".into(),
            inputs: pairs(&[("stroke_mm", "0.6 m"), ("model", "\"BNK \\\"é\\\"\""), ("mass_kg", "질량")]),
            selection: r#"{"model":"BNK"}"#.into(),
            workbench: None,
        },
        EditOp::SetSelector { region: "R".into(), inputs: vec![], selection: String::new(), workbench: None },
    ];
    for op in &ops {
        apply_op(&mut doc, op.clone())?;
    }
    journal.append(&ops)?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, doc);
    assert_eq!((rec.applied, rec.warnings.is_empty()), (3, true));
    // 가운데 상태도 핀 순서가 그대로여야 한다: 둘째 op 까지만 저널에 쓴 판.
    let mid = dir("set-selector-mid")?.join("a.odpad.journal");
    let mut expect = base();
    let mut j2 = Journal::start(&mid, &expect)?;
    for op in &ops[..2] {
        apply_op(&mut expect, op.clone())?;
    }
    j2.append(&ops[..2])?;
    let got = Journal::recover(&mid)?.ok_or("저널이 있어야 함")?;
    assert_eq!(got.doc, expect);
    Ok(())
}

// W6-8 X5: 영역 메모·태그 op 가 저널을 거쳐 그대로 재생되고, 모양이 틀린 줄은 재생하지 않고 경고한다.
#[test]
fn regression_set_metadata_op_round_trips_through_the_journal() -> TestResult {
    let d = dir("set-metadata")?;
    let op = EditOp::SetMetadata { region: "a".into(), tags: vec!["검토".into(), "승인 \"전\"".into()], memo: "둘째 줄\n있음".into() };
    let path = d.join("m.journal");
    let mut journal = Journal::start(&path, &base())?;
    journal.append(std::slice::from_ref(&op))?;
    drop(journal);
    let rec = Journal::recover(&path)?.ok_or("저널")?;
    let mut want = base();
    apply_op(&mut want, op)?;
    assert_eq!((rec.applied, rec.doc), (1, want));
    Ok(())
}

#[test]
fn edge_malformed_set_metadata_lines_are_not_replayed() -> TestResult {
    let d = dir("set-metadata-bad")?;
    let head = serde_json::json!({"journal": 6, "base": to_string(&base())?}).to_string();
    for (name, line) in [
        ("tags_not_array", r#"{"op":"set_metadata","region":"a","tags":"x","memo":""}"#),
        ("tag_not_string", r#"{"op":"set_metadata","region":"a","tags":[1],"memo":""}"#),
        ("no_memo", r#"{"op":"set_metadata","region":"a","tags":[]}"#),
    ] {
        let p = d.join(format!("{name}.journal"));
        fs::write(&p, format!("{head}\n{line}\n"))?;
        let rec = Journal::recover(&p)?.ok_or("저널")?;
        assert_eq!((rec.applied, rec.doc), (0, base()), "{name}: 틀린 줄은 재생하지 않는다");
        assert!(!rec.warnings.is_empty(), "{name}: 경고가 있어야 한다");
    }
    Ok(())
}

// W7-10 X4b: 문서 스타일 op(set_styles)가 저널 8판 안에서 쓰이고 읽혀 같은 문서가 되며, 모양이 틀린 줄은 재생하지 않는다. 스타일 없는 옛 문서는 바이트 그대로 왕복한다.
const STYLES: &str = r#"{"version":1,"text":[{"name":"강조","size":16}],"rules":{"kind":{"text":"강조"},"region":{}}}"#;

#[test]
fn regression_set_styles_op_round_trips_through_the_journal_in_version_8() -> TestResult {
    let d = dir("set-styles")?;
    let op = EditOp::SetStyles { styles: STYLES.into() };
    let path = d.join("s.journal");
    let mut journal = Journal::start(&path, &base())?;
    journal.append(std::slice::from_ref(&op))?;
    drop(journal);
    assert!(fs::read_to_string(&path)?.contains(r#""journal":12"#), "저널은 늘 현재 판(12)으로 열린다 — 8 은 문서 설정 op, 9 는 쓴 줄 op, 10 은 작업대 상태 키, 11 은 교재 인용 kind op, 12 는 보드 board_patch op");
    let rec = Journal::recover(&path)?.ok_or("저널")?;
    let mut want = base();
    apply_op(&mut want, op)?;
    assert_eq!((rec.applied, rec.doc.clone()), (1, want));
    assert_eq!(rec.doc.meta.styles, STYLES);
    Ok(())
}

#[test]
fn edge_malformed_set_styles_lines_are_not_replayed() -> TestResult {
    let d = dir("set-styles-bad")?;
    let head = serde_json::json!({"journal": 7, "base": to_string(&base())?}).to_string();
    for (name, line) in [
        ("no_styles", r#"{"op":"set_styles"}"#),
        ("styles_not_string", r#"{"op":"set_styles","styles":{"a":1}}"#),
        ("broken_json", r#"{"op":"set_styles","styles":"{"}"#),
    ] {
        let p = d.join(format!("{name}.journal"));
        fs::write(&p, format!("{head}\n{line}\n"))?;
        let rec = Journal::recover(&p)?.ok_or("저널")?;
        assert_eq!((rec.applied, rec.doc), (0, base()), "{name}: 틀린 줄은 재생하지 않는다");
        assert!(!rec.warnings.is_empty(), "{name}: 경고가 있어야 한다");
    }
    Ok(())
}

#[test]
fn golden_document_without_styles_round_trips_byte_identical_and_styles_survive_save() -> TestResult {
    let old = to_string(&base())?;
    assert!(!old.contains("styles"), "스타일 없는 문서는 키를 쓰지 않는다");
    assert_eq!(to_string(&from_str(&old)?.0)?, old);
    let mut styled = base();
    apply_op(&mut styled, EditOp::SetStyles { styles: STYLES.into() })?;
    let text = to_string(&styled)?;
    assert_eq!(from_str(&text)?.0.meta.styles, STYLES);
    Ok(())
}

/// R0685: SetSelectorEvidence(쓴 줄·선정 이유)와 그것을 묶은 Batch 가 저널을 왕복한다. 한글·따옴표·줄바꿈이 든 칸 값과 빈 값(지우기)을 포함한다.
#[test]
fn set_selector_evidence_round_trips_through_the_journal() -> TestResult {
    use pad_core::{SelectorSpec, UsedRow};
    let path = dir("set-selector-evidence")?.join("a.odpad.journal");
    let mut doc = base();
    let mut journal = Journal::start(&path, &doc)?;
    let region = Region { id: "R".into(), calc_on: true, show_steps: false, body: RegionBody::Selector(SelectorSpec { tool_id: "matbook".into(), ..SelectorSpec::default() }), extra: String::new(), ..Default::default() };
    let used = vec![
        UsedRow { table: "치수 \"표\"".into(), table_index: 1, row: 7, columns: vec!["호칭".into(), "내경".into()], cells: vec!["P10\n둘째 줄".into(), "9.80".into()] },
        UsedRow::default(),
    ];
    let set = EditOp::SetSelector { region: "R".into(), inputs: vec![("load".into(), "5 kN".into())], selection: String::new(), workbench: None };
    let ops = [
        EditOp::InsertRegion { section: "s2".into(), after: None, region },
        EditOp::SetSelectorEvidence { region: "R".into(), used: used.clone(), reason: "이유 \"한 줄\"".into() },
        EditOp::Batch { ops: vec![set, EditOp::SetSelectorEvidence { region: "R".into(), used: vec![], reason: "이유 \"한 줄\"".into() }] },
        EditOp::SetSelectorEvidence { region: "R".into(), used, reason: String::new() },
    ];
    for op in &ops {
        apply_op(&mut doc, op.clone())?;
    }
    journal.append(&ops)?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.doc, doc);
    assert_eq!((rec.applied, rec.warnings.is_empty()), (4, true));
    let RegionBody::Selector(spec) = &rec.doc.sections.iter().flat_map(|s| s.regions.iter()).find(|r| r.id == "R").ok_or("영역 없음")?.body else { return Err("selector 아님".into()) };
    assert_eq!((spec.used.len(), spec.reason.as_str()), (2, ""));
    Ok(())
}

/// R0685: 모양이 틀린 set_selector_evidence 줄은 재생하지 않고 경고한다(쓴 줄 `used` 가 없는 줄).
#[test]
fn set_selector_evidence_line_without_used_is_not_replayed() -> TestResult {
    let path = dir("set-selector-evidence-bad")?.join("a.odpad.journal");
    let journal = Journal::start(&path, &base())?;
    drop(journal);
    let mut text = std::fs::read_to_string(&path)?;
    text.push_str("{\"op\":\"set_selector_evidence\",\"region\":\"R\",\"reason\":\"x\"}\n");
    std::fs::write(&path, text)?;
    let rec = Journal::recover(&path)?.ok_or("저널이 있어야 함")?;
    assert_eq!(rec.applied, 0);
    assert_eq!(rec.warnings.len(), 1, "{:?}", rec.warnings);
    Ok(())
}
