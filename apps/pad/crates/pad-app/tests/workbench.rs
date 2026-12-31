//! 넓은 작업대의 엔진 길 둘(R0716 ②-B): `workbench_job`(문서 영역의 조건으로 후보 표를 묻는다)·`preview_job`(문서와 무관한 계산 한 번). 가짜 엔진, 창 없음.
//! 후보 그래프(`utilgraph.rs`)와 같은 네 길 중 ①②③ 을 시험한다 — ① 낡은 입력 거절 ② 응답에 보낸 입력이 실림 ③ 팩이 바뀌면 부르기 전·중에 버림(④ 도구 목록 ticket 은 화면 몫).
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};

type TestResult = Result<(), Box<dyn StdError>>;
type Calls = Arc<Mutex<Vec<(String, String)>>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-workbench", name)
}

const FILE: &str = r#"{
  "id": "d1",
  "meta": {"title": "볼나사", "format_version": {"major": 1, "minor": 8}, "units_system": "SI"},
  "sections": [{"id": "s1", "kind": "flow", "regions": [
    {"id": "R", "type": "selector", "calc_on": true, "tool_id": "wb", "inputs": {"stroke_mm": "0.6 m", "mass_kg": "mass"},
     "selection": {"model": "BS-A"},
     "workbench": {"facets": [{"key": "life_h", "text": "2 * mass", "unit": "kg", "label": "수명"}], "checks": ["life"], "snapshot": {"k": 1}}},
    {"id": "P", "type": "selector", "calc_on": true, "tool_id": "plain", "inputs": {"mass_kg": "mass"}},
    {"id": "mass", "type": "math", "calc_on": true, "source": "mass := 100 kg"}
  ], "children": []}]
}
"#;

const CALC: &str = r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"충족","verdict_color":"ok","headline":"가능","items":[{"key":"buckling","value":500.0,"unit":"N","status":"pass","value_state":"finite"}]}"#;
const WB_REPLY: &str = r#"{"ok":true,"tool":"wb","input":{},"error":null,"candidates":[],"workbench":{"total":12,"left":4,"pass":3,"fail":1,"rows":[{"model":"BS-A","verdict":"ok"}],"facet_counts":{},"hints":[],"pick":{"model":"BS-A"},"compare":[]}}"#;

fn info(tool_id: &str) -> Option<ToolInfo> {
    matches!(tool_id, "wb" | "plain").then(|| ToolInfo {
        pins: BTreeMap::from([("mass_kg".into(), "kg".into()), ("stroke_mm".into(), "mm".into())]),
        catalog_sha256: Some("ab12".into()),
        input_keys: Some(["mass_kg", "stroke_mm", "model"].map(String::from).into()),
    })
}

/// 작업대 절이 있는 도구 `wb` 와 없는 `plain`. 후보 진입점·재계산이 받은 것을 따로 적는다.
struct Fake {
    calc: Calls,
    cand: Calls,
    reply: Result<String, String>,
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        info(tool_id)
    }
    fn has_workbench(&self, tool_id: &str) -> bool {
        tool_id == "wb"
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.calc.lock().map_err(|e| e.to_string())?.push((tool_id.into(), input.into()));
        Ok(CALC.into())
    }
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.cand.lock().map_err(|e| e.to_string())?.push((tool_id.into(), input.into()));
        self.reply.clone()
    }
}

struct Opened {
    docs: Docs,
    id: String,
    calc: Calls,
    cand: Calls,
}

fn open_with(reply: Result<String, String>, file: &str, name: &str) -> Result<Opened, Box<dyn StdError>> {
    let (calc, cand) = (Calls::default(), Calls::default());
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calc: calc.clone(), cand: cand.clone(), reply })))?;
    let path = dir(name)?.join("a.odpad");
    let (doc, _) = pad_file::from_str(file)?;
    pad_file::write(&path, &doc)?;
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok(Opened { docs, id, calc, cand })
}

