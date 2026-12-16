//! 폰(안드로이드) 껍데기(R0748 1단계): 한 웹뷰(`web/phone.html`) 안에 앱마다 iframe 하나(노트·패드·허브 + 찾기) — 탭마다 웹뷰는 폰에서 안 된다(`add_child` 가 데스크톱 전용, wry 안드로이드 `set_bounds` 가 빈 함수. 조사 B1, `docs/연동.md` §21).
//! 플러그인 셋(plugin:note·pad·hub)은 데스크톱과 같은 것을 올린다. 이 파일은 데스크톱 껍데기 명령 가운데 폰이 쓰는 몫 — 앱이 `window.__ergo.invoke` 로 부르는 이름 그대로:
//! `vault_current`·`vault_report`(한 볼트 = 앱 전용 폴더 안 `vault`) · `ergo_pad_recent`(패드 빈 화면 목록) · `ergo_search`(한 곳 찾기, `phone_search.rs`) · 모양(테마·대표색) 맞추기.
//! 설정 화면(2단계)의 앱별 줄 걸러내기·값 검사는 데스크톱 `app_settings.rs` 와 같은 한 벌(`settings_rows.rs`) — `phone_settings_report`·`phone_setting_check`.
//! 데스크톱에만 있는 것(동기화·허브 알람·시계·회의창·트레이)은 폰에 없다 — 앱이 부르면 `web/phone-ipc-shim.js` 의 `__ergo.invoke` 가 '준비 중' 으로 거절하고(허용 목록·`__phone.commands` 밖), 설정 화면은 그 줄을 `phone-settings-rules.js` 가 뺀다.
//! shortcut: 볼트는 앱 전용 폴더 하나뿐이다(파일 앱의 바깥 폴더 고르기 SAF 는 plugin-dialog 가 아직 못 한다, 노트 `app_vault_dir` 와 같은 사정) — 폰 2단계.
use crate::{
    embed, pad_docs, phone_search,
    settings_rows::{clean_state, Reported},
};
use ergo_common::app_colors::{self as ac, Theme};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Listener, Manager};

pub use phone_search::VAULT_NAME;

/// 웹 쪽 결과를 logcat(`RustStdoutStderr`)에 남긴다 — 에뮬레이터 시험이 화면 대신 이 줄을 읽는다
#[tauri::command]
fn phone_report(tag: String, data: Value) {
    // 같은 웹뷰의 어느 iframe 이든 부를 수 있다(B1) — logcat 을 채우거나 가짜 줄을 심지 못하게 글자를 자르고 제어 문자를 거른다
    eprintln!("{}", crate::phone_log::line(&tag, &data.to_string()));
}

// ---- APK 자산 · 뜻 찾기 모델 ---------------------------------------------------------------------

/// APK 자산(`assets/<path>`) 하나를 통째로 읽는다 — JNI 로 `Context.getAssets()` 를 얻어 NDK AAssetManager 로 연다. 압축 자산은 여기서 풀려 나온다.
fn asset_bytes(path: &str) -> Result<Vec<u8>, String> {
    use jni::objects::JObject;
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| format!("JavaVM: {e}"))?;
    let mut env = vm.attach_current_thread().map_err(|e| format!("attach: {e}"))?;
    let context = unsafe { JObject::from_raw(ctx.context().cast()) };
    let am = env.call_method(&context, "getAssets", "()Landroid/content/res/AssetManager;", &[]).and_then(|v| v.l()).map_err(|e| format!("getAssets: {e}"))?;
    let am = env.new_global_ref(am).map_err(|e| format!("global ref: {e}"))?; // 아래 포인터가 쓰이는 동안 자바 객체를 붙들어 둔다
    let ptr = unsafe { ndk_sys::AAssetManager_fromJava(env.get_raw().cast(), am.as_obj().as_raw().cast()) };
    let ptr = std::ptr::NonNull::new(ptr).ok_or("AAssetManager_fromJava 가 null")?;
    let mgr = unsafe { ndk::asset::AssetManager::from_ptr(ptr) };
    let name = std::ffi::CString::new(path).map_err(|e| e.to_string())?;
    let mut asset = mgr.open(&name).ok_or_else(|| format!("자산 {path} 를 열지 못했어요"))?;
    asset.buffer().map(<[u8]>::to_vec).map_err(|e| format!("자산 {path} 읽기: {e}"))
}

static ENGINE: Mutex<Option<Arc<dyn embed::Encoder>>> = Mutex::new(None);

