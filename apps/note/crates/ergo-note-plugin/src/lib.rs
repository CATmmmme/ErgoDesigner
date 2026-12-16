//! ErgoNote 백엔드 플러그인(`plugin:note|…`, R0714 1단계, 사용자 2026-11-29).
//! 노트 화면(`web/`)이 Rust 에 부르는 일 — 볼트 빨리 열기·읽기·기본 앱으로 열기, `.html` 그려 보기 주소, 동기화 서버 허용, 앱 대표색·테마, 고지문 —
//! 을 한곳에 모았다. 노트 단독판 실행 파일(`src-tauri`)과 ErgoDesigner 껍데기의 노트 탭이 같은 플러그인을 싣는다.
//! 하나뿐인 것(단일 실행·트레이·창 닫기 가로채기·묶음 트레이·`.md` 열기 요청)은 여기 없다 — 단독판 실행 파일에 남는다.
//! 권한: 이 플러그인의 명령(`note:default`)은 그 권한을 받은 웹뷰만 부른다. 허용 범위가 필요한 동기화 서버 주소는 부른 웹뷰 하나에만 더한다.

pub use ergo_common::app_colors; // 앱 대표색·테마 약속 v3 — 원본은 orca-ui 공용 crate(R0714), 단독판 tray.rs 도 `ergo_note_plugin::app_colors` 로 쓴다
mod html_serve;
mod html_view;
pub mod note_color;
pub mod open_args;
mod vault_cmd;

use std::collections::HashSet;
use std::sync::Mutex;
use tauri::ipc::CapabilityBuilder;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, Url, Webview, Wry};

/// 플러그인 이름 — 웹은 `plugin:note|<명령>` 으로 부른다.
pub const NAME: &str = "note";

/// 앱 화면이 테마를 바꾸는 데 성공하면 앱 전체에 보내는 알림(`{ "app": "note", "theme": "dark"|"light" }`). 이 플러그인을 탭으로 품은 호스트(ErgoDesigner)가 들어 다른 탭에도 같은 테마를 입힌다 —
/// 단독판은 듣는 이가 없어 달라지는 것이 없다. 패드·허브 플러그인의 같은 이름 상수와 글자가 같아야 한다(호스트 시험이 대조).
pub const THEME_SET_EVENT: &str = "ergo-theme-set";

/// 색을 바꾼 뒤 호스트가 할 일(단독판: 창·트레이 아이콘 다시 칠하기). 껍데기엔 없다.
struct ColorHook(Option<fn(&AppHandle)>);

#[derive(Default)]
struct SyncAllowed(Mutex<HashSet<String>>);

/// 호스트가 동기화 서버로 허용할 주소를 좁히는 검문 — `Builder::manage` 로 올리면 `allow_sync_server` 가 허용 범위에 더하기 전에 부른다(거절하면 그 글이 오류로 간다).
/// 폰(ErgoDesigner)은 웹뷰 하나에 앱 화면이 같은 출처 iframe 으로 모두 올라 한 화면이 뚫리면 이 명령을 직접 부를 수 있어서, 디자이너 동기화에 연결한 서버 주소 하나만 통과시킨다(R0739 4e 결함 찾기 2회차).
/// 올리지 않으면(데스크톱·단독판) 지금처럼 규칙(https, 또는 이 PC 의 http)만 본다. 넘기는 `origin` 은 `scheme://host[:port]` 로 다듬은 글이다.
pub struct SyncOriginPolicy(pub fn(&AppHandle, &str) -> Result<(), String>);

/// 사용자가 넣은 동기화 서버 주소 하나만 plugin-http 허용 범위에 더한다 — 부른 웹뷰 하나에만.
/// https 는 어디든, http 는 이 PC 주소(127.0.0.1·localhost·::1)만 — sync_server.py 의 규칙과 같다.
#[tauri::command]
fn allow_sync_server(app: AppHandle, webview: Webview, state: tauri::State<SyncAllowed>, origin: String) -> Result<(), String> {
    let u = Url::parse(&origin).map_err(|e| format!("서버 주소가 올바르지 않아요: {e}"))?;
    let host = u.host_str().ok_or("서버 주소에 호스트가 없어요")?.to_string();
    let loopback = matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]");
    match u.scheme() {
        "https" => {}
        "http" if loopback => {}
        _ => return Err("동기화 서버는 https 주소(이 PC 는 http 도)만 쓸 수 있어요".into()),
    }
    let o = u.origin().ascii_serialization();
    if let Some(policy) = app.try_state::<SyncOriginPolicy>() {
        (policy.0)(&app, &o)?;
    }
    let label = webview.label().to_string();
    let mut set = state.0.lock().map_err(|_| "잠금 실패")?;
    // 웹뷰마다 따로 더한다 — 허용 범위가 부른 웹뷰 하나에만 걸리게
    let key = format!("{label}|{o}");
    if set.contains(&key) {
        return Ok(());
    }
    let id = format!("sync-server-{}", set.len() + 1);
    let cap = CapabilityBuilder::new(id).webview(label).permission_scoped("http:default", vec![serde_json::json!({ "url": format!("{o}/*") })], vec![]);
    app.add_capability(cap).map_err(|e| e.to_string())?;
    set.insert(key);
    Ok(())
}

