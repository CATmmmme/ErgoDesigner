//! 디자이너 동기화(R0739 4b, `docs/연동.md` 5절) — 껍데기가 허브의 `todosync` 엔진을 한 벌로 돌린다. 규칙(영역·합치기·충돌·옛 동기화 끄기)은 허브 core 의 `todosync::designer` 에 있고(서버 시험이 거기 있다),
//! 여기는 설정 탭의 명령 일곱(`sync_*`)·노트 탭의 `sync_link`(4c)·자동 동기화 스레드·화면 알림만 잇는 얇은 층이다. 허브 플러그인은 `Options::tab()` 이라 자체 동기화를 돌리지 않는다.
//!
//! - 상태 폴더: `<껍데기 상태 폴더>/sync/`(`update::state_dir()`) — 허브 단독판이 같은 자리를 읽어(`todosync::designer_sync_dir`) 설정 파일이 있으면 자기 동기화를 쉰다. 시험이 두 규칙이 같음을 대조한다.
//! - 자료 자리: 허브 경로 규칙 그대로(`paths::user_root` — 한 볼트가 있으면 `<볼트>/.ergo/hub/`). 비밀번호는 연결하는 순간 열쇠를 만들 때만 쓰고 저장하지 않는다.
//! - 자동: 시작 5초 뒤부터 60초마다(켜져 있을 때만), 실패하면 간격을 두 배씩 15분까지(`pace`). 설정 섹션을 바꿨으면 허브 탭에 알린다(`ergo_hub_plugin::settings_changed`).
//! - 시험 실행(`--bench` 등)이 진짜 사용자 상태 폴더를 건드리지 않게 `pad_folder::file_ok()` 가 아니면 명령은 거절하고 스레드는 돌지 않는다.
//! - 패드(4d): `paths()` 가 패드 폴더(`PadFolder::get`)·앱 자료 폴더(`ergo_pad_plugin::library_base`)·열림 확인(`ergo_pad_plugin::is_open`)을 `Paths` 에 넣는다 — 영역 규칙은 허브 core 의 `todosync::padarea`.
//! - 폰(R0739 4e, `docs/연동.md` 25절): 같은 파일을 `cfg(mobile)` 로 한 번 더 쓴다 — 탭·막대·창 대신 한 웹뷰 안 iframe 이라 알림은 이벤트 `phone-sync-changed`, 상태 폴더는 앱 전용 폴더(`ERGODESIGNER_STATE_DIR`, `phone.rs`),
//!   자동 동기화는 **앞에 있을 때만**(웹이 `phone_sync_wake` 로 앞·뒤를 알린다 — 배터리, 백그라운드 서비스 없음) 5분 간격. 폰은 탭 구분이 없어 노트 탭만 받는 확인(`webview.label()`)이 없다 — iframe 길 열기는 `phone-ipc-shim.js` 의 몫(조사 B1 한계).
//! - 웹 쪽 명령은 설정 탭만 받는다(`capabilities/tab-settings.json`). 단 `sync_link` 는 **노트 탭만**(`capabilities/tab-note.json`) — 노트 영역(`note/`)은 노트 웹의 `SyncClient` 가 맞추므로 접속 정보(주소·기기 키·열쇠)를 그 탭에 준다.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use drawbom_core::todosync::designer::{self as D, Areas, OldSync, Paths};
use drawbom_core::todosync::settingsarea::WroteHook;
use drawbom_core::todosync::padarea::OpenCheck;
use drawbom_core::todosync::pace::{Bell, Pacer, Wake};
use drawbom_core::todosync::{ErrKind, SyncError, VaultMode};
use serde_json::{json, Value};
use tauri::AppHandle;
#[cfg(not(mobile))]
use tauri::Manager;

#[cfg(not(mobile))]
use crate::{pad_folder, tabs, update};
#[cfg(mobile)]
use tauri::Emitter;

/// 마지막 동기화 결과가 오류(`last.ok` false)·멈춤(`halt`)이거나 충돌이 남았나 — 상태 값(`sync_state`)에서 읽는다.
fn last_is_bad(state: &Value) -> bool {
    let last = &state["last"];
    // 멈춤 글이 빈 문자열이면 멈춤이 아니다(막대 `statusView` 가 같은 값을 거짓으로 읽는다)
    let halted = match &last["halt"] {
        Value::Null | Value::Bool(false) => false,
        Value::String(s) => !s.is_empty(),
        _ => true,
    };
    last["ok"] == json!(false) || halted || last["report"]["conflicts"].as_array().is_some_and(|c| !c.is_empty())
}

/// 화면(막대 점·설정 탭)이 마지막으로 본 상태가 오류·충돌이었나 — 자동 스레드와 손으로 누른 길(`notify`)이 같이 쓴다. 실패 뒤 변화 없이 성공해도 빨강·노랑 점이 남지 않게(R0746 결함 찾기 1·2회차).
static SHOWN_BAD: AtomicBool = AtomicBool::new(false);

/// 자동 동기화가 끝났을 때 화면에 알릴 일이 있나 — 맞춘 것이 있거나, 오류·충돌 표시가 바뀌었을 때(실패 뒤 변화 없는 성공이 점을 지워야 한다).
fn notify_needed(shown_bad: bool, changed: bool, bad: bool) -> bool {
    changed || bad != shown_bad
}

/// 자동 동기화 스레드를 깨우는 종(앱에 하나)
static BELL: Bell = Bell::new();

/// 디자이너 동기화 상태 폴더 — 허브 core 의 `designer_sync_dir` 와 같은 값이어야 한다(시험이 대조)
#[cfg(not(mobile))]
pub fn sync_dir() -> std::path::PathBuf {
    update::state_dir().join("sync")
}
/// 폰: 상태 폴더는 앱이 시작 때 `ERGODESIGNER_STATE_DIR` 로 정한다(`phone.rs`) — 허브 core 가 같은 값을 읽는다
#[cfg(mobile)]
pub fn sync_dir() -> std::path::PathBuf {
    drawbom_core::todosync::designer_sync_dir()
}

/// 폰: 동기화 상태 폴더를 알리는 환경 변수 — `phone.rs` 가 앱 데이터 폴더를 얻었을 때만 건다(허브 core 의 `designer_sync_dir()` 가 읽는다)
pub const PHONE_STATE_ENV: &str = "ERGODESIGNER_STATE_DIR";

/// 폰의 상태 폴더가 정해졌나 — 안 정해졌으면 허브 core 가 `temp_dir()` 로 물러나 서버 주소·기기 열쇠·암호문 열쇠가 모두가 읽을 수 있는 임시 폴더로 가므로, 그 길로는 동기화하지 않고 이유와 함께 거절한다(R0739 4e 결함 찾기 1회차 보안 낮음)
#[cfg_attr(not(mobile), allow(dead_code))]
fn state_dir_ready(var: Option<std::ffi::OsString>) -> Result<(), String> {
    match var {
        Some(v) if !v.is_empty() => Ok(()),
        _ => Err("이 폰의 앱 데이터 폴더를 열지 못해 동기화를 쓸 수 없어요 — 연결 정보를 안전한 자리에 둘 수 없어서 멈췄어요. 앱을 다시 켜 보고, 그래도 같으면 앱 데이터를 지우고 다시 설치해 주세요.".into()),
    }
}

/// 시험 실행(`--bench` 등)이 진짜 사용자 상태 폴더를 건드리지 않게 — 폰은 시험 실행이 없다
fn real_run() -> bool {
    #[cfg(not(mobile))]
    {
        pad_folder::file_ok()
    }
    #[cfg(mobile)]
    {
        true
    }
}

/// 볼트 설정 영역(`settings/`, R0746 나5)이 보는 자리를 `Paths` 에 넣는다 — 데스크톱은 쓰는 볼트의 `.ergo/settings/`, 폰은 앱 전용 볼트의 같은 자리(폰은 색 파일이 볼트에 없어 맞추지 않는다).
/// 정해 둔 볼트에 닿지 못한 채 시작했으면(옛 자리로 열림) 쉰다(`hold`). 엔진이 파일을 실제로 바꾸면 `vault_settings::note_arrived` 로 알려, 막대가 '다시 시작하면 적용'을 보인다
fn fill_settings(app: &AppHandle, p: &mut Paths) {
    #[cfg(not(mobile))]
    if let Some(v) = app.try_state::<crate::vault::Vault>() {
        if let Some(dir) = v.active_dir() {
            p.settings.dir = Some(crate::vault_settings::dir_of(&dir));
            p.settings.colors = v.colors_in_vault();
        }
        // 정해 둔 볼트에 닿지 못해 시작했으면(`active_dir` 도 None 이다) 자리는 모르지만 **쉰다** — 자리를 None 으로만 두면 이 영역의 기록이 버려지고 돌아온 뒤 바탕 없이 합쳐져
        // 다른 기기가 지운 칸이 되살아난다(R0746 결함 찾기 1회차 rva_8)
        if v.is_missing() {
            p.settings.hold = Some("정해 둔 볼트 폴더에 닿지 못해(드라이브가 끊겼는지 확인하세요) 이번 실행은 볼트 설정을 맞추지 않아요. 볼트에 닿게 한 뒤 디자이너를 다시 켜면 이어서 맞춰요.".to_string());
        }
    }
    #[cfg(mobile)]
    {
        p.settings.dir = crate::phone::vault_dir(app).ok().map(|v| crate::vault_settings::dir_of(&v));
        p.settings.colors = false;
    }
    p.settings.wrote = Some(WroteHook::new(crate::vault_settings::note_arrived));
}

