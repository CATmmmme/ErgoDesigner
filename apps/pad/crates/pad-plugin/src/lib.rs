//! ErgoPad 백엔드 플러그인(`plugin:pad|…`, R0714 1단계, 사용자 2026-11-29).
//! 패드 화면(`pad-app/web/`)이 Rust 에 부르는 일 — 문서 열기·편집·저장·인쇄·팩·내 선정기·표 라이브러리·서식·앱 대표색 — 을 한곳에 모았다.
//! 패드 단독판 실행 파일(`pad-desktop`)과 ErgoDesigner 껍데기의 '패드' 탭이 같은 플러그인을 싣는다.
//! 하나뿐인 것(단일 실행·트레이·창 닫기 가로채기·묶음 트레이·창에 끌어 놓기·`.odpad` 열기 요청)은 여기 없다 — 단독판 실행 파일에 남는다.
//! 권한: 이 플러그인의 명령(`pad:default`)은 그 권한을 받은 웹뷰만 부른다. 인쇄 창(`print-*`)은 `pad:allow-doc-print-ready` 하나만 받는다.
//! 자료 폴더: 앱 자료·로컬 자료 폴더를 `IDENTIFIER`(`app.odyssey.pad`)로 직접 계산한다 — 호스트 앱의 identifier 와 무관하게 옛 단독판과 같은 폴더다(옮겨 오기 없음).

use ergo_common::app_colors; // 앱 대표색·테마 약속 v3 — 원본은 orca-ui 공용 crate(R0714)
pub mod book_serve;
pub mod book_state;
pub mod books;
pub mod brand;
mod commands;
mod print;
pub mod saf;
pub mod search;

use pad_app::{CancelFlag, PackHost, PrintWaits, Shared, scenes::SceneReader, watch::{Change, Watch}};
use pad_sel::pack::PackStore;
use serde_json::{Value, json};
use std::path::PathBuf;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, Wry};

/// 플러그인 이름 — 웹은 `plugin:pad|<명령>` 으로 부른다.
pub const NAME: &str = "pad";

/// 옛 단독판 앱 식별자 — 자료 폴더 이름(`%APPDATA%\app.odyssey.pad`·`%LOCALAPPDATA%\app.odyssey.pad`)이 여기서 나온다. 단독판 `tauri.conf.json` 의 identifier 와 같아야 한다(단독판 시험이 대조).
pub const IDENTIFIER: &str = "app.odyssey.pad";

