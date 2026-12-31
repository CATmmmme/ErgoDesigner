//! ErgoDesigner 껍데기: 창 하나, 위 막대 웹뷰 하나, 탭마다 웹뷰 하나(탭 방식 A). 탭 목록은 tabs.json.
//!   ergo-designer                         보통 실행
//!   ergo-designer --bench <out.json>      스스로 시험하고 재서 결과를 남기고 끝낸다(src/bench.rs)
//!   --profile <폴더>                      (시험용) 막대·모든 탭이 쓰는 웹 자료 폴더를 이 폴더로 바꾼다. 안 주면 tabs.json 의 data_of(노트 옛 단독판 폴더).
//!                                         `--profile ""` 는 껍데기 기본 폴더(옮겨 오지 않은 새 환경 — 실측 기준)
//!   --shared-origin                       (시험용) 모든 탭을 앱 출처로 연다 — 출처로 저장소 가르기 시험의 대조(이때 다른 탭에 노트 저장소가 보여야 한다)
//!   --scope-from <폴더>                   (시험용) 노트 단독판 범위 파일을 가져올 폴더를 바꾼다(`""` 는 가져오지 않음). 안 주면 <자료 폴더>/app.odyssey.notes
//!   --pad-pdf <PDF 경로>                  (시험용) --bench 가 패드 플러그인의 숨은 인쇄 창으로 빈 문서를 PDF 로 써 본다(윈도에서만 파일이 생긴다)
//!   --pad-sym                             (시험용) --bench 가 패드 탭에서 기호 계산(solve) 한 번을 해 본다 — 실행 파일 옆 sympy-runtime/(또는 PAD_SYMPY_RUNTIME)이 있어야 통과
//!   --bench-tabs <a,b>                    (시험용) --bench 가 시험할 탭을 이 목록으로 줄인다(기준 실측의 노트+패드 두 탭 값)
//!   --pad-data <폴더>                     (시험용) 패드 플러그인의 자료 폴더 뿌리를 바꾼다(<폴더>/roaming·<폴더>/local). 안 주면 패드 단독판과 같은 폴더(%APPDATA%·%LOCALAPPDATA% 의 app.odyssey.pad) — 윈도 시험은 진짜 자료를 안 건드리려고 늘 준다
//!   --hub-data <폴더>                     (시험용) 허브 플러그인의 자료 폴더를 바꾼다(<폴더>/user·legacy·desktop — ERGOHUB_USER_DIR·LEGACY_DIR·DESKTOP_DIR). 안 주면 허브 단독판과 같은 %APPDATA%\ErgoHub — 윈도 시험은 진짜 자료를 안 건드리려고 늘 준다
//!   --vault-dir <폴더>                    (시험용) 한 볼트(R0739, src/vault.rs)를 이 폴더로 못박는다 — 설정 파일의 `vault_dir` 보다 앞서고 설정 탭에서 바꿀 수 없다. 시작 때 옛 자리 자료를 이 폴더로 복사한다(`--hub-data`·`--pad-data` 가 있으면 그 영역은 안 옮긴다)
//!   --first <탭 id>                       처음 보일 탭(시험·실측용). 안 주면 tabs.json 첫 탭. 없는 탭이면 오류로 끝난다
//!   --tray                                창을 보이지 않고 트레이에만 뜬다(윈도 시작 프로그램, src/open_key.rs). 조합키·트레이 클릭·두 번째 실행 때 보인다. 트레이 아이콘을 못 올리면 창을 보인다
//!   --tab <탭 id>                         처음 보일 탭(note|pad|hub|…, 단독판이 껍데기를 띄우며 넘기는 인자). 없는 탭이면 무시한다. 이미 켜져 있으면 창을 보이고 앞으로 가져와 그 탭을 연다(단일 실행 처리기)
//!   --theme <dark|light>                  (시험용) 껍데기 자체 화면의 테마를 이 판으로 고정한다(색 파일 `launcher.theme` 과 그 뒤 변화를 무시). 안 주면 색 파일을 따른다
//!   --bench-search                        (시험용) --bench 가 한 곳에서 찾기(R0726 3단계)를 본다 — --bench-tabs note,pad,hub,search 와 --vault·--pad-folder(축/a.odpad)·--hub-data 필요. ERGO_BENCH_SEARCH_SHOTS=<폴더> 면 끝에 화면 캡처 모드
//!   --bench-vault <볼트> [--bench-vault-promote]  (시험용) --bench 가 한 볼트(R0739)를 본다 — --bench-tabs note,pad,hub,settings 필요(--vault-dir 로 못박거나 앞 실행이 설정에 적은 볼트를 읽는다. promote = 볼트가 아직 없는 첫 실행: 노트가 연 폴더가 볼트로 올라가는지), 옛 자리(XDG_* 시험 폴더)에 지어낸 자료. ERGO_BENCH_VAULT_SHOTS=<폴더> 면 끝에 화면 캡처 모드
//!   --bench-vault-settings <seed|probe|change> [--bench-vault <볼트>]  (시험용) --bench 가 설정이 볼트로 모였는지(R0743, src/vault_settings.rs) — seed=노트·패드 탭 localStorage 에 값을 심는다 · probe=볼트 상태·칸 값·알림을 읽어 적는다 · change=칸을 바꿔 볼트 파일에 쓰이는지 본다. --bench-tabs note,pad,settings 필요
//!   --bench-links2                        (시험용) --bench 가 앱 사이 링크 2단계를 본다(노트·패드 탭의 ergo_task_new → 허브 자료 폴더에 파일, 노트 탭의 ergo_peek 허브·패드). --bench-tabs note,pad,hub 와 --hub-data 필요
//!   --bench-colors                        (시험용) --bench 가 색 파일 `launcher` 줄 연결을 본다(밝게·대표색 반영 → 줄을 고치고 초점 처리기를 불러 다시 읽는지). 색 파일 자리(`XDG_CONFIG_HOME`·`APPDATA`)가 시험 폴더(경로에 `colors-test`)여야 돈다
//!   --bench-theme-share                   (시험용) --bench 가 밝게·어둡게 공유를 본다(색 파일 `colors-test` 자리 필요 — 시작 때 어긋난 네 줄이 맞는지, 노트·패드·허브 탭이 각각 테마를 바꾸면 나머지 탭·막대·색 파일이 초점 처리기 없이 따라가는지)
//!   --bench-theme-share-ro                (시험용) 위와 같되 색 파일 폴더가 읽기 전용 — 파일에 못 써도 모든 화면이 같은 테마인지(메모리로 입힘)
//!   --bench-update <폴더>                 (시험용) --bench 가 이 폴더를 업데이트 확인 폴더로 정해 확인(새 판·깨진 판 무시·건너뜀)과 설정 탭 화면을 본다. `ERGODESIGNER_STATE_DIR` 이 시험 폴더여야 돈다
//!   --smoke-update <zip>                  (시험용) 막대가 뜬 뒤 이 zip 으로 바로 업데이트를 건다(폴더 확인을 건너뜀). 결과는 `<자리>/smoke-update.txt`. 윈도 시험판 설치 폴더에서만 동작한다(src/update.rs)
//!   --share-write <값> / --share-read <값>  --bench 가 노트 탭의 노트 저장소(IndexedDB)에 값을 쓰거나, 단독판이 남긴 값을 읽는지 본다
//!   --vault <폴더>                        --bench 가 이 폴더를 볼트로 고른 것처럼 범위에 더하고 노트 플러그인으로 읽어 본다(지어낸 볼트 시험)
//!   --vault-remembered <폴더>             위와 같되 범위에 더하지 않는다 — 단독판에서 가져온 범위(scope_import)만으로 읽히는지 본다
//!   --state-probe <set|set-max|check|quit|closeflush> <out.json>  (시험용) 마지막 상태 기억 시험(src/state_probe.rs): set = 탭 셋을 열고 창을 옮겨 놓고 끝냄, set-max = 거기에 최대화, check = 다시 켜서 되살아난 창·탭을 적고 끝냄. 자리는 `--profile` 폴더
//!   --open <경로>                         파일을 확장자로 가른 탭에서 연다(여러 번 줄 수 있다): .odpad·.mdproj → 패드 · .md → 노트 · 그 밖은 알림(src/open.rs). 파일 연결은 `"<ergo-designer.exe>" --open "%1"`. 이미 켜져 있으면 그 창이 받는다(단일 실행 처리기)
//!   --open ergo://…                       링크로 건너간다(여러 번 줄 수 있다): ergo://note/<볼트 경로>[#제목] · ergo://pad/<패드 폴더 경로>[#영역] · ergo://hub/<task|memo|meeting|schedule>/<id>(src/links.rs, R0726). 윈도 프로토콜 등록(HKCU `ergo:`)은 설치 담당 몫
//!   --pad-folder <폴더>                   (시험용) `ergo://pad/` 링크의 기준 패드 폴더를 이 폴더로 못박는다 — 설정 탭 `패드 폴더` 의 저장값(`settings.json` 의 `pad_folder`)보다 앞선다. 둘 다 없으면 패드 [링크 복사]·`ergo://pad/` 열기는 "패드 폴더 설정 뒤에 쓸 수 있어요"
//!   --bench-pad-folder <set|keep|arg> <폴더>  (시험용) --bench 가 설정 탭 `패드 폴더` 를 본다(src/bench.rs): set = [고르기]로 <폴더>를 정하고 없는 폴더는 거절 · keep = 다시 켠 뒤에도 남아 있고 [지우기]로 꺼짐 · arg = `--pad-folder` 가 저장값보다 앞섬. `ERGODESIGNER_STATE_DIR` 이 시험 폴더여야 돈다
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app_settings;
mod bench;
mod cad_plugin;
mod colors;
mod drawbom_shortcuts;
mod drawbom_switch;
mod embed;
mod embed_src;
mod file_assoc;
mod hub_extras;
mod links;
mod note_near;
mod notecard;
mod open;
mod open_key;
mod pad_docs;
mod pad_drop;
mod pad_folder;
mod palette;
mod pick;
mod prefs;
mod report;
mod scope_import;
mod search;
mod settings_rows;
mod state;
mod state_probe;
mod status;
mod sysmem;
mod taskbar_icon;
mod tabs;
mod theme_share;
mod tray;
mod update;
mod vault;
mod vault_auto;
mod vault_record;
mod vault_settings;
mod winctl;