/// 뜻 찾기 모델 — 처음 부를 때 APK 자산에서 올려(크기·sha256 확인) 프로세스에 하나만 쥔다. 못 올리면 오류 글(다음에 다시 시도).
pub fn engine() -> Result<Arc<dyn embed::Encoder>, String> {
    let mut g = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = g.as_ref() {
        return Ok(e.clone());
    }
    // 못 올린 까닭은 잠깐(RETRY) 쥐고 있는다 — 질문마다 자산을 다시 읽고 해시를 셈하지 않게(APK 자산은 안 바뀌고, 메모리 부족 같은 일시 실패는 잠시 뒤 다시 시도)
    static FAILED: Mutex<Option<(std::time::Instant, String)>> = Mutex::new(None);
    const RETRY: std::time::Duration = std::time::Duration::from_secs(60);
    if let Some((at, why)) = FAILED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if at.elapsed() < RETRY {
            return Err(why.clone());
        }
    }
    let loaded = load_engine();
    match &loaded {
        Ok(enc) => *g = Some(enc.clone()),
        Err(why) => *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), why.clone())),
    }
    loaded
}

fn load_engine() -> Result<Arc<dyn embed::Encoder>, String> {
    let mut files = std::collections::HashMap::new();
    for spec in embed::manifest_files() {
        let bytes = asset_bytes(&format!("{}/{}", embed::MODEL_DIR_NAME, spec.name))?;
        files.insert(spec.name, bytes);
    }
    embed::load_model_from_files(files)
}

// ---- 한 볼트 -------------------------------------------------------------------------------------

/// 볼트 폴더 = 앱 전용 자료 폴더 안 `vault` — 노트 `app_vault_dir` 와 같은 자리(만들고 `canonicalize`)
pub fn vault_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("vault");
    std::fs::create_dir_all(&dir).map_err(|e| format!("볼트 폴더를 만들지 못했어요: {e}"))?;
    std::fs::canonicalize(&dir).map_err(|e| e.to_string())
}

/// 패드 문서 폴더 = `<볼트>/패드`(데스크톱 한 볼트와 같은 자리, `vault.rs`) — 만들지는 않는다(첫 저장 때 만든다).
/// shortcut: 표 라이브러리·서식·내 선정기·교재 진도는 데스크톱처럼 `<볼트>/.ergo/pad`(R0739 `Options::vault_pad`)에 안 두고 패드 플러그인 기본 자리(앱 전용 자료 폴더)에 둔다 —
/// `Options` 는 앱이 생기기 전에 만들어야 하는데 폰의 앱 전용 폴더 길은 앱이 있어야 알 수 있다. 볼트를 파일 앱·동기화와 나눌 폰 2단계에 `vault_pad` 를 넘긴다.
pub fn pad_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(vault_dir(app)?.join("패드"))
}

/// 노트가 시작 때 열 볼트 — 폰은 늘 앱 전용 폴더 하나. 노트 화면이 읽고 쓸 수 있게 `plugin:fs` 범위에 더한다(노트 `app_vault_dir` 가 하는 일)
#[tauri::command]
fn vault_current(app: AppHandle) -> Result<Value, String> {
    use tauri_plugin_fs::FsExt;
    let dir = vault_dir(&app)?;
    app.fs_scope().allow_directory(&dir, true).map_err(|e| format!("폴더를 열 수 있게 하지 못했어요: {e}"))?;
    Ok(json!({ "path": dir.to_string_lossy(), "name": VAULT_NAME }))
}

/// 노트가 연 볼트를 알린다 — 폰은 볼트가 하나라 알릴 일도 안내할 말도 없다
#[tauri::command]
fn vault_report() -> String {
    String::new()
}

// ---- 패드 문서 -----------------------------------------------------------------------------------

/// 패드 폴더 안 문서(`.odpad`·`.odboard`·`.mdproj`)를 최근 수정 순으로 — 데스크톱 `links::recent_pad_docs` 와 같은 훑기(`pad_docs::scan`)·같은 답 꼴 `{folder_set, docs:[{name, rel, uri, modified, kind}], total}`.
/// 폴더가 아직 없으면(첫 저장 전) 빈 목록.
pub fn recent_pad_docs(folder: &Path, limit: usize) -> Value {
    let found = pad_docs::scan(folder);
    let total = found.len();
    let docs: Vec<Value> = found
        .into_iter()
        .filter_map(|(m, path)| {
            let rel = path.strip_prefix(folder).ok()?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
            let ms = m.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let stem = path.file_stem()?.to_string_lossy().into_owned();
            let uri = format!("ergo://pad/{}", rel.split('/').map(pad_docs::enc).collect::<Vec<_>>().join("/"));
            Some(json!({ "name": stem, "uri": uri, "modified": ms, "kind": pad_docs::kind_of(&rel), "rel": rel }))
        })
        .take(limit.clamp(1, pad_docs::RECENT_MAX))
        .collect();
    json!({ "folder_set": true, "docs": docs, "total": total })
}

