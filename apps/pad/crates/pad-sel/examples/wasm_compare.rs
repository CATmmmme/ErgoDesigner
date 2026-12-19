//! 값·속도·시작 견주기 도구(R0625·R0626) — 패드가 쓰는 길(`SelectorEngine::calc`/`candidates`)로 파이썬 엔진과 WASM 팩 실행기를 같은 입력으로 돌린다.
//! 값 견주기의 판정(R0627)은 `scripts/sel_wasm_diff.py` 가 셀렉터의 `rust_diff.py` 로 한다 — 여기서는 두 응답을 줄 단위 JSON 으로 쏟기만 한다.
//!
//!   cargo run --release -p pad-sel --features wasmtime --example wasm_compare -- <모드> [옵션]
//!
//! 모드
//!   diff     같은 입력을 파이썬·WASM 에 차례로 보내 `{i,tool,fn,in,py,wasm,py_us,wasm_us}` 줄을 `--out` 에 쓴다.
//!   speed    한 엔진(`--engine python|wasmi|wasmtime`)으로 사례를 `--reps` 번 돌려 호출 한 번의 시간(밀리초) 통계를 JSON 한 줄로 낸다.
//!   startup  한 엔진의 '프로세스 시작 → 첫 계산 결과'를 잰다(컴파일 포함). 프로세스마다 한 번 — 차가운 시작을 보려면 여러 번 부른다.
//! 옵션
//!   --engine-dir D   `PAD_ENGINE_DIR` 모양의 엔진 폴더(`scripts/sel_dev_engine.py` 산출)
//!   --python P       엔진 보조 파이썬(기본: 환경 변수 PAD_ENGINE_PYTHON)
//!   --wasm-dir D     `wasm-packs.json` 이 든 폴더(기본: 환경 변수 PAD_WASM_PACKS_DIR)
//!   --odpacks D      `.odpack` 들이 든 폴더 — `--store`(새 폴더)에 설치해(전부 '정상'이어야 한다) 그 설치본으로 WASM 쪽을 돌린다(`--wasm-dir` 대신, M8-S6 — 묶음기가 만든 진짜 팩 검증)
//!   --store D        --odpacks 를 설치할 새 폴더
//!   --pub-key F      --odpacks 안에 서명이 든 팩이 있을 때만 쓰는 공개 키 파일(minisign 글, 기본: 환경 변수 PAD_PACKS_TEST_PUB, 없으면 tests/fixtures/packs/test.pub 시험 키)
//!   --cases F        셀렉터 사례 JSONL(`{"tool","fn":"calc|candidates","in":"<JSON 글>"}`), 여러 번 줄 수 있다
//!   --limit N        사례 종류(calc·candidates)마다 앞의 N 줄만
//!   --reps N         speed: 사례 전체를 N 번(기본 1)
//!   --out F          diff: 출력 파일
//!   --pack NAME      startup: 이 이름의 팩 시간을 낸다(기본: nsk, 없으면 bearing). 팩마다 따로 재려면 그 팩 하나만 든 `--wasm-dir` 를 준다 — 여러 팩이 한꺼번에 번역되면 서로 시간을 갉는다.
use pad_core::SelectorEngine;
use pad_sel::bound::BoundSelector;
use pad_sel::wasm::{Backend, WasmPacks, WasmRouted, read_dev_config};
use pad_sel::pack::{Consent, PackState, PackStore};
use pad_sel::{Manifest, Selector};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
struct Args {
    mode: String,
    engine: String,
    engine_dir: Option<PathBuf>,
    python: Option<PathBuf>,
    wasm_dir: Option<PathBuf>,
    cases: Vec<PathBuf>,
    limit: Option<usize>,
    reps: usize,
    out: Option<PathBuf>,
    pack: Option<String>,
    odpacks: Option<PathBuf>,
    store: Option<PathBuf>,
    pub_key: Option<PathBuf>,
}

