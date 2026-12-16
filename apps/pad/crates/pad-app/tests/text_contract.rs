//! 글 영역(편집 화면 3단계) 계약 시험 — 구현자 시험(edit_text.rs·pad-core/tests/set_body.rs)과 따로, 설계 규칙에서 출발한다.
//! 규칙: design-plan 1.3(모든 op 는 역 op, 문서 undo 스택은 Rust 하나) · 2.2(op 저널) · 8.6(20 op 되돌리고 다시 해 문서 바이트 동일)
//! · 영역 표 108줄(text body = ProseMirror JSON, 스키마 밖 내용은 열기→저장에서 그대로).
//! 창·Tauri 런타임 없음: Docs(앱 명령이 부르는 그 층)를 JSON op 로 돌린다.
use pad_app::Docs;
use pad_core::{MAX_STRING_BYTES, RegionBody, Section};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-textc", name)
}

// 섹션 둘(s2 는 s1 의 자식)·수식 둘·글 둘: 영역 이동이 섹션을 넘을 수 있다.
const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "글", "format_version": { "major": 1, "minor": 0 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "name": "본문", "kind": "flow",
      "regions": [
        { "id": "r1", "type": "math", "source": "a := 2 m" },
        { "id": "r2", "type": "text", "body": { "type": "doc", "content": [ { "type": "paragraph", "content": [ { "type": "text", "text": "안녕" } ] } ] } },
        { "id": "r3", "type": "math", "source": "b := a + 1 m" }
      ],
      "children": [
        { "id": "s2", "name": "부록", "kind": "flow",
          "regions": [ { "id": "r4", "type": "text" } ],
          "children": [] }
      ] }
  ]
}
"#;

const BODIES: [&str; 6] = [
    "",
    r#"{"type":"doc","content":[{"type":"paragraph"}]}"#,
    r#"{"type":"doc","content":[{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"제목"}]},{"type":"bullet_list","content":[{"type":"list_item","content":[{"type":"paragraph","content":[{"type":"text","marks":[{"type":"strong"}],"text":"굵게"}]}]}]}]}"#,
    // 스키마 밖: 모르는 노드·마크·attrs 도 set_body 로는 그대로 받는다(경계는 JSON 객체인지만 본다).
    r#"{"type":"doc","content":[{"type":"mystery","attrs":{"k":[1,2,{"z":null}]}},{"type":"paragraph","attrs":{"align":"center"},"content":[{"type":"text","marks":[{"type":"code"}],"text":"x"}]}]}"#,
    r#"{}"#,
    r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"줄\n바꿈 \" 따옴표 \\ 역슬래시"}]}]}"#,
];
const SOURCES: [&str; 4] = ["a := 2 m", "b := a + 1 m", "", "c := 3 m * 2"];

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> usize {
        // xorshift64 — 새 의존성 없이 고정 시드로 같은 열을 만든다.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        if items.is_empty() { None } else { items.get(self.next() % items.len()) }
    }
}

struct Info {
    sections: Vec<(String, Vec<String>)>,
    math: Vec<String>,
    text: Vec<String>,
}

fn walk(sections: &[Section], info: &mut Info) {
    for s in sections {
        info.sections.push((s.id.clone(), s.regions.iter().map(|r| r.id.clone()).collect()));
        for r in &s.regions {
            match r.body {
                RegionBody::Math { .. } => info.math.push(r.id.clone()),
                RegionBody::Text(_) => info.text.push(r.id.clone()),
                _ => {}
            }
        }
        walk(&s.children, info);
    }
}

fn info_of(docs: &Docs, id: &str) -> Result<Info, Box<dyn StdError>> {
    let mut info = Info { sections: vec![], math: vec![], text: vec![] };
    walk(&docs.document(id).ok_or("문서 없음")?.sections, &mut info);
    Ok(info)
}

fn text_of(docs: &Docs, id: &str) -> Result<String, Box<dyn StdError>> {
    Ok(pad_file::to_string(docs.document(id).ok_or("문서 없음")?)?)
}

fn opened(name: &str, sample: &str) -> Result<(Docs, String, PathBuf, PathBuf), Box<dyn StdError>> {
    let d = dir(name)?;
    let (doc, _) = pad_file::from_str(sample)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &doc)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let jpath = PathBuf::from(format!("{}.journal", path.display()));
    Ok((docs, id, path, jpath))
}

