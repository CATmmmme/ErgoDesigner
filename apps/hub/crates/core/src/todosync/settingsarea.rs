//! 디자이너 동기화의 `settings/` 영역(R0746 나5, `docs/연동.md` 26절) — 볼트 원본 설정 `<볼트>/.ergo/settings/` 의 `note.json`·`pad.json`·`app-colors.txt`(R0743, 연동.md 16절)를
//! 기기 사이로 맞춘다. 노트 영역(`note/`)은 `.ergo` 를 올리지 않으므로 이 영역이 맡는다. 데스크톱과 폰이 같은 코드를 쓴다(폰은 색 파일이 볼트에 없어 `colors` 를 끈다).
//!
//! **파일 하나가 서버 파일 하나**(`settings/note.json`·`settings/pad.json`·`settings/colors.json`)이고 안의 **칸 하나가 병합 단위**다 — 엔진의 3자 합치기(`merge3`)가 마지막으로 맞춘 내용을 바탕으로 칸마다 견준다.
//!  · 서로 다른 칸을 고쳤으면 둘 다 남고, 한쪽이 칸을 지웠으면([기본값] = 칸 없음) 지움이 퍼진다. 파일 통째로 덮어 다른 기기의 칸을 잃는 길이 없다.
//!  · **같은 칸을 둘 다 다르게 고쳤으면 서버 쪽(먼저 올린 기기) 값이 남고** 이 기기의 값은 `conflicts/` 에 파일로 남는다(허브 설정 섹션과 같은 규칙 — 칸에는 `updated` 가 없어 어느 쪽이 나중인지 알 수 없다, 모든 기기가 같은 값으로 모인다).
//!  · 바탕이 없는 첫 맞춤(처음 연결·업그레이드·스위치를 나중에 켬)도 같은 합치기다 — 한쪽에만 있는 칸은 그대로 남고 서버에 다른 기기의 값이 있어도 이 기기의 다른 칸을 잃지 않는다. 같은 칸이 다르면 서버 값.
//!  · **올리고 받는 칸은 흰 목록뿐이다**: 노트 [`NOTE_KEYS`]·패드 [`PAD_KEYS`](문자열 값, 칸마다 4 KiB 이하) · 색 파일은 `<앱>=#rrggbb`·`<앱>.theme=light|dark`·옛 `theme=` 줄. 파일 안의 모르는 칸·모르는 줄은 이 기기에 그대로 두고 올리지도 받지도 않는다.
//!    (허브 `ui.font_scale`·분할·열 같은 기기 전용 값은 이 폴더가 아니라 허브 설정 `<볼트>/.ergo/hub/` 에 있고 허브 영역이 올리지 않는다 — `hubarea::device_keys`. 껍데기 `designer.json`(열어 둔 탭)은 기기 것이라 올리지 않는다.)
//!
//! **연동.md 16절 지키기** — 볼트가 원본이다. 파일이 없는데 그 영역 복사 기록(`<볼트>/.ergo/migrated.json` 의 `settings-<이름>`)이 있거나 기록을 못 읽으면(동기화 폴더가 아직 안 내려받음 등) **그 파일에는 쓰지 않는다**
//! (`write` 가 소프트 오류로 거절 — 서버 커서를 붙들어 파일이 생기면 이어 맞춘다). 깨졌거나 못 읽는 파일은 읽지도 쓰지도 않고 '읽지 못한 파일'로 알린다. 이 PC 에서 파일이 없어졌다고 서버에서 지우지 않는다(`keep_when_missing`) — 칸이 지워져도 파일은 남는다.
//! 쓰기는 읽고-고치고-쓰기를 [`lock`] 안에서 하고(노트·패드 탭의 칸 쓰기 `vault_settings::set_web` 와 같은 잠금) 임시 파일 → 이름 바꾸기로 바꾼다. 볼트 폴더(`.ergo`)가 없으면 아무것도 만들지 않는다.
//! 앱의 색 쓰기(`ergo_common::app_colors`)는 이 잠금을 쓰지 않는다(공용 crate 가 껍데기를 모른다 — 색 파일은 원래 프로세스 사이 잠금이 없다, 연동.md 26절 한계).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use std::{fs, io};

use serde_json::{json, Map, Value};

use super::area::{Area, Merge, Unreadable};
use super::merge::merge3;
use super::padarea::{hash8, within};
use super::{ErrKind, SyncError};

