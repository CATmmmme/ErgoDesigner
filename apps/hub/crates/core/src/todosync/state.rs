//! 이 기기의 동기화 상태 — 모두 `state_dir`(= `paths::local_root()/todo_sync`, 이 PC 에만 있고 `ERGOHUB_USER_DIR`·공유 폴더와 무관)에 둔다.
//! 할 일 자료 폴더(`data/todo`)에는 표식 파일 하나밖에 더하지 않는다(위) — 폴더 모양·옛 판과의 호환을 그대로 둔다.
//!
//! - `config.json`: 서버 주소·자동 동기화 켬/끔·기기 이름 (비밀 아님)
//! - `secret.json`: 기기 키(`X-Device-Key`)와 볼트 열쇠 64바이트(암호 자체가 아니다 — 암호는 어디에도 저장하지 않는다). 유닉스는 0600 으로 쓴다.
//!   shortcut: 윈도는 `%LOCALAPPDATA%` 의 사용자 폴더 권한에 맡긴다(DPAPI 암호화 없음) — 같은 사용자 계정의 다른 프로그램은 읽을 수 있다, 필요하면 DPAPI 로 올린다
//! - `state.json`: 마지막으로 맞춘 곳의 커서와 파일별 (서버 id·판·내용 표식·그때 내용). 그때 내용이 3자 합치기의 기준이다. 바뀐 것이 없으면 다시 쓰지 않는다.
//! - `last.json`: 마지막 동기화 결과(시각·성공 여부·오류·보고) — 주기마다 바뀌는 작은 파일
//!   파일이 있는데 읽지 못하면 오류로 멈춘다 — 빈 상태로 보면 모든 파일이 "처음 보는 것"이 되어 충돌 사본이 쏟아진다.
//! - `conflicts/`: 사본으로 만들 수 없는 파일(보드 설정 등)의 진 쪽 내용
//!
//! 할 일 자료 폴더에는 표식 파일 하나(`FOLDER_MARK`, 무작위 id — 연결할 때 이미 있으면 그 id 를 따르고 없을 때만 새로 만든다)만 두고, 같은 id 를 `state.json` 의 `folder` 에 적는다. 동기화마다 둘을 대조해 다르면 멈춘다 —
//! 상태 폴더는 `local_root()/todo_sync` 로 고정인데 자료 폴더는 바뀔 수 있어서다(저장 위치가 안 닿아 기본 자리로 돌아감·'옮기기' 뒤 남은 옛 사본·시연판).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tools::todo::fsio;

use super::crypto::{b64_decode, b64_encode, Keys};
use super::{ErrKind, SyncError};

/// 연결할 때 할 일 자료 폴더에 쓰는 표식 파일 이름(무작위 id 한 줄). 동기화 흰 목록 밖이라 올라가지 않는다. 연결할 때 이미 있으면 덮어쓰지 않고(같은 폴더를 쓰는 다른 PC), 연결 끊기도 지우지 않는다. 저장 위치 '옮기기'는 이 파일을 새 폴더로 **옮기고**(`migrate::location`), 설정 내보내기·가져오기는 싣지도 쓰지도 않는다.
pub const FOLDER_MARK: &str = ".todo_sync_folder_id";

/// 앱이 영구 삭제한 메모 경로 목록(상태 폴더, JSON 배열). 연결한 기기에서만 쌓이고 동기화가 끝나면 비운다
const PURGED_FILE: &str = "purged.json";
/// 동기화가 오래 멈춘 채 영구 삭제만 쌓여도 파일이 끝없이 커지지 않게
const PURGED_MAX: usize = 10_000;

fn read_purged(file: &Path) -> BTreeSet<String> {
    fs::read(file).ok().and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok()).map(|v| v.into_iter().collect()).unwrap_or_default()
}

#[derive(Clone, Debug)]
pub struct Env {
    /// 할 일 자료 폴더(`data/todo`)
    pub data_dir: PathBuf,
    pub state_dir: PathBuf,
}

impl Env {
    pub fn new(data_dir: impl Into<PathBuf>, state_dir: impl Into<PathBuf>) -> Env {
        Env { data_dir: data_dir.into(), state_dir: state_dir.into() }
    }
    fn file(&self, name: &str) -> PathBuf {
        self.state_dir.join(name)
    }
    pub fn conflicts_dir(&self) -> PathBuf {
        self.file("conflicts")
    }

