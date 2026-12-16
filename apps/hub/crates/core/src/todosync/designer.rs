//! 디자이너(껍데기)가 쓰는 동기화 한 벌(R0739 4b, `docs/연동.md` 5·6절) — 껍데기 `shell/src/sync.rs` 는 이 모듈을 부르는 얇은 층(명령·자동 스레드·이벤트)이다.
//! 시험이 진짜 서버로 돌 수 있게(껍데기 crate 는 서버 시험 도구가 없다) 규칙은 여기 두었다.
//!
//! - 이 기기 상태는 디자이너 자기 폴더(`designer_sync_dir`)에 둔다 — `config.json`·`secret.json`·`state.json`·`last.json`·`conflicts/`. 영역 스위치는 `config.json` 의 `areas` 칸(`Config::extra`, 엔진은 뜻을 모른다).
//! - 볼트 확인문은 `ergo-designer-vault-check-v1`. 이 엔진이 도는 영역은 `hub/`(할 일 + 설정 섹션)와 패드 둘(`pad/docs/` 계산서 폴더·`pad/lib/` 표·서식·내 선정기, 4d — `padarea.rs`)이고 스위치는 `hub_todo`·`hub_settings`·`pad_docs`·`pad_lib` 이다. 노트(`note/`)는 노트 웹의 `SyncClient` 가 맞추고(4c) 이 엔진은 그 항목을 건너뛴다 —
//!   노트 스위치(`note`)는 같은 `config.json` 의 `areas` 에 있고, 노트 탭이 껍데기 명령 `sync_link` 로 접속 정보를 받을 때 [`link`] 가 본다(패드 폴더가 볼트 안이면 노트가 건너뛸 자리 `pad_skip` 도 준다).
//! - 연결에 성공하면 이 PC 의 **옛 허브 동기화**(`ErgoHub\todo_sync`)를 끈다(`todosync::disconnect` — 설정·열쇠를 지우고 옛 서버의 이 기기 등록을 푼다, 옛 서버 자료는 그대로).
//!   끄기에 실패해도 연결은 성공으로 두고 까닭을 알린다. 디자이너 연결을 끊으면 `config.json` 이 사라져 옛 허브 동기화를 다시 연결할 수 있다(옛 연결 정보는 되살리지 않는다 — 등록 코드를 새로 받아 [연결]).

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::{json, Value};

use super::crypto::DESIGNER_CHECK_TEXT;
use super::engine::{confirm_deletes_with, connect_mode, disconnect, status_with, sync_once_with, update_config, Report, Status, VaultMode};
use super::hubarea::HubArea;
use super::padarea::{within, OpenCheck, PadFilesArea};
use super::settingsarea::{view as settings_view, SettingsArea, WroteHook};
use std::time::Duration;
use super::Area;
use super::{Config, Env, ErrKind, Spec, SyncError};

/// 패드 폴더에 닿는 호출(`canonicalize`·`is_dir`)을 기다리는 상한 — 끊긴 네트워크 폴더가 맞춤·설정 탭을 붙잡지 않게
const PAD_FS_LIMIT: Duration = Duration::from_secs(5);

/// `config.json` 안 영역 스위치 칸 이름
pub const AREAS_KEY: &str = "areas";

/// 영역 스위치 — 기본은 둘 다 켬
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Areas {
    pub hub_todo: bool,
    pub hub_settings: bool,
    /// 노트 영역(`note/`) — 이 엔진이 아니라 노트 탭이 맞춘다. 켜 있을 때만 [`link`] 가 접속 정보를 준다. 설정에 칸이 없으면(4b 연결) 꺼짐
    pub note: bool,
    /// 패드 계산서 폴더(`pad/docs/`, R0739 4d) — 설정에 칸이 없으면(4b·4c 연결) 켬: 처음 켜는 맞춤은 서버의 묘비를 따르므로(`Spec::plan` 의 `fresh`) 다른 기기가 지운 계산서를 되살리지 않는다
    pub pad_docs: bool,
    /// 패드 표 라이브러리·서식·내 선정기(`pad/lib/`, 4d)
    pub pad_lib: bool,
    /// 볼트 원본 설정(`settings/`, R0746 나5 — `<볼트>/.ergo/settings/` 의 노트·패드 설정 칸·테마·대표색). 설정에 칸이 없으면(4b~4e 연결) **켬**: 칸 단위 3자 합치기라 첫 맞춤도 이 PC 의 칸을 잃지 않고,
    /// 새 연결과 기본이 같아야 기기마다 스위치가 갈려 설정이 조용히 둘로 갈라지지 않는다(4d `pad_*` 와 같은 까닭). 옛 동기화를 가져가는 노트와 달리 켜도 옮길 것이 없다
    pub settings: bool,
}

