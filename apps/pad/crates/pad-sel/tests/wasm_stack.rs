//! 호출 스레드 스택 규칙(M8-R1 A2): wasm 값 스택(`max_stack_kib`)이 다 차는 재귀를 돌려도 프로세스가 죽지 않는 호출 스레드의 최소 크기를 잰다.
//! 아래 `probe_*` 는 환경 변수로 받은 크기의 스레드에서 끝없는 재귀를 돌리는 한 번짜리 측정이다(`--ignored`, 스택이 모자라면 프로세스가 죽는다 — 셸 반복문이 종료 코드를 본다).
#![cfg(feature = "wasmtime")]
use pad_sel::wasm::{Backend, Limits, WasmPack};
use std::collections::BTreeSet;

const MINI: &[u8] = include_bytes!("fixtures/wasm/minipack.wasm");

fn pack(max_stack_kib: usize) -> WasmPack {
    let tools: BTreeSet<String> = ["echo", "cats", "loop", "grow", "trap", "deep", "nothing"].iter().map(|t| (*t).to_owned()).collect();
    let files = vec!["CAT_A".to_owned(), "CAT_B".to_owned()];
    let cats = vec![("CAT_A".to_owned(), b"{}".to_vec()), ("CAT_B".to_owned(), b"{}".to_vec())];
    let limits = Limits { max_stack_bytes: max_stack_kib << 10, ..Backend::Wasmtime.limits() };
    WasmPack::from_bytes("mini", &tools, &files, MINI, cats, Backend::Wasmtime, limits, 1).unwrap_or_else(|e| panic!("{e}"))
}

fn env_kib(name: &str) -> Option<usize> {
    std::env::var(name).ok()?.parse().ok()
}

/// 환경 변수 `PAD_PROBE_MAX_KIB`(값 스택)·`PAD_PROBE_THREAD_KIB`(호출 스레드 스택). 인스턴스 만들기(카탈로그 올리기)까지 그 스레드에서 돈다.
#[test]
#[ignore = "측정용: 환경 변수가 있을 때만 의미가 있고, 스택이 모자라면 프로세스가 죽는다"]
fn probe_deep_recursion_on_a_thread_of_given_size() {
    let (Some(max), Some(thread)) = (env_kib("PAD_PROBE_MAX_KIB"), env_kib("PAD_PROBE_THREAD_KIB")) else { return };
    let pack = pack(max);
    let handle = std::thread::Builder::new().stack_size(thread << 10).spawn(move || pack.run("deep", "{}")).map(|h| h.join());
    let out = handle.unwrap_or_else(|e| panic!("{e}")).unwrap_or_else(|_| panic!("스레드 패닉"));
    assert!(out.contains("pack_trap"), "{out}");
    println!("PROBE-OK max={max} thread={thread}");
}

/// 같은 측정, 인스턴스를 새로 만드는 길: 트랩으로 첫 인스턴스를 버린 뒤 호출이 작은 스레드에서 새 인스턴스(번역된 모듈 찍기 + 카탈로그 올리기)를 만든다.
#[test]
#[ignore = "측정용: 환경 변수가 있을 때만 의미가 있고, 스택이 모자라면 프로세스가 죽는다"]
fn probe_instantiating_on_a_thread_of_given_size() {
    let Some(thread) = env_kib("PAD_PROBE_THREAD_KIB") else { return };
    let pack = pack(256);
    let handle = std::thread::Builder::new()
        .stack_size(thread << 10)
        .spawn(move || {
            let trapped = pack.run("trap", "{}");
            let again = pack.run("cats", "{}");
            (trapped.contains("pack_trap"), again, pack.stats().created)
        })
        .map(|h| h.join());
    let (trapped, again, created) = handle.unwrap_or_else(|e| panic!("{e}")).unwrap_or_else(|_| panic!("스레드 패닉"));
    assert!(trapped && again == r#"{"n":2}"# && created == 2, "{trapped} {again} {created}");
    println!("PROBE-OK thread={thread}");
}

fn code_of(text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text).ok().and_then(|v| v["error"]["code"].as_str().map(str::to_owned)).unwrap_or_default()
}

/// 부른 스레드가 값 스택(256 KiB)보다 작아도(64 KiB) 호출은 자기 스레드에서 돈다 — 예전에는 `call_stack_kib` 가 없으면 부른 스레드에서 그대로 돌아 가드 페이지에서 프로세스가 끝났다(abort).
#[test]
fn a_call_from_a_tiny_thread_runs_on_a_thread_with_enough_stack() {
    let pack = pack(256);
    let out = std::thread::Builder::new().stack_size(64 << 10).spawn(move || (pack.run("deep", "{}"), pack.run("cats", "{}"))).map(|h| h.join());
    assert!(matches!(&out, Ok(Ok((deep, cats))) if code_of(deep) == "pack_trap" && cats == r#"{"n":2}"#), "{out:?}");
}

/// 값 스택을 1 MiB 로 올린 팩도 같다: 호출 스레드는 값 스택 + 호스트 여유 이상이다(가장 작은 호출 스레드 1 MiB + 64 KiB 에서 끝없는 재귀가 트랩으로 끝난다).
#[test]
fn the_smallest_allowed_call_stack_survives_a_value_stack_that_fills_up() {
    let max = 1024;
    let tools: BTreeSet<String> = ["echo", "cats", "loop", "grow", "trap", "deep", "nothing"].iter().map(|t| (*t).to_owned()).collect();
    let files = vec!["CAT_A".to_owned(), "CAT_B".to_owned()];
    let cats = vec![("CAT_A".to_owned(), b"{}".to_vec()), ("CAT_B".to_owned(), b"{}".to_vec())];
    let limits = Limits { max_stack_bytes: max << 10, ..Backend::Wasmtime.limits() };
    let min = ((max as u64 + pad_sel::wasm_decl::HOST_STACK_MARGIN_KIB) << 10) as usize;
    let pack = WasmPack::from_bytes("mini", &tools, &files, MINI, cats, Backend::Wasmtime, limits, 1).map(|p| p.with_call_stack(min)).unwrap_or_else(|e| panic!("{e}"));
    for _ in 0..2 {
        assert_eq!(code_of(&pack.run("deep", "{}")), "pack_trap", "트랩 뒤 다시 찍은 인스턴스(스레드 위에서 만든다)도 같다");
    }
}
