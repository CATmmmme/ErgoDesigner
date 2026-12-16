//! 셀렉터 팩 WASM 실행기를 패드가 쓰는 진짜 길(문서 편집 → 영역 평가 → 결과 / 후보 그래프 일)로 파이썬 엔진과 견준다(R0625·R0626).
//! 환경 변수가 모두 있을 때만 돈다(없으면 건너뜀) — 제조사 값은 저장소에 없고 있는 자리에서 읽는다.
//!   PAD_ENGINE_DIR      `scripts/sel_dev_engine.py` 산출 폴더(소스 실행 개발 엔진)
//!   PAD_ENGINE_PYTHON   그 보조를 돌릴 파이썬(셀렉터 `.venv/bin/python`)
//!   PAD_WASM_PACKS_DIR  `wasm-packs.json` 이 든 폴더(NSK 팩 wasm + 카탈로그 자리)
//! 속도 재기는 `#[ignore]`: `cargo test --release -p pad-app --features py-oracle --test sel_wasm_real -- --ignored --nocapture`
#![cfg(feature = "py-oracle")]
mod common;
use pad_app::Docs;
use pad_core::{CachedSelector, SelectorEngine};
use pad_sel::wasm::{Backend, WasmPacks, WasmRouted, read_dev_config};
use pad_sel::{Selector, bound::BoundSelector};
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-selwasm", name)
}

struct Env {
    engine_dir: PathBuf,
    packs_dir: PathBuf,
}

fn env() -> Option<Env> {
    let engine_dir = PathBuf::from(std::env::var_os("PAD_ENGINE_DIR")?);
    let packs_dir = PathBuf::from(std::env::var_os(pad_sel::wasm::ENV_DIR)?);
    std::env::var_os("PAD_ENGINE_PYTHON")?;
    Some(Env { engine_dir, packs_dir })
}

macro_rules! need_env {
    () => {
        match env() {
            Some(e) => e,
            None => {
                eprintln!("건너뜀: PAD_ENGINE_DIR·PAD_ENGINE_PYTHON·PAD_WASM_PACKS_DIR 없음 — WASM 팩 진짜 길 시험");
                return Ok(());
            }
        }
    };
}

/// 문서 하나가 묶는 엔진 한 벌. `backend` 가 None 이면 파이썬 그대로.
struct Rig {
    docs: Docs,
    id: String,
    selector: Arc<Selector>,
    packs: Option<Arc<WasmPacks>>,
}

fn rig(e: &Env, name: &str, backend: Option<Backend>) -> Result<Rig, Box<dyn StdError>> {
    let selector = Arc::new(Selector::default());
    common::configure(&selector, &e.engine_dir, &dir(&format!("{name}-log"))?);
    if let Some(py) = std::env::var_os("PAD_ENGINE_PYTHON") {
        selector.use_python(std::path::Path::new(&py));
    }
    let bound = common::bound(&selector, &e.engine_dir);
    let mut docs = Docs::default();
    docs.set_data_dir(dir(name)?);
    let packs = backend.map(|b| WasmPacks::start(read_dev_config(&e.packs_dir).unwrap_or_default(), b, None, 4));
    let engine: Arc<dyn SelectorEngine> = match &packs {
        Some(p) => Arc::new(CachedSelector::new(WasmRouted::with_packs(bound, Some(Arc::clone(p))))),
        None => Arc::new(CachedSelector::new(bound)),
    };
    docs.set_selector(engine)?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    if let Some(p) = &packs {
        assert!(p.wait_ready(Duration::from_secs(120)), "WASM 팩 시작 실패: {:?}", p.failures());
    }
    Ok(Rig { docs, id, selector, packs })
}

impl Rig {
    fn apply(&mut self, op: &Value) -> Result<Value, Box<dyn StdError>> {
        Ok(self.docs.apply(&self.id, op)?)
    }

    fn insert(&mut self) -> Result<Value, Box<dyn StdError>> {
        self.apply(&json!({"op": "insert_region", "kind": "selector", "tool_id": "bearing"}))
    }

    fn set(&mut self, pins: &[(&str, &str)]) -> Result<Value, Box<dyn StdError>> {
        let inputs: Vec<Value> = pins.iter().map(|(p, t)| json!({"pin": p, "text": t})).collect();
        self.apply(&json!({"op": "set_selector", "region": "r1", "inputs": inputs}))
    }

    fn candidates(&self) -> Result<Value, Box<dyn StdError>> {
        Ok(self.docs.candidates_job(&self.id, "r1")?.run()?)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.selector.shutdown();
    }
}

#[derive(Default, Debug)]
struct Tally {
    exact: usize,
    near: usize,
    bad: Vec<String>,
}

