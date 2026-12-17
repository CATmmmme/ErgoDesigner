//! ErgoHub 백엔드 플러그인(`plugin:hub|…`, R0714 1단계, 사용자 2026-11-29).
//! 허브 화면(`web/`)이 Rust 에 부르는 일 — 작업 공간·프리셋·화면 설정·도구 일곱(바로가기·도면 복사·도면 검색·BOM 비교·BOM 검사·도면 수정·할 일)·설정 창(내보내기·가져오기·저장 위치·업데이트)·
//! 할 일 동기화·앱 대표색·공통(설정 섹션·색상 라벨·열기·파일 고르기·클립보드) — 을 한곳에 모았다. 허브 단독판 실행 파일(`src-tauri`, `ergo-hub`)은 R0748(2026-12-12)로 걷었다 —
//! ErgoDesigner 껍데기의 '허브' 탭(데스크톱 껍데기·폰 껍데기)이 이 플러그인을 싣는다.
//! 하나뿐인 것(단일 실행·트레이·본 창·창 자리 기억·닫기 흐름·종료 감시)은 여기 없다 — ErgoDesigner 껍데기(`shell/`)가 맡는다.
//! 떠 있는 창 `float_*`(알람 울림·바탕화면 시계·회의 창·도구 모음/탭 새 창)는 R0748 로 여기(`float`)로 옮겼다 — 화면 주소·허브 열기는 호스트가 `Options::float` 로 정한다.
//! 권한: 이 플러그인의 명령(`hub:default`)은 그 권한을 받은 웹뷰만 부른다. 실행 파일을 바꾸는 명령(`update_*`·`conf_restart`)은 따로 묶어(`hub:owner`) 두었고 받는 창이 없다(단독판을 걷은 뒤 남은 묶음 — 걷기 후보), 떠 있는 창 명령(`float_*`)도 따로(`hub:float`) 묶는다.
//! 권한 파일(`permissions/`)은 이 폴더 `src/` 의 `#[tauri::command]` 함수 이름에서 `build.rs` 가 만든다 — 명령을 더하면 자동으로 따라온다.
//! 자료 폴더: `drawbom-core` 의 `paths`(`%APPDATA%\ErgoHub`, 시험은 `ERGOHUB_USER_DIR`)가 정한다 — 호스트 앱의 identifier 와 무관하게 옛 단독판과 같은 폴더다(옮겨 오기 없음).

pub mod accent;
use ergo_common::app_colors; // 앱 대표색·테마 약속 v3 — 원본은 orca-ui 공용 crate(R0714)
pub mod cmd;
pub mod common;
pub mod conf;
#[cfg(desktop)]
pub mod float;
pub mod link;
mod sync;
mod tools;

use std::sync::OnceLock;

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Manager, WebviewUrl, Wry};

pub use cmd::{tools_for, AppState};
pub use conf::startup_data;

/// 플러그인 이름 — 웹은 `plugin:hub|<명령>` 으로 부른다.
pub const NAME: &str = "hub";

/// 허브 화면(`web/`)에 거는 CSP — 걷은 허브 단독판 `tauri.conf.json` 의 `app.security.csp` 와 같던 글이다(R0748 로 단독판을 걷은 뒤에는 껍데기 시험 `shell/src/lib.rs` 가 폰 쪽과 대조).
/// 화면을 사용자 정의 체계로 내주는 호스트(ErgoDesigner 의 `ergoshell`)는 허브 화면 응답에 이 글을 쓴다 — 껍데기 전체 CSP 가 더 넓어서(wasm·미디어·프레임) 허브 탭에는 그만큼 풀리지 않게.
pub const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' blob: data:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; form-action 'none'";

/// 호스트가 정하는 것. 호스트는 ErgoDesigner 의 허브 탭(데스크톱 껍데기·폰 껍데기) 하나다 — 허브 단독판 실행 파일은 걷었다(R0748, 2026-12-12).
#[derive(Clone)]
pub struct Options {
    /// `update_handover` 등이 앱을 끝낼 때 부르는 곳. 껍데기는 쓰지 않는다(업데이트 명령은 탭에 열리지 않는다).
    pub exit: fn(&AppHandle),
    /// 이 호스트가 허브 자신의 할 일 동기화(`todosync_*` 명령·자동 스레드)를 돌릴지 — 껍데기(ErgoDesigner)는 `false`: 동기화는 껍데기 `shell/src/sync.rs` 가 한 엔진으로 맡고
    /// (R0739 4b), 이 플러그인의 `todosync_*` 명령은 거절한다. 허브가 설정을 바꿨음을 알리는 `settings_changed` 는 이 값과 상관없이 쓸 수 있다.
    pub sync: bool,
    /// 떠 있는 창(알람 울림·바탕화면 시계·회의 창 …, `float`)을 쓰는 호스트가 정하는 것. 없으면(안드로이드) 이 호스트에는 떠 있는 창이 없고 `float_*` 는 거절된다.
    pub float: Option<FloatHost>,
}