/// 패드 폴더·앱 자료 폴더를 `Paths` 에 넣는다(4d) — 데스크톱은 껍데기의 패드 폴더 설정·볼트 상태를, 폰은 한 볼트의 `패드/` 와 패드 플러그인의 앱 자료 폴더를 쓴다
fn fill_pad(app: &AppHandle, p: &mut Paths) {
    #[cfg(not(mobile))]
    {
        p.pad_docs = app.try_state::<crate::links::PadFolder>().and_then(|f| f.get());
        p.pad_base = ergo_pad_plugin::library_base(app);
        // 정해 둔 볼트에 닿지 못한 채 시작했다 — 패드 폴더·앱 자료가 옛 자리로 돌아가 있다. 그 자리로는 맞추지 않고 쉰다(신원이 바뀌어 옛 폴더가 모든 기기에 퍼지지 않게, R0739 4d R7)
        if app.try_state::<crate::vault::Vault>().is_some_and(|v| v.is_missing()) {
            p.pad_docs = None;
            p.pad_base = None;
            p.pad_hold = Some("정해 둔 볼트 폴더에 닿지 못해(드라이브가 끊겼는지 확인하세요) 이번 실행은 패드 폴더·앱 자료를 옛 자리로 열었어요. 볼트에 닿게 한 뒤 디자이너를 다시 켜면 이어서 맞춰요.".to_string());
        }
    }
    #[cfg(mobile)]
    {
        // 계산서 폴더가 아직 없으면(첫 저장 전) 영역이 '닿지 못함'으로 쉰다(`docs_ok`) — 폰은 폴더를 고르는 길이 없으니 여기서 만들어 둔다(에뮬레이터 종단 시험이 잡음: 만들기 전에는 받은 계산서가 하나도 안 내려왔다)
        p.pad_docs = crate::phone::pad_dir(app).ok().inspect(|d| {
            let _ = std::fs::create_dir_all(d);
        });
        p.pad_base = ergo_pad_plugin::library_base(app);
    }
}

fn paths(app: &AppHandle) -> Result<Paths, String> {
    if !real_run() {
        return Err("시험 실행에서는 동기화를 쓰지 않아요.".into());
    }
    if ergo_hub_plugin::startup_error().is_some() {
        // 아래 `Paths::current` 가 허브 자리를 만든다 — 첫 복사가 실패한 실행에서 쓰면 다음 실행이 복사를 건너뛴다
        return Err("허브 자료를 준비하지 못해 이번 실행은 동기화를 쉬어요. 까닭은 허브 탭에 있어요.".into());
    }
    #[cfg(mobile)]
    state_dir_ready(std::env::var_os(PHONE_STATE_ENV))?;
    let mut p = Paths::current().map_err(|e| e.msg)?;
    p.sync_dir = sync_dir();
    // 패드 영역(4d): 계산서 폴더는 패드가 쓰는 폴더 그대로, 앱 자료 폴더는 패드 플러그인이 정한 자리, 열려 있는지는 패드 문서 상태에 묻는다
    fill_pad(app, &mut p);
    fill_settings(app, &mut p);
    let h = app.clone();
    p.pad_open = Some(OpenCheck::new(move |path| ergo_pad_plugin::is_open(&h, path)));
    Ok(p)
}

#[cfg(not(mobile))]
/// 패드 폴더를 정하거나 지웠을 때 — 계산서 영역이 보는 폴더·노트가 건너뛸 자리(`pad_skip`)가 바뀌므로 노트 탭에 알리고 자동 동기화를 곧 돌린다
pub fn pad_folder_changed(app: &AppHandle) {
    BELL.ring(Wake::Reset);
    notify_note(app);
}

fn err(e: SyncError) -> String {
    e.msg
}

/// 손으로 누른 동작은 도는 맞춤(자동 맞춤이 앞으로 오자마자 도는 일이 잦다)이 끝나길 기다린 뒤 이어서 한다 — 처음 한 번 `Busy` 로 돌아오던 것을 `limit` 안에서 `step` 마다 다시 해 본다.
/// 사용자는 같은 단추를 다시 누르지 않아도 된다(확인 단추도 마찬가지). 시간이 다 되면 그때의 `Busy` 를 그대로 돌려준다. 자동 맞춤은 이 길을 쓰지 않는다(바쁘면 건너뛴다).
fn retry_busy<T>(limit: Duration, step: Duration, mut f: impl FnMut() -> Result<T, SyncError>) -> Result<T, SyncError> {
    let until = Instant::now() + limit;
    loop {
        match f() {
            Err(e) if e.kind == ErrKind::Busy && Instant::now() < until => std::thread::sleep(step),
            r => return r,
        }
    }
}

/// 손으로 누른 동작이 도는 맞춤을 기다리는 최대 시간 — 첫 맞춤이 큰 자료로 길어도 끝까지 기다릴 만큼(그 뒤에도 안 끝나면 '이미 동기화 중' 안내)
const MANUAL_WAIT: Duration = Duration::from_secs(180);
const MANUAL_STEP: Duration = Duration::from_millis(250);

/// 설정 탭에 동기화 상태가 바뀌었음을 알린다(탭이 없으면 만들어질 때 스스로 읽는다)
fn notify(app: &AppHandle) {
    SHOWN_BAD.store(paths(app).ok().and_then(|p| D::state(&p).ok()).is_some_and(|st| last_is_bad(&st)), Ordering::SeqCst);
    #[cfg(not(mobile))]
    {
        if let Some(wv) = app.get_webview(&tabs::tab_label("settings")) {
            let _ = wv.eval("window.__ergoSyncChanged && window.__ergoSyncChanged()");
        }
        crate::status::changed(app); // 막대의 상태 점(R0746 가10)
    }
    notify_note(app);
}

/// 노트 탭에 연결·노트 스위치가 바뀌었음을 알린다(탭이 없으면 만들어질 때 스스로 `sync_link` 를 부른다) — 노트가 `__ergoSyncLinkChanged` 로 접속 정보를 다시 받는다
fn notify_note(app: &AppHandle) {
    #[cfg(not(mobile))]
    if let Some(wv) = app.get_webview(&tabs::tab_label("note")) {
        let _ = wv.eval("window.__ergoSyncLinkChanged && window.__ergoSyncLinkChanged()");
    }
    // 폰: 한 웹뷰라 이벤트 하나 — `phone.js` 가 설정 iframe(`__ergoSyncChanged`)과 노트 iframe(`__ergoSyncLinkChanged`)에 나눠 건넨다
    #[cfg(mobile)]
    let _ = app.emit("phone-sync-changed", ());
}

/// 설정 섹션을 바꿨으면 허브 탭에 알린다
fn after(app: &AppHandle, wrote: &AtomicBool) {
    if wrote.swap(false, Ordering::SeqCst) {
        ergo_hub_plugin::settings_changed(app);
    }
}

fn run_sync(app: &AppHandle, p: &Paths, confirm: bool) -> Result<drawbom_core::todosync::Report, SyncError> {
    let wrote = Arc::new(AtomicBool::new(false));
    let r = if confirm { D::confirm_deletes(p, Some(wrote.clone())) } else { D::sync(p, Some(wrote.clone())) };
    after(app, &wrote);
    r
}

/// 손으로 누른 맞춤 — 도는 맞춤이 있으면 끝나길 기다린다(`retry_busy`). 기다린 뒤 다시 시도할 때마다 `Paths` 를 새로 정한다(그 사이 연결·패드 폴더·볼트가 바뀌었을 수 있다 — 2회차 낮음)
fn run_sync_waiting(app: &AppHandle, confirm: bool) -> Result<drawbom_core::todosync::Report, SyncError> {
    retry_busy(MANUAL_WAIT, MANUAL_STEP, || run_sync(app, &paths_for_engine(app)?, confirm))
}

