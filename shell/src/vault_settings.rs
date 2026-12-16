//! 설정을 볼트로(R0743, 사용자 2026-12-10 "최신판은 설치할때 모든 디자이너의 설정을 볼트로 모아줘") — 사용자가 고른 값(설정)을 `<볼트>/.ergo/settings/` 에 두고 거기서 읽고 쓴다.
//! 한 볼트 1단계(`vault.rs`)와 같은 규칙: 옛 자리는 복사만(지우지 않음)·영역마다 한 번·덮어쓰지 않음·`<볼트>/.ergo/migrated.json` 에 기록·실패는 다음에 다시·볼트가 없으면 옛 자리 그대로.
//!
//! | 영역(기록 이름) | 새 자리 | 옛 자리(원본·되돌림용으로 남김) | 칸 |
//! |---|---|---|---|
//! | `settings-designer` | `settings/designer.json` | 껍데기 `shell-state.json` | `tabs`(열어 둔 탭·마지막 탭 — 볼트와 이 PC 파일 **둘 다** 쓴다) |
//! | `settings-note` | `settings/note.json` | 노트 탭 localStorage | [`NOTE_KEYS`] |
//! | `settings-pad` | `settings/pad.json` | 패드 탭 localStorage | [`PAD_KEYS`] |
//! | `settings-colors` | `settings/app-colors.txt` | 색 파일(`ergo_common::app_colors` 기본 자리) | 테마·대표색(`vault::apply` 가 `ERGO_COLORS_DIR` 를 걸어 준다) |
//! 허브 설정은 1단계가 이미 `.ergo/hub/settings` 로 옮겼다(허브 자료 폴더 안) — 여기서 다시 하지 않는다.
//!
//! **PC 에 남기는 것**(까닭): 볼트 위치(`vault_dir`·`vault_auto`)와 `settings.json` 전부(`update_on_start`·업데이트 확인 폴더·건너뛴 판·마지막 결과·옛 패드 폴더 — 볼트를 찾는 열쇠·이 PC 의 경로·상태, 허브와 같게) ·
//! 창 자리·크기·최대화(`shell-state.json` 의 `window` — 이 화면·모니터에 묶임, 4b `device_keys` 와 같은 기준) · 동기화 `config.json`·`secret.json`·`state.json`(이 기기의 연결·열쇠) ·
//! 패드 `ui-state.json`(열린 문서의 PC 경로·인정 경로)·`trusted.json`·팩·믿는 키·저널(보안·이 PC 경로) ·
//! 노트 `odyssey.lastVault`(이 PC 저장소의 볼트 id)·`odyssey.settings.cat`·`odyssey.tray.told`(이 화면에서 본 것) · 웹뷰 저장소 자체·업데이트 풀기 폴더·로그·캐시(R0740 `models/` 포함).
//!
//! **웹 쪽(노트·패드)** — 볼트가 원본이다. 둘은 설정을 localStorage 에 동기로 읽으므로 코드를 고치지 않고 껍데기가 웹뷰를 만들 때 시작 스크립트(`settings_init.js`)를 넣는다. 스크립트는 영역마다 세 갈래 중 하나로 돈다([`WebState::mode`]):
//!  · `first` — `migrated.json` 에 그 영역 기록이 없다(첫 옮기기): 볼트에 있는 칸은 볼트 값으로 localStorage 를 채우고, 볼트에 없는 칸은 이 PC 값을 볼트로 **한 번** 복사한다(파일이 없거나 깨졌어도 같다 — 깨진 파일은 `<이름>.broken-<시각>` 으로 옆에 둔다).
//!  · `sync` — 기록이 있고 파일을 읽었다: 볼트가 이긴다. 볼트에 있는 칸은 이 PC 에 채우고, **볼트에 없는 칸은 이 PC 에서도 지운다**(다른 PC 의 '기본값'이 퍼지게). 이 PC 에서 바뀐 칸만 칸별 `set`·`remove` 로 볼트에 쓴다 — 통째로 맞추지 않는다.
//!  · `hold` — 기록은 있는데 파일이 없거나(동기화 폴더가 아직 안 내려받음 등)·깨졌거나·못 읽었다: 이번 실행은 이 영역을 건드리지 않는다. 이 PC 값 그대로, 볼트에 새로 쓰지 않고, 바뀐 칸만 대기 목록에 쌓는다(로그 한 줄만, 화면 안내 없음).
//! 쓰기에 실패한 칸은 대기 목록(localStorage `__ergoSettingsPending:<영역>` = 칸 → 값|null)에 남기고 다음 시작 때 **그 칸만** 다시 보낸다 — 다른 칸은 건드리지 않고, 대기 칸은 볼트 값보다 대기 값이 먼저다.
//! 볼트 폴더(`.ergo`)가 없으면 아무것도 만들지 않는다.
//! 한계: 단독 앱·옛 판으로 되돌리면 그 사이 볼트로만 간 설정은 옛 자리에 없다(옛 자리는 복사만 해서 그 시점 값이 남아 있을 뿐). 같은 볼트를 쓰는 두 번째 PC 는 기록이 이미 있어 첫 옮기기를 하지 않는다 — 그 PC 의 옛 설정은 볼트 값으로 바뀐다(볼트가 원본).
//!
//! **색 파일**: `vault::apply` 가 `ERGO_COLORS_DIR` 를 걸어 껍데기·노트·패드·허브가 `<볼트>/.ergo/settings/app-colors.txt` 를 같이 쓴다. 첫 복사가 실패하면 환경 값을 걸지 않는다(다음 실행에 다시 복사). 볼트를 해제하거나 바꿀 때는 볼트 색 파일을 이 PC 옛 자리로도 한 번 써 둔다([`mirror_colors_to_pc`]).
//! 실행 중 볼트 폴더가 사라지면 환경 값을 풀어 이 PC 옛 자리로 돌린다(`vault::watch_colors` — orca-ui `write_to` 가 폴더를 되살리지 못하게).

#[cfg(not(mobile))]
use crate::vault::{self, ERGO_DIR};
// 폰(R0739 4e)은 `vault.rs`(데스크톱 볼트 상태)가 없다 — 기록·경로 같음만 있는 `vault_record` 를 같은 이름으로 쓴다
#[cfg(mobile)]
use crate::vault_record::{self as vault, ERGO_DIR};
use serde_json::{json, Map, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};
#[cfg(not(mobile))]
use tauri::{AppHandle, Manager, Webview};
#[cfg(mobile)]
use tauri::AppHandle;

/// 볼트 안 설정 폴더 이름(`<볼트>/.ergo/settings/`)
pub const DIR: &str = "settings";
/// 노트·패드가 볼트로 옮기는 localStorage 칸(흰 목록)과 칸 하나의 바이트 상한 — **동기화 엔진의 `settings/` 영역과 한 벌**이다(R0746 나5 결함 찾기 1회차: 세 곳에 따로 있던 목록이 어긋났다).
/// 노트 [`NOTE_KEYS`] = 카드 바탕 진하기·원문 수정·내보내기 용지·필기 도구, 패드 [`PAD_KEYS`] = 카드 바탕 진하기·작업대 옆 판 고정·팩 결과 설명 보이기(R0749, "0" = 숨김, 없음 = 보임)
pub use drawbom_core::todosync::settingsarea::{MAX_VALUE, NOTE_KEYS, PAD_KEYS};

/// 껍데기 설정 파일(`designer.json`) 자리 — 볼트를 쓰는 실행에서만(`vault::apply` 가 건다)
static DESIGNER: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn dir_of(vault: &Path) -> PathBuf {
    vault.join(ERGO_DIR).join(DIR)
}

fn file_of(vault: &Path, name: &str) -> PathBuf {
    dir_of(vault).join(format!("{name}.json"))
}

/// 기록(`migrated.json`)에 쓰는 영역 이름
pub fn record_name(name: &str) -> String {
    format!("settings-{name}")
}

/// 칸 목록(웹 쪽 영역 `note`·`pad` 만)
pub fn keys_of(area: &str) -> Option<&'static [&'static str]> {
    match area {
        "note" => Some(NOTE_KEYS),
        "pad" => Some(PAD_KEYS),
        _ => None,
    }
}

// ---- 파일 읽기·쓰기(순수) -------------------------------------------------------------------------------------------------

