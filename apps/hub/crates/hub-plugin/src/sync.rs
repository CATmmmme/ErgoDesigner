//! (R0739 4b) 껍데기(ErgoDesigner)에서는 이 모듈의 명령이 모두 거절되고 자동 스레드도 없다 — 동기화는 껍데기 `shell/src/sync.rs` 가 한 엔진으로 맡는다(`Options::sync`).
//! 단독판에서도 디자이너 동기화 설정 파일이 있으면(`todosync::designer_sync_active`) 같은 자료 폴더에서 엔진 둘이 돌지 않게 연결·맞춤을 거절하고 자동 스레드는 쉰다 — 화면은 "디자이너가 동기화해요".
//! 할 일 동기화 명령(`todosync_*`, R0688) — 규칙은 `drawbom_core::todosync`, 여기는 자료 폴더·상태 폴더를 정하고 스레드·이벤트를 잇는 얇은 층이다.
//! 화면은 `web/js/conf/p_sync.js`. 암호는 연결하는 순간 열쇠를 만들 때만 쓰고 저장하지 않는다(설계도 '할 일 동기화').
//! 자동 동기화: 시작 5초 뒤부터 60초마다(켜져 있을 때만) 한 번씩. 실패하면 간격을 두 배씩 늘려 15분까지, 성공하면 60초로 돌아간다(걸음은 core `todosync::pace`).
//! 늘어난 간격은 [지금 동기화] 성공·설정 바꿈(연결·끊기·자동 켬/끔) 때 처음 값으로 돌아가고, 앱이 다시 앞에 오면(웹 `visibilitychange` → `todosync_wake`) 기다림을 끊고 한 번 맞춘다.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use drawbom_core::todosync::pace::{Bell, Pacer, Wake};
use drawbom_core::todosync::{self as S, Env, ErrKind};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

/// 자동 동기화 스레드를 깨우는 종(앱에 하나)
static BELL: Bell = Bell::new();
/// 앞으로 돌아올 때마다 깨우는 것이 너무 잦지 않게 — 마지막 맞춤에서 이만큼 안 지났으면 깨움을 무시한다
const MIN_GAP: Duration = Duration::from_secs(10);

/// 이 프로세스가 허브 자신의 동기화를 돌리나(`Options::sync`) — 껍데기는 꺼 둔다
static ENABLED: AtomicBool = AtomicBool::new(true);

pub(crate) fn enable(on: bool) {
    ENABLED.store(on, Ordering::SeqCst);
}

const IN_SHELL: &str = "ErgoDesigner 안에서는 설정 탭의 [동기화] 에서 맞춰요(허브 자체 동기화는 쓰지 않아요).";
const BY_DESIGNER: &str = "디자이너가 이 PC 의 동기화를 맡고 있어요 — 같은 자료 폴더를 둘이 맞추지 않게 허브 자체 동기화는 쉬어요. 디자이너 설정의 [동기화] 에서 연결을 끊으면 여기서 다시 연결할 수 있어요.";

/// 허브 자체 동기화를 써도 되는가 — 껍데기 안이거나 디자이너가 맡고 있으면 거절 글
fn allowed() -> Result<(), String> {
    if !ENABLED.load(Ordering::SeqCst) {
        return Err(IN_SHELL.to_string());
    }
    if S::designer_sync_active() {
        return Err(BY_DESIGNER.to_string());
    }
    Ok(())
}

fn env() -> Env {
    S::app_env()
}

fn err(e: S::SyncError) -> String {
    e.msg
}

/// 연결 상태·마지막 결과(설정 화면)
#[tauri::command(async)]
fn todosync_status() -> Result<Value, String> {
    let st = S::status(&env()).map_err(err)?;
    let mut v = serde_json::to_value(st).unwrap_or(Value::Null);
    // 껍데기 안이거나 디자이너가 맡고 있으면 화면이 연결 양식 대신 안내만 보인다
    if let Err(why) = allowed() {
        v["designer"] = json!(true);
        v["designer_note"] = json!(why);
    }
    Ok(v)
}

