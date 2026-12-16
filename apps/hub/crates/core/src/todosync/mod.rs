//! 할 일 동기화(R0688) — 할 일 자료 폴더(`data/todo`)를 동기화 서버(`ergo-note-server` 를 허브 자료 폴더·포트로 한 벌 더 띄운 것)와 맞춘다.
//! 같은 할 일이 PC 두 대, 또는 PC 와 폰에서 보이게 한다. 서버는 암호문만 안다(종단간 암호, 노트 동기화와 같은 계약 — crypto.rs 머리말).
//! 설계는 `docs/설계도.md` '할 일 동기화'. 모듈: `area`(영역 트레이트·켠 영역 묶음, R0726 4a) · `hubarea`(디자이너 동기화의 `hub/` 영역 — 할 일 + 설정 섹션, 4b) · `designer`(껍데기가 쓰는 연결·맞춤·스위치·옛 동기화 끄기 한 벌) · `crypto`(복사본) · `http`(주소 규칙·요청) · `layout`(동기화할 파일) · `merge`(JSON 3자 합치기) · `pace`(자동 동기화의 걸음) · `state`(이 기기 상태) · `engine`(맞추기 한 번).

pub mod area;
pub mod crypto;
pub mod designer;
pub mod engine;
pub mod http;
pub mod hubarea;
pub mod layout;
pub mod merge;
pub mod padarea;
pub mod pace;
pub mod settingsarea;
pub mod state;

use std::fmt;

pub use area::{base_mark_matches, base_mark_of, is_base_mark, Area, Merge, Spec, Unreadable, BASE_MARK_KEY};
pub use engine::{clean_name, update_config, confirm_deletes, confirm_deletes_with, connect, connect_mode, connect_with, disconnect, set_auto, status, status_with, sync_once, sync_once_with, ConflictInfo, Report, Status, VaultMode};
pub use state::{Config, Env, Last};

/// 이 PC 의 동기화 환경(자료 폴더 = 할 일 기본 자리, 상태 폴더 = `local_root()/todo_sync`) — 앱의 명령(`crates/hub-plugin/src/sync.rs`)과 같다
pub fn app_env() -> Env {
    Env::new(crate::tools::todo::store::default_data_dir(), crate::paths::local_root().join("todo_sync"))
}

/// 디자이너(껍데기)의 동기화 상태 폴더 — `config.json`·`secret.json`·`state.json`·`last.json`·`conflicts/`(R0739 4b, `docs/연동.md` 5.1).
/// 규칙은 껍데기 `shell/src/update.rs` 의 `state_dir()` + `sync` 와 같다(`ERGODESIGNER_STATE_DIR` > 윈도 `LOCALAPPDATA` / 그 밖 `XDG_STATE_HOME` 또는 `~/.local/state` + `ErgoDesigner`) — 껍데기 시험이 두 값이 같음을 대조한다.
/// 단독 허브는 여기 `config.json` 이 있으면 자기 동기화를 돌리지 않는다(같은 자료 폴더에서 엔진 둘이 돌지 않게).
pub fn designer_sync_dir() -> std::path::PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    env("ERGODESIGNER_STATE_DIR")
        .unwrap_or_else(|| {
            let base = if cfg!(windows) { env("LOCALAPPDATA") } else { env("XDG_STATE_HOME").or_else(|| env("HOME").map(|h| h.join(".local").join("state"))) };
            base.unwrap_or_else(std::env::temp_dir).join("ErgoDesigner")
        })
        .join("sync")
}

/// 디자이너가 이 PC 의 동기화를 맡고 있나 — 설정 파일이 있으면 그렇다
pub fn designer_sync_active() -> bool {
    designer_sync_dir().join("config.json").is_file()
}

/// 앱이 메모를 **영구 삭제**했을 때 부른다(`tools/todo/api/memo.rs`) — 앱이 스스로 지운 것은 동기화의 '한꺼번에 사라짐' 검사가 세지 않게 표시한다.
/// 동기화에 연결하지 않은 기기에서는 아무것도 하지 않는다.
pub fn note_memo_purged(id: &str) {
    note_memo_purged_at(id, &app_env(), &designer_sync_dir());
}

/// [`note_memo_purged`] 의 자리 지정판 — 옛 허브 동기화 상태 폴더는 경로 그대로, **디자이너 상태 폴더는 `hub/` 앞머리를 붙여** 적는다(디자이너 엔진은 선 위 경로로 대조한다).
/// 각 폴더는 `config.json` 이 있을 때만 받으니 연결한 쪽에만 쌓인다(디자이너가 맡으면 옛 연결은 지워져 있다).
pub fn note_memo_purged_at(id: &str, old: &Env, designer_state: &std::path::Path) {
    let rel = format!("{}/{id}.json", crate::tools::todo::notes::DATA_REL);
    old.note_purged(&rel);
    Env::new(std::path::PathBuf::new(), designer_state).note_purged(&format!("{}{rel}", hubarea::PREFIX));
}

/// 오류 갈래 — 화면이 안내 글을 고르는 데 쓴다
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrKind {
    /// 서버에 닿지 못했다(서버 꺼짐·주소·네트워크)
    Offline,
    /// 기기 등록이 없거나 코드가 틀렸다
    Auth,
    /// 볼트 암호가 틀렸다
    Password,
    /// 서버가 쓸 수 없는 답을 했다
    Server,
    /// 서버에 있는 항목 하나가 손상됐다(풀기·표식·모양) — 그 항목만 건너뛴다
    Data,
    /// 이 PC 의 파일·상태 문제
    Local,
    /// 설정이 잘못됐다(주소·빈 암호·연결 안 됨)
    Config,
    /// 이미 다른 동기화가 돌고 있다
    Busy,
    /// 할 일 자료 폴더가 연결할 때의 폴더와 다르다 — 아무것도 올리지·지우지·받지 않고 멈춘다
    Folder,
    /// 한 갈래의 파일이 한꺼번에 사라져 지우지 않고 멈췄다 — 사용자가 확인하면 한 번 풀린다
    MassDelete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncError {
    pub kind: ErrKind,
    pub msg: String,
}

impl SyncError {
    pub fn new(kind: ErrKind, msg: impl Into<String>) -> SyncError {
        SyncError { kind, msg: msg.into() }
    }
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

impl std::error::Error for SyncError {}

#[cfg(test)]
mod tests;
