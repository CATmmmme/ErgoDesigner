//! 설치된 팩(`.odpack` 으로 가져온 폴더) → wasm 실행 명세(M8-S3, R0647). 개발 설정(`dev.rs` 의 `wasm-packs.json`)과 같은 `PackSpec` 으로 줄여 같은 실행기가 돈다.
//!
//! 팩 폴더 `<이름>/` 안: `pack.json`·`pack.json.minisig`·`app/pack.wasm`·`app/<자료·카탈로그>`·`data/tools/<도구>/tool.json`. 서명·`files` 대조·겹침 검사는 `PackStore::scan` 이 하고,
//! 정상(`PackState::Ok`) 팩 중 `wasm` 절이 있는 것만 여기서 명세가 된다 — 옛 형식(파이썬) 팩은 `Incompatible` 로 남아 목록에 '엔진과 맞지 않음' 으로 보이고 실행에는 안 들어간다.
use super::route::pool_size;
use super::{Backend, Limits, PackSpec, WasmPacks};
use crate::Manifest;
use crate::listed::Listed;
use crate::pack::{LoadedPack, PackStore};
use crate::wasm_decl::PACK_WASM_PATH;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

/// 정상 wasm 팩 하나의 명세. 읽을 파일은 모두 팩 폴더의 `app/` 아래다(`data_root` = `app/`).
pub fn spec_of(pack: &LoadedPack) -> Option<PackSpec> {
    let meta = pack.meta.as_ref().filter(|_| pack.is_ok())?;
    let wasm = meta.wasm.as_ref()?;
    let app = pack.dir.join("app");
    Some(PackSpec {
        name: meta.name.clone(),
        wasm: pack.dir.join(PACK_WASM_PATH),
        catalog_dir: wasm.catalog_dir.as_ref().map_or_else(PathBuf::new, |d| app.join(d)),
        catalogs: wasm.catalogs.clone(),
        tools: wasm.calls.iter().cloned().collect::<BTreeSet<_>>(),
        data_root: app,
        data_globs: wasm.data_globs.clone(),
        limits: wasm.limits,
        tool_fuel: wasm.tool_fuel.clone(),
        call_stack: wasm.call_stack_kib.map(|k| (k as usize) << 10),
        expect_wasm_sha256: Some(wasm.sha256.clone()),
        listed: Some(Listed::new(pack.dir.clone(), &meta.files)),
    })
}

/// 팩 폴더를 다시 대조(`scan`)해 정상 wasm 팩의 명세를 이름 순으로 돌려준다.
pub fn specs_from_store(store: &PackStore) -> Vec<PackSpec> {
    store.scan(&Manifest::wasm_host()).iter().filter_map(spec_of).collect()
}

impl WasmPacks {
    /// 팩 폴더의 정상 wasm 팩마다 시작 스레드를 띄운다(기다리지 않는다). 설치된 팩이 없으면 빈 모음 — 길잡이는 모두 안쪽 엔진으로 간다.
    pub fn from_store(store: &PackStore, backend: Backend, limits: Option<Limits>, max_instances: usize) -> Arc<WasmPacks> {
        WasmPacks::start(specs_from_store(store), backend, limits, max_instances)
    }
}

impl WasmPacks {
    /// 이미 대조한 팩 목록(`PackStore::scan` 결과)에서 정상 wasm 팩마다 시작 스레드를 띄운다 — 풀 크기는 코어 수에 맞춘 기본값(앱·콘솔이 쓴다).
    pub fn from_loaded(packs: &[LoadedPack], backend: Backend, limits: Option<Limits>) -> Arc<WasmPacks> {
        WasmPacks::start(packs.iter().filter_map(spec_of).collect(), backend, limits, pool_size())
    }
}
