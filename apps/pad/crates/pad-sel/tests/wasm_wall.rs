//! 호출 하나의 벽시계 상한·대량 메모리 명령의 연료 계량(M8-R1 A3). 제조사 값 없는 가짜 팩 `minipack.wasm`(`loop`: 끝없이 돈다)·`bulk.wasm`(memory.fill·memory.copy 를 끝없이)으로 본다.
#![cfg(feature = "wasm")]
use pad_sel::wasm::{Backend, Limits, WasmPack};
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

const MINI: &[u8] = include_bytes!("fixtures/wasm/minipack.wasm");
#[cfg(feature = "wasmtime")]
const BULK: &[u8] = include_bytes!("fixtures/wasm/bulk.wasm");

fn backends() -> Vec<Backend> {
    #[cfg(feature = "wasmtime")]
    return vec![Backend::Wasmi, Backend::Wasmtime];
    #[cfg(not(feature = "wasmtime"))]
    vec![Backend::Wasmi]
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|t| (*t).to_owned()).collect()
}

fn mini(b: Backend, limits: Limits, instances: usize) -> WasmPack {
    let cats = vec![("CAT_A".to_owned(), b"{}".to_vec()), ("CAT_B".to_owned(), b"{}".to_vec())];
    let tools = set(&["echo", "cats", "loop", "grow", "trap", "deep", "nothing"]);
    WasmPack::from_bytes("mini", &tools, &["CAT_A".to_owned(), "CAT_B".to_owned()], MINI, cats, b, limits, instances).unwrap_or_else(|e| panic!("{b:?}: {e}"))
}

#[cfg(feature = "wasmtime")]
fn bulk(b: Backend, limits: Limits) -> WasmPack {
    WasmPack::from_bytes("bulk", &set(&["echo", "fill", "copy"]), &[], BULK, vec![], b, limits, 1).unwrap_or_else(|e| panic!("{b:?}: {e}"))
}

fn code_of(text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| v["error"]["code"].as_str().map(str::to_owned)).unwrap_or_default()
}