/// 파일 읽기·쓰기·잠금은 동기화 엔진의 `settings/` 영역(`todosync::settingsarea`)과 **같은 것**을 쓴다(R0746 나5) — 앱의 칸 쓰기와 맞춤의 쓰기가 같은 잠금 안에서 읽고-고치고-쓰고,
/// 둘 다 임시 파일(이름이 겹치지 않음) → 이름 바꾸기로 바꾼다. 볼트 폴더(`.ergo`)가 없으면 아무것도 만들지 않는다
pub use drawbom_core::todosync::settingsarea::{lock, read_state, write_object, FileState};

/// 깨진 파일은 지우지 않고 `<이름>.broken-<시각>` 으로 옆에 둔다 — 새로 쓰기 전에
fn set_aside(path: &Path) -> io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut aside = path.with_extension(format!("json.broken-{stamp}"));
    let mut n = 1;
    while aside.exists() {
        aside = path.with_extension(format!("json.broken-{stamp}-{n}"));
        n += 1;
    }
    fs::rename(path, &aside)?;
    Ok(aside)
}

/// 쓰기 전 읽기: 없으면 빈 객체(`fresh`), 깨졌으면 옆으로 치우고 빈 객체, 못 읽으면 Err
fn load_for_write(path: &Path) -> Result<(Map<String, Value>, bool), String> {
    match read_state(path) {
        FileState::Ok(m) => Ok((m, false)),
        FileState::Missing => Ok((Map::new(), true)),
        FileState::Broken(why) => {
            let aside = set_aside(path).map_err(|e| format!("{why} — 옆으로 치우지 못했어요: {e}"))?;
            eprintln!("[ErgoDesigner] {why} — {} 로 옆에 두고 새로 씁니다", aside.display());
            Ok((Map::new(), true))
        }
        FileState::Unreadable(why) => Err(why),
    }
}

fn lenient(path: &Path) -> Option<Map<String, Value>> {
    match read_state(path) {
        FileState::Ok(m) => Some(m),
        _ => None,
    }
}

// ---- 껍데기(디자이너) 영역 -------------------------------------------------------------------------------------------------

/// PC 의 `shell-state.json` 에서 볼트로 갈 칸(열어 둔 탭·마지막 탭)만 모은다 — 옛 자리는 읽기만 한다. 원본에 해당 칸이 없으면 빈 객체.
/// `update_on_start` 등 `settings.json` 칸은 이 PC 에 둔다(허브와 같게 — 결함 찾기 1회차 11번).
fn designer_source(state_dir: &Path) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(t) = lenient(&state_dir.join("shell-state.json")).and_then(|s| s.get("tabs").cloned()) {
        if t.get("open").and_then(Value::as_array).is_some_and(|a| !a.is_empty()) || t.get("active").is_some_and(|a| !a.is_null()) {
            out.insert("tabs".into(), t);
        }
    }
    out
}

/// 한 번 복사한다(`vault::migrate` 가 부름): 원본에 칸이 없으면 None(기록 없음), 볼트에 이미 있으면 `Ok(Some((0,false)))`(건너뜀), 복사하면 `Ok(Some((칸 수, true)))`
pub fn migrate_designer(state_dir: &Path, vault: &Path) -> io::Result<Option<(u64, bool)>> {
    let _one = lock();
    let src = designer_source(state_dir);
    if src.is_empty() {
        return Ok(None);
    }
    let dst = file_of(vault, "designer");
    if dst.exists() {
        return Ok(Some((0, false)));
    }
    write_object(&dst, &src)?;
    Ok(Some((src.len() as u64, true)))
}

/// 이 실행의 껍데기 설정 파일을 정한다(볼트를 쓰는 실행에서만 Some)
pub fn set_designer_file(p: Option<PathBuf>) {
    *DESIGNER.lock().unwrap_or_else(|e| e.into_inner()) = p;
}

pub fn designer_file() -> Option<PathBuf> {
    DESIGNER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// 볼트의 껍데기 설정(없거나 깨졌으면 빈 객체)
pub fn designer_values_at(path: &Path) -> Map<String, Value> {
    lenient(path).unwrap_or_default()
}

/// 볼트의 껍데기 설정 몇 칸을 바꿔 쓴다(다른 칸은 그대로). **값이 그대로면 파일을 쓰지 않는다**(끝낼 때마다 다시 쓰지 않게). 깨졌으면 옆으로 치우고 새로 쓴다. 볼트 폴더가 없으면 아무것도 만들지 않고 Err
pub fn designer_put_at(path: &Path, updates: &[(&str, Value)]) -> Result<(), String> {
    let _one = lock();
    // 다른 영역과 같게(3회차 4번): 기록이 있는데 파일이 없거나 깨졌으면(동기화 폴더가 아직 안 내려받음 등) 새로 만들지 않는다 — 기록을 못 읽어도 쓰지 않는다. `<볼트>/.ergo/settings/designer.json` 꼴일 때만 본다
    if let Some(vault) = path.parent().and_then(Path::parent).and_then(Path::parent) {
        match recorded_of(vault, &record_name("designer")) {
            None => return Err("복사 기록(migrated.json)을 읽지 못해 쓰지 않았어요".into()),
            Some(r) if r.any() && matches!(read_state(path), FileState::Missing | FileState::Broken(_)) => {
                return Err(format!("볼트에 디자이너 설정 파일이 없거나 깨져 있어 쓰지 않았어요({}) — 기록이 있어 새로 만들지 않아요", path.display()));
            }
            _ => {}
        }
    }
    let (mut m, fresh) = load_for_write(path)?;
    let mut changed = fresh && !updates.is_empty();
    for (k, v) in updates {
        if m.get(*k) != Some(v) {
            m.insert((*k).to_string(), v.clone());
            changed = true;
        }
    }
    if !changed {
        return Ok(());
    }
    write_object(path, &m).map_err(|e| format!("볼트 설정을 쓰지 못했어요({}): {e}", path.display()))
}

// ---- 웹(노트·패드) 영역 -------------------------------------------------------------------------------------------------

/// 웹 영역의 값(문자열만, 칸 목록에 있는 것만)
fn string_values(m: &Map<String, Value>, keys: &[&str]) -> Map<String, Value> {
    m.iter().filter(|(k, v)| keys.contains(&k.as_str()) && v.is_string()).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// 웹뷰를 만들 때 쥐여 줄 상태 — `file`: ok(값을 읽음)·missing(없음)·broken(깨짐)·unreadable(모름). `mode`: 시작 스크립트가 이번 실행에서 이 영역을 어떻게 다룰지(위 모듈 설명 `first`·`sync`·`hold`)
pub struct WebState {
    pub file: &'static str,
    pub mode: &'static str,
    pub values: Map<String, Value>,
}

/// 그 영역의 복사 기록 — 없음 · 탭이 가져옴(`Imported`) · **동기화 엔진이 파일을 만들며 남긴 것**(`Engine`, `from: "sync"` — 탭의 첫 가져오기는 아직이다)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rec {
    Absent,
    Imported,
    Engine,
}

impl Rec {
    /// 기록이 있나 — 파일이 없을 때 새로 만들지 않는 보호는 엔진이 남긴 기록에도 건다
    fn any(self) -> bool {
        self != Rec::Absent
    }
}

/// 파일 상태와 '그 영역 기록'으로 갈래를 정한다 — 탭이 가져온 기록이 있는데 파일을 못 쓰는 상태면 `hold`(볼트에 새로 쓰지 않는다), 기록이 없으면 첫 옮기기(`first`, 못 읽는 경우만 `hold`).
/// **엔진이 만든 기록은 파일이 읽히면 '기록 없음' 처럼 첫 옮기기**(이 기기에만 있는 칸이 볼트로 올라가고, 볼트 값이 이 기기 화면 값을 지우지 않게 — 2회차 r2a_1), 파일이 없거나 깨졌으면 `hold`.
/// `recorded` 가 None 이면 기록(`migrated.json`) 자체를 못 읽었다(잠금·전송 중 잘림·깨짐) — 모르는 것은 건드리지 않는다: `hold`(3회차 2번)
fn mode_of(recorded: Option<Rec>, file: &str) -> &'static str {
    match (recorded, file) {
        (None, _) => "hold",
        (Some(Rec::Imported), "ok") => "sync",
        (Some(Rec::Absent), "unreadable") => "hold",
        (Some(Rec::Absent), _) | (Some(Rec::Engine), "ok") => "first",
        (Some(_), _) => "hold",
    }
}

