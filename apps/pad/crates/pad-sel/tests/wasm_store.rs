//! 설치된 wasm 팩(`.odpack`, pack_api 4) → 실행기(M8-S3, R0647). 팩은 `scripts/make_test_packs.py wasm` 이 시험 키로 서명해 `tests/fixtures/packs/` 에 둔 가짜 팩(제조사 값 없음, 안의 wasm 은 minipack)이다.
#![cfg(feature = "wasm")]
use pad_sel::pack::{Consent, PackStore};
use pad_sel::wasm::{Backend, PackSpec, WasmPack, WasmPacks, spec_of, specs_from_store};
use pad_sel::Manifest;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs").join(name)
}

fn store(name: &str) -> PackStore {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-sel-wasm-store").join(name);
    let _ = fs::remove_dir_all(&root);
    let key = fs::read_to_string(fixture("test.pub")).unwrap_or_default();
    PackStore::with_keys(&root.join("packs"), &[key.lines().nth(1).unwrap_or_default()])
}

fn add(s: &PackStore, file: &str) {
    match s.install(&fixture(file), &Manifest::wasm_host(), Consent::default()) {
        Ok(Ok(_)) => {}
        other => panic!("{file}: 설치돼야 함: {other:?}"),
    }
}

fn code_of(text: &str) -> String {
    serde_json::from_str::<Value>(text).ok().and_then(|v| v["error"]["code"].as_str().map(str::to_owned)).unwrap_or_default()
}

fn backends() -> Vec<Backend> {
    #[cfg(feature = "wasmtime")]
    return vec![Backend::Wasmi, Backend::Wasmtime];
    #[cfg(not(feature = "wasmtime"))]
    vec![Backend::Wasmi]
}

