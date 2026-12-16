//! 동기화 한 번 — 올리기(push) 다음 받기(pull). 노트의 `SyncClient` 와 같은 순서·같은 서버 계약(`/api/changes`·`/api/file`·`base` 판 번호·409 충돌·묘비)을 쓰되
//! 파일 단위 덮어쓰기 대신 **JSON 키 단위 3자 합치기**(merge.rs)로 양쪽 편집을 모두 살린다.
//!
//! 정한 것(설계도 '할 일 동기화'):
//! - 서버 계약은 그대로 — 서버는 암호문만 안다. 경로는 켠 영역(`area::Area`, 지금은 `layout::HubTodoArea`)의 `path_ok` 를 통과한 것만 다룬다(서버가 준 경로도 같다).
//! - 같은 파일을 양쪽이 다르게 고치면 합치고, 같은 키를 다르게 고친 것만 충돌 — 나중에 고친 쪽(`updated`)이 키 값을 두고 진 쪽은 충돌 사본으로 남긴다.
//! - 한쪽이 지우고 한쪽이 고친 파일은 고친 쪽이 살아남는다(서버는 묘비 위에 쓰기를 되살리기로 받는다). `deleted: true` 인 항목은 키 합치기에서도 되살아나지 않는다.
//! - 로컬 파일은 쓰기 직전에 잠금 안에서 읽은 내용이 동기화가 본 것과 같을 때만 덮는다 — 그사이 사용자가 고쳤으면 건드리지 않고 다음 번으로 미룬다.
//! - 동기화 도중 어디서 실패해도 그때까지 맞춘 상태는 저장한다(다음 번에 이어서).
//! - 자료 폴더의 표식이 연결할 때와 다르면 아무것도 올리지·지우지·받지 않고 멈춘다. 한 갈래(폴더)에서 알던 파일의 절반 넘게 사라져도 사용자가 확인할 때까지 멈춘다.
//! - 상태(기준) 없이 처음 맞출 때 서버에 묘비가 있는 경로는 서버의 삭제가 이긴다 — 이 기기의 그 파일은 `conflicts/` 로 옮기고 되살리지 않는다.

use std::fs;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::crypto::*;
use super::area::{is_base_mark, Area, Merge, Plan, Spec};
use super::http::{check_url, Api};
use super::state::{Config, Env, Last, Rec, Secret, State};
use super::{ErrKind, SyncError};
use crate::tools::todo::fsio;

/// 한 갈래(폴더)에서 알던(휴지통 밖) 파일이 이만큼 이상이고 그 절반이 넘게 사라지면 서버에서 지우지 않고 멈춘다.
/// 흰 목록 갈래별로 센다 — 전체 합으로 세면 한 폴더만 통째로 사라져도(다른 폴더가 더 많으면) 비켜 간다. 휴지통(`deleted:true`)에 있던 파일은 세지 않는다 — 휴지통 비우기가 흔한 한꺼번에 지우기라서.
const MASS_DELETE_MIN: usize = 3;

/// 노트 규칙 갈래(`Area::mass_relaxed`)에서 알던 파일이 이만큼 미만이면 **전부** 사라질 때만 멈춘다(작은 폴더의 평범한 지우기·옮기기를 막지 않게, R0739 4c §23)
pub const MASS_SMALL: usize = 20;

/// 같은 기기 상태 폴더로는 동기화·연결·끊기를 한 번에 하나만 돌린다(폴더가 다르면 따로 돈다 — 시험이 여러 기기를 한 프로세스에서 돌린다)
static RUNNING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

struct RunGuard(PathBuf);

impl Drop for RunGuard {
    fn drop(&mut self) {
        RUNNING.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

fn run_lock(env: &Env) -> Result<RunGuard, SyncError> {
    if RUNNING.lock().unwrap_or_else(PoisonError::into_inner).insert(env.state_dir.clone()) {
        Ok(RunGuard(env.state_dir.clone()))
    } else {
        Err(SyncError::new(ErrKind::Busy, "이미 동기화 중이에요. 끝난 뒤 다시 해 주세요."))
    }
}

/// 충돌 보관 파일 이름의 경로 부분 — `/` 는 `_` 로, 긴 경로는 앞을 줄이고 경로 전체의 해시를 붙인다(파일 이름은 255바이트를 넘지 못한다, R0739 4d B9)
fn conflict_stem(path: &str, tag_of: &dyn Fn(&[u8]) -> String) -> String {
    const ROOM: usize = 200;
    let stem = path.replace('/', "_").trim_end_matches(".json").to_string();
    if stem.len() <= ROOM {
        return stem;
    }
    let tag = tag_of(stem.as_bytes())[..8].to_string();
    let mut cut = ROOM - 9;
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}-{tag}", &stem[..cut])
}

fn local_err(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Local, msg)
}
fn server_err(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Server, msg)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConflictInfo {
    pub path: String,
    /// 진 쪽 내용을 남긴 곳(항목이면 새 항목 경로, 아니면 보관함 파일 이름)
    pub copy: String,
    pub keys: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Report {
    pub pushed: u32,
    pub pulled: u32,
    pub deleted_local: u32,
    pub deleted_remote: u32,
    /// 양쪽이 고쳐 합친 파일 수
    pub merged: u32,
    pub conflicts: Vec<ConflictInfo>,
    /// 동기화 도중 사용자가 고쳐 다음 번으로 미룬 경로
    pub deferred: Vec<String>,
    /// 모르는 경로·읽을 수 없는 내용이라 건너뛴 수(남의 판이 더한 파일 포함)
    pub skipped: u32,
    /// 이 PC 에서 읽지 못해 올리지 않은 파일
    pub broken: Vec<String>,
    /// 한 파일 상한(20 MiB)을 넘어 올리지 않은 파일(`Area::oversize`) — 읽지 못한 파일(`broken`)과 따로 알린다
    #[serde(default)]
    pub oversize: Vec<String>,
    /// 지금 쓰고 있어(패드에 열려 있음, `Area::busy`) 받지도 지우지도 않고 미룬 경로 — `deferred` 에도 들어 있다. 닫은 뒤 다음 맞춤에서 받는다
    #[serde(default)]
    pub busy: Vec<String>,
    /// 경로 규칙에 안 맞아 올리지 못한 파일(`Listing::unsynced`) — 사라진 것으로 세지 않는다
    #[serde(default)]
    pub unsynced: Vec<String>,
    /// 이번에 쉬는 영역과 까닭(`Area::rested` — 파일이 너무 많아 훑기를 마치지 못함 등)
    #[serde(default)]
    pub rested: Vec<String>,
    /// 이 PC 에서 쓰거나 지우지 못해 건너뛴 항목과 까닭(`Area::soft_local_errors`) — 받기는 이어 갔고 서버 커서는 붙들었다
    #[serde(default)]
    pub failed: Vec<String>,
}

impl Report {
    pub fn changed(&self) -> bool {
        self.pushed + self.pulled + self.deleted_local + self.deleted_remote + self.merged > 0 || !self.conflicts.is_empty()
    }
}

// ---------- 서버 계약 ----------

struct Entry {
    id: String,
    version: i64,
    deleted: bool,
    hmac: Option<String>,
    meta: Option<String>,
}

fn entry_of(v: &Value) -> Option<Entry> {
    Some(Entry {
        id: v.get("id")?.as_str()?.to_string(),
        version: v.get("version")?.as_i64()?,
        deleted: v.get("deleted").and_then(Value::as_bool).unwrap_or(false),
        hmac: v.get("hmac").and_then(Value::as_str).map(str::to_string),
        meta: v.get("meta").and_then(Value::as_str).map(str::to_string),
    })
}

fn header_of(v: &Value) -> Result<Header, SyncError> {
    let bad = || server_err("서버의 동기화 머리를 읽지 못했어요.");
    let salt = v.get("salt").and_then(Value::as_str).and_then(b64_decode).ok_or_else(bad)?;
    let check = v.get("check").and_then(Value::as_str).and_then(b64_decode).ok_or_else(bad)?;
    let kdf = match v.get("kdf") {
        Some(k) if k.as_object().is_some_and(|m| !m.is_empty()) => Kdf {
            name: k.get("name").and_then(Value::as_str).unwrap_or("scrypt").to_string(),
            n: k.get("N").and_then(Value::as_u64).ok_or_else(bad)?,
            r: k.get("r").and_then(Value::as_u64).ok_or_else(bad)?,
            p: k.get("p").and_then(Value::as_u64).ok_or_else(bad)?,
        },
        _ => Kdf::default(),
    };
    Ok(Header { salt, check, kdf })
}

fn get_header(api: &Api) -> Result<Option<Header>, SyncError> {
    let r = api.call("GET", "/api/vault", &[], &[], None, &[200, 404])?;
    if r.status == 404 {
        return Ok(None);
    }
    header_of(&r.json()?).map(Some)
}

fn post_header(api: &Api, h: &Header) -> Result<bool, SyncError> {
    let body = json!({"salt": b64_encode(&h.salt), "check": b64_encode(&h.check), "kdf": {"name": h.kdf.name, "N": h.kdf.n, "r": h.kdf.r, "p": h.kdf.p}}).to_string();
    Ok(api.call("POST", "/api/vault", &[], &[("Content-Type", "application/json")], Some(body.as_bytes()), &[200, 409])?.status == 200)
}

impl From<CryptoError> for SyncError {
    fn from(e: CryptoError) -> Self {
        let kind = match e {
            CryptoError::WrongPassword => ErrKind::Password,
            CryptoError::OtherApp(_) => ErrKind::Config,
            _ => ErrKind::Server,
        };
        SyncError::new(kind, e.to_string())
    }
}

/// 연결할 때 볼트를 어떻게 다루나 — 옛 앱 명령은 `Any`(없으면 만든다), 디자이너의 [새 동기화 만들기]는 `Create`, [연결]은 `Join`.
/// 잘못된 서버에 [연결]을 눌러 모르는 새 볼트가 생기거나, 이미 있는 동기화에 [새 동기화 만들기]가 조용히 붙지 않게 한다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VaultMode {
    #[default]
    Any,
    Create,
    Join,
}