impl Default for Areas {
    fn default() -> Self {
        Areas { hub_todo: true, hub_settings: true, note: true, pad_docs: true, pad_lib: true, settings: true }
    }
}

impl Areas {
    pub fn of(cfg: &Config) -> Areas {
        let d = Areas::default();
        // `note` 칸이 없는 설정은 4b 로 이미 연결한 PC 것이다 — 4c 로 올라와도 노트 스위치는 꺼짐으로 읽는다(사용자가 설정 탭에서 켤 때까지 옛 노트 동기화를 옮기지 않는다).
        // 새 연결은 `Areas::default()` 를 적어(`note: true`) 켠 채로 시작한다.
        // `pad_docs`·`pad_lib` 칸이 없는 설정(4b·4c 연결)은 **켬**으로 읽는다(4d 결함 찾기 N1) — 새 연결과 같은 기본이라 기기마다 패드 스위치가 갈려 계산서가 조용히 둘로 갈라지지 않는다.
        // 노트와 달리 패드를 켜도 옛 동기화를 가져가지 않는다(4c 까지 패드 영역은 없었다) — 첫 맞춤은 서버를 처음부터 견주되 묘비를 따른다.
        let Some(a) = cfg.extra.get(AREAS_KEY).and_then(Value::as_object) else { return Areas { note: false, ..d } };
        let on = |k: &str, d: bool| a.get(k).and_then(Value::as_bool).unwrap_or(d);
        Areas { hub_todo: on("hub_todo", d.hub_todo), hub_settings: on("hub_settings", d.hub_settings), note: on("note", false), pad_docs: on("pad_docs", d.pad_docs), pad_lib: on("pad_lib", d.pad_lib), settings: on("settings", d.settings) }
    }

    fn put(self, cfg: &mut Config) {
        cfg.extra.insert(
            AREAS_KEY.to_string(),
            json!({"hub_todo": self.hub_todo, "hub_settings": self.hub_settings, "note": self.note, "pad_docs": self.pad_docs, "pad_lib": self.pad_lib, "settings": self.settings}),
        );
    }
}

/// 이 PC 의 자리들
#[derive(Clone, Debug)]
pub struct Paths {
    /// 디자이너 동기화 상태 폴더(`designer_sync_dir`)
    pub sync_dir: PathBuf,
    /// 허브 할 일 자료 폴더(`data/todo`)
    pub todo_dir: PathBuf,
    /// 허브 `settings.json`
    pub settings_file: PathBuf,
    /// 옛 허브 동기화의 환경(`app_env()`) — 연결에 성공하면 끈다
    pub old_sync: Env,
    /// 패드 계산서 폴더(껍데기의 `PadFolder::get()`) — 정해지지 않았으면 None(그 영역은 쉰다, R0739 4d)
    pub pad_docs: Option<PathBuf>,
    /// 패드 앱 자료 폴더(표 라이브러리 `library/`·서식 `templates/`·내 선정기 `mysel/` 의 부모, `ergo_pad_plugin::library_base`)
    pub pad_base: Option<PathBuf>,
    /// 파일이 패드에 열려 있나(`ergo_pad_plugin::is_open`) — 없으면 아무것도 안 열려 있는 것으로 본다(허브 단독판·시험)
    pub pad_open: Option<OpenCheck>,
    /// 패드 폴더·앱 자료의 자리를 모르는 까닭(정해 둔 볼트에 닿지 못해 옛 자리로 열림) — 있으면 두 패드 영역은 쉰다(옛 자리를 새 신원으로 서버와 견주지 않는다, 4d 결함 찾기 R7)
    pub pad_hold: Option<String>,
    /// 볼트 설정 영역(`settings/`)이 보는 자리(R0746 나5) — 볼트를 안 쓰면 기본값(영역은 쉰다)
    pub settings: SettingsPlace,
}