/// 연료는 넉넉한데 끝없이 도는 호출은 벽시계 상한에서 '시간 초과'로 끝나고, 그 인스턴스는 버려진다. 팩은 다음 호출로 이어 간다.
#[test]
fn a_call_that_outlasts_the_wall_limit_ends_as_a_timeout_and_the_instance_is_dropped() {
    for b in backends() {
        let limits = Limits { max_fuel: 1 << 60, fuel_slice: 1_000_000, max_wall: Duration::from_millis(300), ..b.limits() };
        let pack = mini(b, limits, 1);
        let start = Instant::now();
        let out = pack.run("loop", "{}");
        let took = start.elapsed();
        assert_eq!(code_of(&out), "pack_timeout", "{b:?}: {out}");
        assert!(took >= Duration::from_millis(250) && took < Duration::from_secs(5), "{b:?}: 상한(300 ms) 근처에서 끝나야 한다: {took:?}");
        assert_eq!(pack.stats().live, 0, "{b:?}: 시간 초과난 인스턴스는 버린다");
        assert_eq!(pack.run("cats", "{}"), r#"{"n":2}"#, "{b:?}: 다음 호출이 새 인스턴스에 카탈로그를 다시 올려 이어 간다");
        assert_eq!(pack.run("echo", "{}"), "{}", "{b:?}");
    }
}

/// 정상 호출은 시간 상한에 걸리지 않는다(상한 안에서 끝나는 호출의 결과가 그대로 온다).
#[test]
fn a_call_that_finishes_in_time_is_not_touched_by_the_wall_limit() {
    for b in backends() {
        let pack = mini(b, Limits { max_wall: Duration::from_secs(30), ..b.limits() }, 1);
        for _ in 0..20 {
            assert_eq!(pack.run("echo", r#"{"a":1}"#), r#"{"a":1}"#, "{b:?}");
        }
    }
}

/// 한 인스턴스를 다른 호출이 쥐고 있어도 기다림에는 끝이 있다(풀 대기). 첫 호출이 상한까지 도는 사이 들어온 두 번째 호출은 자기 상한 안에서 인스턴스를 얻거나 시간 초과로 돌아온다.
#[test]
fn waiting_for_a_busy_instance_is_bounded_too() {
    for b in backends() {
        let limits = Limits { max_fuel: 1 << 60, fuel_slice: 1_000_000, max_wall: Duration::from_millis(400), ..b.limits() };
        let pack = std::sync::Arc::new(mini(b, limits, 1));
        let first = {
            let pack = pack.clone();
            std::thread::spawn(move || pack.run("loop", "{}"))
        };
        std::thread::sleep(Duration::from_millis(100));
        let start = Instant::now();
        let second = pack.run("echo", "{}");
        assert!(start.elapsed() < Duration::from_secs(5), "{b:?}: 풀 대기가 끝없이 가면 안 된다");
        assert!(second == "{}" || code_of(&second) == "pack_timeout", "{b:?}: {second}");
        assert_eq!(code_of(&first.join().unwrap_or_default()), "pack_timeout", "{b:?}");
    }
}

/// memory.fill·memory.copy 는 바이트 수에 비례해 연료를 쓴다(wasmtime 51 기본 `OperatorCost::variable` 이 바이트당 1) — 한 번(48 MiB)만으로도 작은 연료 상한을 넘는다.
/// 명령 하나를 1 로만 세면 이 시험이 통과하지 못한다. 제품 실행기(wasmtime)만 본다 — wasmi 는 계량 방식이 달라 같은 값으로 못 견준다.
#[test]
fn bulk_memory_instructions_are_charged_per_byte() {
    #[cfg(feature = "wasmtime")]
    {
        let b = Backend::Wasmtime;
        for tool in ["fill", "copy"] {
            let pack = bulk(b, Limits { max_fuel: 1_000_000, ..b.limits() });
            let out = pack.run(tool, "{}");
            assert_eq!(code_of(&out), "pack_fuel_limit", "{tool}: {out}");
        }
    }
}

/// 기본 한도(연료 상한 1×10^10)에서도 끝없는 memory.fill·memory.copy 는 연료 상한으로 몇 초 안에 끝난다(벽시계 상한 30 초에 닿기 전). 쓴 시간을 같이 찍는다.
#[test]
fn endless_bulk_memory_work_ends_at_the_fuel_limit_within_seconds_on_wasmtime() {
    #[cfg(feature = "wasmtime")]
    {
        let b = Backend::Wasmtime;
        for tool in ["fill", "copy"] {
            let pack = bulk(b, b.limits());
            let start = Instant::now();
            let out = pack.run(tool, "{}");
            let took = start.elapsed();
            eprintln!("{tool}: {took:?} → {}", code_of(&out));
            assert_eq!(code_of(&out), "pack_fuel_limit", "{tool}: {out}");
            assert!(took < Duration::from_secs(20), "{tool}: {took:?}");
        }
    }
}

/// 요청 이름별 연료 한도(`wasm.tool_limits`): 그 요청만 팩 한도 대신 자기 값을 쓰고, 다른 요청은 팩 한도 그대로다.
/// `loop` 는 끝없이 도는 요청이라 한도에서 끝난다 — 낮춘 값이면 연료 오류로 곧 끝나고, 올린 값이면 벽시계 상한까지 간다.
#[test]
fn a_tool_budget_replaces_the_pack_limit_for_that_request_only() {
    for b in backends() {
        let slice = 1_000_000;
        // 팩 한도는 넉넉(벽시계 300 ms 에서 끝남), `loop` 만 500 만 연료로 낮춘다.
        let wide = Limits { max_fuel: 1 << 60, fuel_slice: slice, max_wall: Duration::from_millis(300), ..b.limits() };
        let tight = mini(b, wide, 1).with_tool_fuel([("loop".to_owned(), 5_000_000)].into());
        let start = Instant::now();
        assert_eq!(code_of(&tight.run("loop", "{}")), "pack_fuel_limit", "{b:?}: 낮춘 한도에서 연료 오류로 끝나야 한다");
        assert!(start.elapsed() < Duration::from_millis(250), "{b:?}: 벽시계까지 가지 않고 곧 끝난다: {:?}", start.elapsed());
        assert_eq!(tight.run("echo", "{}"), "{}", "{b:?}: 다른 요청은 영향 없음");
        // 팩 한도는 아주 작고(100 만), `loop` 만 크게 올린다 — 올린 요청은 연료 오류가 아니라 벽시계 상한에서 끝난다.
        let small = Limits { max_fuel: 1_000_000, fuel_slice: slice, max_wall: Duration::from_millis(300), ..b.limits() };
        let raised = mini(b, small, 1).with_tool_fuel([("loop".to_owned(), 1 << 60)].into());
        assert_eq!(code_of(&raised.run("loop", "{}")), "pack_timeout", "{b:?}: 올린 한도라 연료로는 안 끝난다");
        let plain = mini(b, small, 1);
        assert_eq!(code_of(&plain.run("loop", "{}")), "pack_fuel_limit", "{b:?}: 덧칸이 없으면 팩 한도");
        // 올린 요청 뒤의 일반 요청이 올린 한도를 물려받지 않는다(같은 인스턴스를 되쓰는 풀에서도).
        assert_eq!(raised.run("echo", "{}"), "{}", "{b:?}");
        assert_eq!(code_of(&raised.run("loop", "{}")), "pack_timeout", "{b:?}");
    }
}
