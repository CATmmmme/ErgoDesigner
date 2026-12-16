//! 편집이 저장 못 할 중첩을 만들지 못하게 막는다(결함 찾기 pad-a2 1). 한도는 pad_core::MAX_JSON_DEPTH(127단) —
//! 섹션 n(0부터)의 영역 객체는 5+2n 단, 글 본문은 그 아래 본문 중첩만큼 더(pad-file encode 와 같은 식).
use pad_core::*;

fn math(id: &str) -> Region {
    Region { id: id.into(), calc_on: true, body: RegionBody::Math { source: "x := 1".into() }, ..Region::default() }
}

fn text(id: &str, arrays: usize) -> Region {
    let body = format!("{}0{}", "[".repeat(arrays), "]".repeat(arrays));
    Region { id: id.into(), calc_on: true, body: RegionBody::Text(body), ..Region::default() }
}

fn wrap(section: &str, wrapper: &str, region: &str) -> EditOp {
    EditOp::WrapSection {
        section: section.into(),
        first: region.into(),
        last: region.into(),
        wrapper: Section { id: wrapper.into(), ..Section::default() },
    }
}

fn doc(sections: Vec<Section>) -> Document {
    Document {
        id: "d".into(),
        meta: DocMeta { title: "t".into(), format_version: pad_file::FORMAT_VERSION, units_system: "SI".into(), ..DocMeta::default() },
        sections,
        board: String::new(),
    }
}

fn saves(d: &Document) -> bool {
    pad_file::from_str(&pad_file::to_string(d).unwrap()).is_ok_and(|(back, _)| &back == d)
}

#[test]
fn regression_wrap_stops_at_the_deepest_savable_nesting() {
    let mut d = doc(vec![Section { id: "s0".into(), regions: vec![math("r")], ..Section::default() }]);
    let mut ok = 0;
    loop {
        let before = d.clone();
        match apply_op(&mut d, wrap(&format!("s{ok}"), &format!("s{}", ok + 1), "r")) {
            Ok(_) => {
                ok += 1;
                assert!(saves(&d), "{ok}번째 감싸기 뒤 저장 불가");
            }
            Err(e) => {
                assert!(e.to_string().contains("섹션 중첩이 너무 깊음"), "{e}");
                assert_eq!(d, before, "거절된 op 가 문서를 바꿈");
                break;
            }
        }
    }
    // edge: 62단(0..=61)까지 저장 왕복, 그 위는 거절
    assert_eq!(ok, 61);
}

#[test]
fn regression_text_depth_blocks_every_op_that_moves_it_deeper() {
    let mut d = doc(vec![Section {
        id: "s".into(),
        regions: vec![text("t", 122), math("m")],
        children: vec![Section { id: "c".into(), regions: vec![math("k")], ..Section::default() }],
        ..Section::default()
    }]);
    assert!(saves(&d), "최상위 섹션의 122겹 본문은 저장된다");
    let before = d.clone();

    // 영역 t 는 최상위(5+122=127)에서만 저장된다 — 한 단 아래로 가는 길은 모두 거절.
    let tries = [
        ("wrap", EditOp::WrapSection { section: "s".into(), first: "t".into(), last: "m".into(), wrapper: Section { id: "w".into(), ..Section::default() } }),
        ("move", EditOp::MoveRegion { region: "t".into(), to_section: "c".into(), after: None }),
        ("paste", EditOp::PasteRegions { section: "c".into(), after: None, regions: vec![text("t2", 122)] }),
        ("insert", EditOp::InsertRegion { section: "c".into(), after: None, region: text("t3", 122) }),
    ];
    for (name, op) in tries {
        let e = apply_op(&mut d, op).unwrap_err();
        assert!(e.to_string().contains("섹션 중첩이 너무 깊음"), "{name}: {e}");
        assert_eq!(d, before, "{name}: 거절된 op 가 문서를 바꿈");
    }

    // edge: 한 단 아래에서 허용되는 최대 본문(120겹)은 받아들여지고 저장된다.
    apply_op(&mut d, EditOp::InsertRegion { section: "c".into(), after: None, region: text("t4", 120) }).unwrap();
    assert!(saves(&d));
}