/// 호스트가 정하는 것.
#[derive(Clone)]
pub struct Options {
    /// 패드 화면 폴더(내장 화면 안) — 끝에 `/` 를 붙인다. 단독판은 `""`(화면이 뿌리), ErgoDesigner 는 `"pad/"`. 인쇄 창이 `<이 폴더>print.html` 을 연다.
    pub web_root: &'static str,
    /// 실행 인자 — 처음 `doc_take_pending` 때 여기 든 `.odpad`·`.mdproj` 하나를 연다. 단독판은 프로세스 인자 전부, ErgoDesigner 는 비운다(껍데기의 `--open` 은 [`open_file`] 로 같은 대기열에 쌓는다).
    pub launch_args: Vec<String>,
    /// 화면을 내주는 호스트의 사용자 정의 체계(`ergoshell` 등). 있으면 인쇄 창이 앱 체계가 아니라 이 체계의 주소로 열려 호스트가 그 화면에 거는 CSP 를 받는다. 단독판은 `None`(앱 체계).
    pub scheme: Option<&'static str>,
    /// 인쇄 창의 웹 자료 폴더 — 호스트의 다른 웹뷰와 같은 자료 폴더를 쓰게 한다(WebView2 는 폴더마다 브라우저 프로세스 묶음이 따로 생긴다). `None` 이면 기본 폴더.
    pub web_data_dir: fn(&AppHandle) -> Option<PathBuf>,
    /// 앱 대표색을 바꿀 때 "main" 창 아이콘(기능 `tray` 가 켜져 있으면 트레이 아이콘도)을 패드 색으로 다시 칠할지. 단독판은 `true`, 앱 아이콘이 패드 것이 아닌 호스트는 `false`.
    pub own_icons: bool,
    /// (시험용) 자료 폴더 뿌리를 바꾼다 — 있으면 앱 자료 폴더는 `<뿌리>/roaming`, 로컬 자료 폴더는 `<뿌리>/local`. 윈도는 환경 변수로 사용자 자료 폴더를 못 돌려서 진짜 자료를 건드리지 않고 시험하는 길이다. 평소는 `None`.
    pub data_root: Option<PathBuf>,
    /// (ErgoDesigner 한 볼트, R0739) 있으면 표 라이브러리·서식·내 선정기·교재 진도(`books_state.json`)를 로컬·앱 자료 폴더 대신 이 폴더(`<볼트>/.ergo/pad`) 안에 둔다 —
    /// `library/`·`templates/`·`mysel/`·`books_state.json`. 저널·팩·믿는 키는 기기 것이라 그대로 둔다. 옛 자리 자료를 옮기는 일은 호스트 몫이다. 평소·단독판은 `None`.
    pub vault_pad: Option<PathBuf>,
    /// (ErgoDesigner 한 볼트, R0739) 문서 저장 대화상자(새 문서 첫 저장·다른 이름 저장)가 처음 가리킬 폴더 — 한 볼트가 있으면 `<볼트>/패드`. `None`·없는 폴더면 대화상자가 알아서(평소·단독판).
    pub save_dir: fn(&AppHandle) -> Option<PathBuf>,
    /// 인쇄 창에 줄 WebView2 추가 인자 — 같은 자료 폴더를 쓰는 웹뷰는 인자가 모두 같아야 한다(WebView2 규칙). 단독판은 `Some(WEBVIEW_ARGS)`(창 설정과 같은 글), 호스트는 자기 웹뷰와 같은 값(없으면 `None`).
    pub browser_args: Option<&'static str>,
    /// (폰, R0748 2단계) 안드로이드 시스템 파일 창이 준 `content://` 를 읽고 쓰는 손잡이 — 열기·가져오기는 앱 폴더로 복사해 들이고, 내보내기는 만든 파일을 고른 자리에 쓴다. 없으면(데스크톱·단독판) 그 길이 없다.
    pub saf: Option<&'static dyn saf::Saf>,
}

impl Options {
    /// 단독판 꼴: 앱 체계·기본 자료 폴더.
    pub fn new(web_root: &'static str, launch_args: Vec<String>) -> Self {
        Options { web_root, launch_args, scheme: None, web_data_dir: |_| None, own_icons: true, data_root: None, vault_pad: None, save_dir: |_| None, browser_args: None, saf: None }
    }

    /// 인쇄 창이 여는 화면 주소(`print.html`). 사용자 정의 체계는 윈도에서 `http://<체계>.localhost/…`, 그 밖에서 `<체계>://localhost/…` 다(ErgoDesigner `tabs.rs` page_url 과 같은 규칙).
    pub(crate) fn print_url(&self) -> WebviewUrl {
        let page = format!("{}print.html", self.web_root);
        match self.scheme {
            None => WebviewUrl::App(page.into()),
            Some(s) => {
                let url = if cfg!(windows) { format!("http://{s}.localhost/{page}") } else { format!("{s}://localhost/{page}") };
                WebviewUrl::CustomProtocol(url.parse().expect("인쇄 화면 주소"))
            }
        }
    }
}

/// 단독판 창(`tauri.conf.json` 의 `additionalBrowserArgs`)과 인쇄 창이 WebView2 에 주는 인자(윈도 전용 — 다른 곳은 무시).
/// `--webrtc-ip-handling-policy=disable_non_proxied_udp`: 교재 틀 안 스크립트가 `RTCPeerConnection`+STUN 으로 바깥에 UDP 를 보내는 길을 막는다(CSP 에는 WebRTC 를 막는 지시어가 없다). Chrome for Testing 157 실측: 이 인자만 STUN 패킷을 0 으로 만들고 `--force-webrtc-ip-handling-policy=…` 는 혼자서는 4개가 나갔다 — WebView2(Edge)가 어느 쪽을 듣는지 몰라 둘 다 준다(모르는 인자는 무시된다).
/// `additionalBrowserArgs` 는 wry 기본값(`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`)을 덮어쓰므로 그 글을 다시 적는다. 같은 자료 폴더의 웹뷰는 인자가 같아야 해서 인쇄 창도 이 값을 쓴다(`Options::browser_args`).
pub const WEBVIEW_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --force-webrtc-ip-handling-policy=disable_non_proxied_udp --webrtc-ip-handling-policy=disable_non_proxied_udp";