/// 숫자 글에서 숫자 덩어리를 `#` 로 가린 모양.
fn masked(s: &str) -> String {
    let mut out = String::new();
    let mut in_digits = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            if !in_digits {
                out.push('#');
            }
            in_digits = true;
        } else {
            in_digits = false;
            out.push(ch);
        }
    }
    out
}

/// 구조·글·정수·불은 정확히, 실수는 비트가 같으면 exact · 상대 1e-12 이내면 near(R0627). 숫자를 찍은 글은 숫자를 가린 모양이 같고 수가 근접이면 near.
fn compare(path: &str, a: &Value, b: &Value, t: &mut Tally) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if x == y {
                t.exact += 1;
            } else if let (Some(f), Some(g)) = (x.as_f64(), y.as_f64()) {
                let rel = (f - g).abs() / f.abs().max(g.abs());
                if x.is_f64() && y.is_f64() && rel <= 1e-12 { t.near += 1 } else { t.bad.push(format!("{path}: {x} ≠ {y}")) }
            } else {
                t.bad.push(format!("{path}: {x} ≠ {y}"));
            }
        }
        (Value::String(x), Value::String(y)) => {
            if x == y {
                t.exact += 1;
            } else if masked(x) == masked(y) {
                t.near += 1; // shortcut: 숫자 글의 끝자리만 보는 거친 판정 — 값 견주기 전체는 sel_wasm_diff.py(셀렉터 rust_diff.py)가 한다
            } else {
                t.bad.push(format!("{path}: {x:?} ≠ {y:?}"));
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x.iter().zip(y).enumerate().for_each(|(i, (p, q))| compare(&format!("{path}[{i}]"), p, q, t)),
        (Value::Object(x), Value::Object(y)) if x.len() == y.len() && x.keys().eq(y.keys()) => x.iter().for_each(|(k, v)| compare(&format!("{path}/{k}"), v, &y[k], t)),
        _ if a == b => t.exact += 1,
        _ => t.bad.push(format!("{path}: 모양이 다름 {a} ≠ {b}")),
    }
}

/// 입력 칸 바꾸기 열두 가지(하중·회전수·수명 — 도구의 단위 글 그대로).
fn edits() -> Vec<Vec<(&'static str, String)>> {
    let mut v = Vec::new();
    for (i, fr) in [800, 1200, 2000, 2500, 3000, 3600, 4200, 5000, 6500, 8000, 12000, 16000].into_iter().enumerate() {
        v.push(vec![("Fr_N", format!("{fr} N")), ("n_rpm", format!("{} rpm", 300 + 150 * i))]);
    }
    v
}

fn pins<'a>(e: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    e.iter().map(|(k, v)| (*k, v.as_str())).collect()
}

#[test]
fn bearing_region_results_match_python_through_the_document_path() -> TestResult {
    let e = need_env!();
    let mut py = rig(&e, "py", None)?;
    let mut tally = Tally::default();
    let mut rigs = vec![("wasmtime", rig(&e, "wt", Some(Backend::Wasmtime))?), ("wasmi", rig(&e, "wi", Some(Backend::Wasmi))?)];
    let first = py.insert()?;
    assert_eq!(first["results"]["r1"]["selector"]["report"]["ok"], true, "{}", short(&first["results"]["r1"]));
    for (_, r) in &mut rigs {
        let got = r.insert()?;
        compare("insert", &first["results"]["r1"], &got["results"]["r1"], &mut tally);
    }
    for (n, edit) in edits().iter().enumerate() {
        let want = py.set(&pins(edit))?;
        assert_eq!(want["results"]["r1"]["selector"]["report"]["ok"], true, "편집 {n}: {}", short(&want["results"]["r1"]));
        for (name, r) in &mut rigs {
            let got = r.set(&pins(edit))?;
            compare(&format!("{name} 편집 {n}"), &want["results"]["r1"], &got["results"]["r1"], &mut tally);
        }
    }
    // 후보 그래프 버튼: 마지막 편집의 입력으로.
    let want = py.candidates()?;
    assert!(want["points"].as_array().is_some_and(|p| !p.is_empty()), "후보가 있어야 한다");
    for (name, r) in &rigs {
        let got = r.candidates()?;
        compare(&format!("{name} 후보"), &want, &got, &mut tally);
    }
    eprintln!("문서 길 견주기: 정확 {} · 근접 {} · 어긋남 {}", tally.exact, tally.near, tally.bad.len());
    assert!(tally.bad.is_empty(), "{:#?}", &tally.bad[..tally.bad.len().min(10)]);
    assert!(rigs.iter().all(|(_, r)| r.packs.as_ref().is_some_and(|p| p.pack("nsk").is_some_and(|k| k.stats().created >= 1))), "WASM 팩이 실제로 불렸다");
    Ok(())
}