    /// 자료 폴더의 표식 id(없거나 읽지 못하면 None)
    pub fn read_folder_mark(&self) -> Option<String> {
        self.read_folder_mark_in(&self.data_dir)
    }

    /// 영역의 자료 폴더(`Area::folder`)에서 읽는다
    pub fn read_folder_mark_in(&self, dir: &Path) -> Option<String> {
        let t = fs::read_to_string(dir.join(FOLDER_MARK)).ok()?;
        let t = t.trim();
        (!t.is_empty()).then(|| t.to_string())
    }

    /// 앱이 메모를 영구 삭제했다고 적어 둔다(경로 한 줄) — 동기화의 '한꺼번에 사라짐' 검사가 이것은 사라짐으로 세지 않는다.
    /// 동기화에 연결하지 않은 기기(설정 파일 없음)에는 아무것도 쌓지 않는다. 쓰지 못해도 영구 삭제를 막지 않는다(표시일 뿐 — 최악은 한 번 더 멈춰 사용자가 확인하는 것).
    pub fn note_purged(&self, path: &str) {
        if !self.file("config.json").is_file() {
            return;
        }
        let file = self.file(PURGED_FILE);
        let Ok(_l) = fsio::lock(&file) else { return };
        let mut set = read_purged(&file);
        if set.len() < PURGED_MAX {
            set.insert(path.to_string());
            let _ = write_atomic(&file, serde_json::to_string(&set).unwrap_or_default().as_bytes(), false);
        }
    }

    /// 앱이 지웠다고 적어 둔 경로들(없거나 읽지 못하면 비어 있다)
    pub fn load_purged(&self) -> BTreeSet<String> {
        read_purged(&self.file(PURGED_FILE))
    }

    /// 처리한 표시를 목록에서 뺀다(그사이 더해진 것은 남긴다). 다 비면 파일을 지운다
    pub fn drop_purged(&self, done: &BTreeSet<String>) {
        if done.is_empty() {
            return;
        }
        let file = self.file(PURGED_FILE);
        let Ok(_l) = fsio::lock(&file) else { return };
        let left: BTreeSet<String> = read_purged(&file).difference(done).cloned().collect();
        if left.is_empty() {
            let _ = fs::remove_file(&file);
        } else {
            let _ = write_atomic(&file, serde_json::to_string(&left).unwrap_or_default().as_bytes(), false);
        }
    }

    pub fn write_folder_mark(&self, id: &str) -> Result<(), SyncError> {
        self.write_folder_mark_in(&self.data_dir, id)
    }

    pub fn write_folder_mark_in(&self, dir: &Path, id: &str) -> Result<(), SyncError> {
        write_atomic(&dir.join(FOLDER_MARK), format!("{id}\n").as_bytes(), false)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Config {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub name: String,
    /// 호출한 쪽(디자이너 껍데기)이 같은 파일에 더 적는 칸(영역 스위치 등) — 엔진은 뜻을 모르고 그대로 보존한다(`set_auto` 가 설정을 다시 쓸 때 지우지 않게)
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, Value>,
}

pub struct Secret {
    pub device_id: String,
    pub device_key: String,
    pub keys: Keys,
}

#[derive(Serialize, Deserialize)]
struct SecretFile {
    device_id: String,
    device_key: String,
    /// 열쇠 64바이트(base64)
    keys: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rec {
    pub id: String,
    pub version: i64,
    pub hmac: String,
    /// 마지막으로 맞춘 내용(기기마다 다른 값을 뺀 모양)
    pub base: Value,
    /// 그 내용이 이 PC 에 있을 때 파일의 지문(`Area::stamp` — 크기·수정 시각). 같으면 엔진이 파일을 다시 읽지 않는다. 지문을 쓰는 영역(패드)만 적힌다
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stamp: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    /// 연결할 때 자료 폴더에 쓴 표식 id — 비었거나 폴더의 표식과 다르면 동기화는 멈춘다
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub cursor: i64,
    #[serde(default)]
    pub files: BTreeMap<String, Rec>,
    /// 이 기준을 만들 때 켜 있던 영역 앞머리(정렬) — 켬/끔이 바뀌면 커서를 0 으로 돌려 처음부터 견준다(`area::Spec::reconcile`).
    /// 없음 = 옛 꼴(허브 할 일 하나, 앞머리 없음) — 그래서 옛 판이 쓴 `state.json` 과 바이트까지 같다
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub areas: Option<Vec<String>>,
    /// 처음 맞춤에서 서버의 묘비(영구 삭제)를 따르려다 못 따르고 미룬 경로(열려 있음·휴지통으로 못 옮김 — R0739 4d 2회차) —
    /// 다음 맞춤도 이 경로는 묘비를 먼저 따른다(그 사이 '처음'이 아니게 돼도 올려서 되살리지 않는다). 비면 쓰지 않는다
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub tomb_pending: BTreeSet<String>,
    /// 마지막 결과 — 매 주기 바뀌는 값이라 `state.json` 에 넣지 않고 작은 `last.json` 으로 따로 둔다(바뀐 것이 없을 때 큰 상태 파일을 다시 쓰지 않으려고, 검토 13)
    #[serde(skip)]
    pub last: Option<Last>,
}

/// 마지막 동기화 결과(화면 표시용)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Last {
    /// 끝난 시각(밀리초)
    pub at: i64,
    pub ok: bool,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub report: Value,
    /// 멈춤 갈래(화면이 풀 길을 고른다): "" · "folder" · "mass_delete"
    #[serde(default)]
    pub halt: String,
}

fn local(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Local, msg)
}

/// 같은 폴더 임시 파일 → 바꿔 끼우기. `private` 이면 유닉스에서 0600 으로 만든다(만드는 순간부터)
pub fn write_atomic(path: &Path, bytes: &[u8], private: bool) -> Result<(), SyncError> {
    let dir = path.parent().ok_or_else(|| local("저장 자리를 알 수 없어요"))?;
    fs::create_dir_all(dir).map_err(|e| local(format!("상태 폴더를 만들지 못했어요: {e}")))?;
    crate::settings::atomic_write_bytes(path, bytes, private).map_err(|e| local(format!("상태를 저장하지 못했어요({}): {e}", path.display())))
}

fn read_opt(path: &Path) -> Result<Option<Vec<u8>>, SyncError> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(local(format!("상태 파일을 읽지 못했어요({}): {e}", path.display()))),
    }
}