/// 볼트 설정 영역의 자리·알림 길
#[derive(Clone, Debug, Default)]
pub struct SettingsPlace {
    /// `<볼트>/.ergo/settings` — 볼트를 안 쓰면 None
    pub dir: Option<PathBuf>,
    /// 색 파일(`app-colors.txt`)도 맞추나 — 이 실행이 색 파일을 볼트에 걸었을 때(데스크톱)만. 폰은 색 파일이 볼트에 없다
    pub colors: bool,
    /// 정해 둔 볼트에 닿지 못해 옛 자리로 열렸다 — 있으면 영역은 쉰다(옛 자리를 볼트 값으로 서버와 견주지 않는다)
    pub hold: Option<String>,
    /// 맞춤이 설정 파일을 바꿨을 때 부른다(`note`·`pad`·`colors`) — 껍데기가 '다시 시작하면 적용' 표시에 쓴다
    pub wrote: Option<WroteHook>,
}

impl Paths {
    /// 지금 이 PC 의 진짜 자리(허브 경로 규칙 그대로 — 한 볼트가 있으면 `<볼트>/.ergo/hub/`)
    pub fn current() -> Result<Paths, SyncError> {
        let settings_file = crate::settings::settings_path().map_err(|e| SyncError::new(ErrKind::Local, format!("허브 설정 파일 자리를 알 수 없어요: {e}")))?;
        Ok(Paths { sync_dir: super::designer_sync_dir(), todo_dir: crate::tools::todo::store::default_data_dir(), settings_file, old_sync: super::app_env(), pad_docs: None, pad_base: None, pad_open: None, pad_hold: None, settings: SettingsPlace::default() })
    }

    pub fn env(&self) -> Env {
        Env::new(&self.todo_dir, self.sync_dir.clone())
    }
}

/// 켠 갈래만 맞추는 영역 묶음. `wrote` 는 설정 파일을 실제로 바꿨을 때 켜진다(호출한 쪽이 허브 화면에 알리는 데 쓴다)
pub fn spec(p: &Paths, a: Areas, wrote: Option<Arc<AtomicBool>>) -> Spec {
    let mut area = HubArea::new(p.todo_dir.clone(), p.settings_file.clone(), a.hub_todo, a.hub_settings);
    if let Some(f) = wrote {
        area = area.with_settings_flag(f);
    }
    // 패드 영역 둘은 꺼 있어도 늘 올린다 — 꺼진 영역은 갈래·경로가 없어 쉬고(`PadFilesArea`), 영역 목록이 바뀌는 때는 이 한 번뿐이다(4c → 4d 업그레이드에서 커서가 0 으로 한 번 돌아간다)
    let docs = PadFilesArea::docs(p.pad_docs.clone(), a.pad_docs, p.pad_open.clone()).with_hold(p.pad_hold.clone());
    let lib = PadFilesArea::lib(p.pad_base.clone(), a.pad_lib).with_hold(p.pad_hold.clone());
    // 볼트 설정 영역도 꺼 있어도 늘 올린다 — 꺼진 영역은 갈래·경로가 없어 쉰다(영역 목록이 바뀌는 때는 이 한 번뿐, 업그레이드에서 커서가 0 으로 한 번 돌아간다)
    let sett = settings_area(p, a);
    let areas: Vec<Box<dyn Area>> = vec![Box::new(area), Box::new(docs), Box::new(lib), Box::new(sett)];
    Spec::new(areas, DESIGNER_CHECK_TEXT).expect("hub/·pad/docs/·pad/lib/·settings/ 영역은 늘 유효하다")
}

fn settings_area(p: &Paths, a: Areas) -> SettingsArea {
    SettingsArea::new(p.settings.dir.clone(), a.settings, p.settings.colors).with_hold(p.settings.hold.clone()).with_hook(p.settings.wrote.clone())
}

/// 지금 영역 스위치(연결 전이면 기본값)
pub fn areas(p: &Paths) -> Areas {
    p.env().load_config().ok().flatten().map(|c| Areas::of(&c)).unwrap_or_default()
}

