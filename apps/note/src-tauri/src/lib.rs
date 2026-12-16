// ErgoNote 설치형(단독판): 노트 화면(web/)을 그대로 띄우고, 화면이 부르는 Rust 일은 플러그인 crate(`ergo-note-plugin`, crates/)에 있다 —
// 볼트 명령·.html 보기·앱 대표색·동기화 서버 허용·fs·dialog·http 플러그인 등록(`ergo_note_plugin::register`). ErgoDesigner 의 노트 탭도 같은 플러그인을 싣는다(R0714).
// 여기 남는 것은 하나뿐인 일들이다: 단일 실행·트레이·창 닫기 가로채기·묶음 트레이·`.md` 열기 요청·창 상태.
// 이 파일은 라이브러리(`ergo_note_lib`) — 윈도·리눅스 실행 파일 진입점은 main.rs, 안드로이드는 `run` 이 모바일 진입점이다(R0688).
// `.md` 파일 열기 요청(런처가 파일마다 띄움)의 인자 뽑기·줄 세우기(R0672) — 플러그인 crate 로 옮겼다(ErgoDesigner 노트 탭과 같은 줄, R0714)
use ergo_note_plugin::open_args;
// 묶음 트레이 본보기 파일(ErgoLauncher client/suite_tray_client.rs 사본 — 봇 요청 보내기만 R0737 로 걷었다, R0654)
mod suite_tray_client;
// 데스크톱 트레이(묶음 트레이·끝내기 대기·대표색 아이콘)는 파일로 나눴다(슬롭 정리 10)
#[cfg(desktop)]
mod tray;
#[cfg(desktop)]
use tray::apply_color_icons;

#[cfg(desktop)]
use tauri::Emitter; // 둘째 실행·닫기 가로채기가 웹에 알리는 데만 쓴다(데스크톱 전용)
use tauri::Manager;

// ---------- `.md` 파일 열기(R0672, 사용자 2026-11-24 "노트가 MD파일들을 관리하는데 이게 무슨 일이지?") ----------
// 첫 실행 인자와 둘째 실행(단일 인스턴스 콜백) 인자의 `.md` 경로를 줄(OpenQueue)에 세우고, 둘째 실행이면 웹에 "open-files" 를 알린다.
// 웹(ui/openfiles.js)이 귀를 단 뒤 `open_files_take` 로 가져간다 — 웹이 준비되기 전에 온 경로도 줄에 남아 있다.

/// 웹이 아직 못 가져간 열기 요청 경로를 모두 꺼낸다(오래된 순)
#[tauri::command]
fn open_files_take(state: tauri::State<open_args::OpenQueue>) -> Vec<String> {
    state.take()
}

/// 열기 요청으로 온 파일의 윗 폴더를 볼트로 열 수 있게 plugin-fs 범위에 더한다(폴더 고르기 대화를 거치지 않은 폴더라서). 요청으로 온 파일의 윗 폴더가 아니면 거절한다.
#[tauri::command]
fn open_folder_allow(app: tauri::AppHandle, state: tauri::State<open_args::OpenQueue>, file: String, folder: String) -> Result<(), String> {
    use tauri_plugin_fs::FsExt;
    let dir = state.folder_to_allow(&file, &folder)?;
    app.fs_scope().allow_directory(&dir, true).map_err(|e| format!("폴더를 열 수 있게 하지 못했어요: {e}"))
}

#[cfg(desktop)]
/// 둘째 실행: 창을 앞으로 가져오고, 인자의 `.md` 경로가 있으면 줄에 세워 웹에 알린다
fn second_instance(app: &tauri::AppHandle, args: Vec<String>, cwd: String) {
    tray::show_main(app);
    if app.try_state::<open_args::OpenQueue>().is_some_and(|q| q.push_args(&args, std::path::Path::new(&cwd))) {
        let _ = app.emit_to("main", "open-files", ());
    }
}

/// 웹이 저장을 마친 뒤에만 부른다(트레이 '끝내기')
#[tauri::command]
fn app_quit(app: tauri::AppHandle) {
    app.exit(0);
}

/// 안드로이드: 창 아이콘·트레이가 없어 칠할 곳이 없다(R0688)
#[cfg(mobile)]
fn apply_color_icons(_app: &tauri::AppHandle) {}

