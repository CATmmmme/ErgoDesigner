//! 셀렉터 영역 '후보 그래프'(R-pad-utilgraph, W3-14·X17): 엔진의 후보 진입점을 사용자가 누를 때만 부르고, 영역이 엔진에 보낸 입력을 그대로 쓴다. 가짜 엔진, 창 없음.
//! 실제 엔진으로 후보 진입점을 부르는 시험은 pad-sel `tests/real.rs`·셀렉터 저장소 쪽에 있다(여기는 앱 연결만).
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    path::PathBuf,
    sync::{Arc, Mutex},
};

type TestResult = Result<(), Box<dyn StdError>>;
type Calls = Arc<Mutex<Vec<String>>>;
type CandCalls = Arc<Mutex<Vec<(String, String)>>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-utilgraph", name)
}

// 영역 R(셀렉터)과 수식 영역 mass. 0.6 m 는 도구 단위(mm)로 환산돼 엔진에 간다.
const FILE: &str = r#"{
  "id": "d1",
  "meta": {"title": "볼나사", "format_version": {"major": 1, "minor": 0}, "units_system": "SI"},
  "sections": [{"id": "s1", "kind": "flow", "regions": [
    {"id": "R", "type": "selector", "calc_on": true, "tool_id": "ballscrew", "inputs": {"stroke_mm": "0.6 m", "mass_kg": "mass"}},
    {"id": "mass", "type": "math", "calc_on": true, "source": "mass := 100 kg"}
  ], "children": []}]
}
"#;

const REPLY: &str = r#"{"ok":true,"verdict":"ng","complete":true,"verdict_label":"부적합","verdict_color":"error",
  "headline":"사용할 수 없습니다","items":[{"key":"buckling","value":500.0,"unit":"N","status":"pass","value_state":"finite"}]}"#;

const CANDIDATES_REPLY: &str = r#"{"ok":true,"tool":"ballscrew","input":{},"error":null,"candidates":[
  {"model":"BS-A","verdict":"ok","graph":{"state":"point","y":0.42,"item_key":"life","reason":""}},
  {"model":"BS-B","verdict":"ng","graph":{"state":"point","y":1.31,"item_key":"life","reason":""}},
  {"model":"BS-C","verdict":"pending","graph":{"state":"unsupported","y":null,"reason":"사용률을 정할 수 없어요."}}]}"#;

fn info(tool_id: &str) -> Option<ToolInfo> {
    (tool_id == "ballscrew").then(|| ToolInfo {
        pins: BTreeMap::from([("mass_kg".into(), "kg".into()), ("stroke_mm".into(), "mm".into())]),
        catalog_sha256: Some("ab12".into()),
        input_keys: None,
    })
}

/// 후보 진입점이 있는 가짜 엔진: 재계산(calc)과 후보(candidates)가 받은 것을 따로 센다.
struct CandFake {
    calc_calls: Calls,
    cand_calls: CandCalls,
    cand_reply: Result<String, String>,
}

impl SelectorEngine for CandFake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        info(tool_id)
    }
    fn calc(&self, _tool_id: &str, input: &str) -> Result<String, String> {
        self.calc_calls.lock().map_err(|e| e.to_string())?.push(input.to_owned());
        Ok(REPLY.into())
    }
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.cand_calls.lock().map_err(|e| e.to_string())?.push((tool_id.to_owned(), input.to_owned()));
        self.cand_reply.clone()
    }
}

/// 후보를 구현하지 않은 엔진(기본 구현만 있다).
struct NoCand;

impl SelectorEngine for NoCand {
    fn version(&self) -> String {
        "v-nocand".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        info(tool_id)
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok(REPLY.into())
    }
}

fn open_doc(docs: &mut Docs, file: &str, name: &str) -> Result<String, Box<dyn StdError>> {
    let path = dir(name)?.join("a.odpad");
    let (doc, _) = pad_file::from_str(file)?;
    pad_file::write(&path, &doc)?;
    Ok(docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned())
}

struct Opened {
    docs: Docs,
    id: String,
    calc_calls: Calls,
    cand_calls: CandCalls,
}

fn open_cand(reply: Result<String, String>, file: &str, name: &str) -> Result<Opened, Box<dyn StdError>> {
    let (calc_calls, cand_calls) = (Calls::default(), CandCalls::default());
    let engine = CandFake { calc_calls: calc_calls.clone(), cand_calls: cand_calls.clone(), cand_reply: reply };
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(engine)))?;
    let id = open_doc(&mut docs, file, name)?;
    Ok(Opened { docs, id, calc_calls, cand_calls })
}

fn err<T>(r: Result<T, String>) -> String {
    r.err().unwrap_or_default()
}

