//! 옛 MDesign 이전·저장 위치 시험 — 원본 tests/test_drawbom_core.py(MigrateTest)·test_drawbom_todo.py(이전 알림·할 일 이전)·
//! test_drawbom_shortcuts.py(MigrateTest)·test_drawbom_v1400_remove_legacy.py(회귀)·test_drawbom_v040_stage2.py(LocationTest)를 같은 입력·같은 기대값으로 옮긴 것.
//! 모든 자료는 지어낸 것이다.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tempfile::TempDir;

use super::location::{self, LocationError};
use super::*;
use crate::testutil::EnvGuard;

struct Env {
    _g: EnvGuard,
    _td: TempDir,
    user: PathBuf,
    legacy: PathBuf,
    launcher: PathBuf,
}

fn s(p: &Path) -> String {
    p.display().to_string()
}

fn env() -> Env {
    let td = tempfile::Builder::new().prefix("drawbom_mig_").tempdir().unwrap();
    let base = td.path().to_path_buf();
    let (user, legacy, launcher) = (base.join("user"), base.join("legacy_mdesign"), base.join("OfficeLauncher"));
    let g = EnvGuard::new(&[
        (paths::ENV_USER_DIR, Some(&s(&user))),
        (paths::ENV_LEGACY_DIR, Some(&s(&legacy))),
        (sc::ENV_LAUNCHER_DIR, Some(&s(&launcher))),
        (todo::ENV_DATA, None),
    ]);
    paths::reset_location_cache();
    Env { _g: g, _td: td, user, legacy, launcher }
}

const SETTINGS_INI: &str = "[설정]
EXCEL_PATH = D:/가짜/목록.xlsx
SEARCH_DIRS = D:/가짜/도면1 | D:/가짜/도면2
EXTENSIONS = .pdf
HEADER_TEXT = 도면번호
SOURCE_COL = E
WRITE_COL = K
STATUS_COL =
PATH_TYPE = folder
RECURSIVE = false
ADD_HYPERLINK = true
STRIP_PAREN = yes
SKIP_IF_FILLED = 0
OVERWRITE =
COPY_FILES = true
COPY_DIR_NAME = 모음
DUPLICATE_ACTION = rename
COPY_ALL_MATCHES = false
EXCLUDE_KEYWORDS = 폐기, 옛것
EXCLUDE_MODE = copy
Unknown_Key = 값
";

// 한글 키·라틴 접두 키·대소문자만 다른 키가 섞인 classmap
const CLASSMAP_INI: &str = "[분류폴더]
가짜분류 = D:/가짜/분류/가
ABC유닛 = D:/가짜/분류/abc대
abc유닛 = D:/가짜/분류/abc소
Xy모듈 = D:/가짜/분류/xy
빈분류 =

[설정]
WORK_DIR = D:/가짜/작업
CLASS_COL = J
PATH_COL = K
RESULT_COL =
";

fn rules() -> Value {
    json!({
        "exclude_classes": ["가짜 제외"],
        "exclude_keywords": ["폐기"],
        "bundle_skip_prefixes": ["3D"],
        "link_to_server": false,
        "max_results": 250,
        "target_root": "D:/가짜/루트1",
        "target_roots": ["D:/가짜/루트1", "D:/가짜/루트2"],
        "future_key": {"a": 1},
    })
}

fn write(p: &Path, text: &str) {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn snapshot(root: &Path) -> Vec<(String, Vec<u8>, std::time::SystemTime)> {
    fn walk(d: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>, std::time::SystemTime)>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                out.push((p.strip_prefix(base).unwrap().display().to_string(), fs::read(&p).unwrap(), fs::metadata(&p).unwrap().modified().unwrap()));
            }
        }
    }
    let mut v = vec![];
    walk(root, root, &mut v);
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

fn names(v: &[Line]) -> Vec<String> {
    v.iter().map(|l| l.name.clone()).collect()
}