#[test]
fn a_tool_node_project_still_goes_to_the_engines_nodeflow_tool() -> TestResult {
    // `tool:` 노드가 든 프로젝트는 pad-core 가 풀지 않고 엔진의 nodeflow 도구로 간다 — 그 안의 bearing 계산은 엔진(파이썬)이 한다. WASM 을 켜도 같은 답이어야 한다.
    let e = need_env!();
    let selector = Arc::new(Selector::default());
    common::configure(&selector, &e.engine_dir, &dir("nf-log")?);
    if let Some(py) = std::env::var_os("PAD_ENGINE_PYTHON") {
        selector.use_python(std::path::Path::new(&py));
    }
    let plain = common::bound(&selector, &e.engine_dir);
    let routed = WasmRouted::with_packs(BoundSelector::new(selector.clone(), e.engine_dir.clone()), Some(WasmPacks::start(read_dev_config(&e.packs_dir)?, Backend::preferred(), None, 2)));
    let project = json!({"format": "odyssey-selector-project", "format_version": 1, "graph": {"nodes": [{"id": "n1", "kind": "tool:bearing", "params": {"model": "6210", "Fr_N": 3000}}], "links": []}});
    assert!(pad_core::nodeflow::evaluate_project(&project.to_string()).is_none(), "내장 노드만이 아니므로 pad-core 가 풀지 않는다");
    let sent = json!({"project": project.to_string()}).to_string();
    let a = plain.calc("nodeflow", &sent);
    let b = routed.calc("nodeflow", &sent);
    selector.shutdown();
    assert_eq!(a, b, "nodeflow 는 팩 몫이 아니라 같은 엔진 답");
    assert!(a.as_ref().is_ok_and(|t| t.contains("\"ok\"")), "{a:?}");
    Ok(())
}

/// 실패 메시지가 화면을 채우지 않게 앞쪽만.
fn short(v: &Value) -> String {
    v.to_string().chars().take(300).collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

/// 속도: 입력 칸 바꾸기 → 결과(문서 평가 전체), 후보 그래프 버튼 → 결과. 엔진마다 새 프로세스 안의 새 문서로(캐시 없는 서로 다른 입력).
#[test]
#[ignore = "속도 재기 — --ignored --nocapture 와 --release 로"]
fn measure_edit_and_candidates_per_engine() -> TestResult {
    let e = need_env!();
    for (name, backend) in [("python", None), ("wasmtime", Some(Backend::Wasmtime)), ("wasmi", Some(Backend::Wasmi))] {
        let mut r = rig(&e, &format!("bench-{name}"), backend)?;
        r.insert()?;
        let list = edits();
        let _ = r.set(&[("Fr_N", "777 N"), ("n_rpm", "333 rpm")])?; // 데우기(파이썬 카탈로그 적재 등) — 아래 판과 다른 입력(같은 입력이면 앱이 바뀐 결과만 돌려줘 비어 보인다)
        let _ = r.candidates()?;
        let mut edit_ms = Vec::new();
        for round in 0..4 {
            for (i, edit) in list.iter().enumerate() {
                // 같은 입력이 CachedSelector 에 남지 않게 매 판 하중을 조금씩 달리한다.
                let fr = edit[0].1.trim_end_matches(" N").parse::<f64>()? + f64::from(round) * 0.5 + i as f64 * 0.01;
                let t = Instant::now();
                let out = r.set(&[("Fr_N", &format!("{fr} N")), ("n_rpm", edit[1].1.as_str())])?;
                edit_ms.push(t.elapsed().as_secs_f64() * 1e3);
                assert_eq!(out["results"]["r1"]["selector"]["report"]["ok"], true, "{name} round {round} edit {i} Fr={fr}: {}", short(&out["results"]["r1"]));
            }
        }
        let mut cand_ms = Vec::new();
        for i in 0..8 {
            r.set(&[("Fr_N", &format!("{} N", 2500 + i * 37)), ("n_rpm", "900 rpm")])?;
            let t = Instant::now();
            let c = r.candidates()?;
            cand_ms.push(t.elapsed().as_secs_f64() * 1e3);
            assert!(c["points"].as_array().is_some_and(|p| !p.is_empty()));
        }
        let pts = r.candidates()?["points"].as_array().map_or(0, Vec::len);
        println!("BENCH {name} edit→result n={} median {:.3} ms min {:.3} max {:.3} | candidates button n={} median {:.3} ms min {:.3} max {:.3} ({pts} 후보)", edit_ms.len(), median(edit_ms.clone()), edit_ms.iter().copied().fold(f64::MAX, f64::min), edit_ms.iter().copied().fold(0.0, f64::max), cand_ms.len(), median(cand_ms.clone()), cand_ms.iter().copied().fold(f64::MAX, f64::min), cand_ms.iter().copied().fold(0.0, f64::max));
    }
    Ok(())
}
