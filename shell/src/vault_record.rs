//! 볼트 복사 기록(`<볼트>/.ergo/migrated.json`)·설정 파일 읽기·쓰기·폴더 같음 — 순수(tauri 없음). `vault.rs`·`vault_settings.rs` 가 한 벌을 쓴다.
//! 설정 파일 도우미(`lock`·`read_state`·`write_*`·기록 쓰기)는 옛 판에서 동기화 엔진 쪽(허브 core `todosync`)에 있던 것을 동기화를 걷으며(R0752) 그대로 옮겨 왔다 — 동작은 그대로.
use serde_json::{json, Map, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex, MutexGuard,
    },
};

/// 볼트 안 앱 자료 폴더 이름 — 노트가 빼는 이름과 같다(`apps/note` 의 `.ergo` 다섯 자리)
pub const ERGO_DIR: &str = ".ergo";
pub const RECORD: &str = "migrated.json";

pub fn record_path(vault: &Path) -> PathBuf {
    vault.join(ERGO_DIR).join(RECORD)
}

/// 노트가 볼트로 옮기는 localStorage 칸 — 카드 바탕 진하기·원문 수정·내보내기 용지·필기 도구 값. 나머지 `odyssey.*`(마지막 볼트 id·설정 갈래·트레이 안내)는 이 PC·이 화면 것
pub const NOTE_KEYS: &[&str] = &["odyssey.card", "odyssey.rawEdit", "odyssey.exportPaper", "ergo.ink.tool"];
/// 패드가 볼트로 옮기는 localStorage 칸 — 카드 바탕 진하기·작업대 옆 판 고정·팩 결과 설명 보이기(R0749, "0" = 숨김, 없음 = 보임)
pub const PAD_KEYS: &[&str] = &["odyssey.pad.card", "padWbDock", "odyssey.pad.explain"];
/// 값 하나의 바이트 상한(R0746 나5 결함 찾기 1회차) — 흰 목록 7칸의 실제 값은 수 바이트~수십 바이트(숫자·`dark`·필기 도구 JSON 한 줄)라 4 KiB 면 넉넉하다.
/// 앱의 칸 쓰기(`vault_settings`)가 이 상한을 쓴다 — 칸이 7개라 JSON 이스케이프(최대 6배)를 감안해도 파일은 200 KiB 안이다
pub const MAX_VALUE: usize = 4 * 1024;


/// 읽고-고치고-쓰기를 한 번에 하나만 — 노트·패드·껍데기의 칸 쓰기(`vault_settings`)가 같은 잠금을 쓴다(칸을 잃지 않게)
static LOCK: Mutex<()> = Mutex::new(());

pub fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// 설정 파일을 읽은 결과 — '없음'과 '못 읽음·깨짐'을 가른다(R0743 결함 찾기 1회차: 모르는 것을 없는 것으로 보고 지우지 않게)
#[derive(Debug, PartialEq)]
pub enum FileState {
    /// 파일이 없다
    Missing,
    Ok(Map<String, Value>),
    /// 읽었지만 JSON 객체가 아니다(깨짐) — 옆으로 치우고 새로 쓸 수 있다
    Broken(String),
    /// 읽지 못했다(권한·잠금·장치) — 모른다: 아무것도 지우거나 덮지 않는다
    Unreadable(String),
}

pub fn read_state(path: &Path) -> FileState {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return FileState::Missing,
        // 글자가 깨진 파일(UTF-8 아님)은 '깨짐', 그 밖의 읽기 오류는 '모름'
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return FileState::Broken(format!("글자를 읽지 못했어요({}): {e}", path.display())),
        Err(e) => return FileState::Unreadable(format!("설정 파일을 읽지 못했어요({}): {e}", path.display())),
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => FileState::Ok(m),
        Ok(_) => FileState::Broken(format!("설정 파일이 객체가 아니에요({})", path.display())),
        Err(e) => FileState::Broken(format!("설정 파일이 깨져 있어요({}): {e}", path.display())),
    }
}

