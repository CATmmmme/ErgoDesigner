//! WASM 팩 실행기(기능 `wasm`·`wasmtime`) 시험. 제조사 값이 없는 가짜 팩 `fixtures/wasm/minipack.wasm`(소스 minipack.wat)으로 가둠·복구·풀·길잡이를 본다.
//! 진짜 NSK 팩 시험은 `wasm_nsk.rs`(환경 변수가 있을 때만).
#![cfg(feature = "wasm")]
use pad_core::{SelectorEngine, ToolInfo};
use pad_sel::wasm::{Backend, DEV_CONFIG_FILE, Fail, Limits, PackSpec, WasmPack, WasmPacks, WasmRouted, read_dev_config};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MINI: &[u8] = include_bytes!("fixtures/wasm/minipack.wasm");
const HOSTILE: &[u8] = include_bytes!("fixtures/wasm/hostile.wasm");
const SIMD: &[u8] = include_bytes!("fixtures/wasm/simd.wasm");
const TOOLS: [&str; 6] = ["echo", "cats", "loop", "grow", "trap", "deep"];

fn backends() -> Vec<Backend> {
    #[cfg(feature = "wasmtime")]
    return vec![Backend::Wasmi, Backend::Wasmtime];
    #[cfg(not(feature = "wasmtime"))]
    vec![Backend::Wasmi]
}

fn tools() -> BTreeSet<String> {
    TOOLS.iter().map(|t| (*t).to_owned()).chain(["nothing".to_owned()]).collect()
}

fn catalogs() -> Vec<(String, Vec<u8>)> {
    vec![("CAT_A".into(), b"{}".to_vec()), ("CAT_B".into(), b"{}".to_vec())]
}

fn files() -> Vec<String> {
    vec!["CAT_A".into(), "CAT_B".into()]
}

fn mini_with(wasm: &[u8], backend: Backend, limits: Limits, instances: usize) -> Result<WasmPack, String> {
    WasmPack::from_bytes("mini", &tools(), &files(), wasm, catalogs(), backend, limits, instances)
}

fn mini(backend: Backend, instances: usize) -> WasmPack {
    mini_with(MINI, backend, backend.limits(), instances).unwrap_or_else(|e| panic!("{backend:?}: {e}"))
}

/// 작은 연료 상한 — 가짜 팩의 정상 호출은 수백 연료라 이 값 안에 들어간다.
fn tight(backend: Backend) -> Limits {
    Limits { max_fuel: 1_000_000, fuel_slice: 100_000, ..backend.limits() }
}

fn code_of(text: &str) -> String {
    serde_json::from_str::<Value>(text).ok().and_then(|v| v["error"]["code"].as_str().map(str::to_owned)).unwrap_or_default()
}

