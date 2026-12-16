//! 진짜 NSK 베어링 팩(`pack_nsk.wasm`)으로 보는 시험 — 환경 변수가 둘 다 있을 때만 돈다(없으면 건너뜀).
//! - `PAD_NSK_WASM`: 셀렉터 `rust/` 에서 `cargo build -p pack-nsk --target wasm32-unknown-unknown --release` 로 만든 파일
//! - `PAD_SELECTOR_ROOT`: 셀렉터 저장소(카탈로그를 `mdesign/catalog/NSK` 에서 있는 자리에서 읽는다 — 제조사 값을 이 저장소에 두지 않는다)
#![cfg(feature = "wasm")]
use pad_core::{SelectorEngine, ToolInfo};
use pad_sel::wasm::{Backend, Fail, Limits, WasmPack, WasmRouted, WasmPacks, PackSpec};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const FILES: [&str; 4] = ["BEARING_selection", "DGBB_models", "TRB_models", "SRB_models"];
/// 후보가 많은 넓은 범위(가장 무거운 쪽 — 연료가 카탈로그 적재 호출 하나보다 훨씬 많다).
const WIDE: &str = r#"{"d_min_mm":0.005,"d_max_mm":50,"D_max_mm":100}"#;

struct Nsk {
    wasm: PathBuf,
    catalog_dir: PathBuf,
}

fn nsk() -> Option<Nsk> {
    let wasm = PathBuf::from(std::env::var_os("PAD_NSK_WASM")?);
    let root = PathBuf::from(std::env::var_os("PAD_SELECTOR_ROOT")?);
    let catalog_dir = root.join("mdesign/catalog/NSK");
    (wasm.is_file() && catalog_dir.is_dir()).then_some(Nsk { wasm, catalog_dir })
}

fn backends() -> Vec<Backend> {
    #[cfg(feature = "wasmtime")]
    return vec![Backend::Wasmi, Backend::Wasmtime];
    #[cfg(not(feature = "wasmtime"))]
    vec![Backend::Wasmi]
}

fn tools() -> BTreeSet<String> {
    ["bearing", "bearing:candidates"].iter().map(|t| (*t).to_owned()).collect()
}

fn load(n: &Nsk, b: Backend, limits: Limits, instances: usize) -> Result<WasmPack, String> {
    let spec = PackSpec::new("nsk", n.wasm.clone(), n.catalog_dir.clone(), FILES.iter().map(|f| (*f).to_owned()).collect(), tools());
    WasmPack::load(&spec, b, limits, instances)
}

macro_rules! need_nsk {
    () => {
        match nsk() {
            Some(n) => n,
            None => {
                eprintln!("건너뜀: PAD_NSK_WASM·PAD_SELECTOR_ROOT 없음 — 진짜 NSK 팩 시험");
                return;
            }
        }
    };
}

