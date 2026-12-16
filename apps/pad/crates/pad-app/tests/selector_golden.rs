//! 셀렉터 사례 대조(P1 G5): 같은 사례 입력을 (1) 묶인 엔진에 그대로 보낸 응답과 (2) 패드 selector 영역을 거쳐 엔진에 간 요청·응답이
//! 결정적으로 같은지 본다. 정답은 엔진 직접 응답이다(패드 구현값을 정답으로 넣지 않는다).
//! 사례: `PAD_SELECTOR_ROOT`(엔진 대조 때 꼭 준다)의 `webapp/py/cases/*.json`(읽기만).
//! 엔진: `PAD_ENGINE_DIR`(scripts/bundle_selector.py 산출 폴더) — 없으면 stderr 에 "건너뜀" 하고 끝낸다.
#![cfg(feature = "py-oracle")]
mod common;
use pad_app::{BoundSelector, Docs};
use pad_core::{SelectorEngine, ToolInfo};
use serde_json::{Map, Value, json};
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

type TestResult = Result<(), Box<dyn StdError>>;
type Case = (String, String, Value);
type Calls = Arc<Mutex<Vec<(String, Result<String, String>)>>>;

/// 비교 규칙(지시서 p1-g5): 엔진 봉투의 `request_id`·`id`·`ms` 는 `pad_sel::Outcome::Result` 가 이미 떼어 `json` 글만 준다.
/// 응답은 그 `json` 글이 바이트 동일해야 하고, 요청 입력은 키 집합이 같고 숫자는 `f64` 값이 같아야 한다(JSON 글 `600` 과 `600.0` 은 같은 숫자).
const RULE: &str = "응답 json 글 바이트 동일 + 요청 입력 키·숫자(f64) 동일";

/// 패드가 엔진에 보낸 (입력 글, 응답)을 기록한다.
struct Recorder {
    inner: BoundSelector,
    calls: Calls,
}

impl SelectorEngine for Recorder {
    fn version(&self) -> String {
        self.inner.version()
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.inner.tool(tool_id)
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        let out = self.inner.calc(tool_id, input);
        if let Ok(mut c) = self.calls.lock() {
            c.push((input.to_owned(), out.clone()));
        }
        out
    }
}

/// 도구 명세 단위 글(`tool.json` `inputs[].unit`) → 패드 식에 쓰는 글. 표기만 다른 것(첨자·가운뎃점·℃)과 분당 횟수만 바꾼다.
/// 패드 쪽 별칭 표(`selector.rs` tool_unit)를 부르지 않고 시험이 따로 쓴다 — 어긋나면 패드 `unknown_unit` 등으로 드러난다.
fn pad_text(n: f64, unit: &str) -> String {
    let u = unit.trim();
    match u {
        "" | "개" | "회" | "링크" | "T" => format!("{n}"),
        "min⁻¹" | "r/min" | "RPM" | "rpm" | "회/min" => format!("{n}/min"),
        "mNm" => format!("{n} mN*m"),
        "sec" => format!("{n} s"),
        "시간" => format!("{n} h"),
        _ => format!("{n} {}", u.replace("⁻¹", "^-1").replace('²', "^2").replace('³', "^3").replace('·', "*").replace('℃', "°C")),
    }
}

/// 사례 하나의 입력을 selector 영역 하나짜리 문서 글로 만든다. 패드 영역으로 표현 못 하면 Err(건너뜀 이유).
fn region_file(tool: &str, input: &Value, info: &ToolInfo) -> Result<String, String> {
    let obj = input.as_object().ok_or("입력이 객체가 아님")?;
    let mut pins = Map::new();
    for (k, v) in obj {
        let text = match v {
            Value::Number(n) => {
                let unit = info.pins.get(k).ok_or("숫자지만 도구 명세 핀 표에 없는 키")?;
                pad_text(n.as_f64().ok_or("숫자를 f64 로 못 읽음")?, unit)
            }
            // 패드 글 리터럴(pad-parse lexer.rs string: \" \\ \n 만 이스케이프).
            Value::String(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")),
            Value::Null => String::new(), // 빈 식 칸은 null 로 나간다
            // 패드 식에 참거짓 리터럴이 없어 비교식(참거짓 값)으로 쓴다.
            Value::Bool(b) => (if *b { "1 < 2" } else { "2 < 1" }).into(),
            Value::Array(_) | Value::Object(_) => return Err("배열·객체 입력(패드 식으로 못 씀)".into()),
        };
        pins.insert(k.clone(), Value::String(text));
    }
    Ok(json!({
        "id": "d1",
        "meta": {"title": "g5", "format_version": {"major": 1, "minor": 0}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "children": [],
            "regions": [{"id": "R", "type": "selector", "calc_on": true, "tool_id": tool, "inputs": pins}]}]
    })
    .to_string())
}

/// 요청 입력 동일: 키 집합 같고 숫자는 f64 값이 같다.
fn same_input(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same_input(v, w))),
        _ => a == b,
    }
}