/// 저널을 복구한 문서의 저장 바이트.
fn recovered(jpath: &PathBuf) -> Result<String, Box<dyn StdError>> {
    let rec = pad_file::Journal::recover(jpath)?.ok_or("저널 없음")?;
    assert!(rec.warnings.is_empty(), "{:?}", rec.warnings);
    Ok(pad_file::to_string(&rec.doc)?)
}

/// 현재 문서에서 적용 가능한 무작위 op 하나(없으면 None).
fn random_op(rng: &mut Rng, info: &Info, all: &[String]) -> Option<Value> {
    match rng.next() % 7 {
        0 | 1 => Some(json!({"op": "set_body", "region": rng.pick(&info.text)?, "body": rng.pick(&BODIES)?})),
        2 => Some(json!({"op": "set_source", "region": rng.pick(&info.math)?, "source": rng.pick(&SOURCES)?})),
        3 => {
            let kind = if rng.next().is_multiple_of(2) { "text" } else { "math" };
            let after = if rng.next().is_multiple_of(4) { None } else { rng.pick(all).cloned() };
            Some(json!({"op": "insert_region", "kind": kind, "after": after}))
        }
        4 if all.len() > 2 => Some(json!({"op": "delete_region", "region": rng.pick(all)?})),
        _ => {
            let region = rng.pick(all)?;
            // after 는 도착 섹션 안의 영역이어야 한다(옮기는 영역 자신은 뺀다).
            let (to, members) = rng.pick(&info.sections)?;
            let others: Vec<&String> = members.iter().filter(|r| *r != region).collect();
            let after = if rng.next().is_multiple_of(4) { None } else { rng.pick(&others).map(|s| (*s).clone()) };
            Some(json!({"op": "move_region", "region": region, "to_section": to, "after": after}))
        }
    }
}

fn region_ids(docs: &Docs, id: &str) -> Result<Vec<String>, Box<dyn StdError>> {
    let info = info_of(docs, id)?;
    let mut all: Vec<String> = info.math.into_iter().chain(info.text).collect();
    all.sort();
    Ok(all)
}

#[test]
fn regression_mixed_random_ops_undo_to_start_and_redo_to_end_with_identical_bytes() -> TestResult {
    for seed in [1_u64, 7, 42, 2026, 0x9E37_79B9, 31_337, 1_105] {
        let (mut docs, id, _, jpath) = opened(&format!("rand{seed}"), SAMPLE)?;
        let mut rng = Rng(seed.wrapping_mul(0x2545_F491_4F6C_DD1D) | 1);
        let mut states = vec![text_of(&docs, &id)?];
        let start = states[0].clone();
        let mut seen = std::collections::BTreeSet::new();
        while states.len() <= 30 {
            let info = info_of(&docs, &id)?;
            let all = region_ids(&docs, &id)?;
            let Some(op) = random_op(&mut rng, &info, &all) else { continue };
            seen.insert(op["op"].as_str().unwrap_or_default().to_owned());
            docs.apply(&id, &op).map_err(|e| format!("seed {seed}: {op} → {e}"))?;
            states.push(text_of(&docs, &id)?);
        }
        for want in ["set_body", "set_source", "insert_region", "delete_region", "move_region"] {
            assert!(seen.contains(want), "seed {seed}: {want} 가 열에 없다 {seen:?}");
        }
        let end = states.last().cloned().ok_or("상태 없음")?;
        assert_eq!(recovered(&jpath)?, end, "seed {seed}: 저널 복구 == 메모리");
        // 한 단계씩 되돌린다: 매 단계가 그 op 를 적용하기 직전 바이트다.
        for step in (0..states.len() - 1).rev() {
            docs.undo(&id)?;
            assert_eq!(text_of(&docs, &id)?, states[step], "seed {seed}: undo 후 상태 {step}");
        }
        assert_eq!(text_of(&docs, &id)?, start, "seed {seed}: 전부 undo = 처음 바이트");
        assert_eq!(recovered(&jpath)?, start, "seed {seed}: undo 뒤 저널 복구 == 처음");
        assert_eq!(docs.undo(&id)?["can_undo"], false);
        for (step, state) in states.iter().enumerate().skip(1) {
            docs.redo(&id)?;
            assert_eq!(&text_of(&docs, &id)?, state, "seed {seed}: redo 후 상태 {step}");
        }
        assert_eq!(text_of(&docs, &id)?, end, "seed {seed}: 전부 redo = 끝 바이트");
        assert_eq!(recovered(&jpath)?, end, "seed {seed}: redo 뒤 저널 복구 == 끝");
        assert_eq!(docs.redo(&id)?["can_redo"], false);
    }
    Ok(())
}