fn open_or_create_vault(api: &Api, password: &str, check_text: &str, mode: VaultMode) -> Result<Keys, SyncError> {
    if let Some(h) = get_header(api)? {
        if mode == VaultMode::Create {
            return Err(SyncError::new(ErrKind::Config, "이 서버에는 이미 동기화가 있어요 — [새 동기화 만들기] 가 아니라 [연결] 로 붙어 주세요(등록 코드는 새로 받아야 해요)."));
        }
        return Ok(open_vault_header_with(password, &h, check_text)?);
    }
    if mode == VaultMode::Join {
        return Err(SyncError::new(ErrKind::Config, "이 서버에는 아직 동기화가 없어요 — 주소를 확인하거나, 첫 기기라면 [새 동기화 만들기] 를 써 주세요(등록 코드는 새로 받아야 해요)."));
    }
    let (h, keys) = create_vault_header_with(password, &random_bytes::<16>(), &random_bytes::<12>(), &Kdf::default(), check_text)?;
    if !post_header(api, &h)? {
        if mode == VaultMode::Create {
            return Err(SyncError::new(ErrKind::Config, "다른 기기가 방금 동기화를 먼저 만들었어요 — [연결] 로 붙어 주세요(등록 코드는 새로 받아야 해요)."));
        }
        // 다른 기기가 먼저 만들었다 — 그 머리로 연다
        let h = get_header(api)?.ok_or_else(|| server_err("서버의 동기화 머리를 읽지 못했어요."))?;
        return Ok(open_vault_header_with(password, &h, check_text)?);
    }
    Ok(keys)
}

pub fn clean_name(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control()).take(64).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "기기".to_string() } else { n }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

// ---------- 연결 ----------

/// 서버에 이 기기를 등록하고 볼트를 연다(없으면 만든다). 암호는 저장하지 않는다 — 열쇠 64바이트와 기기 키만 `secret.json` 에 둔다.
/// 등록 코드는 서버 PC(서버 창 또는 127.0.0.1 로 연 `/api/pair-code`)에서 받는다. 암호가 틀리면 방금 등록한 기기를 도로 지운다.
pub fn connect(env: &Env, url: &str, code: &str, password: &str, name: &str) -> Result<(), SyncError> {
    connect_with(env, &Spec::hub_todo(env), url, code, password, name)
}

/// [`connect`] 의 영역·확인문을 정하는 꼴 — 볼트 확인문·본문 상한·켠 영역 표시를 `spec` 에서 받는다
pub fn connect_with(env: &Env, spec: &Spec, url: &str, code: &str, password: &str, name: &str) -> Result<(), SyncError> {
    connect_mode(env, spec, VaultMode::Any, url, code, password, name)
}

/// [`connect_with`] 인데 볼트를 만들지(`Create`)·있는 것에만 붙을지(`Join`) 정한다
pub fn connect_mode(env: &Env, spec: &Spec, mode: VaultMode, url: &str, code: &str, password: &str, name: &str) -> Result<(), SyncError> {
    let _g = run_lock(env)?;
    let base = check_url(url)?;
    if password.is_empty() {
        return Err(SyncError::new(ErrKind::Config, "동기화 암호를 넣어 주세요."));
    }
    let name = clean_name(name);
    let anon = Api::new(&base, None).with_body_limit(spec.max_body());
    let info = anon.call("GET", "/api/info", &[], &[], None, &[200])?.json()?;
    if info.get("app").and_then(Value::as_str).is_none() {
        return Err(server_err("동기화 서버가 아닌 것 같아요(주소를 확인해 주세요)."));
    }
    let body = json!({"code": code.trim(), "name": name}).to_string();
    let paired = anon.call("POST", "/api/pair", &[], &[("Content-Type", "application/json")], Some(body.as_bytes()), &[200])?.json()?;
    let field = |k: &str| paired.get(k).and_then(Value::as_str).map(str::to_string).ok_or_else(|| server_err("서버의 기기 등록 답을 읽지 못했어요."));
    let (device_id, device_key) = (field("device_id")?, field("device_key")?);
    let api = Api::new(&base, Some(&device_key)).with_body_limit(spec.max_body());
    let keys = match open_or_create_vault(&api, password, spec.check_text(), mode) {
        Ok(k) => k,
        Err(e) => {
            // 쓰지 못할 기기가 서버에 남지 않게(실패해도 연결 오류가 먼저다)
            let _ = api.call("DELETE", "/api/devices", &[("id", &device_id)], &[], None, &[200, 404]);
            return Err(e);
        }
    };
    // 자료 폴더의 표식 id 를 상태에 적는다 — 이 폴더가 아닌 곳을 보고 있으면 동기화가 멈춘다.
    // 표식이 이미 있으면 **덮어쓰지 않고 그 id 를 따른다**: 같은 사용자의 다른 PC 가 같은 폴더를 쓸 수 있어(`owner.rs`), 덮어쓰면 먼저 연결한 PC 가 영영 멈춘다. 없을 때만 새로 만든다.
    // 자료 폴더가 있는 영역이 여럿이면 표식 id 는 하나를 같이 쓴다(없는 폴더에만 같은 id 를 쓴다) — 폴더마다 다른 표식이 이미 있으면 어느 쪽도 고르지 않고 거절한다.
    let undo = || {
        let _ = api.call("DELETE", "/api/devices", &[("id", &device_id)], &[], None, &[200, 404]);
    };
    let dirs = spec.folders();
    let marks: Vec<Option<String>> = dirs.iter().map(|d| env.read_folder_mark_in(d)).collect();
    let known: BTreeSet<&String> = marks.iter().flatten().collect();
    if known.len() > 1 {
        undo();
        return Err(SyncError::new(ErrKind::Config, "영역마다 자료 폴더의 동기화 표식이 서로 달라요 — 같은 연결의 폴더가 아닌 것 같아요."));
    }
    let folder = match known.into_iter().next() {
        Some(m) => m.clone(),
        None if dirs.is_empty() => String::new(),
        None => to_hex(&random_bytes::<16>()),
    };
    for (dir, mark) in dirs.iter().zip(&marks) {
        if mark.is_none() {
            if let Err(e) = env.write_folder_mark_in(dir, &folder) {
                undo();
                return Err(e);
            }
        }
    }
    env.forget()?; // 옛 연결의 상태를 이어 쓰지 않는다
    env.save_secret(&Secret { device_id, device_key, keys })?;
    env.save_state(&State { folder, areas: spec.marker(), ..State::default() })?;
    env.save_config(&Config { url: base, auto: true, name, ..Config::default() })
}