/// 설정 '정보'의 라이선스·제3자 고지 — exe 안에 넣어 둔 글(설치 폴더·옆 파일 없이도 보이게, R0635)
#[tauri::command]
fn app_notices() -> (&'static str, &'static str) {
    (include_str!("../../../LICENSE"), include_str!("../../../THIRD_PARTY_NOTICES.txt"))
}

/// 안드로이드 첫 시험(R0688): 앱 전용 자료 폴더 안 `vault` 폴더를 볼트로 쓴다 — 저장소 권한도 폴더 고르기 대화도 필요 없는 가장 작은 길.
/// 이 폴더만 plugin-fs 범위에 더한다(고르기 대화가 데스크톱에서 하던 일). 앱을 지우면 같이 지워지고 파일 앱에서는 안 보인다.
/// shortcut: 안드로이드 폴더 고르기(SAF)는 plugin-dialog 가 아직 안 한다(FolderPickerNotImplemented) — 바깥 폴더를 볼트로 쓰는 설계는 따로
#[cfg(mobile)]
#[tauri::command]
fn app_vault_dir(app: AppHandle) -> Result<String, String> {
    use tauri_plugin_fs::FsExt;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("vault");
    std::fs::create_dir_all(&dir).map_err(|e| format!("볼트 폴더를 만들지 못했어요: {e}"))?;
    let real = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    app.fs_scope().allow_directory(&real, true).map_err(|e| format!("폴더를 열 수 있게 하지 못했어요: {e}"))?;
    Ok(real.to_string_lossy().into_owned())
}

// ---------- 앱 대표색(R0660, 사용자 2026-11-23 "사용자가 앱 내외로 이 대표컬러들을 바꿀 수 있게 해줘(배경아이콘도 같이!)") ----------
// 색은 PC 마다 한 파일(app_colors.rs 의 색 파일)에 있고 이 앱은 `note` 줄과 자기 테마 줄 `note.theme` 만 읽고 쓴다(R0697 — 다른 앱의 테마 줄은 안 본다; 자기 줄이 없으면 옛 공용 `theme=` 줄을 따른다). 웹은 명령 셋으로 값을 받아 CSS 변수·배경 아이콘에 넣는다.
// 창(작업 표시줄) 아이콘·트레이 아이콘을 칠하는 일은 호스트(단독판 실행 파일)가 `init` 에 넘긴 훅이 한다 — 런처가 트레이 주인이면 노트는 트레이를 건드리지 않는다.

/// 웹이 시작할 때·초점 때 받는 값: 일곱 색(hex)·기본색 여부·테마·`ink`(밝게의 글자·선 포인트)·견본 목록·다시 칠한 배경 아이콘 svg 글
#[tauri::command]
fn app_colors() -> serde_json::Value {
    note_color::color_path().map_or_else(|_| note_color::colors_json(&app_colors::ColorFile::default()), |p| note_color::colors_at(&p))
}

/// 설정 '테마': `"dark"` | `"light"`. 모르는 값·쓰기 실패는 오류 글(저장 안 함). 성공하면 새 값(색 파일을 한 번만 읽은 것)
#[tauri::command]
fn app_theme_set(app: AppHandle, state: tauri::State<note_color::ColorState>, theme: String) -> Result<serde_json::Value, String> {
    let path = note_color::color_path()?;
    let v = note_color::theme_set_at(&path, &theme)?;
    state.changed(app_colors::modified_of(&path)); // 방금 내가 쓴 것은 초점 때 다시 읽지 않는다
    let _ = app.emit(THEME_SET_EVENT, serde_json::json!({ "app": note_color::APP, "theme": v["theme"] })); // theme_set_at 이 통과시킨 "dark"|"light" 뿐
    Ok(v)
}