/// 선 위 경로 앞머리
pub const PREFIX: &str = "settings/";
/// 볼트 안 앱 자료 폴더 이름 — 노트가 빼는 이름과 같다(`apps/note` 의 `.ergo` 다섯 자리)
pub const ERGO_DIR: &str = ".ergo";
/// 볼트 안 설정 폴더 이름(`<볼트>/.ergo/settings/`)
pub const DIR: &str = "settings";
/// 복사 기록 파일(`<볼트>/.ergo/migrated.json`)
pub const RECORD: &str = "migrated.json";
/// 색 파일 이름(`ergo_common::app_colors::FILE_NAME` 과 같다)
pub const COLORS_FILE: &str = "app-colors.txt";
/// 노트가 볼트로 옮기는 localStorage 칸 — 카드 바탕 진하기·원문 수정·내보내기 용지·필기 도구 값. 나머지 `odyssey.*`(마지막 볼트 id·설정 갈래·트레이 안내)는 이 PC·이 화면 것
pub const NOTE_KEYS: &[&str] = &["odyssey.card", "odyssey.rawEdit", "odyssey.exportPaper", "ergo.ink.tool"];
/// 패드가 볼트로 옮기는 localStorage 칸 — 카드 바탕 진하기·작업대 옆 판 고정·팩 결과 설명 보이기(R0749, "0" = 숨김, 없음 = 보임)
pub const PAD_KEYS: &[&str] = &["odyssey.pad.card", "padWbDock", "odyssey.pad.explain"];
/// 색 파일의 앱 이름들(`ergo_common::app_colors::APPS` 와 같다)
const COLOR_APPS: [&str; 5] = ["note", "pad", "viewer", "hub", "launcher"];
/// 값 하나의 바이트 상한(R0746 나5 결함 찾기 1회차) — 흰 목록 7칸의 실제 값은 수 바이트~수십 바이트(숫자·`dark`·필기 도구 JSON 한 줄)라 4 KiB 면 넉넉하다.
/// 앱의 칸 쓰기(`vault_settings`)·서버에서 받기·올리기가 **같은 상한**을 쓴다 — 칸이 7개라 JSON 이스케이프(최대 6배)를 감안해도 파일은 200 KiB 안이라 아래 읽기 상한(1 MiB)에 닿지 못한다
pub const MAX_VALUE: usize = 4 * 1024;
/// 설정 파일을 읽는 상한(JSON) — 이보다 큰 파일은 읽을 수 없는 것으로 본다. 칸 상한(`MAX_VALUE`)보다 일부러 넉넉하다(손으로 칸을 더 적은 파일도 읽는다)
const MAX_JSON_FILE: u64 = 1024 * 1024;
/// 색 파일 상한(`app_colors::MAX_FILE_BYTES` 와 같다)
const MAX_COLORS_FILE: u64 = 64 * 1024;
/// 볼트 폴더에 닿는지 보는 일을 기다리는 상한 — 끊긴 네트워크 폴더가 맞춤을 붙잡지 않게
const REACH_LIMIT: Duration = Duration::from_secs(5);

fn local_err(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Local, msg)
}

// ---- 공용 파일 도우미(껍데기 `vault_settings`·`vault_record` 가 다시 내보내 쓴다) -------------------------------------------------

/// 읽고-고치고-쓰기를 한 번에 하나만 — 노트·패드·껍데기의 칸 쓰기(`vault_settings`)와 이 영역의 맞춤 쓰기가 같은 잠금을 쓴다(칸을 잃지 않게)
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
/// 동기화 도구가 잠그거나 전송 중 잘린 기록을 '비었다'로 보고 첫 옮기기로 돌아서거나 `migrated.json` 을 한 줄로 덮지 않게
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

/// 기록을 읽고-고치고-쓰기를 한 번에 하나만 — 노트·패드 탭이 설정을 가져오는 일(`vault_settings`)·엔진이 파일을 만드는 일이 겹쳐도 서로의 줄을 지우지 않는다.
/// 잠그는 차례는 늘 [`lock`] → 이 잠금이다
pub static RECORD_LOCK: Mutex<()> = Mutex::new(());

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// 엔진이 설정 파일을 만들며 남긴 기록의 `from` — 그 탭의 첫 가져오기(`import_web`)는 아직 안 한 것이다(기록이 '파일이 없을 때 새로 만들지 않는' 보호만 한다)
pub const FROM_SYNC: &str = "sync";

/// 기록에 영역 한 줄을 더한다(`at` 은 여기서 채운다). 이미 있으면 덮지 않는다. 못 써도 자료는 이미 복사돼 있다 — 다음에 다시 보며 덮지 않고 건너뛴다
pub fn record_put(vault: &Path, name: &str, entry: Value) {
    record_write(vault, name, entry, false);
}

/// 탭의 첫 가져오기를 마쳤다는 기록 — 엔진이 만든 기록(`from: "sync"`)만 덮고, 그 밖에는 [`record_put`] 과 같다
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