/// 패드 탭 빈 화면의 최근 계산서 목록(패드만 부른다)
#[tauri::command]
async fn ergo_pad_recent(app: AppHandle, limit: Option<usize>) -> Result<Value, String> {
    let dir = pad_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || recent_pad_docs(&dir, limit.unwrap_or(8))).await.map_err(|e| e.to_string())
}

/// 패드 폴더 기준 상대 경로를 열기 대기열에 올린다(데스크톱 `ergo://pad/…` 열기와 같은 길 `ergo_pad_plugin::open_at`) — 화면 전환·이벤트는 패드 iframe 이 받는다.
/// `rel` 은 폴더 안이어야 한다(`..`·절대 경로 거절). 파일이 없으면 false.
#[tauri::command]
fn phone_open_pad(app: AppHandle, rel: String, region: Option<String>, find: Option<String>) -> Result<bool, String> {
    let dir = pad_dir(&app)?;
    let path = pad_docs::inside_folder(&dir, &rel)?;
    Ok(ergo_pad_plugin::open_at(&app, &path, region.as_deref(), find.as_deref()))
}

// ---- 한 곳 찾기 ----------------------------------------------------------------------------------

#[tauri::command]
async fn ergo_search(app: AppHandle, q: String, limit: Option<usize>) -> Result<Value, String> {
    static SERIAL: std::sync::LazyLock<phone_search::Serial> = std::sync::LazyLock::new(phone_search::Serial::default);
    // 번호표는 명령이 들어온 이 자리에서 뽑는다(스레드를 빌린 뒤가 아니라) — 질문 순서가 곧 번호 순서
    let ticket = SERIAL.ticket();
    let (vault, pad) = (vault_dir(&app)?, pad_dir(&app)?);
    let q2 = q.clone();
    // 한 번에 하나만, 기다리는 사이 더 새 질문이 왔으면 건너뛴다(글자 칠 때마다 오는 요청이 쌓이지 않게)
    tauri::async_runtime::spawn_blocking(move || SERIAL.run_ticket(ticket, || phone_search::run(&vault, &pad, &q, limit, &engine)).unwrap_or_else(|| phone_search::superseded(&q2)))
        .await
        .map_err(|e| format!("찾기를 끝내지 못했어요: {e}"))
}

/// 찾기 탭을 열 때 미리 모델·뜻 색인을 데워 둔다(껍데기 웹이 부른다, 답은 없다)
#[tauri::command]
async fn phone_search_warm(app: AppHandle) -> Result<(), String> {
    let (vault, pad) = (vault_dir(&app)?, pad_dir(&app)?);
    tauri::async_runtime::spawn_blocking(move || phone_search::warm(&vault, &pad, &engine)).await.map_err(|e| e.to_string())
}

// ---- 설정 줄(앱별 설정 한 틀, R0748 폰 2단계 — 설계 연동.md §20) ----------------------------------------------

/// 설정을 알릴 수 있는 앱(데스크톱 `app_settings::APPS` 와 같다)
const SETTING_APPS: [&str; 3] = ["note", "pad", "hub"];
/// 앱 id → 마지막으로 알린 줄(걸러낸 것) — 알린 적 없는 앱·준비 전·알린 적 없는 줄·꺼진 줄에는 값이 안 닿는다
static REPORTED: Reported = Reported::new();

fn setting_app(tab: &str) -> Result<(), String> {
    if SETTING_APPS.contains(&tab) { Ok(()) } else { Err(format!("설정을 알리는 앱이 아니에요: {tab}")) }
}

/// 앱 iframe 이 `__ergoSettings()` 로 알린 줄을 거르고 쥔다 — 거른 상태(`{ready, why, notice, rows}`)를 돌려준다(껍데기 웹이 설정 화면에 건넨다)
#[tauri::command]
fn phone_settings_report(tab: String, data: Value) -> Result<Value, String> {
    setting_app(&tab)?;
    let st = clean_state(&data);
    REPORTED.put(&tab, st.clone());
    Ok(st)
}

/// 설정 화면이 보낸 값이 그 앱이 알린 줄에 맞나 — 맞으면 앱의 `__ergoSetSetting` 에 넘길 값. 껍데기는 쓰지 않는다(쓰는 일은 앱이 한다)
#[tauri::command]
fn phone_setting_check(tab: String, id: String, value: Value) -> Result<Value, String> {
    setting_app(&tab)?;
    REPORTED.check(&tab, &id, &value)
}

