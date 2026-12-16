//! 구역 편집(secops): 감싸기·풀기·이름·접기·보호·계산 끄기·종류(단계·캔버스·hidden_if)·블록 정의 구역을 화면 op 로 만들고,
//! 응답의 `sections` 목록·되돌리기·저널 복구·보호 거부·인쇄에서 조건부 숨김 구역 빼기까지 한 길로 본다. 기대값은 손계산이다.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "구역", "format_version": { "major": 1, "minor": 3 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [
      { "id": "r1", "type": "math", "source": "a := 2 m" },
      { "id": "inst", "type": "block", "def": "bd", "inputs": {} },
      { "id": "r2", "type": "math", "source": "b := a * 2" },
      { "id": "r3", "type": "math", "source": "c := b + 1 m" }
    ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-secops-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(SAMPLE)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, path))
}

fn section<'a>(v: &'a Value, id: &str) -> Option<&'a Value> {
    v["sections"].as_array()?.iter().find(|s| s["id"] == id)
}

fn ids(v: &Value) -> Vec<String> {
    v["sections"].as_array().into_iter().flatten().filter_map(|s| s["id"].as_str().map(str::to_owned)).collect()
}

#[test]
fn regression_wrap_makes_a_section_from_the_chosen_region_to_the_end_and_undoes() -> TestResult {
    let (mut docs, id, _) = opened("wrap")?;
    assert_eq!(ids(&docs.summary_of(&id)?), ["s1"]);
    // r2 부터 구역 끝(r3)까지가 새 단계 구역 s2 로 들어간다.
    let u = docs.apply(&id, &json!({ "op": "wrap_section", "first": "r2", "kind": "sequential", "name": "단계" }))?;
    assert_eq!(ids(&u), ["s1", "s2"]);
    let s2 = section(&u, "s2").ok_or("s2")?;
    assert_eq!((s2["kind"].as_str(), s2["name"].as_str(), s2["parent"].as_str(), s2["depth"].as_u64()), (Some("sequential"), Some("단계"), Some("s1"), Some(1)));
    let moved: Vec<&str> = u["changed"].as_array().into_iter().flatten().filter(|r| r["section"] == "s2").filter_map(|r| r["id"].as_str()).collect();
    assert_eq!(moved, ["r2", "r3"], "감싼 영역의 section 이 새 구역으로 바뀐다");
    let u = docs.undo(&id)?;
    assert_eq!(ids(&u), ["s1"], "되돌리면 구역이 사라진다");
    assert_eq!(docs.summary_of(&id)?["dirty"], false);
    let u = docs.redo(&id)?;
    assert_eq!(ids(&u), ["s1", "s2"]);
    // 풀기: 첫 자손 구역을 풀면 영역이 부모로 돌아간다.
    let u = docs.apply(&id, &json!({ "op": "unwrap_section", "section": "s2" }))?;
    assert_eq!(ids(&u), ["s1"]);
    Ok(())
}

#[test]
fn regression_wrap_into_a_block_definition_marks_the_section_by_its_instance() -> TestResult {
    let (mut docs, id, _) = opened("blockdef")?;
    assert!(section(&docs.summary_of(&id)?, "s1").is_some_and(|s| s["block_def"] == false));
    let u = docs.apply(&id, &json!({ "op": "wrap_section", "first": "r3", "last": "r3", "id": "bd", "name": "정의" }))?;
    assert!(section(&u, "bd").is_some_and(|s| s["block_def"] == true), "인스턴스가 def 로 가리키는 구역이 블록 정의로 표시된다");
    Ok(())
}

#[test]
fn regression_area_flags_keep_unsent_keys_and_protection_blocks_edits() -> TestResult {
    let (mut docs, id, _) = opened("area")?;
    let u = docs.apply(&id, &json!({ "op": "set_area", "section": "s1", "collapsed": true, "calc_off": true }))?;
    let s1 = section(&u, "s1").ok_or("s1")?;
    assert_eq!((s1["collapsed"].clone(), s1["protected"].clone(), s1["calc_off"].clone()), (json!(true), json!(false), json!(true)));
    let u = docs.apply(&id, &json!({ "op": "set_area", "section": "s1", "protected": true }))?;
    let s1 = section(&u, "s1").ok_or("s1")?;
    assert_eq!((s1["collapsed"].clone(), s1["protected"].clone(), s1["calc_off"].clone()), (json!(true), json!(true), json!(true)), "빠진 키는 지금 값을 지킨다");
    let err = docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "a := 9 m" })).err().ok_or("보호 구역은 거절")?;
    assert!(err.contains("보호"), "{err}");
    docs.apply(&id, &json!({ "op": "set_area", "section": "s1", "protected": false }))?;
    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "a := 9 m" }))?;
    assert!(docs.apply(&id, &json!({ "op": "set_area", "section": "s1", "collapsed": "예" })).is_err());
    assert!(docs.apply(&id, &json!({ "op": "set_area", "section": "없음", "collapsed": true })).is_err());
    Ok(())
}

