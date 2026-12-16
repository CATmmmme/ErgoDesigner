//! 볼트 복사 기록(`<볼트>/.ergo/migrated.json`)과 폴더 같음 — 순수(tauri 없음). 데스크톱 `vault.rs`·`vault_settings.rs` 와 폰 `phone.rs` 가 한 벌을 쓴다(R0739 4e — 폰이 볼트 원본 설정을 읽으려고 `vault.rs` 에서 옮겨 옴. 동작은 그대로).
use serde_json::{Map, Value};
use std::{
    fs,
    path::{Path, PathBuf},
};

/// 볼트 안 앱 자료 폴더 이름 — 노트가 빼는 이름과 같다(`apps/note` 의 `.ergo` 다섯 자리)
pub const ERGO_DIR: &str = ".ergo";
pub const RECORD: &str = "migrated.json";

pub fn record_path(vault: &Path) -> PathBuf {
    vault.join(ERGO_DIR).join(RECORD)
}

/// 복사 기록 — 동기화 엔진의 `settings/` 영역이 같은 함수로 읽는다(R0746 나5, 없음과 모름을 가르는 규칙이 한 벌)
pub use drawbom_core::todosync::settingsarea::try_read_record;

/// 보여 주기용 — 모르면 빈 기록(쓰는 길은 [`try_read_record`] 를 쓴다)
pub fn read_record(vault: &Path) -> Map<String, Value> {
    try_read_record(vault).unwrap_or_default()
}

/// 기록을 쓰는 길은 동기화 엔진(엔진이 만든 설정 파일의 기록)과 한 벌이다(R0746 나5 결함 찾기 1회차) — 같은 잠금으로 서로의 줄을 지우지 않는다
#[allow(unused_imports)] // 폰은 데스크톱 `vault.rs` 가 쓰는 것(`write_record` 등)을 쓰지 않는다
pub use drawbom_core::todosync::settingsarea::{record_import, record_put, unix_now, write_record, FROM_SYNC, RECORD_LOCK};

/// 같은 폴더인가 — 있으면 실제 경로로, 없으면 끝 구분자를 뗀 글자로(윈도는 대소문자 무시)
pub fn same_path(a: &Path, b: &Path) -> bool {
    if let (Ok(x), Ok(y)) = (fs::canonicalize(a), fs::canonicalize(b)) {
        return x == y;
    }
    let norm = |p: &Path| {
        let s = p.to_string_lossy().trim_end_matches(['/', '\\']).to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    norm(a) == norm(b)
}