/// 데스크톱 진입점은 main.rs, 안드로이드는 이 함수가 `mobile_entry_point` 로 불린다(R0688).
/// 트레이·단일 인스턴스·창 상태·창 닫기 가로채기는 데스크톱 전용(`cfg(desktop)`) — 안드로이드에는 창 틀·트레이가 없고 앱은 하나만 뜬다.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ErgoDesigner(통합 앱)가 켜져 있으면 단독판은 켜지 않고 그 노트 탭으로 넘긴다 — 자기 단일 인스턴스보다 먼저(R0714, 사용자 2026-11-30)
    #[cfg(desktop)]
    if ergo_common::designer::defer_to_running("note") {
        return;
    }
    let builder = tauri::Builder::default();
    // 단일 인스턴스는 다른 플러그인보다 먼저 등록한다(플러그인 문서). 두 번째 실행은 트레이로 숨은 창도 보이고 앞으로 가져온다(사용자 2026-11-10 "노트는 1개만")
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(second_instance));
    // 시작할 때 어둡게로 먼저 그려지지 않게(R0662 W4): 색 파일의 테마가 밝게면 문서가 그려지기 전에 data-theme 하나를 미리 붙인다. 어둡게·파일 없음이면 빈 글 — 뒤이어 오는 app_colors 답이 그대로 덮는다
    let builder = builder.append_invoke_initialization_script(ergo_note_plugin::theme_init_script());
    // 창 틀(decorations)은 tauri.conf.json 에서 끄고 웹 쪽 제목 줄로 그린다 — 옛 저장값(틀 켬)으로 되살리지 않게 DECORATIONS 는 빼고 기억
    #[cfg(desktop)]
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::new()
            .with_state_flags(tauri_plugin_window_state::StateFlags::all() & !tauri_plugin_window_state::StateFlags::DECORATIONS)
            .build(),
    );
    // 창 닫기(X)는 막고 웹이 저장한 뒤 숨긴다. 안드로이드에는 닫기 단추가 없다
    #[cfg(desktop)]
    let builder = builder.on_window_event(|w, e| {
        if w.label() != "main" {
            return;
        }
        match e {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = w.emit_to("main", "app-close", ());
            }
            // 숨김→보임은 포커스가 먼저 온다 — 런처 메뉴의 보임·숨김 표시를 맞춘다
            tauri::WindowEvent::Focused(on) => {
                tray::suite_set_info(w.app_handle());
                if *on {
                    tray::app_color_on_focus(w.app_handle());
                }
            }
            _ => {}
        }
    });
    // 볼트·.html 보기·앱 대표색·동기화 서버 허용·fs·dialog·http 는 플러그인 한 묶음(plugin:note|…)이다. 대표색을 바꾸면 창·트레이 아이콘을 다시 칠한다(훅).
    ergo_note_plugin::register(builder, Some(apply_color_icons))
        .manage(open_args::OpenQueue::default())
        .invoke_handler(tauri::generate_handler![
            app_quit,
            #[cfg(desktop)]
            tray::tray_tooltip,
            #[cfg(desktop)]
            tray::tray_quit_ack,
            #[cfg(desktop)]
            tray::suite_tray_refresh,
            open_files_take,
            open_folder_allow
        ])
        .setup(|app| {
            // `.md` 열기(R0672): 첫 실행 인자의 노트 파일을 줄에 세운다 — 웹이 준비되면 가져간다
            let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
            app.state::<open_args::OpenQueue>().push_args(&args, &std::env::current_dir().unwrap_or_default());
            // Loop 시험판: 창은 투명·그림자 끔(tauri.conf.json) — 둥근 모서리는 웹 쪽이 직접 그린다(web/css/loop.css).
            // 윈도 그림자를 켜면 8px 로 고정된 테두리가 따로 그려져 우리 모서리(32px)와 어긋난다(사용자 2026-11-20 "실제 창 테두리도 R값을")
            // 런처(묶음 트레이)가 있는지 먼저 보고 없을 때만 자기 아이콘을 만든다 — 있으면 올렸다 내리는 깜박임이 없다(R0654 결함 찾기 노트 7)
            #[cfg(desktop)]
            if tray::tray_action(tray::setup_suite_tray(app), false) == tray::TrayAction::Create {
                tray::setup_tray(app.handle())?;
            }
            // 대표색(R0660): 시작 때 창 아이콘을 칠한다(기본색이면 칠하지 않고 앱 기본 아이콘을 그대로 다시 넣는다 — 색을 되돌린 경우도 같은 길)
            apply_color_icons(app.handle());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("ErgoNote 를 시작하지 못했어요");
}