/// 그 영역 기록 — 기록을 못 읽으면 None
fn recorded_of(vault: &Path, name: &str) -> Option<Rec> {
    let rec = vault::try_read_record(vault).ok()?;
    Some(match rec.get(name) {
        None => Rec::Absent,
        Some(e) if e.get("from").and_then(Value::as_str) == Some(vault::FROM_SYNC) => Rec::Engine,
        Some(_) => Rec::Imported,
    })
}

pub fn web_state(vault: &Path, area: &str) -> Option<WebState> {
    let keys = keys_of(area)?;
    let (file, values) = match read_state(&file_of(vault, area)) {
        FileState::Ok(m) => ("ok", string_values(&m, keys)),
        FileState::Missing => ("missing", Map::new()),
        FileState::Broken(_) => ("broken", Map::new()),
        FileState::Unreadable(_) => ("unreadable", Map::new()),
    };
    Some(WebState { file, mode: mode_of(recorded_of(vault, &record_name(area)), file), values })
}

/// 이번 실행에서 `hold` 로 연 영역 탭(웹뷰를 만들 때 적는다) — 상태 점은 디스크가 아니라 '이번에 실제로 건드리지 않고 있는 탭'을 따라간다(R0746 결함 찾기 4: 파일이 내려와도 열린 탭은 아직 hold 인 채다)
static HELD_NOW: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

fn note_open(held: &mut Vec<&'static str>, area: &'static str, mode: &str) {
    held.retain(|a| *a != area);
    if mode == "hold" {
        held.push(area);
    }
}

/// 동기화(`todosync::settingsarea`)가 이번 실행에서 볼트 설정 파일을 바꾼 영역(`note`·`pad`·`colors`) — 노트·패드 탭은 시작 때 한 번 읽으므로 '다시 시작하면 적용'을 막대가 알린다(R0746 나5).
/// 색은 앱이 창을 다시 볼 때 스스로 다시 읽으므로 알림 대상이 아니다. 라이브 적용은 하지 않는다 — 앱의 칸 쓰기와 겹쳐 칸을 잃을 수 있어서(연동.md 26절)
static ARRIVED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

pub fn note_arrived(name: &str) {
    let Some(name) = ["note", "pad"].into_iter().find(|n| *n == name) else { return };
    let mut a = ARRIVED.lock().unwrap_or_else(|e| e.into_inner());
    if !a.contains(&name) {
        a.push(name);
    }
}

/// 동기화가 바꿔 놓아 다시 시작해야 적용되는 영역(보류 영역 `held_areas` 와는 따로 센다)
pub fn settings_arrived() -> Vec<&'static str> {
    ARRIVED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// 보류 중인 영역과, 그중 볼트 파일이 이제 읽혀 '다시 시작하면 적용되는' 영역 — 막대 상태 점이 알린다(R0743 신호). `(영역, 파일이 내려왔나)`
pub fn held_areas(vault: &Path) -> Vec<(&'static str, bool)> {
    held_report(&HELD_NOW.lock().unwrap_or_else(|e| e.into_inner()), vault)
}

fn held_report(held: &[&'static str], vault: &Path) -> Vec<(&'static str, bool)> {
    ["note", "pad"].into_iter().filter(|a| held.contains(a)).map(|a| (a, web_state(vault, a).is_some_and(|s| s.mode != "hold"))).collect()
}

/// **첫 옮기기**(그 영역 기록이 없을 때 한 번): 이 PC localStorage 값을 볼트로 복사한다. 볼트에 이미 있는 칸은 볼트가 이기고 없는 칸만 보낸 값으로 채운다(볼트 값을 덮지 않음). 파일이 없으면 보낸 값으로 새로 만들고,
/// 깨졌으면 옆으로 치우고 새로 만든다. 못 읽으면 Err(아무것도 안 함). 보낼 값이 하나도 없으면 아무것도 안 한다(기록 없음). **기록이 이미 있으면 아무것도 쓰지 않는다**(`skipped-recorded`) —
/// 그 뒤 PC → 볼트는 칸별 [`set_web`] 뿐이다(통째로 맞추지 않는다).
/// 돌려줌: (status, 볼트가 원본이 된 뒤의 값)
pub fn import_web(vault: &Path, area: &str, values: &Map<String, Value>) -> Result<(&'static str, Map<String, Value>), String> {
    let keys = keys_of(area).ok_or("모르는 설정 영역이에요")?;
    let _one = lock();
    let path = file_of(vault, area);
    let name = record_name(area);
    match recorded_of(vault, &name) {
        None => return Err("복사 기록(migrated.json)을 읽지 못해 쓰지 않았어요".into()),
        Some(Rec::Absent) => {}
        // 엔진이 만든 파일(기록 `from: "sync"`)은 읽히는 동안 탭의 첫 가져오기를 거친다 — 이 기기에만 있는 칸이 볼트로 올라간다. 없거나 깨졌으면 쓰지 않는다
        Some(Rec::Engine) if matches!(read_state(&path), FileState::Ok(_)) => {}
        Some(_) => return Ok(("skipped-recorded", lenient(&path).map(|m| string_values(&m, keys)).unwrap_or_default())),
    }
    let (mut m, fresh) = load_for_write(&path)?;
    let mut changed = 0usize;
    for (k, v) in values {
        if !keys.contains(&k.as_str()) {
            continue;
        }
        match v {
            Value::String(s) if s.len() > MAX_VALUE => {} // 상한을 넘는 칸 하나가 첫 가져오기 전체를 막지 않게 그 칸만 건너뛴다(이 PC 에 그대로 남는다)
            Value::String(_) if !m.contains_key(k) => {
                m.insert(k.clone(), v.clone());
                changed += 1;
            }
            _ => {}
        }
    }
    if changed > 0 || (fresh && !m.is_empty()) {
        write_object(&path, &m).map_err(|e| format!("설정을 볼트에 쓰지 못했어요: {e}"))?;
    }
    let vals = string_values(&m, keys);
    if fresh && vals.is_empty() {
        return Ok(("empty", vals));
    }
    let status = if fresh { "copied" } else { "skipped-exists" };
    let n = if fresh { vals.len() } else { 0 };
    vault::record_import(vault, &name, json!({ "status": status, "from": "localStorage", "files": n }));
    Ok((status, vals))
}

/// 칸 하나를 쓴다(값이 None 이면 지움) — 이 PC 에서 바뀐 칸만 볼트로 가는 유일한 길. 못 읽으면 Err.
/// **기록이 있는데 파일이 없거나 깨졌으면 쓰지 않고 Err**(동기화 폴더가 아직 안 내려받았을 수 있다 — 옛 값으로 파일을 새로 만들지 않는다). 기록이 없을 때만 파일을 새로 만들고(첫 옮기기가 비어 있던 경우), 깨졌으면 옆으로 치우고 새로 쓴다
pub fn set_web(vault: &Path, area: &str, key: &str, value: Option<&str>) -> Result<(), String> {
    let keys = keys_of(area).ok_or("모르는 설정 영역이에요")?;
    if !keys.contains(&key) {
        return Err(format!("이 칸은 볼트에 두지 않아요: {key}"));
    }
    if value.is_some_and(|v| v.len() > MAX_VALUE) {
        return Err("값이 너무 커요".into());
    }
    let _one = lock();
    let path = file_of(vault, area);
    let name = record_name(area);
    let Some(recorded) = recorded_of(vault, &name) else { return Err("복사 기록(migrated.json)을 읽지 못해 쓰지 않았어요".into()) };
    if recorded.any() && matches!(read_state(&path), FileState::Missing | FileState::Broken(_)) {
        return Err(format!("볼트에 {area} 설정 파일이 없거나 깨져 있어 쓰지 않았어요(기록이 있어 새로 만들지 않아요)"));
    }
    let (mut m, fresh) = load_for_write(&path)?;
    let before = m.get(key).cloned();
    match value {
        Some(v) => m.insert(key.into(), Value::String(v.into())),
        None => m.remove(key),
    };
    if fresh && m.is_empty() {
        return Ok(()); // 없는 파일에서 칸을 지우는 일 — 만들 것이 없다
    }
    if !fresh && m.get(key) == before.as_ref() {
        return Ok(()); // 같은 값 — 다시 쓰지 않는다
    }
    write_object(&path, &m).map_err(|e| format!("설정을 볼트에 쓰지 못했어요: {e}"))?;
    vault::record_put(vault, &name, json!({ "status": "copied", "from": "localStorage", "files": m.len() }));
    Ok(())
}

// ---- 색 파일 ----------------------------------------------------------------------------------------------------------------

/// 볼트 색 파일(`settings/app-colors.txt`)을 이 PC 옛 색 자리(`pc`)로 한 번 써 둔다 — 볼트를 해제하거나 바꾼 뒤 다음 실행이 옛 PC 파일의 낡은 색으로 뜨지 않게(탭 목록 이중 쓰기와 같은 생각).
/// 볼트에 색 파일이 없거나 이미 같으면 쓰지 않는다(Ok(false)). 임시 파일 → 이름 바꾸기. 같은 파일이면 건드리지 않는다
pub fn mirror_colors_to_pc(vault: &Path, pc: &Path) -> io::Result<bool> {
    let src = dir_of(vault).join(ergo_common::app_colors::FILE_NAME);
    if !src.is_file() || vault::same_path(&src, pc) {
        return Ok(false);
    }
    let bytes = fs::read(&src)?;
    if fs::read(pc).is_ok_and(|now| now == bytes) {
        return Ok(false);
    }
    if let Some(dir) = pc.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let tmp = pc.with_extension("txt.tmp");
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, pc).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(true)
}

