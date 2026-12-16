//! 컴파일 캐시 이득 재기(R0625·R0626 ③) — **측정 전용**. 제품 코드는 캐시를 쓰지 않는다(`unsafe` 없음).
//! wasmtime 의 `Module::deserialize` 는 `unsafe` 다: 넘긴 바이트가 같은 wasmtime 판·같은 설정이 직접 serialize 한 믿을 수 있는 글이어야 한다
//! (고쳐 쓰인 파일이면 임의 기계어가 실행된다). 그래서 이 예제만 `unsafe` 를 쓰고, 권유(자리·묶는 값·위험)는 설계도에 적는다.
//!
//!   cargo run --release -p pad-sel --features wasmtime --example wasm_cache -- <pack.wasm> [반복 수]
use pad_sel::wasm::Limits;
use std::time::Instant;
use wasmtime::{Config, Engine, Module};

fn config(l: &Limits) -> Config {
    // wasmtime_rt::config 와 같은 설정(설정이 다르면 serialize 한 모듈은 deserialize 에서 거절된다).
    let mut c = Config::new();
    c.consume_fuel(true).max_wasm_stack(l.max_stack_bytes);
    c.wasm_backtrace_max_frames(None);
    c
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1e3
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else { return eprintln!("사용: wasm_cache <pack.wasm> [반복 수]") };
    let reps: usize = args.next().and_then(|n| n.parse().ok()).unwrap_or(5);
    let wasm = std::fs::read(&path).unwrap_or_default();
    let limits = Limits::WASMTIME;
    let (mut compile, mut build_engine, mut deser, mut deser_file) = (vec![], vec![], vec![], vec![]);
    let mut bytes = Vec::new();
    let cache = std::env::temp_dir().join("pad-sel-wasm-cache-probe.cwasm");
    for _ in 0..reps {
        let t = Instant::now();
        let Ok(engine) = Engine::new(&config(&limits)) else { return eprintln!("Engine 실패") };
        build_engine.push(ms(t));
        let t = Instant::now();
        let Ok(module) = Module::new(&engine, &wasm) else { return eprintln!("컴파일 실패") };
        compile.push(ms(t));
        bytes = module.serialize().unwrap_or_default();
        let _ = std::fs::write(&cache, &bytes);
        let engine2 = Engine::new(&config(&limits)).unwrap_or_default();
        let t = Instant::now();
        // SAFETY: 방금 같은 프로세스에서 같은 설정·같은 판으로 serialize 한 바이트다(측정 전용).
        let ok = unsafe { Module::deserialize(&engine2, &bytes) }.is_ok();
        deser.push(ms(t));
        let t = Instant::now();
        // SAFETY: 위와 같다 — 방금 이 프로그램이 쓴 파일.
        let ok_file = unsafe { Module::deserialize_file(&engine2, &cache) }.is_ok();
        deser_file.push(ms(t));
        assert!(ok && ok_file, "deserialize 실패");
    }
    let med = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    println!(
        "{}",
        serde_json::json!({
            "wasm_bytes": wasm.len(), "serialized_bytes": bytes.len(), "reps": reps,
            "engine_new_ms": med(&mut build_engine), "compile_ms": med(&mut compile), "deserialize_ms": med(&mut deser), "deserialize_file_ms": med(&mut deser_file),
        })
    );
    let _ = std::fs::remove_file(cache);
}