fn parse() -> Result<Args, String> {
    let mut it = std::env::args().skip(1);
    let mut a = Args { mode: it.next().ok_or("모드(diff|speed|startup)가 필요합니다")?, reps: 1, ..Args::default() };
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} 값이 없습니다"));
        match flag.as_str() {
            "--engine" => a.engine = value()?,
            "--engine-dir" => a.engine_dir = Some(value()?.into()),
            "--python" => a.python = Some(value()?.into()),
            "--wasm-dir" => a.wasm_dir = Some(value()?.into()),
            "--cases" => a.cases.push(value()?.into()),
            "--limit" => a.limit = Some(value()?.parse().map_err(|e| format!("--limit: {e}"))?),
            "--reps" => a.reps = value()?.parse().map_err(|e| format!("--reps: {e}"))?,
            "--out" => a.out = Some(value()?.into()),
            "--pack" => a.pack = Some(value()?),
            "--odpacks" => a.odpacks = Some(value()?.into()),
            "--store" => a.store = Some(value()?.into()),
            "--pub-key" => a.pub_key = Some(value()?.into()),
            other => return Err(format!("모르는 옵션: {other}")),
        }
    }
    Ok(a)
}

struct Case {
    tool: String,
    candidates: bool,
    input: String,
}

fn load_cases(files: &[PathBuf], limit: Option<usize>) -> Result<Vec<Case>, String> {
    let mut per: BTreeMap<bool, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for f in files {
        let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let v: Value = serde_json::from_str(line).map_err(|e| format!("{}: {e}", f.display()))?;
            let candidates = v["fn"] == "candidates";
            let n = per.entry(candidates).or_default();
            if limit.is_some_and(|l| *n >= l) {
                continue;
            }
            *n += 1;
            out.push(Case { tool: v["tool"].as_str().unwrap_or_default().to_owned(), candidates, input: v["in"].as_str().unwrap_or("null").to_owned() });
        }
    }
    Ok(out)
}

fn selector(a: &Args) -> Result<(Arc<Selector>, PathBuf), String> {
    let dir = a.engine_dir.clone().or_else(|| std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from)).ok_or("--engine-dir(또는 PAD_ENGINE_DIR)가 필요합니다")?;
    let sel = Arc::new(Selector::default());
    sel.configure(&dir, &std::env::temp_dir().join("pad-sel-wasm-compare"));
    if let Some(py) = a.python.clone().or_else(|| std::env::var_os("PAD_ENGINE_PYTHON").map(PathBuf::from)) {
        sel.use_python(&py);
    }
    Ok((sel, dir))
}

/// `--odpacks` 의 팩을 새 설치 폴더에 설치해 전부 '정상'인지 보고, 그 설치본에서 실행 명세를 만든다(앱이 설치된 팩을 읽는 길과 같다).
fn packs_from_odpacks(src: &Path, a: &Args, backend: Backend, pool: usize) -> Result<Arc<WasmPacks>, String> {
    let store_dir = a.store.clone().ok_or("--odpacks 에는 --store(새 폴더)가 필요합니다")?;
    if store_dir.exists() {
        return Err(format!("--store 폴더가 이미 있습니다: {}", store_dir.display()));
    }
    let key_file = a.pub_key.clone().or_else(|| std::env::var_os("PAD_PACKS_TEST_PUB").map(PathBuf::from)).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs/test.pub"));
    let key_text = std::fs::read_to_string(&key_file).map_err(|e| format!("{}: {e}", key_file.display()))?;
    let key = key_text.lines().nth(1).ok_or("공개 키 파일 모양이 minisign 이 아닙니다")?.trim().to_owned();
    let store = PackStore::with_keys(&store_dir, &[key.as_str()]);
    let mut files: Vec<PathBuf> = std::fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))?.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "odpack")).collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("{} 에 .odpack 이 없습니다", src.display()));
    }
    for f in &files {
        match store.install(f, &Manifest::wasm_host(), Consent::default()) {
            Ok(Ok(i)) => eprintln!("설치: {} {}", f.display(), i.name),
            other => return Err(format!("{} 설치 실패: {other:?}", f.display())),
        }
    }
    for p in store.scan(&Manifest::wasm_host()) {
        eprintln!("팩 {}: {:?}", p.name, p.state);
        if !matches!(p.state, PackState::Ok) {
            return Err(format!("팩 {} 이 '정상'이 아닙니다: {:?}", p.name, p.state));
        }
    }
    Ok(WasmPacks::from_store(&store, backend, None, pool))
}