fn n_calls<T>(c: &Arc<Mutex<Vec<T>>>) -> Result<usize, Box<dyn StdError>> {
    Ok(c.lock().map_err(|e| e.to_string())?.len())
}

#[test]
fn candidates_use_the_input_the_region_sent_and_only_when_asked() -> TestResult {
    let o = open_cand(Ok(CANDIDATES_REPLY.into()), FILE, "ok")?;
    assert_eq!(n_calls(&o.cand_calls)?, 0, "열기·재계산은 후보를 부르지 않는다");
    let out = o.docs.candidates_job(&o.id, "R")?.run()?;
    // 엔진에는 도구 이름(접미사 없이)과 재계산 때 보낸 입력 그대로.
    let sent = o.calc_calls.lock().map_err(|e| e.to_string())?[0].clone();
    assert_eq!(*o.cand_calls.lock().map_err(|e| e.to_string())?, vec![("ballscrew".to_owned(), sent.clone())]);
    assert_eq!(sent.parse::<Value>()?, json!({"mass_kg": 100, "stroke_mm": 600}));
    assert_eq!(out["input"], sent.parse::<Value>()?);
    assert_eq!(out["points"][0], json!({"label": "BS-A", "graph": {"state": "point", "y": 0.42, "item_key": "life", "reason": ""}}));
    assert_eq!(out["points"][1]["graph"]["y"], 1.31);
    assert_eq!(out["points"][2], json!({"label": "BS-C", "graph": {"state": "unsupported", "y": null, "reason": "사용률을 정할 수 없어요."}}));
    assert_eq!(out["points"].as_array().map(Vec::len), Some(3));
    assert_eq!(n_calls(&o.calc_calls)?, 1, "후보 호출은 재계산 횟수에 얹히지 않는다");
    Ok(())
}