impl Env {
    pub fn load_config(&self) -> Result<Option<Config>, SyncError> {
        match read_opt(&self.file("config.json"))? {
            None => Ok(None),
            Some(b) => serde_json::from_slice(&b).map(Some).map_err(|_| local("동기화 설정 파일이 망가졌어요. 설정에서 연결을 끊고 다시 연결해 주세요.")),
        }
    }

    pub fn save_config(&self, c: &Config) -> Result<(), SyncError> {
        write_atomic(&self.file("config.json"), serde_json::to_string_pretty(c).unwrap_or_default().as_bytes(), false)
    }

    pub fn load_secret(&self) -> Result<Option<Secret>, SyncError> {
        let Some(b) = read_opt(&self.file("secret.json"))? else { return Ok(None) };
        let bad = || local("동기화 열쇠 파일이 망가졌어요. 설정에서 연결을 끊고 다시 연결해 주세요.");
        let f: SecretFile = serde_json::from_slice(&b).map_err(|_| bad())?;
        let keys = b64_decode(&f.keys).and_then(|k| Keys::from_bytes(&k)).ok_or_else(bad)?;
        Ok(Some(Secret { device_id: f.device_id, device_key: f.device_key, keys }))
    }

    pub fn save_secret(&self, s: &Secret) -> Result<(), SyncError> {
        let f = SecretFile { device_id: s.device_id.clone(), device_key: s.device_key.clone(), keys: b64_encode(&s.keys.to_bytes()[..]) };
        let text = zeroize::Zeroizing::new(serde_json::to_string(&f).unwrap_or_default());
        write_atomic(&self.file("secret.json"), text.as_bytes(), true)
    }

    pub fn load_state(&self) -> Result<State, SyncError> {
        let mut st: State = match read_opt(&self.file("state.json"))? {
            None => State::default(),
            Some(b) => serde_json::from_slice(&b).map_err(|_| local("동기화 상태 파일이 망가졌어요. 설정에서 연결을 끊고 다시 연결해 주세요(할 일 자료는 그대로예요)."))?,
        };
        // 마지막 결과는 표시용이라 읽지 못해도(없음·망가짐) 동기화를 막지 않는다
        st.last = read_opt(&self.file("last.json")).ok().flatten().and_then(|b| serde_json::from_slice(&b).ok());
        Ok(st)
    }