/// 동기화 스위치를 껐다 켤 때 — 설정 파일이 **없는** 갈래의 복사 기록을 지워, 엔진이 서버 값으로 그 파일을 다시 만들 수 있게 한다(16절: 기록이 있는데 파일이 없으면 새로 만들지 않는다 — 사용자가 풀어 주는 길).
/// 깨졌거나 못 읽는 파일은 건드리지 않는다(고치는 것이 먼저). 기록을 못 읽으면 기록은 그대로 둔다. `dir` 은 `<볼트>/.ergo/settings`.
/// 돌려줌: 지금 **없는** 파일의 서버 경로들(`settings/note.json` 꼴, 기록이 있었든 없었든) — 호출한 쪽이 그 파일의 옛 기준(`state.json`)도 버린다:
/// 풀린 뒤 앱이 칸 하나로 새 파일을 만들어도 옛 기준 때문에 '다른 칸을 지웠다' 로 읽히지 않게(기록 없는 파일도 같다)
pub fn release_missing(dir: &Path) -> Vec<String> {
    let Some(vault) = dir.parent().and_then(Path::parent) else { return Vec::new() };
    let ergo = vault.join(ERGO_DIR);
    // 끊긴 네트워크 폴더가 스위치 누름을 붙잡지 않게 — 닿는지만 시간 상한 안에서 먼저 본다
    if !within(REACH_LIMIT, move || ergo.is_dir()).unwrap_or(false) {
        return Vec::new();
    }
    let _g = lock();
    let _one = RECORD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let missing: Vec<Kind> = Kind::ALL.into_iter().filter(|k| matches!(fs::symlink_metadata(dir.join(k.disk())), Err(e) if e.kind() == io::ErrorKind::NotFound)).collect();
    if let Ok(mut rec) = try_read_record(vault) {
        let mut changed = false;
        for k in &missing {
            changed |= rec.shift_remove(k.record()).is_some();
        }
        if changed {
            let _ = write_record(vault, &rec);
        }
    }
    missing.into_iter().map(|k| format!("{PREFIX}{}", k.rel())).collect()
}

/// 파일 하나의 상태 — 심볼릭 링크·폴더·너무 큰 파일은 '모름'(건드리지 않는다). 없으면 `Ok(false)`
fn plain_file(path: &Path, max: u64) -> Result<bool, Unreadable> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() <= max => Ok(true),
        Ok(_) => Err(Unreadable),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Unreadable),
    }
}

// ---- 색 파일(`app-colors.txt`) — 줄 하나가 칸 하나 ------------------------------------------------------------------------------

/// 색 파일 한 줄이 `<열쇠>=<값>` 꼴이면 (열쇠, 값). 주석·빈 줄·`=` 없는 줄은 None(`app_colors::split_line` 과 같다)
fn split_line(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim(), v.trim()))
}

/// 올리는 색 칸인가 — 열쇠가 앱 이름(`<앱>=#rrggbb`)이거나 테마 줄(`<앱>.theme`·옛 공용 `theme`)이고 값이 맞는 꼴이면 정해진 모양(소문자)의 값, 아니면 None(모르는·깨진 줄은 올리지 않고 그대로 둔다)
fn color_entry(key: &str, val: &str) -> Option<String> {
    let theme_key = key == "theme" || key.strip_suffix(".theme").is_some_and(|a| COLOR_APPS.contains(&a));
    if theme_key {
        // 앱의 읽기 규칙(`ergo_common::app_colors::Theme::from_value`): `light`(대소문자 무관)면 밝게, 그 밖의 값은 모두 어둡게 — 모르는 값의 줄도 같은 열쇠의 앞 줄을 덮는다(마지막 줄이 이긴다)
        return Some(if val.trim().eq_ignore_ascii_case("light") { "light" } else { "dark" }.to_string());
    }
    if COLOR_APPS.contains(&key) {
        let h = val.trim().strip_prefix('#')?;
        return (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{}", h.to_ascii_lowercase()));
    }
    None
}

/// 색 파일 글 → 올리는 칸 모음(같은 열쇠가 여러 줄이면 마지막이 이긴다 — 앱이 읽는 방식과 같다). 껍데기 시험이 앱의 읽기(`app_colors::read_file_from`)와 같은 뜻인지 견준다
pub fn color_map(text: &str) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in text.lines().filter_map(split_line) {
        if let Some(v) = color_entry(k, v) {
            m.insert(k.to_string(), Value::String(v));
        }
    }
    m
}

