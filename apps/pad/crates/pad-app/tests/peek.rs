//! 링크 카드 미리보기(R0726 연동 2단계, ErgoDesigner `docs/연동.md` §2): 열린 문서는 화면 값을 바로, 안 열린 문서는 파일을 읽어 계산하고, 5초 상한·신뢰 규칙·이름표 규칙을 지킨다.
//! 이름표 규칙은 웹 `ergolink.js labelOf` 와 같은 입력(`peek_label_vectors.json`)으로 맞댄다(웹 쪽은 `ergolink.test.js`).
use pad_app::{Docs, Peek, peek_label};
use pad_core::{SelectorEngine, ToolInfo};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    error::Error as StdError,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-peek", name)
}

const FILE: &str = r#"{
  "id": "d1",
  "meta": {"title": "값 확인", "format_version": {"major": 1, "minor": 0}, "units_system": "SI"},
  "sections": [{"id": "s1", "kind": "flow", "regions": [
    {"id": "mass", "type": "math", "calc_on": true, "source": "mass := 100 kg"},
    {"id": "len", "type": "math", "calc_on": true, "source": "len := 2 m"},
    {"id": "R", "type": "selector", "calc_on": true, "tool_id": "ballscrew", "inputs": {"mass_kg": "mass"}}
  ], "children": []}]
}
"#;

struct Fake(Arc<AtomicUsize>);

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "v-fake".into()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        (tool_id == "ballscrew").then(|| ToolInfo { pins: BTreeMap::from([("mass_kg".into(), "kg".into())]), catalog_sha256: Some("ab".into()), input_keys: None })
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(r#"{"ok":true,"verdict":"ok","complete":true,"verdict_label":"적합","verdict_color":"ok","headline":"쓸 수 있습니다","items":[]}"#.into())
    }
}

fn write_doc(name: &str, text: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let path = dir(name)?.join("a.odpad");
    let (doc, _) = pad_file::from_str(text)?;
    pad_file::write(&path, &doc)?;
    Ok(path)
}

fn ready(p: Peek) -> Result<Value, Box<dyn StdError>> {
    match p {
        Peek::Ready(v) => Ok(v),
        Peek::Job(_) => Err("열린 문서인데 일이 나왔다".into()),
    }
}

fn job(p: Peek) -> Result<pad_app::PeekJob, Box<dyn StdError>> {
    match p {
        Peek::Job(j) => Ok(j),
        Peek::Ready(_) => Err("안 열린 문서인데 바로 값이 나왔다".into()),
    }
}

#[test]
fn open_document_answers_at_once_with_the_value_the_screen_shows() -> TestResult {
    let path = write_doc("open", FILE)?;
    let mut docs = Docs::default();
    docs.open(&path)?;
    let v = ready(docs.peek(&path, "mass")?)?;
    assert_eq!(v["found"], true);
    assert_eq!(v["open"], true);
    assert_eq!(v["region_found"], true);
    let text = v["text"].as_str().ok_or("text 없음")?;
    assert!(text.contains("100"), "{text}");
    assert_eq!(v["label"].as_str(), peek_label(text).as_deref());
    assert!(v.get("error").is_none());
    // 없는 영역·문서 링크(영역 없음)
    let none = ready(docs.peek(&path, "없는영역")?)?;
    assert_eq!((none["found"].clone(), none["region_found"].clone()), (true.into(), false.into()));
    assert!(none.get("text").is_none());
    let doc_only = ready(docs.peek(&path, "")?)?;
    assert_eq!(doc_only["region_found"], true);
    assert!(doc_only.get("text").is_none());
    Ok(())
}

#[test]
fn unopened_document_is_read_and_computed_in_a_job_without_opening_it() -> TestResult {
    let path = write_doc("closed", FILE)?;
    let docs = Docs::default();
    let started = Instant::now();
    let v = job(docs.peek(&path, "len")?)?.run_within(Duration::from_secs(5))?;
    assert!(started.elapsed() < Duration::from_secs(5));
    assert_eq!((v["found"].clone(), v["open"].clone(), v["region_found"].clone()), (true.into(), false.into(), true.into()));
    assert!(v["text"].as_str().ok_or("text 없음")?.contains('2'), "{v}");
    assert!(docs.document("d1").is_none(), "미리보기가 문서를 열어 두면 안 된다");
    assert_eq!(ready_or_job_kind(docs.peek(&path, "len")?), "job", "두 번째도 여전히 안 열림");
    // 열려 있을 때와 닫혀 있을 때의 값이 같다(같은 글 → 카드가 '바뀜'으로 잘못 내지 않는다)
    let mut opened = Docs::default();
    opened.open(&path)?;
    let live = ready(opened.peek(&path, "len")?)?;
    assert_eq!(live["text"], v["text"]);
    assert_eq!(live["label"], v["label"]);
    Ok(())
}

fn ready_or_job_kind(p: Peek) -> &'static str {
    match p {
        Peek::Ready(_) => "ready",
        Peek::Job(_) => "job",
    }
}