// ---- 모양(테마·대표색) ---------------------------------------------------------------------------

/// 색 파일(`ERGO_COLORS_DIR` = 앱 설정 폴더)에서 읽은 껍데기 모습 `{theme, vars}` — 막대·찾기 화면이 입는다(데스크톱 `colors::read_look` 와 같은 값)
#[tauri::command]
fn phone_look() -> Value {
    crate::colors::read_look().to_json()
}

/// 네 줄(노트·패드·허브·껍데기)을 같은 테마로 맞추고(어긋난 줄만 쓴다) 모든 화면에 다시 읽게 한다. 앱 설정 화면이 테마를 바꾸면 그 앱이 `ergo-theme-set` 을 보내고 여기가 받는다(데스크톱 `theme_share` 의 폰 몫).
/// 알림 payload 는 `phone-look` — `{look: 껍데기 모습, note: 노트 화면이 받는 색 값}`, 웹이 껍데기·노트 iframe 에 입힌다(패드·허브는 플러그인이 각자 알린다).
fn share_theme(app: &AppHandle, theme: Theme) {
    // 테마 바꿈이 겹쳐 오면(앱 둘이 거의 동시에 보냄) 읽고-쓰기가 섞이지 않게 한 번에 하나씩
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let Some(path) = ac::default_path() else { return };
    let file = ac::read_file_from(&path);
    let mut failed: Vec<String> = vec![];
    for a in ["note", "pad", "hub", "launcher"] {
        if file.theme_of(a) != theme {
            if let Err(e) = ac::write_theme_to(&path, a, theme) {
                eprintln!("[phone] 테마 줄 {a} 를 쓰지 못했어요: {e}");
                failed.push(a.to_string());
            }
        }
    }
    ergo_pad_plugin::brand::on_focus(app);
    ergo_hub_plugin::accent::refresh_now(app);
    let file = ac::read_file_from(&path);
    // `failed` 가 있으면 웹이 알린다(모양은 읽은 그대로 — 다음 시작 때 앱마다 줄이 어긋날 수 있다)
    let _ = app.emit("phone-look", json!({ "look": crate::colors::look_from(&file).to_json(), "note": ergo_note_plugin::note_color::colors_json(&file), "failed": failed }));
}