use std::{path::PathBuf, time::Instant};
use tauri::Manager;

struct Cli {
    bench: Option<PathBuf>,
    profile: Option<PathBuf>,
    shared_origin: bool,
    scope_from: Option<PathBuf>,
    first: Option<String>,
    tab: Option<String>,
    theme: Option<String>,
    share: Option<bench::Share>,
    vault: Option<PathBuf>,
    vault_add: bool,
    bench_tabs: Option<Vec<String>>,
    pad_pdf: Option<PathBuf>,
    pad_sym: bool,
    pad_data: Option<PathBuf>,
    pad_folder: Option<PathBuf>,
    hub_data: Option<PathBuf>,
    vault_dir: Option<PathBuf>,
    smoke_update: Option<PathBuf>,
    bench_colors: bool,
    bench_theme_share: bool,
    bench_theme_share_ro: bool,
    bench_update: Option<PathBuf>,
    bench_pad_folder: Option<(String, PathBuf)>,
    bench_links2: bool,
    bench_search: bool,
    bench_vault: Option<PathBuf>,
    bench_vault_promote: bool,
    bench_vault_settings: Option<String>,
    state_probe: Option<(String, PathBuf)>,
}

fn parse_cli() -> Result<Cli, String> {
    parse_args(std::env::args().skip(1))
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let mut cli = Cli { bench: None, profile: None, shared_origin: false, scope_from: None, first: None, tab: None, theme: None, share: None, vault: None, vault_add: true, bench_tabs: None, pad_pdf: None, pad_sym: false, pad_data: None, pad_folder: None, hub_data: None, vault_dir: None, bench_search: false, bench_vault: None, bench_vault_promote: false, bench_vault_settings: None, smoke_update: None, bench_colors: false, bench_theme_share: false, bench_theme_share_ro: false, bench_update: None, bench_pad_folder: None, bench_links2: false, state_probe: None };
    let args: Vec<String> = args.into_iter().collect();
    let mut it = args.iter().cloned();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--bench" => cli.bench = Some(it.next().ok_or("--bench 뒤에 결과 파일")?.into()),
            "--first" => cli.first = Some(it.next().ok_or("--first 뒤에 탭 id")?),
            "--tab" => {
                it.next().ok_or("--tab 뒤에 탭 id")?; // 값 읽기는 아래 `tabs::tab_arg` 한 곳(두 번째 실행도 같은 함수 — 되풀이는 앞의 것, 빈 값은 없음)
            }
            "--theme" => cli.theme = Some(it.next().ok_or("--theme 뒤에 dark|light")?),
            "--share-write" => cli.share = Some(bench::Share { write: true, token: it.next().ok_or("--share-write 뒤에 값")? }),
            "--share-read" => cli.share = Some(bench::Share { write: false, token: it.next().ok_or("--share-read 뒤에 값")? }),
            "--vault" => cli.vault = Some(it.next().ok_or("--vault 뒤에 폴더")?.into()),
            "--vault-remembered" => {
                cli.vault = Some(it.next().ok_or("--vault-remembered 뒤에 폴더")?.into());
                cli.vault_add = false;
            }
            "--bench-tabs" => cli.bench_tabs = Some(it.next().ok_or("--bench-tabs 뒤에 탭 id 목록(쉼표)")?.split(',').map(str::to_owned).collect()),
            "--pad-pdf" => cli.pad_pdf = Some(it.next().ok_or("--pad-pdf 뒤에 PDF 경로")?.into()),
            "--pad-sym" => cli.pad_sym = true,
            "--pad-data" => cli.pad_data = Some(it.next().ok_or("--pad-data 뒤에 폴더")?.into()),
            "--pad-folder" => cli.pad_folder = Some(it.next().ok_or("--pad-folder 뒤에 폴더")?.into()),
            "--vault-dir" => cli.vault_dir = Some(it.next().ok_or("--vault-dir 뒤에 폴더")?.into()),
            "--hub-data" => cli.hub_data = Some(it.next().ok_or("--hub-data 뒤에 폴더")?.into()),
            "--bench-colors" => cli.bench_colors = true,
            "--bench-links2" => cli.bench_links2 = true,
            "--bench-search" => cli.bench_search = true,
            "--bench-vault" => cli.bench_vault = Some(it.next().ok_or("--bench-vault 뒤에 볼트 폴더")?.into()),
            "--bench-vault-promote" => cli.bench_vault_promote = true,
            "--bench-vault-settings" => cli.bench_vault_settings = Some(it.next().ok_or("--bench-vault-settings 뒤에 seed|probe|change")?),
            "--bench-theme-share" => cli.bench_theme_share = true,
            "--bench-theme-share-ro" => cli.bench_theme_share_ro = true,
            "--bench-pad-folder" => {
                let phase = it.next().ok_or("--bench-pad-folder 뒤에 set|keep|arg")?;
                cli.bench_pad_folder = Some((phase, it.next().ok_or("--bench-pad-folder <단계> 뒤에 시험 패드 폴더")?.into()));
            }
            "--bench-update" => cli.bench_update = Some(it.next().ok_or("--bench-update 뒤에 폴더")?.into()),
            "--smoke-update" => cli.smoke_update = Some(it.next().ok_or("--smoke-update 뒤에 zip 경로")?.into()),
            "--state-probe" => {
                let phase = it.next().ok_or("--state-probe 뒤에 set|set-max|check|quit|closeflush")?;
                cli.state_probe = Some((phase, it.next().ok_or("--state-probe <단계> 뒤에 결과 파일")?.into()));
            }
            "--profile" => cli.profile = Some(it.next().ok_or("--profile 뒤에 폴더")?.into()),
            "--shared-origin" => cli.shared_origin = true,
            "--scope-from" => cli.scope_from = Some(it.next().ok_or("--scope-from 뒤에 폴더")?.into()),
            // `--tab=<id>` 꼴도 받는다 — 아래 `tabs::tab_arg` 가 읽는다. 그 밖의 인자는 단일 실행 처리기가 받는다
            _ => {}
        }
    }
    cli.tab = tabs::tab_arg(&args); // 첫 실행·두 번째 실행이 같은 규칙으로 읽는다(결함 찾기 2회차 지적 6)
    Ok(cli)
}

