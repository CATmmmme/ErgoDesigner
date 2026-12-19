//! WASM 내보내기 — ABI v1 껍데기는 `pack-core` 의 `export_pack!` 이 만든다(표는 `pack_core::abi`). `wasm32` 에서만 빌드된다(`lib.rs`).

pack_core::export_pack!(crate::Pack);