#[test]
fn regression_new_op_after_undo_drops_redo_and_undo_still_walks_back_to_start() -> TestResult {
    let (mut docs, id, _, _) = opened("branch", SAMPLE)?;
    let start = text_of(&docs, &id)?;
    docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": BODIES[2]}))?;
    docs.apply(&id, &json!({"op": "set_source", "region": "r1", "source": "a := 9 m"}))?;
    docs.undo(&id)?;
    docs.apply(&id, &json!({"op": "set_body", "region": "r4", "body": BODIES[5]}))?;
    assert_eq!(docs.redo(&id)?["can_redo"], false, "새 편집이 redo 를 지운다");
    docs.undo(&id)?;
    docs.undo(&id)?;
    assert_eq!(text_of(&docs, &id)?, start);
    Ok(())
}

#[test]
fn golden_out_of_schema_body_survives_open_save_byte_for_byte() -> TestResult {
    // 스키마 밖 노드·마크·attrs 와 숫자 모양(소수·지수·큰 수)·유니코드·이스케이프를 가진 글 영역.
    let weird = r#"{"type":"doc","content":[{"type":"mystery","attrs":{"big":12345678901234567890,"e":1e3,"f":1.50,"neg":-0.0,"s":"é\n\"","n":null,"deep":[[1,[2,{"a":[]}]]]}},{"type":"blockquote","content":[{"type":"paragraph","attrs":{"align":"center"},"content":[{"type":"text","marks":[{"type":"link","attrs":{"href":"http://x"}},{"type":"code"}],"text":"안녕 😀"}]}]}]}"#;
    let (mut doc, _) = pad_file::from_str(SAMPLE)?;
    let mut done = false;
    for r in doc.sections.iter_mut().flat_map(|s| s.regions.iter_mut()) {
        if r.id == "r2" {
            r.body = RegionBody::Text(weird.to_owned());
            done = true;
        }
    }
    assert!(done);
    let d = dir("weird")?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &doc)?;
    let original = fs::read(&path)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    let on_disk: Value = serde_json::from_slice(&original)?;
    assert_eq!(on_disk["sections"][0]["regions"][1]["body"]["content"][0]["type"], "mystery");
    docs.save(&id)?;
    assert_eq!(fs::read(&path)?, original, "열기→저장은 바이트 그대로");
    // 다른 영역을 편집했다 되돌린 뒤 저장해도 그 글 영역은 그대로.
    docs.apply(&id, &json!({"op": "set_source", "region": "r1", "source": "a := 3 m"}))?;
    docs.undo(&id)?;
    docs.save(&id)?;
    assert_eq!(fs::read(&path)?, original, "남의 영역 편집→undo→저장도 바이트 그대로");
    // 그 영역에 set_body 를 갈아 끼웠다 undo 해도 원문이 돌아온다.
    docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": BODIES[1]}))?;
    docs.undo(&id)?;
    docs.save(&id)?;
    assert_eq!(fs::read(&path)?, original, "set_body→undo→저장도 바이트 그대로");
    Ok(())
}

#[test]
fn golden_hand_edited_body_keeps_its_json_value_through_open_save() -> TestResult {
    // 손으로 쓴 파일(키 순서·공백이 정규형이 아님): 바이트는 정규형으로 바뀔 수 있어도 body 의 JSON 값은 같다.
    let hand = SAMPLE.replace(
        r#"{ "type": "doc", "content": [ { "type": "paragraph", "content": [ { "type": "text", "text": "안녕" } ] } ] }"#,
        r#"{ "content": [ { "content": [ { "text": "안녕", "marks": [{"type":"em"}], "type": "text" } ], "attrs": {"x": [true, false, null]}, "type": "paragraph" }, {"type":"zzz"} ], "type": "doc" }"#,
    );
    assert_ne!(hand, SAMPLE);
    let d = dir("hand")?;
    let path = d.join("a.odpad");
    fs::write(&path, &hand)?;
    let want: Value = serde_json::from_str(&hand)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    docs.save(&id)?;
    let got: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    assert_eq!(got["sections"][0]["regions"][1]["body"], want["sections"][0]["regions"][1]["body"]);
    Ok(())
}