/// 환경 값(`ERGO_COLORS_DIR`)이 이 볼트 설정 폴더를 가리키는데 볼트 뿌리 폴더(`.ergo` 의 부모의 `.ergo`)가 없으면 값을 푼다 — 색 쓰기(`app_colors::write_to`)가 `create_dir_all` 로 사라진 볼트를 되살리지 못하게,
/// 이 PC 옛 자리로 돌린다. 풀었으면 true. shortcut: 리눅스에서 환경 값 지우기는 다른 실이 같은 때 읽으면 안전하지 않다(C 쪽 getenv) — 볼트가 사라진 드문 때에 한 번뿐이라 받아들인다, 문제가 보이면 색 쓰기 쪽에서 확인하도록 orca-ui 를 고친다
pub fn release_colors_env_if_gone(vault: &Path) -> bool {
    let want = dir_of(vault);
    if vault.join(ERGO_DIR).is_dir() || std::env::var_os(ergo_common::app_colors::DIR_ENV).map(PathBuf::from).as_deref() != Some(want.as_path()) {
        return false;
    }
    std::env::remove_var(ergo_common::app_colors::DIR_ENV);
    true
}

// ---- 껍데기 명령·시작 스크립트 -------------------------------------------------------------------------------------------------

#[cfg(not(mobile))]
/// 부른 웹뷰가 그 영역의 탭인가(노트 탭은 `note`, 패드 탭은 `pad` 만) — 다른 탭의 설정을 못 건드리게
fn caller_ok(webview: &Webview, area: &str) -> Result<(), String> {
    if keys_of(area).is_some() && webview.label() == crate::tabs::tab_label(area) {
        Ok(())
    } else {
        Err("이 영역의 설정은 그 탭만 쓸 수 있어요".into())
    }
}

#[cfg(not(mobile))]
fn root_of(app: &AppHandle) -> Result<PathBuf, String> {
    app.state::<vault::Vault>().active_dir().ok_or_else(|| "쓰는 볼트가 없어요".to_string())
}

/// 노트·패드 탭 시작 스크립트가 **첫 옮기기**(그 영역 기록이 없을 때, `mode: "first"`)에만 부른다 — 지금 localStorage 값 중 볼트에 없는 칸을 볼트로 복사한다. 기록이 있으면 아무것도 쓰지 않는다.
/// 파일을 읽고 쓰는 일이라 주 스레드를 막지 않게 별도 스레드에서 한다(async 명령). 답: `{status, values}`
#[cfg(not(mobile))]
#[tauri::command]
pub async fn ergo_settings_import(app: AppHandle, webview: Webview, area: String, values: Map<String, Value>) -> Result<Value, String> {
    caller_ok(&webview, &area)?;
    let root = root_of(&app)?;
    let a = area.clone();
    let res = tauri::async_runtime::spawn_blocking(move || import_web(&root, &a, &values)).await.map_err(|e| e.to_string())?;
    match res {
        Ok((status, vals)) => {
            if status == "copied" {
                app.state::<vault::Vault>().note_area(if area == "note" { "settings-note" } else { "settings-pad" }, vals.len() as u64);
            }
            Ok(json!({ "status": status, "values": vals }))
        }
        Err(e) => Err(app.state::<vault::Vault>().settings_failed(e)),
    }
}

/// 노트·패드 탭이 설정 칸 하나를 바꿀 때(`setItem`·`removeItem` 을 가로채)와 앞서 못 보낸 칸(대기 목록)을 다시 보낼 때 부른다. `value` 가 null 이면 지운다.
/// 실패하면 오류를 돌려주고(웹이 그 칸만 대기 목록에 남긴다) 설정 탭에 한 번 알린다
#[cfg(not(mobile))]
#[tauri::command]
pub async fn ergo_settings_set(app: AppHandle, webview: Webview, area: String, key: String, value: Option<String>) -> Result<(), String> {
    caller_ok(&webview, &area)?;
    let root = root_of(&app)?;
    let res = tauri::async_runtime::spawn_blocking(move || set_web(&root, &area, &key, value.as_deref())).await.map_err(|e| e.to_string())?;
    res.map_err(|e| app.state::<vault::Vault>().settings_failed(e))
}

/// 웹뷰를 만들 때 붙일 시작 스크립트 — 볼트를 쓰는 실행의 노트·패드 탭에만(아니면 None: 옛 자리 그대로)
#[cfg(not(mobile))]
pub fn init_script(app: &AppHandle, tab_id: &str) -> Option<String> {
    let root = app.state::<vault::Vault>().active_dir()?;
    let before = HELD_NOW.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let script = script_for(&root, tab_id);
    if *HELD_NOW.lock().unwrap_or_else(|e| e.into_inner()) != before {
        crate::status::changed(app); // 보류가 생기거나 걷히면 막대 점이 바로 따라온다(결함 찾기 2회차 3)
    }
    script
}

fn script_for(root: &Path, tab_id: &str) -> Option<String> {
    let cfg = cfg_for(root, tab_id)?;
    Some(include_str!("settings_init.js").replace("__ERGO_SETTINGS__", &cfg.to_string()))
}

/// 시작 스크립트에 쥐여 줄 값 — 영역·칸 목록·볼트 파일 상태·갈래·볼트 값(`settings_init.js` 머리 설명). 보류(`hold`)면 까닭을 한 줄 남기고 이번 실행의 보류 목록에 적는다
fn cfg_for(root: &Path, tab_id: &str) -> Option<Value> {
    let st = web_state(root, tab_id)?;
    if let Some(a) = ["note", "pad"].into_iter().find(|a| *a == tab_id) {
        note_open(&mut HELD_NOW.lock().unwrap_or_else(|e| e.into_inner()), a, st.mode);
    }
    if st.mode == "hold" {
        // 화면 안내는 없다 — 기록은 있는데 볼트 파일을 못 쓰는 상태(또는 기록 자체를 못 읽음)(동기화 폴더가 아직 안 내려받았을 수 있다). 이번 실행은 이 PC 값 그대로 두고 바뀐 칸만 대기 목록에 쌓는다
        eprintln!("[ErgoDesigner] {tab_id} 설정: 볼트 파일({}) 또는 복사 기록을 쓸 수 없는 상태라 이번 실행은 건드리지 않아요 — 바뀐 칸만 모아 두었다가 다음에 보내요", st.file);
    }
    Some(json!({ "area": tab_id, "keys": keys_of(tab_id)?, "file": st.file, "mode": st.mode, "values": st.values }))
}

// ---- 폰(R0739 4e) ----------------------------------------------------------------------------------------------------------------
// 폰은 앱 화면이 한 웹뷰 안 iframe 이라 시작 스크립트 하나를 모든 프레임에 붙이고(`initialization_script_for_all_frames`) 스크립트가 프레임 경로(`/note/`·`/pad/`)로 영역을 고른다(`settings_init.js` 의 `frames`).
// 볼트는 앱 전용 폴더의 한 볼트 하나(`phone::vault_dir`). 부른 iframe 이 어느 앱인지는 Rust 가 알 수 없어(조사 B1) 영역 이름이 알려진 것인지만 본다 — 쓰는 곳은 그 영역의 칸 목록뿐(`keys_of`)이고 폰 한 볼트의 `.ergo/settings/` 안이다.