fn open(name: &str) -> Result<Opened, Box<dyn StdError>> {
    open_with(Ok(WB_REPLY.into()), FILE, name)
}

fn err<T>(r: Result<T, String>) -> String {
    r.err().unwrap_or_default()
}

/// 도구 `wb` 가 받은 입력들(영역 R 의 재계산 때와 미리 보기 때). 영역마다 병렬로 평가되니 도구로 가려 읽는다.
fn wb_calls(c: &Calls) -> Result<Vec<String>, Box<dyn StdError>> {
    Ok(c.lock().map_err(|e| e.to_string())?.iter().filter(|(t, _)| t == "wb").map(|(_, i)| i.clone()).collect())
}

fn n(c: &Calls) -> usize {
    c.lock().map(|c| c.len()).unwrap_or(0)
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or(Value::Null)
}

#[test]
fn workbench_asks_the_candidate_entry_with_the_region_input_the_state_pick_and_compare() -> TestResult {
    let o = open("ok")?;
    assert_eq!(n(&o.cand), 0, "열기·재계산은 작업대를 부르지 않는다");
    let out = o.docs.workbench_job(&o.id, "R", &["BS-B".to_owned(), "BS-C".to_owned()])?.run()?;
    // 재계산(calc)에도 같은 작업대 요청이 실려 갔고, 영역의 보낸 입력(`input`)에는 workbench 키가 없다.
    let request = json!({"v": 1, "facets": [{"key": "life_h", "label": "수명", "value": 200}], "checks": ["life"]});
    assert_eq!(json_of(&wb_calls(&o.calc)?[0]), json!({"mass_kg": 100, "model": "BS-A", "stroke_mm": 600, "workbench": request}));
    assert_eq!(out["input"], json!({"mass_kg": 100, "model": "BS-A", "stroke_mm": 600}), "고른 형번(selection.model)은 영역이 보내는 입력에 이미 든다");
    // 후보 진입점에는 입력 + 요청 + pick(selection.model) + compare.
    let (tool, sent) = o.cand.lock().map_err(|e| e.to_string())?[0].clone();
    assert_eq!(tool, "wb");
    let mut want = request.clone();
    want["pick"] = json!("BS-A");
    want["compare"] = json!(["BS-B", "BS-C"]);
    assert_eq!(json_of(&sent), json!({"mass_kg": 100, "model": "BS-A", "stroke_mm": 600, "workbench": want}));
    assert_eq!(out["request"], want);
    assert_eq!(out["workbench"]["total"], 12);
    assert_eq!(out["workbench"]["pick"], json!({"model": "BS-A"}));
    assert_eq!(wb_calls(&o.calc)?.len(), 1, "작업대 호출은 재계산 횟수에 얹히지 않는다");
    Ok(())
}

#[test]
fn a_region_without_a_workbench_state_asks_with_an_empty_request_and_without_pick_or_compare() -> TestResult {
    let file = FILE.replace(r#""selection": {"model": "BS-A"},"#, "").replace(
        r#""workbench": {"facets": [{"key": "life_h", "text": "2 * mass", "unit": "kg", "label": "수명"}], "checks": ["life"], "snapshot": {"k": 1}}"#,
        r#""options": null"#,
    );
    let o = open_with(Ok(WB_REPLY.into()), &file, "empty")?;
    let out = o.docs.workbench_job(&o.id, "R", &[])?.run()?;
    assert_eq!(out["request"], json!({"v": 1, "facets": [], "checks": []}));
    assert_eq!(json_of(&o.cand.lock().map_err(|e| e.to_string())?[0].1)["workbench"], out["request"]);
    assert!(!json_of(&wb_calls(&o.calc)?[0]).as_object().is_some_and(|m| m.contains_key("workbench")), "상태가 없으면 재계산 입력은 예전 그대로");
    Ok(())
}

