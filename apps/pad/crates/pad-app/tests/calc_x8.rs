//! 계산 제어 앱 쪽(W4-8 X8): 계산 옵션(자동 계산 끔)·지금 계산·전체 다시(F5)·계산 중지·값 고정·시스템 변수 상태.
//! 정답은 정의한 값에서 손으로 낸 글이다. 시간 함수는 값이 아니라 '바뀌었는가'만 본다.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf, sync::atomic::Ordering, time::Duration};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "계산", "format_version": { "major": 1, "minor": 1 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "kind": "flow",
      "regions": [
        { "id": "r1", "type": "math", "calc_on": true, "source": "a := 2" },
        { "id": "r2", "type": "math", "calc_on": true, "source": "b := a*3 m" },
        { "id": "r3", "type": "math", "calc_on": true, "source": "t := time(0)" },
        { "id": "r4", "type": "math", "calc_on": true, "source": "ORIGIN := 1" }
      ],
      "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-calc-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let summary = docs.open(&path)?;
    let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn set(region: &str, source: &str) -> Value {
    json!({ "op": "set_source", "region": region, "source": source })
}

fn text(update: &Value, region: &str) -> String {
    update["results"][region]["text"].as_str().unwrap_or_default().to_owned()
}

fn source_of(update: &Value, region: &str) -> Option<String> {
    update["changed"].as_array()?.iter().find(|v| v["id"] == region)?["source"].as_str().map(str::to_owned)
}

#[test]
fn regression_manual_mode_piles_edits_then_calc_now_evaluates() -> TestResult {
    let (mut docs, id) = opened("manual")?;
    assert_eq!(docs.calc_state(&id)?["auto"], true);
    let off = docs.calc_set_auto(&id, false)?;
    assert_eq!(off["calc"], json!({ "auto": false, "stale": false }));

    let edited = docs.apply(&id, &set("r1", "a := 10"))?;
    assert_eq!(edited["calc"], json!({ "auto": false, "stale": true }));
    assert_eq!(edited["results"].as_object().map_or(0, |m| m.len()), 0, "편집해도 평가하지 않는다");
    assert_eq!(docs.calc_state(&id)?["stale"], true);

    let now = docs.calc_now(&id, false)?;
    assert_eq!(now["calc"], json!({ "auto": false, "stale": false }));
    assert!(text(&now, "r2").starts_with("30"), "{now}");

    docs.apply(&id, &set("r1", "a := 1"))?;
    let back = docs.calc_set_auto(&id, true)?;
    assert!(text(&back, "r2").starts_with('3'), "{back}");
    assert_eq!(back["calc"], json!({ "auto": true, "stale": false }));
    Ok(())
}

#[test]
fn regression_full_recompute_refreshes_time_but_calc_now_does_not() -> TestResult {
    let (mut docs, id) = opened("time")?;
    let state = docs.calc_state(&id)?;
    assert_eq!(state["volatile"], json!(["r3"]));
    std::thread::sleep(Duration::from_millis(5));

    let now = docs.calc_now(&id, false)?;
    assert!(now["results"].get("r3").is_none(), "지금 계산은 휘발 영역을 다시 평가하지 않는다: {now}");
    let full = docs.calc_now(&id, true)?;
    assert!(full["results"].get("r3").is_some(), "전체 다시 계산(F5)은 time 을 다시 평가한다: {full}");
    Ok(())
}

#[test]
fn edge_calc_commands_reject_unknown_document() {
    let mut docs = Docs::default();
    assert!(docs.calc_state("nope").is_err());
    assert!(docs.calc_set_auto("nope", false).is_err());
    assert!(docs.calc_now("nope", true).is_err());
    assert!(docs.calc_capture("nope", "r1").is_err());
}

#[test]
fn regression_cancel_signal_stops_running_compute_and_shows_stopped() -> TestResult {
    let (mut docs, id) = opened("cancel")?;
    let flag = docs.cancel_handle();
    let update = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(30));
            flag.store(true, Ordering::Relaxed);
        });
        docs.apply(&id, &set("r1", "a := sum(i, i, 1, 100000000)"))
    })?;
    assert_eq!(update["results"]["r1"]["code"], "cancelled", "{update}");
    assert_eq!(update["results"]["r1"]["error"], "중지됨");

    // 다음 계산 명령은 낡은 중지 신호에 걸리지 않는다.
    let next = docs.apply(&id, &set("r1", "a := 4"))?;
    assert_eq!(text(&next, "r1"), "4");
    assert!(text(&next, "r2").starts_with("12"), "{next}");
    Ok(())
}

#[test]
fn regression_capture_freezes_through_the_edit_stack() -> TestResult {
    let (mut docs, id) = opened("capture")?;
    let frozen = docs.calc_capture(&id, "r2")?;
    assert_eq!(source_of(&frozen, "r2").as_deref(), Some("b := 6 m"), "{frozen}");
    let moved = docs.apply(&id, &set("r1", "a := 100"))?;
    assert!(moved["results"].get("r2").is_none(), "고정한 영역은 다시 평가되지 않는다: {moved}");
    docs.undo(&id)?;
    let unfrozen = docs.undo(&id)?;
    assert_eq!(source_of(&unfrozen, "r2").as_deref(), Some("b := a*3 m"), "{unfrozen}");
    Ok(())
}

#[test]
fn edge_capture_refuses_non_definition_and_pending_edits() -> TestResult {
    let (mut docs, id) = opened("capture-edge")?;
    docs.apply(&id, &set("r1", "a + 1 ="))?;
    assert!(docs.calc_capture(&id, "r1").is_err(), "정의가 아닌 영역");
    assert!(docs.calc_capture(&id, "nope").is_err());
    docs.calc_set_auto(&id, false)?;
    docs.apply(&id, &set("r1", "a := 3"))?;
    assert!(docs.calc_capture(&id, "r2").is_err(), "계산하지 않은 편집이 있다");
    Ok(())
}

#[test]
fn golden_system_variables_screen_lists_defaults_and_document_definitions() -> TestResult {
    let (docs, id) = opened("vars")?;
    let state = docs.calc_state(&id)?;
    let vars = state["vars"].as_array().ok_or("vars")?;
    let by = |name: &str| vars.iter().find(|v| v["name"] == name).cloned().unwrap_or(Value::Null);
    // PTC Mathcad Prime 12 "Built-In Constants and Variables" 시스템 변수: TOL = CTOL = 0.001, ORIGIN = 0.
    assert_eq!(by("TOL")["default"], 0.001);
    assert_eq!(by("CTOL")["default"], 0.001);
    assert_eq!(by("ORIGIN")["default"], 0.0);
    assert_eq!(by("ORIGIN")["region"], "r4");
    assert_eq!(by("ORIGIN")["result"]["text"], "1");
    assert_eq!(by("TOL")["region"], Value::Null);
    Ok(())
}
