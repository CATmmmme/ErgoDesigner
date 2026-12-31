//! 탭 목록(tabs.json)은 한 곳 — 탭마다 있어야 할 것(웹 페이지·권한 파일)이 있는지 빌드 때 확인하고,
//! 껍데기 명령을 앱 권한 목록(AppManifest)에 올린다. 안 올리면 모든 웹뷰(탭 포함)가 부를 수 있다.
//! 앱 탭(노트·패드·허브)의 화면은 그 저장소의 `web/` 하나가 원본이다: 플러그인 crate 의 빌드 스크립트가 그 폴더를 알려 주면(`DEP_TAURI_PLUGIN_NOTE_WEB_DIR`·`…_PAD_WEB_DIR`·`…_HUB_WEB_DIR`)
//! 여기서 `web/note/`·`web/pad/`·`web/hub/`(git 에 안 올림)로 바뀐 파일만 복사해 frontendDist 에 싣는다 — 같은 화면 코드가 단독판과 이 탭에서 같은 파일로 돈다.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// `src` 안 모든 파일을 `dst` 로 맞춘다(내용이 같으면 건드리지 않아 mtime 이 안 바뀐다 — 빌드가 매번 다시 돌지 않게). `dst` 에만 있는 파일은 지운다.
fn mirror(src: &Path, dst: &Path) {
    fn files(dir: &Path, base: &Path, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, base, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_path_buf());
            }
        }
    }
    let (mut want, mut have) = (vec![], vec![]);
    files(src, src, &mut want);
    if dst.exists() {
        files(dst, dst, &mut have);
    }
    for rel in &want {
        let (a, b) = (src.join(rel), dst.join(rel));
        if fs::read(&b).ok().is_none_or(|old| old != fs::read(&a).expect("원본 읽기")) {
            fs::create_dir_all(b.parent().unwrap()).unwrap();
            fs::copy(&a, &b).unwrap_or_else(|e| panic!("복사 {}: {e}", a.display()));
        }
    }
    for rel in have.iter().filter(|r| !want.contains(r)) {
        let _ = fs::remove_file(dst.join(rel));
    }
}

/// 껍데기 명령. 권한 이름은 allow-<명령, _ 대신 ->. 막대는 전부, 탭은 page_report 만 받는다(capabilities/ — 노트·패드·허브 탭은 `ergo_open`·`ergo_link_of` 도 받는다, R0726 · `ergo_task_new` 는 노트·패드 탭만, `ergo_peek` 는 노트 탭만 받는다 — 2단계 · `ergo_pad_recent` 는 패드 탭만·`ergo_open_pad_file` 은 노트 탭만(R0746) · `ergo_search`·`ergo_search_back` 은 찾기 탭만 받는다 — 3단계 · `ergo_sense_doc` 은 노트·패드·허브 탭, `ergo_sense_notes` 는 노트 탭만(R0747 앱 안 뜻 찾기) · 메모판 노트 카드의 `ergo_note_list`·`ergo_note_cards` 는 허브 탭만, `ergo_note_moved`·`ergo_note_near` 는 노트 탭만(2026-12-30)). win_* 는 막대(제목 줄)의 창 단추·끌기.
const COMMANDS: &[&str] = &["shell_tabs", "shell_switch_tab", "shell_status", "page_report", "win_drag", "win_toggle_max", "win_minimize", "win_close", "update_state", "update_set", "update_check", "update_skip", "update_apply", "cad_plugin_state", "cad_plugin_check", "cad_plugin_install", "cad_plugin_cancel", "ergo_open", "ergo_link_of", "ergo_task_new", "ergo_peek", "ergo_pad_recent", "ergo_open_pad_file", "ergo_search", "ergo_search_back", "ergo_sense_doc", "ergo_sense_notes", "ergo_note_list", "ergo_note_cards", "ergo_note_moved", "ergo_note_near", "pad_folder_state", "pad_folder_pick", "pad_folder_clear", "vault_state", "vault_pick", "vault_clear", "vault_use_note", "vault_report", "vault_current", "drawbom_import_state", "drawbom_import_request", "ergo_settings_import", "ergo_settings_set", "prefs_state", "prefs_set", "palette_state", "palette_run", "palette_back", "ergo_pick_start", "app_settings_state", "app_settings_open", "app_setting_set"];

fn main() {
    println!("cargo:rerun-if-changed=tabs.json");
    println!("cargo:rerun-if-changed=capabilities");
    // 앱 화면 싣기(위). 그 앱의 탭이 없으면 하지 않는다. (폴더 이름, 플러그인이 알려 주는 환경변수)
    let cfg: serde_json::Value = serde_json::from_str(&fs::read_to_string("tabs.json").expect("tabs.json")).expect("tabs.json 형식");
    let tabs_json = cfg["tabs"].as_array().expect("tabs.json 의 tabs 목록");
    for (app, var) in [("note", "DEP_TAURI_PLUGIN_NOTE_WEB_DIR"), ("pad", "DEP_TAURI_PLUGIN_PAD_WEB_DIR"), ("hub", "DEP_TAURI_PLUGIN_HUB_WEB_DIR")] {
        if tabs_json.iter().any(|t| t["page"].as_str().is_some_and(|p| p.starts_with(&format!("{app}/")))) {
            let from = std::env::var(var).unwrap_or_else(|_| panic!("{app} 플러그인이 web 폴더를 알려 주지 않음({var})"));
            println!("cargo:rerun-if-changed={from}");
            mirror(Path::new(&from), &Path::new("web").join(app));
        }
    }
    for t in tabs_json {
        let id = t["id"].as_str().expect("탭 id");
        assert!(t["title"].as_str().is_some_and(|s| !s.is_empty()), "탭 {id}: title 없음");
        let page = t["page"].as_str().map_or_else(|| format!("web/tabs/{id}.html"), |p| format!("web/{p}"));
        assert!(Path::new(&page).exists(), "탭 {id}: {page} 없음");
        let cap: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(format!("capabilities/tab-{id}.json")).unwrap_or_else(|_| panic!("탭 {id}: capabilities/tab-{id}.json 없음")),
        )
        .expect("권한 파일 형식");
        assert_eq!(cap["webviews"], serde_json::json!([format!("tab-{id}")]), "탭 {id}: 권한 파일의 webviews 는 [\"tab-{id}\"] 하나여야 한다");
        assert!(cap.get("windows").is_none(), "탭 {id}: 권한 파일에 windows 칸을 두지 않는다(창 단위 권한이 됨)");
    }
    // 원격 화면에는 IPC 권한을 주지 않는다 — 어느 capability 에도 `remote` 칸(원격 주소에 권한을 주는 칸)을 두지 않는다. 필요해지면 이 검사를 고치는 일이 곧 설계 변경이다(R0720 보드 탭 때 넣었고 R0726 에 보드를 뺀 뒤에도 남긴다 — 원격 화면은 이 앱에 없다)
    for e in fs::read_dir("capabilities").expect("capabilities") {
        let p = e.unwrap().path();
        let cap: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert!(cap.get("remote").is_none(), "{}: capability 에 remote 칸을 두지 않는다(원격 화면에 IPC 권한 금지)", p.display());
    }
    let attrs = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    tauri_build::try_build(attrs).expect("tauri-build 실패");
}