/// 연결 끊기 — 서버에서 이 기기 등록을 풀어 보고(닿지 않으면 건너뛴다 — 서버 쪽에서 나중에 해제할 수 있다), 이 기기의 열쇠·상태·설정을 지운다. 할 일 자료는 그대로이고 **자료 폴더의 표식도 지우지 않는다**(같은 폴더를 쓰는 다른 PC 가 있을 수 있다).
pub fn disconnect(env: &Env) -> Result<(), SyncError> {
    let _g = run_lock(env)?;
    if let (Ok(Some(cfg)), Ok(Some(sec))) = (env.load_config(), env.load_secret()) {
        if let Ok(base) = check_url(&cfg.url) {
            let _ = Api::new(&base, Some(&sec.device_key)).call("DELETE", "/api/devices", &[("id", &sec.device_id)], &[], None, &[200, 404]);
        }
    }
    env.forget()
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Status {
    pub configured: bool,
    pub url: String,
    pub auto: bool,
    pub name: String,
    pub last: Option<Last>,
    /// 지금 자료 폴더가 연결할 때의 폴더와 다르다(동기화가 멈춰 있다)
    #[serde(default)]
    pub folder_changed: bool,
}

const FOLDER_CHANGED: &str = "할 일 자료 폴더가 바뀌었어요 — 연결할 때의 폴더가 아니라서 아무것도 올리거나 지우거나 받지 않고 멈췄어요.";

/// 표식을 대조할 영역(다시 켠·계속 켠 — `Spec::plan`)의 자료 폴더마다 표식이 상태에 적힌 id 와 같을 때만 통과(표식이 없거나 다르거나 상태에 id 가 없으면 멈춤).
/// 새로 켠 영역은 대조하지 않고 `mark_new_folders` 가 표식을 쓴다.
fn check_folder(env: &Env, spec: &Spec, state: &State, plan: &Plan) -> Result<(), SyncError> {
    for dir in plan.checked.iter().filter_map(|&i| spec.area(i).folder()) {
        match env.read_folder_mark_in(dir) {
            Some(m) if !state.folder.is_empty() && m == state.folder => {}
            _ => {
                return Err(SyncError::new(
                    ErrKind::Folder,
                    format!("{FOLDER_CHANGED} 원래 폴더가 다시 닿으면 저절로 이어져요. 이 폴더로 계속 쓰려면 연결을 끊고 다시 연결해 주세요 — 그사이 다른 기기에서 고친 할 일은 '(충돌 …)' 사본이 생길 수 있어요. (지금 폴더: {})", dir.display()),
                ))
            }
        }
    }
    Ok(())
}

pub fn status(env: &Env) -> Result<Status, SyncError> {
    status_with(env, &Spec::hub_todo(env))
}

/// [`status`] 의 영역을 정하는 꼴 — `folder_changed` 는 맞추기가 멈추는 것과 같은 표식 대조(`check_folder`)로 정한다
pub fn status_with(env: &Env, spec: &Spec) -> Result<Status, SyncError> {
    let Some(cfg) = env.load_config()? else { return Ok(Status::default()) };
    let state = env.load_state().ok();
    let configured = env.load_secret().ok().flatten().is_some();
    let folder_changed = configured && state.as_ref().is_some_and(|s| check_folder(env, spec, s, &spec.plan(s)).is_err());
    Ok(Status { configured, url: cfg.url, auto: cfg.auto, name: cfg.name, last: state.and_then(|s| s.last), folder_changed })
}

pub fn set_auto(env: &Env, on: bool) -> Result<(), SyncError> {
    set_auto_within(env, on, std::time::Duration::from_secs(5))
}

/// 실행 잠금 안에서 읽고 쓴다 — 연결·연결 끊기·동기화와 겹치지 않게(끊긴 연결의 설정을 옛 값으로 되살리지 않게). 잠금이 `wait` 안에 안 비면 Busy
pub(crate) fn set_auto_within(env: &Env, on: bool, wait: std::time::Duration) -> Result<(), SyncError> {
    update_config_within(env, wait, |cfg| cfg.auto = on)
}

/// 연결 설정(`config.json`)을 실행 잠금 안에서 고쳐 쓴다(5초 안에 잠금이 안 비면 Busy) — 호출한 쪽이 `Config::extra` 에 더 적는 칸(디자이너 영역 스위치)을 바꿀 때 쓴다
pub fn update_config(env: &Env, f: impl FnOnce(&mut Config)) -> Result<(), SyncError> {
    update_config_within(env, std::time::Duration::from_secs(5), f)
}

fn update_config_within(env: &Env, wait: std::time::Duration, f: impl FnOnce(&mut Config)) -> Result<(), SyncError> {
    let _g = run_lock_within(env, wait)?;
    let mut cfg = env.load_config()?.ok_or_else(|| SyncError::new(ErrKind::Config, "아직 연결되어 있지 않아요."))?;
    f(&mut cfg);
    env.save_config(&cfg)
}

fn run_lock_within(env: &Env, wait: std::time::Duration) -> Result<impl Sized, SyncError> {
    let until = std::time::Instant::now() + wait;
    loop {
        match run_lock(env) {
            Ok(g) => return Ok(g),
            Err(e) if e.kind == ErrKind::Busy && std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(25)),
            Err(e) => return Err(e),
        }
    }
}

/// 동기화 상태(`state.json`)의 기록 몇 개를 실행 잠금 안에서 버린다 — 연결돼 있지 않으면 아무것도 안 한다. 버린 기록의 파일은 다음 맞춤에서 기준 없는 새 파일로 합쳐진다
/// (호출한 쪽이 '이 파일의 옛 기준을 믿으면 안 된다' 고 아는 때 — 설정 영역의 [볼트 설정] 스위치 끔→켬)
pub fn forget_records(env: &Env, paths: &[String]) -> Result<(), SyncError> {
    let _g = run_lock_within(env, std::time::Duration::from_secs(5))?;
    if env.load_config()?.is_none() {
        return Ok(());
    }
    let mut st = env.load_state()?;
    let before = st.files.len();
    st.files.retain(|p, _| !paths.contains(p));
    if st.files.len() != before {
        env.save_state(&st)?;
    }
    Ok(())
}

// ---------- 한 번 맞추기 ----------

#[derive(Clone)]
struct Loc {
    value: Value,
    bytes: Vec<u8>,
    mac: String,
    /// 본문(`value`·`bytes`)을 들고 있지 않다 — 지문을 쓰는 영역(`Area::stamp`)은 훑을 때 표식만 둔다. 올리거나 견줄 때 `full` 이 한 파일씩 다시 읽는다
    lazy: bool,
}

/// 동기화 한 번. 이미 도는 중이면 오류(Busy)로 바로 돌아온다
pub fn sync_once(env: &Env) -> Result<Report, SyncError> {
    sync_once_with(env, &Spec::hub_todo(env))
}

/// [`sync_once`] 의 영역·확인문을 정하는 꼴
pub fn sync_once_with(env: &Env, spec: &Spec) -> Result<Report, SyncError> {
    sync_run(env, spec, false)
}

/// 사용자가 "지운 것이 맞아요"를 눌렀을 때: 이 한 번의 동기화만 '한꺼번에 사라지면 멈춤' 장치를 건너뛴다(다음 번에는 다시 지킨다)
pub fn confirm_deletes(env: &Env) -> Result<Report, SyncError> {
    confirm_deletes_with(env, &Spec::hub_todo(env))
}

pub fn confirm_deletes_with(env: &Env, spec: &Spec) -> Result<Report, SyncError> {
    sync_run(env, spec, true)
}

fn halt_of(e: &SyncError) -> &'static str {
    match e.kind {
        ErrKind::Folder => "folder",
        ErrKind::MassDelete => "mass_delete",
        _ => "",
    }
}

fn sync_run(env: &Env, spec: &Spec, confirm: bool) -> Result<Report, SyncError> {
    let _g = run_lock(env)?;
    let cfg = env.load_config()?.ok_or_else(|| SyncError::new(ErrKind::Config, "아직 연결되어 있지 않아요."))?;
    let secret = env.load_secret()?.ok_or_else(|| SyncError::new(ErrKind::Config, "이 기기의 열쇠가 없어요. 설정에서 다시 연결해 주세요."))?;
    let mut state = env.load_state()?;
    let plan = spec.plan(&state);
    if let Err(e) = check_folder(env, spec, &state, &plan) {
        // 폴더가 바뀌었다 — 서버도 이 폴더도 건드리지 않고 멈춘 사실만 남긴다
        state.last = Some(Last { at: now_ms(), ok: false, error: e.msg.clone(), report: Value::Null, halt: halt_of(&e).to_string() });
        env.save_state(&state)?;
        return Err(e);
    }
    // 옛 `state.json` 에 값이 통째로 든 이진 영역 기준은 여기서 표식으로 줄인다(영역이 정한 모양 — 이미 표식이거나 JSON 영역이면 그대로)
    for (p, rec) in &mut state.files {
        if let Some((i, rel)) = spec.route(p).filter(|_| !is_base_mark(&rec.base)) {
            rec.base = spec.area(i).base_mark(rel, &rec.base);
        }
    }
    let api = Api::new(&check_url(&cfg.url)?, Some(&secret.device_key)).with_body_limit(spec.max_body());
    let mut run = Run { env, spec, api: &api, keys: &secret.keys, device: clean_name(&cfg.name), state, local: BTreeMap::new(), broken: BTreeSet::new(), held: BTreeSet::new(), purged: env.load_purged(), confirm_deletes: confirm, report: Report::default(), plan };
    let result = run.go();
    let (mut state, report) = (run.state, run.report);
    state.last = Some(Last {
        at: now_ms(),
        ok: result.is_ok(),
        error: result.as_ref().err().map(|e| e.msg.clone()).unwrap_or_default(),
        report: serde_json::to_value(&report).unwrap_or(Value::Null),
        halt: result.as_ref().err().map(|e| halt_of(e).to_string()).unwrap_or_default(),
    });
    env.save_state(&state)?; // 도중에 실패해도 맞춘 데까지는 남긴다
    result.map(|()| report)
}

struct Run<'a> {
    env: &'a Env,
    spec: &'a Spec,
    api: &'a Api,
    keys: &'a Keys,
    device: String,
    state: State,
    local: BTreeMap<String, Loc>,
    broken: BTreeSet<String>,
    /// 이번 동기화에서 올리지 않고 붙들어 둔 경로(서버에서 지워진 것을 옮기려다 그사이 사용자가 고친 파일)
    held: BTreeSet<String>,
    /// 앱이 영구 삭제했다고 적어 둔 경로(메모) — 사라짐으로 세지 않는다. 동기화가 끝나면 지운다
    purged: BTreeSet<String>,
    confirm_deletes: bool,
    report: Report,
    /// 맞추기를 시작할 때 영역마다 한 번 정한 판정(`Spec::plan`) — 표식 쓰기·표식 대조·처음 맞춤이 같이 쓴다
    plan: Plan,
}