/// 패드 화면(`pad-app/web/`)에 거는 CSP — 단독판 `tauri.conf.json` 의 `app.security.csp` 와 같은 글이다(단독판 시험이 대조).
/// 화면을 사용자 정의 체계로 내주는 호스트(ErgoDesigner 의 `ergoshell`)는 패드 화면 응답에 이 글을 쓴다. 호스트 앱 전체 CSP 를 넓히면 다른 탭까지 풀리기 때문이다.
/// MathLive·ProseMirror 가 인라인 style 속성을 쓰므로 `style-src-attr 'unsafe-inline'` 이 든다.
pub const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost; frame-src 'self' ergobook: http://ergobook.localhost; object-src 'none'; base-uri 'none'; form-action 'none'";

/// 첫 `doc_take_pending` 이 쓸 실행 인자.
pub(crate) struct LaunchArgs(pub Vec<String>);

/// 앱 자료 폴더(저널·화면 상태)와 로컬 자료 폴더(팩·표 라이브러리·서식·내 선정기). `app_data_dir`·`app_local_data_dir` 와 같은 규칙(`<사용자 자료 폴더>/<identifier>`)이다.
fn data_dirs(app: &AppHandle, root: Option<&std::path::Path>) -> tauri::Result<(PathBuf, PathBuf)> {
    if let Some(root) = root {
        return Ok((root.join("roaming"), root.join("local")));
    }
    let path = app.path();
    Ok((path.data_dir()?.join(IDENTIFIER), path.local_data_dir()?.join(IDENTIFIER)))
}

/// 사용자가 만든 앱 자료(표 라이브러리 `library/`·서식 `templates/`·내 선정기 `mysel/`)의 부모와 교재 진도(`books_state.json`)의 폴더 —
/// 한 볼트가 있으면(R0739) 그 안 `<볼트>/.ergo/pad`, 없으면 옛 자리(로컬 자료 폴더·앱 자료 폴더). 기기 것(저널·팩·믿는 키)은 여기 없다.
struct Homes {
    library_base: PathBuf,
    books_state: PathBuf,
}

impl Homes {
    fn of(app_data: &std::path::Path, local: &std::path::Path, vault_pad: Option<&std::path::Path>) -> Homes {
        match vault_pad {
            Some(v) => Homes { library_base: v.to_path_buf(), books_state: v.to_path_buf() },
            None => Homes { library_base: local.to_path_buf(), books_state: app_data.to_path_buf() },
        }
    }
}

#[cfg(test)]
mod homes_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_vault_takes_the_user_made_data_and_leaves_the_device_data_alone() {
        let (app, local) = (Path::new("/a/roaming"), Path::new("/a/local"));
        let old = Homes::of(app, local, None);
        assert_eq!((old.library_base.as_path(), old.books_state.as_path()), (local, app));
        let v = Path::new("/v/.ergo/pad");
        let new = Homes::of(app, local, Some(v));
        assert_eq!((new.library_base.as_path(), new.books_state.as_path()), (v, v));
    }
}

/// 앱 자료 폴더(`library/`·`templates/`·`mysel/` 의 부모) — 디자이너 동기화(R0739 4d)가 `pad/lib/` 영역의 자리로 읽는다(`library_base`)
struct LibraryBase(PathBuf);

/// 앱 자료 폴더 — 한 볼트가 있으면 `<볼트>/.ergo/pad`, 없으면 옛 자리(로컬 자료 폴더). 플러그인이 아직 안 올랐으면 None
pub fn library_base(app: &AppHandle) -> Option<PathBuf> {
    app.try_state::<LibraryBase>().map(|b| b.0.clone())
}

/// 이 파일이 지금 패드에서 '바쁨'인가 — 디자이너 동기화(R0739 4d)가 받지도 지우지도 않고 미루려고 묻는다. 계산서·프로젝트는 열려 있으면 바쁨,
/// 판(`.odboard`)은 저장 안 한 편집이 있거나 잠겼을 때만 바쁨(보드 설계서 4.3 — 늘 열려 있는 판도 다른 기기의 고침을 받게, `Docs::is_busy_path`).
/// 문서 잠금을 기다리지 않는다(`try_lock`) — 계산·저장 중이라 잠겨 있거나 잠금이 깨졌으면 바쁨으로 본다(미루는 쪽이 안전하다, 다음 맞춤에서 받는다)
pub fn is_open(app: &AppHandle, path: &std::path::Path) -> bool {
    match app.try_state::<Shared>() {
        None => false,
        Some(shared) => match shared.try_lock() {
            Ok(docs) => docs.is_busy_path(path),
            Err(_) => true,
        },
    }
}