#[test]
fn echo_round_trips_through_every_backend() {
    for b in backends() {
        let pack = mini(b, 2);
        assert_eq!(pack.run("echo", r#"{"한글": [1, 2.5, "x"]}"#), r#"{"한글": [1, 2.5, "x"]}"#, "{b:?}");
        assert!(pack.timings().compile > Duration::ZERO, "{b:?}: 컴파일 시간을 잰다");
    }
}

#[test]
fn trap_discards_the_instance_and_the_next_call_reloads_the_catalogs() {
    for b in backends() {
        let pack = mini(b, 1);
        assert_eq!(pack.run("cats", "{}"), r#"{"n":2}"#, "{b:?}: 첫 인스턴스에 카탈로그 둘");
        assert_eq!(pack.stats().created, 1);
        let out = pack.run("trap", "{}");
        assert_eq!(code_of(&out), "pack_trap", "{b:?}: {out}");
        assert_eq!(pack.stats().live, 0, "트랩난 인스턴스는 돌려받지 않고 버린다");
        assert_eq!(pack.run("cats", "{}"), r#"{"n":2}"#, "{b:?}: 새 인스턴스에 카탈로그가 다시 올라왔다");
        assert_eq!(pack.stats().created, 2);
    }
}

#[test]
fn fuel_limit_traps_and_the_pack_lives_on() {
    for b in backends() {
        let pack = mini_with(MINI, b, tight(b), 1).unwrap_or_else(|e| panic!("{e}"));
        let out = pack.run("loop", "{}");
        assert_eq!(code_of(&out), "pack_fuel_limit", "{b:?}: {out}");
        assert!(matches!(pack.call("loop", "{}"), Err(Fail::Fuel)));
        assert_eq!(pack.run("echo", "{}"), "{}", "{b:?}: 연료 트랩 뒤에도 이어서 답한다");
        let (_, used) = pack.call("echo", "{}").unwrap_or_default();
        assert!(used > 0 && used < 100_000, "{b:?}: 정상 호출이 쓴 연료를 잰다({used})");
    }
}

#[test]
fn memory_limit_is_reported_and_recovers() {
    for b in backends() {
        let pack = mini(b, 1);
        let out = pack.run("grow", "{}");
        assert_eq!(code_of(&out), "pack_memory_limit", "{b:?}: {out}");
        assert_eq!(pack.run("echo", "{}"), "{}");
    }
}

#[test]
fn infinite_recursion_ends_as_a_trap_not_a_crash() {
    for b in backends() {
        let pack = mini(b, 1);
        let out = pack.run("deep", "{}");
        assert_eq!(code_of(&out), "pack_trap", "{b:?}: {out}");
        assert_eq!(pack.run("echo", "{}"), "{}");
    }
}

#[test]
fn undeclared_tool_and_empty_result_are_abi_errors() {
    for b in backends() {
        let pack = mini(b, 1);
        assert!(matches!(pack.call("other", "{}"), Err(Fail::Abi(m)) if m.contains("other")), "{b:?}: 선언하지 않은 도구는 팩에 보내지 않는다");
        let out = pack.run("nothing", "{}");
        assert_eq!(code_of(&out), "pack_abi", "{b:?}: 빈 결과 {out}");
        assert_eq!(pack.run("echo", "{}"), "{}");
    }
}

#[test]
fn modules_with_imports_or_start_functions_or_wrong_abi_are_refused() {
    let header = b"\0asm\x01\0\0\0";
    // (module (import "env" "f" (func)))
    let import: Vec<u8> = [header.as_slice(), &[1, 4, 1, 0x60, 0, 0], &[2, 9, 1, 3, b'e', b'n', b'v', 1, b'f', 0, 0]].concat();
    // (module (func) (start 0))
    let start: Vec<u8> = [header.as_slice(), &[1, 4, 1, 0x60, 0, 0], &[3, 2, 1, 0], &[8, 1, 0], &[10, 4, 1, 2, 0, 0x0b]].concat();
    // 가짜 팩의 pack_abi_version 이 2 를 돌려주게 고친 것: 첫 함수 몸체 `04 00 41 01 0b`
    let mut abi2 = MINI.to_vec();
    let at = abi2.windows(5).position(|w| w == [0x04, 0x00, 0x41, 0x01, 0x0b]);
    assert!(at.is_some(), "고칠 자리를 못 찾음 — minipack.wat 를 바꿨다면 이 시험도 맞춘다");
    if let Some(i) = at {
        abi2[i + 3] = 2;
    }
    for b in backends() {
        let why = |wasm: &[u8]| mini_with(wasm, b, b.limits(), 1).err().unwrap_or_default();
        assert!(why(&import).contains("가져오기"), "{b:?}: {}", why(&import));
        assert!(why(&start).contains("시작 함수"), "{b:?}: {}", why(&start));
        assert!(why(&abi2).contains("ABI"), "{b:?}: {}", why(&abi2));
        assert!(why(b"not wasm").contains("WASM"), "{b:?}");
    }
}

#[test]
fn config_that_disagrees_with_pack_info_is_refused() {
    for b in backends() {
        let mut more = tools();
        more.insert("ghost".into());
        let why = WasmPack::from_bytes("mini", &more, &files(), MINI, catalogs(), b, b.limits(), 1).err().unwrap_or_default();
        assert!(why.contains("ghost"), "{b:?}: {why}");
        let why = WasmPack::from_bytes("mini", &tools(), &files()[..1], MINI, catalogs(), b, b.limits(), 1).err().unwrap_or_default();
        assert!(why.contains("CAT_B"), "{b:?}: {why}");
        let why = WasmPack::from_bytes("mini", &tools(), &files(), MINI, vec![], b, b.limits(), 1).map(|p| p.run("cats", "{}")).unwrap_or_default();
        assert_eq!(why, r#"{"n":0}"#, "{b:?}: 카탈로그를 안 올리면 0개(팩이 알아서 not_ready 로 답한다 — 호스트는 목록 대조만)");
    }
}

#[test]
fn concurrent_calls_share_a_bounded_pool() {
    for b in backends() {
        let pack = Arc::new(mini(b, 2));
        let handles: Vec<_> = (0..6)
            .map(|t| {
                let pack = pack.clone();
                std::thread::spawn(move || {
                    for i in 0..25 {
                        if t == 0 && i % 5 == 0 {
                            assert_eq!(code_of(&pack.run("trap", "{}")), "pack_trap");
                        }
                        let text = format!("{{\"t\": {t}, \"i\": {i}}}");
                        assert_eq!(pack.run("echo", &text), text);
                        assert_eq!(pack.run("cats", "{}"), r#"{"n":2}"#, "트랩 뒤 새 인스턴스에도 카탈로그가 있다");
                    }
                })
            })
            .collect();
        for h in handles {
            assert!(h.join().is_ok(), "{b:?}: 스레드가 패닉");
        }
        let stats = pack.stats();
        assert!(stats.live <= 2 && stats.idle == stats.live, "{b:?}: {stats:?}");
        assert!(stats.created >= 6, "{b:?}: 트랩 5번 + 처음 → 인스턴스를 다시 만들었다 {stats:?}");
    }
}

#[test]
fn the_first_request_is_not_charged_for_the_start_up_checks() {
    // 첫 인스턴스는 시작 때 `pack_info`·`pack_free` 를 한 번 불러 본다 — 그 연료가 첫 요청의 연료에 섞이면 첫 요청만 부풀어 보인다(결함 찾기 #11).
    for b in backends() {
        let pack = mini(b, 1);
        let (_, first) = pack.call("echo", "{}").unwrap_or_default();
        let (_, second) = pack.call("echo", "{}").unwrap_or_default();
        assert!(first > 0 && first == second, "{b:?}: 첫 요청 {first}, 둘째 요청 {second}");
    }
}

#[test]
fn a_simd_module_is_refused_on_every_backend() {
    // wasmi(기능 없이 빌드)는 SIMD 를 거절한다. wasmtime 은 기본이 SIMD·relaxed SIMD 허용이고 relaxed 는 CPU 마다 결과가 다를 수 있어, 같은 규칙으로 끈다(결함 찾기 미확인 3).
    for b in backends() {
        let why = mini_with(SIMD, b, b.limits(), 1).err().unwrap_or_default();
        assert!(why.contains("올바른 WASM"), "{b:?}: 검증에서 거절돼야 한다 — {why}");
    }
}

#[test]
fn wasm_runs_safely_on_a_small_thread_stack() {
    // 길잡이는 계산 풀(스택 64 MiB)뿐 아니라 화면 명령의 비동기 스레드(기본 2 MiB)에서도 불린다(후보 그래프). 1 MiB 스레드에서 무한 재귀를 돌려도 프로세스가 죽지 않는다(결함 찾기 미확인 5).
    for b in backends() {
        let pack = Arc::new(mini(b, 1));
        let worker = pack.clone();
        let out = std::thread::Builder::new().stack_size(1 << 20).spawn(move || worker.run("deep", "{}")).map(|h| h.join());
        assert!(matches!(&out, Ok(Ok(text)) if code_of(text) == "pack_trap"), "{b:?}: {out:?}");
        assert_eq!(pack.run("echo", "{}"), "{}");
    }
}

fn hostile(b: Backend) -> WasmPack {
    let tools: BTreeSet<String> = ["echo", "huge", "far", "rec300", "shallow"].iter().map(|t| (*t).to_owned()).collect();
    WasmPack::from_bytes("bad", &tools, &[], HOSTILE, vec![], b, b.limits(), 1).unwrap_or_else(|e| panic!("{b:?}: {e}"))
}

#[test]
fn call_depth_differs_between_backends_by_design() {
    // 알려진 차이(결함 찾기 #10): wasmi 는 호출 깊이 200 으로 끊고, wasmtime 에는 호출 단수 상한이 없어 스택 바이트(256 KiB)로만 끊는다.
    // 끝없는 재귀는 둘 다 pack_trap 으로 끝난다(infinite_recursion_ends_as_a_trap_not_a_crash). 이 시험은 그 사이(깊이 300)를 못 박는다.
    for b in backends() {
        let pack = hostile(b);
        assert_eq!(pack.run("shallow", "{}"), "{}", "{b:?}: 깊이 100 은 둘 다 통과");
        let deep = pack.run("rec300", "{}");
        match b {
            Backend::Wasmi => assert_eq!(code_of(&deep), "pack_trap", "wasmi: {deep}"),
            #[cfg(feature = "wasmtime")]
            Backend::Wasmtime => assert_eq!(deep, "{}", "wasmtime: {deep}"),
        }
    }
}

// ---- 길잡이 ----

struct Fake {
    seen: Mutex<Vec<String>>,
}

impl Fake {
    fn new() -> Self {
        Fake { seen: Mutex::new(Vec::new()) }
    }
    fn log(&self, what: String) {
        if let Ok(mut s) = self.seen.lock() {
            s.push(what);
        }
    }
    fn seen(&self) -> Vec<String> {
        self.seen.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

impl SelectorEngine for Fake {
    fn version(&self) -> String {
        "inner-1".into()
    }
    fn tool_version(&self, tool_id: &str) -> String {
        format!("inner-{tool_id}")
    }
    fn pack_of(&self, tool_id: &str) -> Option<String> {
        Some(format!("pack-{tool_id}"))
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        Some(ToolInfo { catalog_sha256: Some(format!("sha-{tool_id}")), ..ToolInfo::default() })
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.log(format!("calc {tool_id}"));
        Ok(format!("inner:{tool_id}:{input}"))
    }
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.log(format!("candidates {tool_id}"));
        Ok(format!("inner-cand:{tool_id}:{input}"))
    }
    fn tool_list(&self) -> Vec<Value> {
        vec![serde_json::json!({"id": "x"})]
    }
}

/// 시험이 안쪽 엔진이 받은 호출을 들여다보게 `Arc<Fake>` 를 엔진으로 쓰는 껍데기.
struct Shared(Arc<Fake>);

impl SelectorEngine for Shared {
    fn version(&self) -> String {
        self.0.version()
    }
    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.0.calc(tool_id, input)
    }
    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.0.candidates(tool_id, input)
    }
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.0.tool(tool_id)
    }
}

/// 가짜 팩 설정 폴더 하나(시험마다 새 폴더). 카탈로그 파일은 빈 JSON 이다.
fn dev_dir(name: &str, wasm: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pad-sel-wasm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(dir.join("cat")).is_ok());
    for c in ["CAT_A", "CAT_B"] {
        assert!(std::fs::write(dir.join("cat").join(format!("{c}.json")), "{}").is_ok());
    }
    let wasm_path = match wasm {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/wasm/minipack.wasm")),
    };
    let config = serde_json::json!({"packs": [{"name": "mini", "wasm": wasm_path, "catalog_dir": "cat", "catalogs": ["CAT_A", "CAT_B"],
        "tools": ["echo", "cats", "loop", "echo:candidates"]}]});
    assert!(std::fs::write(dir.join(DEV_CONFIG_FILE), config.to_string()).is_ok());
    dir
}

fn started(dir: &std::path::Path, b: Backend) -> Arc<WasmPacks> {
    let specs: Vec<PackSpec> = read_dev_config(dir).unwrap_or_else(|e| panic!("{e}"));
    WasmPacks::start(specs, b, None, 2)
}

#[test]
fn router_sends_declared_tools_to_wasm_and_everything_else_to_the_inner_engine() {
    for b in backends() {
        let dir = dev_dir("route", None);
        let packs = started(&dir, b);
        let fake = Arc::new(Fake::new());
        let router = WasmRouted::with_packs(Shared(fake.clone()), Some(packs.clone()));
        // 시작이 끝나기 전에 온 계산은 기다린다(wait_ready 없이 바로 부른다).
        assert_eq!(router.calc("echo", r#"{"a":1,"b":[true,null]}"#), Ok(r#"{"a":1,"b":[true,null]}"#.into()), "{b:?}");
        assert_eq!(router.candidates("echo", "{}"), Ok("{}".into()), "{b:?}: echo:candidates 도 팩이 선언했다");
        assert_eq!(router.calc("other", "{}"), Ok("inner:other:{}".into()));
        assert_eq!(router.candidates("other", "{}"), Ok("inner-cand:other:{}".into()), "후보가 선언되지 않은 도구는 안쪽 엔진");
        assert_eq!(router.calc("nodeflow", r#"{"project":"x"}"#), Ok(r#"inner:nodeflow:{"project":"x"}"#.into()), "tool:·sel: 노드를 푸는 nodeflow 도구는 팩 몫이 아니다");
        assert_eq!(fake.seen(), ["calc other", "candidates other", "calc nodeflow"], "{b:?}");
        assert!(packs.wait_ready(Duration::from_secs(60)));
        assert!(packs.handles("echo") && packs.handles("echo:candidates") && !packs.handles("other"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn router_keeps_the_inner_engines_metadata() {
    let router = WasmRouted::with_packs(Fake::new(), None);
    assert_eq!(router.version(), "inner-1");
    assert_eq!(router.tool_version("echo"), "inner-echo", "핀 판은 실행기에 따라 흔들리지 않는다");
    assert_eq!(router.pack_of("echo"), Some("pack-echo".into()));
    assert_eq!(router.tool("echo").and_then(|t| t.catalog_sha256), Some("sha-echo".into()));
    assert_eq!(router.tool_list().len(), 1);
}

#[test]
fn without_packs_every_call_is_the_inner_engines_answer() {
    let router = WasmRouted::with_packs(Fake::new(), None);
    let plain = Fake::new();
    for tool in ["echo", "bearing", "nodeflow"] {
        assert_eq!(router.calc(tool, "{}"), plain.calc(tool, "{}"));
        assert_eq!(router.candidates(tool, "{}"), plain.candidates(tool, "{}"));
    }
    // 환경 변수가 없으면 아무 팩도 시작하지 않는다.
    if std::env::var_os(pad_sel::wasm::ENV_DIR).is_none() {
        assert!(WasmPacks::from_env().is_none());
        assert!(WasmRouted::from_env(Fake::new()).packs().is_none());
    }
}

#[test]
fn a_pack_that_failed_to_start_answers_with_errors_instead_of_falling_back_silently() {
    let dir = dev_dir("broken", Some("/nonexistent/pack.wasm"));
    let packs = started(&dir, Backend::Wasmi);
    assert!(!packs.wait_ready(Duration::from_secs(30)), "실패한 팩이 있으면 false");
    assert_eq!(packs.failures().len(), 1);
    let router = WasmRouted::with_packs(Fake::new(), Some(packs));
    assert!(router.calc("echo", "{}").is_err_and(|e| e.contains("시작하지 못")), "조용히 파이썬으로 돌리지 않는다");
    assert_eq!(router.calc("other", "{}"), Ok("inner:other:{}".into()), "다른 도구는 영향 없다");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn invalid_input_text_gets_the_same_sentence_the_inner_engine_gives() {
    let dir = dev_dir("badjson", None);
    let router = WasmRouted::with_packs(Fake::new(), Some(started(&dir, Backend::Wasmi)));
    let ours = router.calc("echo", "{not json");
    let theirs = serde_json::from_str::<Value>("{not json").map(|_| String::new()).map_err(|e| e.to_string());
    assert_eq!(ours, theirs);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tool_nodes_in_a_project_are_left_to_the_engine() {
    // `tool:`·`sel:` 노드가 든 프로젝트는 pad-core 가 계산하지 않고(None) 엔진의 `nodeflow` 도구에 맡긴다 — 그 길은 팩이 아니라 안쪽 엔진이다.
    let project = r#"{"format":"odyssey-selector-project","format_version":1,"graph":{"nodes":[{"id":"n1","kind":"tool:bearing","params":{}}],"links":[]}}"#;
    assert!(pad_core::nodeflow::evaluate_project(project).is_none());
    let dir = dev_dir("nodeflow", None);
    let router = WasmRouted::with_packs(Fake::new(), Some(started(&dir, Backend::Wasmi)));
    let sent = serde_json::json!({ "project": project }).to_string();
    assert_eq!(router.calc("nodeflow", &sent), Ok(format!("inner:nodeflow:{sent}")));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 환경 변수·길잡이 메타데이터(결함 찾기 1회차 #2·#3·#7·#9) ----

fn empty_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pad-sel-wasm-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    dir
}

fn router_over(packs: Option<Arc<WasmPacks>>) -> (Arc<Fake>, WasmRouted<Shared>) {
    let fake = Arc::new(Fake::new());
    (fake.clone(), WasmRouted::with_packs(Shared(fake), packs))
}

fn assert_start_error_everywhere(packs: Option<Arc<WasmPacks>>, mention: &str) {
    let Some(packs) = packs else { panic!("변수가 있는데 설정이 못 쓰이면 시작 오류를 알릴 팩 모음이 있어야 한다(None 이면 길잡이가 조용히 파이썬으로 간다)") };
    let (fake, router) = router_over(Some(packs.clone()));
    for tool in ["echo", "bearing", "other"] {
        let calc = router.calc(tool, "{}");
        assert!(calc.as_ref().is_err_and(|e| e.contains("시작하지 못") && e.contains(mention)), "{tool}: {calc:?}");
        assert!(router.candidates(tool, "{}").is_err_and(|e| e.contains("시작하지 못")), "{tool}");
    }
    assert!(fake.seen().is_empty(), "안쪽(파이썬) 엔진은 한 번도 불리지 않는다: {:?}", fake.seen());
    assert!(!packs.wait_ready(Duration::from_secs(1)));
    assert_eq!(packs.failures().len(), 1);
}

#[test]
fn a_set_but_unusable_config_is_a_start_error_not_a_silent_python_fallback() {
    let missing = empty_dir("noconfig");
    assert_start_error_everywhere(WasmPacks::from_vars(Some(missing.as_os_str()), None), "wasm-packs.json");
    let broken = empty_dir("brokenconfig");
    assert!(std::fs::write(broken.join(DEV_CONFIG_FILE), "{ not json").is_ok());
    assert_start_error_everywhere(WasmPacks::from_vars(Some(broken.as_os_str()), None), "wasm-packs.json");
    let _ = std::fs::remove_dir_all(&missing);
    let _ = std::fs::remove_dir_all(&broken);
}

#[test]
fn a_backend_typo_is_a_start_error_not_the_default_backend() {
    let dir = dev_dir("typo", None);
    assert_start_error_everywhere(WasmPacks::from_vars(Some(dir.as_os_str()), Some("wasmy".as_ref())), "wasmy");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_variable_or_an_empty_one_means_no_packs() {
    assert!(WasmPacks::from_vars(None, None).is_none());
    assert!(WasmPacks::from_vars(Some("".as_ref()), None).is_none(), "빈 값은 설정이 아니다");
    assert!(WasmPacks::from_vars(None, Some("wasmy".as_ref())).is_none(), "팩 폴더가 없으면 실행기 변수는 보지 않는다");
    let dir = dev_dir("emptybackend", None);
    let Some(packs) = WasmPacks::from_vars(Some(dir.as_os_str()), Some("".as_ref())) else { panic!("빈 실행기 변수는 없는 것과 같다") };
    let (_, router) = router_over(Some(packs));
    assert_eq!(router.calc("echo", "{}"), Ok("{}".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_variable_is_not_a_config_even_when_the_working_folder_has_one() {
    // 빈 값을 경로로 읽으면 `Path::new("")` 가 현재 작업 폴더가 되어 거기 있는 wasm-packs.json 을 읽는다 — 자식 프로세스로 작업 폴더를 바꿔 본다.
    if std::env::var_os("PAD_SEL_TEST_CHILD").is_some() {
        assert!(WasmPacks::from_env().is_none(), "빈 PAD_WASM_PACKS_DIR 은 설정이 아니다");
        return;
    }
    let dir = dev_dir("emptyvar", None);
    let exe = std::env::current_exe().unwrap_or_else(|e| panic!("{e}"));
    let out = std::process::Command::new(exe)
        .args(["--exact", "an_empty_variable_is_not_a_config_even_when_the_working_folder_has_one", "--nocapture", "--test-threads=1"])
        .env("PAD_SEL_TEST_CHILD", "1")
        .env(pad_sel::wasm::ENV_DIR, "")
        .env_remove(pad_sel::wasm::ENV_BACKEND)
        .current_dir(&dir)
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}

#[test]
fn the_metadata_of_a_wasm_tool_points_at_the_pack_not_the_python_engine() {
    // 캐시 키·핀·낡음 판정은 `tool_version`·`tool().catalog_sha256` 로 정해진다. WASM 이 계산하는 도구가 안쪽(파이썬) 엔진 값을 그대로 내놓으면
    // 같은 키로 두 실행기의 결과가 섞이고, 팩·카탈로그가 바뀌어도 핀이 안 변한다.
    let mut seen = Vec::new();
    for b in backends() {
        let dir = dev_dir("meta", None);
        let router = WasmRouted::with_packs(Fake::new(), Some(started(&dir, b)));
        let plain = Fake::new();
        let version = router.tool_version("echo");
        assert_ne!(version, plain.tool_version("echo"), "{b:?}: 같은 키로 섞인다");
        assert!(version.starts_with("inner-echo"), "{b:?}: 엔진 판은 앞에 남는다 — {version}");
        let sha = router.tool("echo").and_then(|t| t.catalog_sha256).unwrap_or_default();
        assert!(hex64(&sha) && sha != "sha-echo", "{b:?}: 카탈로그 지문은 팩이 실제로 올린 카탈로그의 것이다 — {sha}");
        let pins = pad_core::current_pins(&router, "echo");
        assert_eq!(pins.map(|p| (p.selector_version, p.catalog_sha256)), Some((version.clone(), sha.clone())), "{b:?}: 문서에 박히는 핀도 같은 값");
        // 후보 진입점이 아니라 도구 이름이 키다. 팩이 맡지 않는 도구는 안쪽 엔진 값 그대로.
        assert_eq!(router.tool_version("other"), "inner-other");
        assert_eq!(router.tool("other").and_then(|t| t.catalog_sha256), Some("sha-other".into()));
        // 카탈로그 내용이 바뀌면 지문이 바뀐다.
        assert!(std::fs::write(dir.join("cat").join("CAT_A.json"), r#"{"changed": true}"#).is_ok());
        let again = WasmRouted::with_packs(Fake::new(), Some(started(&dir, b)));
        let sha2 = again.tool("echo").and_then(|t| t.catalog_sha256).unwrap_or_default();
        assert!(hex64(&sha2) && sha2 != sha, "{b:?}: 카탈로그가 바뀌었다");
        assert_eq!(again.tool_version("echo"), version, "{b:?}: 같은 wasm 이면 판은 같다");
        seen.push((version, sha));
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(seen.windows(2).all(|w| w[0] == w[1]), "wasmi 와 wasmtime 은 같은 팩·카탈로그를 읽으니 같은 핀: {seen:?}");
}

#[test]
fn a_pack_that_failed_to_start_leaves_the_inner_metadata_alone() {
    let dir = dev_dir("brokenmeta", Some("/nonexistent/pack.wasm"));
    let packs = started(&dir, Backend::Wasmi);
    assert!(!packs.wait_ready(Duration::from_secs(30)));
    let router = WasmRouted::with_packs(Fake::new(), Some(packs));
    assert_eq!(router.tool_version("echo"), "inner-echo", "계산이 오류로 끝나니 섞일 결과가 없다");
    assert_eq!(router.tool("echo").and_then(|t| t.catalog_sha256), Some("sha-echo".into()));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 2회차: 1회차 수정이 만든 회귀 ----

/// `dev_dir` 로 만든 설정의 팩 도구 목록을 바꾼다.
fn with_tools(dir: &std::path::Path, tools: &[&str]) {
    let file = dir.join(DEV_CONFIG_FILE);
    let mut config: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    config["packs"][0]["tools"] = serde_json::json!(tools);
    assert!(std::fs::write(&file, config.to_string()).is_ok());
}

#[test]
fn the_metadata_follows_the_path_that_computes_the_cached_calc() {
    // 캐시 키는 `calc(<도구>)` 만 만든다(`CachedSelector` 는 후보를 캐시하지 않는다 — pad-core selector.rs). 그래서 판·지문은 계산이 WASM 일 때만 팩을 따른다.
    // 후보만 WASM 이어도 계산은 파이썬이라 파이썬 키가 맞고, 계산만 WASM 이어도 후보(캐시 없음)와 섞일 길이 없다. 단계적 이식(계산 먼저)을 막지 않는다.
    let dir = dev_dir("halfmeta", None);
    with_tools(&dir, &["echo:candidates"]);
    let candidates_only = WasmRouted::with_packs(Fake::new(), Some(started(&dir, Backend::Wasmi)));
    assert_eq!(candidates_only.tool_version("echo"), "inner-echo", "계산은 파이썬");
    assert_eq!(candidates_only.tool("echo").and_then(|t| t.catalog_sha256), Some("sha-echo".into()));
    assert_eq!(candidates_only.candidates("echo", "{}"), Ok("{}".into()), "후보는 WASM");
    with_tools(&dir, &["echo"]);
    let calc_only = WasmRouted::with_packs(Fake::new(), Some(started(&dir, Backend::Wasmi)));
    assert!(calc_only.tool_version("echo").contains("+wasm:mini:"));
    assert_eq!(calc_only.candidates("echo", "{}"), Ok("inner-cand:echo:{}".into()), "후보는 파이썬");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_version_does_not_flip_back_when_the_start_fails_after_the_files_were_read() {
    let dir = dev_dir("failafterread", None);
    with_tools(&dir, &["echo", "ghost"]); // 팩이 내놓지 않는 도구 → 읽은 뒤 `pack_info` 대조에서 실패
    let packs = started(&dir, Backend::Wasmi);
    let router = WasmRouted::with_packs(Fake::new(), Some(packs.clone()));
    let before = router.tool_version("echo");
    assert!(!packs.wait_ready(Duration::from_secs(30)));
    let after = router.tool_version("echo");
    assert!(after.contains("+wasm:mini:"), "실패한 뒤에도 같은 지문을 유지한다(계산은 어차피 오류): {after}");
    assert!(before == after, "{before} / {after}");
    assert_eq!(router.tool("echo").and_then(|t| t.catalog_sha256).map(|s| s.len()), Some(64));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn blank_values_mean_off_and_quoted_values_get_a_hint() {
    for blank in [" ", "  \t ", "\n"] {
        assert!(WasmPacks::from_vars(Some(blank.as_ref()), None).is_none(), "{blank:?}: 끄려는 뜻");
    }
    let dir = dev_dir("trimmed", None);
    let padded = format!(" {} ", dir.display());
    let Some(packs) = WasmPacks::from_vars(Some(padded.as_ref()), Some(" wasmi ".as_ref())) else { panic!("앞뒤 공백은 다듬는다") };
    assert!(packs.config_error().is_none(), "{:?}", packs.config_error());
    let (_, router) = router_over(Some(packs));
    assert_eq!(router.calc("echo", "{}"), Ok("{}".into()));
    let quoted = format!("\"{}\"", dir.display());
    let Some(bad) = WasmPacks::from_vars(Some(quoted.as_ref()), None) else { panic!("따옴표가 든 값은 설정 오류") };
    assert!(bad.config_error().is_some_and(|e| e.contains("따옴표를 빼세요")), "{:?}", bad.config_error());
    let Some(bad) = WasmPacks::from_vars(Some(dir.as_os_str()), Some("\"wasmi\"".as_ref())) else { panic!("따옴표가 든 실행기 값도 오류") };
    assert!(bad.config_error().is_some_and(|e| e.contains("따옴표를 빼세요")), "{:?}", bad.config_error());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn error_texts_that_reach_the_document_carry_file_names_not_absolute_paths() {
    // 계산·후보 `Err` 는 영역 오류 칸에 실려 문서와 함께 나갈 수 있다 — 사용자 이름이 든 폴더 경로는 표준 오류 로그에만.
    let folder = "/home/kim-not-a-user/packs";
    let Some(missing) = WasmPacks::from_vars(Some(folder.as_ref()), None) else { panic!("설정 오류 상태가 있어야 한다") };
    let text = missing.run("bearing", "{}").and_then(Result::err).unwrap_or_default();
    assert!(text.contains(DEV_CONFIG_FILE) && !text.contains("kim-not-a-user"), "{text}");
    let dir = dev_dir("pathless", Some("/home/kim-not-a-user/pack.wasm"));
    let packs = started(&dir, Backend::Wasmi);
    assert!(!packs.wait_ready(Duration::from_secs(30)));
    let text = packs.run("echo", "{}").and_then(Result::err).unwrap_or_default();
    assert!(text.contains("pack.wasm") && !text.contains("kim-not-a-user"), "{text}");
    let failures = packs.failures();
    assert!(failures.iter().all(|(_, why)| !why.contains("kim-not-a-user")), "{failures:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