/// 영역 스위치를 바꾼다 — 실행 잠금 안에서 `config.json` 만 고친다. 새로 켠 갈래는 다음 맞춤에서 서버를 처음부터 견준다(커서 0, `Area::scopes`)
/// 볼트 설정(`settings/`) 스위치를 **끔 → 켬** 으로 바꾸면 설정 파일이 없는 갈래의 복사 기록과 동기화 기준(`state.json` 의 그 파일 기록)을 지운다(`settingsarea::release_missing`) —
/// 16절이 '기록이 있는데 파일이 없으면 새로 만들지 않는다' 로 붙든 것을 사용자가 풀어 주는 길. 풀린 파일은 다음 맞춤에서 서버 값으로 다시 만들어지고(스위치를 켜면 서버를 처음부터 견준다),
/// 그 전에 앱이 칸 하나로 새 파일을 만들어도 옛 기준 때문에 다른 칸이 지워진 것으로 읽히지 않는다
pub fn set_areas(p: &Paths, a: Areas) -> Result<(), SyncError> {
    let mut turned_on = false;
    update_config(&p.env(), |c| {
        turned_on = !Areas::of(c).settings && a.settings;
        a.put(c)
    })?;
    if let Some(dir) = p.settings.dir.as_deref().filter(|_| turned_on) {
        let gone = super::settingsarea::release_missing(dir);
        if !gone.is_empty() {
            super::engine::forget_records(&p.env(), &gone)?;
        }
    }
    Ok(())
}

/// 노트 탭이 받는 접속 정보(껍데기 명령 `sync_link` 의 값 — 폰 4e 도 같은 모양을 쓴다). 노트는 이 값으로 자기 `SyncClient`(`area: "note"`)를 돌린다.
/// - 연결되어 있고 그 영역이 켜 있으면 `{linked: true, area, server, device_id, device_key, device_name, keys(64바이트 base64), auto, check, pad_skip}`
/// - 아니면 `{linked: false, reason}` — `not_connected`(연결 안 함)·`area_off`(그 영역 스위치 끔)·`unknown_area`
/// `pad_skip`(4d): 노트 영역이 올리지 않을 패드 폴더의 볼트 기준 경로(`""` = 볼트 뿌리, `null` = 없음). 패드 계산서 스위치가 켜 있고 패드 폴더가 `vault` 안일 때만 값이 있다 —
/// 그 밑의 계산서 파일·자산·저널은 패드 영역(`pad/docs/`)이 맡으므로 노트가 같은 파일을 또 올리지 않게 한다(웹 `designer_sync.js`).
/// 열쇠 파일이 깨졌으면 오류(연결을 되돌리지 않는다 — 호출한 쪽은 아무것도 바꾸지 말 것). 영역 이름은 지금 `note` 뿐이다.
pub fn link(p: &Paths, area: &str, vault: Option<&Path>) -> Result<Value, SyncError> {
    if area != "note" {
        return Ok(json!({"linked": false, "reason": "unknown_area"}));
    }
    let env = p.env();
    let Some(cfg) = env.load_config()? else { return Ok(json!({"linked": false, "reason": "not_connected"})) };
    let a = Areas::of(&cfg);
    if !a.note {
        return Ok(json!({"linked": false, "reason": "area_off"}));
    }
    let Some(sec) = env.load_secret()? else { return Ok(json!({"linked": false, "reason": "not_connected"})) };
    let pad_skip = if a.pad_docs { pad_skip(p.pad_docs.as_deref(), vault) } else { None };
    Ok(json!({
        "linked": true, "area": area, "server": cfg.url, "device_id": sec.device_id, "device_key": sec.device_key, "device_name": cfg.name,
        "keys": super::crypto::b64_encode(&sec.keys.to_bytes()[..]), "auto": cfg.auto, "check": DESIGNER_CHECK_TEXT, "pad_skip": pad_skip,
    }))
}

/// 패드 폴더가 볼트 안이면 볼트 기준 상대 경로(`/` 구분, 볼트 뿌리면 빈 글자), 아니면 None. 실제 경로(바로 가기 풀기)로도 한 번 더 견준다 —
/// 그 풀기는 끊긴 네트워크 폴더에서 멈출 수 있어 시간 상한이 있다(넘으면 글자 비교 결과만 쓴다, 4d 결함 찾기 B8)
pub fn pad_skip(pad: Option<&Path>, vault: Option<&Path>) -> Option<String> {
    let (pad, vault) = (pad?, vault?);
    let inside = |a: &Path, b: &Path| -> Option<String> {
        let rel = a.strip_prefix(b).ok()?;
        let segs: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        Some(segs.join("/"))
    };
    inside(pad, vault).or_else(|| {
        let (p, v) = (pad.to_path_buf(), vault.to_path_buf());
        let (rp, rv) = within(PAD_FS_LIMIT, move || Some((std::fs::canonicalize(p).ok()?, std::fs::canonicalize(v).ok()?))).flatten()?;
        inside(&rp, &rv)
    })
}