    /// 기준(커서·파일별 내용)은 바뀌었을 때만 다시 쓰고, 마지막 결과는 따로 작은 파일에 쓴다
    pub fn save_state(&self, s: &State) -> Result<(), SyncError> {
        let body = serde_json::to_string(s).unwrap_or_default();
        let path = self.file("state.json");
        if read_opt(&path)?.as_deref() != Some(body.as_bytes()) {
            write_atomic(&path, body.as_bytes(), false)?;
        }
        if let Some(l) = &s.last {
            write_atomic(&self.file("last.json"), serde_json::to_string(l).unwrap_or_default().as_bytes(), false)?;
        }
        Ok(())
    }

    /// 연결 끊기: 열쇠·상태·설정을 지운다. 할 일 자료와 충돌 보관함은 그대로 둔다
    pub fn forget(&self) -> Result<(), SyncError> {
        for n in ["secret.json", "state.json", "last.json", "config.json", PURGED_FILE] {
            match fs::remove_file(self.file(n)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(local(format!("{n} 를 지우지 못했어요: {e}"))),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::todosync::crypto::{create_vault_header, Kdf};

    #[test]
    fn secret_roundtrip_is_private_and_holds_no_password() {
        let td = tempfile::tempdir().unwrap();
        let env = Env::new(td.path().join("d"), td.path().join("s"));
        let (_, keys) = create_vault_header("비밀 암호 가나다", &[1; 16], &[2; 12], &Kdf { name: "scrypt".into(), n: 16, r: 1, p: 1 }).unwrap();
        env.save_secret(&Secret { device_id: "dev1".into(), device_key: "key1".into(), keys }).unwrap();
        let text = fs::read_to_string(td.path().join("s/secret.json")).unwrap();
        assert!(!text.contains("비밀 암호") && !text.contains("가나다"));
        let s = env.load_secret().unwrap().unwrap();
        assert_eq!((s.device_id.as_str(), s.device_key.as_str()), ("dev1", "key1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(td.path().join("s/secret.json")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        env.forget().unwrap();
        assert!(env.load_secret().unwrap().is_none());
    }

    /// 검토 13 — 바뀐 것이 없으면 state.json(파일마다 마지막 내용이 든 큰 파일)을 다시 쓰지 않는다. 마지막 결과만 바뀌는 주기마다 통째로 쓰지 않게
    #[test]
    fn unchanged_state_is_not_rewritten_but_last_result_is_kept() {
        let td = tempfile::tempdir().unwrap();
        let env = Env::new(td.path().join("d"), td.path().join("s"));
        let mut st = State { folder: "f1".into(), cursor: 3, ..State::default() };
        st.files.insert("tasks/a.json".into(), Rec { id: "i".into(), version: 1, hmac: "h".into(), base: serde_json::json!({"t": 1}), stamp: None });
        st.last = Some(Last { at: 1, ok: true, ..Last::default() });
        env.save_state(&st).unwrap();
        let mtime = || fs::metadata(td.path().join("s/state.json")).unwrap().modified().unwrap();
        let t0 = mtime();
        std::thread::sleep(std::time::Duration::from_millis(30));
        st.last = Some(Last { at: 2, ok: false, error: "x".into(), ..Last::default() });
        env.save_state(&st).unwrap();
        assert_eq!(mtime(), t0, "마지막 결과만 바뀌었으면 state.json 은 그대로");
        let back = env.load_state().unwrap();
        assert_eq!((back.cursor, back.folder.as_str(), back.files.len()), (3, "f1", 1));
        assert_eq!(back.last.as_ref().map(|l| (l.at, l.ok)), Some((2, false)), "마지막 결과는 따로 남는다");
        std::thread::sleep(std::time::Duration::from_millis(30));
        st.cursor = 4;
        env.save_state(&st).unwrap();
        assert_ne!(mtime(), t0, "커서가 바뀌면 다시 쓴다");
        assert_eq!(env.load_state().unwrap().cursor, 4);
        env.forget().unwrap();
        assert!(!td.path().join("s/last.json").exists() && !td.path().join("s/state.json").exists());
    }

    #[test]
    fn broken_state_is_an_error_not_an_empty_state() {
        let td = tempfile::tempdir().unwrap();
        let env = Env::new(td.path().join("d"), td.path().join("s"));
        assert!(env.load_state().unwrap().files.is_empty());
        fs::create_dir_all(td.path().join("s")).unwrap();
        fs::write(td.path().join("s/state.json"), "{ 깨짐").unwrap();
        assert!(env.load_state().is_err());
        fs::write(td.path().join("s/secret.json"), "{}").unwrap();
        assert!(env.load_secret().is_err());
    }
}