impl Run<'_> {
    fn go(&mut self) -> Result<(), SyncError> {
        // 볼트 확인 — 서버의 볼트가 이 기기의 열쇠와 맞아야 한다(틀린 열쇠로 서버를 더럽히지 않게)
        let header = get_header(self.api)?.ok_or_else(|| server_err("서버에 동기화 자료가 없어요(서버 자료가 지워졌을 수 있어요)."))?;
        verify_keys_with(self.keys, &header, self.spec.check_text()).map_err(|e| match e {
            CryptoError::WrongPassword => SyncError::new(ErrKind::Password, "서버의 동기화 암호가 이 기기가 아는 것과 달라요. 설정에서 다시 연결해 주세요."),
            other => other.into(),
        })?;
        // 여기부터 상태가 바뀐다 — 볼트 확인이 통과한 뒤에만(거절된 호출이 켠 영역 표시·커서를 바꾸지 않게).
        // 서버 되돌림 검사는 영역을 바꾸며 커서를 0 으로 돌리기 전의 커서로 먼저 본다.
        self.mark_new_folders()?;
        self.check_rollback()?;
        self.spec.reconcile(&mut self.state);
        self.scan();
        self.honor_tombstones(&self.plan.fresh.clone())?;
        self.push_all()?;
        self.pull()?;
        if !self.report.conflicts.is_empty() {
            // 충돌 사본(새 항목)과 합친 파일을 같은 번에 올린다
            self.scan();
            self.push_all()?;
        }
        // 끝까지 맞췄으니 읽은 '앱이 지움' 표시는 처리된 것이다(도중에 멈추면 남겨 다음 번에 쓴다)
        self.env.drop_purged(&self.purged);
        Ok(())
    }

    /// 새로 켠 영역의 자료 폴더에 이 연결의 표식을 쓴다(연결할 때 켠 영역은 그때 썼다). 다른 연결의 표식이 이미 있으면 어느 것도 건드리지 않고 멈춘다.
    /// 연결할 때 자료 폴더가 있는 영역이 없어 상태에 표식 id 가 비어 있었으면, 폴더의 표식을 따르거나(연결 때와 같다) 새로 만들어 상태에 적는다 — 다음 번부터 대조가 통과한다.
    fn mark_new_folders(&mut self) -> Result<(), SyncError> {
        let dirs: Vec<&Path> = self.plan.added.iter().filter_map(|&i| self.spec.area(i).folder()).collect();
        if dirs.is_empty() {
            return Ok(());
        }
        let marks: Vec<Option<String>> = dirs.iter().map(|d| self.env.read_folder_mark_in(d)).collect();
        let folder = if self.state.folder.is_empty() {
            let known: BTreeSet<&String> = marks.iter().flatten().collect();
            match (known.len(), known.into_iter().next()) {
                (0, _) => to_hex(&random_bytes::<16>()),
                (1, Some(m)) => m.clone(),
                _ => return Err(SyncError::new(ErrKind::Config, "새로 켠 영역의 자료 폴더들에 서로 다른 동기화 표식이 있어요 — 같은 연결의 폴더가 아닌 것 같아요.")),
            }
        } else {
            self.state.folder.clone()
        };
        if let Some((dir, _)) = dirs.iter().zip(&marks).find(|(_, m)| m.as_ref().is_some_and(|m| *m != folder)) {
            return Err(SyncError::new(ErrKind::Folder, format!("{FOLDER_CHANGED} 새로 켠 영역의 폴더에 다른 연결의 표식이 있어요. (폴더: {})", dir.display())));
        }
        for (dir, mark) in dirs.iter().zip(&marks) {
            if mark.is_none() {
                self.env.write_folder_mark_in(dir, &folder)?;
            }
        }
        self.state.folder = folder;
        Ok(())
    }

    // ----- 이 PC 의 파일 -----

    /// 선 위 경로의 영역·영역 안 경로. 켠 영역이 모르는 경로는 None
    fn route<'p>(&self, path: &'p str) -> Option<(&dyn Area, &'p str)> {
        self.spec.route(path).map(|(i, rel)| (self.spec.area(i), rel))
    }

    /// 켠 영역이 아는 경로만 다룬다 — 아래 canon 들은 그런 경로(올리기 대상·서버에서 받은 경로·영역이 낸 사본)에만 부른다
    fn known<'p>(&self, path: &'p str) -> (&dyn Area, &'p str) {
        self.route(path).unwrap_or_else(|| unreachable!("켠 영역이 모르는 경로를 다루지 않는다: {path}"))
    }

    /// 기기마다 다른 값을 뺀 모양
    fn canon(&self, path: &str, v: &Value) -> Value {
        let (a, rel) = self.known(path);
        a.canonical(rel, v)
    }

    fn canon_bytes(&self, path: &str, v: &Value) -> Vec<u8> {
        let (a, rel) = self.known(path);
        a.canonical_bytes(rel, v)
    }

    fn read_local(&self, path: &str) -> Result<Option<Loc>, ()> {
        let (area, rel) = self.route(path).ok_or(())?; // 켠 영역이 모르는 경로는 '읽을 수 없음' — 지웠다고 읽지 않는다
        let Some(raw) = area.read(rel).map_err(|_| ())? else { return Ok(None) };
        let value = area.local_view(rel, &raw, self.state.files.get(path).map(|r| &r.base));
        let bytes = area.canonical_bytes(rel, &value);
        let mac = content_mac(self.keys, &bytes);
        Ok(Some(Loc { value: area.canonical(rel, &value), bytes, mac, lazy: false }))
    }

    /// 본문이 필요할 때 — 훑을 때 표식만 둔 것(`lazy`)은 파일을 다시 읽는다. 읽는 사이 달라졌으면(표식이 다름) None
    fn full(&self, path: &str, l: &Loc) -> Option<Loc> {
        if !l.lazy {
            return Some(l.clone());
        }
        self.read_local(path).ok().flatten().filter(|f| f.mac == l.mac)
    }

    /// 훑기 한 건 — 지문을 쓰는 영역(`Area::stamp`)은 기록의 지문과 같으면 파일을 읽지 않고 기록한 표식을 쓰고, 아니면 읽어 표식만 두고 본문은 버린다(한꺼번에 메모리에 쥐지 않게, R0739 4d R9·B2)
    fn scan_one(&mut self, path: &str) -> Result<Option<Loc>, ()> {
        let spec = self.spec;
        let (area, rel) = spec.route(path).map(|(i, rel)| (spec.area(i), rel)).ok_or(())?;
        let Some(s1) = area.stamp(rel) else { return self.read_local(path) };
        if let Some(r) = self.state.files.get(path).filter(|r| r.stamp.as_deref() == Some(s1.as_str())) {
            return Ok(Some(Loc { value: Value::Null, bytes: Vec::new(), mac: r.hmac.clone(), lazy: true }));
        }
        let Some(l) = self.read_local(path)? else { return Ok(None) };
        // 읽는 동안 파일이 그대로였고 내용이 기록과 같을 때만 지문을 기록에 붙인다
        if area.stamp(rel).as_deref() == Some(s1.as_str()) {
            if let Some(r) = self.state.files.get_mut(path).filter(|r| r.hmac == l.mac) {
                r.stamp = Some(s1);
            }
        }
        Ok(Some(Loc { value: Value::Null, bytes: Vec::new(), mac: l.mac, lazy: true }))
    }

    fn scan(&mut self) {
        self.local.clear();
        self.broken.clear();
        let spec = self.spec;
        // 못 올린 파일 — 같은 내용의 기록이 사라진 것은 지움이 아니라 옮김(경로 규칙에 안 맞는 곳으로)일 수 있어 지우지 않는다
        let mut unsynced_at: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (i, l) in spec.listings() {
            let area = spec.area(i);
            if let Some(why) = area.rested() {
                let note = format!("{} — {why}", area.prefix());
                if !self.report.rested.contains(&note) {
                    self.report.rested.push(note);
                }
                // 쉬는 영역은 목록이 비어 있다 — 그 영역 기록 모두를 '지웠다'로 세지 않는다(한꺼번에 사라짐 알림·서버 지우기 없음)
                let head = spec.wire(i, "");
                let held: Vec<String> = self.state.files.keys().filter(|p| p.starts_with(&head)).cloned().collect();
                self.broken.extend(held);
                continue;
            }
            for rel in &l.unsynced {
                let wire = spec.wire(i, rel);
                unsynced_at.entry(i).or_default().push(rel.clone());
                if !self.report.unsynced.contains(&wire) {
                    self.report.unsynced.push(wire);
                }
            }
            for dir in &l.unreadable {
                // 폴더를 읽지 못하면 그 안의 기록은 '지웠다'가 아니다
                let head = if dir.is_empty() { spec.wire(i, "") } else { format!("{}/", spec.wire(i, dir)) };
                let held: Vec<String> = self.state.files.keys().filter(|p| p.starts_with(&head)).cloned().collect();
                self.broken.extend(held);
                if !self.report.broken.contains(&head) {
                    self.report.broken.push(head);
                }
            }
            for rel in &l.paths {
                let path = spec.wire(i, rel);
                match self.scan_one(&path) {
                    Ok(Some(l)) => {
                        self.local.insert(path, l);
                    }
                    Ok(None) => {}
                    Err(()) => {
                        self.broken.insert(path.clone());
                        let big = self.route(&path).is_some_and(|(a, rel)| a.oversize(rel));
                        let list = if big { &mut self.report.oversize } else { &mut self.report.broken };
                        if !list.contains(&path) {
                            list.push(path);
                        }
                    }
                }
            }
        }
        // 파일이 없어도 서버에서 지우지 않는 영역(`Area::keep_when_missing` — 볼트 설정)의 사라진 기록은 지운 것이 아니라 모르는 것이다
        let missing: Vec<String> = self.state.files.keys().filter(|p| !self.local.contains_key(*p) && spec.route(p).is_some_and(|(i, rel)| spec.area(i).keep_when_missing(rel))).cloned().collect();
        self.broken.extend(missing);
        // 사라진 기록 중 이름(마지막 조각)이 같은 못 올린 파일과 **내용이 같은** 것은 옮김으로 본다. 이름만 같은 다른 문서의 지움은 막지 않는다(R0739 4d 2회차)
        let mut held: Vec<String> = Vec::new();
        for (p, rec) in self.state.files.iter().filter(|(p, _)| !self.local.contains_key(*p)) {
            let Some((i, _)) = spec.route(p) else { continue };
            let Some(cands) = unsynced_at.get(&i) else { continue };
            let name = p.rsplit('/').next().unwrap_or(p);
            let area = spec.area(i);
            let same = cands.iter().filter(|c| c.rsplit('/').next() == Some(name)).any(|c| match area.read(c) {
                Ok(Some(v)) => content_mac(self.keys, &area.canonical_bytes(c, &v)) == rec.hmac,
                Ok(None) => false,
                Err(_) => true, // 읽지 못하면 같은 것으로 보아 지우지 않는다
            });
            if same {
                held.push(p.clone());
            }
        }
        self.broken.extend(held);
    }

    /// 잠금 안에서 지금 파일이 `expect`(없으면 None)와 같을 때만 `value` 로 바꾼다. 같지 않으면 false(그사이 사용자가 고쳤다)
    fn write_local(&self, path: &str, expect: Option<&str>, value: &Value) -> Result<bool, SyncError> {
        let (area, rel) = self.route(path).ok_or_else(|| local_err(format!("{path} 는 켠 영역의 경로가 아니라 쓰지 않았어요.")))?;
        let base = self.state.files.get(path).map(|r| &r.base);
        area.write(rel, expect, value, &|v| content_mac(self.keys, &area.canonical_bytes(rel, &area.local_view(rel, v, base))))
    }

    fn delete_local(&self, path: &str, expect: &str) -> Result<bool, SyncError> {
        let (area, rel) = self.route(path).ok_or_else(|| local_err(format!("{path} 는 켠 영역의 경로가 아니라 지우지 않았어요.")))?;
        area.delete(rel, expect, &|v| content_mac(self.keys, &area.canonical_bytes(rel, v)))
    }

    // ----- 서버 -----

    fn meta(&self, id: &str, path: &str) -> String {
        encrypt_meta(self.keys, &random_bytes::<12>(), id, &json!({"path": path, "mtime": now_ms(), "device": self.device}).to_string())
    }

    fn id_of(&self, path: &str) -> String {
        self.state.files.get(path).map(|r| r.id.clone()).unwrap_or_else(|| path_id(self.keys, path))
    }

    /// 서버 항목의 경로 — 메타를 풀어 허용된 경로이고 id 가 그 경로에서 나온 것일 때만(서버가 준 값을 믿지 않는다). 아니면 None
    fn entry_path(&self, e: &Entry) -> Option<String> {
        let meta = decrypt_meta(self.keys, &e.id, e.meta.as_deref()?).ok()?;
        let path = serde_json::from_str::<Value>(&meta).ok()?.get("path")?.as_str()?.to_string();
        (self.spec.route(&path).is_some() && path_id(self.keys, &path) == e.id).then_some(path)
    }

    /// 같은 볼트의 **다른 디자이너 영역**(`note/`·`pad/`, R0739 4c) 항목인가 — 풀리는 메타의 경로가 그 앞머리이고 `path_id` 가 맞을 때만. 이 엔진은 그 항목을 받지도 지우지도 않는다(영역이 없어서 `entry_path` 가 None).
    fn other_area(&self, e: &Entry) -> bool {
        let Some(meta) = e.meta.as_deref().and_then(|m| decrypt_meta(self.keys, &e.id, m).ok()) else { return false };
        let Some(path) = serde_json::from_str::<Value>(&meta).ok().and_then(|v| v.get("path").and_then(Value::as_str).map(str::to_string)) else { return false };
        super::area::OTHER_AREA_PREFIXES.iter().any(|p| path.starts_with(p)) && path_id(self.keys, &path) == e.id
    }

    fn download(&self, path: &str, e: &Entry) -> Result<Value, SyncError> {
        let r = self.api.call("GET", "/api/file", &[("id", &e.id), ("version", &e.version.to_string())], &[], None, &[200])?;
        let data = |m: String| SyncError::new(ErrKind::Data, m);
        let plain = decrypt_file(self.keys, &e.id, &r.body).map_err(|err| data(format!("서버의 {path}: {err}")))?;
        let (area, rel) = self.known(path);
        let max_file = area.max_file();
        if plain.len() > max_file || e.hmac.as_deref().is_some_and(|h| h != content_mac(self.keys, &plain)) {
            return Err(data(format!("서버의 {path} 내용이 손상됐어요.")));
        }
        area.decode(rel, &plain).map(|v| self.canon(path, &v)).ok_or_else(|| data(format!("서버의 {path} 를 읽지 못했어요(JSON 객체가 아니에요).")))
    }

    /// 손상된 서버 항목(풀기·표식·모양 오류) 하나가 동기화 전체를 막지 않게 건너뛴다(None). 통신·서버 오류는 그대로 올린다 — 커서가 나아가지 않아 다음 번에 다시 받는다
    fn download_or_skip(&mut self, path: &str, e: &Entry) -> Result<Option<Value>, SyncError> {
        match self.download(path, e) {
            Ok(v) => Ok(Some(v)),
            Err(err) if err.kind == ErrKind::Data => {
                self.report.skipped += 1;
                Ok(None)
            }
            Err(err) => Err(err),
        }
    }

    /// 이 경로의 영역이 로컬 쓰기·지우기 오류를 그 파일 하나의 일로 보는가(`Area::soft_local_errors`)
    fn soft(&self, path: &str) -> bool {
        self.route(path).is_some_and(|(a, _)| a.soft_local_errors())
    }

    /// 기준으로 남길 모양 — 영역이 정한다(JSON 영역은 값 그대로, 이진 영역은 표식)
    fn stored_base(&self, path: &str, v: &Value) -> Value {
        let (a, rel) = self.known(path);
        a.base_mark(rel, v)
    }

    /// 이 PC 에서 읽지 못하거나 없어 건드리지 않은 파일을 그 영역이 '돌아올 때까지 기다리는' 것으로 보나(`Area::keep_when_missing`) — 그러면 받을 판을 건너뛰지 않게 서버 커서를 붙든다.
    /// 안 붙들면 파일이 돌아와도 그 판이 목록에 다시 오지 않아 다른 기기가 다시 고칠 때까지 옛 값에 머문다
    fn waits_for_local(&self, path: &str) -> bool {
        self.broken.contains(path) && self.spec.route(path).is_some_and(|(i, rel)| self.spec.area(i).keep_when_missing(rel))
    }

    /// 이번 맞춤에서 못 옮긴 파일을 알린다 — 같은 파일이 같은 까닭으로 올리기·받기 양쪽에서 걸려도 한 줄만 적는다
    fn note_failed(&mut self, path: &str, msg: &str) {
        let line = format!("{path} — {msg}");
        if !self.report.failed.contains(&line) {
            self.report.failed.push(line);
        }
    }

    /// 이 경로가 지금 쓰기·지우기를 받으면 안 되면(`Area::busy` — 패드에 열려 있는 계산서) 미룬 것으로 적고 true 를 돌려준다. 호출한 쪽은 그 경로를 건드리지 않고 넘어간다
    fn defer_busy(&mut self, path: &str) -> bool {
        let busy = self.route(path).is_some_and(|(a, rel)| a.busy(rel));
        if busy && !self.report.busy.iter().any(|p| p == path) {
            self.report.busy.push(path.to_string());
            if !self.report.deferred.iter().any(|p| p == path) {
                self.report.deferred.push(path.to_string());
            }
        }
        busy
    }

    fn record(&mut self, path: &str, id: &str, version: i64, hmac: &str, base: &Value) {
        let base = self.stored_base(path, base);
        self.state.files.insert(path.to_string(), Rec { id: id.to_string(), version, hmac: hmac.to_string(), base, stamp: None });
    }

    // ----- ① 올리기·지우기 -----

    fn push_all(&mut self) -> Result<(), SyncError> {
        // 켠 영역이 모르는 경로(끈 영역의 기록)는 맞추지 않는다 — 이 PC 에 안 보인다고 서버에서 지우지 않게
        let paths: BTreeSet<String> = self.local.keys().chain(self.state.files.keys()).filter(|p| self.spec.route(p).is_some()).cloned().collect();
        if !self.confirm_deletes {
            self.check_mass_delete()?;
        }
        for path in paths {
            let (loc, rec) = (self.local.get(&path).cloned(), self.state.files.get(&path).cloned());
            match (loc, rec) {
                (None, None) => {}
                (Some(_), _) if self.held.contains(&path) => {}
                (Some(l), Some(r)) if l.mac == r.hmac => {}
                (None, Some(_)) if self.broken.contains(&path) => {} // 읽지 못한 파일은 "지웠다"가 아니다
                (None, Some(r)) => self.delete_remote(&path, &r)?,
                (Some(l), r) => self.put_local(&path, l, r)?,
            }
        }
        Ok(())
    }

    /// 자료 폴더가 통째로(또는 한 갈래가) 사라진 것(옮김·드라이브 끊김)을 "전부 지웠다"로 보고 서버에서 지우지 않게 — 갈래별로 센다.
    /// 노트 규칙 갈래(`Area::mass_relaxed`, 계산서 폴더)는 같은 맞춤에서 새로 나타난 같은 내용 파일(옮김·이름 바꾸기)을 사라짐에서 빼고, 알던 파일이 `MASS_SMALL` 개 미만이면 전부 사라질 때만 멈춘다
    fn check_mass_delete(&self) -> Result<(), SyncError> {
        struct Group {
            known: usize,
            gone: usize,
            place: String,
            /// 사라진 파일들의 내용 표식(옮김 짝짓기용 — 노트 규칙 갈래만 쓴다)
            vanished: Vec<String>,
            relaxed: bool,
        }
        let mut by: BTreeMap<(usize, &'static str), Group> = BTreeMap::new();
        for (p, rec) in &self.state.files {
            let Some((i, rel)) = self.spec.route(p) else { continue }; // 끈 영역의 기록은 세지 않는다
            let area = self.spec.area(i);
            if area.trash(&rec.base) {
                continue; // 휴지통에 있던 것은 세지 않는다
            }
            if self.purged.contains(p) {
                continue; // 앱이 영구 삭제한 것(메모) — 휴지통에 넣고 한 주기 안에 비우면 기준에는 아직 deleted:false 라서
            }
            let label = area.mass_group(rel);
            let c = by.entry((i, label)).or_insert_with(|| Group { known: 0, gone: 0, place: area.mass_place(rel), vanished: Vec::new(), relaxed: area.mass_relaxed(label) });
            c.known += 1;
            if !self.local.contains_key(p) && !self.broken.contains(p) {
                c.gone += 1;
                c.vanished.push(rec.hmac.clone());
            }
        }
        for ((i, label), mut g) in by {
            if g.relaxed {
                // 같은 맞춤에서 새로 나타난 파일(기록 없음) 중 내용이 같은 것은 옮김·이름 바꾸기다 — 같은 내용 한 개당 한 번씩만 짝짓는다
                let mut fresh: Vec<&str> = self.local.iter().filter(|(p, _)| !self.state.files.contains_key(*p) && self.spec.route(p).is_some_and(|(j, rel)| j == i && self.spec.area(j).mass_group(rel) == label)).map(|(_, l)| l.mac.as_str()).collect();
                for m in &g.vanished {
                    if let Some(at) = fresh.iter().position(|f| f == m) {
                        fresh.swap_remove(at);
                        g.gone -= 1;
                    }
                }
            }
            let stop = if g.relaxed { g.known >= MASS_DELETE_MIN && if g.known < MASS_SMALL { g.gone == g.known } else { g.gone * 2 > g.known } } else { g.known >= MASS_DELETE_MIN && g.gone * 2 > g.known };
            if stop {
                let (known, gone, place) = (g.known, g.gone, g.place);
                return Err(SyncError::new(
                    ErrKind::MassDelete,
                    format!("이 PC 에서 {label} {known}개 중 {gone}개가 한꺼번에 사라져 동기화를 멈췄어요. {place}에 잠시 닿지 못하는 것일 수 있어요 — 닿게 한 뒤 다시 맞추면 저절로 이어져요. 정말 지운 것이면 설정의 [지운 것이 맞아요 — 올리기]를 눌러 주세요(다른 기기에서도 지워져요)."),
                ));
            }
        }
        Ok(())
    }

    /// 서버가 옛 백업으로 되돌려졌는지 본다 — 서버가 주는 마지막 판 번호(`cursor`)가 내 커서보다 작으면 번호가 거꾸로 간 것이다.
    /// 그대로 두면 되돌린 뒤 새로 생긴 판(번호가 내 커서보다 작다)을 영영 못 받는다. 커서를 0 으로 돌려 전체를 다시 견준다:
    /// 서버에 같은 내용으로 있는 파일은 판 번호만 고치고, 그 밖의 파일(서버 쪽이 옛 내용이거나 없거나 지워짐)은 기준을 버려 '기준 없는 합치기'로 보낸다 —
    /// 판 번호가 되돌려져 겹칠 수 있어 옛 기준 판으로 덮어쓰지 않는다(다른 기기가 되돌린 뒤 고친 것을 말없이 덮지 않게). 이 기기의 새 내용은 서버로 다시 올라가거나 충돌 사본으로 남는다.
    fn check_rollback(&mut self) -> Result<(), SyncError> {
        if self.state.cursor == 0 {
            return Ok(());
        }
        // since 를 아주 크게 주면 항목 없이 서버의 마지막 판 번호만 돌아온다
        let head = self.api.call("GET", "/api/changes", &[("since", &i64::MAX.to_string())], &[], None, &[200])?.json()?;
        let seq = head.get("cursor").and_then(Value::as_i64).ok_or_else(|| server_err("서버의 변경 목록을 읽지 못했어요."))?;
        if seq >= self.state.cursor {
            return Ok(());
        }
        let all = self.api.call("GET", "/api/changes", &[("since", "0")], &[], None, &[200])?.json()?;
        let server: BTreeMap<String, Entry> = all.get("entries").and_then(Value::as_array).into_iter().flatten().filter_map(entry_of).map(|e| (e.id.clone(), e)).collect();
        let paths: Vec<String> = self.state.files.keys().cloned().collect();
        for p in paths {
            let Some(rec) = self.state.files.get(&p) else { continue };
            match server.get(&rec.id) {
                Some(e) if !e.deleted && e.hmac.as_deref() == Some(rec.hmac.as_str()) => {
                    let v = e.version;
                    if let Some(r) = self.state.files.get_mut(&p) {
                        r.version = v;
                    }
                }
                _ => {
                    self.state.files.remove(&p);
                }
            }
        }
        self.state.cursor = 0;
        Ok(())
    }

    /// 기준이 없는 첫 맞춤(`fresh` = 처음 맞추는 영역 번호들 — 처음 연결하거나 새로 켠 영역)에서, 서버에 이미 묘비가 있는 경로(영구 삭제된 것)는 서버의 삭제가 이긴다 —
    /// 이 기기의 그 파일은 `conflicts/` 로 옮기고 되살리지 않는다. 기준이 있는 파일은 "고친 쪽이 이긴다"(묘비 위 올리기 = 되살리기)가 그대로다.
    fn honor_tombstones(&mut self, fresh: &BTreeSet<usize>) -> Result<(), SyncError> {
        // 처음 맞춤인 영역의 파일 + 지난번에 묘비를 못 따르고 미룬 경로(기록이 아직 없는 것만) — 미룬 것은 '처음'이 아니게 돼도 올려서 되살리면 안 된다
        let pending = self.state.tomb_pending.clone();
        let mine: Vec<String> = self
            .local
            .keys()
            .filter(|p| self.spec.route(p).is_some_and(|(i, _)| fresh.contains(&i)) || (pending.contains(*p) && !self.state.files.contains_key(*p)))
            .cloned()
            .collect();
        let mut still: BTreeSet<String> = BTreeSet::new();
        if mine.is_empty() {
            self.state.tomb_pending = still;
            return Ok(());
        }
        let ch = self.api.call("GET", "/api/changes", &[("since", "0")], &[], None, &[200])?.json()?;
        let dead: BTreeSet<String> = ch.get("entries").and_then(Value::as_array).into_iter().flatten().filter_map(entry_of).filter(|e| e.deleted).map(|e| e.id).collect();
        if dead.is_empty() {
            self.state.tomb_pending = still;
            return Ok(());
        }
        for path in mine {
            let id = path_id(self.keys, &path);
            if !dead.contains(&id) {
                continue;
            }
            if self.defer_busy(&path) {
                self.held.insert(path.clone()); // 열려 있는 파일은 지우지도 올리지도 않는다 — 닫은 뒤 다음 번에
                still.insert(path);
                continue;
            }
            let l = self.local[&path].clone();
            // 같은 경로를 지웠어도 이 기기의 파일이 지워진 마지막 내용과 다르면 다른 문서다 — 지우지 않고 올린다(이름만 같은 새 문서). 마지막 내용을 모르면(큰 파일·옛 서버) 되찾을 수 있는 휴지통으로
            if self.last_live_hash(&id).is_some_and(|h| h != l.mac) {
                continue;
            }
            // 되살릴 수 있는 곳(휴지통)으로 옮기는 영역은 지운 내용을 `conflicts/` 에 또 남기지 않는다
            let copy = if self.route(&path).is_some_and(|(a, _)| a.recoverable_delete()) {
                "휴지통(.trash)".to_string()
            } else {
                let Some(f) = self.full(&path, &l) else {
                    self.held.insert(path.clone());
                    still.insert(path.clone());
                    self.report.deferred.push(path);
                    continue;
                };
                self.save_to_conflicts(&path, &f.value)?
            };
            let moved = match self.delete_local(&path, &l.mac) {
                Ok(m) => m,
                Err(e) if self.soft(&path) => {
                    // 이 파일 하나를 못 옮겼다 — 올리지도 않고(되살리지 않는다) 알린 뒤 나머지를 잇는다. 다음 맞춤도 이 경로는 묘비를 먼저 따른다
                    self.note_failed(&path, &e.msg);
                    self.held.insert(path.clone());
                    still.insert(path);
                    continue;
                }
                Err(e) => return Err(e),
            };
            if moved {
                self.local.remove(&path);
                self.report.conflicts.push(ConflictInfo { path, copy, keys: vec!["deleted_on_server".to_string()] });
            } else {
                // 그사이 사용자가 고쳤다 — 건드리지 않고 이번에는 올리지도 않는다
                self.held.insert(path.clone());
                self.report.deferred.push(path);
            }
        }
        self.state.tomb_pending = still;
        Ok(())
    }

    /// 지워진 파일이 마지막으로 살아 있던 때의 내용 표식 — 서버 기록(`/api/history`)의 가장 새 '지워지지 않은' 판. 모르면(큰 파일은 표식을 감춘다·옛 서버·통신 실패) None
    fn last_live_hash(&self, id: &str) -> Option<String> {
        let v = self.api.call("GET", "/api/history", &[("id", id)], &[], None, &[200]).ok()?.json().ok()?;
        let row = v.get("versions")?.as_array()?.iter().find(|r| r.get("deleted").and_then(Value::as_bool) != Some(true))?;
        row.get("hmac")?.as_str().map(str::to_string)
    }

    fn delete_remote(&mut self, path: &str, r: &Rec) -> Result<(), SyncError> {
        let meta = self.meta(&r.id, path);
        let res = self.api.call("DELETE", "/api/file", &[("id", &r.id), ("base", &r.version.to_string())], &[("X-Meta", &meta)], None, &[200, 409])?;
        let v = res.json()?;
        if res.status == 200 {
            self.state.files.remove(path);
            self.report.deleted_remote += 1;
            return Ok(());
        }
        // 내가 지운 사이 다른 기기가 고쳤다 — 고친 쪽을 되살린다(잃지 않게)
        let cur = v.get("current").and_then(entry_of).ok_or_else(|| server_err("서버의 충돌 답을 읽지 못했어요."))?;
        if cur.deleted {
            self.state.files.remove(path);
            return Ok(());
        }
        if self.defer_busy(path) {
            return Ok(());
        }
        let Some(value) = self.download_or_skip(path, &cur)? else { return Ok(()) };
        match self.write_local(path, None, &value) {
            Ok(true) => {
                let mac = content_mac(self.keys, &self.canon_bytes(path, &value));
                self.record(path, &cur.id, cur.version, &mac, &value);
                self.report.pulled += 1;
            }
            Ok(false) => self.report.deferred.push(path.to_string()),
            Err(e) if self.soft(path) => self.note_failed(&path, &e.msg),
            Err(e) => return Err(e),
        }
        Ok(())
    }

    fn put_local(&mut self, path: &str, first: Loc, rec: Option<Rec>) -> Result<(), SyncError> {
        let id = self.id_of(path);
        let light = first.lazy;
        // 훑을 때 표식만 둔 파일은 올리기 직전에 한 파일씩 읽는다 — 읽는 사이 달라졌으면 이번에는 미룬다
        let Some(mut cur) = self.full(path, &first) else {
            self.report.deferred.push(path.to_string());
            return Ok(());
        };
        let mut base_ver = rec.as_ref().map_or(0, |r| r.version);
        let mut base_val = rec.map(|r| r.base);
        for _ in 0..4 {
            let blob = encrypt_file(self.keys, &random_bytes::<12>(), &id, &cur.bytes);
            let meta = self.meta(&id, path);
            let res = self.api.call(
                "PUT",
                "/api/file",
                &[("id", &id), ("base", &base_ver.to_string())],
                &[("Content-Type", "application/octet-stream"), ("X-Meta", &meta), ("X-Hmac", &cur.mac)],
                Some(&blob),
                &[200, 409],
            )?;
            let v = res.json()?;
            if res.status == 200 {
                let e = v.get("entry").and_then(entry_of).ok_or_else(|| server_err("서버의 올리기 답을 읽지 못했어요."))?;
                self.record(path, &id, e.version, &cur.mac, &cur.value);
                let kept = if light { Loc { value: Value::Null, bytes: Vec::new(), mac: cur.mac.clone(), lazy: true } } else { cur };
                self.local.insert(path.to_string(), kept);
                if v.get("status").and_then(Value::as_str) != Some("same") {
                    self.report.pushed += 1;
                }
                return Ok(());
            }
            // 409 — 내가 아는 판 뒤에 서버에 새 판이 있다: 받아서 합치고 그 판 위에 다시 올린다
            let remote = v.get("current").and_then(entry_of).ok_or_else(|| server_err("서버의 충돌 답을 읽지 못했어요."))?;
            let Some(rv) = self.download_or_skip(path, &remote)? else { return Ok(()) };
            let rmac = content_mac(self.keys, &self.canon_bytes(path, &rv));
            if rmac == cur.mac {
                self.record(path, &id, remote.version, &cur.mac, &cur.value);
                return Ok(());
            }
            if self.defer_busy(path) {
                return Ok(()); // 열려 있는 파일에는 받은 판을 쓰지 않는다 — 충돌 사본도 아직 만들지 않는다(닫은 뒤 다음 번에 합친다)
            }
            let Some((area, rel)) = self.route(path) else { return Ok(()) };
            let Merge { merged, prefer_local } = area.merge_at(rel, base_val.as_ref(), &cur.value, &rv);
            if !merged.conflicts.is_empty() {
                let loser = if prefer_local { &rv } else { &cur.value };
                let copy = match self.save_conflict(path, loser) {
                    Ok(c) => c,
                    Err(e) if self.soft(path) => {
                        // 사본을 못 만들면 내 판을 덮지 않는다 — 이 파일 하나만 건너뛰고 알린다
                        self.note_failed(&path, &e.msg);
                        self.report.deferred.push(path.to_string());
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                };
                self.report.conflicts.push(ConflictInfo { path: path.to_string(), copy, keys: merged.conflicts.clone() });
            }
            let bytes = self.canon_bytes(path, &merged.value);
            let mac = content_mac(self.keys, &bytes);
            if mac != cur.mac {
                match self.write_local(path, Some(&cur.mac), &merged.value) {
                    Ok(true) => {}
                    Ok(false) => {
                        self.report.deferred.push(path.to_string());
                        return Ok(());
                    }
                    Err(e) if self.soft(path) => {
                        self.note_failed(&path, &e.msg);
                        self.report.deferred.push(path.to_string());
                        return Ok(());
                    }
                    Err(e) => return Err(e),
                }
            }
            self.report.merged += 1;
            // 합친 곳을 기준으로 삼는다 — 올리기가 실패해 다음 번에 다시 합쳐도 같은 충돌 사본이 또 생기지 않게
            self.record(path, &id, remote.version, &rmac, &rv);
            base_ver = remote.version;
            base_val = self.state.files.get(path).map(|r| r.base.clone());
            cur = Loc { value: self.canon(path, &merged.value), bytes, mac, lazy: false };
        }
        self.report.deferred.push(path.to_string()); // 계속 다른 기기가 먼저 올린다 — 다음 번에
        Ok(())
    }

    /// 진 쪽 내용을 남긴다. 항목(할 일·일정·회의·메모)은 새 항목으로 — 화면에서 바로 보고 고를 수 있게. 보드 설정 등은 이 기기의 보관함 파일로
    fn save_conflict(&self, path: &str, loser: &Value) -> Result<String, SyncError> {
        let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M").to_string();
        if let Some((area, rel)) = self.route(path) {
            if let Some((copy_rel, v)) = area.conflict_copy(rel, loser, &self.device, &stamp) {
                // 영역이 낸 사본 경로도 받는 경로와 같은 검사를 거친다
                let wire = area_wire(path, rel, &copy_rel);
                if self.spec.route(&wire).is_none() {
                    return Err(local_err(format!("충돌 사본 경로 {wire} 가 켠 영역의 규칙에 맞지 않아 만들지 않았어요.")));
                }
                if !area.write(&copy_rel, None, &v, &|x| content_mac(self.keys, &area.canonical_bytes(&copy_rel, x)))? {
                    return Err(local_err("충돌 사본을 만들지 못했어요(같은 이름이 이미 있어요)."));
                }
                area.copy_companions(rel, &copy_rel);
                return Ok(wire);
            }
        }
        self.save_to_conflicts(path, loser)
    }

    /// 이 기기의 보관함(`conflicts/`)에 파일로 남긴다 — 사본으로 만들 수 없는 파일(보드 설정 등)과 서버에서 지워진 파일용
    fn save_to_conflicts(&self, path: &str, value: &Value) -> Result<String, SyncError> {
        // 이름: <경로>.<날짜_시각(초)>[-<일련>].json — 같은 초에 여러 번 져도 서로 덮지 않는다(분 단위 이름은 덮였다, 검토 7)
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
        let stem = conflict_stem(path, &|b: &[u8]| content_mac(self.keys, b));
        // 같은 경로·같은 내용이 이미 있으면 새로 만들지 않는다 — 쓰기가 실패해(`failed`) 같은 충돌을 맞출 때마다 다시 합치는 동안 사본이 쌓이지 않게
        let body = fsio::dumps(value);
        if let Ok(dir) = fs::read_dir(self.env.conflicts_dir()) {
            for e in dir.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with(&format!("{stem}.")) && n.ends_with(".json") && fs::read(e.path()).is_ok_and(|b| b == body.as_bytes()) {
                    return Ok(format!("conflicts/{n}"));
                }
            }
        }
        let base = format!("{stem}.{stamp}");
        let mut name = format!("{base}.json");
        let mut n = 1;
        while self.env.conflicts_dir().join(&name).exists() {
            n += 1;
            name = format!("{base}-{n}.json");
        }
        super::state::write_atomic(&self.env.conflicts_dir().join(&name), body.as_bytes(), false)?;
        Ok(format!("conflicts/{name}"))
    }

    // ----- ② 받기 -----

    fn pull(&mut self) -> Result<(), SyncError> {
        let since = self.state.cursor.to_string();
        let ch = self.api.call("GET", "/api/changes", &[("since", &since)], &[], None, &[200])?.json()?;
        let cursor = ch.get("cursor").and_then(Value::as_i64).ok_or_else(|| server_err("서버의 변경 목록을 읽지 못했어요."))?;
        let entries: Vec<Entry> = ch.get("entries").and_then(Value::as_array).map(|a| a.iter().filter_map(entry_of).collect()).unwrap_or_default();
        // 열려 있어(`Area::busy`) 받지 못하고 미룬 항목이 있으면 커서를 앞으로 보내지 않는다 — 안 그러면 닫은 뒤에도 그 판이 목록에 다시 오지 않아 영영 못 받는다(받은 항목은 판 번호로 건너뛴다)
        let stalled = self.spec.any_stalled();
        // 붙든 항목이 있어도 그 항목의 판 바로 앞까지는 커서를 앞으로 보낸다(`floor`) — 안 그러면 껐다 켜서 커서가 0 이 된 영역이 붙든 채 맞출 때마다 처음부터 받는다.
        // 판 번호는 서버의 전역 번호(`cursor` 와 같은 줄)라 그 앞까지는 모두 처리했거나 일부러 건너뛴 것이다. 쉬는 영역(`stalled`)은 어느 항목이 그 영역 것인지 모르니 그대로 붙든다
        let mut floor = i64::MAX;
        for e in entries {
            let Some(path) = self.entry_path(&e) else {
                if !self.other_area(&e) {
                    self.report.skipped += 1; // 다른 디자이너 영역(노트·패드)의 항목은 이 엔진 몫이 아니라 '건너뜀'으로 세지 않는다(4c)
                }
                continue;
            };
            let rec = self.state.files.get(&path).cloned();
            if rec.as_ref().is_some_and(|r| r.version >= e.version) {
                continue; // 방금 내가 올린 판이거나 이미 받은 판
            }
            let cur = self.read_local(&path).map_err(|()| local_err(format!("{path} 를 읽지 못했어요.")));
            let cur = match cur {
                Ok(c) => c,
                Err(_) => {
                    self.report.skipped += 1; // 이 PC 의 파일이 깨졌다 — 덮어쓰지 않는다
                    if self.waits_for_local(&path) {
                        floor = floor.min(e.version.saturating_sub(1)); // 고쳐지면 그때 받는다(`Area::keep_when_missing`)
                    }
                    continue;
                }
            };
            let cur_mac = cur.as_ref().map(|c| c.mac.clone());
            if cur_mac.as_deref() != rec.as_ref().map(|r| r.hmac.as_str()) {
                // 마지막으로 맞춘 뒤 이 PC 에서 고쳤다(또는 처음 보는 파일) — 같은 내용이면 맞춘 것으로, 아니면 다음 번 올리기에서 합친다
                // 지문이 같은데 내용이 달랐다(수정 시각을 보존한 덮어쓰기) — 지문을 버려야 다음 훑기가 다시 읽어 올린다
                if let Some(r) = self.state.files.get_mut(&path) {
                    r.stamp = None;
                }
                if let (false, Some(l)) = (e.deleted, &cur) {
                    if e.hmac.as_deref() == Some(l.mac.as_str()) {
                        let (mac, value) = (l.mac.clone(), l.value.clone());
                        self.record(&path, &e.id, e.version, &mac, &value);
                        continue;
                    }
                }
                if self.waits_for_local(&path) {
                    floor = floor.min(e.version.saturating_sub(1));
                    if cur.is_none() {
                        // 있던 파일이 없다 — 서버 새 판을 받지 않고 붙든다. 까닭과 푸는 길을 알린다(동기화 폴더가 내려받는 중이면 파일이 돌아오고, 아니면 스위치를 껐다 켜 서버 값으로 다시 만든다)
                        self.note_failed(&path, "이 PC 에 설정 파일이 없어 서버의 새 판을 받지 않았어요 — 파일을 되살리거나, 서버 값으로 다시 만들려면 [볼트 설정] 스위치를 껐다 켜세요.");
                    }
                }
                self.report.deferred.push(path);
                continue;
            }
            if (e.deleted && cur_mac.is_some()) || (!e.deleted && cur_mac != e.hmac) {
                if self.defer_busy(&path) {
                    floor = floor.min(e.version.saturating_sub(1));
                    continue;
                }
            }
            if e.deleted {
                if let Some(m) = &cur_mac {
                    match self.delete_local(&path, m) {
                        Ok(true) => {}
                        Ok(false) => {
                            self.report.deferred.push(path);
                            continue;
                        }
                        Err(err) if self.soft(&path) => {
                            // 이 파일 하나를 못 옮겼다 — 알리고 커서를 붙들어 다음 번에 다시 해 보며 나머지를 잇는다
                            self.note_failed(&path, &err.msg);
                            floor = floor.min(e.version.saturating_sub(1));
                            continue;
                        }
                        Err(err) => return Err(err),
                    }
                    self.report.deleted_local += 1;
                }
                self.state.files.remove(&path);
                continue;
            }
            if cur_mac.is_some() && cur_mac == e.hmac {
                let l = cur.unwrap_or_else(|| unreachable!("cur_mac 가 있으면 cur 도 있다"));
                self.record(&path, &e.id, e.version, &l.mac, &l.value);
                continue;
            }
            let Some(value) = self.download_or_skip(&path, &e)? else { continue };
            match self.write_local(&path, cur_mac.as_deref(), &value) {
                Ok(true) => {}
                Ok(false) => {
                    self.report.deferred.push(path);
                    continue;
                }
                Err(err) if self.soft(&path) => {
                    self.note_failed(&path, &err.msg);
                    floor = floor.min(e.version.saturating_sub(1));
                    continue;
                }
                Err(err) => return Err(err),
            }
            let mac = content_mac(self.keys, &self.canon_bytes(&path, &value));
            self.record(&path, &e.id, e.version, &mac, &value);
            self.report.pulled += 1;
        }
        if !stalled {
            // 붙든 항목이 없으면 `floor` 가 최대값이라 서버의 마지막 판까지, 있으면 가장 이른 붙든 판 바로 앞까지(이미 앞서 있던 커서보다 뒤로는 가지 않는다)
            self.state.cursor = if floor == i64::MAX { cursor } else { self.state.cursor.max(cursor.min(floor)) };
        }
        Ok(())
    }
}