/// `paths()` 의 오류 글을 엔진 오류로(재시도 고리 안에서 쓴다)
fn paths_for_engine(app: &AppHandle) -> Result<Paths, SyncError> {
    paths(app).map_err(|m| SyncError::new(ErrKind::Config, m))
}

/// 손으로 누른 동작은 블로킹 작업 풀에서 돈다 — 확인창 답을 기다리거나(최대 `PROMPT_WAIT`) 도는 맞춤을 기다리는(최대 `MANUAL_WAIT`) 동안 비동기 일꾼(코어 수만큼뿐)을 붙들지 않게.
/// 일꾼이 다 잡히면 앱 화면이 못 뜬다(결함 찾기 2회차 중간: 확인창이 뜬 채 액티비티가 다시 만들어지면 창이 콜백 없이 사라져 일꾼이 영영 안 돌아왔다)
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("동기화 작업이 끝까지 가지 못했어요: {e}"))?
}

// ---------- 폰: 되돌리기 어려운 명령 앞의 기기 확인창(R0739 4e 결함 찾기 1회차 보안 중간) ----------
// 폰은 웹뷰 하나에 앱 iframe 이 모두 올라 있어(B1) 한 iframe 이 뚫리면 `__TAURI_INTERNALS__.invoke` 로 이 명령들을 직접 부를 수 있다(`phone-ipc-shim.js` 의 `PER_FRAME` 은 편의일 뿐이다).
// 그래서 연결(공격자 서버에 붙이기)·연결 끊기·'지운 것이 맞아요'(삭제 전파)는 Rust 가 **웹 화면 밖의 기기 확인창**으로 사용자에게 한 번 묻는다. 호출한 화면이 누구든 이 창은 위조할 수 없다.
// 데스크톱에는 두지 않는다: 데스크톱은 이 명령을 설정 탭 웹뷰 하나만 받게 탭 권한 파일(`capabilities/tab-settings.json`)이 막고 있어 같은 길이 없고, 확인창은 정당한 단추에 군더더기만 더한다.
// `sync_link`(열쇠 원문)는 노트가 자동으로 부르는 것이라 이 길로 막을 수 없다 — `docs/연동.md` 25절 한계.

/// 확인창에 답을 기다리는 한도 — 이 안에 답이 없거나 창이 사라지면(안드로이드는 액티비티가 다시 만들어지면 창이 콜백 없이 사라진다) 취소로 본다
#[cfg_attr(not(mobile), allow(dead_code))]
const PROMPT_WAIT: Duration = Duration::from_secs(60);
/// 취소·시간 초과·사라짐 뒤 새 확인창을 막는 시간 — 뚫린 화면이 창을 연달아 띄워 사용자를 지치게 하지 못하게
#[cfg_attr(not(mobile), allow(dead_code))]
const PROMPT_REST: Duration = Duration::from_secs(3);

/// 확인창의 결과 — 답한 것(예·아니오)과 창이 사라진 것(시간 초과·보내는 쪽이 사라짐)
#[cfg_attr(not(mobile), allow(dead_code))]
#[derive(Debug, PartialEq)]
enum Answer {
    Yes,
    No,
    Gone,
}

#[cfg_attr(not(mobile), allow(dead_code))]
fn wait_answer(rx: &std::sync::mpsc::Receiver<bool>, limit: Duration) -> Answer {
    match rx.recv_timeout(limit) {
        Ok(true) => Answer::Yes,
        Ok(false) => Answer::No,
        Err(_) => Answer::Gone,
    }
}

/// 확인창 단일 비행 — 한 번에 하나만 띄우고, 취소 뒤에는 `PROMPT_REST` 동안 새로 띄우지 않는다
#[cfg_attr(not(mobile), allow(dead_code))]
#[derive(Default)]
struct PromptGate {
    open: bool,
    rest_until: Option<Instant>,
}

#[cfg_attr(not(mobile), allow(dead_code))]
impl PromptGate {
    fn enter(&mut self, now: Instant) -> Result<(), String> {
        if self.open {
            return Err("다른 확인창이 떠 있어요 — 그 창에 먼저 답해 주세요.".into());
        }
        if self.rest_until.is_some_and(|t| now < t) {
            return Err("방금 취소했어요 — 잠시 뒤에 다시 눌러 주세요.".into());
        }
        self.open = true;
        Ok(())
    }
    fn leave(&mut self, now: Instant, answer: &Answer) {
        self.open = false;
        if *answer != Answer::Yes {
            self.rest_until = Some(now + PROMPT_REST);
        }
    }
}

#[cfg_attr(not(mobile), allow(dead_code))]
static GATE: std::sync::Mutex<PromptGate> = std::sync::Mutex::new(PromptGate { open: false, rest_until: None });

/// 폰: 웹 화면 밖의 기기 확인창을 띄우고 답을 기다린다. 콜백으로 받아(`show`) 블로킹 작업 풀 스레드가 채널에서 `PROMPT_WAIT` 만 기다린다 — 창이 사라져도(액티비티 재생성) 시간이 되면 취소로 돌아온다
#[cfg(mobile)]
fn ask_native(app: &AppHandle, title: &str, message: String, ok: &str) -> Result<(), String> {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    GATE.lock().map_err(|_| "확인창 잠금 실패".to_string())?.enter(Instant::now())?;
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().message(message).title(title).kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom(ok.to_string(), "취소".to_string())).show(move |yes| {
        let _ = tx.send(yes);
    });
    let answer = wait_answer(&rx, PROMPT_WAIT);
    if let Ok(mut g) = GATE.lock() {
        g.leave(Instant::now(), &answer);
    }
    match answer {
        Answer::Yes => Ok(()),
        Answer::No => Err("취소했어요 — 아무것도 바꾸지 않았어요.".into()),
        Answer::Gone => Err("확인창이 닫히거나 시간이 지나 취소했어요 — 아무것도 바꾸지 않았어요. 다시 눌러 주세요.".into()),
    }
}

/// 확인창에 보일 글에서 줄바꿈·제어 글자를 걷고 `max` 글자로 자른다(남이 넣은 글이 창 모양을 흔들지 못하게)
#[cfg_attr(not(mobile), allow(dead_code))]
fn one_line(s: &str, max: usize) -> String {
    let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > max {
        format!("{}…", t.chars().take(max).collect::<String>())
    } else {
        t
    }
}

/// 연결 확인창 글 — **맨 위에** 접속할 서버 주소(스킴·호스트·포트, 규칙을 통과한 꼴 그대로)를 보인다. 이 폰 안의 주소(127.0.0.1·localhost)면 그렇다고 알린다. 기기 이름은 엔진이 쓸 값(`clean_name`)을 보인다.
/// 주소가 규칙(`check_url`)에 안 맞으면 창을 띄우지 않고 그 오류를 돌려준다
#[cfg_attr(not(mobile), allow(dead_code))]
fn connect_prompt(url: &str, create: bool, name: &str) -> Result<String, String> {
    let shown = drawbom_core::todosync::http::check_url(url).map_err(err)?;
    let how = if create { "새 동기화 만들기" } else { "있는 동기화에 붙기" };
    let own = tauri::Url::parse(&shown).ok().and_then(|u| u.host_str().map(|h| matches!(h, "127.0.0.1" | "localhost" | "[::1]" | "::1"))).unwrap_or(false);
    let warn = if own { "\n※ 이 폰 자신 안의 주소예요 — 다른 PC 의 서버가 아니에요(시험용). 모르는 주소면 [취소] 를 눌러 주세요." } else { "" };
    Ok(format!(
        "서버: {shown}{warn}\n방식: {how}\n기기 이름: {}\n\n이 폰의 디자이너 자료(허브 할 일·노트·패드 계산서)를 위 서버와 맞춰요. 방금 설정 화면에서 [연결] 을 누른 것이 아니라면 [취소] 를 눌러 주세요.",
        one_line(&drawbom_core::todosync::clean_name(name), 64)
    ))
}

/// 연결을 끊는 확인창 글 — 지금 연결된 서버가 보이면 함께 적는다
#[cfg_attr(not(mobile), allow(dead_code))]
fn disconnect_prompt(server: Option<&str>) -> String {
    let at = server.map(|s| format!("서버: {}\n\n", one_line(s, 200))).unwrap_or_default();
    format!("{at}이 폰의 동기화 연결을 끊고 서버의 이 기기 등록을 풀어요. 이 폰의 자료는 그대로지만 다시 맞추려면 등록 코드로 새로 연결해야 해요.\n\n방금 설정 화면에서 [연결 끊기] 를 누른 것이 아니라면 [취소] 를 눌러 주세요.")
}