#[test]
fn missing_file_and_unopened_unknown_region_are_reported() -> TestResult {
    let docs = Docs::default();
    let gone = dir("gone")?.join("없음.odpad");
    let e = docs.peek(&gone, "mass").err().ok_or("없는 파일이 통과")?;
    assert!(e.contains("문서를 찾을 수 없습니다"), "{e}");
    let path = write_doc("noregion", FILE)?;
    let v = job(docs.peek(&path, "nope")?)?.run_within(Duration::from_secs(5))?;
    assert_eq!((v["found"].clone(), v["region_found"].clone()), (true.into(), false.into()));
    // 읽을 수 없는 파일(깨진 글)은 오류 — 카드가 '확인 못 함'으로 낸다
    let bad = dir("bad")?.join("a.odpad");
    std::fs::write(&bad, "이건 문서가 아니다")?;
    assert!(job(docs.peek(&bad, "mass")?)?.run_within(Duration::from_secs(5)).is_err());
    Ok(())
}

#[test]
fn unopened_untrusted_document_never_calls_the_selector_engine() -> TestResult {
    let path = write_doc("untrusted", FILE)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let mut docs = Docs::default();
    docs.set_data_dir(dir("untrusted-data")?);
    docs.set_selector(Arc::new(Fake(calls.clone())))?; // 캐시 없는 엔진 — 캐시가 있으면 신뢰한 뒤에도 같은 입력이 엔진까지 안 간다
    let v = job(docs.peek(&path, "R")?)?.run_within(Duration::from_secs(5))?;
    assert_eq!(calls.load(Ordering::SeqCst), 0, "신뢰 목록에 없는 문서는 엔진을 부르지 않는다: {v}");
    assert_eq!(v["region_found"], true);
    // 맞대기: 같은 문서를 신뢰한 뒤 닫으면(신뢰는 남는다) 안 열린 채로도 엔진을 부른다 — 위 0 이 '엔진이 아예 안 불림'이 아님을 보인다
    let id = docs.open(&path)?["id"].as_str().ok_or("id")?.to_owned();
    docs.trust_document(&id, &path, false)?;
    docs.close(&id)?;
    let before = calls.load(Ordering::SeqCst);
    job(docs.peek(&path, "R")?)?.run_within(Duration::from_secs(5))?;
    assert!(calls.load(Ordering::SeqCst) > before, "신뢰한 문서는 엔진을 부른다");
    Ok(())
}

/// 안 열린 문서의 기호 영역: 보조를 띄우지 않고, 저장된 답(`.results.json`)이 없으면 오류가 아니라 "열어야 구할 수 있다"(`needs_open`)로 알린다.
/// 저장된 답을 쓰는 길은 `sym.rs` 단위 시험(`saved_only_host_serves_saved_answers…`)이 본다 — 보조(SymPy)가 없는 환경에서도 돌게 키를 직접 만든다.
#[test]
fn unopened_symbolic_region_without_a_saved_answer_says_it_needs_opening() -> TestResult {
    let text = FILE.replace(r#"{"id": "len","#, r#"{"id": "sy", "type": "math", "calc_on": true, "source": "mass -> simplify"},
    {"id": "len","#);
    let path = write_doc("symbolic", &text)?;
    let docs = Docs::default();
    let v = job(docs.peek(&path, "sy")?)?.run_within(Duration::from_secs(5))?;
    assert_eq!(v["needs_open"], true, "{v}");
    assert!(v.get("error").is_none() && v.get("text").is_none(), "{v}");
    // 같은 문서의 보통 영역은 그대로 값이 나온다
    let v = job(docs.peek(&path, "mass")?)?.run_within(Duration::from_secs(5))?;
    assert_eq!(v["open"], false);
    assert!(v["text"].as_str().is_some_and(|t| t.contains("100")), "{v}");
    Ok(())
}

#[test]
fn the_five_second_cap_stops_a_slow_job_and_reports_a_timeout() -> TestResult {
    // 상한 함수는 일이 느릴 때를 정확히 보려고 공개 `PeekJob` 대신 같은 틀의 시험용 일꾼으로 본다 — 실제 일은 위 시험들이 본다.
    let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = stopped.clone();
    let started = Instant::now();
    let r: Result<(), String> = pad_app::run_capped_for_test(Duration::from_millis(100), move || {
        std::thread::sleep(Duration::from_millis(1500));
        Ok(())
    }, move || flag.store(true, Ordering::SeqCst));
    let waited = started.elapsed();
    assert!(r.as_ref().err().is_some_and(|e| e.contains("시간 초과")), "{r:?}");
    assert!(waited < Duration::from_millis(1000), "상한을 넘겨 기다렸다: {waited:?}");
    assert!(stopped.load(Ordering::SeqCst), "시간 초과가 멈춤 신호를 켜야 한다");
    Ok(())
}

#[test]
fn label_rule_matches_the_shared_vectors() -> TestResult {
    let raw = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/peek_label_vectors.json"))?;
    let rows: Vec<Value> = serde_json::from_str(&raw)?;
    assert!(rows.len() >= 10);
    for r in rows {
        let text = r["text"].as_str().ok_or("text")?;
        assert_eq!(peek_label(text), r["label"].as_str().map(str::to_owned), "{text:?}");
    }
    Ok(())
}