/// 외부 참조 원본 감시(W7-11): 2초마다 `xref.watch` 를 켠 include 영역의 원본 파일 메타(수정 시각·크기)만 비교한다 `[사용자 2026-11-08]`.
/// 바뀐 것이 있으면 이벤트 `xref-changed` `{changes: [{id, region, state: "changed"|"error", message?}]}` 하나를 보낸다 — 읽기·갱신은 화면이 기존 새로고침 길로 한다.
fn spawn_xref_watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut watch = Watch::default();
        loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let Ok(sources) = app.state::<Shared>().lock().map(|docs| docs.xref_sources()) else { continue };
            watch.set(sources.into_iter().map(pad_app::XrefSource::target).collect()); // 경로 풀기는 잠금 밖에서
            let changes: Vec<Value> = watch.poll().iter().map(Change::json).collect();
            if !changes.is_empty() {
                let _ = app.emit("xref-changed", json!({ "changes": changes }));
            }
        }
    });
}

/// 패드 플러그인 하나. 상태(문서·팩·계산 취소 신호·인쇄 대기)를 올리고 자료 폴더를 정한다. 못 정하면 시작하지 않는다(저널 없이 편집하게 두지 않는다).
pub fn init(options: Options) -> TauriPlugin<Wry> {
    Builder::new(NAME)
        .register_asynchronous_uri_scheme_protocol(book_serve::SCHEME, books::handle)
        .invoke_handler(tauri::generate_handler![
            brand::app_colors,
            brand::app_color_set,
            brand::app_theme_set,
            commands::dialog_open_doc,
            commands::dialog_save_doc,
            commands::dialog_save_pdf,
            commands::dialog_pick,
            commands::doc_kind,
            commands::include_open,
            commands::doc_save_protected,
            commands::doc_kind_bin,
            commands::odsel_import,
            commands::template_list,
            commands::template_open,
            commands::library_dir_open,
            commands::mcdx_import,
            commands::mcdx_reorder_preview,
            commands::mcdx_reorder_apply,
            commands::dxf_import,
            commands::dxf_export,
            commands::image_import,
            commands::image_read,
            commands::image_put,
            commands::image_load,
            commands::mysel_list,
            commands::mysel_open,
            commands::mysel_run,
            commands::mysel_import,
            commands::mysel_attach_pdf,
            commands::mysel_export,
            commands::mysel_save,
            commands::doc_open,
            commands::project_open,
            commands::project_save,
            commands::project_close,
            commands::project_calc,
            commands::doc_new,
            commands::doc_board_check,
            commands::doc_apply,
            commands::calc_state,
            commands::calc_set_auto,
            commands::calc_now,
            commands::calc_capture,
            commands::files_sync,
            commands::files_approve_write,
            commands::csv_to_table,
            commands::doc_export,
            commands::xlsx_to_table,
            commands::table_to_xlsx,
            commands::table_to_csv,
            commands::calc_cancel,
            commands::doc_summary,
            commands::doc_trust,
            commands::ui_state_load,
            commands::ui_state_save,
            commands::selector_tools,
            commands::selector_candidates,
            commands::selector_partial,
            commands::selector_compat,
            commands::selector_workbench,
            commands::selector_preview,
            commands::selector_scene,
            commands::selector_figure,
            commands::selector_mech_info,
            commands::pack_import,
            commands::pack_list,
            commands::pack_remove,
            commands::selector_packs,
            commands::book_index,
            commands::book_state_get,
            commands::book_state_set,
            commands::book_status,
            commands::doc_latex_to_text,
            commands::doc_undo,
            commands::doc_redo,
            commands::doc_close,
            commands::doc_recover,
            commands::doc_discard,
            commands::doc_save,
            commands::doc_save_as,
            commands::doc_print_pdf,
            commands::doc_print_ready,
            commands::perf_enabled,
            commands::doc_take_pending
        ])
        .setup(move |app, _| {
            if options.saf.is_some() {
                saf::purge_all(app.app_handle()); // 폰: 지난 실행이 남긴 가져오기·내보내기 임시 칸을 비운다(끊긴 저장 창·가져오다 만 것)
            }
            let (dir, local) = data_dirs(app.app_handle(), options.data_root.as_deref())?;
            // 팩 폴더는 사용자 PC 에 쓰는 곳 `[사용자 2026-11-09 note-0366]` %LOCALAPPDATA%/<식별자>/packs, 믿는 키 목록은 그 옆 trusted_keys.json.
            let packs = PackStore::new(&local.join("packs"));
            app.manage(SceneReader::new(packs.clone()));
            let homes = Homes::of(&dir, &local, options.vault_pad.as_deref());
            // 교재 판(S2): 색인은 정상 팩에서, 진도는 앱 자료 폴더 books_state.json(한 볼트가 있으면 그 안, R0739)
            app.manage(books::Books::new(packs.clone(), homes.books_state.clone()));
            let host = PackHost::new(packs);
            let shared = Shared::default();
            let cancel = {
                let mut docs = shared.lock().map_err(|_| "문서 상태 잠금 실패")?;
                docs.set_selector(host.engine())?;
                docs.refuse_odpad_open(true); // 판 5단계: 화면에서 옛 .odpad 를 열지 않는다(읽는 길은 그대로)
                docs.set_data_dir(dir);
                // 표 라이브러리 폴더 `[AI 제안]` %LOCALAPPDATA%/<식별자>/library — 시작 때 만들지 않는다(메뉴 '라이브러리 폴더 열기' 가 만든다).
                docs.set_library_dir(pad_app::default_library_dir(&homes.library_base));
                // 서식 폴더 [AI 제안] %LOCALAPPDATA%/<식별자>/templates(만들지 않는다), 예제는 실행 파일 안(template::EXAMPLES, W8-9 X11).
                docs.set_template_dir(homes.library_base.join("templates"));
                docs.cancel_handle()
            };
            app.manage(shared);
            app.manage(PrintWaits::default());
            app.manage(commands::MyselDir(homes.library_base.join("mysel")));
            app.manage(LibraryBase(homes.library_base.clone()));
            app.manage(CancelFlag(cancel));
            app.manage(host);
            app.manage(LaunchArgs(options.launch_args.clone()));
            app.manage(options.clone());
            spawn_xref_watch(app.app_handle().clone());
            brand::start(app.app_handle());
            Ok(())
        })
        .build()
}