fn make_legacy(e: &Env) {
    let tools = e.legacy.join("tools");
    write(&tools.join("settings.ini"), SETTINGS_INI);
    write(&tools.join("classmap.ini"), CLASSMAP_INI);
    write(&tools.join("drawing_index_rules.json"), &serde_json::to_string(&rules()).unwrap());
    write(&tools.join("drawing_search_list.json"), r#"{"schema": 9, "root": "D:/가짜", "rows": [1, 2]}"#);
}

// ════════════════════════════════════════════════════════════════════════
//  migrate (test_drawbom_core MigrateTest)
// ════════════════════════════════════════════════════════════════════════
#[test]
fn full_migration() {
    let e = env();
    make_legacy(&e);
    let before = snapshot(&e.legacy);
    assert!(needs_migration());
    let res = migrate(false);
    assert!(res.done);
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    let n = names(&res.migrated);
    for want in ["tools/settings.ini", "tools/classmap.ini", "tools/drawing_index_rules.json", "tools/drawing_search_list.json"] {
        assert!(n.contains(&want.to_string()), "{want}");
    }
    let data = settings::load(None);
    let dp = &data["drawing_path"];
    assert_eq!(dp["excel"], "D:/가짜/목록.xlsx");
    assert_eq!(dp["dirs"], json!(["D:/가짜/도면1", "D:/가짜/도면2"]));
    assert_eq!(dp["exts"], ".pdf");
    assert_eq!(dp["path_type"], "folder");
    assert_eq!(dp["recursive"], json!(false));
    assert_eq!(dp["hyperlink"], json!(true));
    assert_eq!(dp["strip_paren"], json!(true));
    assert_eq!(dp["skip_if_filled"], json!(false));
    assert_eq!(dp["overwrite_excel"], settings::defaults()["drawing_path"]["overwrite_excel"]);
    assert_eq!(dp["copy_dir"], "모음");
    assert_eq!(dp["dup_action"], "rename");
    assert_eq!(dp["excl_kws"], "폐기, 옛것");
    assert_eq!(dp["excl_mode"], "copy");
    assert_eq!(dp["status_col"], "");
    assert_eq!(dp["_extra"], json!({"Unknown_Key": "값"})); // 대소문자 보존

    let cl = &data["classify"];
    // 한글·라틴 접두 키 보존, 대소문자만 다른 두 키가 따로 남음, 빈 값 제외
    assert_eq!(cl["class_map"], json!({"가짜분류": "D:/가짜/분류/가", "ABC유닛": "D:/가짜/분류/abc대", "abc유닛": "D:/가짜/분류/abc소", "Xy모듈": "D:/가짜/분류/xy"}));
    assert_eq!((&cl["work_dir"], &cl["class_col"], &cl["path_col"], &cl["result_col"]), (&json!("D:/가짜/작업"), &json!("J"), &json!("K"), &json!("")));

    let di = &data["drawing_index"];
    for (k, v) in rules().as_object().unwrap() {
        assert_eq!(&di[k], v, "{k}");
    }
    assert_eq!(di["target_roots"], json!(["D:/가짜/루트1", "D:/가짜/루트2"]));

    let copied = e.user.join("legacy").join("drawing_search_list.json");
    assert_eq!(fs::read(&copied).unwrap(), fs::read(e.legacy.join("tools/drawing_search_list.json")).unwrap());
    assert_eq!(snapshot(&e.legacy), before); // 원본 불변

    // 표식 — 두 번째는 하지 않는다
    assert!(marker_path().is_file());
    assert!(!needs_migration());
    let again = migrate(false);
    assert!(!again.done);
    assert_eq!(again.reason, "이미 이전됨");
}

#[test]
fn marker_shape_and_order() {
    let e = env();
    make_legacy(&e);
    migrate(false);
    let raw = fs::read_to_string(marker_path()).unwrap();
    let m: Value = serde_json::from_str(&raw).unwrap();
    let keys: Vec<&String> = m.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["migrated_at", "legacy_dir", "migrated", "skipped", "errors", "steps"]);
    assert_eq!(m["legacy_dir"], s(&e.legacy));
    let steps: Vec<&String> = m["steps"].as_object().unwrap().keys().collect();
    assert_eq!(steps, ["todo", "shortcuts"]);
    assert!(raw.ends_with("}\n"));
    assert!(step_done("todo") && step_done("shortcuts"));
}

#[test]
fn no_legacy() {
    let _e = env();
    let res = migrate(false);
    assert!(!res.done);
    assert_eq!(res.reason, "옛 폴더 없음");
    assert!(!marker_path().exists());
    assert!(!paths::legacy_dir().exists());
}

#[test]
fn partial_and_errors() {
    let e = env();
    let tools = e.legacy.join("tools");
    write(&tools.join("drawing_index_rules.json"), "[1, 2]");
    write(&tools.join("settings.ini"), "키만 있고 섹션 없음\n");
    let res = migrate(false);
    assert!(res.done);
    let mut err_names = names(&res.errors);
    err_names.sort();
    assert_eq!(err_names, ["tools/drawing_index_rules.json", "tools/settings.ini"]);
    let skip = names(&res.skipped);
    assert!(skip.contains(&"tools/classmap.ini".to_string()) && skip.contains(&"tools/drawing_search_list.json".to_string()));
    assert!(marker_path().is_file());
    assert_eq!(settings::load(None), settings::defaults());
}

#[test]
fn existing_settings_kept_and_no_overwrite_copy() {
    let e = env();
    make_legacy(&e);
    settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/유지폴더"}), None).unwrap();
    let dst = e.user.join("legacy").join("drawing_search_list.json");
    write(&dst, "새것");
    let res = migrate(false);
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(settings::load(None)["bom_compare"]["last_export_dir"], "C:/가짜/유지폴더");
    assert_eq!(fs::read_to_string(&dst).unwrap(), "새것");
    assert!(names(&res.skipped).contains(&"tools/drawing_search_list.json".to_string()));
}

#[test]
fn broken_new_settings_stops() {
    let e = env();
    make_legacy(&e);
    write(&settings::settings_path().unwrap(), "{ 깨짐");
    let res = migrate(false);
    assert!(!res.done);
    assert!(!res.errors.is_empty());
    assert!(!marker_path().exists());
    assert_eq!(fs::read_to_string(settings::settings_path().unwrap()).unwrap(), "{ 깨짐");
}

/// DrawBOM_filer 가 먼저 옮긴 PC — 그 뒤 고친 규칙을 덮지 않는다(원본 `_migrate` 의 DI 표식 분기)
#[test]
fn filer_marker_keeps_current_rules() {
    let e = env();
    make_legacy(&e);
    write(&di_marker_path(), "{}");
    settings::update_section("drawing_index", &json!({"max_results": 7}), None).unwrap();
    let res = migrate(false);
    assert_eq!(settings::load(None)["drawing_index"]["max_results"], 7);
    assert!(res.skipped.iter().any(|l| l.name == "tools/drawing_index_rules.json" && l.detail.contains("이미 옮김")));
}

