//! 실제 셀렉터 엔진 통합 시험. 환경변수가 없으면 건너뛴다(출력에 "건너뜀").
//!   PAD_SELECTOR_ROOT  셀렉터 저장소(또는 worktree) — 시험 사례 webapp/py/cases/*.json 을 읽는다. 단독이면 소스 실행(.venv 파이썬).
//!   PAD_ENGINE_DIR     scripts/bundle_selector.py 산출 폴더 — 있으면 묶인 런타임으로 돌리고 init 을 manifest 와 대조한다.
#![cfg(feature = "py-oracle")] // 파이썬 보조 클라이언트(정답지) 시험 — 기본 빌드(wasm)에는 없다(M8-S8)
mod common;
use common::{TestResult, exited, log_dir, skip};
use pad_sel::{Cancellation, Client, Error, Manifest, Outcome, Selector, Session};
use serde_json::{Value, json};
use std::{
    fs::File,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

/// (도구, 입력) — 셀렉터 시험 사례 전부.
fn cases(root: &Path) -> Result<Vec<(String, Value)>, Box<dyn std::error::Error>> {
    let mut files: Vec<_> =
        std::fs::read_dir(root.join("webapp/py/cases"))?.collect::<Result<_, _>>()?;
    files.sort_by_key(|f| f.file_name());
    let mut out = Vec::new();
    for file in files {
        let doc: Value = serde_json::from_slice(&std::fs::read(file.path())?)?;
        let tool = doc["tool"].as_str().ok_or("cases 파일에 tool 없음")?;
        for case in doc["cases"].as_array().ok_or("cases 배열 없음")? {
            out.push((tool.to_string(), case["input"].clone()));
        }
    }
    Ok(out)
}

/// 가장 가까운 순위 백분위(P0 실측과 같은 방식, spikes/pysel/evidence/summary.json method.percentile).
fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((p / 100.0 * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1]
}

fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    json!({"n": v.len(), "p50": percentile(&v, 50.0), "p95": percentile(&v, 95.0), "max": v[v.len() - 1]})
}