/// R0726 으로 뺀 보드·뷰어의 명령줄(`board <…>`·`--board-dir`·`--dwg2dxf`). 창을 띄우거나 켜진 창에 넘기면 옛 스크립트가 '통과'로 읽으므로 시작 전에 막는다.
fn removed_arg(args: &[String]) -> Option<&str> {
    let hit = |a: &str| a == "--dwg2dxf" || a == "--board-dir" || a.starts_with("--board-dir=");
    args.first().filter(|a| *a == "board").or_else(|| args.iter().find(|a| hit(a))).map(String::as_str)
}

/// 패드 플러그인 설정. 인쇄 창도 다른 웹뷰와 같은 WebView2 추가 인자(`tabs::WEBVIEW_ARGS`)를 받는다 — 같은 자료 폴더의 웹뷰끼리 인자가 같아야 한다.
fn pad_options(data_root: Option<PathBuf>, vault_pad: Option<PathBuf>) -> ergo_pad_plugin::Options {
    ergo_pad_plugin::Options {
        scheme: Some(tabs::SHELL_SCHEME),
        web_data_dir: |app| app.state::<tabs::Shell>().data_dir(app),
        own_icons: false, // 창 아이콘은 ErgoDesigner 것
        data_root,
        vault_pad,
        save_dir: |app| app.state::<links::PadFolder>().vault_default(), // 저장 대화상자 기본 폴더 = <볼트>/패드(R0739)
        browser_args: Some(tabs::WEBVIEW_ARGS),
        ..ergo_pad_plugin::Options::new("pad/", Vec::new())
    }
}