/// 색 파일 글에 원하는 칸(`want`)을 얹는다 — 올리는 칸의 줄만 바꾸고(같은 값의 줄은 그대로·지워진 칸의 줄은 뺌·겹친 줄은 첫 줄만 남김·새 칸은 끝에 더함) 주석·모르는 줄·깨진 줄은 그대로 둔다
fn color_text(old: &str, want: &Map<String, Value>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut placed: Vec<String> = Vec::new();
    for line in old.lines() {
        let Some((k, v)) = split_line(line) else {
            out.push(line.to_string());
            continue;
        };
        let Some(cur) = color_entry(k, v) else {
            out.push(line.to_string()); // 모르는·깨진 줄은 그대로
            continue;
        };
        let Some(wv) = want.get(k) else { continue }; // 지워진 칸의 줄
        if placed.iter().any(|p| p == k) {
            continue; // 같은 열쇠의 겹친 줄
        }
        placed.push(k.to_string());
        if wv.as_str() == Some(cur.as_str()) {
            out.push(line.to_string());
        } else {
            out.push(format!("{k}={}", wv.as_str().unwrap_or_default()));
        }
    }
    for (k, v) in want {
        if !placed.contains(k) {
            out.push(format!("{k}={}", v.as_str().unwrap_or_default()));
        }
    }
    const HEADER: &str = "# ergo app colors v1";
    if !out.iter().any(|l| l.trim() == HEADER) && !out.is_empty() {
        out.insert(0, HEADER.to_string());
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

fn read_colors_text(path: &Path) -> Result<Option<String>, Unreadable> {
    if !plain_file(path, MAX_COLORS_FILE)? {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|_| Unreadable)?;
    let s = String::from_utf8(bytes).map_err(|_| Unreadable)?;
    Ok(Some(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s)))
}

// ---- 영역 ------------------------------------------------------------------------------------------------------------------------

/// 이 영역의 파일 갈래 — 영역 안 경로(서버)·디스크 파일 이름·복사 기록 이름
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Note,
    Pad,
    Colors,
}

impl Kind {
    const ALL: [Kind; 3] = [Kind::Note, Kind::Pad, Kind::Colors];

    fn of(rel: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.rel() == rel)
    }

    fn rel(self) -> &'static str {
        match self {
            Kind::Note => "note.json",
            Kind::Pad => "pad.json",
            Kind::Colors => "colors.json",
        }
    }

    fn disk(self) -> &'static str {
        match self {
            Kind::Note => "note.json",
            Kind::Pad => "pad.json",
            Kind::Colors => COLORS_FILE,
        }
    }

    fn record(self) -> &'static str {
        match self {
            Kind::Note => "settings-note",
            Kind::Pad => "settings-pad",
            Kind::Colors => "settings-colors",
        }
    }

    /// 앱(껍데기)이 쓰는 이름 — 쓰기를 알리는 깃발에 실린다
    fn name(self) -> &'static str {
        match self {
            Kind::Note => "note",
            Kind::Pad => "pad",
            Kind::Colors => "colors",
        }
    }

    fn keys(self) -> &'static [&'static str] {
        match self {
            Kind::Note => NOTE_KEYS,
            Kind::Pad => PAD_KEYS,
            Kind::Colors => &[],
        }
    }

    fn max(self) -> u64 {
        if self == Kind::Colors {
            MAX_COLORS_FILE
        } else {
            MAX_JSON_FILE
        }
    }

    /// 이 칸을 올릴 때의 값 — 흰 목록에 있고 모양이 맞으면 Some
    fn entry(self, key: &str, v: &Value) -> Option<Value> {
        let s = v.as_str()?;
        match self {
            Kind::Colors => color_entry(key, s).map(Value::String),
            _ => (self.keys().contains(&key) && s.len() <= MAX_VALUE).then(|| v.clone()),
        }
    }

    /// 올리는 칸만 모은 모양(열쇠 순) — 같은 내용은 어느 PC 에서나 같은 바이트가 되게
    fn canonical(self, v: &Value) -> Value {
        let mut keep: Vec<(&String, Value)> = v.as_object().into_iter().flatten().filter_map(|(k, x)| self.entry(k, x).map(|x| (k, x))).collect();
        keep.sort_by(|a, b| a.0.cmp(b.0));
        Value::Object(keep.into_iter().map(|(k, x)| (k.clone(), x)).collect())
    }
}

/// 설정 파일을 바꿨을 때 부를 길 — 껍데기가 '다시 시작하면 적용' 표시에 쓴다(받은 값을 살아 있는 화면에 넣지는 않는다). 인자는 `note`·`pad`·`colors`
#[derive(Clone)]
pub struct WroteHook(Arc<dyn Fn(&str) + Send + Sync>);

impl WroteHook {
    pub fn new(f: impl Fn(&str) + Send + Sync + 'static) -> WroteHook {
        WroteHook(Arc::new(f))
    }
}

impl std::fmt::Debug for WroteHook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WroteHook")
    }
}

pub struct SettingsArea {
    /// `<볼트>/.ergo/settings` — 볼트를 안 쓰면 None(영역은 쉰다)
    dir: Option<PathBuf>,
    on: bool,
    /// 색 파일도 맞추나(데스크톱 볼트가 색 파일을 쓸 때만)
    colors: bool,
    /// 껍데기가 '자리를 모른다'고 알렸다(정해 둔 볼트에 닿지 못해 옛 자리로 열림) — 켜 있어도 쉬고 커서를 붙든다
    hold: Option<String>,
    wrote: Option<WroteHook>,
    reach: OnceLock<bool>,
}