#[test]
fn real_engine_runs_every_selector_case() -> TestResult {
    let Some(root) = env_path("PAD_SELECTOR_ROOT") else {
        skip("PAD_SELECTOR_ROOT 없음 — 실제 엔진 통합 시험");
        return Ok(());
    };
    let engine = env_path("PAD_ENGINE_DIR");
    let (python, script) = match &engine {
        Some(dir) => (
            dir.join("runtime/python.exe"),
            dir.join("runtime/sidecar.py"),
        ),
        None => (
            root.join(".venv/Scripts/python.exe"),
            root.join("webapp/py/sidecar.py"),
        ),
    };
    let stderr = File::create(log_dir().join("real.stderr.log"))?;
    let mut verify_ms = None;
    let start = Instant::now();
    let mut session = match &engine {
        Some(dir) => Session::start(
            &python,
            &script,
            &[],
            {
                // 묶음 파일 전체 대조(Selector 가 첫 계산 전에 하는 일)의 비용을 따로 잰다.
                let manifest = Manifest::load(&dir.join("manifest.json"))?;
                let t = Instant::now();
                manifest.verify_files(dir)?;
                verify_ms = Some(t.elapsed().as_secs_f64() * 1000.0);
                manifest
            },
            stderr,
            Duration::from_secs(60),
            &Cancellation::default(),
        )?,
        None => {
            // 소스 실행에는 manifest 가 없다 — 엔진이 알려 준 목록으로 대조 틀만 통과시키고 calc 를 시험한다.
            let mut probe = Client::spawn(&python, &script, &[], stderr)?;
            let ready = probe.request(
                json!({"type": "init", "request_id": 1}),
                Duration::from_secs(60),
                &Cancellation::default(),
            )?;
            let text = json!({"selector": {"commit": "source"}, "tools": ready["tools"], "catalogs": ready["catalogs"],
                "files": [], "pdf_manifest": {"path": "-", "sha256": "-"}});
            Session::attach(
                probe,
                Manifest::parse(&text.to_string())?,
                Duration::from_secs(60),
                &Cancellation::default(),
            )?
        }
    };
    let init_ms = start.elapsed().as_secs_f64() * 1000.0;
    // 메모리 재기(`Client::memory`)는 윈도에만 있다 — 그 밖의 OS 에서는 0 으로 적는다
    #[cfg(windows)]
    let rss = session.client().memory()?;
    #[cfg(not(windows))]
    let rss: Vec<(u32, u64)> = Vec::new();
    let (mut first, mut all, mut ok, mut failed) = (None, Vec::new(), 0, 0);
    let cancel = Cancellation::default();
    let timeout = Duration::from_secs(30);
    let cases = cases(&root)?;
    for (tool, input) in &cases {
        let t = Instant::now();
        let outcome = session.calc(tool, input.clone(), timeout, &cancel)?;
        let elapsed = t.elapsed().as_secs_f64() * 1000.0;
        let Outcome::Result { json, .. } = outcome else {
            panic!("{tool}: 목록에 없는 도구")
        };
        let result: Value = serde_json::from_str(&json)?;
        let is_ok = result["ok"]
            .as_bool()
            .ok_or_else(|| format!("{tool}: 결과에 ok 불리언 없음"))?;
        assert_ne!(
            result["error"]["code"], "internal",
            "{tool}: 계산 내부 오류 {json}"
        );
        if is_ok {
            ok += 1
        } else {
            failed += 1
        }
        first.get_or_insert(elapsed);
        all.push(elapsed);
    }
    // 따뜻한 왕복: 같은 입력 반복 — 결과 글자는 매번 같아야 한다.
    let (tool, input) = &cases[0];
    let Outcome::Result {
        json: reference, ..
    } = session.calc(tool, input.clone(), timeout, &cancel)?
    else {
        panic!()
    };
    let mut warm = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        let Outcome::Result { json, .. } = session.calc(tool, input.clone(), timeout, &cancel)?
        else {
            panic!()
        };
        warm.push(t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(json, reference);
    }
    #[cfg(windows)]
    let after_calc = session.client().memory()?;
    #[cfg(not(windows))]
    let after_calc: Vec<(u32, u64)> = Vec::new();
    let pid = session.client().pid();
    session.terminate()?;
    assert!(exited(pid));
    println!(
        "{}",
        json!({"mode": if engine.is_some() { "bundled" } else { "source" }, "cases": cases.len(), "ok_true": ok, "ok_false": failed,
            "init_ms": init_ms, "verify_files_ms": verify_ms, "first_calc_ms": first, "all_cases_ms": stats(all), "warm_same_input_ms": stats(warm),
            "rss_MB_after_init": rss.iter().map(|r| r.1 as f64).sum::<f64>() / 1e6,
            "rss_MB_after_calc": after_calc.iter().map(|r| r.1 as f64).sum::<f64>() / 1e6})
    );
    assert!(
        ok >= cases.len() / 2,
        "ok:true 사례가 절반 미만 {ok}/{}",
        cases.len()
    );
    Ok(())
}

#[test]
fn bundled_engine_starts_lazily_restarts_after_timeout_and_stops() -> TestResult {
    let (Some(root), Some(dir)) = (env_path("PAD_SELECTOR_ROOT"), env_path("PAD_ENGINE_DIR"))
    else {
        skip("PAD_SELECTOR_ROOT·PAD_ENGINE_DIR 없음 — 묶인 엔진 지연 시작 시험");
        return Ok(());
    };
    let (tool, input) = cases(&root)?.swap_remove(0);
    let selector = Selector::default();
    selector.configure(&dir, &log_dir());
    assert_eq!(selector.pid(), None); // 설정만으로는 띄우지 않는다
    let cancel = Cancellation::default();
    let call = |timeout: Duration| selector.calc(&tool, input.clone(), timeout, &cancel);
    assert!(matches!(
        call(Duration::from_secs(30))?,
        Outcome::Result { .. }
    ));
    let first = selector.pid().ok_or("첫 계산 뒤 보조가 없음")?;
    // 제한 0 은 요청을 보낸 직후 시간 초과 → 세션이 끝나고 보조도 죽는다(응답이 먼저 오는 경쟁이 없다).
    let late = call(Duration::ZERO);
    assert!(matches!(late, Err(Error::Timeout)), "{late:?}");
    assert_eq!(selector.pid(), None);
    assert!(exited(first));
    // 다음 계산은 새 보조를 띄운다.
    assert!(matches!(
        call(Duration::from_secs(30))?,
        Outcome::Result { .. }
    ));
    let second = selector.pid().ok_or("재시작 뒤 보조가 없음")?;
    assert_ne!(first, second);
    selector.shutdown();
    assert!(exited(second));
    assert_eq!(
        selector.calc("목록에없는도구", json!({}), Duration::from_secs(1), &cancel)?,
        Outcome::Unsupported
    );
    Ok(())
}