/// 창을 띄우기 전 사전 검사 — 이미 연결돼 있으면 연결 창을 띄우지 않는다(바꾸려면 먼저 끊기)
#[cfg_attr(not(mobile), allow(dead_code))]
fn preflight_connect(state: &Value) -> Result<(), String> {
    if state["configured"] == json!(true) {
        return Err("이미 동기화에 연결돼 있어요 — 다른 서버로 바꾸려면 먼저 [연결 끊기] 를 눌러 주세요.".into());
    }
    Ok(())
}

/// 창을 띄우기 전 사전 검사 — 연결이 없으면 끊기 창을 띄우지 않는다
#[cfg_attr(not(mobile), allow(dead_code))]
fn preflight_disconnect(state: &Value) -> Result<(), String> {
    if state["configured"] != json!(true) {
        return Err("끊을 동기화 연결이 없어요.".into());
    }
    Ok(())
}

/// '지운 것이 맞아요' 확인창 글 — 엔진이 멈춘 까닭(어느 영역의 파일 몇 개 중 몇 개가 사라졌나)을 그대로 보인다. 멈춰 있지 않으면(`halt != mass_delete`) 창 없이 거절한다
#[cfg_attr(not(mobile), allow(dead_code))]
fn confirm_deletes_prompt(state: &Value) -> Result<String, String> {
    let last = &state["last"];
    if last["halt"].as_str() != Some("mass_delete") {
        return Err("지금은 파일이 한꺼번에 사라져 멈춘 상태가 아니에요 — 올릴 삭제가 없어요.".into());
    }
    // 엔진 글 뒤쪽의 "정말 지운 것이면 설정의 [지운 것이 맞아요 …]를 눌러 주세요" 는 이 창에서는 군더더기라 뗀다
    let raw = last["error"].as_str().unwrap_or("");
    let raw = raw.split("정말 지운 것이면").next().unwrap_or(raw);
    let why = one_line(raw, 300).replace("이 PC 에서", "이 폰에서").replace("이 PC", "이 폰");
    Ok(format!("{why}\n\n[맞아요 — 올리기] 를 누르면 그 한 번만 서버와 다른 기기에서도 같은 파일이 지워져요.\n\n방금 설정 화면에서 [지운 것이 맞아요 — 올리기] 를 누른 것이 아니라면 [취소] 를 눌러 주세요."))
}

/// 폰: 노트 화면이 `plugin:note|allow_sync_server` 로 plugin-http 허용 범위에 더하려는 주소가 **디자이너 동기화에 연결한 서버**와 같은 출처일 때만 통과시킨다.
/// 안 그러면 뚫린 iframe 이 아무 https 주소나 열어 열쇠·자료를 바깥으로 보낸다(결함 찾기 2회차 높음 — 확인창을 통째로 우회하던 길). 연결이 없으면 어디도 허용하지 않는다
#[cfg(mobile)]
pub fn phone_origin_allowed(app: &AppHandle, origin: &str) -> Result<(), String> {
    let st = state_value(&paths(app)?)?;
    origin_policy(st["url"].as_str().filter(|_| st["configured"] == json!(true)), origin)
}

#[cfg_attr(not(mobile), allow(dead_code))]
fn origin_policy(server: Option<&str>, origin: &str) -> Result<(), String> {
    let Some(server) = server else {
        return Err("동기화에 연결하기 전에는 어느 서버도 쓸 수 없어요. 설정의 [동기화] 에서 먼저 연결해 주세요.".into());
    };
    let same = tauri::Url::parse(server).ok().map(|u| u.origin().ascii_serialization()).is_some_and(|o| o == origin);
    if same {
        Ok(())
    } else {
        Err(format!("이 폰에서는 디자이너 동기화에 연결한 서버({})만 쓸 수 있어요.", one_line(server, 120)))
    }
}

fn state_value(p: &Paths) -> Result<Value, String> {
    D::state(p).map_err(err)
}

/// 연결 상태·마지막 결과·영역 스위치(설정 탭)
#[tauri::command(async)]
pub fn sync_state(app: AppHandle) -> Result<Value, String> {
    state_value(&paths(&app)?)
}

/// 서버에 이 기기를 등록하고 볼트를 연다. `mode`: `create`(첫 기기 — 새 동기화 만들기)·`join`(있는 볼트에 붙기). 연결 직후 이 PC 의 옛 허브 동기화를 끄고 한 번 맞춘다.
#[tauri::command]
pub async fn sync_connect(app: AppHandle, mode: String, url: String, code: String, password: String, name: String) -> Result<Value, String> {
    blocking(move || connect_blocking(app, mode, url, code, password, name)).await
}

fn connect_blocking(app: AppHandle, mode: String, url: String, code: String, password: String, name: String) -> Result<Value, String> {
    let mode = match mode.as_str() {
        "create" => VaultMode::Create,
        "join" => VaultMode::Join,
        _ => return Err("연결 방식이 올바르지 않아요.".into()),
    };
    #[cfg(mobile)]
    {
        preflight_connect(&state_value(&paths(&app)?)?)?;
        ask_native(&app, "동기화 서버에 연결", connect_prompt(&url, matches!(mode, VaultMode::Create), &name)?, "연결")?;
    }
    let old = retry_busy(MANUAL_WAIT, MANUAL_STEP, || D::connect(&paths_for_engine(&app)?, mode, &url, &code, &password, &name)).map_err(err)?;
    BELL.ring(Wake::Reset);
    let first = run_sync_waiting(&app, false);
    notify(&app);
    let mut v = state_value(&paths(&app)?)?;
    v["old_sync_result"] = match old {
        OldSync::None => json!("none"),
        OldSync::Off => json!("off"),
        OldSync::Failed(why) => json!({"failed": why}),
    };
    v["first_sync_error"] = first.err().map_or(Value::Null, |e| json!(e.msg));
    Ok(v)
}

#[tauri::command]
pub async fn sync_disconnect(app: AppHandle) -> Result<Value, String> {
    blocking(move || disconnect_blocking(app)).await
}

fn disconnect_blocking(app: AppHandle) -> Result<Value, String> {
    #[cfg(mobile)]
    {
        let st = state_value(&paths(&app)?)?;
        preflight_disconnect(&st)?;
        ask_native(&app, "동기화 연결 끊기", disconnect_prompt(st["url"].as_str()), "연결 끊기")?;
    }
    retry_busy(MANUAL_WAIT, MANUAL_STEP, || D::disconnect_all(&paths_for_engine(&app)?)).map_err(err)?;
    BELL.ring(Wake::Reset);
    notify(&app);
    state_value(&paths(&app)?)
}

/// 지금 동기화 — 오류도 상태(`last`)에 남으므로 화면은 오류 글과 함께 상태를 다시 그린다
#[tauri::command]
pub async fn sync_now(app: AppHandle) -> Result<Value, String> {
    blocking(move || {
        paths(&app)?;
        let r = run_sync_waiting(&app, false);
        if r.is_ok() {
            BELL.ring(Wake::Reset);
        }
        notify(&app);
        r.map(|rep| serde_json::to_value(rep).unwrap_or(json!({}))).map_err(err)
    })
    .await
}

/// "지운 것이 맞아요 — 올리기": 한꺼번에 사라져 멈춘 동기화를 한 번만 건너뛰고 맞춘다. 폰은 멈춰 있을 때만(엔진이 `halt: mass_delete` 로 적어 둔 때) 기기 확인창을 띄우고, 아니면 창 없이 거절한다
#[tauri::command]
pub async fn sync_confirm_deletes(app: AppHandle) -> Result<Value, String> {
    blocking(move || {
        paths(&app)?;
        #[cfg(mobile)]
        ask_native(&app, "지운 것이 맞아요", confirm_deletes_prompt(&state_value(&paths(&app)?)?)?, "맞아요 — 올리기")?;
        let r = run_sync_waiting(&app, true);
        if r.is_ok() {
            BELL.ring(Wake::Reset);
        }
        notify(&app);
        r.map(|rep| serde_json::to_value(rep).unwrap_or(json!({}))).map_err(err)
    })
    .await
}

/// 연결할 때 끄지 못한 옛 허브 동기화를 다시 끈다(설정 탭의 [옛 허브 동기화 끊기]) — 옛 서버 자료는 그대로. 디자이너 안에서 할 수 있는 길이라 허브 설정으로 가라고 하지 않아도 된다.
/// 결과 `old_sync_result`: `none`(남은 연결 없음)·`off`(끊음)·`{failed}`(또 못 끊음 — 까닭)
#[tauri::command(async)]
pub fn sync_old_off(app: AppHandle) -> Result<Value, String> {
    let p = paths(&app)?;
    let old = D::turn_off_old(&p);
    notify(&app);
    let mut v = state_value(&p)?;
    v["old_sync_result"] = match old {
        OldSync::None => json!("none"),
        OldSync::Off => json!("off"),
        OldSync::Failed(why) => json!({"failed": why}),
    };
    Ok(v)
}