/// 패드 화면이 쓰는 플러그인 둘(dialog + 이 플러그인)을 빌더에 올린다. dialog 는 Rust 명령이 파일·확인 대화상자를 여는 데만 쓰고 웹뷰에는 dialog 권한이 없다.
pub fn register(builder: tauri::Builder<Wry>, options: Options) -> tauri::Builder<Wry> {
    builder.plugin(tauri_plugin_dialog::init()).plugin(init(options))
}

/// 껍데기가 받은 `.odpad`·`.mdproj` 열기 요청(ErgoDesigner `--open <경로>`, R0714)을 열기 대기열에 쌓고 패드 화면에 "새 결과 있음"을 알린다 — 단독판 둘째 실행(`second_instance`)·끌어 놓기와 같은 대기열(`queue_open`)이라
/// 화면이 아직 구독 전이어도 잃지 않는다. 없는 파일·다른 확장자면 쌓지 않고 거짓. 쌓았으면 참(껍데기는 그때 패드 탭을 보인다).
pub fn open_file(app: &AppHandle, path: &std::path::Path) -> bool {
    open_at(app, path, None, None)
}

/// `open_file` 인데 `region`(영역 id)을 주면 화면이 문서를 연 뒤 그 영역으로 굴리고 잠깐 밝힌다(ErgoDesigner `ergo://pad/…#영역` 링크, R0726 연동 1단계).
/// `find` 는 찾기 탭의 검색어(R0745) — 문서 항목에 `find` 로 실려 화면이 찾은 글을 강조한다. 패드는 자기 폴더 규칙을 모른다 — 경로는 껍데기가 패드 폴더 기준으로 풀어 절대 경로로 넘긴다.
pub fn open_at(app: &AppHandle, path: &std::path::Path, region: Option<&str>, find: Option<&str>) -> bool {
    let ext_ok = path.extension().is_some_and(|e| ["odpad", "odboard", "mdproj"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    if !ext_ok || !path.is_file() {
        return false;
    }
    let queued = app.state::<Shared>().lock().is_ok_and(|mut docs| {
        docs.queue_open_at(path, region, find);
        true
    });
    if queued {
        let _ = app.emit("doc-pending", ());
    }
    queued
}

/// 링크 카드 미리보기가 문서 잠금을 기다리며 다시 보는 간격
const PEEK_POLL: std::time::Duration = std::time::Duration::from_millis(10);

/// 잠금이 오래 막혔을 때의 오류 글(카드가 그대로 보인다)
const PEEK_BUSY: &str = "패드가 계산 중이에요 — 잠시 뒤에 다시 눌러 주세요";

/// 껍데기 `ergo_peek` 의 패드 몫: `path`(껍데기가 패드 폴더 기준으로 푼 절대 경로) 문서의 `region` 영역이 지금 보여 주는 값
/// `{found, region_found, open, text?, error?, label?, needs_open?}`. 열려 있는 문서는 화면 값을 바로, 아니면 잠금 밖에서 파일을 읽어 계산한다.
/// **전체 시간 상한은 `limit`**(잠금 기다리기 + 계산): 문서 잠금은 `try_lock` 을 되풀이하며 그 안에서만 기다리고(긴 계산이 쥐고 있으면 기다리며 굳지 않고 "계산 중" 으로 답한다),
/// 남은 시간만큼만 계산한다. 문서·저널·파일은 건드리지 않는다. 명령이 아니므로 탭 ACL 에 들어가지 않는다(호스트가 `ergo_peek` 로만 부른다).
pub async fn peek(app: &AppHandle, path: &std::path::Path, region: &str, limit: std::time::Duration) -> Result<serde_json::Value, String> {
    let (app, path, region) = (app.clone(), path.to_path_buf(), region.to_owned());
    tauri::async_runtime::spawn_blocking(move || {
        let deadline = std::time::Instant::now() + limit;
        let shared = app.state::<Shared>();
        let got = loop {
            match shared.try_lock() {
                Ok(docs) => break docs.peek(&path, &region)?,
                Err(std::sync::TryLockError::WouldBlock) => {
                    if std::time::Instant::now() >= deadline {
                        return Err(PEEK_BUSY.to_string());
                    }
                    std::thread::sleep(PEEK_POLL);
                }
                Err(std::sync::TryLockError::Poisoned(_)) => return Err("문서 상태 잠금 실패".to_string()),
            }
        };
        match got {
            pad_app::Peek::Ready(v) => Ok(v),
            pad_app::Peek::Job(job) => job.run_within(deadline.saturating_duration_since(std::time::Instant::now())),
        }
    })
    .await
    .map_err(|e| format!("미리보기 기다리기 실패: {e}"))?
}

/// 패드 화면 웹뷰의 시작 스크립트(머리띠 신뢰 설치 + 밝게를 고른 사용자의 시작 테마 한 줄). 호스트가 패드 화면 웹뷰에만 싣는다 —
/// 단독판은 모든 창(`append_invoke_initialization_script`), ErgoDesigner 는 패드 탭 웹뷰 하나(`initialization_script`).
pub fn init_scripts() -> Vec<String> {
    let mut v = vec![include_str!("../../pad-app/web/trust.js").to_owned()];
    let early = brand::early_theme_script();
    if !early.is_empty() {
        v.push(early.to_owned());
    }
    v
}

/// 호스트의 스스로 시험(`--bench`)용: 새 빈 문서의 요약으로 숨은 인쇄 창을 띄워 `path` 에 PDF 를 쓰고 파일 크기를 돌려준다.
/// 사용자 길(doc_print_pdf)과 같은 `print::export` 를 부르되 파일 대화상자로 인정받은 경로 검사는 건너뛴다 — 시험은 대화상자를 누를 수 없다. 윈도 밖에서는 인쇄 창이 그려진 뒤 "Windows 에서만" 오류가 난다.
#[doc(hidden)]
pub async fn selftest_print(app: &AppHandle, path: &std::path::Path) -> Result<u64, String> {
    let options = app.state::<Options>().inner().clone();
    let snapshot = {
        let shared = app.state::<Shared>();
        let mut docs = shared.lock().map_err(|_| "문서 상태 잠금 실패".to_string())?;
        let id = docs.new_doc()?["id"].as_str().ok_or("새 문서 id 없음")?.to_owned();
        docs.print_snapshot(&id)?
    };
    print::export(app, &options, snapshot, path).await?;
    std::fs::metadata(path).map(|m| m.len()).map_err(|e| format!("PDF 파일 없음: {e}"))
}