impl SettingsArea {
    pub fn new(dir: Option<PathBuf>, on: bool, colors: bool) -> SettingsArea {
        SettingsArea { dir, on, colors, hold: None, wrote: None, reach: OnceLock::new() }
    }

    pub fn with_hold(mut self, why: Option<String>) -> SettingsArea {
        self.hold = why;
        self
    }

    pub fn with_hook(mut self, hook: Option<WroteHook>) -> SettingsArea {
        self.wrote = hook;
        self
    }

    /// 볼트의 `.ergo` 폴더에 닿는가(없으면 설정 폴더를 만들지도 않는다) — 시간 상한이 있고 이 영역은 한 번만 본다
    fn reachable(&self) -> bool {
        *self.reach.get_or_init(|| {
            let Some(ergo) = self.dir.as_deref().and_then(Path::parent).map(Path::to_path_buf) else { return false };
            within(REACH_LIMIT, move || ergo.is_dir()).unwrap_or(false)
        })
    }

    fn active(&self) -> bool {
        self.on && self.hold.is_none() && self.reachable()
    }

    fn kind(&self, rel: &str) -> Option<Kind> {
        Kind::of(rel).filter(|k| *k != Kind::Colors || self.colors)
    }

    fn path(&self, k: Kind) -> PathBuf {
        self.dir.as_deref().map_or_else(PathBuf::new, |d| d.join(k.disk()))
    }

    /// 그 파일이 없어도 '아직 안 내려받은 것'일 수 있나 — 그 영역의 복사 기록이 있거나 기록을 못 읽으면(16절 hold) 새로 만들지 않는다. 기록이 없으면(한 번도 쓰인 적 없음) 만들어도 된다
    fn missing_is_hold(&self, k: Kind) -> bool {
        let Some(vault) = self.dir.as_deref().and_then(Path::parent).and_then(Path::parent) else { return true };
        try_read_record(vault).map_or(true, |r| r.contains_key(k.record()))
    }

    /// 파일 안 내용(올리는 칸만이 아니라 원본 그대로) — 없으면 `Ok(None)`, 읽을 수 없으면 `Err`. 색 파일은 올리는 칸만 모은 모양
    fn read_kind(&self, k: Kind) -> Result<Option<Value>, Unreadable> {
        let path = self.path(k);
        if k == Kind::Colors {
            return Ok(read_colors_text(&path)?.map(|t| Value::Object(color_map(&t))));
        }
        if !plain_file(&path, k.max())? {
            return Ok(None);
        }
        match read_state(&path) {
            FileState::Ok(m) => Ok(Some(Value::Object(m))),
            FileState::Missing => Ok(None),
            FileState::Broken(_) | FileState::Unreadable(_) => Err(Unreadable),
        }
    }

    fn done(&self, k: Kind) {
        if let Some(h) = &self.wrote {
            (h.0)(k.name());
        }
    }
}

impl Area for SettingsArea {
    fn prefix(&self) -> &str {
        PREFIX
    }

    /// 갈래 = 볼트의 신원(`vault@경로 해시`) + 켬(`on`) + 색 맞춤(`colors`). 바뀌면 엔진이 서버를 처음부터 견주고(커서 0), **볼트의 신원이 바뀔 때만** 이 영역의 기록(기준)도 버린다(`scope_resets_base`).
    /// 다른 볼트면 옛 볼트의 파일이 '없어짐'으로 보여 기준이 어긋나므로 버리지만, 켬·끔·색 맞춤이 바뀐 것은 같은 볼트라 기준을 두고 3자 합치기를 이어 간다 —
    /// 끈 동안 다른 기기가 지운 칸이 켤 때 되살아나지 않고, 한 실행만 색을 껐다 켜도 그사이 다른 기기의 색 판을 놓치지 않는다(R0746 결함 찾기 1회차 rva_5·rva_2)
    fn scopes(&self) -> Vec<String> {
        let mut s = Vec::new();
        if let Some(d) = &self.dir {
            s.push(format!("vault@{}", hash8(&d.to_string_lossy())));
            if self.on {
                s.push("on".to_string());
                if self.colors {
                    s.push("colors".to_string());
                }
            }
        }
        s
    }

    fn forget_on_scope_change(&self) -> bool {
        true
    }

    fn scope_resets_base(&self, scope: &str) -> bool {
        scope.starts_with("vault@")
    }

    fn stalled(&self) -> bool {
        self.on && (self.hold.is_some() || (self.dir.is_some() && !self.reachable()))
    }

    fn path_ok(&self, rel: &str) -> bool {
        self.active() && self.kind(rel).is_some()
    }