/// 서버에 이 기기를 등록하고 볼트를 연다. 연결 직후 한 번 맞춘다(결과는 `last`)
#[tauri::command(async)]
fn todosync_connect(app: AppHandle, url: String, code: String, password: String, name: String) -> Result<Value, String> {
    allowed()?;
    let e = env();
    S::connect(&e, &url, &code, &password, &name).map_err(err)?;
    BELL.ring(Wake::Reset);
    let _ = S::sync_once(&e);
    let _ = app.emit("todosync:changed", ());
    todosync_status()
}

#[tauri::command(async)]
fn todosync_disconnect(app: AppHandle) -> Result<Value, String> {
    if !ENABLED.load(Ordering::SeqCst) {
        return Err(IN_SHELL.to_string()); // 디자이너가 맡은 PC 에서도 끊기는 허용한다(남은 옛 연결을 지울 수 있게) — 껍데기 안에서만 거절
    }
    S::disconnect(&env()).map_err(err)?;
    BELL.ring(Wake::Reset);
    let _ = app.emit("todosync:changed", ());
    todosync_status()
}

/// 지금 동기화 — 오류도 상태(`last`)에 남으므로 화면은 오류 글과 함께 상태를 다시 그린다
#[tauri::command(async)]
fn todosync_now(app: AppHandle) -> Result<Value, String> {
    allowed()?;
    let r = S::sync_once(&env());
    if r.is_ok() {
        BELL.ring(Wake::Reset); // 맞췄으니 실패로 늘어난 자동 간격을 처음 값으로
    }
    let _ = app.emit("todosync:changed", ());
    r.map(|rep| serde_json::to_value(rep).unwrap_or(json!({}))).map_err(err)
}

/// "지운 것이 맞아요 — 올리기": 한꺼번에 사라져 멈춘 동기화를 한 번만 건너뛰고 맞춘다(설정 화면의 단추)
#[tauri::command(async)]
fn todosync_confirm_deletes(app: AppHandle) -> Result<Value, String> {
    allowed()?;
    let r = S::confirm_deletes(&env());
    if r.is_ok() {
        BELL.ring(Wake::Reset);
    }
    let _ = app.emit("todosync:changed", ());
    r.map(|rep| serde_json::to_value(rep).unwrap_or(json!({}))).map_err(err)
}

#[tauri::command(async)]
fn todosync_set_auto(on: bool) -> Result<Value, String> {
    allowed()?;
    S::set_auto(&env(), on).map_err(err)?;
    BELL.ring(Wake::Reset);
    todosync_status()
}

/// 앱이 다시 앞에 왔다(웹 `visibilitychange`) — 자동 동기화가 켜져 있으면 기다림을 끊고 한 번 맞춘다. 닫혀 있던 동안 쌓인 다른 기기의 변경을 바로 받는다
#[tauri::command]
fn todosync_wake() {
    BELL.ring(Wake::Now);
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![todosync_status, todosync_connect, todosync_disconnect, todosync_now, todosync_confirm_deletes, todosync_set_auto, todosync_wake]
}

/// 자동 동기화 스레드 — 앱이 살아 있는 동안 하나
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(5));
        let mut pace = Pacer::default();
        loop {
            let e = env();
            let on = allowed().is_ok() && matches!(S::status(&e), Ok(st) if st.configured && st.auto);
            if on {
                match S::sync_once(&e) {
                    Ok(r) => {
                        pace.ok();
                        if r.changed() {
                            let _ = app.emit("todosync:changed", ());
                        }
                    }
                    Err(x) if x.kind == ErrKind::Busy => pace.ok(), // 사용자가 누른 동기화가 돌고 있다
                    Err(_) => {
                        pace.failed();
                        let _ = app.emit("todosync:changed", ()); // 오류 표시를 새로 그린다
                    }
                }
            } else {
                pace.ok();
            }
            let ran = Instant::now();
            // 기다린다: 간격 되돌리기는 기다림만 처음부터 다시 재고, 앞으로 돌아옴은(너무 잦지 않으면) 바로 맞추러 간다
            loop {
                match BELL.wait(pace.wait()) {
                    Wake::Timeout => break,
                    Wake::Reset => pace.reset(),
                    Wake::Now if ran.elapsed() >= MIN_GAP => break,
                    Wake::Now => {}
                }
            }
        }
    });
}