#[test]
fn job_is_refused_for_what_cannot_ask() -> TestResult {
    let o = open("refuse")?;
    assert!(err(o.docs.workbench_job(&o.id, "mass", &[])).contains("선정기 영역이 아닙니다"));
    assert!(err(o.docs.workbench_job(&o.id, "없는영역", &[])).contains("선정기 영역이 아닙니다"));
    assert!(err(o.docs.workbench_job("d99", "R", &[])).contains("열려 있지 않은"));
    // 작업대 절이 없는 도구.
    assert!(err(o.docs.workbench_job(&o.id, "P", &[])).contains("작업대가 없습니다"));
    // 엔진이 입력을 거절한 영역(식이 틀림)은 엔진에 보낸 입력이 없다.
    let broken = open_with(Ok(WB_REPLY.into()), &FILE.replace("\"0.6 m\"", "\"abc +\""), "broken")?;
    assert!(err(broken.docs.workbench_job(&broken.id, "R", &[])).contains("계산된 입력이 없어"));
    // 엔진이 없는 앱.
    let mut none = Docs::default();
    let path = dir("noengine")?.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(FILE)?.0)?;
    let id = none.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    assert!(err(none.workbench_job(&id, "R", &[])).contains("엔진이 묶여 있지 않습니다"));
    assert_eq!(n(&o.cand) + n(&broken.cand), 0);
    Ok(())
}

#[test]
fn compare_list_is_capped_and_each_model_is_bounded() -> TestResult {
    let o = open("cap")?;
    let many: Vec<String> = (0..16).map(|i| format!("M{i}")).collect();
    assert!(o.docs.workbench_job(&o.id, "R", &many).is_ok(), "16개까지");
    let too_many: Vec<String> = (0..17).map(|i| format!("M{i}")).collect();
    assert!(err(o.docs.workbench_job(&o.id, "R", &too_many)).contains("16개 이하"));
    assert!(o.docs.workbench_job(&o.id, "R", &[String::new()]).is_err(), "빈 형번");
    assert!(o.docs.workbench_job(&o.id, "R", &["x".repeat(257)]).is_err(), "긴 형번");
    Ok(())
}