#[test]
fn nsk_answers_calc_and_candidates_on_every_backend() {
    let n = need_nsk!();
    for b in backends() {
        let pack = load(&n, b, b.limits(), 2).unwrap_or_else(|e| panic!("{b:?}: {e}"));
        let calc: Value = serde_json::from_str(&pack.run("bearing", r#"{"model":"6210","Fr_N":3000}"#)).unwrap_or_default();
        assert_eq!(calc["ok"], true, "{b:?}: {calc}");
        let cand: Value = serde_json::from_str(&pack.run("bearing:candidates", WIDE)).unwrap_or_default();
        assert_eq!(cand["ok"], true, "{b:?}");
        assert!(cand["candidates"].as_array().is_some_and(|c| !c.is_empty()), "{b:?}: 후보 목록");
        let bad = pack.run("bearing", "not json");
        assert!(serde_json::from_str::<Value>(&bad).is_ok_and(|v| v["ok"] == false), "{b:?}: 깨진 입력도 오류 응답 글로: {bad}");
    }
}

#[test]
fn wasmi_and_wasmtime_agree_bit_for_bit() {
    let n = need_nsk!();
    let all = backends();
    if all.len() < 2 {
        eprintln!("건너뜀: wasmtime 없이 빌드");
        return;
    }
    let packs: Vec<WasmPack> = all.iter().map(|b| load(&n, *b, b.limits(), 1).unwrap_or_else(|e| panic!("{e}"))).collect();
    for (tool, input) in [
        ("bearing", "{}"),
        ("bearing", r#"{"model":"6210","Fr_N":3000}"#),
        ("bearing", r#"{"d_min_mm":1000,"d_max_mm":1000}"#),
        ("bearing:candidates", r#"{"d_min_mm":20,"d_max_mm":25}"#),
        ("bearing", "not json"),
    ] {
        let outs: Vec<String> = packs.iter().map(|p| p.run(tool, input)).collect();
        assert_eq!(outs[0], outs[1], "{tool} {input}");
    }
}

#[test]
fn fuel_and_memory_limits_trap_on_the_real_pack_and_it_recovers() {
    let n = need_nsk!();
    for b in backends() {
        // 후보 한 번이 쓰는 연료를 재고, 그 90% 를 상한으로 건다 — 적재 호출은 통과하고 후보 계산만 넘는 값.
        let probe = load(&n, b, b.limits(), 1).unwrap_or_else(|e| panic!("{b:?}: {e}"));
        let (_, cand) = probe.call("bearing:candidates", WIDE).unwrap_or_else(|e| panic!("{b:?}: {e:?}"));
        let limits = Limits { max_fuel: cand * 9 / 10, ..b.limits() };
        let tight = load(&n, b, limits, 1).unwrap_or_else(|e| panic!("{b:?}: {e}"));
        assert!(matches!(tight.call("bearing:candidates", WIDE), Err(Fail::Fuel)), "{b:?}");
        let again: Value = serde_json::from_str(&tight.run("bearing", r#"{"model":"6210","Fr_N":3000}"#)).unwrap_or_default();
        assert_eq!(again["ok"], true, "{b:?}: 연료 트랩 뒤에도 새 인스턴스에 카탈로그를 올려 답한다");
        assert_eq!(tight.stats().created, 2, "{b:?}: 처음 하나 + 트랩으로 버린 뒤 새로 만든 하나");
        // 메모리 상한 1 MiB 는 팩이 시작도 못 한다(선형 메모리 초기 크기가 더 크다).
        let why = load(&n, b, Limits { max_memory: 1 << 20, ..b.limits() }, 1).err().unwrap_or_default();
        assert!(why.contains("메모리"), "{b:?}: {why}");
    }
}

/// 안쪽(파이썬) 엔진 자리의 가짜 — 길잡이가 NSK 요청을 가로챘는지 본다.
struct Inner;

impl SelectorEngine for Inner {
    fn version(&self) -> String {
        "inner".into()
    }
    fn tool(&self, _tool_id: &str) -> Option<ToolInfo> {
        Some(ToolInfo::default())
    }
    fn calc(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok("python".into())
    }
    fn candidates(&self, _tool_id: &str, _input: &str) -> Result<String, String> {
        Ok("python".into())
    }
}

#[test]
fn router_takes_the_bearing_tool_and_leaves_other_tools_to_python() {
    let n = need_nsk!();
    let b = Backend::preferred();
    let spec = PackSpec::new("nsk", n.wasm.clone(), n.catalog_dir.clone(), FILES.iter().map(|f| (*f).to_owned()).collect(), tools());
    let packs = WasmPacks::start(vec![spec], b, None, 2);
    let router = WasmRouted::with_packs(Inner, Some(Arc::clone(&packs)));
    let v = |r: Result<String, String>| serde_json::from_str::<Value>(&r.unwrap_or_default()).unwrap_or_default();
    assert_eq!(v(router.calc("bearing", r#"{"model":"6210","Fr_N":3000}"#))["ok"], true);
    assert_eq!(v(router.candidates("bearing", r#"{"d_min_mm":20,"d_max_mm":25}"#))["ok"], true);
    assert_eq!(router.calc("ballscrew", "{}"), Ok("python".into()));
    assert!(packs.wait_ready(Duration::from_secs(60)));
}