/// 옛 허브 동기화를 어떻게 했나
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OldSync {
    /// 옛 연결이 없었다
    None,
    /// 끊었다(옛 서버 자료는 그대로)
    Off,
    /// 끊지 못했다 — 까닭
    Failed(String),
}

/// 옛 허브 동기화 연결이 이 PC 에 남아 있나
pub fn old_sync_present(p: &Paths) -> bool {
    matches!(p.old_sync.load_config(), Ok(Some(_))) || matches!(p.old_sync.load_secret(), Ok(Some(_)))
}

/// 연결 — 서버에 이 기기를 등록하고 볼트를 열거나(`Join`) 만들고(`Create`), 영역 스위치를 기본값(둘 다 켬)으로 적고, 옛 허브 동기화를 끈다. 이미 연결돼 있으면 거절한다
pub fn connect(p: &Paths, mode: VaultMode, url: &str, code: &str, password: &str, name: &str) -> Result<OldSync, SyncError> {
    let env = p.env();
    if matches!(env.load_config(), Ok(Some(_))) {
        return Err(SyncError::new(ErrKind::Config, "이미 연결되어 있어요 — 다른 서버에 붙으려면 먼저 [연결 끊기] 를 눌러 주세요."));
    }
    connect_mode(&env, &spec(p, Areas::default(), None), mode, url, code, password, name)?;
    // `connect_mode` 가 설정을 새로 썼으므로 스위치 칸을 그 위에 적는다(엔진은 `extra` 를 모른다).
    // 칸이 없으면 `Areas::of` 가 같은 기본값(둘 다 켬)을 주므로 이 쓰기가 잠깐 Busy·쓰기 실패여도 연결은 성공이다 — 실패로 보고 옛 동기화 끄기를 건너뛰면
    // 연결은 됐는데 옛 동기화가 살아 있는 반쪽이 된다(4b 검토 1회차). 그래서 오류는 삼키고 끄기는 늘 한다.
    let _ = update_config(&env, |c| Areas::default().put(c));
    Ok(turn_off_old(p))
}

/// 옛 허브 동기화를 끈다(연결 때, 그리고 끄지 못했을 때 설정 탭의 [옛 허브 동기화 끊기] 가 다시) — 옛 연결이 없으면 `None`, 서버 등록 해제까지 하고 설정·열쇠를 지우면 `Off`
pub fn turn_off_old(p: &Paths) -> OldSync {
    if !old_sync_present(p) {
        return OldSync::None;
    }
    match disconnect(&p.old_sync) {
        Ok(()) => OldSync::Off,
        Err(e) => OldSync::Failed(e.msg),
    }
}

/// 연결 끊기 — 서버의 이 기기 등록을 풀고(닿지 않으면 건너뜀) 이 기기의 열쇠·상태·설정을 지운다. 자료는 그대로다
pub fn disconnect_all(p: &Paths) -> Result<(), SyncError> {
    disconnect(&p.env())
}

/// 한 번 맞춘다
pub fn sync(p: &Paths, wrote: Option<Arc<AtomicBool>>) -> Result<Report, SyncError> {
    let env = p.env();
    let a = areas(p);
    sync_once_with(&env, &spec(p, a, wrote))
}

/// "지운 것이 맞아요" — 그 한 번만 한꺼번에 사라짐 멈춤을 건너뛴다
pub fn confirm_deletes(p: &Paths, wrote: Option<Arc<AtomicBool>>) -> Result<Report, SyncError> {
    let env = p.env();
    let a = areas(p);
    confirm_deletes_with(&env, &spec(p, a, wrote))
}