#[test]
fn errors_are_korean_sentences() -> TestResult {
    let ask = |reply: Result<String, String>, name: &str| -> Result<String, Box<dyn StdError>> {
        let o = open_with(reply, FILE, name)?;
        Ok(err(o.docs.workbench_job(&o.id, "R", &[])?.run()))
    };
    let none = r#"{"ok":false,"tool":"wb:candidates","error":{"code":"unknown_tool","message":"알 수 없는 도구입니다"}}"#;
    assert!(ask(Ok(none.into()), "none")?.contains("작업대가 없습니다"));
    let bad = r#"{"ok":false,"error":{"code":"invalid_input","message":"입력이 틀렸습니다"}}"#;
    assert_eq!(ask(Ok(bad.into()), "bad")?, "입력이 틀렸습니다");
    assert_eq!(ask(Err("셀렉터 계산 시간 초과".into()), "timeout")?, "셀렉터 계산 시간 초과");
    assert!(ask(Ok("not json".into()), "junk")?.contains("JSON"));
    // 팩이 작업대를 모르는 옛 판이면 응답에 작업대 절이 없다.
    assert!(ask(Ok(r#"{"ok":true,"candidates":[]}"#.into()), "old")?.contains("작업대 절이 없습니다"));
    Ok(())
}

// ① 수동 계산 모드에서 계산하지 않은 편집이 쌓이면 남아 있는 입력은 낡았다 — 엔진을 부르지 않고 `stale_input:` 으로 답한다.
#[test]
fn stale_input_is_refused_until_the_edit_is_calculated() -> TestResult {
    let mut o = open("stale")?;
    o.docs.calc_set_auto(&o.id, false)?;
    let set = json!({"op": "set_selector", "region": "R", "inputs": [{"pin": "stroke_mm", "text": "0.7 m"}, {"pin": "mass_kg", "text": "mass"}], "selection": null});
    o.docs.apply(&o.id, &set)?;
    let why = err(o.docs.workbench_job(&o.id, "R", &[]));
    assert!(why.starts_with("stale_input:") && why.contains("입력이 바뀜"), "{why}");
    assert_eq!(n(&o.cand), 0);
    o.docs.calc_now(&o.id, false)?;
    let out = o.docs.workbench_job(&o.id, "R", &[])?.run()?;
    assert_eq!(out["input"], json!({"mass_kg": 100, "stroke_mm": 700}));
    Ok(())
}

// 작업대 안의 변경은 기존 `set_selector` 로 문서에 들어간다(리더 결정 1) — workbench 키만 바꾸는 한 번의 편집이고 되돌리면 이전 상태다.
#[test]
fn a_change_made_in_the_workbench_goes_through_set_selector_and_the_next_job_uses_it() -> TestResult {
    let mut o = open("edit")?;
    let state = json!({"facets": [{"key": "life_h", "text": "3 * mass", "unit": "kg"}], "checks": []});
    let set = json!({"op": "set_selector", "region": "R", "inputs": [{"pin": "stroke_mm", "text": "0.6 m"}, {"pin": "mass_kg", "text": "mass"}],
        "selection": {"model": "BS-B"}, "workbench": state});
    o.docs.apply(&o.id, &set)?;
    let out = o.docs.workbench_job(&o.id, "R", &[])?.run()?;
    assert_eq!(out["request"]["facets"], json!([{"key": "life_h", "value": 300}]));
    assert_eq!(out["request"]["pick"], "BS-B");
    assert_eq!(o.docs.summary_of(&o.id)?["regions"].to_string().matches("snapshot").count(), 0, "새 상태로 통째 바뀐다");
    o.docs.undo(&o.id)?;
    let back = o.docs.workbench_job(&o.id, "R", &[])?.run()?;
    assert_eq!(back["request"]["facets"], json!([{"key": "life_h", "label": "수명", "value": 200}]), "되돌리면 이전 상태");
    Ok(())
}

// ③ 작업을 만든 뒤 팩(엔진)이 바뀌면 옛 엔진을 부르지 않고, 실행 중에 바뀌면 결과를 버린다.
#[test]
fn job_is_dropped_when_the_pack_changes_before_or_during_the_call() -> TestResult {
    let mut o = open("swap")?;
    let job = o.docs.workbench_job(&o.id, "R", &[])?;
    let fresh = Fake { calc: Calls::default(), cand: Calls::default(), reply: Ok(WB_REPLY.into()) };
    o.docs.set_selector(Arc::new(CachedSelector::new(fresh)))?;
    assert!(err(job.run()).contains("팩이 바뀌"));
    assert_eq!(n(&o.cand), 0, "바뀐 뒤에는 옛 엔진도 부르지 않는다");

    let (started_tx, started) = mpsc::channel::<()>();
    let (go, gate) = mpsc::channel::<()>();
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(Gated { started: Mutex::new(started_tx), gate: Mutex::new(gate) })))?;
    let path = dir("swap2")?.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(FILE)?.0)?;
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    let job = docs.workbench_job(&id, "R", &[])?;
    let worker = std::thread::spawn(move || job.run());
    started.recv()?;
    docs.set_selector(Arc::new(CachedSelector::new(Fake { calc: Calls::default(), cand: Calls::default(), reply: Ok(WB_REPLY.into()) })))?;
    go.send(())?;
    let why = worker.join().map_err(|_| "작업 스레드가 죽음")?.err().unwrap_or_default();
    assert!(why.contains("팩이 바뀌"), "{why}");
    Ok(())
}

/// candidates·calc 가 시작을 알리고 신호가 올 때까지 멈춰 있는 엔진(재계산은 바로 답한다).
struct Gated {
    started: Mutex<mpsc::Sender<()>>,
    gate: Mutex<mpsc::Receiver<()>>,
}