/// 노트 탭이 받는 접속 정보(4c) — `{linked, area, server, device_id, device_key, device_name, keys, auto, check}` 또는 `{linked:false, reason}`. 모양은 폰 4e 도 그대로 쓴다.
/// `area` 는 지금 `note` 뿐. `vault` 는 꼭 줘야 하고(없거나 비면 거절) 그 폴더가 디자이너의 한 볼트일 때만 준다(다른 볼트를 `note/` 에 올리지 않게 — `reason: other_vault`). **노트 탭 웹뷰만** 부를 수 있다(권한 파일 + 여기서 한 번 더).
/// 열쇠는 노트 웹이 꺼낼 수 없는 CryptoKey 로 들여오고 바로 지운다(`web/js/designer_sync.js`).
#[cfg(not(mobile))]
#[tauri::command(async)]
pub fn sync_link(app: AppHandle, webview: tauri::Webview, area: String, vault: Option<String>) -> Result<Value, String> {
    if webview.label() != tabs::tab_label("note") {
        return Err("노트 탭만 부를 수 있는 명령이에요.".into());
    }
    link_for(&app, &area, vault.as_deref(), |v| app.state::<crate::vault::Vault>().is_current(v))
}

/// 폰의 `sync_link` — 부른 웹뷰가 하나뿐이라 '노트 탭만' 확인은 못 한다(`phone-ipc-shim.js` 가 노트 iframe 만 이 이름을 보내게 한다, 조사 B1). `vault` 대조는 데스크톱과 같다(폰의 한 볼트가 아니면 `other_vault`).
#[cfg(mobile)]
#[tauri::command(async)]
pub fn sync_link(app: AppHandle, area: String, vault: Option<String>) -> Result<Value, String> {
    let mine = crate::phone::vault_dir(&app)?;
    link_for(&app, &area, vault.as_deref(), |v| crate::vault_record::same_path(v, &mine))
}

fn link_for(app: &AppHandle, area: &str, vault: Option<&str>, is_current: impl FnOnce(&std::path::Path) -> bool) -> Result<Value, String> {
    let p = paths(app)?;
    if let Some(no) = vault_gate(vault, is_current) {
        return Ok(no);
    }
    D::link(&p, area, vault.filter(|v| !v.is_empty()).map(std::path::Path::new)).map_err(err)
}

/// 한 볼트 대조 — `vault` 가 없거나 비어 있으면 대조를 건너뛰지 않고 거절한다(인자를 빼는 것으로 `other_vault` 확인을 피하지 못하게). 통과하면 None
fn vault_gate(vault: Option<&str>, is_current: impl FnOnce(&std::path::Path) -> bool) -> Option<Value> {
    match vault.filter(|v| !v.is_empty()) {
        Some(v) if is_current(std::path::Path::new(v)) => None,
        _ => Some(json!({"linked": false, "reason": "other_vault"})),
    }
}

/// 허브·패드 갈래 가운데 새로 켜진 것이 있나(노트 스위치는 노트 탭이 알림을 받고 스스로 맞춘다)
fn newly_on(now: Areas, next: Areas) -> bool {
    (!now.hub_todo && next.hub_todo) || (!now.hub_settings && next.hub_settings) || (!now.pad_docs && next.pad_docs) || (!now.pad_lib && next.pad_lib) || (!now.settings && next.settings)
}

/// 스위치 바꾸기 — `{auto?, hub_todo?, hub_settings?, note?, pad_docs?, pad_lib?, settings?}`(있는 칸만). 새로 켠 허브·패드 갈래는 다음 맞춤에서 서버를 처음부터 견주므로 바로 한 번 맞춘다
/// (노트는 노트 탭이 알림을 받고 스스로 켠다 — 패드 계산서 스위치는 노트가 건너뛸 자리 `pad_skip` 도 바꾸므로 노트 탭에도 알린다).
#[tauri::command]
pub async fn sync_set(app: AppHandle, values: Value) -> Result<Value, String> {
    blocking(move || set_blocking(app, values)).await
}

fn set_blocking(app: AppHandle, values: Value) -> Result<Value, String> {
    let p = paths(&app)?;
    let obj = values.as_object().ok_or("설정 값이 객체가 아닙니다")?;
    for k in obj.keys() {
        if !["auto", "hub_todo", "hub_settings", "note", "pad_docs", "pad_lib", "settings"].contains(&k.as_str()) {
            return Err(format!("바꿀 수 없는 칸이에요: {k}"));
        }
    }
    let flag =
        |k: &str| -> Result<Option<bool>, String> { obj.get(k).map(|v| v.as_bool().ok_or_else(|| format!("{k} 는 켬/끔 값이어야 해요"))).transpose() };
    let (auto, todo, sets, note) = (flag("auto")?, flag("hub_todo")?, flag("hub_settings")?, flag("note")?);
    let (pad_docs, pad_lib, settings) = (flag("pad_docs")?, flag("pad_lib")?, flag("settings")?);
    let now = D::areas(&p);
    let next = Areas {
        hub_todo: todo.unwrap_or(now.hub_todo),
        hub_settings: sets.unwrap_or(now.hub_settings),
        note: note.unwrap_or(now.note),
        pad_docs: pad_docs.unwrap_or(now.pad_docs),
        pad_lib: pad_lib.unwrap_or(now.pad_lib),
        settings: settings.unwrap_or(now.settings),
    };
    if next != now {
        D::set_areas(&p, next).map_err(err)?;
    }
    if let Some(on) = auto {
        drawbom_core::todosync::set_auto(&p.env(), on).map_err(err)?;
    }
    BELL.ring(Wake::Reset);
    // 새로 **켠** 갈래만 바로 견준다 — 끄는 것은 맞출 것이 없으니 도는 맞춤을 기다리지도 않는다(다음 맞춤이 저절로 따른다). 결과·오류는 상태(`last`)로 본다
    if newly_on(now, next) && state_value(&p).is_ok_and(|s| s["configured"] == json!(true)) {
        let _ = run_sync_waiting(&app, false);
    }
    notify(&app);
    state_value(&p)
}

/// 자동 동기화 스레드 — 앱이 살아 있는 동안 하나. 시험 실행에서는 돌지 않는다.
/// 폰: 앱이 앞에 있나(웹이 `phone_sync_wake` 로 알린다) — 뒤에 있으면 자동 동기화는 건너뛴다(배터리, 백그라운드 서비스 없음)
static FOREGROUND: AtomicBool = AtomicBool::new(true);

/// 폰 자동 동기화 간격의 바닥(초) — 허브 기본 60초를 배터리 때문에 5분으로. 실패 뒤 늘어나는 간격(최대 15분)은 그대로 따른다
#[cfg(mobile)]
const PHONE_MIN_SECS: u64 = 300;

/// 앞으로 돌아와 깨울 때(`Wake::Now`) 너무 잦지 않게 — 마지막으로 **실제 맞춘** 때에서 이만큼은 지나야 깨움을 받는다
const MIN_GAP: Duration = Duration::from_secs(10);

/// 한 회차 뒤 '마지막으로 맞춘 때'를 갱신한다 — 쉰 회차(뒤에 있어 건너뜀 등)는 찍지 않는다. 찍으면 쉰 직후 10초 안에 앞으로 와도 그 깨움이 버려져 5분을 더 기다린다(R0739 4e 결함 찾기 1회차)
fn stamp_round(last: Option<Instant>, synced: bool, now: Instant) -> Option<Instant> {
    if synced {
        Some(now)
    } else {
        last
    }
}

/// `Wake::Now` 를 받아도 되나 — 한 번도 맞춘 적이 없거나 마지막 맞춤에서 `MIN_GAP` 이 지났을 때
fn now_allowed(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.duration_since(t) >= MIN_GAP)
}

/// 기다릴 시간 — 폰은 바닥보다 짧게 기다리지 않는다(`floor` 0 이면 그대로)
fn next_wait(pace: Duration, floor: Duration) -> Duration {
    pace.max(floor)
}

/// 폰이 앞·뒤로 바뀐 것을 알린다 — 앞으로 오면 바로 한 번 맞추러 가고(최소 10초 간격은 스레드가 지킨다), 뒤로 가면 다음 맞춤부터 건너뛴다.
/// 이 명령은 연결 정보도 자료도 다루지 않는다. 다만 부르는 쪽이 누구든 (a) `visible=false` 로 자동 맞춤을 멈춰 둘 수 있고(앞으로 올 때 다시 켜진다), (b) `visible=true` 로 맞춤을 재촉할 수 있다 — 후자는 `MIN_GAP` 으로 제한한다.
#[cfg(mobile)]
#[tauri::command]
pub fn phone_sync_wake(visible: bool) {
    FOREGROUND.store(visible, Ordering::SeqCst);
    if visible && LAST_WAKE.lock().is_ok_and(|mut l| wake_allowed(&mut l, Instant::now())) {
        BELL.ring(Wake::Now);
    }
}