#[test]
fn regression_hidden_if_hides_by_the_condition_and_print_drops_that_section() -> TestResult {
    let (mut docs, id, _) = opened("hidden")?;
    docs.apply(&id, &json!({ "op": "wrap_section", "first": "r3", "last": "r3", "id": "h" }))?;
    let u = docs.apply(&id, &json!({ "op": "set_section_kind", "section": "h", "kind": "hidden_if", "hidden_if": "a > 1 m" }))?;
    let h = section(&u, "h").ok_or("h")?;
    assert_eq!((h["kind"].as_str(), h["hidden_if"].as_str(), h["hidden"].clone()), (Some("hidden_if"), Some("a > 1 m"), json!(true)), "a = 2 m 라 조건 참 = 가림");
    assert!(docs.summary_of(&id)?["results"]["r3"].is_object(), "숨겨도 계산은 계속된다");
    let printed = docs.print_snapshot(&id)?;
    let in_print: Vec<&str> = printed["regions"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str()).collect();
    assert!(!in_print.contains(&"r3") && in_print.contains(&"r1"), "인쇄에서 숨김 구역 영역만 빠진다: {in_print:?}");
    let u = docs.apply(&id, &json!({ "op": "set_section_kind", "section": "h", "kind": "hidden_if", "hidden_if": "a > 5 m" }))?;
    assert_eq!(section(&u, "h").ok_or("h")?["hidden"], json!(false));
    assert!(docs.apply(&id, &json!({ "op": "set_section_kind", "section": "h", "kind": "hidden_if", "hidden_if": "  " })).is_err(), "조건식 없는 hidden_if 는 거절");
    assert!(docs.apply(&id, &json!({ "op": "set_section_kind", "section": "h", "kind": "이상한" })).is_err());
    Ok(())
}

#[test]
fn regression_print_drops_regions_of_descendant_sections_under_a_hidden_ancestor() -> TestResult {
    let (mut docs, id, _) = opened("hidden-descendant")?;
    docs.apply(&id, &json!({ "op": "wrap_section", "first": "r2", "id": "p" }))?;
    docs.apply(&id, &json!({ "op": "wrap_section", "first": "r3", "id": "c" }))?;
    let u = docs.apply(&id, &json!({ "op": "set_section_kind", "section": "p", "kind": "hidden_if", "hidden_if": "a > 1 m" }))?;
    assert_eq!(section(&u, "c").ok_or("c")?["parent"].as_str(), Some("p"));
    let printed = docs.print_snapshot(&id)?;
    let in_print: Vec<&str> = printed["regions"].as_array().into_iter().flatten().filter_map(|r| r["id"].as_str()).collect();
    assert!(in_print.contains(&"r1") && !in_print.contains(&"r2") && !in_print.contains(&"r3"), "숨긴 조상의 자손 구역 영역(r3)도 인쇄에서 빠진다: {in_print:?}");
    Ok(())
}

#[test]
fn regression_canvas_switch_is_one_undo_step_with_layouts() -> TestResult {
    let (mut docs, id, _) = opened("canvas")?;
    let canvas = |region: &str, y: f64| json!({ "op": "set_layout", "region": region, "canvas": { "x": 10.0, "y": y, "w": 100.0, "h": 20.0 } });
    let u = docs.apply(&id, &json!({ "op": "batch", "ops": [{ "op": "set_section_kind", "section": "s1", "kind": "canvas" }, canvas("r1", 5.0), canvas("r2", 30.0)] }))?;
    assert_eq!(section(&u, "s1").ok_or("s1")?["kind"], "canvas");
    let r2 = u["changed"].as_array().into_iter().flatten().find(|r| r["id"] == "r2").ok_or("r2")?;
    assert_eq!(r2["canvas"], json!({ "x": 10.0, "y": 30.0, "w": 100.0, "h": 20.0 }));
    // 구역 안 끌기는 기존 set_layout 하나가 그대로 돈다.
    docs.apply(&id, &canvas("r2", 31.0))?;
    docs.undo(&id)?;
    let u = docs.undo(&id)?;
    assert_eq!(section(&u, "s1").ok_or("s1")?["kind"], "flow", "묶음 하나가 한 번에 되돌려진다");
    assert_eq!(docs.summary_of(&id)?["dirty"], false);
    assert!(docs.apply(&id, &json!({ "op": "batch", "ops": [{ "op": "batch", "ops": [] }] })).is_err(), "묶음 안 묶음은 거절");
    Ok(())
}

#[test]
fn regression_add_section_and_rename_survive_the_journal() -> TestResult {
    let (mut docs, id, path) = opened("journal")?;
    docs.apply(&id, &json!({ "op": "add_section", "name": "새 구역", "kind": "solve" }))?;
    let u = docs.apply(&id, &json!({ "op": "set_section_name", "section": "s2", "name": "풀이" }))?;
    assert_eq!(section(&u, "s2").ok_or("s2")?["name"], "풀이");
    assert_eq!(section(&u, "s2").ok_or("s2")?["kind"], "solve");
    drop(docs); // 저장 없이 닫힘 — 저널만 남는다
    let mut again = Docs::default();
    again.set_data_dir(path.parent().ok_or("부모")?.join("data"));
    let q = again.open(&path)?;
    let journal = q["recover"]["journal"].as_str().ok_or("복구 질문이 와야 한다")?.to_owned();
    let recovered = again.recover(&journal)?;
    let s2 = section(&recovered, "s2").ok_or("복구한 문서에 s2")?;
    assert_eq!((s2["name"].as_str(), s2["kind"].as_str()), (Some("풀이"), Some("solve")));
    Ok(())
}

#[test]
fn edge_section_edits_save_with_existing_keys_only() -> TestResult {
    let (mut docs, id, path) = opened("save")?;
    docs.apply(&id, &json!({ "op": "wrap_section", "first": "r3", "kind": "hidden_if", "hidden_if": "a > 1 m", "name": "숨김" }))?;
    docs.apply(&id, &json!({ "op": "set_area", "section": "s2", "collapsed": true }))?;
    docs.save(&id)?;
    let raw: Value = serde_json::from_str(&fs::read_to_string(&path)?)?;
    let child = &raw["sections"][0]["children"][0];
    assert_eq!((child["kind"].as_str(), child["hidden_if"].as_str(), child["name"].as_str(), child["area"].clone()), (Some("hidden_if"), Some("a > 1 m"), Some("숨김"), json!({ "collapsed": true })));
    Ok(())
}