#[test]
fn edge_bad_bodies_leave_document_undo_and_redo_stacks_untouched() -> TestResult {
    let (mut docs, id, _, jpath) = opened("badstack", SAMPLE)?;
    docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": BODIES[2]}))?;
    docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": BODIES[5]}))?;
    docs.undo(&id)?; // redo 가 하나 있는 상태
    let before = text_of(&docs, &id)?;
    let journal_before = fs::read(&jpath)?;
    let over_limit = format!("{{\"a\":\"{}\"}}", "x".repeat(MAX_STRING_BYTES - 7)); // 객체이고 길이가 상한 + 1
    assert_eq!(over_limit.len(), MAX_STRING_BYTES + 1);
    let deep = format!("{}{}", "[".repeat(5000), "]".repeat(5000));
    for bad in ["not json", "{ 깨진", "[]", "[{}]", "3", "true", "null", "\"{}\"", " ", "{} {}", "{\"a\":", over_limit.as_str(), deep.as_str()] {
        let shown: String = bad.chars().take(30).collect();
        assert!(docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": bad})).is_err(), "받으면 안 됨: {shown}");
    }
    for op in [
        json!({"op": "set_body", "region": "r2", "body": 7}),
        json!({"op": "set_body", "region": "r2", "body": null}),
        json!({"op": "set_body", "region": "r2"}),
        json!({"op": "set_body", "body": "{}"}),
        json!({"op": "set_body", "region": "r1", "body": "{}"}),
        json!({"op": "set_body", "region": "없음", "body": "{}"}),
    ] {
        assert!(docs.apply(&id, &op).is_err(), "{op}");
    }
    assert_eq!(text_of(&docs, &id)?, before, "문서 그대로");
    assert_eq!(fs::read(&jpath)?, journal_before, "저널에 아무것도 안 적힘");
    // undo 스택은 성공한 op 하나(r2 를 BODIES[2] 로)만 남았고 redo 도 그대로다.
    let state = docs.redo(&id)?;
    assert_eq!(state["can_redo"], false, "redo 하나를 쓰면 끝");
    assert_eq!(state["can_undo"], true);
    docs.undo(&id)?;
    let last = docs.undo(&id)?;
    assert_eq!(last["can_undo"], false, "성공한 op 둘만 스택에 있었다");
    Ok(())
}

#[test]
fn edge_journal_stops_at_an_unapplicable_set_body_line_and_keeps_everything_before() -> TestResult {
    let (mut docs, id, _, jpath) = opened("jbad", SAMPLE)?;
    docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": BODIES[2]}))?;
    let good = text_of(&docs, &id)?;
    let over = format!("{{\"a\":\"{}\"}}", "x".repeat(MAX_STRING_BYTES - 7));
    let mut text = fs::read_to_string(&jpath)?;
    text.push_str(&json!({"op": "set_body", "region": "r2", "body": over}).to_string());
    text.push('\n');
    text.push_str(&json!({"op": "set_body", "region": "r2", "body": BODIES[5]}).to_string());
    text.push('\n');
    fs::write(&jpath, &text)?;
    let rec = pad_file::Journal::recover(&jpath)?.ok_or("저널")?;
    assert_eq!(rec.applied, 1);
    assert_eq!(rec.warnings.len(), 1, "{:?}", rec.warnings);
    assert_eq!(pad_file::to_string(&rec.doc)?, good, "앞 줄까지의 문서 그대로, 뒤 줄은 버림");
    // 수식 영역에 set_body 한 줄도 같다.
    let (mut docs, id, _, jpath) = opened("jbad2", SAMPLE)?;
    docs.apply(&id, &json!({"op": "set_body", "region": "r2", "body": BODIES[2]}))?;
    let mut text = fs::read_to_string(&jpath)?;
    text.push_str("{\"op\":\"set_body\",\"region\":\"r1\",\"body\":\"{}\"}\n");
    fs::write(&jpath, text)?;
    let rec = pad_file::Journal::recover(&jpath)?.ok_or("저널")?;
    assert_eq!((rec.applied, rec.warnings.len()), (1, 1));
    Ok(())
}