/// 설정 탭이 그리는 상태 — 엔진 상태에 영역 스위치·다음 단계·옛 동기화 표시를 더한다
pub fn state(p: &Paths) -> Result<Value, SyncError> {
    let env = p.env();
    let a = areas(p);
    let st: Status = status_with(&env, &spec(p, a, None))?;
    let mut v = serde_json::to_value(st).unwrap_or(Value::Null);
    v["areas"] = json!({"hub_todo": a.hub_todo, "hub_settings": a.hub_settings, "note": a.note, "pad_docs": a.pad_docs, "pad_lib": a.pad_lib, "settings": a.settings});
    // 패드 영역이 보는 자리(설정 탭이 폴더를 보여 주고, 폴더를 못 정했거나 닿지 못할 때·쉴 때 알린다). 닿는지 보는 일은 시간 상한이 있다
    let (docs, base) = (p.pad_docs.clone(), p.pad_base.clone());
    let (docs_ok, lib_ok) = within(PAD_FS_LIMIT, {
        let (d, b) = (docs.clone(), base.clone());
        move || (d.as_ref().is_some_and(|d| d.is_dir()), b.as_ref().is_some_and(|d| d.is_dir() || d.parent().is_some_and(Path::is_dir)))
    })
    .unwrap_or((false, false));
    v["pad"] = json!({
        "docs": docs.as_ref().map(|d| d.display().to_string()), "docs_ok": docs_ok,
        "lib": base.as_ref().map(|d| d.display().to_string()), "lib_ok": lib_ok,
        "hold": p.pad_hold,
    });
    // 볼트 설정 영역이 보는 자리(설정 탭이 폴더를 못 정했거나 닿지 못할 때·쉴 때 알린다)
    v["settings"] = settings_view(&settings_area(p, a));
    v["old_sync"] = json!(old_sync_present(p));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(v: Value) -> Config {
        serde_json::from_value(v).unwrap()
    }

    /// 4b 로 이미 연결한 PC 의 설정에는 `note` 칸이 없다 — 4c 로 올라와도 노트 스위치는 꺼짐으로 읽는다(묻지 않고 옛 노트 동기화를 옮기지 않게). 새 연결은 칸을 적어 켠다
    #[test]
    fn a_4b_config_without_the_note_key_reads_note_off() {
        let old = Areas::of(&cfg(json!({"url": "u", "areas": {"hub_todo": true, "hub_settings": false}})));
        assert_eq!(old, Areas { hub_todo: true, hub_settings: false, note: false, pad_docs: true, pad_lib: true, settings: true });
        assert!(!Areas::of(&cfg(json!({"url": "u"}))).note, "areas 칸 자체가 없어도 노트는 꺼짐");
        assert!(Areas::of(&cfg(json!({"url": "u", "areas": {"note": true}}))).note);
        assert!(!Areas::of(&cfg(json!({"url": "u", "areas": {"note": false}}))).note);
        assert!(Areas::default().note, "새 연결(기본값)은 켬");
    }

    /// 4c 로 연결한 PC 의 설정에는 패드 칸이 없다 — 4d 로 올라오면 켬으로 읽는다(새 연결과 같은 기본, N1 — 기기마다 스위치가 갈려 계산서가 조용히 둘로 갈라지지 않게). 적힌 값은 그대로 따른다
    #[test]
    fn a_4c_config_without_the_pad_keys_reads_pad_on_like_a_new_connection() {
        let old = Areas::of(&cfg(json!({"url": "u", "areas": {"hub_todo": true, "hub_settings": true, "note": true}})));
        assert_eq!((old.note, old.pad_docs, old.pad_lib), (true, true, true));
        let none = Areas::of(&cfg(json!({"url": "u"})));
        assert_eq!((none.note, none.pad_docs, none.pad_lib), (false, true, true), "areas 칸 자체가 없어도 패드는 켬(노트만 꺼짐)");
        let on = Areas::of(&cfg(json!({"url": "u", "areas": {"pad_docs": true, "pad_lib": false}})));
        assert_eq!((on.pad_docs, on.pad_lib), (true, false), "적힌 값은 그대로");
        assert!(Areas::default().pad_docs && Areas::default().pad_lib);
    }

    /// 패드 폴더가 볼트 안일 때만 노트가 건너뛸 자리를 준다 — 볼트 뿌리 자체(빈 글자)·하위 폴더·밖(None)
    #[test]
    fn pad_skip_is_the_pad_folder_relative_to_the_vault_only_when_inside() {
        let v = Path::new("/v/볼트");
        assert_eq!(pad_skip(Some(Path::new("/v/볼트/패드")), Some(v)), Some("패드".to_string()));
        assert_eq!(pad_skip(Some(Path::new("/v/볼트/a/b")), Some(v)), Some("a/b".to_string()));
        assert_eq!(pad_skip(Some(v), Some(v)), Some(String::new()));
        assert_eq!(pad_skip(Some(Path::new("/v/다른/패드")), Some(v)), None);
        assert_eq!(pad_skip(Some(Path::new("/v/볼트2/패드")), Some(v)), None, "글자만 앞이 같은 이웃 폴더는 안");
        assert_eq!(pad_skip(None, Some(v)), None);
        assert_eq!(pad_skip(Some(Path::new("/v/볼트/패드")), None), None);
    }
}