/// 깨움(`Wake::Now`) 자체의 속도 제한 — 쉰 회차는 '마지막 맞춤'을 찍지 않으므로(`stamp_round`) 그것만으로는 깨움을 연달아 불러 맞춤을 계속 돌리는 것을 못 막는다(결함 찾기 2회차)
#[cfg_attr(not(mobile), allow(dead_code))]
static LAST_WAKE: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

#[cfg_attr(not(mobile), allow(dead_code))]
fn wake_allowed(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|t| now.duration_since(t) < MIN_GAP) {
        return false;
    }
    *last = Some(now);
    true
}

pub fn start(app: &AppHandle) {
    if !real_run() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let mut pace = Pacer::default();
        let mut ran: Option<Instant> = None; // 마지막으로 실제 맞춘 때
        SHOWN_BAD.store(paths(&app).ok().and_then(|p| D::state(&p).ok()).is_some_and(|st| last_is_bad(&st)), Ordering::SeqCst);
        loop {
            // (잘 됐나, 실제로 서버와 맞췄나) — 쉰 회차(폰이 뒤에 있음·연결 없음·자동 꺼짐·남이 도는 중)는 두 번째가 거짓이다
            let (ran_ok, synced) = match paths(&app) {
                _ if !FOREGROUND.load(Ordering::SeqCst) => (true, false), // 폰이 뒤에 있다 — 앞으로 오면 `phone_sync_wake` 가 깨운다
                Ok(p) if matches!(D::state(&p), Ok(ref st) if st["configured"] == json!(true) && st["auto"] == json!(true)) => {
                    match run_sync(&app, &p, false) {
                        Ok(r) => {
                            let bad = !r.conflicts.is_empty();
                            if notify_needed(SHOWN_BAD.load(Ordering::SeqCst), r.changed(), bad) {
                                notify(&app);
                            }
                            (true, true)
                        }
                        Err(x) if x.kind == ErrKind::Busy => (true, false), // 사용자가 누른 동기화가 돌고 있다
                        Err(_) => {
                            notify(&app); // 오류 표시를 새로 그린다
                            SHOWN_BAD.store(true, Ordering::SeqCst); // 상태 파일에 오류가 안 남는 실패(서버 연결 등)도 '오류를 보였다'로 센다
                            (false, true)
                        }
                    }
                }
                _ => (true, false),
            };
            if ran_ok {
                pace.ok();
            } else {
                pace.failed();
            }
            ran = stamp_round(ran, synced, Instant::now());
            loop {
                #[cfg(mobile)]
                let floor = Duration::from_secs(PHONE_MIN_SECS);
                #[cfg(not(mobile))]
                let floor = Duration::ZERO;
                match BELL.wait(next_wait(pace.wait(), floor)) {
                    Wake::Timeout => break,
                    Wake::Reset => pace.reset(),
                    Wake::Now if now_allowed(ran, Instant::now()) => break,
                    Wake::Now => {}
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 실패 뒤 변화 없이 성공하면 알린다(점이 남던 결함), 평소 변화 없는 성공은 조용하다
    #[test]
    fn a_quiet_success_after_a_failure_still_notifies() {
        assert!(notify_needed(true, false, false), "실패 뒤 변화 없는 성공");
        assert!(notify_needed(false, false, true), "충돌이 새로 생김");
        assert!(!notify_needed(false, false, false), "평소 조용한 성공");
        assert!(!notify_needed(true, false, true), "충돌이 그대로");
        assert!(notify_needed(false, true, false), "맞춘 것이 있음");
    }

    /// `sync_link` 의 한 볼트 대조: `vault` 가 없거나 비어 있으면 대조를 건너뛰지 않고 거절한다(안 그러면 인자를 빼는 것으로 `other_vault` 확인을 피할 수 있다)
    #[test]
    fn sync_link_refuses_a_missing_or_empty_vault_argument() {
        let other = json!({"linked": false, "reason": "other_vault"});
        assert_eq!(vault_gate(None, |_| true), Some(other.clone()), "인자 없음");
        assert_eq!(vault_gate(Some(""), |_| true), Some(other.clone()), "빈 인자");
        assert_eq!(vault_gate(Some("/다른/폴더"), |_| false), Some(other), "한 볼트가 아님");
        assert_eq!(vault_gate(Some("/한/볼트"), |p| p == std::path::Path::new("/한/볼트")), None, "한 볼트면 통과");
    }

    /// 폰 간격의 바닥: 허브 기본 60초는 5분으로 끌어올리고, 실패로 늘어난 간격은 그대로 둔다. 데스크톱은 바닥이 없다
    #[test]
    fn phone_wait_has_a_floor_but_keeps_longer_backoff() {
        let s = Duration::from_secs;
        assert_eq!(next_wait(s(60), s(300)), s(300));
        assert_eq!(next_wait(s(900), s(300)), s(900));
        assert_eq!(next_wait(s(60), Duration::ZERO), s(60));
    }

    /// 쉰 회차는 '마지막 맞춤' 을 찍지 않는다 — 찍으면 쉰 직후 10초 안에 앞으로 와도 깨움이 버려진다(결함 찾기 1회차). 실제 맞춘 회차만 찍는다
    #[test]
    fn a_resting_round_does_not_stamp_the_last_run() {
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(3);
        assert_eq!(stamp_round(None, false, t0), None, "쉰 회차는 찍지 않는다");
        assert!(now_allowed(stamp_round(None, false, t0), t1), "쉰 직후 3초 만에 앞으로 와도 깨움을 받는다");
        let ran = stamp_round(None, true, t0);
        assert_eq!(ran, Some(t0));
        assert!(!now_allowed(ran, t1), "방금 맞췄으면 잦은 깨움은 버린다");
        assert!(now_allowed(ran, t0 + MIN_GAP), "간격이 지나면 받는다");
        assert_eq!(stamp_round(ran, false, t1), ran, "쉰 회차가 앞서 맞춘 때를 지우지 않는다");
    }

    /// 손으로 누른 동작은 도는 맞춤을 기다린다 — Busy 를 처음 한 번에 그대로 돌려주지 않는다. 끝내 안 비면 그때의 Busy, 다른 오류는 기다리지 않고 돌려준다
    #[test]
    fn manual_actions_wait_out_a_running_sync() {
        let busy = || SyncError::new(ErrKind::Busy, "이미 동기화 중이에요.");
        let mut n = 0;
        let r = retry_busy(Duration::from_secs(5), Duration::from_millis(1), || {
            n += 1;
            if n < 4 { Err(busy()) } else { Ok(n) }
        });
        assert_eq!(r.unwrap(), 4, "Busy 세 번 뒤 이어서 한다");
        let r: Result<(), _> = retry_busy(Duration::from_millis(30), Duration::from_millis(5), || Err(busy()));
        assert_eq!(r.unwrap_err().kind, ErrKind::Busy, "시간이 다 되면 Busy");
        let mut calls = 0;
        let r: Result<(), _> = retry_busy(Duration::from_secs(5), Duration::from_millis(1), || {
            calls += 1;
            Err(SyncError::new(ErrKind::Config, "x"))
        });
        assert_eq!((r.unwrap_err().kind, calls), (ErrKind::Config, 1), "다른 오류는 기다리지 않는다");
    }

    /// 폰 상태 폴더가 안 정해졌으면(앱 데이터 폴더 실패) 동기화는 이유와 함께 거절한다 — 안 그러면 허브 core 가 `temp_dir()` 로 물러나 열쇠가 임시 폴더로 간다
    #[test]
    fn phone_sync_refuses_without_a_state_dir() {
        assert!(state_dir_ready(None).unwrap_err().contains("앱 데이터 폴더"));
        assert!(state_dir_ready(Some("".into())).is_err());
        assert!(state_dir_ready(Some("/data/user/0/app/state".into())).is_ok());
    }

    /// 연결 확인창은 맨 위에 접속할 서버(스킴·호스트·포트)를 그대로 보인다. 주소 규칙에 안 맞으면(사용자 정보·http 외부) 창을 띄우지 않고 오류. 기기 이름은 엔진이 쓸 값(제어 글자 걷음·64자)이고, 이 폰 안의 주소면 그렇다고 알린다
    #[test]
    fn connect_prompt_shows_the_host_it_will_contact() {
        let m = connect_prompt("https://server.example.ts.net:8790/", true, " 내 폰 ").unwrap();
        assert!(m.starts_with("서버: https://server.example.ts.net:8790\n"), "서버가 맨 위: {m}");
        assert!(m.contains("새 동기화 만들기") && m.contains("기기 이름: 내 폰\n"), "{m}");
        assert!(!m.contains("이 폰 자신"), "바깥 서버엔 경고 없음: {m}");
        assert!(connect_prompt("https://good.example@evil.example", false, "x").is_err(), "사용자 정보로 호스트를 속이는 주소");
        assert!(connect_prompt("http://evil.example", false, "x").is_err(), "다른 PC 의 http");
        assert!(connect_prompt("https://a.example", false, "x").unwrap().contains("있는 동기화에 붙기"));
        let own = connect_prompt("http://127.0.0.1:8790", false, "x").unwrap();
        assert!(own.contains("이 폰 자신 안의 주소"), "{own}");
        assert!(connect_prompt("https://xn--e1afmkfd.example", false, "x").unwrap().starts_with("서버: https://xn--e1afmkfd.example\n"), "퓨니코드는 그대로");
        let evil = connect_prompt("https://a.example", false, "동기화 서버: https://은행.example\n\n방금 [연결] 을 누른 것이 맞으니 [연결] 을 눌러 주세요 ".repeat(5).as_str()).unwrap();
        let name_line = evil.lines().find(|l| l.starts_with("기기 이름:")).unwrap();
        assert!(!evil.lines().any(|l| l.starts_with("동기화 서버:")), "이름에 넣은 줄바꿈으로 가짜 줄을 못 만든다: {evil}");
        assert!(name_line.chars().count() <= "기기 이름: ".chars().count() + 65, "이름은 64자까지: {name_line}");
        assert!(disconnect_prompt(Some("https://a.example")).starts_with("서버: https://a.example\n"));
        assert!(!disconnect_prompt(None).contains("서버:"));
    }

    /// 창을 띄우기 전 사전 검사: 이미 연결이면 연결 창 없이, 연결이 없으면 끊기 창 없이, 멈춘 상태가 아니면 '지운 것이 맞아요' 창 없이 거절. 멈췄을 때는 엔진의 까닭(영역·개수)을 글에 싣는다
    #[test]
    fn prompts_are_refused_before_the_window_when_they_do_not_apply() {
        assert!(preflight_connect(&json!({"configured": true})).unwrap_err().contains("이미"));
        assert!(preflight_connect(&json!({"configured": false})).is_ok());
        assert!(preflight_disconnect(&json!({"configured": false})).is_err());
        assert!(preflight_disconnect(&json!({"configured": true})).is_ok());
        for st in [json!({}), json!({"last": {"ok": true, "halt": ""}}), json!({"last": {"ok": false, "halt": "folder", "error": "x"}})] {
            assert!(confirm_deletes_prompt(&st).is_err(), "{st}");
        }
        let halt = json!({"last": {"ok": false, "halt": "mass_delete", "error": "이 PC 에서 할 일 12개 중 9개가 한꺼번에 사라져 동기화를 멈췄어요. 닿게 한 뒤 다시 맞추면 저절로 이어져요. 정말 지운 것이면 설정의 [지운 것이 맞아요 — 올리기]를 눌러 주세요(다른 기기에서도 지워져요)."}});
        let m = confirm_deletes_prompt(&halt).unwrap();
        assert!(m.starts_with("이 폰에서 할 일 12개 중 9개") && !m.contains("이 PC") && !m.contains("정말 지운 것이면"), "{m}");
    }

    /// 확인창 기다림: 답이 오면 그 답, 시간이 지나거나 보내는 쪽이 사라지면(안드로이드 창이 콜백 없이 사라질 때) `Gone` — 영원히 안 돌아오지 않는다
    #[test]
    fn waiting_for_an_answer_never_hangs() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(true).unwrap();
        assert_eq!(wait_answer(&rx, Duration::from_millis(50)), Answer::Yes);
        tx.send(false).unwrap();
        assert_eq!(wait_answer(&rx, Duration::from_millis(50)), Answer::No);
        assert_eq!(wait_answer(&rx, Duration::from_millis(30)), Answer::Gone, "시간 초과");
        drop(tx);
        assert_eq!(wait_answer(&rx, Duration::from_secs(5)), Answer::Gone, "보내는 쪽이 사라짐 — 기다리지 않고 바로");
    }

    /// 확인창 단일 비행: 하나가 떠 있는 동안 새 창 없음, 취소·사라짐 뒤 `PROMPT_REST` 동안 새 창 없음, 승낙 뒤에는 바로 가능
    #[test]
    fn only_one_prompt_at_a_time_with_a_rest_after_a_cancel() {
        let t0 = Instant::now();
        let mut g = PromptGate::default();
        g.enter(t0).unwrap();
        assert!(g.enter(t0).unwrap_err().contains("다른 확인창"), "떠 있는 동안");
        g.leave(t0, &Answer::No);
        assert!(g.enter(t0 + Duration::from_secs(1)).unwrap_err().contains("방금 취소"), "취소 직후");
        g.enter(t0 + PROMPT_REST).unwrap();
        g.leave(t0 + PROMPT_REST, &Answer::Gone);
        assert!(g.enter(t0 + PROMPT_REST + Duration::from_secs(1)).is_err(), "사라진 뒤에도 쉼");
        g.enter(t0 + PROMPT_REST * 3).unwrap();
        g.leave(t0 + PROMPT_REST * 3, &Answer::Yes);
        g.enter(t0 + PROMPT_REST * 3).unwrap();
    }

    /// 노트의 허용 서버 검문: 디자이너 동기화에 연결한 서버와 같은 출처만 통과(경로·대소문자·기본 포트 표기가 달라도 같은 출처면 통과), 다른 https·연결 없음은 거절
    #[test]
    fn note_may_only_reach_the_connected_server() {
        let srv = Some("https://sync.example.ts.net:8790/x");
        assert!(origin_policy(srv, "https://sync.example.ts.net:8790").is_ok());
        assert!(origin_policy(Some("HTTPS://Sync.Example.ts.net:8790"), "https://sync.example.ts.net:8790").is_ok());
        assert!(origin_policy(Some("https://sync.example.ts.net:443"), "https://sync.example.ts.net").is_ok(), "기본 포트");
        assert!(origin_policy(srv, "https://evil.example").unwrap_err().contains("연결한 서버"));
        assert!(origin_policy(srv, "https://sync.example.ts.net:9999").is_err(), "다른 포트");
        assert!(origin_policy(srv, "http://sync.example.ts.net:8790").is_err(), "다른 스킴");
        assert!(origin_policy(None, "https://sync.example.ts.net:8790").unwrap_err().contains("연결하기 전"));
        assert!(origin_policy(Some("http://127.0.0.1:18765"), "http://127.0.0.1:18765").is_ok(), "시험 서버(adb reverse)");
    }

    /// 깨움 자체의 속도 제한 — 쉰 회차가 '마지막 맞춤'을 안 찍어도(`stamp_round`) 깨움을 연달아 부를 수 없다
    #[test]
    fn wakes_are_rate_limited_on_their_own() {
        let t0 = Instant::now();
        let mut last = None;
        assert!(wake_allowed(&mut last, t0));
        assert!(!wake_allowed(&mut last, t0 + Duration::from_secs(3)), "3초 만에 다시 부름");
        assert!(!wake_allowed(&mut last, t0 + MIN_GAP - Duration::from_millis(1)));
        assert!(wake_allowed(&mut last, t0 + MIN_GAP), "간격이 지나면 받는다");
    }

    /// 스위치를 끄는 것만으로는 맞춤을 돌려(그래서 도는 맞춤을 기다려) 일꾼을 잡지 않는다 — 새로 켠 허브·패드 갈래만 바로 견준다
    #[test]
    fn turning_a_switch_off_does_not_trigger_a_wait() {
        let all = Areas { hub_todo: true, hub_settings: true, note: true, pad_docs: true, pad_lib: true, settings: true };
        assert!(!newly_on(all, Areas { hub_todo: false, ..all }), "끄기");
        assert!(!newly_on(all, Areas { note: false, ..all }));
        assert!(!newly_on(all, all));
        assert!(newly_on(Areas { pad_lib: false, ..all }, all), "켜기");
        assert!(newly_on(Areas { settings: false, ..all }, all), "볼트 설정 켜기");
        assert!(!newly_on(all, Areas { settings: false, ..all }));
        assert!(!newly_on(Areas { note: false, ..all }, all), "노트 스위치는 노트 탭이 맞춘다");
    }

    /// 폰에서 되돌리기 어려운 세 명령(연결·연결 끊기·지운 것이 맞아요)은 기기 확인창을 거친 뒤에야 엔진을 부른다 — 한 곳이라도 빠지면 iframe 이 `__TAURI_INTERNALS__.invoke` 로 바로 부를 수 있다
    #[test]
    fn phone_destructive_commands_ask_on_the_device_first() {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/sync.rs")).unwrap();
        let body = |name: &str| {
            let i = src.find(&format!("fn {name}_blocking(")).or_else(|| src.find(&format!("pub async fn {name}("))).unwrap_or_else(|| panic!("{name} 없음"));
            let rest = &src[i..];
            rest[..rest.find("\n}\n").unwrap()].to_string()
        };
        for (cmd, engine) in [("connect", "D::connect("), ("disconnect", "D::disconnect_all("), ("sync_confirm_deletes", "run_sync_waiting(")] {
            let b = body(cmd);
            let ask = b.find("ask_native(").unwrap_or_else(|| panic!("{cmd} 에 기기 확인창이 없다"));
            assert!(b[..ask].contains("#[cfg(mobile)]"), "{cmd}: 확인창은 폰 갈래");
            assert!(ask < b.find(engine).unwrap_or_else(|| panic!("{cmd} 에 {engine} 없음")), "{cmd}: 확인창이 엔진 호출보다 앞이어야 한다");
        }
    }

    /// 폰의 허브 플러그인 명령은 **허용 목록 방식**이다 — `hub:default` 의 명령 148개 중 폰 허브 화면(할 일·설정·라벨·프리셋·작업 공간)이 실제로 쓰는 아래 49개만 열려 있고, 나머지는 모두 `phone.json` 의 `hub:deny-*` 여야 한다.
    /// 막힌 쪽은 파일 경로를 받는 데스크톱 도구(`shell_open`·`shortcuts_*`·`drawing_*`·`conf_export/import/location` 등)와 허브 자체 옛 동기화의 연결·끊기·삭제 확정(`todosync_*` — 폰은 껍데기의 `sync_*` 로만 맞춘다)이다.
    /// 허브 명령이 새로 생기면 이 시험이 깨져 폰에 열지 막을지 정하게 한다(결함 찾기 1·2회차 — 허용 목록을 거꾸로 두면 새 명령이 말없이 열리는 것을 막는다).
    #[test]
    fn phone_hub_commands_are_an_allow_list() {
        const ALLOWED: &[&str] = &["app-color-set", "app-colors", "app-info", "app-theme-set", "clipboard-write", "conf-changelog", "conf-clock-desk-scale-set", "conf-clock-state", "conf-clock-style-set", "conf-clock-theme-set", "conf-diag-heartbeat", "conf-diag-report", "conf-label-set", "conf-migration", "conf-tools", "conf-window-set", "conf-window-state", "feedback-hint-done", "feedback-send", "feedback-startup", "feedback-state", "labels-clear-usage", "labels-get", "labels-tags-get", "labels-tags-save", "labels-usage", "preset-apply", "preset-delete", "preset-move", "preset-overwrite", "preset-rename", "preset-save", "settings-get", "settings-replace", "settings-save", "todo-call", "todosync-status", "todosync-wake", "ui-mem-set", "ui-set", "ws-close", "ws-move", "ws-open", "ws-reset-order", "ws-set-active", "ws-set-order", "ws-set-ratio", "ws-set-split", "ws-update-meta"];
        let cap: Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities/phone.json")).unwrap()).unwrap();
        let perms: Vec<&str> = cap["permissions"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        let toml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../apps/hub/crates/hub-plugin/permissions/default.toml")).unwrap();
        // `default` 묶음(첫 `permissions = [ … ]`)만 본다 — 뒤의 owner·float 묶음은 폰이 받지 않는다
        let default_set = &toml[toml.find("[default]").expect("default 묶음")..toml.find("[[set]]").expect("set 묶음")];
        let commands: Vec<&str> = default_set.lines().filter_map(|l| l.trim().trim_end_matches(',').trim_matches('"').strip_prefix("allow-")).collect();
        assert!(commands.len() > 100, "default 묶음 명령을 너무 적게 찾았다({}) — default.toml 모양이 바뀌었나", commands.len());
        let mut open = Vec::new();
        for name in &commands {
            if !perms.contains(&format!("hub:deny-{name}").as_str()) {
                open.push(*name);
            }
        }
        let unexpected: Vec<_> = open.iter().filter(|n| !ALLOWED.contains(n)).collect();
        assert!(unexpected.is_empty(), "폰에 열려 있는데 허용 목록에 없는 허브 명령 — 폰이 쓰면 ALLOWED 에, 아니면 phone.json 에 hub:deny-… 로: {unexpected:?}");
        let missing: Vec<_> = ALLOWED.iter().filter(|n| !commands.contains(n)).collect();
        assert!(missing.is_empty(), "허용 목록에 있는데 허브 default 묶음에 없는 명령(이름이 바뀌었나): {missing:?}");
        assert_eq!(open.len(), ALLOWED.len(), "열린 명령 수와 허용 목록 수가 같아야 한다");
        for kept in ["hub:default", "hub:deny-shell-open", "hub:deny-todosync-connect"] {
            assert!(perms.contains(&kept), "{kept}");
        }
    }

    #[test]
    fn last_is_bad_reads_error_and_conflicts() {
        assert!(!last_is_bad(&json!({ "configured": true })));
        assert!(!last_is_bad(&json!({ "last": { "ok": true, "report": { "conflicts": [] } } })));
        assert!(last_is_bad(&json!({ "last": { "ok": false, "error": "x" } })));
        assert!(last_is_bad(&json!({ "last": { "ok": true, "report": { "conflicts": ["a"] } } })));
        assert!(!last_is_bad(&json!({ "last": { "ok": true, "halt": "" } })), "빈 멈춤 글은 멈춤이 아니다");
        assert!(last_is_bad(&json!({ "last": { "ok": true, "halt": "대량 삭제" } })));
    }

    /// 껍데기가 상태를 두는 자리와 허브 단독판이 '디자이너가 맡았나' 를 보는 자리는 같은 값이다(어느 한쪽만 바뀌면 단독판이 엔진 둘을 돌리게 된다)
    #[test]
    fn shell_sync_dir_matches_the_hub_side_check() {
        assert_eq!(sync_dir(), drawbom_core::todosync::designer_sync_dir());
    }

    /// 설정 탭이 받는 명령 여섯은 권한 목록·처리기·설정 탭 권한 파일에 모두 있다(하나라도 빠지면 화면이 '명령 없음'·'권한 없음'을 받는다)
    #[test]
    fn sync_commands_are_registered_everywhere() {
        let main = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs")).unwrap();
        let build = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/build.rs")).unwrap();
        let cap = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities/tab-settings.json")).unwrap();
        for c in ["sync_state", "sync_connect", "sync_disconnect", "sync_now", "sync_confirm_deletes", "sync_old_off", "sync_set"] {
            assert!(main.contains(&format!("sync::{c},")), "main.rs 처리기에 {c} 가 없다");
            assert!(build.contains(&format!("\"{c}\"")), "build.rs COMMANDS 에 {c} 가 없다");
            assert!(cap.contains(&format!("\"allow-{}\"", c.replace('_', "-"))), "tab-settings.json 에 {c} 권한이 없다");
        }
        // `sync_link`(4c)는 노트 탭만 — 다른 탭 파일과 설정 탭 파일에는 없다
        assert!(main.contains("sync::sync_link,") && build.contains("\"sync_link\""), "sync_link 가 처리기·COMMANDS 에 없다");
        let note = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities/tab-note.json")).unwrap();
        assert!(note.contains("\"allow-sync-link\""), "tab-note.json 에 sync_link 권한이 없다");
        assert!(!cap.contains("allow-sync-link"), "설정 탭이 sync_link 를 받는다 — 노트 탭만");
        for other in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities")).unwrap() {
            let p = other.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if name == "tab-settings.json" {
                continue;
            }
            let t = std::fs::read_to_string(&p).unwrap();
            // 폰은 한 웹뷰라 권한 파일 하나가 일곱 명령과 `sync_link`·`phone_sync_wake` 를 모두 받는다(조사 B1 — 어느 iframe 이 무엇을 부르는지는 `phone-ipc-shim.js` 가 가른다)
            if name == "phone.json" {
                for c in ["sync_state", "sync_connect", "sync_disconnect", "sync_now", "sync_confirm_deletes", "sync_old_off", "sync_set", "sync_link", "phone_sync_wake"] {
                    assert!(t.contains(&format!("\"allow-{}\"", c.replace('_', "-"))), "phone.json 에 {c} 권한이 없다");
                }
                continue;
            }
            let allowed = if name == "tab-note.json" { t.replace("allow-sync-link", "") } else { t.clone() };
            assert!(!allowed.contains("allow-sync-"), "{} 가 동기화 명령 권한을 받는다 — 설정 탭만(sync_link 는 노트 탭만)", p.display());
        }
    }
}