#[test]
fn installed_wasm_packs_run_through_the_executor() {
    let s = store("run");
    add(&s, "WASMA-s1.odpack");
    add(&s, "WASMB-s1.odpack");
    let specs = specs_from_store(&s);
    assert_eq!(specs.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["WASMA", "WASMB"]);
    assert!(specs[0].tools.contains("echo:candidates") && specs[0].expect_wasm_sha256.is_some());
    for b in backends() {
        let packs = WasmPacks::from_store(&s, b, None, 2);
        assert!(packs.wait_ready(Duration::from_secs(60)), "{b:?}: {:?}", packs.failures());
        let a = packs.pack("WASMA").unwrap_or_else(|| panic!("WASMA"));
        assert_eq!(a.run("echo", r#"{"x": 1}"#), r#"{"x": 1}"#, "{b:?}");
        assert_eq!(a.run("cats", "{}"), r#"{"n":2}"#, "{b:?}: 선언한 카탈로그 둘을 팩 폴더에서 올렸다");
        let t = packs.pack("WASMB").unwrap_or_else(|| panic!("WASMB"));
        assert_eq!(code_of(&t.run("trap", "{}")), "pack_trap", "{b:?}: 다른 팩의 도구는 그 팩에서");
    }
}

#[test]
fn per_pack_limits_data_globs_and_the_big_stack_thread_come_from_pack_json() {
    let s = store("limits");
    add(&s, "WASMG-s1.odpack");
    let spec = specs_from_store(&s).pop().unwrap_or_else(|| panic!("명세 없음"));
    assert_eq!((spec.limits.max_fuel, spec.limits.max_call_depth, spec.call_stack), (Some(1_000_000), Some(50), Some(2048 << 10)));
    assert_eq!(spec.data_globs, ["cat/*.json"]);
    for b in backends() {
        let pack = WasmPack::load(&spec, b, b.limits(), 1).unwrap_or_else(|e| panic!("{b:?}: {e}"));
        assert_eq!(pack.run("echo", r#"[1]"#), "[1]", "{b:?}: 큰 스택 스레드 위에서도 돈다");
        // 선언한 카탈로그 둘 + 글로브(`cat/*.json`)가 펼친 파일 둘(이름은 글로브 폴더를 붙인 상대 경로)
        assert_eq!(pack.run("cats", "{}"), r#"{"n":4}"#, "{b:?}");
        let out = pack.run("loop", "{}");
        assert_eq!(code_of(&out), "pack_fuel_limit", "{b:?}: 팩별 연료 상한(기본보다 작음)이 걸렸다: {out}");
    }
}

#[test]
fn a_wasm_changed_after_install_is_refused_at_start() {
    let s = store("swap");
    add(&s, "WASMA-s1.odpack");
    let scanned = s.scan(&Manifest::wasm_host());
    let spec: PackSpec = spec_of(&scanned[0]).unwrap_or_else(|| panic!("명세 없음"));
    // 서명·files 대조(scan) 뒤 읽기 전에 파일이 바뀌었다 — 서명한 wasm.sha256 과 달라 시작하지 않는다.
    let mut bytes = fs::read(&spec.wasm).unwrap_or_default();
    bytes.extend_from_slice(b"\0");
    assert!(fs::write(&spec.wasm, bytes).is_ok());
    let why = WasmPack::read_files(&spec).err().unwrap_or_default();
    assert!(why.contains("손상") && why.contains("pack.wasm"), "{why}"); // M8-R1 A1: 읽을 때 files 대조가 먼저 막는다(서명한 wasm.sha256 대조는 뒤의 두 번째 줄)
}

#[test]
fn no_installed_packs_means_an_empty_set() {
    let s = store("empty");
    assert!(specs_from_store(&s).is_empty());
    let packs = WasmPacks::from_store(&s, Backend::preferred(), None, 1);
    assert!(packs.wait_ready(Duration::from_secs(1)) && packs.failures().is_empty());
}

// ---- M8-R1 A1: 읽는 시점에 서명된 files 와 대조한다 ----

fn installed_spec(name: &str, file: &str) -> (PackStore, PackSpec) {
    let s = store(name);
    add(&s, file);
    let scanned = s.scan(&Manifest::wasm_host());
    let spec = spec_of(&scanned[0]).unwrap_or_else(|| panic!("명세 없음"));
    (s, spec)
}

#[test]
fn a_catalog_changed_after_scan_is_damaged_when_read() {
    let (_s, spec) = installed_spec("a1-catalog", "WASMA-s1.odpack");
    let file = spec.catalog_dir.join("CAT_A.json");
    assert_eq!(fs::read(&file).map(|b| b.len()).unwrap_or(0), 2);
    assert!(fs::write(&file, "[]").is_ok(), "같은 크기, 다른 내용");
    let why = WasmPack::read_files(&spec).err().unwrap_or_default();
    assert!(why.contains("손상") && why.contains("CAT_A.json"), "scan 뒤 바뀐 카탈로그를 그대로 올리면 안 된다: {why:?}");
    assert!(!why.contains(spec.catalog_dir.to_string_lossy().as_ref()), "절대 경로를 오류 글에 싣지 않는다: {why}");
}

#[test]
fn globs_expand_over_the_signed_file_list_not_the_folder() {
    let (_s, spec) = installed_spec("a1-glob", "WASMG-s1.odpack");
    // 서명된 목록에 없는 새 파일을 글로브 폴더에 더한다 — 폴더를 다시 나열하면 이 파일이 팩에 올라간다.
    assert!(fs::write(spec.data_root.join("cat/extra.json"), "[]").is_ok());
    let pack = WasmPack::load(&spec, Backend::preferred(), Backend::preferred().limits(), 1).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(pack.run("cats", "{}"), r#"{"n":4}"#, "목록에 없는 extra.json 은 올리지 않는다(선언한 둘 + 글로브가 펼친 서명된 둘)");
    // 서명된 글로브 파일이 바뀌면 손상
    assert!(fs::write(spec.data_root.join("cat/CAT_A.json"), "[]").is_ok());
    assert!(WasmPack::read_files(&spec).err().is_some_and(|e| e.contains("손상")));
}

#[test]
fn a_tool_json_changed_after_scan_makes_the_pack_damaged_in_the_catalog() {
    use pad_core::SelectorEngine;
    let s = store("a1-toolspec");
    add(&s, "WASMA-s1.odpack");
    let scanned = s.scan(&Manifest::wasm_host());
    let tool_json = scanned[0].dir.join("data/tools/echo/tool.json");
    let before = pad_sel::bound::PackCatalog::from_packs(&scanned);
    assert!(before.tool("echo").is_some(), "바뀌기 전에는 도구가 보인다");
    let mut text = fs::read(&tool_json).unwrap_or_default();
    let last = text.len() - 1;
    text[last] = b' ';
    assert!(fs::write(&tool_json, text).is_ok());
    let after = pad_sel::bound::PackCatalog::from_packs(&scanned);
    assert!(after.tool("echo").is_none(), "서명된 files 와 다른 tool.json 은 읽지 않는다");
    assert!(after.calc("echo", "{}").err().is_some_and(|e| e.contains("손상") && e.contains("WASMA")), "{:?}", after.calc("echo", "{}"));
}
