//! 교재 인용 영역 `cite`(파일 판 1.9·저널 11판, 교재 팩 설계서 S4) — 정답은 파일 계약에서 나온다:
//! 인용을 안 쓰는 문서는 판·저장 바이트가 그대로(1.7), 쓰는 문서만 1.9, 저장→읽기→저장이 바이트까지 같다(왕복), 새로 쓰는 편집은 엄격하고 읽기는 관대하다.
//! 옛 판(1.8 이하) 패드가 `cite` 를 보존 상자로 읽고 되쓰는지는 마지막 시험이 `type` 을 모르는 종류와 같은 길로 확인한다(`decode_region` 의 `is_known` 아래 갈래).
use pad_core::{Document, EditOp, RegionBody, apply_op};
use pad_file::opjson::parse_op;
use pad_file::{CITE_FORMAT_VERSION, Journal, JournalWarning, Warning, from_str, kind_op_from_json, to_string};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-cite", name)
}

/// 지어낸 작은 표본(실제 교재 글이 아니다).
fn spec() -> Value {
    json!({
        "v": 1,
        "use": "접촉 응력 확인에 표본식 사용",
        "book": {"pack": "BOOK", "pack_version": "v0.0.1-test", "book": "samplebook", "book_title": "표본 교재", "chapter": "c1", "chapter_title": "① 표본 장", "chapter_sha256": "ab".repeat(32)},
        "items": [{"anchor": "step4", "kind": "step", "title": "④ 표본 단계", "text": "표본 글 한 줄\n둘째 줄", "eqs": [{"id": "eq-sample-a", "text": "a = (3FR/4E*)^(1/3)", "tex": "", "note": "표본 메모"}], "figure_svg": "<svg viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>"}],
        "values": [{"id": "F", "label": "하중 F", "unit": "N", "value": 100, "shown": "100 N", "role": "in"}, {"id": "a", "label": "접촉 반폭 a", "unit": "mm", "value": 0.149, "shown": "0.149 mm", "role": "out"}],
        "refs": [{"book": "표본 문헌 (2000)", "where": "3장", "url": "", "checked": false, "note": "원문 열람 못 함"}],
        "cited_at": "2026-12-08 09:00"
    })
}

fn file(minor: u32, region: Option<Value>) -> String {
    let mut regions = vec![json!({"id": "a", "type": "math", "calc_on": true, "source": "x := 1"})];
    regions.extend(region);
    regions.push(json!({"id": "b", "type": "math", "calc_on": true, "source": "y := 2"}));
    serde_json::to_string_pretty(&json!({
        "id": "d1", "meta": {"title": "t", "format_version": {"major": 1, "minor": minor}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]
    }))
    .unwrap_or_default()
        + "\n"
}

fn cite_region() -> Value {
    let mut r = json!({"id": "c1", "type": "cite", "calc_on": true});
    if let (Some(o), Some(s)) = (r.as_object_mut(), spec().as_object()) {
        o.extend(s.clone());
    }
    r
}

fn version_of(text: &str) -> Result<(u64, u64), Box<dyn StdError>> {
    let v: Value = serde_json::from_str(text)?;
    Ok((v["meta"]["format_version"]["major"].as_u64().ok_or("major")?, v["meta"]["format_version"]["minor"].as_u64().ok_or("minor")?))
}

fn insert(doc: &mut Document, extra: Value) -> Result<String, Box<dyn StdError>> {
    let mut op = json!({"op": "insert_region", "kind": "cite", "spec": spec()});
    if let (Some(o), Some(e)) = (op.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    let (edit, id) = parse_op(doc, &op, None).map_err(|e| e.msg)?;
    apply_op(doc, edit)?;
    id.ok_or_else(|| "새 id".into())
}

#[test]
fn a_document_without_citations_keeps_version_1_7_and_its_bytes() -> TestResult {
    assert_eq!(CITE_FORMAT_VERSION, (1, 9));
    let (doc, warnings) = from_str(&file(7, None))?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let text = to_string(&doc)?;
    assert_eq!(version_of(&text)?, (1, 7), "인용을 안 쓰면 판을 올리지 않는다");
    assert_eq!(to_string(&from_str(&text)?.0)?, text, "멱등");
    Ok(())
}

#[test]
fn a_citation_saves_as_1_9_and_round_trips_byte_for_byte() -> TestResult {
    let (doc, warnings) = from_str(&file(9, Some(cite_region())))?;
    assert!(warnings.is_empty(), "1.9 는 이 판이 아는 판이다: {warnings:?}");
    assert!(matches!(doc.sections[0].regions[1].body, RegionBody::Cite(_)));
    let text = to_string(&doc)?;
    assert_eq!(version_of(&text)?, (1, 9));
    let again = to_string(&from_str(&text)?.0)?;
    assert_eq!(again, text, "저장→읽기→저장이 바이트까지 같다");
    let v: Value = serde_json::from_str(&text)?;
    let region = &v["sections"][0]["regions"][1];
    assert_eq!(region["type"], "cite");
    for key in ["v", "use", "book", "items", "values", "refs", "cited_at"] {
        assert_eq!(region[key], spec()[key], "{key}");
    }
    // 키 순서도 지킨다(알려진 키는 파일에 적힌 순서 그대로).
    assert!(text.find("\"use\"") < text.find("\"book\"") && text.find("\"book\"") < text.find("\"refs\""));
    // 1.7 문서에 인용이 들어오면 1.9 로 올라가고, 인용을 지우면 1.7 로 돌아간다.
    let (mut doc, _) = from_str(&file(7, None))?;
    let id = insert(&mut doc, json!({}))?;
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 9));
    apply_op(&mut doc, EditOp::DeleteRegion { region: id })?;
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 7));
    Ok(())
}