fn packs(a: &Args, backend: Backend) -> Result<Arc<WasmPacks>, String> {
    // 앱과 같은 풀 크기(코어 수와 4 중 작은 쪽).
    if let Some(src) = &a.odpacks {
        return packs_from_odpacks(src, a, backend, std::thread::available_parallelism().map_or(2, usize::from).clamp(1, 4));
    }
    let dir = a.wasm_dir.clone().or_else(|| std::env::var_os(pad_sel::wasm::ENV_DIR).map(PathBuf::from)).ok_or("--wasm-dir(또는 PAD_WASM_PACKS_DIR)가 필요합니다")?;
    // 앱과 같은 풀 크기(코어 수와 4 중 작은 쪽).
    let pool = std::thread::available_parallelism().map_or(2, usize::from).clamp(1, 4);
    Ok(WasmPacks::start(read_dev_config(&dir)?, backend, None, pool))
}

fn run(engine: &dyn SelectorEngine, c: &Case) -> Result<String, String> {
    if c.candidates { engine.candidates(&c.tool, &c.input) } else { engine.calc(&c.tool, &c.input) }
}

fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

fn diff(a: &Args) -> Result<(), String> {
    let (sel, dir) = selector(a)?;
    let py = BoundSelector::new(sel.clone(), dir.clone());
    let backend = if a.engine.is_empty() { Backend::preferred() } else { Backend::parse(&a.engine)? };
    let wasm = WasmRouted::with_packs(BoundSelector::new(sel.clone(), dir), Some(packs(a, backend)?));
    let cases = load_cases(&a.cases, a.limit)?;
    let mut out = std::io::BufWriter::new(std::fs::File::create(a.out.as_ref().ok_or("--out 이 필요합니다")?).map_err(|e| e.to_string())?);
    if let Some(p) = wasm.packs()
        && !p.wait_ready(Duration::from_secs(300))
    {
        return Err(format!("WASM 팩 시작 실패: {:?}", p.failures()));
    }
    for (i, c) in cases.iter().enumerate() {
        let t = Instant::now();
        let p = run(&py, c);
        let py_us = micros(t.elapsed());
        let t = Instant::now();
        let w = run(&wasm, c);
        let wasm_us = micros(t.elapsed());
        let side = |r: Result<String, String>| match r {
            Ok(text) => json!({ "ok": text }),
            Err(e) => json!({ "err": e }),
        };
        let line = json!({ "i": i, "tool": c.tool, "fn": if c.candidates { "candidates" } else { "calc" }, "in": c.input, "py": side(p), "wasm": side(w), "py_us": py_us, "wasm_us": wasm_us });
        writeln!(out, "{line}").map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    sel.shutdown();
    eprintln!("diff: {} 건 → {}", cases.len(), a.out.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
    Ok(())
}

/// 엔진 하나: `python` 이면 `BoundSelector` 그대로, `wasmi`·`wasmtime` 이면 그 실행기의 길잡이. 둘째 값은 끝낼 때 닫을 보조.
type Built = (Box<dyn SelectorEngine>, Arc<Selector>, Option<Arc<WasmPacks>>);

fn engine(a: &Args) -> Result<Built, String> {
    let (sel, dir) = selector(a)?;
    let bound = BoundSelector::new(sel.clone(), dir);
    if a.engine == "python" {
        return Ok((Box::new(bound), sel, None));
    }
    let packs = packs(a, Backend::parse(&a.engine)?)?;
    Ok((Box::new(WasmRouted::with_packs(bound, Some(packs.clone()))), sel, Some(packs)))
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = (p * (sorted.len() - 1) as f64).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

fn speed(a: &Args) -> Result<(), String> {
    let t0 = Instant::now();
    let (eng, sel, packs) = engine(a)?;
    let cases = load_cases(&a.cases, a.limit)?;
    // 시작(보조 띄우기·컴파일)은 재지 않는다 — 처음 한 건으로 데워 두고 그 값은 버린다(startup 모드가 따로 잰다).
    if let Some(c) = cases.first() {
        let _ = run(eng.as_ref(), c);
    }
    if let Some(p) = &packs
        && !p.wait_ready(Duration::from_secs(300))
    {
        return Err(format!("WASM 팩 시작 실패: {:?}", p.failures()));
    }
    let warm = t0.elapsed();
    let mut by: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut ok = BTreeMap::<&str, usize>::new();
    for _ in 0..a.reps.max(1) {
        for c in &cases {
            let t = Instant::now();
            let r = run(eng.as_ref(), c);
            let ms = t.elapsed().as_secs_f64() * 1e3;
            let kind = if c.candidates { "candidates" } else { "calc" };
            by.entry(kind).or_default().push(ms);
            if r.is_ok() {
                *ok.entry(kind).or_default() += 1;
            }
        }
    }
    sel.shutdown();
    let mut stats = serde_json::Map::new();
    for (kind, mut v) in by {
        v.sort_by(f64::total_cmp);
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        stats.insert(kind.to_owned(), json!({ "calls": v.len(), "ok_replies": ok.get(kind).copied().unwrap_or(0), "min_ms": v[0], "median_ms": percentile(&v, 0.5), "mean_ms": mean, "p95_ms": percentile(&v, 0.95), "max_ms": v[v.len() - 1] }));
    }
    println!("{}", json!({ "engine": a.engine, "cases": cases.len(), "reps": a.reps, "warmup_s": warm.as_secs_f64(), "stats": stats }));
    Ok(())
}

fn startup(a: &Args) -> Result<(), String> {
    let c = load_cases(&a.cases, Some(1))?.into_iter().find(|c| !c.candidates).ok_or("calc 사례가 필요합니다")?;
    let t0 = Instant::now();
    let (eng, sel, packs) = engine(a)?;
    let built = t0.elapsed();
    let first = run(eng.as_ref(), &c); // 컴파일이 끝나기 전이면 여기서 기다린다 — 앱에서 사용자가 첫 계산을 누르는 때와 같다.
    let to_first = t0.elapsed();
    let t1 = Instant::now();
    let second = run(eng.as_ref(), &c);
    let second_ms = t1.elapsed().as_secs_f64() * 1e3;
    let timings = packs.as_ref().and_then(|p| a.pack.as_deref().map_or_else(|| p.pack("nsk").or_else(|| p.pack("bearing")), |name| p.pack(name))).map(|p| p.timings());
    sel.shutdown();
    println!(
        "{}",
        json!({
            "engine": a.engine, "build_ms": built.as_secs_f64() * 1e3, "to_first_result_ms": to_first.as_secs_f64() * 1e3, "second_call_ms": second_ms,
            "first_ok": first.is_ok(), "second_ok": second.is_ok(),
            "pack_read_ms": timings.map(|t| t.read.as_secs_f64() * 1e3), "pack_compile_ms": timings.map(|t| t.compile.as_secs_f64() * 1e3), "pack_first_instance_ms": timings.map(|t| t.first_instance.as_secs_f64() * 1e3),
        })
    );
    Ok(())
}

fn main() {
    let result = parse().and_then(|a| match a.mode.as_str() {
        "diff" => diff(&a),
        "speed" => speed(&a),
        "startup" => startup(&a),
        other => Err(format!("모르는 모드: {other}")),
    });
    if let Err(why) = result {
        eprintln!("wasm_compare: {why}");
        std::process::exit(2);
    }
}