impl SelectorEngine for Gated {
    fn version(&self) -> String {
        "v-gated".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        info(tool_id)
    }
    fn has_workbench(&self, tool_id: &str) -> bool {
        tool_id == "wb"
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok(CALC.into())
    }
    fn candidates(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        self.started.lock().map_err(|e| e.to_string())?.send(()).map_err(|e| e.to_string())?;
        self.gate.lock().map_err(|e| e.to_string())?.recv().map_err(|e| e.to_string())?;
        Ok(WB_REPLY.into())
    }
}

#[test]
fn preview_runs_one_calc_with_the_tool_unit_input_and_leaves_the_document_alone() -> TestResult {
    let o = open("preview")?;
    let before = o.docs.summary_of(&o.id)?;
    let input = json!({"mass_kg": 80, "stroke_mm": 450});
    let out = o.docs.preview_job("wb", &input)?.run()?;
    assert_eq!(out["input"], input);
    assert_eq!(out["result"]["verdict"], "ok");
    let calls = wb_calls(&o.calc)?;
    assert_eq!(calls.len(), 2, "열 때 재계산 하나 + 미리 보기 하나");
    assert_eq!(json_of(&calls[1]), input, "패드 식·단위 환산 없이 도구 단위 그대로");
    assert_eq!(o.docs.summary_of(&o.id)?, before, "문서·영역·결과는 그대로");
    Ok(())
}

#[test]
fn preview_refusals_and_engine_failures() -> TestResult {
    let o = open("preview-bad")?;
    assert!(err(o.docs.preview_job("wb", &json!([1]))).contains("JSON 객체"));
    assert!(err(o.docs.preview_job("wb", &json!("글"))).contains("JSON 객체"));
    assert!(err(o.docs.preview_job("nope", &json!({}))).contains("계산 항목 'nope' 가 없습니다"));
    assert_eq!(err(o.docs.preview_job("ballscrew", &json!({}))), "계산 항목 'ballscrew' 는 걷은 옛 도구라 새로 계산할 수 없습니다");
    let big = json!({"k": "x".repeat(256 * 1024)});
    assert!(err(o.docs.preview_job("wb", &big)).contains("너무 큽니다"));
    assert!(err(Docs::default().preview_job("wb", &json!({}))).contains("엔진이 묶여 있지 않습니다"));
    // 값 칸을 치는 중의 어긋난 입력은 엔진이 ok:false 로 답해도 정상 결과로 온다.
    let bad = open_with(Ok(WB_REPLY.into()), FILE, "preview-bad2")?;
    assert!(bad.docs.preview_job("wb", &json!({"mass_kg": "x"}))?.run().is_ok());
    // 팩이 바뀌면 버린다.
    let mut o = open("preview-swap")?;
    let job = o.docs.preview_job("wb", &json!({}))?;
    o.docs.set_selector(Arc::new(CachedSelector::new(Fake { calc: Calls::default(), cand: Calls::default(), reply: Ok(WB_REPLY.into()) })))?;
    assert!(err(job.run()).contains("팩이 바뀌"));
    Ok(())
}

#[test]
fn the_region_view_carries_the_workbench_state_only_when_there_is_one() -> TestResult {
    let o = open("view")?;
    let summary = o.docs.summary_of(&o.id)?;
    let sel = |id: &str| -> Value { summary["regions"].as_array().into_iter().flatten().find(|r| r["id"] == id).map_or(Value::Null, |r| r["selector"].clone()) };
    assert_eq!(sel("R")["workbench"]["checks"], json!(["life"]));
    assert_eq!(sel("R")["workbench"]["snapshot"], json!({"k": 1}));
    assert_eq!(sel("P")["tool_id"], "plain");
    assert!(sel("P").get("workbench").is_none(), "상태가 없으면 키가 없어 화면 모양은 예전 그대로");
    Ok(())
}