#[test]
fn newer_minor_than_1_9_is_warned_and_the_citation_is_kept() -> TestResult {
    let (doc, warnings) = from_str(&file(11, Some(cite_region())))?;
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 11) }), "{warnings:?}");
    assert_eq!(version_of(&to_string(&doc)?)?, (1, 11), "더 새 부 판은 낮추지 않는다");
    assert!(matches!(doc.sections[0].regions[1].body, RegionBody::Cite(_)));
    // 1.8 은 알림 없이 읽힌다(인용이 없는 1.8 문서).
    assert!(from_str(&file(8, None))?.1.is_empty());
    Ok(())
}

#[test]
fn insert_region_with_a_spec_is_one_undo_step_and_places_below_the_chosen_region() -> TestResult {
    let (mut doc, _) = from_str(&file(7, None))?;
    let before = doc.clone();
    let (edit, id) = parse_op(&doc, &json!({"op": "insert_region", "kind": "cite", "spec": spec(), "below": "a"}), None).map_err(|e| e.msg)?;
    let inverse = apply_op(&mut doc, edit)?;
    let order: Vec<_> = doc.sections[0].regions.iter().map(|r| r.id.clone()).collect();
    assert_eq!(order, ["a", id.as_deref().ok_or("id")?, "b"]);
    apply_op(&mut doc, inverse)?;
    assert_eq!(doc, before, "되돌리기 한 번으로 인용이 사라진다");
    Ok(())
}

#[test]
fn new_citations_are_strict_but_opening_is_lenient() -> TestResult {
    let (doc, _) = from_str(&file(7, None))?;
    let bad = |mutate: &dyn Fn(&mut Value)| {
        let mut s = spec();
        mutate(&mut s);
        parse_op(&doc, &json!({"op": "insert_region", "kind": "cite", "spec": s}), None).map(|_| ()).map_err(|e| e.msg)
    };
    assert!(bad(&|_| {}).is_ok());
    for (name, f) in [
        ("출처 줄 지움", Box::new(|s: &mut Value| { s.as_object_mut().map(|o| o.remove("refs")); }) as Box<dyn Fn(&mut Value)>),
        ("책 정보 지움", Box::new(|s: &mut Value| { s.as_object_mut().map(|o| o.remove("book")); })),
        ("항목 없음", Box::new(|s: &mut Value| s["items"] = json!([]))),
        ("모르는 키", Box::new(|s: &mut Value| s["extra"] = json!(1))),
        ("값이 너무 큼", Box::new(|s: &mut Value| s["values"][0]["value"] = json!(1e16))),
        ("그림에 스크립트", Box::new(|s: &mut Value| s["items"][0]["figure_svg"] = json!("<svg onload=\"x()\"></svg>"))),
        ("앵커 모양", Box::new(|s: &mut Value| s["items"][0]["anchor"] = json!("Step 4"))),
    ] {
        assert!(bad(&*f).is_err(), "{name} 은 거절된다");
    }
    assert!(parse_op(&doc, &json!({"op": "insert_region", "kind": "cite"}), None).is_err(), "빈 인용은 없다");
    // 읽기는 관대하다: 이상한 인용도 열리고 원문이 그대로 되써진다.
    let mut odd = cite_region();
    odd["items"] = json!("망가짐");
    odd["손으로"] = json!({"고친": true});
    let (doc, _) = from_str(&file(9, Some(odd)))?;
    let text = to_string(&doc)?;
    let v: Value = serde_json::from_str(&text)?;
    assert_eq!(v["sections"][0]["regions"][1]["items"], json!("망가짐"));
    assert_eq!(v["sections"][0]["regions"][1]["손으로"], json!({"고친": true}));
    Ok(())
}