/// 떠 있는 창을 띄우는 호스트가 정하는 것 — 창 코드는 한 벌(`float`)이고 호스트마다 다른 곳만 여기로 받는다(R0748).
#[derive(Clone)]
pub struct FloatHost {
    /// 떠 있는 창 화면(`float/clock.html` 같은 `web/` 안 경로)의 주소 — 디자이너는 껍데기 전용 출처의 `hub/float/…`
    pub url: fn(&str) -> WebviewUrl,
    /// 허브 화면을 앞으로 낸다(시계 더블클릭·알람 [열기] …) — 디자이너는 주 창을 앞으로 + 허브 탭
    pub show_hub: fn(&AppHandle),
    /// 떠 있는 창이 쓸 WebView2 자료 폴더(`None` = 기본). 같은 프로세스의 모든 웹뷰가 같아야 한다 — 디자이너는 껍데기 웹 자료 폴더
    pub web_data_dir: fn(&AppHandle) -> Option<std::path::PathBuf>,
    /// 떠 있는 창에 줄 WebView2 추가 인자(`None` = 기본) — 같은 자료 폴더를 쓰는 웹뷰끼리 인자가 모두 같아야 한다(WebView2 규칙)
    pub browser_args: Option<&'static str>,
}

impl Options {
    /// 탭 꼴(ErgoDesigner): 앱 아이콘·실행 파일은 호스트 것. 떠 있는 창은 `with_float` 로 호스트가 켠다.
    pub fn tab() -> Self {
        Options { exit: |app| app.exit(0), sync: false, float: None }
    }

    /// 떠 있는 창을 쓰게 한다(`FloatHost`)
    pub fn with_float(mut self, float: FloatHost) -> Self {
        self.float = Some(float);
        self
    }
}

/// 자료를 준비하지 못한 까닭(탭 안에서 `app_info` 가 그대로 돌려준다). 이 실행은 허브 자리에 쓰지 않는다 — 파일이 생기면 다음 실행이 첫 복사를 건너뛴다
static STARTUP_ERROR: OnceLock<String> = OnceLock::new();

pub fn startup_error() -> Option<String> {
    STARTUP_ERROR.get().cloned()
}

/// 앱을 끝낸다 — 호스트가 넘긴 끝내는 곳(`Options::exit`)을 부른다
pub(crate) fn exit_app(app: &AppHandle) {
    (app.state::<Options>().exit)(app);
}

/// 동기화(껍데기 `shell/src/sync.rs`)가 허브 설정 파일의 섹션을 바꿨다 — 메모리의 `ui` 사본(글자 크기·배치 프리셋 …)을 파일에서 다시 읽고,
/// 허브 화면에 `hub:settings-changed` 를 보낸다(화면이 글자 크기를 다시 얹고 열린 쪽이 다시 읽게). 허브 상태가 없으면(자료 준비 실패) 알림만 보낸다.
pub fn settings_changed(app: &AppHandle) {
    if let Some(st) = app.try_state::<cmd::AppState>() {
        st.reload_ui();
    }
    accent::announce_now(app);
    let _ = tauri::Emitter::emit(app, "hub:settings-changed", ());
}