fn chain_with_text(arrays: usize) -> Document {
    let s2 = Section { id: "s2".into(), regions: vec![text("t", arrays)], ..Section::default() };
    let s1 = Section { id: "s1".into(), children: vec![s2], ..Section::default() };
    doc(vec![Section { id: "s0".into(), children: vec![s1], ..Section::default() }])
}

fn set_body(arrays: usize) -> EditOp {
    let RegionBody::Text(body) = text("t", arrays).body else { unreachable!() };
    EditOp::SetBody { region: "t".into(), body }
}

/// pad-a2 2회차 3: 풀기의 역 op(ReplaceSection)는 직전 상태 복원이라 깊이 검사로 거절되면 안 되고, 거절되어 이력이 비워져도 안 된다.
#[test]
fn regression_undo_of_unwrap_restores_even_when_restored_state_is_over_the_limit() {
    let first = chain_with_text(119); // s2(2단)의 본문: 9+119 = 128, 한도를 넘는 채 메모리에 있는 문서
    let mut engine = Engine::new(first.clone());
    let units = pad_units::UnitTable::builtin();
    engine.apply(set_body(118), &(), &units).unwrap(); // 127, 새 SetBody 는 한도 안만 받는다
    engine.apply(EditOp::UnwrapSection { section: "s2".into() }, &(), &units).unwrap(); // 한 단 위로 126
    assert!(engine.undo(&(), &units).is_some(), "풀기 undo 가 깊이로 거절됨");
    assert!(engine.can_undo(), "이력이 비워짐");
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(engine.document(), &first);
    assert!(engine.redo(&(), &units).is_some() && engine.redo(&(), &units).is_some());
}

/// pad-a2 2회차 2: 저널 replay 는 중간 상태가 한도를 넘어도 끝까지 간다 — 새 편집(apply_op)만 막는다.
#[test]
fn regression_replay_skips_depth_check_but_new_edit_keeps_it() {
    let mut d = doc(vec![Section {
        id: "s".into(),
        regions: vec![text("t", 122)],
        children: vec![Section { id: "c".into(), ..Section::default() }],
        ..Section::default()
    }]);
    let mv = EditOp::MoveRegion { region: "t".into(), to_section: "c".into(), after: None };
    assert!(apply_op(&mut d.clone(), mv.clone()).is_err(), "새 편집은 계속 거절");
    mv.replay(&mut d).unwrap();
    set_body(120).replay(&mut d).unwrap();
    assert!(saves(&d), "최종 상태는 저장 왕복");
}

/// pad-c3 1: SetBody 도 새 편집이면 저장 한도를 넘는 본문을 만들 수 없다(한도 안은 통과, 거절은 문서를 안 바꿈).
#[test]
fn regression_new_set_body_is_blocked_past_the_save_depth_limit() {
    let mut d = chain_with_text(118); // s2(2단)의 본문: 9+118 = 127
    let before = d.clone();
    let e = apply_op(&mut d, set_body(119)).unwrap_err();
    assert!(e.to_string().contains("섹션 중첩이 너무 깊음"), "{e}");
    assert_eq!(d, before, "거절된 op 가 문서를 바꿈");
    apply_op(&mut d, set_body(118)).unwrap();
    assert!(saves(&d));
    // 최상위 섹션: 5+122 = 127 이 한도.
    let mut top = doc(vec![Section { id: "s".into(), regions: vec![text("t", 1)], ..Section::default() }]);
    assert!(apply_op(&mut top, set_body(123)).is_err());
    apply_op(&mut top, set_body(122)).unwrap();
    assert!(saves(&top));
}