fn main() {
    let t_main = Instant::now();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if let Some(a) = removed_arg(&argv) {
        eprintln!("보드·뷰어는 R0726 으로 디자이너에서 뺐다 — `{a}` 는 더 쓰지 않는다");
        std::process::exit(2);
    }
    let cli = parse_cli().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(64);
    });
    // 껍데기 자체 화면의 테마·대표색은 색 파일 `launcher` 줄에서(colors.rs) — 시작 때 읽은 모습이 첫 모습이다
    let color_state = colors::ColorState::default();
    // `--open <경로>`: 열 파일들. 처음 보일 탭을 정하지 않았으면 첫 파일의 탭으로 시작한다(마지막 탭이 잠깐 비치지 않게)
    let raw_args: Vec<String> = std::env::args().collect();
    let open_files = open::open_args(&raw_args, &std::env::current_dir().unwrap_or_default());
    let open_links = open::link_args(&raw_args); // `--open ergo://…`(R0726)
    let tray_start = tabs::tray_arg(&raw_args);
    let tab = cli.tab.clone().or_else(|| cli.first.is_none().then(|| open::first_tab(&open_files).or_else(|| links::first_tab(&open_links)).map(str::to_owned)).flatten());
    let shell = tabs::Shell::new(cli.profile, cli.shared_origin, cli.first, tab, colors::Look::default()).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(64);
    });
    // 허브 자료 폴더 바꾸기 — 플러그인이 읽기 전(아래 setup 보다 앞, 아직 스레드가 하나일 때)에 환경변수로 건다
    if let Some(dir) = &cli.hub_data {
        for (var, sub) in [("ERGOHUB_USER_DIR", "user"), ("ERGOHUB_LEGACY_DIR", "legacy"), ("ERGOHUB_DESKTOP_DIR", "desktop")] {
            std::env::set_var(var, dir.join(sub));
        }
    }
    // 한 볼트(R0739): 여기서는 정하기만 한다 — 옛 자리 복사·허브 자료 폴더 환경변수는 `vault::plugin()`(단일 실행 플러그인 다음, 허브·패드 앞)이 첫 실행에서만 한다
    let prepared = vault::prepare(vault::Args { forced: cli.vault_dir.clone(), hub_isolated: cli.hub_data.is_some(), pad_isolated: cli.pad_data.is_some() });
    let theme = cli.theme.clone();
    let smoke_update = cli.smoke_update.clone();
    let state_probe = cli.state_probe.clone();
    if cli.bench.is_some() || smoke_update.is_some() || state_probe.is_some() {
        theme_share::set_test_run(); // 시험 실행은 진짜(기본 자리) 색 파일을 스스로 고치지 않는다
    }
    if cli.bench_theme_share {
        theme_share::ignore_window_focus(); // 시작 맞추기만으로 허브 탭까지 맞는지 보려고 실제 창 초점 처리를 막는다(시험이 on_focus 를 직접 부른다)
    }
    let remember = cli.bench.is_none() && smoke_update.is_none(); // 시험(--bench·--smoke-update)은 마지막 상태를 읽지도 쓰지도 않는다
    let live_keys = remember && state_probe.is_none(); // 시험 실행은 전역 조합키를 잡지 않는다
    let bench = cli.bench.map(|out| bench::Opts { out, share: cli.share, vault: cli.vault, vault_add: cli.vault_add, tabs: cli.bench_tabs, pad_pdf: cli.pad_pdf, pad_sym: cli.pad_sym, hub_data: cli.hub_data.clone(), tab: cli.tab.clone(), colors: cli.bench_colors, theme_share: cli.bench_theme_share, theme_share_ro: cli.bench_theme_share_ro, update_dir: cli.bench_update.clone(), pad_folder: cli.bench_pad_folder.clone(), links2: cli.bench_links2, search: cli.bench_search, vault_check: cli.bench_vault.map(|d| (d, cli.bench_vault_promote)), vault_settings: cli.bench_vault_settings.clone() });

    // 단일 실행은 다른 플러그인보다 먼저(플러그인 문서). 두 번째 실행은 첫 창을 앞으로 가져온다.
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
        tabs::second_instance(app, &args, &cwd);
        app.state::<report::Store>().push("shell", "second_instance", serde_json::json!({ "args": args }));
    }));
    // 노트 단독판이 기억한 볼트 폴더를 처음 한 번 가져온다 — persisted-scope(아래 register)가 setup 에서 읽기 전에
    let builder = builder.plugin(scope_import::init(cli.scope_from)).register_uri_scheme_protocol(tabs::SHELL_SCHEME, tabs::serve);
    // 한 볼트로 옛 자리 자료 복사·허브 자료 폴더 지정 — 단일 실행 플러그인 다음(두 번째 실행은 여기 오기 전에 끝난다), 노트·허브·패드 플러그인 앞
    let builder = builder.plugin(vault::plugin());
    // 노트 탭의 백엔드(plugin:note·fs·dialog·http) — apps/note 의 플러그인 crate. 권한은 capabilities/tab-note.json 이 노트 탭 웹뷰에만 준다.
    let builder = ergo_note_plugin::register(builder, None);
    // 패드 탭의 백엔드(plugin:pad) — apps/pad 의 플러그인 crate. dialog 는 위 노트 쪽 것을 같이 쓴다. 화면은 `ergoshell` 체계로 내줘서 인쇄 창도 그 체계로 열고(패드 CSP),
    // 인쇄 창은 다른 웹뷰와 같은 웹 자료 폴더를 쓴다. 실행 인자로 문서 열기(.odpad 연결)는 `--open`(src/open.rs)이 `ergo_pad_plugin::open_file` 로 한다.
    let pad = pad_options(cli.pad_data.clone(), prepared.pad_vault.clone());
    // 허브 탭의 백엔드(plugin:hub) — apps/hub 의 플러그인 crate. dialog 는 노트 쪽 것을 같이 쓰고 클립보드만 더한다. 자료는 옛 허브 단독판과 같은 %APPDATA%\ErgoHub 에 그대로 두고(옮기지 않는다),
    // 창 아이콘·트레이는 ErgoDesigner 것이라 건드리지 않는다. 업데이트·다시 시작(hub:owner)은 받는 창이 없다(단독판을 걷었다 — 권한도 이 탭에 안 준다).
    // 떠 있는 창(알람 울림·바탕화면 시계·회의 창·도구 모음 새 창·탭 새 창)은 R0748 로 이 껍데기가 띄운다(`with_float`, src/hub_extras.rs) — 도구 모음·탭 새 창은 허브 탭의 단추가 여는 명령만 이 탭에 열렸다(capabilities/tab-hub.json).
    builder
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(ergo_hub_plugin::init(ergo_hub_plugin::Options::tab().with_float(hub_extras::host())))
        .plugin(ergo_pad_plugin::init(pad))
        .on_webview_event(pad_drop::on_webview_event) // 패드 탭에 끌어 놓은 팩을 한 번에 넣는다(탭은 자식 웹뷰라 창 사건이 아니라 웹뷰 사건으로 온다)
        .manage(shell)
        .manage(color_state)
        .manage(report::Store::default())
        .manage(links::PendingLinks::default())
        .manage(search::SearchWaits::default())
        .manage(links::PadFolder::new(cli.pad_folder.clone(), pad_folder::load_saved()).with_vault_default(prepared.pad_docs.clone()))
        .manage(prepared.vault)
        .invoke_handler(tauri::generate_handler![
            tabs::shell_tabs,
            tabs::shell_switch_tab,
            tabs::page_report,
            update::update_state,
            update::update_set,
            update::update_check,
            update::update_skip,
            update::update_apply,
            cad_plugin::cad_plugin_state,
            cad_plugin::cad_plugin_check,
            cad_plugin::cad_plugin_install,
            cad_plugin::cad_plugin_cancel,
            winctl::win_drag,
            winctl::win_toggle_max,
            winctl::win_minimize,
            winctl::win_close,
            links::ergo_open,
            pick::ergo_pick_start,
            links::ergo_link_of,
            links::ergo_task_new,
            links::ergo_peek,
            links::ergo_pad_recent,
            status::shell_status,
            links::ergo_open_pad_file,
            search::ergo_search,
            search::ergo_search_back,
            search::ergo_sense_doc,
            search::ergo_sense_notes,
            notecard::ergo_note_list,
            notecard::ergo_note_cards,
            notecard::ergo_note_moved,
            note_near::ergo_note_near,
            pad_folder::pad_folder_state,
            pad_folder::pad_folder_pick,
            pad_folder::pad_folder_clear,
            vault::vault_state,
            vault::vault_pick,
            vault::vault_clear,
            vault::vault_use_note,
            vault::vault_report,
            vault::vault_current,
            drawbom_switch::drawbom_import_state,
            drawbom_switch::drawbom_import_request,
            vault_settings::ergo_settings_import,
            vault_settings::ergo_settings_set,
            palette::palette_state,
            app_settings::app_settings_state,
            app_settings::app_settings_open,
            app_settings::app_setting_set,
            palette::palette_run,
            palette::palette_back,
            prefs::prefs_state,
            prefs::prefs_set,
        ])
        .setup(move |app| {
            // 밝게·어둡게 공유: 단일 실행 플러그인이 두 번째 실행을 넘기고 끝난 뒤에만(= 이 setup 에서) 색 파일의 네 테마 줄을 맞추고, 껍데기 첫 모습을 읽는다(탭이 켜지기 전 — 첫 그림부터 같게)
            vault::startup(app.handle()); // 쓰는·대기 볼트를 노트 탭의 파일 접근 범위에 더한다
            let shared = theme_share::startup(app.handle());
            let mut look = app.state::<colors::ColorState>().load();
            if let Some(t) = shared {
                look.theme = theme_share::look_name(t); // 색 파일에 못 썼어도 첫 모습부터 공유 값(막대가 잠깐 반대 테마로 비치지 않게)
            }
            app.state::<tabs::Shell>().init_look(look);
            // 마지막 상태(창·탭) — 창을 만들기 전에 읽는다(src/state.rs)
            let dir = remember.then(|| app.state::<tabs::Shell>().state_dir(app.handle())).flatten();
            app.manage(state::Persist::new(dir));
            let from_drawbom = remember && pad_folder::file_ok() && {
                // DrawBOM 자료 복사는 허브 플러그인 setup 이 이미 했다(플러그인 setup 은 이 setup 보다 먼저 돈다) — 여기서는 기억해 둔 결과만 받는다
                drawbom_switch::startup(&app.state::<state::Persist>(), &update::state_dir(), ergo_hub_plugin::startup_data())
            };
            open_key::start(app.handle(), live_keys);
            tabs::create_window(app, tray_start)?;
            theme_share::listen(app.handle()); // 노트·패드·허브 탭이 테마를 바꾸면 모든 탭·껍데기가 곧바로 따라가게(밝게·어둡게 공유)
            tray::start(app.handle()); // 트레이 아이콘은 주 스레드(setup)에서
            if tray_start && !tray::icon_up() {
                tabs::raise_main(app.handle()); // 아이콘이 없으면 숨은 창을 열 길이 조합키·두 번째 실행뿐이다
            }
            let h = app.handle().clone();
            std::thread::spawn(move || {
                if let Err(e) = tabs::start(&h) {
                    eprintln!("시작 실패: {e}");
                    if remember && state_probe.is_none() {
                        tabs::tell_start_failed(&h, &e); // 시험 실행은 누를 사람이 없다
                    }
                    h.exit(1);
                    return;
                }
                theme_share::after_start(&h); // 시작 때 색 파일에 못 쓴 것이 있으면 메모리로 같은 테마를 입힌다
                if let Some(theme) = &theme {
                    tabs::pin_theme(&h, theme);
                }
                if let Some(opts) = bench {
                    bench::run(h, opts, t_main);
                    return;
                }
                if let Some((phase, out)) = state_probe {
                    state_probe::run(h, &phase, &out);
                    return;
                }
                // 정상 시작 표식(교체 스크립트가 기다린다)·시작 확인·시험 업데이트 — 시험(--bench)은 건너뛴다
                update::mark_started(&h);
                std::thread::spawn(file_assoc::startup); // 앱 안 업데이트로 올라온 PC 에 .odboard 연결이 없으면 한 번 쓴다(판 5단계 결함 찾기 1회차 4)
                std::thread::spawn(move || {
                    if from_drawbom {
                        drawbom_shortcuts::startup(); // 아래와 같은 고정 바로 가기를 쓰므로 나란히 돌리지 않고 먼저
                    }
                    taskbar_icon::startup();
                }); // 파워셸이 도는 동안 다른 시작 일을 붙잡지 않게 따로 — exe 가 지난번과 달라졌으면 작업표시줄에 고정한 바로 가기의 아이콘을 새로 쓴다(R0737)
                open::dispatch(&h, open_files); // `--open` 으로 켠 첫 실행의 파일
                links::dispatch_all(&h, open_links); // `--open ergo://…` 로 켠 첫 실행의 링크
                if smoke_update.is_none() {
                    let u = h.clone();
                    std::thread::spawn(move || update::startup_check(&u)); // 인터넷이 느리거나 막혀도(최대 8초) 허브 부가가 기다리지 않게 따로
                    hub_extras::start(&h); // 허브 부가(알람 울림·바탕화면 시계·회의 창, R0748) — 허브 단독판이 떠 있으면 비켜 달라고 청하고 기다린 뒤 켠다. 시험 실행(--bench 등)은 위에서 이미 갈라져 여기 오지 않고, 업데이트 시험(--smoke-update)은 켜지 않는다
                }
                if let Some(zip) = &smoke_update {
                    update::smoke(&h, zip);
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("실행 실패")
        .run(|app, event| {
            // 끝낼 때 마지막 상태를 바로 쓴다(모아 쓰기를 기다리지 않는다)
            if let tauri::RunEvent::Exit = event {
                app.state::<state::Persist>().flush();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 패드 인쇄 창은 탭 웹뷰와 같은 WebView2 추가 인자를 받는다(= 패드 단독판 값)
    #[test]
    fn pad_print_window_uses_the_same_browser_args() {
        assert_eq!(pad_options(None, None).browser_args, Some(ergo_pad_plugin::WEBVIEW_ARGS));
    }

    /// R0726: 뺀 보드·뷰어 인자는 창을 띄우기 전에 거절(끝 코드 2) — 알려진 인자나 열 파일은 건드리지 않는다
    #[test]
    fn removed_board_and_viewer_args_are_caught() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(removed_arg(&v(&["board", "check", "/x"])), Some("board"));
        assert_eq!(removed_arg(&v(&["--dwg2dxf", "a.dwg", "a.dxf"])), Some("--dwg2dxf"));
        assert_eq!(removed_arg(&v(&["--tab", "pad", "--board-dir", "/b"])), Some("--board-dir"));
        assert_eq!(removed_arg(&v(&["--board-dir=/b"])), Some("--board-dir=/b"));
        assert_eq!(removed_arg(&v(&["--tab", "pad", "--open", "board"])), None);
        assert_eq!(removed_arg(&v(&["--bench", "o.json"])), None);
        assert_eq!(removed_arg(&[]), None);
    }

    fn tab_of(args: &[&str]) -> Option<String> {
        parse_args(args.iter().map(|a| (*a).to_string())).unwrap().tab
    }

    /// 지적 8: 두 번째 실행 쪽(`tabs::tab_arg`)이 받는 `--tab=<id>` 꼴을 첫 실행도 받는다
    #[test]
    fn first_launch_accepts_both_tab_forms() {
        assert_eq!(tab_of(&["--tab", "pad"]).as_deref(), Some("pad"));
        assert_eq!(tab_of(&["--tab=hub"]).as_deref(), Some("hub"));
        assert_eq!(tab_of(&["--profile", "/x", "--tab=note"]).as_deref(), Some("note"));
        assert_eq!(tab_of(&[]), None);
        // 두 쪽이 같은 인자에서 같은 탭을 읽는다
        for args in [["--tab", "pad"], ["--tab=pad", "--x"]] {
            let v: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
            assert_eq!(parse_args(v.clone()).unwrap().tab, tabs::tab_arg(&v));
        }
    }

    fn strs(args: &[&str]) -> Vec<String> {
        args.iter().map(|a| (*a).to_string()).collect()
    }

    /// 결함 찾기 2회차 지적 6: 첫 실행(`parse_args`)과 두 번째 실행(`tabs::tab_arg`)은 같은 인자에서 같은 탭을 읽는다 — 되풀이 땐 앞의 것, 빈 값은 없음(뒤의 값 있는 것을 찾는다)
    #[test]
    fn both_readers_agree_on_repeated_and_empty_tab_flags() {
        for args in [
            vec!["--tab", "pad", "--tab", "hub"],
            vec!["--tab=pad", "--tab=hub"],
            vec!["--tab", "hub", "--tab=pad"],
            vec!["--tab=hub", "--tab", "pad"],
            vec!["--tab=", "--tab", "pad"],
            vec!["--tab", "", "--tab=hub"],
            vec!["--tab=", "--open", "a.odpad"],
            vec!["--tab="],
        ] {
            let v = strs(&args);
            assert_eq!(parse_args(v.clone()).unwrap().tab, tabs::tab_arg(&v), "{args:?}");
        }
        assert_eq!(tab_of(&["--tab", "pad", "--tab", "hub"]).as_deref(), Some("pad"), "되풀이되면 앞의 것");
        assert_eq!(tab_of(&["--tab=", "--tab", "pad"]).as_deref(), Some("pad"), "빈 값은 건너뛴다");
    }

    /// `--tab=`(빈 값)은 없음이라 `--open` 이 첫 탭을 고르는 길을 막지 않는다 — 빈 `Some("")` 이 `or_else` 를 막던 것
    #[test]
    fn empty_tab_value_leaves_the_first_tab_to_open() {
        for args in [&["--tab="][..], &["--tab", ""][..]] {
            assert_eq!(tab_of(args), None, "{args:?}");
        }
        let files = [std::path::PathBuf::from("a.odpad")];
        let tab = parse_args(strs(&["--tab=", "--open", "a.odpad"])).unwrap().tab;
        assert_eq!(tab.or_else(|| open::first_tab(&files).map(str::to_owned)).as_deref(), Some("pad"));
    }
}