pub fn run() {
    // 가장 먼저 도는 작은 플러그인: 색 파일 폴더를 앱 설정 폴더로 정한다 — 패드·허브는 `ERGO_COLORS_DIR`(없으면 HOME 기준 — 안드로이드엔 없다)을 읽고, 노트는 같은 폴더를 `MOBILE_DIR` 로 쓴다.
    // 세 플러그인의 초기화가 이 값을 읽기 전에 정해져야 해서 플러그인 순서 맨 앞에 둔다.
    let env_plugin = tauri::plugin::Builder::<tauri::Wry, ()>::new("phone-env")
        .setup(|app, _| {
            // shortcut: `set_var` 는 다른 스레드가 환경변수를 읽는 중이면 위험하다(Rust 2024 에서 unsafe) — 앱 설정 폴더는 앱 핸들이 있어야 알 수 있어 앱이 생긴 뒤(런타임 스레드가 돈 뒤) 한 번만 정한다.
            // 이 값을 읽는 쪽은 아래 플러그인 setup 들(같은 스레드, 이 뒤)이고 우리가 직접 만드는 스레드는 이 뒤에 생긴다. 앱 핸들 없이 폴더를 알 길이 생기면 `run()` 맨 앞으로 옮긴다.
            if let Ok(dir) = app.path().app_config_dir() {
                let _ = std::fs::create_dir_all(&dir);
                std::env::set_var(ac::DIR_ENV, dir);
            }
            // 디자이너 동기화(R0739 4e)의 상태 폴더(`<앱 자료>/state/sync` — 서버 주소·기기 열쇠·암호문 열쇠가 든다). 볼트(`<앱 자료>/vault`) 밖이라 노트가 올리지 않고, 앱 전용 폴더라 다른 앱이 못 본다
            // 앱 데이터 폴더를 못 얻거나 상태 폴더를 못 만들면 이 변수를 걸지 않는다 — 그러면 `sync::paths()` 가 동기화 명령을 이유와 함께 거절한다(허브 core 가 `temp_dir()` 로 물러나 열쇠가 임시 폴더로 가지 않게, 결함 찾기 1회차)
            match app.path().app_data_dir().map_err(|e| e.to_string()).and_then(|dir| {
                let state = dir.join("state");
                std::fs::create_dir_all(&state).map(|_| state).map_err(|e| e.to_string())
            }) {
                Ok(state) => std::env::set_var(crate::sync::PHONE_STATE_ENV, state),
                Err(e) => eprintln!("[phone] 동기화 상태 폴더를 준비하지 못해 동기화를 끕니다: {e}"),
            }
            Ok(())
        })
        .build();
    // 노트(plugin:note·fs·dialog·http)·클립보드·허브(탭 꼴)·패드(앱 체계 — 인쇄 창은 폰에 없다) — 데스크톱과 같은 플러그인 셋
    // 노트 화면이 plugin-http 허용 범위에 더할 수 있는 서버는 디자이너 동기화에 연결한 서버 하나뿐이다(`sync::phone_origin_allowed`) — 뚫린 iframe 이 아무 https 주소나 열지 못하게(결함 찾기 2회차 높음)
    let builder = ergo_note_plugin::register(tauri::Builder::default().manage(ergo_note_plugin::SyncOriginPolicy(crate::sync::phone_origin_allowed)).plugin(env_plugin), None);
    let pad = ergo_pad_plugin::Options { save_dir: |app| pad_dir(app).ok(), saf: Some(&crate::saf::ANDROID_SAF), ..ergo_pad_plugin::Options::new("pad/", Vec::new()) };
    builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(ergo_hub_plugin::init(ergo_hub_plugin::Options::tab()))
        .plugin(ergo_pad_plugin::init(pad))
        .invoke_handler(tauri::generate_handler![phone_report, vault_current, vault_report, ergo_pad_recent, phone_open_pad, ergo_search, phone_search_warm, phone_look, phone_settings_report, phone_setting_check, crate::sync::phone_sync_wake, crate::sync::sync_state, crate::sync::sync_connect, crate::sync::sync_disconnect, crate::sync::sync_now, crate::sync::sync_confirm_deletes, crate::sync::sync_old_off, crate::sync::sync_set, crate::sync::sync_link, crate::vault_settings::ergo_settings_import, crate::vault_settings::ergo_settings_set])
        .setup(|app| {
            crate::saf::bind(app.handle()); // 파일 앱 손잡이(content:// 읽기·쓰기)가 쓸 앱 핸들
            // 창은 여기서 만든다(`create: false`, tauri.android.conf.json) — 모든 프레임에 iframe IPC 잇기 스크립트를 넣으려고(설명은 web/phone-ipc-shim.js)
            let cfg = app.config().app.windows.first().cloned().ok_or("창 설정이 없습니다")?;
            // 볼트 원본 설정(R0739 4e, 노트·패드 iframe 의 localStorage 칸을 `<볼트>/.ergo/settings/` 와 맞춘다)은 shim 다음에 — 스크립트가 shim 이 세운 `window.__ergo` 를 쓴다
            let mut win = tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?.initialization_script_for_all_frames(include_str!("../web/phone-ipc-shim.js"));
            match vault_dir(app.handle()).and_then(|v| std::fs::create_dir_all(v.join(".ergo")).map(|_| v).map_err(|e| e.to_string())) {
                Ok(v) => {
                    if let Some(s) = crate::vault_settings::phone_init_script(&v) {
                        win = win.initialization_script_for_all_frames(s);
                    }
                }
                Err(e) => eprintln!("[phone] 볼트 폴더를 준비하지 못해 설정은 옛 자리 그대로예요: {e}"),
            }
            win.build()?;
            crate::sync::start(app.handle()); // 자동 동기화(앞에 있을 때만, 5분 간격 — src/sync.rs)
            // 어느 앱이든 테마를 바꾸면(`ergo-theme-set`) 나머지 줄도 맞춘다
            let handle = app.handle().clone();
            app.listen(ergo_pad_plugin::brand::THEME_SET_EVENT, move |ev| {
                let theme = serde_json::from_str::<Value>(ev.payload()).ok().and_then(|v| v["theme"].as_str().map(str::to_owned));
                match theme.as_deref() {
                    Some("light") => share_theme(&handle, Theme::Light),
                    Some("dark") => share_theme(&handle, Theme::Dark),
                    _ => {}
                }
            });
            // 첫 찾기가 느리지 않게 모델을 미리 올린다(실패해도 첫 찾기가 다시 시도하고 까닭을 보인다)
            std::thread::spawn(|| {
                if let Err(e) = engine() {
                    eprintln!("[phone] 뜻 찾기 모델을 미리 올리지 못했어요: {e}");
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("ErgoDesigner(폰)를 시작하지 못했어요");
}
