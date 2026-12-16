//! 파이썬 엔진 대조 시험 공용 준비(기능 `py-oracle` 일 때만 있다 — 기본 빌드에는 파이썬 선정기 길이 없다). 나눈 엔진(팩이 빠진 엔진)에서는 `PAD_PACKS_DIR` 로 팩을 넣어 둔 폴더를 준다.
#![cfg(feature = "py-oracle")]
#![allow(dead_code)] // 시험 파일마다 쓰는 도우미가 다르다
use pad_app::BoundSelector;
use pad_sel::{Selector, pack::PackStore};
use std::{path::Path, sync::Arc};

/// 팩 폴더: 환경변수 `PAD_PACKS_DIR`(`<이름>/pack.json` 꼴 폴더가 든 곳, 옆에 믿는 키 `trusted_keys.json`). 우리 키로 서명했거나 믿는 키여야 한다.
fn packs() -> Option<PackStore> {
    std::env::var_os("PAD_PACKS_DIR").map(|p| PackStore::new(Path::new(&p)))
}

/// `Selector::configure` + 팩 폴더(환경변수가 있을 때). 나눈 엔진에서 골든 237 같은 시험이 unsupported 로 빠지지 않게 한다.
pub fn configure(selector: &Selector, engine_dir: &Path, log_dir: &Path) {
    selector.configure(engine_dir, log_dir);
    if let Some(store) = packs() {
        selector.set_packs(store);
    }
}

/// `configure` 에 준 엔진·팩 폴더를 읽는 `BoundSelector`.
pub fn bound(selector: &Arc<Selector>, engine_dir: &Path) -> BoundSelector {
    match packs() {
        Some(store) => BoundSelector::with_packs(selector.clone(), engine_dir.into(), store),
        None => BoundSelector::new(selector.clone(), engine_dir.into()),
    }
}