// ════════════════════════════════════════════════════════════════════════
//  할 일 이전 (test_drawbom_todo)
// ════════════════════════════════════════════════════════════════════════
fn legacy_todo(e: &Env, n: usize, with_board: bool, local: Option<Value>) -> Vec<String> {
    let base = e.legacy.join("data/todo");
    let mut ids = vec![];
    for i in 0..n {
        let id = format!("t2610{i:02}");
        write(&base.join("tasks").join(format!("{id}.json")), &format!(r#"{{"id": "{id}", "title": "가짜 {i}"}}"#));
        ids.push(id);
    }
    if with_board {
        write(&base.join("board.json"), r#"{"week_start": "sun", "columns": []}"#);
    }
    if let Some(l) = local {
        write(&e.legacy.join("tools/todo_local.json"), &l.to_string());
    }
    ids
}

#[test]
fn first_run_includes_todo() {
    let e = env();
    let made = legacy_todo(&e, 3, true, Some(json!({"main": {"page": "calendar", "hide_done": true, "geometry": "1x1+0+0"}})));
    let before = snapshot(&e.legacy);
    assert!(needs_migration());
    let res = migrate(false);
    assert!(res.done);
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    let n = names(&res.migrated);
    assert!(n.contains(&"data/todo/board.json".to_string()));
    for t in &made {
        assert!(n.contains(&format!("data/todo/tasks/{t}.json")), "{t}");
    }
    assert!(n.contains(&"tools/todo_local.json".to_string()));
    assert_eq!(todo::default_data_dir(), e.user.join("data/todo"));
    for t in &made {
        // 바이트 그대로
        let rel = format!("tasks/{t}.json");
        assert_eq!(fs::read(e.user.join("data/todo").join(&rel)).unwrap(), fs::read(e.legacy.join("data/todo").join(&rel)).unwrap());
    }
    assert_eq!(settings::get_section("todo", None), json!({"page": "calendar", "hide_done": true}));
    assert!(step_done("todo"));
    assert!(!needs_todo_migration());
    assert_eq!(snapshot(&e.legacy), before); // 원본 불변
}

#[test]
fn marker_without_todo_step() {
    // 첫 이전을 할 일 이전 전에 마친 PC — 표식은 있고 steps.todo 가 없다.
    let e = env();
    let made = legacy_todo(&e, 3, false, Some(json!({"main": {"page": "help", "hide_done": true}})));
    let old_marker = json!({"migrated_at": "2026-09-28T11:26:44", "legacy_dir": s(&e.legacy), "migrated": [{"name": "tools/settings.ini", "detail": "가짜"}], "skipped": [], "errors": []});
    write(&marker_path(), &old_marker.to_string());
    settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/유지폴더"}), None).unwrap();
    let before = snapshot(&e.legacy);
    assert!(!needs_migration());
    assert!(needs_todo_migration());
    let res = run_migration_if_needed().expect("할 일 이전");
    assert!(res.done);
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    let mut got = names(&res.migrated);
    got.sort();
    let mut want: Vec<String> = made.iter().map(|t| format!("data/todo/tasks/{t}.json")).collect();
    want.push("tools/todo_local.json".into());
    want.sort();
    assert_eq!(got, want);
    assert!(names(&res.skipped).contains(&"data/todo/board.json".to_string())); // 기본 보드
    assert!(!e.user.join("data/todo/board.json").exists());
    // page "help" 는 모르는 화면이라 옮기지 않음(기본 kanban), hide_done 은 옮김
    assert_eq!(settings::get_section("todo", None), json!({"page": "kanban", "hide_done": true}));
    assert_eq!(settings::get_section("bom_compare", None)["last_export_dir"], "C:/가짜/유지폴더");
    let mk: Value = serde_json::from_str(&fs::read_to_string(marker_path()).unwrap()).unwrap();
    assert_eq!(mk["migrated"], old_marker["migrated"]); // 옛 표식 내용 보존
    assert!(mk["steps"].get("todo").is_some());
    assert_eq!(mk["todo"]["migrated"].as_array().unwrap().len(), 4);
    assert!(run_migration_if_needed().is_none()); // 두 번째는 안 한다
    assert_eq!(snapshot(&e.legacy), before);
    let again = migrate_todo();
    assert_eq!((again.done, again.reason.as_str()), (false, "이미 이전됨"));
}

#[test]
fn existing_target_not_overwritten() {
    let e = env();
    let made = legacy_todo(&e, 3, false, Some(json!({"main": {"page": "calendar"}})));
    write(&marker_path(), "{}");
    let dst = e.user.join("data/todo/tasks").join(format!("{}.json", made[0]));
    write(&dst, "새것");
    let res = migrate_todo();
    assert!(res.done);
    assert_eq!(fs::read_to_string(&dst).unwrap(), "새것");
    assert!(names(&res.skipped).contains(&format!("data/todo/tasks/{}.json", made[0])));
    // 옮긴 것: 새로 복사된 할 일 둘 + todo_local.json
    assert_eq!(res.migrated.len(), 3);
}

#[test]
fn no_legacy_todo_and_broken_settings() {
    let e = env();
    write(&marker_path(), "{}");
    fs::create_dir_all(&e.legacy).unwrap();
    assert!(!needs_todo_migration()); // 옛 할 일 없음
    legacy_todo(&e, 3, true, None);
    assert!(needs_todo_migration());
    write(&settings::settings_path().unwrap(), "{ 깨짐");
    let res = migrate_todo();
    assert!(!res.done);
    assert!(!step_done("todo"));
    assert!(!e.user.join("data/todo").exists());
    assert_eq!(fs::read_to_string(settings::settings_path().unwrap()).unwrap(), "{ 깨짐");
}

// ════════════════════════════════════════════════════════════════════════
//  이전 알림 (test_drawbom_todo MigrationNoticeTest)
// ════════════════════════════════════════════════════════════════════════
fn run_once() -> (Option<MigrateResult>, Option<Notice>) {
    let res = run_migration_if_needed();
    let (data, err) = settings::load_ex(None, false).unwrap();
    let n = take_migration_notice(res.as_ref(), &data, &err, "ui");
    (res, n)
}

#[test]
fn first_run_modal_once() {
    let e = env();
    write(&e.legacy.join("tools/settings.ini"), "[설정]\nextensions = .pdf\n");
    legacy_todo(&e, 2, false, None);
    let (res, notice) = run_once();
    let res = res.unwrap();
    assert_eq!(res.kind, "full");
    assert_eq!(notice.unwrap().kind, "modal");
    assert_eq!(settings::get_section("ui", None)[NOTICE_SHOWN_KEY], json!(true));
    let (res2, notice2) = run_once(); // 두 번째 실행
    assert!(res2.is_none() && notice2.is_none());
    // 표시가 남은 뒤에는 (다시 옮길 일이 생겨도) 모달 대신 상태줄
    let again = migration_notice(Some(&res), Some(&settings::get_section("ui", None))).unwrap();
    assert_eq!(again.kind, "status");
}

#[test]
fn nothing_moved_no_modal() {
    let e = env();
    fs::create_dir_all(&e.legacy).unwrap(); // 옛 폴더는 있는데 옮길 것 없음
    let (res, notice) = run_once();
    let res = res.unwrap();
    assert!(res.done);
    assert!(res.migrated.is_empty());
    assert!(notice.is_none());
    assert!(settings::get_section("ui", None).get(NOTICE_SHOWN_KEY).is_none());
    assert!(run_once().1.is_none());
    assert!(migration_notice(None, None).is_none());
    let mut r = new_result();
    r.errors.push(Line { name: "x".into(), detail: "막힘".into() });
    assert_eq!(migration_notice(Some(&r), None).unwrap().kind, "status");
}

#[test]
fn todo_only_status_line() {
    let e = env();
    write(&marker_path(), &json!({"migrated": []}).to_string());
    legacy_todo(&e, 3, false, None);
    let (res, notice) = run_once();
    assert_eq!(res.unwrap().kind, "todo");
    let n = notice.unwrap();
    assert_eq!((n.kind.as_str(), n.level.as_str()), ("status", "ok"));
    assert!(n.text.contains("할 일 3건"), "{}", n.text);
    assert!(settings::get_section("ui", None).get(NOTICE_SHOWN_KEY).is_none());
    assert_eq!(run_once(), (None, None));
}

#[test]
fn broken_settings_not_overwritten_by_notice() {
    let e = env();
    fs::create_dir_all(&e.user).unwrap();
    let mut res = new_result();
    res.done = true;
    res.migrated.push(Line { name: "a".into(), detail: String::new() });
    write(&settings::settings_path().unwrap(), "{ 깨짐");
    let (data, err) = settings::load_ex(None, false).unwrap();
    assert_eq!(take_migration_notice(Some(&res), &data, &err, "ui").unwrap().kind, "modal");
    assert_eq!(fs::read_to_string(settings::settings_path().unwrap()).unwrap(), "{ 깨짐");
}

#[test]
fn format_result_text() {
    let e = env();
    let mut r = new_result();
    r.legacy_dir = s(&e.legacy);
    r.done = true;
    r.migrated = (0..14).map(|i| Line { name: format!("n{i}"), detail: if i == 0 { "상세".into() } else { String::new() } }).collect();
    let (kind, text) = format_migration_result(&r);
    assert_eq!(kind, "ok");
    assert!(text.starts_with("옛 MDesign 설정을 ErgoHub 로 옮겼습니다.\n옛 폴더: "), "{text}");
    assert!(text.contains("옮김 14건\n  - n0 : 상세\n  - n1\n"));
    assert!(text.contains("  … 외 2건"));
    assert!(text.ends_with("옛 파일은 고치거나 지우지 않았습니다."));
    r.done = false;
    r.reason = "옛 폴더 없음".into();
    let (kind, text) = format_migration_result(&r);
    assert_eq!(kind, "warn");
    assert!(text.starts_with("이전하지 않음: 옛 폴더 없음\n"));
}

// ════════════════════════════════════════════════════════════════════════
//  바로가기 이전 (test_drawbom_shortcuts MigrateTest)
// ════════════════════════════════════════════════════════════════════════
fn item(name: &str, kind: &str, target: &str) -> Value {
    json!({"name": name, "kind": kind, "target": target})
}

fn fake_launcher(n1: usize, n2: usize, managed: bool) -> Value {
    let mut cats: Vec<Value> = Vec::new();
    if managed {
        cats.push(json!({"name": "설계 도구", "managed": true, "items": [item("도구", "cmd", "python x.py")]}));
    }
    cats.push(json!({"name": "가짜 폴더들", "items": (0..n1).map(|i| item(&format!("폴더{i}"), "folder", &format!("D:/가짜/폴더{i}"))).collect::<Vec<_>>()}));
    cats.push(json!({"name": "가짜 파일들", "items": (0..n2).map(|i| item(&format!("파일{i}"), "file", &format!("D:/가짜/파일{i}.xlsx"))).collect::<Vec<_>>()}));
    json!({"version": 1, "columns": "자동", "size": "크게", "categories": cats, "todo_panel": {"on": true, "width": 300}, "tab_split": {"on": false, "ratio": 0.5}})
}

fn write_launcher(e: &Env, data: &Value) -> PathBuf {
    let p = e.launcher.join("launcher.json");
    write(&p, &serde_json::to_string_pretty(data).unwrap());
    p
}

fn write_marker(steps: Value) {
    write(&marker_path(), &json!({"migrated_at": "x", "steps": steps}).to_string());
}

#[test]
fn shortcuts_this_pc_case() {
    // 첫 이전·할 일 이전을 이미 마친 PC(표식 steps.todo) — 바로가기만 한 번 가져온다.
    let e = env();
    write_marker(json!({"todo": "2026-09-27T10:00:00"}));
    let src = write_launcher(&e, &fake_launcher(6, 9, true));
    let before = fs::read(&src).unwrap();
    assert!(!needs_migration());
    assert!(!needs_todo_migration());
    assert!(needs_shortcuts_migration());
    let res = run_migration_if_needed().unwrap();
    assert_eq!((res.kind.as_str(), res.shortcuts, res.done), ("shortcuts", 15, true));
    assert!(res.errors.is_empty(), "{:?}", res.errors);
    assert!(res.migrated[0].detail.contains("관리 카테고리 1개 제외"), "{}", res.migrated[0].detail);
    let (data, warn) = sc::load(None, false);
    assert_eq!((warn.as_str(), sc::count_items(&data)), ("", 15));
    assert!(!data["categories"].as_array().unwrap().iter().any(|c| c["name"] == "설계 도구"));
    assert_eq!(fs::read(&src).unwrap(), before); // 원본 그대로
    let mk = read_marker().unwrap();
    assert!(mk["steps"].get("shortcuts").is_some() && mk["steps"].get("todo").is_some());
    assert_eq!(mk["migrated_at"], "x"); // 나머지 표식 내용 그대로
    let n = migration_notice(Some(&res), None).unwrap();
    assert_eq!((n.kind.as_str(), n.level.as_str(), n.text.as_str()), ("status", "ok", "옛 런처 바로가기 15개를 가져왔습니다"));
    assert_eq!(shortcuts_imported(Some(&res)), 15);
    // 한 번만 — 새 파일을 지워도 표식이 막는다
    assert!(run_migration_if_needed().is_none());
    fs::remove_file(sc::data_path().unwrap()).unwrap();
    assert!(!needs_shortcuts_migration());
}

#[test]
fn shortcuts_no_marker_no_legacy() {
    // 옛 MDesign 폴더가 없는 PC — 표식을 만들지 않고, 새 파일이 "한 번만" 표시.
    let e = env();
    write_launcher(&e, &fake_launcher(2, 3, false));
    let res = run_migration_if_needed().unwrap();
    assert_eq!((res.kind.as_str(), res.shortcuts), ("shortcuts", 5));
    assert!(!marker_path().exists());
    assert!(!needs_shortcuts_migration());
    assert!(run_migration_if_needed().is_none());
}

#[test]
fn shortcuts_existing_file_not_overwritten() {
    let e = env();
    write_marker(json!({"todo": "x"}));
    write_launcher(&e, &fake_launcher(6, 9, true));
    let mine = sc::normalize(&json!({"categories": [{"name": "내 것", "items": [item("하나", "folder", "D:/가짜/하나")]}]}), false).unwrap();
    sc::save(&mine, None, false).unwrap();
    assert!(!needs_shortcuts_migration());
    let res = migrate_shortcuts();
    assert!(res.migrated.is_empty());
    assert_eq!(res.skipped[0].detail, "새 바로가기 파일이 이미 있음");
    assert_eq!(sc::count_items(&sc::load(None, false).0), 1);
}

#[test]
fn shortcuts_no_launcher() {
    let _e = env();
    write_marker(json!({"todo": "x"}));
    assert!(!needs_shortcuts_migration());
    assert!(run_migration_if_needed().is_none());
}

#[test]
fn shortcuts_broken_launcher() {
    let e = env();
    write_marker(json!({"todo": "x"}));
    write(&e.launcher.join("launcher.json"), "{ 깨짐");
    let res = run_migration_if_needed().unwrap();
    assert_eq!(res.errors.len(), 1);
    assert!(!sc::data_path().unwrap().exists());
    assert!(step_done("shortcuts")); // 다시 하지 않는다
    let n = migration_notice(Some(&res), None).unwrap();
    assert_eq!((n.kind.as_str(), n.level.as_str()), ("status", "warn"));
}

#[test]
fn full_migration_includes_shortcuts() {
    let e = env();
    write(&e.legacy.join("tools/settings.ini"), "[설정]\nEXTENSIONS = .pdf\n");
    write_launcher(&e, &fake_launcher(6, 9, true));
    let res = migrate(false);
    assert!(res.done && res.errors.is_empty(), "{:?}", res.errors);
    assert_eq!(res.shortcuts, 15);
    assert!(step_done("shortcuts"));
    assert_eq!(sc::count_items(&sc::load(None, false).0), 15);
}

// ════════════════════════════════════════════════════════════════════════
//  회귀 — 뺀 도구의 옛 자료는 옮기지 않고 원본에 그대로 둔다(test_drawbom_v1400_remove_legacy)
// ════════════════════════════════════════════════════════════════════════
#[test]
fn migration_leaves_removed_data_at_source() {
    let e = env();
    let source = e.legacy.join("data/bom_drawing_check/phrase_map.json");
    write(&source, r#"{"source": true}"#);
    let before = (fs::read(&source).unwrap(), fs::metadata(&source).unwrap().modified().unwrap());
    let result = migrate(false);
    assert!(result.done);
    assert!(result.errors.is_empty());
    assert!(!result.migrated.iter().any(|i| i.name.contains("bom_drawing")));
    assert_eq!((fs::read(&source).unwrap(), fs::metadata(&source).unwrap().modified().unwrap()), before);
}

// ════════════════════════════════════════════════════════════════════════
//  시연판은 실제 %APPDATA%\ErgoHub 를 읽지도 쓰지도 않는다
// ════════════════════════════════════════════════════════════════════════
#[test]
fn portable_never_touches_real_appdata() {
    let td = tempfile::Builder::new().prefix("drawbom_port_").tempdir().unwrap();
    let base = td.path();
    let (appdata, app_dir) = (base.join("AppData"), base.join("설치폴더"));
    let g = EnvGuard::new(&[
        ("APPDATA", Some(&s(&appdata))),
        (paths::ENV_USER_DIR, None),
        (paths::ENV_LEGACY_DIR, None), // 옛 폴더는 %APPDATA%\MDesign 으로 풀린다
        (paths::ENV_PORTABLE_BASE, Some(&s(&app_dir))),
        (sc::ENV_LAUNCHER_DIR, None),
        (todo::ENV_DATA, None),
    ]);
    let _ = &g;
    paths::reset_location_cache();
    // 시연판 표식 + 실제 자리에 사용자 자료가 있는 것처럼 꾸민다(옛 MDesign·옛 런처·기본 자리·location.json)
    write(&app_dir.join(paths::PORTABLE_MARK), "{}");
    write(&appdata.join("MDesign/tools/settings.ini"), SETTINGS_INI);
    write(&appdata.join("MDesign/data/todo/tasks/t1.json"), "{}");
    write(&appdata.join("OfficeLauncher/launcher.json"), &serde_json::to_string(&fake_launcher(2, 2, false)).unwrap());
    write(&appdata.join("ErgoHub/settings.json"), r#"{"ui": {"width": 4321}}"#);
    write(&appdata.join("ErgoHub/location.json"), &json!({"user_root": s(&base.join("다른곳"))}).to_string());
    let before = snapshot(&appdata);

    assert!(paths::is_portable());
    let root = paths::user_root().unwrap();
    assert_eq!(root, app_dir.join(paths::PORTABLE_DATA)); // 사용자 자리는 설치 폴더의 ErgoHub_data
    assert!(run_migration_if_needed().is_none()); // 옛 자료를 옮기지 않는다
    // 설정·표식·백업·내보내기 모두 ErgoHub_data 안
    settings::update_section("ui", &json!({"width": 1111}), None).unwrap();
    assert!(root.join("settings.json").is_file());
    let z = base.join("s.zip");
    crate::settings_io::export_zip(&z, None, &Default::default(), None).unwrap();
    let b = crate::settings_io::read_bundle(&z).unwrap();
    crate::settings_io::apply(&b, None, "replace", true, None).unwrap();
    assert!(root.join("backups").is_dir());
    assert!(!marker_path().starts_with(&appdata));
    assert_eq!(snapshot(&appdata), before, "실제 %APPDATA% 가 바뀜");
    assert!(!appdata.join("ErgoHub/backups").exists());
    // 위치 바꾸기 판정(읽기만)도 실제 자리를 건드리지 않는다
    let _ = location::restart_needed();
    assert_eq!(snapshot(&appdata), before);
}

// ════════════════════════════════════════════════════════════════════════
//  location (test_drawbom_v040_stage2 LocationTest)
// ════════════════════════════════════════════════════════════════════════
struct Loc {
    g: EnvGuard,
    _td: TempDir,
    tmp: PathBuf,
    appdata: PathBuf,
}

fn loc() -> Loc {
    let td = tempfile::Builder::new().prefix("drawbom_loc_").tempdir().unwrap();
    let tmp = td.path().to_path_buf();
    let appdata = tmp.join("AppData");
    let g = EnvGuard::new(&[
        ("APPDATA", Some(&s(&appdata))),
        (paths::ENV_LEGACY_DIR, Some(&s(&tmp.join("없음")))),
        (paths::ENV_USER_DIR, None),
        (paths::ENV_PORTABLE_BASE, Some(&s(&tmp.join("설치폴더")))),
        (todo::ENV_DATA, None),
        ("USERNAME", Some("가짜사용자A")),
        ("COMPUTERNAME", Some("PC-A")),
    ]);
    paths::reset_location_cache();
    Loc { g, _td: td, tmp, appdata }
}

#[test]
fn location_default_and_change() {
    let l = loc();
    assert_eq!(paths::user_root().unwrap(), l.appdata.join("ErgoHub"));
    settings::update_section("ui", &json!({"width": 1111}), None).unwrap();
    write(&paths::user_path("data/todo/tasks/t1.json").unwrap(), "{}");
    let new = l.tmp.join("새 자리");
    let pl = location::plan(&s(&new)).unwrap();
    assert!(!(pl.has_data || pl.same || pl.nested || pl.network));
    let r = location::copy_data(&paths::user_root().unwrap(), &new, None).unwrap();
    assert_eq!(r.files, 2); // settings.json + t1.json (잠금 파일 뺌)
    assert!(new.join("settings.json").is_file());
    assert!(l.appdata.join("ErgoHub/settings.json").is_file()); // 옛 자리 그대로
    location::set_location(Some(&new)).unwrap();
    let f: Value = serde_json::from_str(&fs::read_to_string(paths::location_file()).unwrap()).unwrap();
    assert_eq!(f["user_root"], s(&new));
    assert_eq!(paths::user_root().unwrap(), l.appdata.join("ErgoHub")); // 이 실행은 그대로(다시 시작해야)
    assert!(location::restart_needed());
    paths::reset_location_cache(); // = 다시 시작
    assert_eq!(paths::user_root().unwrap(), new);
    assert_eq!(settings::get_section("ui", None)["width"], 1111);
    assert_eq!(settings::settings_path().unwrap(), new.join("settings.json"));
    assert!(!location::restart_needed());
    // 설정 내보내기도 새 위치 기준
    let z = l.tmp.join("s.zip");
    crate::settings_io::export_zip(&z, Some(&["ui".to_string()]), &Default::default(), None).unwrap();
    assert_eq!(crate::settings_io::read_bundle(&z).unwrap().sections["ui"]["width"], 1111);
    // 기본 자리로 되돌리기
    location::set_location(Some(&paths::default_root())).unwrap();
    assert_eq!(paths::read_location(), "");
}

#[test]
fn location_protect_existing_and_nested() {
    let l = loc();
    settings::update_section("ui", &json!({"width": 1000}), None).unwrap();
    let other = l.tmp.join("이미");
    write(&other.join("settings.json"), r#"{"ui": {"width": 2222}}"#);
    let pl = location::plan(&s(&other)).unwrap();
    assert!(pl.has_data);
    assert!(pl.warnings.iter().any(|w| w.contains("이미 ErgoHub 데이터")));
    let root = paths::user_root().unwrap();
    assert!(matches!(location::copy_data(&root, &other, None), Err(LocationError::TargetHasData(_))));
    assert!(fs::read_to_string(other.join("settings.json")).unwrap().contains("2222")); // 덮어쓰지 않음
    assert!(matches!(location::copy_data(&root, &root.join("안쪽"), None), Err(LocationError::Value(_))));
    assert!(location::plan(&s(&root.join("안쪽"))).unwrap().nested);
    // 새 위치의 데이터 쓰기
    location::set_location(Some(&other)).unwrap();
    paths::reset_location_cache();
    assert_eq!(settings::get_section("ui", None)["width"], 2222);
}

#[test]
fn location_missing_falls_back() {
    let l = loc();
    let gone = l.tmp.join("사라짐");
    location::set_location(Some(&gone)).unwrap();
    fs::remove_dir_all(&gone).unwrap(); // 고른 폴더가 나중에 사라짐
    paths::reset_location_cache();
    assert_eq!(paths::user_root().unwrap(), l.appdata.join("ErgoHub"));
    assert!(paths::location_warning().contains("접근할 수 없어"), "{}", paths::location_warning());
    assert_eq!(paths::location_chosen(), Some(s(&gone)));
}

#[test]
fn location_owner_one_person() {
    use crate::owner;
    let mut l = loc();
    let mine = l.tmp.join("내 폴더");
    location::set_location(Some(&mine)).unwrap();
    let o = owner::read(&mine).unwrap();
    assert_eq!(o["user"], owner::me().0);
    assert!(!fs::read_to_string(mine.join(owner::OWNER_FILE)).unwrap().contains("가짜사용자A")); // 해시만
    assert_eq!(owner::check(&mine), owner::Status::Mine);
    paths::reset_location_cache();
    assert_eq!(paths::user_root().unwrap(), mine);
    // 같은 사용자, 다른 PC — 허용 + 알림
    l.g.set("COMPUTERNAME", Some("PC-B"));
    let pl = location::plan(&s(&mine)).unwrap();
    assert_eq!(pl.owner, "mine_other_pc");
    assert!(!pl.blocked);
    assert!(pl.warnings.iter().any(|w| w.contains("다른 PC")));
    paths::reset_location_cache();
    assert_eq!(paths::user_root().unwrap(), mine);
    // 다른 사용자 — 고를 수 없고, 시작할 때도 기본 자리로
    l.g.set("USERNAME", Some("가짜사용자B"));
    l.g.set("COMPUTERNAME", Some("PC-A"));
    let pl = location::plan(&s(&mine)).unwrap();
    assert_eq!(pl.owner, "other");
    assert!(pl.blocked);
    assert!(matches!(location::set_location(Some(&mine)), Err(LocationError::Owner(_))));
    assert!(matches!(location::copy_data(&paths::default_root(), &mine, None), Err(LocationError::Owner(_))));
    paths::reset_location_cache();
    assert_eq!(paths::user_root().unwrap(), l.appdata.join("ErgoHub"));
    assert!(paths::location_warning().contains("소유 표시"));
    // 소유 표시는 옮길 때 복사하지 않는다(새 자리에서 새로 남김)
    l.g.set("USERNAME", Some("가짜사용자A"));
    paths::reset_location_cache();
    settings::update_section("ui", &json!({"width": 1500}), None).unwrap();
    let r = location::copy_data(&mine, &l.tmp.join("다음 폴더"), None).unwrap();
    assert!(!l.tmp.join("다음 폴더").join(owner::OWNER_FILE).exists());
    assert_eq!(r.files, 1);
}

/// 할 일 동기화 폴더 표식(R0688 2회차 고침 4)은 옮기기에서 **옮겨진다** — 새 폴더에 같은 id 로 쓰고 옛 폴더에서는 지운다(검증의 파일 수에는 세지 않는다)
#[test]
fn location_move_carries_the_todo_sync_folder_mark() {
    let l = loc();
    let src = l.tmp.join("src");
    let mark = crate::todosync::state::FOLDER_MARK;
    write(&src.join("data/todo/tasks/a.json"), "{}");
    write(&src.join("data/todo").join(mark), "id1\n");
    let r = location::copy_data(&src, &l.tmp.join("dst"), None).unwrap();
    assert_eq!(r.files, 1);
    assert!(r.note.is_empty(), "{}", r.note);
    assert!(l.tmp.join("dst/data/todo/tasks/a.json").is_file());
    assert_eq!(fs::read_to_string(l.tmp.join("dst/data/todo").join(mark)).unwrap().trim(), "id1");
    assert!(!src.join("data/todo").join(mark).exists(), "옛 폴더에서는 지운다");
    assert!(src.join("data/todo/tasks/a.json").is_file(), "자료는 그대로 남는다");
    // 연결하지 않은 폴더(표식 없음)는 새 폴더에도 만들지 않는다
    let plain = l.tmp.join("plain");
    write(&plain.join("data/todo/tasks/a.json"), "{}");
    let r = location::copy_data(&plain, &l.tmp.join("plain-dst"), None).unwrap();
    assert!(r.note.is_empty() && !l.tmp.join("plain-dst/data/todo").join(mark).exists());
}

/// 옛 폴더의 표식을 지우지 못해도(읽기 전용 등) 옮기기는 성공이고 알림 글이 한 줄 붙는다
#[cfg(unix)]
#[test]
fn location_move_succeeds_with_a_note_when_the_old_mark_cannot_be_removed() {
    use std::os::unix::fs::PermissionsExt;
    let l = loc();
    let src = l.tmp.join("src");
    let mark = crate::todosync::state::FOLDER_MARK;
    write(&src.join("data/todo/tasks/a.json"), "{}");
    write(&src.join("data/todo").join(mark), "id2\n");
    let dir = src.join("data/todo");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let r = location::copy_data(&src, &l.tmp.join("dst"), None);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap(); // 임시 폴더 정리를 위해
    let r = r.unwrap();
    assert_eq!(r.files, 1, "옮기기 자체는 성공");
    assert_eq!(fs::read_to_string(l.tmp.join("dst/data/todo").join(mark)).unwrap().trim(), "id2");
    assert!(r.note.contains("옛 자리에서 지우지 못했어요") && r.note.contains(mark), "{}", r.note);
    assert!(src.join("data/todo").join(mark).exists());
}

#[test]
fn location_verify_error() {
    let l = loc();
    let src = l.tmp.join("src");
    write(&src.join("data/a.json"), "12345");
    let short = |a: &Path, b: &Path| -> std::io::Result<()> {
        fs::copy(a, b)?;
        fs::write(b, "1")
    };
    let r = location::copy_data_with(&src, &l.tmp.join("dst"), None, &short);
    assert!(matches!(r, Err(LocationError::Verify(_))), "{r:?}");
    let msg = r.unwrap_err().to_string();
    assert!(msg.starts_with("복사 검증 실패 — 다른 파일 1개(") && msg.contains("원본 1개 / 대상 1개"), "{msg}");
}

#[test]
fn location_network_path() {
    let l = loc();
    assert!(location::is_network_path(r"\\서버\공유\DrawBOM"));
    assert!(location::is_network_path("//server/share"));
    assert!(!location::is_network_path(&s(&l.tmp)));
    // 매핑 드라이브는 드라이브 종류를 가르는 함수로 갈라 시험한다(윈도 실물은 GetDriveTypeW)
    assert!(location::is_network_path_with("Z:\\공유", &|root| root == "Z:\\"));
    assert!(!location::is_network_path_with("C:\\x", &|root| root == "Z:\\"));
    let pl = location::plan_with(&s(&l.tmp.join("n")), &|_| true).unwrap();
    assert!(pl.warnings.iter().any(|w| w == location::NETWORK_WARNING));
}

#[test]
fn location_env_user_dir_wins() {
    let mut l = loc();
    location::set_location(Some(&l.tmp.join("지정"))).unwrap();
    l.g.set(paths::ENV_USER_DIR, Some(&s(&l.tmp.join("시험"))));
    paths::reset_location_cache();
    assert_eq!(paths::user_root().unwrap(), l.tmp.join("시험"));
    assert_eq!(paths::location_warning(), "");
    assert!(!location::restart_needed());
}

#[test]
fn location_progress_and_bytes() {
    let l = loc();
    let src = l.tmp.join("p");
    write(&src.join("a.json"), "12345");
    write(&src.join("sub/b.json"), "123");
    write(&src.join("skip.tmp"), "x");
    write(&src.join("settings.json.lock"), "x");
    let seen = std::cell::RefCell::new(vec![]);
    let r = location::copy_data(&src, &l.tmp.join("q"), Some(&|i, n| seen.borrow_mut().push((i, n)))).unwrap();
    assert_eq!((r.files, r.bytes), (2, 8));
    assert_eq!(*seen.borrow(), vec![(1, 2), (2, 2)]);
}

// ════════════════════════════════════════════════════════════════════════
//  ini 읽기 — RawConfigParser 와 같은 동작
// ════════════════════════════════════════════════════════════════════════
#[test]
fn ini_parser_matches_configparser() {
    let ini = parse_ini("\u{FEFF}# 주석\n[A]\nKey = v : w\nk2: x\n; 주석\nlong = 첫\n  둘\nempty =\n\n[B]\nZ=1\n".trim_start_matches('\u{FEFF}')).unwrap();
    assert_eq!(ini.items("A"), &[("Key".into(), "v : w".into()), ("k2".into(), "x".into()), ("long".into(), "첫\n둘".into()), ("empty".into(), "".into())]);
    assert_eq!(ini.items("B"), &[("Z".into(), "1".into())]);
    assert!(parse_ini("키만\n").unwrap_err().starts_with("MissingSectionHeaderError"));
    assert!(parse_ini("[A]\n키만\n").unwrap_err().starts_with("ParsingError"));
    assert!(parse_ini("[A]\na=1\na=2\n").unwrap_err().starts_with("DuplicateOptionError"));
    assert!(parse_ini("[A]\n[A]\n").unwrap_err().starts_with("DuplicateSectionError"));
}
