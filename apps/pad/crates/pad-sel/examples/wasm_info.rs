//! 팩 wasm 이 스스로 밝히는 소개(`pack_info()`)를 읽어 JSON 으로 찍는다(M8-S2·S6) — 도구 이름·자료 글로브를 손으로 옮겨 적지 않으려고 쓴다
//! (`pack.json` 의 `wasm` 절과 개발 설정 `wasm-packs.json` 은 이 값에서 만든다; 묶음기 `scripts/bundle_selector.py` 가 부른다). 자료는 올리지 않고 대조하지 않는다 — 카탈로그를 올려야 시작하는 팩(NSK)도 소개는 읽힌다.
//!
//!   cargo run -q --release -p pad-sel --example wasm_info -- <pack.wasm>...
use pad_sel::wasm::{Backend, WasmPack};
use serde_json::{Value, json};

fn main() {
    let mut out = Vec::new();
    for path in std::env::args().skip(1) {
        let wasm = std::fs::read(&path).unwrap_or_default();
        match WasmPack::read_info(&wasm, Backend::preferred()) {
            Ok(text) => out.push(json!({"file": path, "info": serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)})),
            Err(e) => out.push(json!({"file": path, "error": e})),
        }
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
}