    fn list(&self) -> Vec<String> {
        if !self.active() {
            return Vec::new();
        }
        // 읽을 수 없는 것(링크·폴더·너무 큼)은 목록에 넣어 엔진이 '읽지 못한 파일'로 알리게 한다 — 없어진 것으로 세지 않는다
        Kind::ALL.into_iter().filter(|k| *k != Kind::Colors || self.colors).filter(|k| plain_file(&self.path(*k), k.max()).unwrap_or(true)).map(|k| k.rel().to_string()).collect()
    }

    fn canonical(&self, rel: &str, v: &Value) -> Value {
        match Kind::of(rel) {
            Some(k) => k.canonical(v),
            None => v.clone(),
        }
    }

    /// 올리지 않는 칸(상한을 넘는 값·문자열이 아닌 값)은 '모르는 칸' — 마지막으로 맞춘 내용에 그 칸이 있었으면 그 값을 두어 '그대로' 로 읽는다. 없는 것으로 읽으면 지움이 서버·다른 기기로 퍼진다(2회차 보안 x1)
    fn local_view(&self, rel: &str, raw: &Value, base: Option<&Value>) -> Value {
        let (Some(k), Some(m)) = (Kind::of(rel).filter(|k| *k != Kind::Colors), raw.as_object()) else { return raw.clone() };
        let mut m = m.clone();
        for key in k.keys() {
            let Some(v) = m.get(*key) else { continue };
            if k.entry(key, v).is_some() {
                continue;
            }
            match base.and_then(|b| b.get(*key)).and_then(|b| k.entry(key, b)) {
                Some(b) => {
                    m.insert((*key).to_string(), b);
                }
                None => {
                    m.shift_remove(*key);
                }
            }
        }
        Value::Object(m)
    }

    fn max_file(&self) -> usize {
        MAX_JSON_FILE as usize
    }

    fn soft_local_errors(&self) -> bool {
        true
    }

    fn keep_when_missing(&self, _rel: &str) -> bool {
        true
    }

    fn trash(&self, _base: &Value) -> bool {
        false
    }

    fn mass_group(&self, _rel: &str) -> &'static str {
        "볼트 설정"
    }

    fn mass_place(&self, _rel: &str) -> String {
        format!("볼트 설정 폴더({})", self.dir.as_deref().map(|d| d.display().to_string()).unwrap_or_default())
    }

    /// 칸 단위 3자 합치기 — 충돌(같은 칸을 양쪽이 다르게 고침)은 서버 쪽 값을 두고 진 쪽(이 기기의 값)은 엔진이 `conflicts/` 에 파일로 남긴다
    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        Merge { merged: merge3(base, local, remote, false), prefer_local: false }
    }

    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        let k = self.kind(rel).ok_or(Unreadable)?;
        self.read_kind(k)
    }

    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let k = self.kind(rel).ok_or_else(|| local_err(format!("{PREFIX}{rel} 는 이 영역의 파일이 아니에요.")))?;
        let wire = format!("{PREFIX}{rel}");
        let path = self.path(k);
        let _lock = lock();
        let cur = self.read_kind(k).map_err(|_| local_err(format!("{wire} 를 읽지 못해 덮어쓰지 않았어요(깨졌거나 읽을 수 없는 파일).")))?;
        if cur.as_ref().map(mac_of).as_deref() != expect {
            return Ok(false); // 그사이 사용자가 고쳤다
        }
        if cur.is_none() && self.missing_is_hold(k) {
            return Err(local_err(format!("{wire}: 볼트에 설정 파일이 없는데 복사 기록이 있어(또는 기록을 못 읽어) 새로 만들지 않았어요 — 동기화 폴더가 아직 안 내려받았을 수 있어요. 파일을 되살리거나, 서버 값으로 다시 만들려면 [볼트 설정] 스위치를 껐다 켜세요.")));
        }
        let want = k.canonical(value);
        let want = want.as_object().cloned().unwrap_or_default();
        if k == Kind::Colors {
            let old = read_colors_text(&path).map_err(|_| local_err(format!("{wire} 를 읽지 못했어요.")))?;
            if cur.as_ref().and_then(Value::as_object) == Some(&want) {
                return Ok(true); // 이미 같다
            }
            let text = color_text(old.as_deref().unwrap_or(""), &want);
            write_bytes(&path, text.as_bytes()).map_err(|e| local_err(format!("{wire} 를 쓰지 못했어요: {e}")))?;
        } else {
            let mut next = cur.as_ref().and_then(Value::as_object).cloned().unwrap_or_default(); // 모르는 칸은 그대로 지킨다
            let mine = cur.as_ref().map(|c| k.canonical(c)); // 올리는 칸으로 읽히는 것만 — 상한을 넘는 값 같은 올리지 않는 칸은 지우지 않는다
            for key in k.keys() {
                match want.get(*key) {
                    Some(v) => {
                        next.insert((*key).to_string(), v.clone());
                    }
                    None if mine.as_ref().and_then(|m| m.get(*key)).is_some() => {
                        next.shift_remove(*key);
                    }
                    None => {}
                }
            }
            if cur.as_ref().and_then(Value::as_object) == Some(&next) {
                return Ok(true); // 이미 같다
            }
            write_object(&path, &next).map_err(|e| local_err(format!("{wire} 를 쓰지 못했어요: {e}")))?;
        }
        if cur.is_none() {
            // 엔진이 만든 파일도 복사 기록을 남긴다 — 그 파일이 나중에 없어지거나 깨졌을 때 앱의 칸 쓰기(`vault_settings::set_web`)가 '기록 있음' 으로 거절해
            // 칸 하나짜리 새 파일로 되살려 다른 칸의 지움이 모든 기기로 퍼지지 않게 한다(rva_3)
            if let Some(vault) = self.dir.as_deref().and_then(Path::parent).and_then(Path::parent) {
                record_put(vault, k.record(), json!({ "status": "copied", "from": FROM_SYNC, "files": want.len() }));
            }
        }
        self.done(k);
        Ok(true)
    }

    /// 서버가 파일을 지웠다고 해도 이 PC 의 설정 파일은 지우지 않는다(칸이 지워져도 파일은 남는다) — 건드리지 않고 미룬다
    fn delete(&self, _rel: &str, _expect: &str, _mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        Ok(false)
    }

    /// 칸은 항목이 아니라 사본으로 만들 수 없다 — 엔진이 `conflicts/` 에 파일로 남긴다
    fn conflict_copy(&self, _rel: &str, _loser: &Value, _device: &str, _stamp: &str) -> Option<(String, Value)> {
        None
    }
}