/// 같은 영역 안의 다른 경로(`new_rel`)의 선 위 경로 — `path` 는 `rel` 의 선 위 경로이므로 앞머리를 그대로 쓴다
fn area_wire(path: &str, rel: &str, new_rel: &str) -> String {
    format!("{}{new_rel}", &path[..path.len() - rel.len()])
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// 4d B9 — 충돌 보관 파일 이름은 경로가 아무리 길어도 255바이트 안이고, 앞이 같은 긴 경로끼리 서로 다른 이름이다
    #[test]
    fn conflict_file_names_stay_within_255_bytes_and_stay_distinct_for_long_paths() {
        let tag = |b: &[u8]| format!("{:08x}{}", b.iter().fold(7u32, |h, x| h.wrapping_mul(31).wrapping_add(*x as u32)), "0".repeat(56));
        let seg = "표".repeat(80);
        let (p1, p2) = (format!("pad/docs/{seg}/{seg}/{seg}/a.json"), format!("pad/docs/{seg}/{seg}/{seg}/b.json"));
        let (s1, s2) = (conflict_stem(&p1, &tag), conflict_stem(&p2, &tag));
        for s in [&s1, &s2] {
            // 이름 = <줄인 경로>.<날짜_시각(초)>-<일련 두 자리>.json
            assert!(format!("{s}.2026-12-11_10-00-00-99.json").len() <= 255, "{} 바이트", s.len());
        }
        assert_ne!(s1, s2, "앞이 같아도 경로 전체의 해시가 달라 겹치지 않는다");
        assert_eq!(conflict_stem("hub/todo/a.json", &tag), "hub_todo_a", "짧은 경로는 그대로");
    }

    /// 검토 12 — `set_auto` 는 연결·연결 끊기·동기화와 같은 실행 잠금 안에서 읽고 쓴다(옛 설정을 읽고 있다가 연결이 끊긴 뒤 설정 파일을 되살리지 않게)
    #[test]
    fn set_auto_waits_for_the_run_lock_and_never_resurrects_a_forgotten_config() {
        let td = tempfile::tempdir().unwrap();
        let env = Env::new(td.path().join("d"), td.path().join("s"));
        env.save_config(&Config { url: "https://a.b".into(), auto: true, name: "n".into(), ..Config::default() }).unwrap();
        let guard = run_lock(&env).unwrap();
        // 잠금을 쥔 동안에는 못 바꾼다(기다리다 Busy)
        let e = set_auto_within(&env, false, Duration::from_millis(80)).expect_err("실행 잠금 밖에서 읽고 쓰면 안 된다");
        assert_eq!(e.kind, ErrKind::Busy, "{e}");
        assert!(env.load_config().unwrap().unwrap().auto, "설정은 그대로");
        // 기다리는 사이 연결이 끊겨도(설정 지움) 되살리지 않는다
        let env2 = env.clone();
        let t = std::thread::spawn(move || set_auto_within(&env2, false, Duration::from_secs(5)));
        std::thread::sleep(Duration::from_millis(100));
        env.forget().unwrap();
        drop(guard);
        let r = t.join().unwrap();
        assert_eq!(r.expect_err("연결이 없다").kind, ErrKind::Config);
        assert!(env.load_config().unwrap().is_none(), "끊긴 연결의 설정이 되살아나지 않는다");
        // 잠금이 비면 바로 바뀐다
        env.save_config(&Config { url: "https://a.b".into(), auto: true, name: "n".into(), ..Config::default() }).unwrap();
        set_auto(&env, false).unwrap();
        assert!(!env.load_config().unwrap().unwrap().auto);
    }
}