/// 임시 파일에 쓰고 디스크에 내린 뒤 바꿔치기 — 반쯤 쓴 파일이 남지 않게. 임시 파일 이름은 프로세스 번호와 카운터로 겹치지 않는다.
/// **볼트 폴더(`.ergo`)가 없으면 아무것도 만들지 않는다**(볼트가 지워졌거나 이동식 드라이브가 빠진 때 빈 볼트를 되살리지 않게, `settings` 폴더만 만든다)
pub fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use io::Write;
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let dir = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "자리가 없어요"))?;
    if !dir.parent().is_some_and(Path::is_dir) {
        return Err(io::Error::new(io::ErrorKind::NotFound, "볼트 폴더(.ergo)가 없어 쓰지 않았어요"));
    }
    fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!("{name}.{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let res = (|| {
        let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn write_object(path: &Path, m: &Map<String, Value>) -> io::Result<()> {
    write_bytes(path, serde_json::to_string_pretty(&Value::Object(m.clone())).unwrap_or_default().as_bytes())
}

/// 볼트 복사 기록 — 영역 이름 → {status, at, from, files}. **없음(파일이 없다)과 모름(못 읽음·깨짐·객체 아님)을 가른다**(R0743 3회차 2번): 없음은 빈 기록, 모름은 Err —
/// 다른 도구가 잠그거나 전송 중 잘린 기록을 '비었다'로 보고 첫 옮기기로 돌아서거나 `migrated.json` 을 한 줄로 덮지 않게
pub fn try_read_record(vault: &Path) -> Result<Map<String, Value>, String> {
    let path = vault.join(ERGO_DIR).join(RECORD);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(format!("복사 기록을 읽지 못했어요({}): {e}", path.display())),
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err(format!("복사 기록이 객체가 아니에요({})", path.display())),
        Err(e) => Err(format!("복사 기록이 깨져 있어요({}): {e}", path.display())),
    }
}

/// 복사 기록을 쓴다 — 볼트 폴더(`.ergo`)가 없으면 아무것도 만들지 않는다(지워진 볼트·빠진 드라이브에 빈 볼트를 되살리지 않게, R0743 결함 찾기 1회차 3번)
pub fn write_record(vault: &Path, rec: &Map<String, Value>) -> io::Result<()> {
    let path = vault.join(ERGO_DIR).join(RECORD);
    if !path.parent().is_some_and(Path::is_dir) {
        return Err(io::Error::new(io::ErrorKind::NotFound, "볼트 폴더(.ergo)가 없어 기록하지 않았어요"));
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&Value::Object(rec.clone())).unwrap_or_default())?;
    fs::rename(&tmp, &path)
}

/// 기록을 읽고-고치고-쓰기를 한 번에 하나만 — 노트·패드 탭이 설정을 가져오는 일(`vault_settings`)과 볼트 복사(`vault`)가 겹쳐도 서로의 줄을 지우지 않는다.
/// 잠그는 차례는 늘 [`lock`] → 이 잠금이다
pub static RECORD_LOCK: Mutex<()> = Mutex::new(());

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 옛 판의 동기화가 설정 파일을 만들며 남긴 기록의 `from` — 이 판은 더 만들지 않지만, 이미 남은 기록은 그 탭의 첫 가져오기(`import_web`)가 아직 안 한 것으로 읽는다(기록이 '파일이 없을 때 새로 만들지 않는' 보호만 한다)
pub const FROM_SYNC: &str = "sync";

/// 기록에 영역 한 줄을 더한다(`at` 은 여기서 채운다). 이미 있으면 덮지 않는다. 못 써도 자료는 이미 복사돼 있다 — 다음에 다시 보며 덮지 않고 건너뛴다
pub fn record_put(vault: &Path, name: &str, entry: Value) {
    record_write(vault, name, entry, false);
}

/// 탭의 첫 가져오기를 마쳤다는 기록 — 옛 동기화가 남긴 기록(`from: "sync"`)만 덮고, 그 밖에는 [`record_put`] 과 같다
pub fn record_import(vault: &Path, name: &str, entry: Value) {
    record_write(vault, name, entry, true);
}

fn record_write(vault: &Path, name: &str, mut entry: Value, over_sync: bool) {
    let _one = RECORD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut rec = match try_read_record(vault) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[ErgoDesigner] {e} — 기록을 덮지 않으려고 {name} 줄을 적지 않았어요");
            return;
        }
    };
    if rec.get(name).is_some_and(|old| !(over_sync && old.get("from").and_then(Value::as_str) == Some(FROM_SYNC))) {
        return;
    }
    entry["at"] = json!(unix_now());
    rec.insert(name.into(), entry);
    let _ = write_record(vault, &rec);
}

/// 보여 주기용 — 모르면 빈 기록(쓰는 길은 [`try_read_record`] 를 쓴다)
pub fn read_record(vault: &Path) -> Map<String, Value> {
    try_read_record(vault).unwrap_or_default()
}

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