/// 설정 탭이 그리는 모양 — 폴더·닿는지·쉬는 까닭
pub fn view(a: &SettingsArea) -> Value {
    json!({
        "dir": a.dir.as_ref().map(|d| d.display().to_string()), "ok": a.reachable(), "hold": a.hold, "colors": a.colors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap()
    }

    #[test]
    fn color_lines_map_to_cells_and_unknown_lines_stay() {
        let text = "# ergo app colors v1\nnote=#2F86FF\npad.theme=Light\nbogus=1\nhub=#zzzzzz\n# 손으로 쓴 주석\ntheme=dark\nnote=#112233\n";
        let got = color_map(text);
        assert_eq!(Value::Object(got), json!({"note": "#112233", "pad.theme": "light", "theme": "dark"}), "마지막 줄이 이기고 값은 소문자로 정한다·모르는·깨진 줄은 뺀다");
        // 한 칸 바꾸고 한 칸 지우고 한 칸 더한다 — 주석·모르는·깨진 줄은 그대로
        let want = m(json!({"note": "#112233", "pad.theme": "dark", "launcher": "#010203"}));
        let out = color_text(text, &want);
        assert_eq!(out, "# ergo app colors v1\nnote=#112233\npad.theme=dark\nbogus=1\nhub=#zzzzzz\n# 손으로 쓴 주석\nlauncher=#010203\n");
    }

    #[test]
    fn same_value_lines_are_not_rewritten_and_an_empty_file_gets_the_header() {
        let text = "# ergo app colors v1\nnote=#2F86FF\n";
        assert_eq!(color_text(text, &m(json!({"note": "#2f86ff"}))), text, "같은 값(대문자 표기)은 줄을 그대로 둔다");
        assert_eq!(color_text("", &m(json!({"pad": "#abcdef"}))), "# ergo app colors v1\npad=#abcdef\n");
        assert_eq!(color_text("", &Map::new()), "");
    }

    /// 테마 줄은 앱의 읽기(`ergo_common::app_colors::Theme::from_value`)와 같다 — `light`(대소문자 무관)만 밝게, 모르는 값은 어둡게이고 그 줄도 앞 줄을 덮는다(껍데기 시험이 앱 함수와 직접 견준다)
    #[test]
    fn theme_values_follow_the_apps_rule_last_line_wins_unknown_is_dark() {
        let got = color_map("note.theme=light\nnote.theme=sepia\npad.theme= LIGHT \nhub.theme=\ntheme=Light\ntheme=dark\n");
        assert_eq!(Value::Object(got), json!({"note.theme": "dark", "pad.theme": "light", "hub.theme": "dark", "theme": "dark"}));
    }

    /// 칸 상한은 바이트다 — 4 KiB 와 같으면 오가고 하나라도 넘으면 올리지 않는다. 넘는 칸은 이 기기에서 지워지지도 않는다
    #[test]
    fn cell_cap_is_bytes_and_an_oversize_local_cell_is_never_erased_by_a_write() {
        let fit = "가".repeat(MAX_VALUE / 3); // 3 바이트 글자 — 글자 수로는 작아도 바이트로 상한 안
        let over = "가".repeat(MAX_VALUE / 3 + 1);
        assert!(fit.len() <= MAX_VALUE && over.len() > MAX_VALUE);
        assert_eq!(Kind::Note.canonical(&json!({"odyssey.card": fit, "ergo.ink.tool": over})), json!({"odyssey.card": fit}));
        let (_td, area, path) = vault_with(&json!({"ergo.ink.tool": over, "odyssey.card": "1"}));
        let mac = |v: &Value| v.to_string();
        let expect = mac(&area.read("note.json").unwrap().unwrap());
        assert!(area.write("note.json", Some(&expect), &json!({"odyssey.card": "2"}), &mac).unwrap());
        let now: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(now["ergo.ink.tool"], json!(over), "올리지 않는 칸은 그대로");
        assert_eq!(now["odyssey.card"], json!("2"));
    }

    #[test]
    fn canonical_keeps_only_whitelisted_string_cells_in_key_order() {
        let v = json!({"padWbDock": "1", "odyssey.pad.card": "40", "odyssey.pad.explain": 0, "zzz": "x"});
        assert_eq!(Kind::Pad.canonical(&v), json!({"odyssey.pad.card": "40", "padWbDock": "1"}));
        let big = json!({"odyssey.card": "x".repeat(MAX_VALUE + 1), "ergo.ink.tool": "pen"});
        assert_eq!(Kind::Note.canonical(&big), json!({"ergo.ink.tool": "pen"}));
        assert_eq!(Kind::Note.canonical(&json!([1, 2])), json!({}));
    }

    /// 볼트 하나를 지어 영역과 '읽은 내용의 표식' 함수를 돌려준다 — 표식은 시험용(내용 글자)
    fn vault_with(note: &Value) -> (tempfile::TempDir, SettingsArea, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(ERGO_DIR).join(DIR);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("note.json");
        write_object(&file, note.as_object().unwrap()).unwrap();
        (root, SettingsArea::new(Some(dir), true, false), file)
    }

    /// 엔진이 읽은 뒤 앱이 칸을 고쳤으면(`expect` 가 낡음) 맞춤은 쓰지 않고 미룬다 — 앱의 칸을 덮지 않는다
    #[test]
    fn write_with_a_stale_expect_defers_and_keeps_the_apps_cell() {
        let (_root, area, file) = vault_with(&json!({"odyssey.card": "1"}));
        let mac = |v: &Value| v.to_string();
        let seen = area.read("note.json").unwrap().unwrap(); // 엔진이 읽은 때
        let expect = mac(&seen);
        {
            let _g = lock(); // 앱이 그사이 다른 칸을 썼다
            let mut m = match read_state(&file) {
                FileState::Ok(m) => m,
                other => panic!("{other:?}"),
            };
            m.insert("odyssey.rawEdit".into(), json!("앱이 쓴 값"));
            write_object(&file, &m).unwrap();
        }
        let merged = json!({"odyssey.card": "9"}); // 엔진이 낡은 내용으로 합친 결과 — 앱의 칸이 없다
        assert_eq!(area.write("note.json", Some(&expect), &merged, &mac).unwrap(), false, "낡은 표식이면 쓰지 않는다");
        assert_eq!(read_state(&file), FileState::Ok(m(json!({"odyssey.card": "1", "odyssey.rawEdit": "앱이 쓴 값"}))));
        // 다시 읽고 합친 결과로는 쓴다 — 모르는 칸은 그대로 남는다
        let again = area.read("note.json").unwrap().unwrap();
        let merged = json!({"odyssey.card": "9", "odyssey.rawEdit": "앱이 쓴 값"});
        assert!(area.write("note.json", Some(&mac(&again)), &merged, &mac).unwrap());
        assert_eq!(read_state(&file), FileState::Ok(m(json!({"odyssey.card": "9", "odyssey.rawEdit": "앱이 쓴 값"}))));
    }

    /// 앱의 칸 쓰기가 잠금을 쥐고 있는 동안 맞춤의 쓰기는 끝나지 않는다(같은 잠금) — 풀리면 끝난다
    #[test]
    fn write_waits_for_the_shared_lock() {
        use std::sync::atomic::AtomicBool;
        let (_root, area, _file) = vault_with(&json!({"odyssey.card": "1"}));
        let done = Arc::new(AtomicBool::new(false));
        let mac = |v: &Value| v.to_string();
        let expect = mac(&area.read("note.json").unwrap().unwrap());
        let guard = lock();
        let t = {
            let done = done.clone();
            std::thread::spawn(move || {
                let r = area.write("note.json", Some(&expect), &json!({"odyssey.card": "2"}), &|v: &Value| v.to_string());
                done.store(true, Ordering::SeqCst);
                r.unwrap()
            })
        };
        std::thread::sleep(Duration::from_millis(300));
        assert!(!done.load(Ordering::SeqCst), "잠금이 잡혀 있는데 쓰기가 끝났다");
        drop(guard);
        assert!(t.join().unwrap());
    }
}