/// 두 영역의 시작 스크립트 하나 — 볼트를 읽을 수 없거나 영역이 없으면 None(옛 자리 그대로). 값은 앱을 켤 때 한 번 읽는다(그 뒤 동기화가 받은 값은 다음에 켤 때 적용)
#[cfg(mobile)]
pub fn phone_init_script(root: &Path) -> Option<String> {
    let frames: Map<String, Value> = ["note", "pad"].into_iter().filter_map(|a| cfg_for(root, a).map(|c| (a.to_string(), c))).collect();
    if frames.is_empty() {
        return None;
    }
    Some(include_str!("settings_init.js").replace("__ERGO_SETTINGS__", &json!({ "frames": frames, "nonce": start_nonce() }).to_string()))
}

/// 이 앱 켜짐의 표식 — 프로세스마다 다르다(`settings_init.js` 가 같은 켜짐에서 웹뷰만 새로 만들어졌을 때 볼트 값을 다시 채우지 않게). 앱을 새로 켜면 달라져 볼트 값을 다시 채운다
#[cfg(mobile)]
fn start_nonce() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    format!("{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()))
}

/// 폰: 노트·패드 iframe 의 첫 옮기기(`settings_init.js` 가 부른다) — 데스크톱 `ergo_settings_import` 와 같은 답 `{status, values}`
#[cfg(mobile)]
#[tauri::command(async)]
pub fn ergo_settings_import(app: AppHandle, area: String, values: Map<String, Value>) -> Result<Value, String> {
    let root = crate::phone::vault_dir(&app)?;
    import_web(&root, &area, &values).map(|(status, vals)| json!({ "status": status, "values": vals }))
}