fn cases_dir() -> Result<PathBuf, Box<dyn StdError>> {
    let root = std::env::var_os("PAD_SELECTOR_ROOT").ok_or("PAD_SELECTOR_ROOT 없음")?;
    Ok(PathBuf::from(root).join("webapp/py/cases"))
}

fn load_cases(dir: &Path) -> Result<Vec<Case>, Box<dyn StdError>> {
    let mut files: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    files.sort_by_key(|f| f.file_name());
    let mut out = Vec::new();
    for f in files {
        let doc: Value = serde_json::from_slice(&fs::read(f.path())?)?;
        let tool = doc["tool"].as_str().ok_or("tool 없음")?;
        for c in doc["cases"].as_array().ok_or("cases 없음")? {
            out.push((tool.to_owned(), c["name"].as_str().unwrap_or("?").to_owned(), c["input"].clone()));
        }
    }
    Ok(out)
}

#[test]
fn selector_cases_match_between_direct_engine_and_pad_region() -> TestResult {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — 셀렉터 사례 대조");
        return Ok(());
    };
    let cases = load_cases(&cases_dir()?)?;
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-sel-golden");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work)?;
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &work.join("log"));
    let info_src = common::bound(&selector, &engine_dir);

    let (mut passed, mut skipped, mut bad) = (0, Vec::<Value>::new(), Vec::<Value>::new());
    for (i, (tool, name, input)) in cases.iter().enumerate() {
        let skip = |why: String| json!({"tool": tool, "case": name, "why": why});
        let Some(info) = info_src.tool(tool) else {
            skipped.push(skip("엔진 목록에 도구 없음".into()));
            continue;
        };
        let file = match region_file(tool, input, &info) {
            Ok(f) => f,
            Err(why) => {
                skipped.push(skip(why));
                continue;
            }
        };
        // (1) 사례 입력을 엔진에 그대로.
        let direct = match selector.calc(tool, input.clone(), Duration::from_secs(60), &pad_sel::Cancellation::default())? {
            pad_sel::Outcome::Result { json, .. } => json,
            pad_sel::Outcome::Unsupported => {
                skipped.push(skip("엔진이 도구를 지원하지 않음".into()));
                continue;
            }
        };
        // (2) 패드 영역 경유.
        let calls: Calls = Arc::new(Mutex::new(Vec::new()));
        let mut docs = Docs::default();
        docs.set_selector(Arc::new(Recorder { inner: common::bound(&selector, &engine_dir), calls: calls.clone() }))?;
        let path = work.join(format!("c{i}.odpad"));
        let (doc, _) = pad_file::from_str(&file)?;
        pad_file::write(&path, &doc)?;
        let shown = docs.open(&path)?;
        let sent = calls.lock().map_err(|e| e.to_string())?.clone();
        let Some((sent_input, sent_reply)) = sent.first() else {
            // 엔진 호출 전에 패드가 거절: 단위 별칭이 없는 핀(설계 의도, 설계도 '바깥에 닿는 곳')은 건너뜀, 그 밖은 어긋남.
            let code = shown["results"]["R"]["code"].as_str().unwrap_or("");
            if code == "unknown_unit" {
                skipped.push(skip(format!("패드 단위표가 못 읽는 단위(unknown_unit): {}", shown["results"]["R"]["error"])));
            } else {
                bad.push(json!({"tool": tool, "case": name, "why": "패드가 엔진을 부르지 않음", "result": shown["results"]["R"]}));
            }
            continue;
        };
        let sent_input: Value = serde_json::from_str(sent_input)?;
        let mut diffs = Vec::new();
        if !same_input(input, &sent_input) {
            diffs.push(json!({"요청_사례": input, "요청_패드": sent_input}));
        }
        if sent_reply.as_ref() != Ok(&direct) {
            diffs.push(json!({"응답_직접": direct, "응답_패드": sent_reply}));
        }
        if diffs.is_empty() {
            passed += 1;
        } else {
            bad.push(json!({"tool": tool, "case": name, "diffs": diffs}));
        }
    }
    selector.shutdown();

    let mut by_why = std::collections::BTreeMap::<String, usize>::new();
    for s in &skipped {
        // 이유별 집계 키는 ':' 앞 글머리만(단위 오류의 상세 글은 `_skipped` 목록에 남는다).
        let why = s["why"].as_str().unwrap_or("").split(':').next().unwrap_or("").to_owned();
        *by_why.entry(why).or_default() += 1;
    }
    let summary = json!({"rule": RULE, "total": cases.len(), "passed": passed, "mismatched": bad.len(),
        "skipped_total": skipped.len(), "skipped_by_reason": by_why, "_skipped": skipped, "mismatches": bad});
    fs::write(work.join("summary.json"), serde_json::to_string_pretty(&summary)?)?;
    eprintln!("셀렉터 사례 대조: 총 {} 통과 {} 건너뜀 {} 어긋남 {} (요약 {})", cases.len(), passed, skipped.len(), bad.len(), work.join("summary.json").display());
    assert!(bad.is_empty(), "{}", serde_json::to_string_pretty(&summary["mismatches"])?);
    assert!(passed > 0, "대조된 사례가 하나도 없음");
    Ok(())
}
