//! 설치된 팩의 주인(M8-S8): 팩 폴더(`PackStore`)의 가져오기·목록·지우기와, 지금 정상 팩으로 만든 엔진.
//! 파이썬 보조가 없으므로 옛 `Selector` 의 '보조 끄기' 단계는 없다 — 바뀔 때마다 대조 결과 캐시를 비우고, 호출자(앱)가 새 엔진을 문서에 다시 건다([`PackSet::engine`]).
//! 서명·`files`·`pack_api` 대조는 [`PackStore`] 가 호스트 목록([`Manifest::wasm_host`])으로 한다.
use crate::bound::PackCatalog;
use crate::pack::{BatchConsent, BatchPrep, BatchReady, BatchRun, Consent, Hold, Installed, LoadedPack, PackError, PackInfo, PackStore, Stage};
use crate::wasm::{Backend, WasmPacks, WasmRouted};
use crate::Manifest;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// 팩 카탈로그로 도구를 알리고 wasm 으로 계산하는 엔진.
pub type PackEngine = WasmRouted<PackCatalog>;

pub struct PackSet {
    store: PackStore,
    backend: Backend,
    /// 대조 결과 캐시(서명·files 해시를 다시 읽지 않게). 설치·지우기·`reload` 때 비운다.
    scanned: Mutex<Option<Arc<Vec<LoadedPack>>>>,
}

impl PackSet {
    /// 팩 폴더를 정한다. 폴더를 치우지는 않는다 — 앱과 콘솔(`pad-cli`)이 같은 폴더를 함께 쓰므로, 여는 쪽이 남의 진행 중인 설치(`.staging-*`·`.old-*`)를 지우거나 되돌리면 안 된다(M8-R1 B3).
    /// 멈춘 설치의 흔적 정리는 폴더의 주인(앱)이 시작 때 [`PackSet::sweep_leftovers`] 로 한다. 실행기는 기능에 따른 기본(wasmtime).
    pub fn new(store: PackStore) -> Self {
        Self::with_backend(store, Backend::preferred())
    }

    pub fn with_backend(store: PackStore, backend: Backend) -> Self {
        Self { store, backend, scanned: Mutex::new(None) }
    }

    /// 시작 정리(`PackStore::cleanup`: `.staging-*`·`.del-*` 지움, `.old-*` 되돌림 또는 지움 + `sweep_replaced`: 정상 팩이 대신하는 옛 팩 폴더 지움). 팩을 가져오고 지우는 주인(앱 — 하나만 뜬다)만 시작 때 한 번 부른다.
    /// 읽기만 하는 쪽(콘솔)이 부르면 앱이 설치하는 중의 임시 폴더를 지울 수 있다.
    pub fn sweep_leftovers(&self) {
        self.store.cleanup();
        self.store.sweep_replaced(&Manifest::wasm_host()); // 팩이 팩을 대신하다 멈춘 흔적(R0716 ①-B)
        self.reload();
    }

    pub fn store(&self) -> &PackStore {
        &self.store
    }

    fn cache(&self) -> MutexGuard<'_, Option<Arc<Vec<LoadedPack>>>> {
        self.scanned.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 설치된 팩 전부를 서명·files 까지 대조한 결과(설치·지우기·`reload` 전까지 캐시).
    pub fn scan(&self) -> Arc<Vec<LoadedPack>> {
        self.cache().get_or_insert_with(|| Arc::new(self.store.scan(&Manifest::wasm_host()))).clone()
    }

    /// 대조 결과 캐시를 비운다(다음 `scan` 이 파일을 다시 읽는다).
    pub fn reload(&self) {
        *self.cache() = None;
    }

    /// 설치된 팩 목록. 사용자가 보는 목록이라 파일을 다시 읽어 대조한다(폴더를 손으로 고친 것도 바로 보인다) — 캐시도 이 결과로 바꾼다.
    pub fn packs(&self) -> Vec<PackInfo> {
        self.reload();
        self.scan().iter().map(LoadedPack::info).collect()
    }

    /// 지금 팩 폴더의 정상 팩으로 만든 엔진. 팩마다 컴파일을 뒤 스레드에서 시작한다(기다리지 않는다).
    /// shortcut: 팩을 넣거나 지울 때마다 모든 팩을 다시 컴파일한다(약 1 s·팩), 컴파일 캐시는 쓰지 않는다 — 거슬리면 이름·wasm 지문이 같은 팩의 칸을 이어 쓴다.
    pub fn engine(&self) -> PackEngine {
        let scanned = self.scan();
        WasmRouted::with_packs(PackCatalog::from_packs(&scanned), Some(WasmPacks::from_loaded(&scanned, self.backend, None)))
    }

    /// 팩 가져오기: 확인·풀기는 잠금 밖에서(오래 걸려도 계산을 막지 않는다), 바꿔 끼우기만 잠금 안에서 한다.
    /// 사용자 확인이 필요하면 `Err(Hold)` — 확인을 `Consent` 에 담아 다시 부른다.
    pub fn install_pack(&self, odpack: &Path, consent: Consent) -> Result<Result<Installed, Hold>, PackError> {
        let staged = match self.store.stage(odpack, &Manifest::wasm_host(), consent)? {
            Stage::Ready(staged) => staged,
            Stage::Hold(hold) => return Ok(Err(hold)),
        };
        let mut cache = self.cache();
        *cache = None;
        staged.commit() // 설치 상태는 이 잠금 안에서 다시 판단한다(풀기 사이에 다른 설치가 있었을 수 있다)
    }

    /// 이름으로 팩 지우기(경로는 받지 않는다).
    pub fn remove_pack(&self, name: &str) -> Result<(), PackError> {
        let mut cache = self.cache();
        *cache = None;
        self.store.remove(name)
    }

    /// 팩 여러 개 가져오기 1단계: 파일마다 확인하고 풀어 둔다(잠금 밖 — 오래 걸려도 계산을 막지 않는다). 사용자 확인이 필요하면 `Ask`(바꾼 것 없음).
    pub fn batch_stage(&self, odpacks: &[PathBuf], consent: &BatchConsent) -> Result<BatchPrep, PackError> {
        self.store.batch_stage(odpacks, &Manifest::wasm_host(), consent)
    }

    /// 2단계: 이름 바꾸기로 한꺼번에 넣는다(설치 상태는 이 잠금 안에서 다시 판단한다). 틀어지면 넣기 전으로 되돌린다.
    pub fn batch_commit(&self, ready: BatchReady) -> Result<BatchRun, PackError> {
        let mut cache = self.cache();
        *cache = None;
        ready.commit()
    }

    /// 이름들로 팩을 한 번에 지운다(하나라도 없으면 아무것도 지우지 않는다).
    pub fn remove_packs(&self, names: &[String]) -> Result<(), PackError> {
        let mut cache = self.cache();
        *cache = None;
        self.store.remove_many(names)
    }
}