/// 폰: 설정 칸 하나를 볼트에 쓴다(값이 null 이면 지운다) — 데스크톱 `ergo_settings_set` 과 같다. 실패하면 오류를 돌려주고 웹이 그 칸만 대기 목록에 남긴다
#[cfg(mobile)]
#[tauri::command(async)]
pub fn ergo_settings_set(app: AppHandle, area: String, key: String, value: Option<String>) -> Result<(), String> {
    let root = crate::phone::vault_dir(&app)?;
    set_web(&root, &area, &key, value.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("ergo-vset-{}-{tag}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        fs::create_dir_all(d.join(ERGO_DIR)).unwrap();
        d
    }
    fn obj(pairs: &[(&str, &str)]) -> Map<String, Value> {
        pairs.iter().map(|(k, v)| ((*k).to_string(), json!(v))).collect()
    }
    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        v.sort();
        v
    }

    /// 껍데기: 옛 탭 목록만 볼트로 가고(설정 칸·창 자리·볼트 위치는 이 PC 에) · 옛 파일은 그대로 · 두 번째는 덮지 않는다
    #[test]
    fn designer_copies_only_the_tabs_and_never_overwrites() {
        let (vault, old) = (tmp("d-v"), tmp("d-old"));
        fs::write(old.join("settings.json"), r#"{"update_on_start": false, "update_dir": "/x", "vault_dir": "/v", "update_skip": "9"}"#).unwrap();
        fs::write(old.join("shell-state.json"), r#"{"window": {"x":1,"y":2,"w":3,"h":4,"maximized":false}, "tabs": {"open": ["note","pad"], "active": "pad"}}"#).unwrap();
        let before = (fs::read(old.join("settings.json")).unwrap(), fs::read(old.join("shell-state.json")).unwrap());
        assert_eq!(migrate_designer(&old, &vault).unwrap(), Some((1, true)));
        let got = lenient(&file_of(&vault, "designer")).unwrap();
        assert_eq!(got["tabs"]["active"], json!("pad"));
        assert_eq!(got.len(), 1, "update_on_start·update_dir·vault_dir·window 는 이 PC 에 남는다(11번): {got:?}");
        assert_eq!(before, (fs::read(old.join("settings.json")).unwrap(), fs::read(old.join("shell-state.json")).unwrap()), "옛 자리는 그대로");
        write_object(&file_of(&vault, "designer"), &obj(&[("tabs", "고침")])).unwrap();
        assert_eq!(migrate_designer(&old, &vault).unwrap(), Some((0, false)));
        assert_eq!(lenient(&file_of(&vault, "designer")).unwrap()["tabs"], json!("고침"));
    }

    #[test]
    fn designer_without_a_source_records_nothing() {
        let (vault, old) = (tmp("n-v"), tmp("n-old"));
        assert_eq!(migrate_designer(&old, &vault).unwrap(), None);
        fs::write(old.join("settings.json"), r#"{"update_on_start": false}"#).unwrap();
        fs::write(old.join("shell-state.json"), r#"{"tabs": {"open": [], "active": null}}"#).unwrap();
        assert_eq!(migrate_designer(&old, &vault).unwrap(), None, "탭 목록이 비어 있으면 원본이 아니다 — update_on_start 는 원본이 아니다");
        assert!(!file_of(&vault, "designer").exists());
    }

    /// 10번: 같은 값이면 파일을 다시 쓰지 않는다
    #[test]
    fn designer_put_writes_only_when_something_changed() {
        let vault = tmp("dp");
        let f = file_of(&vault, "designer");
        designer_put_at(&f, &[("tabs", json!({"open": ["note"], "active": "note"}))]).unwrap();
        let stamp = fs::metadata(&f).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        designer_put_at(&f, &[("tabs", json!({"open": ["note"], "active": "note"}))]).unwrap();
        assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), stamp, "같은 값은 쓰지 않는다");
        designer_put_at(&f, &[("tabs", json!({"open": [], "active": null}))]).unwrap();
        assert_ne!(fs::metadata(&f).unwrap().modified().unwrap(), stamp);
    }

    /// 3번: 볼트 폴더(`.ergo`)가 없으면 설정 파일도 기록도 아무것도 만들지 않는다
    #[test]
    fn nothing_is_created_when_the_vault_folder_is_gone() {
        let gone = std::env::temp_dir().join(format!("ergo-vset-gone-{}", std::process::id()));
        assert!(!gone.exists());
        assert!(designer_put_at(&file_of(&gone, "designer"), &[("tabs", json!({}))]).is_err());
        assert!(set_web(&gone, "note", "odyssey.card", Some("1")).is_err());
        assert!(import_web(&gone, "note", &obj(&[("odyssey.card", "1")])).is_err());
        let old = tmp("g-old");
        fs::write(old.join("shell-state.json"), r#"{"tabs": {"open": ["note"], "active": "note"}}"#).unwrap();
        assert!(migrate_designer(&old, &gone).is_err());
        vault::record_put(&gone, "settings-note", json!({"status": "copied"}));
        assert!(!gone.exists(), "볼트 폴더를 되살리지 않는다");
        // 루트는 있어도 `.ergo` 가 없으면 `.ergo` 도 만들지 않는다
        let bare = std::env::temp_dir().join(format!("ergo-vset-bare-{}", std::process::id()));
        fs::create_dir_all(&bare).unwrap();
        assert!(set_web(&bare, "pad", "padWbDock", Some("1")).is_err());
        assert!(!bare.join(ERGO_DIR).exists());
    }

    /// 5번: 처음 가져올 때 볼트에 이미 값이 있으면 있는 칸은 볼트가 이기고 없는 칸만 이 PC 값으로 채운다(볼트 값을 덮지 않는다)
    #[test]
    fn first_import_into_a_vault_that_has_values_fills_only_the_missing_keys() {
        let vault = tmp("w5");
        write_object(&file_of(&vault, "note"), &obj(&[("odyssey.card", "볼트값")])).unwrap();
        let (st, vals) = import_web(&vault, "note", &obj(&[("odyssey.card", "PC값"), ("odyssey.rawEdit", "1"), ("odyssey.lastVault", "이 PC 것")])).unwrap();
        assert_eq!(st, "skipped-exists");
        assert_eq!((vals["odyssey.card"].clone(), vals["odyssey.rawEdit"].clone()), (json!("볼트값"), json!("1")), "있는 칸은 볼트, 없는 칸은 PC");
        assert!(!vals.contains_key("odyssey.lastVault"));
        assert_eq!(lenient(&file_of(&vault, "note")).unwrap()["odyssey.card"], json!("볼트값"));
        // 두 번째 가져오기는 아무것도 바꾸지 않는다
        let f = file_of(&vault, "note");
        let stamp = fs::metadata(&f).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        import_web(&vault, "note", &obj(&[("odyssey.card", "또 다른 PC값"), ("odyssey.rawEdit", "1")])).unwrap();
        assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), stamp);
    }

    /// 첫 옮기기(기록 없음): 파일이 없으면 이 PC 값으로 새로 만들고, 깨졌으면 옆에 두고 새로 쓰고, 못 읽으면(`unreadable`) 아무것도 안 한다 — 갈래(`mode`)도 맞게 나온다
    #[test]
    fn first_copy_creates_or_sets_aside_and_unknown_is_untouched() {
        let vault = tmp("w1");
        let s = web_state(&vault, "note").unwrap();
        assert_eq!((s.file, s.mode), ("missing", "first"));
        let (st, _) = import_web(&vault, "note", &obj(&[("odyssey.card", "30"), ("ergo.ink.tool", "{}")])).unwrap();
        assert_eq!(st, "copied");
        assert_eq!(lenient(&file_of(&vault, "note")).unwrap().len(), 2);
        assert_eq!(web_state(&vault, "note").unwrap().mode, "sync", "기록이 생기면 다음부터는 볼트가 원본");
        // 깨진 파일 + 기록 없음 → first, 가져오면 옆(.broken-)으로 치우고 새로 쓴다
        let v2 = tmp("w1b2");
        fs::create_dir_all(dir_of(&v2)).unwrap();
        fs::write(file_of(&v2, "note"), "{ 깨짐").unwrap();
        let s = web_state(&v2, "note").unwrap();
        assert_eq!((s.file, s.mode), ("broken", "first"));
        let (_, vals) = import_web(&v2, "note", &obj(&[("odyssey.card", "30")])).unwrap();
        assert_eq!(vals["odyssey.card"], json!("30"));
        let aside: Vec<String> = names(&dir_of(&v2)).into_iter().filter(|n| n.contains(".broken-")).collect();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert_eq!(fs::read_to_string(dir_of(&v2).join(&aside[0])).unwrap(), "{ 깨짐");
        // 못 읽는 파일('모름') — 파일 자리에 폴더를 두어 읽기 오류를 만든다: 아무것도 덮지 않고 Err, 갈래는 hold
        let v3 = tmp("w1c");
        fs::create_dir_all(file_of(&v3, "note")).unwrap();
        let s = web_state(&v3, "note").unwrap();
        assert_eq!((s.file, s.mode), ("unreadable", "hold"));
        assert!(import_web(&v3, "note", &obj(&[("odyssey.card", "1")])).is_err());
        assert!(set_web(&v3, "note", "odyssey.card", Some("1")).is_err());
        assert!(file_of(&v3, "note").is_dir());
    }

    /// R0746 나2: 설정 탭 [패드] 줄의 열쇠(팩 결과 설명 보이기) — "0" 만 저장하고 보임(기본)은 칸을 지우며 노트 영역에는 못 간다
    #[test]
    fn the_settings_tab_pad_explain_key_stores_only_off() {
        let vault = tmp("pad-explain-row");
        import_web(&vault, "pad", &obj(&[("padWbDock", "1")])).unwrap();
        set_web(&vault, "pad", "odyssey.pad.explain", Some("0")).unwrap();
        assert_eq!(web_state(&vault, "pad").unwrap().values.get("odyssey.pad.explain"), Some(&json!("0")));
        set_web(&vault, "pad", "odyssey.pad.explain", None).unwrap();
        assert!(web_state(&vault, "pad").unwrap().values.get("odyssey.pad.explain").is_none());
        assert!(set_web(&vault, "note", "odyssey.pad.explain", Some("0")).is_err());
    }

    /// 결함 3(R0743 2회차 `late`): 기록은 있는데 영역 파일이 없거나 깨졌으면(동기화 폴더가 아직 안 내려받음 등) 이번 실행은 그 영역을 건드리지 않는다 — 갈래 hold, 파일을 새로 만들지도 옆으로 치우지도 않는다
    #[test]
    fn a_recorded_area_whose_file_is_missing_or_broken_is_held_and_never_recreated() {
        let vault = tmp("late");
        vault::record_put(&vault, "settings-note", json!({"status": "copied"}));
        let s = web_state(&vault, "note").unwrap();
        assert_eq!((s.file, s.mode), ("missing", "hold"));
        assert!(set_web(&vault, "note", "odyssey.card", Some("10")).is_err());
        assert_eq!(import_web(&vault, "note", &obj(&[("odyssey.card", "10")])).unwrap().0, "skipped-recorded");
        assert!(!file_of(&vault, "note").exists(), "옛 값으로 파일을 새로 만들지 않는다");
        // 이 영역 탭을 hold 로 연 뒤에만 상태 점이 알린다(디스크가 아니라 열린 탭을 따른다)
        let mut held = vec![];
        assert!(held_report(&held, &vault).is_empty(), "탭을 hold 로 연 적이 없으면 알릴 것이 없다");
        note_open(&mut held, "note", "hold");
        assert_eq!(held_report(&held, &vault), vec![("note", false)], "기록만 있는 영역은 상태 점이 알린다");
        // 깨진 파일 + 기록 → hold, 옆으로 치우지 않고 그대로
        fs::create_dir_all(dir_of(&vault)).unwrap();
        fs::write(file_of(&vault, "note"), "{ 깨짐").unwrap();
        assert_eq!(web_state(&vault, "note").unwrap().mode, "hold");
        assert!(set_web(&vault, "note", "odyssey.card", Some("10")).is_err());
        assert_eq!(fs::read_to_string(file_of(&vault, "note")).unwrap(), "{ 깨짐");
        assert!(!names(&dir_of(&vault)).iter().any(|n| n.contains(".broken-")));
        // 파일이 내려오면(다른 PC 의 값) 그때부터는 sync
        write_object(&file_of(&vault, "note"), &obj(&[("odyssey.card", "다른 PC")])).unwrap();
        let s = web_state(&vault, "note").unwrap();
        assert_eq!((s.mode, s.values["odyssey.card"].clone()), ("sync", json!("다른 PC")));
        assert_eq!(held_report(&held, &vault), vec![("note", true)], "파일이 내려와도 열린 탭은 아직 hold 다 — 점은 남고 '다시 시작하면 적용'으로 글이 바뀐다");
        note_open(&mut held, "note", "sync"); // 다시 시작해 sync 로 열면 걷힌다
        assert!(held_report(&held, &vault).is_empty());
    }

    /// 결함 1·2(R0743 2회차 `pending`·`reset`): 이 PC → 볼트는 바뀐 칸만(칸별) — 다른 PC 가 쓴 칸을 덮지도 지우지도 않고, 첫 옮기기 뒤에는 통째 복사·'없는 칸 채움'이 없다
    #[test]
    fn a_cell_write_touches_only_that_cell_and_a_recorded_import_writes_nothing() {
        let vault = tmp("cell");
        import_web(&vault, "note", &obj(&[("odyssey.card", "30"), ("odyssey.rawEdit", "1")])).unwrap();
        // 다른 PC 가 칸을 바꾸고 하나를 기본값으로 되돌렸다
        set_web(&vault, "note", "odyssey.card", Some("55")).unwrap();
        set_web(&vault, "note", "odyssey.rawEdit", None).unwrap();
        set_web(&vault, "note", "odyssey.exportPaper", Some("a4")).unwrap();
        // 이 PC 가 대기 칸 하나만 다시 보낸다 — 다른 칸은 그대로
        set_web(&vault, "note", "ergo.ink.tool", Some("{}")).unwrap();
        let m = lenient(&file_of(&vault, "note")).unwrap();
        assert_eq!((m["odyssey.card"].clone(), m["odyssey.exportPaper"].clone(), m.contains_key("odyssey.rawEdit")), (json!("55"), json!("a4"), false), "{m:?}");
        // 기록이 있으면 import 는 쓰지 않는다 — 이 PC 의 옛 값으로 없는 칸을 채워 기본값을 되살리지 않는다
        let f = file_of(&vault, "note");
        let stamp = fs::metadata(&f).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let (st, vals) = import_web(&vault, "note", &obj(&[("odyssey.card", "30"), ("odyssey.rawEdit", "1")])).unwrap();
        assert_eq!(st, "skipped-recorded");
        assert!(!vals.contains_key("odyssey.rawEdit"));
        assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), stamp);
        // 같은 값을 다시 써도 파일은 그대로
        set_web(&vault, "note", "odyssey.card", Some("55")).unwrap();
        assert_eq!(fs::metadata(&f).unwrap().modified().unwrap(), stamp);
    }

    #[test]
    fn the_mode_follows_the_record_and_the_file_state() {
        use Rec::{Absent, Engine, Imported};
        for (recorded, file, want) in [
            (Some(Absent), "missing", "first"), (Some(Absent), "ok", "first"), (Some(Absent), "broken", "first"), (Some(Absent), "unreadable", "hold"),
            (Some(Imported), "ok", "sync"), (Some(Imported), "missing", "hold"), (Some(Imported), "broken", "hold"), (Some(Imported), "unreadable", "hold"),
            // 엔진이 만든 기록: 읽히는 파일은 이 탭의 첫 가져오기가 남았다, 없거나 깨졌으면 새로 만들지 않는다
            (Some(Engine), "ok", "first"), (Some(Engine), "missing", "hold"), (Some(Engine), "broken", "hold"), (Some(Engine), "unreadable", "hold"),
            (None, "ok", "hold"), (None, "missing", "hold"),
        ] {
            assert_eq!(mode_of(recorded, file), want, "recorded={recorded:?} file={file}");
        }
    }

    /// 3회차 2번: 기록(`migrated.json`)을 못 읽거나 깨졌으면 갈래는 hold — 볼트에 아무것도 쓰지 않고 기록도 덮지 않는다
    #[test]
    fn an_unknown_record_means_hold_and_nothing_is_written() {
        let vault = tmp("rec");
        write_object(&file_of(&vault, "note"), &obj(&[("odyssey.card", "30")])).unwrap();
        let rp = vault.join(ERGO_DIR).join("migrated.json");
        fs::write(&rp, "{\"settings-note\": {\"status\": \"cop").unwrap();
        let s = web_state(&vault, "note").unwrap();
        assert_eq!((s.file, s.mode), ("ok", "hold"), "기록을 모르면 파일이 읽혀도 hold");
        assert!(set_web(&vault, "note", "odyssey.rawEdit", Some("1")).is_err());
        assert!(import_web(&vault, "note", &obj(&[("odyssey.rawEdit", "1")])).is_err());
        assert!(designer_put_at(&file_of(&vault, "designer"), &[("tabs", json!({}))]).is_err());
        assert_eq!(fs::read_to_string(&rp).unwrap(), "{\"settings-note\": {\"status\": \"cop", "기록을 덮지 않는다");
        assert_eq!(lenient(&file_of(&vault, "note")).unwrap().len(), 1);
    }

    /// 3회차 4번: 기록이 있는데 designer.json 이 없거나 깨졌으면 새로 만들지 않는다(다른 영역과 같게)
    #[test]
    fn a_recorded_designer_file_that_is_missing_is_not_recreated() {
        let vault = tmp("dh");
        let f = file_of(&vault, "designer");
        designer_put_at(&f, &[("tabs", json!({"open": ["note"]}))]).unwrap(); // 기록 없이는 새로 만든다(첫 쓰기)
        vault::record_put(&vault, "settings-designer", json!({"status": "copied"}));
        fs::remove_file(&f).unwrap();
        assert!(designer_put_at(&f, &[("tabs", json!({"open": []}))]).is_err());
        assert!(!f.exists());
        fs::create_dir_all(dir_of(&vault)).unwrap();
        fs::write(&f, "{ 깨짐").unwrap();
        assert!(designer_put_at(&f, &[("tabs", json!({"open": []}))]).is_err());
        assert_eq!(fs::read_to_string(&f).unwrap(), "{ 깨짐");
        assert!(!names(&dir_of(&vault)).iter().any(|n| n.contains(".broken-")));
    }

    /// 4번: 볼트 색 파일을 이 PC 옛 자리로 한 번 써 둔다 — 같으면 안 쓰고, 볼트에 없으면 안 건드린다
    #[test]
    fn colors_are_mirrored_to_the_pc_place_once() {
        let (vault, pc) = (tmp("mc-v"), tmp("mc-pc").join("ergo").join("app-colors.txt"));
        assert!(!mirror_colors_to_pc(&vault, &pc).unwrap(), "볼트에 색 파일이 없으면 하지 않는다");
        assert!(!pc.exists());
        fs::create_dir_all(dir_of(&vault)).unwrap();
        fs::write(dir_of(&vault).join("app-colors.txt"), "# ergo app colors v1\nlauncher.theme=light\n").unwrap();
        fs::create_dir_all(pc.parent().unwrap()).unwrap();
        fs::write(&pc, "# 옛 PC 값\nlauncher.theme=dark\n").unwrap();
        assert!(mirror_colors_to_pc(&vault, &pc).unwrap());
        assert_eq!(fs::read_to_string(&pc).unwrap(), "# ergo app colors v1\nlauncher.theme=light\n");
        assert!(!mirror_colors_to_pc(&vault, &pc).unwrap(), "이미 같으면 다시 쓰지 않는다");
        assert!(!names(pc.parent().unwrap()).iter().any(|n| n.ends_with(".tmp")));
    }

    /// 5번: 볼트 폴더가 사라졌으면 환경 값을 풀어 이 PC 자리로 돌린다 — 있으면·다른 값이면 건드리지 않는다
    #[test]
    fn the_colors_env_is_released_only_when_the_vault_is_gone() {
        use ergo_common::app_colors::DIR_ENV;
        let vault = tmp("env");
        std::env::set_var(DIR_ENV, dir_of(&vault));
        assert!(!release_colors_env_if_gone(&vault), "볼트가 있으면 그대로");
        assert!(std::env::var_os(DIR_ENV).is_some());
        fs::remove_dir_all(vault.join(ERGO_DIR)).unwrap();
        std::env::set_var(DIR_ENV, "/사용자가/직접/정한/폴더");
        assert!(!release_colors_env_if_gone(&vault), "사용자가 따로 정한 값은 풀지 않는다");
        std::env::set_var(DIR_ENV, dir_of(&vault));
        assert!(release_colors_env_if_gone(&vault));
        assert!(std::env::var_os(DIR_ENV).is_none());
        assert!(!vault.join(ERGO_DIR).exists(), "푸는 일이 폴더를 되살리지 않는다");
    }

    #[test]
    fn web_import_copies_known_keys_once_and_then_the_vault_is_the_source() {
        let vault = tmp("w1b");
        let s = web_state(&vault, "note").unwrap();
        assert!(s.file == "missing" && s.values.is_empty());
        let (st, vals) = import_web(&vault, "note", &obj(&[("odyssey.card", "30"), ("odyssey.lastVault", "idb-1"), ("ergo.ink.tool", "{\"pen\":\"ball\"}")])).unwrap();
        assert_eq!(st, "copied");
        assert_eq!(vals.len(), 2, "이 PC 것(lastVault)은 안 간다: {vals:?}");
        let on_disk = lenient(&file_of(&vault, "note")).unwrap();
        assert!(!on_disk.contains_key("odyssey.lastVault"));
        assert_eq!(vault::read_record(&vault)["settings-note"]["status"], json!("copied"));
        assert_eq!(vault::read_record(&vault)["settings-note"]["files"], json!(2));
        let (st2, vals2) = import_web(&vault, "note", &obj(&[("odyssey.card", "55")])).unwrap();
        assert_eq!((st2, vals2["odyssey.card"].clone()), ("skipped-recorded", json!("30")));
        let s = web_state(&vault, "note").unwrap();
        assert!(s.file == "ok" && s.values["odyssey.card"] == json!("30"));
        assert!(import_web(&vault, "hub", &Map::new()).is_err());
        assert!(set_web(&vault, "pad", "odyssey.card", Some("1")).is_err(), "노트 칸은 패드 영역에 못 쓴다");
    }

    #[test]
    fn web_import_with_nothing_to_copy_leaves_no_trace_and_a_later_set_creates_the_file() {
        let vault = tmp("w2");
        assert_eq!(import_web(&vault, "pad", &Map::new()).unwrap().0, "empty");
        assert!(!file_of(&vault, "pad").exists() && !vault::read_record(&vault).contains_key("settings-pad"));
        set_web(&vault, "pad", "odyssey.pad.card", None).unwrap();
        assert!(!file_of(&vault, "pad").exists());
        set_web(&vault, "pad", "odyssey.pad.card", Some("20")).unwrap();
        assert_eq!(lenient(&file_of(&vault, "pad")).unwrap()["odyssey.pad.card"], json!("20"));
        assert_eq!(vault::read_record(&vault)["settings-pad"]["status"], json!("copied"));
        set_web(&vault, "pad", "padWbDock", Some("1")).unwrap();
        set_web(&vault, "pad", "odyssey.pad.card", None).unwrap();
        let m = lenient(&file_of(&vault, "pad")).unwrap();
        assert_eq!((m.len(), m["padWbDock"].clone()), (1, json!("1")));
    }

    #[test]
    fn unknown_keys_and_huge_values_are_refused() {
        let v2 = tmp("w3b");
        assert!(set_web(&v2, "note", "odyssey.lastVault", Some("x")).is_err());
        assert!(set_web(&v2, "note", "odyssey.card", Some(&"가".repeat(MAX_VALUE))).is_err());
    }

    #[test]
    fn the_pack_explain_switch_travels_with_the_pad_area_and_a_shown_state_deletes_it() {
        // R0749: 팩 결과 설명 보이기 — "0" = 숨김만 저장, 보임이 기본이라 키를 지우면(removeItem) 볼트 파일에서도 지워진다.
        let vault = tmp("pe1");
        import_web(&vault, "pad", &obj(&[("padWbDock", "1")])).unwrap();
        set_web(&vault, "pad", "odyssey.pad.explain", Some("0")).unwrap();
        assert_eq!(lenient(&file_of(&vault, "pad")).unwrap()["odyssey.pad.explain"], json!("0"));
        set_web(&vault, "pad", "odyssey.pad.explain", None).unwrap();
        assert!(lenient(&file_of(&vault, "pad")).unwrap().get("odyssey.pad.explain").is_none());
        assert!(set_web(&vault, "note", "odyssey.pad.explain", Some("0")).is_err(), "노트 칸에는 패드 열쇠가 못 간다");
        assert!(script_for(&vault, "pad").unwrap().contains("odyssey.pad.explain"), "시작 글에 열쇠 목록이 실린다");
    }

    #[test]
    fn the_start_script_carries_the_area_keys_and_the_file_state() {
        let vault = tmp("s1");
        assert!(script_for(&vault, "hub").is_none() && script_for(&vault, "settings").is_none());
        assert!(script_for(&vault, "pad").unwrap().contains("\"file\":\"missing\"") && script_for(&vault, "pad").unwrap().contains("\"mode\":\"first\""));
        import_web(&vault, "pad", &obj(&[("padWbDock", "1")])).unwrap();
        let js = script_for(&vault, "pad").unwrap();
        assert!(js.contains("\"area\":\"pad\"") && js.contains("\"file\":\"ok\"") && js.contains("\"mode\":\"sync\"") && js.contains("\"padWbDock\":\"1\"") && !js.contains("__ERGO_SETTINGS__"));
    }
    /// R0746 결함 찾기 1회차: 동기화가 올리고 받는 색 칸의 뜻이 앱의 읽기(`ergo_common::app_colors::read_file_from`)와 같다 — 마지막 줄이 이기고, 모르는 테마 값은 어둡게(그 줄도 앞 줄을 덮는다), 깨진 색 줄은 건너뛴다
    #[test]
    fn synced_color_cells_mean_what_the_app_reads() {
        use drawbom_core::todosync::settingsarea::color_map;
        use ergo_common::app_colors::{app_index, read_file_from, Theme, APPS, THEME_KEY, THEME_SUFFIX};
        let texts = [
            "# ergo app colors v1\nnote.theme=light\nnote.theme=sepia\npad.theme= LIGHT \ntheme=Light\nviewer.theme=dark\nhub=#00ff00\nhub=#zzzzzz\nlauncher=#ABCDEF\n",
            "theme=light\npad.theme=bogus\nnote.theme=dark\nnote.theme=light\n",
            "theme=dark\ntheme=light\n",
            "\u{feff}hub.theme=\nnote=#2f86ff\nnote=#2F86F\n",
        ];
        let dir = tmp("colors-meaning");
        for (n, text) in texts.iter().enumerate() {
            let path = dir.join(format!("c{n}.txt"));
            fs::write(&path, text).unwrap();
            let app = read_file_from(&path);
            let cells = color_map(text.trim_start_matches('\u{feff}'));
            for name in APPS {
                // 동기화 칸에서 되짚은 테마: 자기 줄 → 옛 공용 줄 → 어둡게
                let line = |k: &str| cells.get(k).and_then(Value::as_str).map(|v| if v == "light" { Theme::Light } else { Theme::Dark });
                let from_cells = line(&format!("{name}{THEME_SUFFIX}")).or_else(|| line(THEME_KEY)).unwrap_or_default();
                assert_eq!(from_cells, app.theme_of(name), "{name} 테마, 글 {n}");
                let rgb = app.colors[app_index(name).unwrap()].map(ergo_common::app_colors::to_hex);
                assert_eq!(cells.get(name).and_then(Value::as_str).map(str::to_string), rgb, "{name} 색, 글 {n}");
            }
        }
    }

    /// 2회차 r2a_1: 엔진이 만든 파일(기록 `from: "sync"`)도 그 탭의 첫 가져오기를 거친다 — 이 기기에만 있는 칸이 볼트로 올라가고, 서버 값이 있는 칸은 볼트가 이긴다.
    /// 첫 가져오기를 마치면 기록이 탭의 것으로 바뀌어(`from: "localStorage"`) 그 뒤에는 건너뛴다. 엔진이 만든 파일이 없어졌으면 가져오기도 새로 만들지 않는다
    #[test]
    fn a_file_the_engine_made_still_gets_the_tabs_first_import() {
        let vault = tmp("engine-rec");
        let file = file_of(&vault, "note");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        write_object(&file, &obj(&[("odyssey.card", "40")])).unwrap();
        vault::record_put(&vault, "settings-note", json!({"status": "copied", "from": vault::FROM_SYNC, "files": 1}));
        assert_eq!(web_state(&vault, "note").unwrap().mode, "first", "읽히는 파일 + 엔진 기록 = 첫 가져오기가 남음");
        let (st, vals) = import_web(&vault, "note", &obj(&[("odyssey.card", "1"), ("odyssey.rawEdit", "1")])).unwrap();
        assert_eq!(st, "skipped-exists");
        assert_eq!((vals["odyssey.card"].clone(), vals["odyssey.rawEdit"].clone()), (json!("40"), json!("1")), "서버 값 칸은 볼트가, 이 기기에만 있는 칸은 올라간다");
        assert_eq!(vault::read_record(&vault)["settings-note"]["from"], json!("localStorage"));
        assert_eq!(web_state(&vault, "note").unwrap().mode, "sync");
        assert_eq!(import_web(&vault, "note", &obj(&[("odyssey.exportPaper", "A3")])).unwrap().0, "skipped-recorded", "한 번 가져왔으면 건너뜀");
        // 엔진이 만든 기록 + 파일 없음 → 가져오기도 새로 만들지 않는다(기록 보호)
        let gone = tmp("engine-rec-gone");
        vault::record_put(&gone, "settings-pad", json!({"status": "copied", "from": vault::FROM_SYNC}));
        assert_eq!(web_state(&gone, "pad").unwrap().mode, "hold");
        assert_eq!(import_web(&gone, "pad", &obj(&[("padWbDock", "1")])).unwrap().0, "skipped-recorded");
        assert!(!file_of(&gone, "pad").exists());
        assert!(set_web(&gone, "pad", "padWbDock", Some("1")).is_err());
    }

    /// 칸 하나의 상한은 바이트 4 KiB — 앱의 칸 쓰기·첫 가져오기가 엔진과 같은 상한을 쓴다
    #[test]
    fn the_app_write_cap_is_the_engines_four_kib_in_bytes() {
        let vault = tmp("cap");
        assert_eq!(MAX_VALUE, 4096);
        assert!(set_web(&vault, "note", "odyssey.card", Some(&"a".repeat(MAX_VALUE))).is_ok());
        assert!(set_web(&vault, "note", "odyssey.card", Some(&"a".repeat(MAX_VALUE + 1))).is_err());
        assert!(set_web(&vault, "note", "odyssey.exportPaper", Some(&"가".repeat(MAX_VALUE / 3 + 1))).is_err(), "글자 수가 아니라 바이트");
        // 첫 가져오기는 상한을 넘는 칸만 건너뛴다(나머지 칸은 간다)
        let st = import_web(&vault, "pad", &obj(&[("padWbDock", &"b".repeat(MAX_VALUE + 1)), ("odyssey.pad.card", "30")])).unwrap();
        assert_eq!((st.0, st.1.len(), st.1["odyssey.pad.card"].clone()), ("copied", 1, json!("30")));
    }
}