#[test]
fn errors_are_korean_sentences() -> TestResult {
    let ask = |reply: Result<String, String>, name: &str| -> Result<Option<String>, Box<dyn StdError>> {
        let o = open_cand(reply, FILE, name)?;
        Ok(o.docs.candidates_job(&o.id, "R")?.run().err())
    };
    // 후보 진입점이 없는 도구: 엔진은 ok:false·unknown_tool.
    let none = r#"{"ok":false,"tool":"ballscrew:candidates","error":{"code":"unknown_tool","message":"알 수 없는 도구입니다"}}"#;
    let why = ask(Ok(none.into()), "none")?.ok_or("오류여야 함")?;
    assert!(why.contains("ballscrew") && why.contains("후보 그래프가 없습니다"), "{why}");
    // 다른 오류 코드는 엔진 문장 그대로.
    let bad = r#"{"ok":false,"error":{"code":"invalid_input","message":"입력이 틀렸습니다"}}"#;
    assert_eq!(ask(Ok(bad.into()), "bad")?.as_deref(), Some("입력이 틀렸습니다"));
    // 엔진 호출 자체가 실패(시간 초과 등).
    assert_eq!(ask(Err("셀렉터 계산 시간 초과".into()), "timeout")?.as_deref(), Some("셀렉터 계산 시간 초과"));
    // 응답이 JSON 이 아님 / 후보 목록 없음.
    assert!(ask(Ok("not json".into()), "junk")?.is_some_and(|e| e.contains("JSON")));
    assert!(ask(Ok(r#"{"ok":true}"#.into()), "nolist")?.is_some_and(|e| e.contains("후보 목록")));
    Ok(())
}

#[test]
fn job_refuses_what_has_no_input_to_send() -> TestResult {
    let o = open_cand(Ok(CANDIDATES_REPLY.into()), FILE, "refuse")?;
    assert!(err(o.docs.candidates_job(&o.id, "mass")).contains("선정기 영역이 아닙니다"), "수식 영역");
    assert!(err(o.docs.candidates_job(&o.id, "없는영역")).contains("선정기 영역이 아닙니다"));
    assert!(err(o.docs.candidates_job("d99", "R")).contains("열려 있지 않은"));
    assert_eq!(n_calls(&o.cand_calls)?, 0);

    // 엔진이 입력을 거절한 영역(식이 틀림)은 엔진에 보낸 입력이 없다 — 후보도 구하지 않는다.
    let broken = open_cand(Ok(CANDIDATES_REPLY.into()), &FILE.replace("\"0.6 m\"", "\"abc +\""), "broken")?;
    assert!(err(broken.docs.candidates_job(&broken.id, "R")).contains("계산된 입력이 없어"));
    assert_eq!(n_calls(&broken.cand_calls)?, 0);
    Ok(())
}

#[test]
fn no_engine_or_engine_without_candidates_is_an_error_not_a_crash() -> TestResult {
    let mut none = Docs::default();
    let id = open_doc(&mut none, FILE, "noengine")?;
    assert!(none.candidates_job(&id, "R").err().is_some_and(|e| e.contains("엔진이 묶여 있지 않습니다")));

    let mut old = Docs::default();
    old.set_selector(Arc::new(CachedSelector::new(NoCand)))?;
    let id = open_doc(&mut old, FILE, "nocand")?;
    assert!(old.candidates_job(&id, "R")?.run().err().is_some_and(|e| e.contains("후보 계산을 지원하지 않습니다")));
    Ok(())
}

// 2차 1번: 수동 계산 모드에서 계산하지 않은 편집이 쌓이면 남아 있는 scene_inputs 는 낡았다 — 후보를 구하지 않고 '입력이 바뀜' 오류 종류로 답한다.
#[test]
fn job_is_refused_while_edits_wait_for_calculation() -> TestResult {
    let mut o = open_cand(Ok(CANDIDATES_REPLY.into()), FILE, "stale")?;
    o.docs.calc_set_auto(&o.id, false)?;
    let set = json!({"op": "set_selector", "region": "R", "inputs": [{"pin": "stroke_mm", "text": "0.7 m"}, {"pin": "mass_kg", "text": "mass"}], "selection": null});
    o.docs.apply(&o.id, &set)?;
    assert_eq!(n_calls(&o.calc_calls)?, 1, "수동 모드라 재계산은 없다");
    let why = err(o.docs.candidates_job(&o.id, "R"));
    assert!(why.starts_with("stale_input:") && why.contains("입력이 바뀜"), "{why}");
    assert_eq!(n_calls(&o.cand_calls)?, 0);
    // 계산하면 새 입력으로 그래프를 구한다.
    o.docs.calc_now(&o.id, false)?;
    let out = o.docs.candidates_job(&o.id, "R")?.run()?;
    assert_eq!(out["input"], json!({"mass_kg": 100, "stroke_mm": 700}));
    Ok(())
}

// 2차 2번: 작업을 만든 뒤 팩(엔진)이 바뀌면 옛 엔진을 부르지 않고, 실행 중에 바뀌면 결과를 버린다.
#[test]
fn job_is_dropped_when_the_pack_changes_before_or_during_the_call() -> TestResult {
    let mut o = open_cand(Ok(CANDIDATES_REPLY.into()), FILE, "swap")?;
    let job = o.docs.candidates_job(&o.id, "R")?;
    let fresh = CandFake { calc_calls: Calls::default(), cand_calls: CandCalls::default(), cand_reply: Ok(CANDIDATES_REPLY.into()) };
    o.docs.set_selector(Arc::new(CachedSelector::new(fresh)))?;
    let why = err(job.run());
    assert!(why.contains("팩이 바뀌"), "{why}");
    assert_eq!(n_calls(&o.cand_calls)?, 0, "바뀐 뒤에는 옛 엔진도 새 팩도 부르지 않는다");

    // 호출이 도는 사이에 바뀌는 경우(문서 잠금 밖 실행이라 추월당한다): 호출은 끝나도 결과는 버린다.
    let (started_tx, started) = std::sync::mpsc::channel::<()>();
    let (go, gate) = std::sync::mpsc::channel::<()>();
    let engine = Gated { started: Mutex::new(started_tx), gate: Mutex::new(gate) };
    let mut docs = Docs::default();
    docs.set_selector(Arc::new(CachedSelector::new(engine)))?;
    let id = open_doc(&mut docs, FILE, "swap2")?;
    let job = docs.candidates_job(&id, "R")?;
    let worker = std::thread::spawn(move || job.run());
    started.recv()?;
    docs.set_selector(Arc::new(CachedSelector::new(NoCand)))?;
    go.send(())?;
    let why = worker.join().map_err(|_| "작업 스레드가 죽음")?.err().unwrap_or_default();
    assert!(why.contains("팩이 바뀌"), "{why}");
    Ok(())
}

/// candidates 가 시작을 알리고 신호가 올 때까지 멈춰 있는 엔진.
struct Gated {
    started: Mutex<std::sync::mpsc::Sender<()>>,
    gate: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl SelectorEngine for Gated {
    fn version(&self) -> String {
        "v-gated".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        info(tool_id)
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok(REPLY.into())
    }
    fn candidates(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        self.started.lock().map_err(|e| e.to_string())?.send(()).map_err(|e| e.to_string())?;
        self.gate.lock().map_err(|e| e.to_string())?.recv().map_err(|e| e.to_string())?;
        Ok(CANDIDATES_REPLY.into())
    }
}