#[test]
fn the_use_line_can_be_edited_with_a_kind_op_and_undone() -> TestResult {
    let (mut doc, _) = from_str(&file(9, Some(cite_region())))?;
    let mut s = spec();
    s["use"] = json!("고친 활용 한 줄");
    let op = kind_op_from_json(json!({"op": "kind", "kind": "cite", "region": "c1", "spec": s}))?;
    let inverse = apply_op(&mut doc, op)?;
    let RegionBody::Cite(c) = &doc.sections[0].regions[1].body else { return Err("cite".into()) };
    assert_eq!(c.get("use"), Some("\"고친 활용 한 줄\""));
    apply_op(&mut doc, inverse)?;
    let RegionBody::Cite(c) = &doc.sections[0].regions[1].body else { return Err("cite".into()) };
    assert_eq!(serde_json::from_str::<Value>(c.get("use").ok_or("use")?)?, spec()["use"]);
    // 모양이 어긋난 본문은 거절, 다른 종류 영역에 cite 편집을 적용할 수도 없다.
    assert!(kind_op_from_json(json!({"op": "kind", "kind": "cite", "region": "c1", "spec": {"v": 1}})).is_err());
    let op = kind_op_from_json(json!({"op": "kind", "kind": "cite", "region": "a", "spec": spec()}))?;
    assert!(apply_op(&mut doc, op).is_err());
    Ok(())
}

#[test]
fn journal_v11_replays_the_insert_and_the_kind_op() -> TestResult {
    let path = dir("journal")?.join("a.odpad.journal");
    let mut doc = from_str(&file(7, None))?.0;
    let mut journal = Journal::start(&path, &doc)?;
    let (insert_op, id) = parse_op(&doc, &json!({"op": "insert_region", "kind": "cite", "spec": spec(), "below": "a"}), None).map_err(|e| e.msg)?;
    apply_op(&mut doc, insert_op.clone())?;
    let mut s = spec();
    s["use"] = json!("저널로 고침");
    let edit = kind_op_from_json(json!({"op": "kind", "kind": "cite", "region": id.ok_or("id")?, "spec": s}))?;
    apply_op(&mut doc, edit.clone())?;
    journal.append(&[insert_op, edit])?;
    assert!(fs::read_to_string(&path)?.starts_with("{\"journal\":12,"));
    let rec = Journal::recover(&path)?.ok_or("저널 없음")?;
    assert_eq!((rec.applied, &rec.warnings), (2, &Vec::<JournalWarning>::new()));
    assert_eq!(rec.doc, doc);
    Ok(())
}

/// 옛 판 패드(1.8 이하)가 보는 모습: 모르는 영역 종류는 영역 객체 전체를 원문으로 쥐고 되쓴다. `cite` 와 같은 모양의 모르는 종류로 그 길을 시험한다 —
/// 실제 옛 빌드(27618d5)로 한 확인은 docs/교재-팩.md 'S4 구현에서 달라진 점' 에 적었다.
#[test]
fn an_older_pad_would_keep_the_citation_verbatim_and_keep_the_1_9_stamp() -> TestResult {
    let mut region = cite_region();
    region["type"] = json!("cite_future");
    let (doc, warnings) = from_str(&file(9, Some(region.clone())))?;
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownRegion { kind, .. } if kind == "cite_future")), "{warnings:?}");
    assert!(matches!(doc.sections[0].regions[1].body, RegionBody::Unknown(_)));
    let v: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(v["sections"][0]["regions"][1], region, "영역 원문이 한 글자도 안 바뀐다");
    assert_eq!(v["meta"]["format_version"]["minor"], 9, "판 표지도 낮추지 않는다");
    Ok(())
}

/// 2회차 2번: 식 글 합이 상한(`MAX_EQ_TOTAL`)을 넘는 인용 — 새로 넣을 때는 거절, 파일을 열 때는 그대로 열려 되써진다(그리는 쪽이 자리 글로 둔다: 웹 `cite.js` `tooManyEqs`·내보내기 '읽을 수 없는 인용').
#[test]
fn an_over_limit_equation_total_is_refused_when_new_but_kept_when_opened() -> TestResult {
    let over = pad_core::regions::cite::MAX_EQ_TOTAL / 3000 + 2;
    let eqs: Vec<Value> = (0..over).map(|i| json!({"id": format!("eq-{i}"), "text": "x".repeat(3000), "tex": "", "note": ""})).collect();
    let mut s = spec();
    s["items"][0]["eqs"] = json!(eqs);
    let (doc, _) = from_str(&file(7, None))?;
    let err = parse_op(&doc, &json!({"op": "insert_region", "kind": "cite", "spec": s}), None).map(|_| ()).map_err(|e| e.msg);
    assert!(err.as_ref().is_err_and(|m| m.contains("식 글의 합")), "새 인용은 식 총량으로 거절: {err:?}");
    let mut r = cite_region();
    r["items"][0]["eqs"] = json!(eqs);
    let (doc, _) = from_str(&file(9, Some(r)))?;
    let v: Value = serde_json::from_str(&to_string(&doc)?)?;
    assert_eq!(v["sections"][0]["regions"][1]["items"][0]["eqs"].as_array().map(Vec::len), Some(over), "열어도 식은 하나도 안 잃고 되써진다");
    Ok(())
}