/// 허브 플러그인 하나. 자료를 준비하고(옛 자료 복사·이전) 설정·색 상태를 올린 뒤 할 일 자동 동기화를 시작한다.
/// 자료를 준비하지 못하면 상태를 올리지 않는다(빈 자리로 시작해 자료를 덮지 않게) — 화면은 `app_info` 가 돌려주는 까닭 글을 보인다.
pub fn init(options: Options) -> TauriPlugin<Wry> {
    let builder = Builder::new(NAME).invoke_handler(tools::route);
    // 떠 있는 창(`float-*`)의 움직임·닫힘 — 앱 전체 창 사건 가운데 그 창들 것만 처리한다(플러그인 틀에는 창 사건 걸이가 없어 실행 사건으로 받는다 — 닫기 막기(`prevent_close`)도 이 길로 된다)
    #[cfg(desktop)]
    let builder = builder.on_event(|app, ev| {
        if let tauri::RunEvent::WindowEvent { label, event, .. } = ev {
            float::on_window_event(app, label, event);
        }
    });
    builder
        .setup(move |app, _| {
            sync::enable(options.sync);
            app.manage(options.clone());
            // 안드로이드: 자료 폴더를 기기가 정해 준 앱 전용 폴더로 한다(`paths::set_mobile_base`) — 앱이 만들어진 뒤에야 알 수 있어 여기서 한다. 데스크톱은 환경·APPDATA 가 정한다.
            #[cfg(mobile)]
            {
                let p = app.path();
                drawbom_core::paths::set_mobile_base(p.app_data_dir()?, p.app_local_data_dir()?);
            }
            if let Err(why) = startup_data() {
                eprintln!("[ErgoHub] 자료를 준비하지 못했습니다: {why}");
                let _ = STARTUP_ERROR.set(why);
                return Ok(());
            }
            app.manage(AppState::load());
            app.manage(accent::ColorState::load());
            #[cfg(desktop)]
            if options.float.is_some() {
                app.manage(float::FloatState::default());
                float::start_ws_emitter(app.app_handle());
            }
            if options.sync {
                sync::start(app.app_handle());
            }
            Ok(())
        })
        .build()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    /// `src/` 아래 모든 .rs 의 글
    fn sources() -> Vec<(String, String)> {
        fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        let mut v = Vec::new();
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut v);
        v
    }

    /// `#[tauri::command…]` 바로 아래 함수 이름(build.rs 의 권한 목록과 같은 규칙 — 시험 코드 안 가짜 글은 제외)
    fn command_fns(text: &str) -> BTreeSet<String> {
        let body = text.split("#[cfg(test)]").next().unwrap_or(text);
        let mut out = BTreeSet::new();
        let mut lines = body.lines();
        while let Some(l) = lines.next() {
            if !l.trim_start().starts_with("#[tauri::command") {
                continue;
            }
            for l in lines.by_ref() {
                let t = l.trim_start();
                if t.starts_with("#[") || t.starts_with("///") || t.starts_with("//") {
                    continue;
                }
                let t = t.strip_prefix("pub ").unwrap_or(t);
                let t = t.strip_prefix("async ").unwrap_or(t);
                if let Some(rest) = t.strip_prefix("fn ") {
                    out.insert(rest.split('(').next().unwrap().trim().to_string());
                }
                break;
            }
        }
        out
    }

    /// 모든 `generate_handler![…]` 안의 이름(경로는 마지막 마디만)
    fn handler_names(text: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut rest = text;
        while let Some(i) = rest.find("generate_handler![") {
            let tail = &rest[i + "generate_handler![".len()..];
            let end = tail.find(']').unwrap();
            for item in tail[..end].split(',') {
                let name = item.trim().rsplit("::").next().unwrap().trim();
                if !name.is_empty() {
                    out.insert(name.to_string());
                }
            }
            rest = &tail[end..];
        }
        out
    }

    /// 명령 함수가 처리기에 빠지지 않았고(빠지면 화면이 "명령 없음"을 받는다) 처리기에 함수 없는 이름도 없다 — 권한 목록은 같은 함수 이름에서 나온다
    #[test]
    fn every_command_is_dispatched() {
        let all = sources();
        let fns: BTreeSet<String> = all.iter().flat_map(|(_, t)| command_fns(t)).collect();
        let handled: BTreeSet<String> = all.iter().flat_map(|(_, t)| handler_names(t.split("#[cfg(test)]").next().unwrap())).collect();
        assert!(fns.len() > 100, "명령 함수를 {}개만 찾았다 — 읽는 규칙이 어긋남", fns.len());
        assert_eq!(fns.difference(&handled).collect::<Vec<_>>(), Vec::<&String>::new(), "처리기에 빠진 명령");
        assert_eq!(handled.difference(&fns).collect::<Vec<_>>(), Vec::<&String>::new(), "함수 없는 처리기 이름");
    }

    /// 실행 파일을 바꾸는 명령은 `owner` 묶음에만 있고 탭이 받는 `default` 묶음에는 없다
    #[test]
    fn exe_commands_are_only_in_owner_set() {
        let toml = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("permissions/default.toml")).unwrap();
        let (default, owner) = toml.split_once("[[set]]").expect("owner 묶음");
        assert!(default.contains("\"allow-app-info\"") && default.contains("\"allow-todo-call\""));
        for exe in ["allow-update-handover", "allow-update-stage", "allow-conf-restart"] {
            assert!(owner.contains(&format!("\"{exe}\"")), "{exe} 는 owner 묶음에");
            assert!(!default.contains(&format!("\"{exe}\"")), "{exe} 가 default 묶음에 있다");
        }
    }

    /// 떠 있는 창 명령(`float_*`, R0748)은 `float` 묶음에만 있고 탭이 받는 `default` 묶음에는 없다 — 디자이너 허브 탭은 쓸 것만 하나씩 받는다
    #[test]
    fn float_commands_are_only_in_float_set() {
        let toml = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("permissions/default.toml")).unwrap();
        let (default, rest) = toml.split_once("[[set]]").expect("owner 묶음");
        let (owner, float) = rest.split_once("[[set]]").expect("float 묶음");
        assert!(!default.contains("allow-float-") && !owner.contains("allow-float-"), "float_* 가 default·owner 묶음에 있다");
        for c in ["allow-float-info", "allow-float-clock-set-on", "allow-float-meeting-open", "allow-float-actions-take", "allow-float-alarm-act"] {
            assert!(float.contains(&format!("\"{c}\"")), "{c} 는 float 묶음에");
        }
    }
}