/// 설정 '대표색': `#rrggbb` 로 정하거나 null 로 기본값으로 돌아간다. 어두운 색·깨진 글자는 오류 글(저장 안 함). 성공하면 새 값
#[tauri::command]
fn app_color_set(app: AppHandle, state: tauri::State<note_color::ColorState>, hook: tauri::State<ColorHook>, hex: Option<String>) -> Result<serde_json::Value, String> {
    let path = note_color::color_path()?;
    let v = note_color::set_at(&path, hex.as_deref())?;
    state.changed(app_colors::modified_of(&path)); // 방금 내가 쓴 것은 초점 때 다시 읽지 않는다
    if let Some(f) = hook.0 {
        f(&app);
    }
    Ok(v)
}

/// 시작할 때 어둡게로 먼저 그려지지 않게(R0662 W4): 색 파일의 테마가 밝게면 문서가 그려지기 전에 data-theme 하나를 미리 붙이는 스크립트.
/// 어둡게·파일 없음이면 빈 글이다. 호스트가 노트 화면 웹뷰의 시작 스크립트로 넣는다(다른 탭에는 넣지 않는다).
pub fn theme_init_script() -> String {
    note_color::color_path().map(|p| note_color::theme_init_script(&p)).unwrap_or_default()
}

/// 웹이 아직 못 가져간 `.md` 열기 요청 경로를 모두 꺼낸다(오래된 순) — 단독판은 같은 줄을 자기 명령(`open_files_take`)으로, ErgoDesigner 노트 탭은 이 명령으로 가져간다(R0714).
#[tauri::command]
fn open_files_take(state: tauri::State<open_args::OpenQueue>) -> Vec<String> {
    state.take()
}

/// 열기 요청으로 온 파일의 윗 폴더를 볼트로 열 수 있게 plugin-fs 범위에 더한다(폴더 고르기 대화를 거치지 않은 폴더라서). 요청으로 온 파일의 윗 폴더가 아니면 거절한다.
#[tauri::command]
fn open_folder_allow(app: AppHandle, state: tauri::State<open_args::OpenQueue>, file: String, folder: String) -> Result<(), String> {
    use tauri_plugin_fs::FsExt;
    let dir = state.folder_to_allow(&file, &folder)?;
    app.fs_scope().allow_directory(&dir, true).map_err(|e| format!("폴더를 열 수 있게 하지 못했어요: {e}"))
}

/// 노트 플러그인 하나. `on_colors_set`: 대표색을 바꾼 뒤 호스트가 할 일(없으면 None).
/// 이 플러그인이 쓰는 plugin-fs·persisted-scope·dialog·http 는 [`register`] 가 같이 올린다.
pub fn init(on_colors_set: Option<fn(&AppHandle)>) -> TauriPlugin<Wry> {
    Builder::new(NAME)
        .invoke_handler(tauri::generate_handler![
            allow_sync_server,
            vault_cmd::vault_list,
            vault_cmd::vault_read_texts,
            vault_cmd::vault_open_path,
            vault_cmd::vault_media_path,
            vault_cmd::vault_sync_file,
            html_view::html_view_token,
            app_notices,
            #[cfg(mobile)]
            app_vault_dir,
            app_colors,
            app_color_set,
            app_theme_set,
            open_files_take,
            open_folder_allow
        ])
        .register_asynchronous_uri_scheme_protocol(html_view::SCHEME, html_view::handle)
        .setup(move |app, _| {
            app.manage(SyncAllowed::default());
            app.manage(open_args::OpenQueue::default()); // 단독판이 먼저 올렸으면 그대로 둔다(같은 형 — manage 는 두 번째를 무시)
            app.manage(note_color::ColorState::default());
            app.manage(html_view::HtmlViews::default());
            app.manage(ColorHook(on_colors_set));
            // 안드로이드(R0688): 색 파일(테마·대표색)을 앱 설정 폴더에 둔다 — 설정의 '테마'(어둡게·밝게)가 폰에서도 저장되게
            #[cfg(mobile)]
            if let Ok(dir) = app.path().app_config_dir() {
                if std::fs::create_dir_all(&dir).is_ok() {
                    let _ = note_color::MOBILE_DIR.set(dir);
                }
            }
            // 대표색(R0660): 시작 때 색 파일의 수정 시각을 기억한다(초점 때 바깥에서 바뀐 것만 다시 읽도록)
            if let Ok(path) = note_color::color_path() {
                app.state::<note_color::ColorState>().changed(app_colors::modified_of(&path));
            }
            Ok(())
        })
        .build()
}

/// 노트 화면이 쓰는 플러그인 다섯(plugin-fs·persisted-scope·dialog·http + 이 플러그인)을 빌더에 올린다. 순서는 원래 단독판과 같다.
pub fn register(builder: tauri::Builder<Wry>, on_colors_set: Option<fn(&AppHandle)>) -> tauri::Builder<Wry> {
    builder
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_persisted_scope::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_http::init())
        .plugin(init(on_colors_set))
}
