//! 설정 내보내기·가져오기 시험 — 원본 tests/test_drawbom_settings_io.py 를 같은 입력·같은 기대값으로 옮긴 것.
//! 사용자 자리는 임시 폴더(`ERGOHUB_USER_DIR`). 환경변수를 바꾸므로 시험끼리 한 줄로 세운다(LOCK).
//! 모든 자료는 지어낸 것.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use chrono::{NaiveDate, NaiveDateTime};
use drawbom_core::settings_io as sio;
use drawbom_core::{paths, settings};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

static LOCK: Mutex<()> = Mutex::new(());

struct Env {
    _g: MutexGuard<'static, ()>,
    td: tempfile::TempDir,
}

impl Env {
    fn new() -> Env {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let td = tempfile::Builder::new().prefix("drawbom_sio_").tempdir().unwrap();
        std::env::set_var("ERGOHUB_USER_DIR", td.path().join("A"));
        std::env::remove_var("ERGOHUB_TODO_DIR");
        Env { _g: g, td }
    }
    fn tmp(&self) -> &Path {
        self.td.path()
    }
    fn use_(&self, name: &str) {
        std::env::set_var("ERGOHUB_USER_DIR", self.tmp().join(name));
    }
    fn root(&self) -> PathBuf {
        paths::user_root().unwrap()
    }
    /// 사용자 자리 A 에 가짜 설정·데이터
    fn fill_a(&self) {
        settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/out"}), None).unwrap();
        settings::update_section("drawing_path", &json!({"excel": "C:/가짜/목록.xlsx", "dirs": ["C:/가짜/d1", "C:/가짜/d2"]}), None).unwrap();
        settings::update_section("classify", &json!({"class_map": {"가공": "C:/가짜/가공"}}), None).unwrap();
        settings::update_section("ui", &json!({"font_scale": 1.2, "migration_notice_shown": true}), None).unwrap();
        let root = self.root();
        fs::create_dir_all(root.join("data/todo/tasks")).unwrap();
        fs::write(root.join("data/todo/board.json"), r#"{"columns": []}"#).unwrap();
        fs::write(root.join("data/todo/tasks/t1.json"), r#"{"id": "t1", "title": "가짜"}"#).unwrap();
        fs::write(root.join("data/todo/tasks/t1.json.123.tmp"), "임시").unwrap();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        std::env::remove_var("ERGOHUB_USER_DIR");
    }
}

fn dt(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, s).unwrap()
}

fn hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn entry(path: &str, data: &[u8], extra: Value) -> Value {
    let mut e = json!({"path": path, "size": data.len(), "sha256": hex(data)});
    for (k, v) in extra.as_object().unwrap() {
        e[k] = v.clone();
    }
    e
}

fn no_opts() -> BTreeMap<String, bool> {
    BTreeMap::new()
}

fn tools(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn zip_names(p: &Path) -> Vec<String> {
    let z = zip::ZipArchive::new(fs::File::open(p).unwrap()).unwrap();
    z.file_names().map(|n| n.unwrap().to_string()).collect()
}

fn zip_read(p: &Path, name: &str) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(fs::File::open(p).unwrap()).unwrap();
    let mut b = vec![];
    z.by_name(name).unwrap().read_to_end(&mut b).unwrap();
    b
}

// ── NameTest ──

#[test]
fn default_name() {
    let d = NaiveDate::from_ymd_opt(2026, 9, 28);
    assert_eq!(sio::default_export_name(None, d), "ErgoHub설정_전체_20260928.zip");
    assert_eq!(sio::default_export_name(Some(&tools(&["bom_compare"])), d), "ErgoHub설정_BOM비교_20260928.zip");
    assert_eq!(sio::default_export_name(Some(&tools(&["todo", "ui"])), d), "ErgoHub설정_도구2개_20260928.zip");
}

#[test]
fn import_accepts_old_and_new_file_names() {
    // R0656: 내보내기 기본 이름이 DrawBOM설정_ → ErgoHub설정_ 로 바뀌었다. 가져오기는 이름이 아니라 manifest 로 판정하므로 옛 이름 파일도 받는다.
    let e = Env::new();
    e.fill_a();
    let d = NaiveDate::from_ymd_opt(2026, 9, 28);
    let new_name = sio::default_export_name(None, d);
    assert!(new_name.starts_with("ErgoHub설정_"), "{new_name}");
    let old = e.tmp().join("out").join("DrawBOM설정_전체_20260928.zip");
    let new = e.tmp().join("out").join(&new_name);
    for z in [&old, &new] {
        sio::export_zip(z, None, &no_opts(), Some(dt(2026, 9, 28, 10, 0, 0))).unwrap();
        assert!(sio::is_settings_zip(z), "{z:?}");
        assert_eq!(sio::read_bundle(z).unwrap().tools(), sio::TOOL_ORDER);
    }
}

#[test]
fn safe_member_rules() {
    for bad in ["../x", "files/../../x", "/abs", "C:/x", "c:x", "files//x", "a/./b", "", "a\0b", "files/a:stream"] {
        assert_eq!(sio::safe_member(bad), None, "{bad}");
    }
    assert_eq!(sio::safe_member("files\\data\\todo\\board.json").as_deref(), Some("files/data/todo/board.json"));
}

#[test]
fn rel_constants_match_core() {
    use drawbom_core::tools::todo::store;
    assert_eq!(sio::TODO_REL, store::DATA_REL);
    assert_eq!(sio::ENV_TODO_DIR, store::ENV_DATA);
    let keys: std::collections::BTreeSet<&str> = sio::TOOLS.iter().map(|t| t.key).collect();
    let order: std::collections::BTreeSet<&str> = sio::TOOL_ORDER.iter().copied().collect();
    assert_eq!(keys, order);
    let defaults = settings::defaults();
    for t in sio::TOOLS {
        for sec in t.sections {
            // ui 는 앱이 기본값을 채운다. clock·label_tags·label_tags_<도구> 도 같다(원본 시험과 같은 허용)
            assert!(defaults.get(sec).is_some() || ["ui", "clock", "label_tags"].contains(sec) || sec.starts_with("label_tags_"), "{sec}");
        }
    }
}

#[test]
fn local_path_rejects_outside() {
    let e = Env::new();
    assert!(sio::local_path_of("settings.json").is_err());
    assert!(sio::local_path_of("data/todo/../../settings.json").is_err());
    assert_eq!(sio::local_path_of("data/todo/board.json").unwrap(), e.root().join("data").join("todo").join("board.json"));
}

#[test]
fn section_base_and_names() {
    assert_eq!(sio::section_base("bom_compare#2"), "bom_compare");
    assert_eq!(sio::section_base("bom_compare#1"), "bom_compare#1");
    assert_eq!(sio::section_base("bom_compare#x"), "bom_compare#x");
    assert_eq!(sio::section_base("ui"), "ui");
    let d = json!({"todo": {}, "todo#3": {}, "todo#2": {}, "ui": {}});
    assert_eq!(sio::section_names(&d, "todo"), vec!["todo", "todo#2", "todo#3"]);
}

// ── RoundTripTest ──

#[test]
fn export_import_roundtrip_all() {
    let e = Env::new();
    e.fill_a();
    let z = e.tmp().join("out").join("설정.zip");
    let r = sio::export_zip(&z, None, &no_opts(), Some(dt(2026, 9, 28, 10, 0, 0))).unwrap();
    assert!(z.is_file());
    assert_eq!(r.tools, sio::TOOL_ORDER);
    assert_eq!(r.files, 2); // board, t1 (tmp 제외)
    let names = zip_names(&z);
    let man: Value = serde_json::from_slice(&zip_read(&z, "manifest.json")).unwrap();
    assert!(names.contains(&"sections/classify.json".to_string()));
    assert!(names.contains(&"files/data/todo/tasks/t1.json".to_string()));
    assert!(!names.iter().any(|n| n.ends_with(".tmp")));
    assert_eq!(man["kind"], "drawbom-settings");
    assert_eq!(man["created"], "2026-09-28T10:00:00");
    assert!(!String::from_utf8(zip_read(&z, "sections/ui.json")).unwrap().contains("migration_notice_shown"));
    assert!(sio::is_settings_zip(&z));

    let src = settings::load(None);
    e.use_("B");
    settings::update_section("ui", &json!({"migration_notice_shown": false}), None).unwrap();
    let b = sio::read_bundle(&z).unwrap();
    assert_eq!(b.tools(), sio::TOOL_ORDER);
    let res = sio::apply(&b, None, "replace", true, None).unwrap();
    assert!(Path::new(res.backup.as_ref().unwrap()).is_file());
    let dst = settings::load(None);
    for sec in ["bom_compare", "drawing_path", "classify", "drawing_index", "todo"] {
        assert_eq!(dst[sec], src[sec], "{sec}");
    }
    assert_eq!(dst["ui"]["font_scale"], json!(1.2));
    assert_eq!(dst["ui"]["migration_notice_shown"], json!(false)); // 이 PC 표식은 그대로
    let (a_root, b_root) = (e.tmp().join("A"), e.tmp().join("B"));
    for rel in ["data/todo/board.json", "data/todo/tasks/t1.json"] {
        assert_eq!(fs::read(b_root.join(rel)).unwrap(), fs::read(a_root.join(rel)).unwrap(), "{rel}");
    }
    let mut files = res.files.clone();
    files.sort();
    assert_eq!(files, vec!["data/todo/board.json", "data/todo/tasks/t1.json"]);
    // 임시파일이 남지 않았다
    fn has_tmp(d: &Path) -> bool {
        fs::read_dir(d).map(|r| r.flatten().any(|e| e.path().is_dir() && has_tmp(&e.path()) || e.file_name().to_string_lossy().ends_with(".tmp"))).unwrap_or(false)
    }
    assert!(!has_tmp(&b_root));
}

#[test]
fn partial_tool_and_options_off() {
    let e = Env::new();
    e.fill_a();
    let z = e.tmp().join("bc.zip");
    let r = sio::export_zip(&z, Some(&tools(&["bom_compare"])), &no_opts(), None).unwrap();
    assert_eq!((r.sections, r.files), (1, 0));
    e.use_("B");
    let b = sio::read_bundle(&z).unwrap();
    assert_eq!(b.tools(), vec!["bom_compare"]);
    sio::apply(&b, None, "replace", false, None).unwrap();
    let d = settings::load(None);
    assert_eq!(d["bom_compare"]["last_export_dir"], "C:/가짜/out");
    assert_eq!(d["drawing_path"]["excel"], ""); // 다른 도구는 그대로(기본)
    assert!(!e.tmp().join("B").join("backups").exists());
}

#[test]
fn golden_bom_files_travel_with_bom_compare() {
    let e = Env::new();
    e.fill_a();
    let files = [("bomcheck/ERP열.json", r#"{"가품번": "pn"}"#), ("bomcheck/기본규칙.yaml", "종류: {가볼트: [가나사볼트]}\n"), ("bomcheck/규칙.yaml", "종류: {가핀: [가핀]}\n")];
    fs::create_dir_all(e.root().join("bomcheck")).unwrap();
    for (rel, text) in files {
        fs::write(e.root().join(rel), text).unwrap();
    }
    let z = e.tmp().join("bc.zip");
    assert_eq!(sio::export_zip(&z, Some(&tools(&["bom_compare"])), &no_opts(), None).unwrap().files, 3);
    e.use_("B");
    fs::create_dir_all(e.root().join("bomcheck")).unwrap();
    for (rel, _) in files {
        fs::write(e.root().join(rel), "{}").unwrap(); // 이미 있으면 셋 다 덮는다
    }
    sio::apply(&sio::read_bundle(&z).unwrap(), None, "replace", false, None).unwrap();
    for (rel, text) in files {
        assert_eq!(fs::read_to_string(e.tmp().join("B").join(rel)).unwrap(), text);
    }
}

#[test]
fn apply_only_selected_tools_from_bundle() {
    let e = Env::new();
    e.fill_a();
    let z = e.tmp().join("all.zip");
    sio::export_zip(&z, None, &no_opts(), None).unwrap();
    e.use_("B");
    let b = sio::read_bundle(&z).unwrap();
    let res = sio::apply(&b, Some(&tools(&["todo"])), "replace", false, None).unwrap();
    assert_eq!(res.tools, vec!["todo"]);
    assert!(e.tmp().join("B/data/todo/board.json").is_file());
    assert_eq!(settings::load(None)["drawing_path"]["excel"], "");
    assert_eq!(settings::load(None)["bom_compare"]["last_export_dir"], "");
}

#[test]
fn replace_vs_merge_and_preview() {
    let e = Env::new();
    e.fill_a();
    let z = e.tmp().join("bc.zip");
    sio::export_zip(&z, Some(&tools(&["bom_compare", "todo"])), &no_opts(), None).unwrap();
    e.use_("B");
    settings::update_section("bom_compare", &json!({"status_filter": "변경", "extra_key": 1}), None).unwrap();
    let pm = paths::user_root().unwrap().join("data/todo/board.json");
    fs::create_dir_all(pm.parent().unwrap()).unwrap();
    fs::write(&pm, "{}").unwrap();
    let b = sio::read_bundle(&z).unwrap();
    let pv = sio::preview(&b, None, "replace", None);
    let bc = pv.tools.iter().find(|t| t.tool == "bom_compare").unwrap();
    assert!(bc.sections[0].changed.contains(&"last_export_dir".to_string()));
    assert!(bc.sections[0].removed.contains(&"extra_key".to_string()));
    let td = pv.tools.iter().find(|t| t.tool == "todo").unwrap();
    assert_eq!(td.files_overwrite, vec!["data/todo/board.json"]);
    let txt = sio::preview_text(&pv, 8);
    assert!(txt.contains("[BOM 비교]"), "{txt}");
    assert!(txt.contains("덮어씀: data/todo/board.json"), "{txt}");
    let pvm = sio::preview(&b, None, "merge", None);
    assert!(pvm.tools.iter().find(|t| t.tool == "bom_compare").unwrap().sections[0].removed.is_empty());

    sio::apply(&b, Some(&tools(&["bom_compare"])), "merge", false, None).unwrap();
    let d = settings::load(None)["bom_compare"].clone();
    assert_eq!(d["extra_key"], 1);
    assert_eq!(d["last_export_dir"], "C:/가짜/out");
    sio::apply(&b, Some(&tools(&["bom_compare"])), "replace", false, None).unwrap();
    let d = settings::load(None)["bom_compare"].clone();
    assert!(d.get("extra_key").is_none());
    assert!(d.get("status_filter").is_none()); // 내보낸 쪽에 없는 키는 빠짐
    assert!(sio::apply(&b, None, "이상함", true, None).is_err());
}

#[test]
fn todo_dir_env_is_followed() {
    let e = Env::new();
    e.fill_a();
    let z = e.tmp().join("todo.zip");
    sio::export_zip(&z, Some(&tools(&["todo"])), &no_opts(), None).unwrap();
    e.use_("B");
    std::env::set_var("ERGOHUB_TODO_DIR", e.tmp().join("격리할일"));
    let r = sio::apply(&sio::read_bundle(&z).unwrap(), None, "replace", false, None);
    std::env::remove_var("ERGOHUB_TODO_DIR");
    r.unwrap();
    assert!(e.tmp().join("격리할일/tasks/t1.json").is_file());
}

#[test]
fn backup_created_and_readable() {
    let e = Env::new();
    e.fill_a();
    let now = Some(dt(2026, 9, 28, 9, 8, 7));
    let p = sio::backup_now("가져오기 전", now).unwrap();
    assert_eq!(p.parent().unwrap(), e.root().join("backups"));
    assert_eq!(p.file_name().unwrap().to_string_lossy(), "ErgoHub설정_백업_20260928_090807.zip");
    let p2 = sio::backup_now("가져오기 전", now).unwrap(); // 같은 초 — 이름 겹치지 않게
    assert_ne!(p, p2);
    assert_eq!(p2.file_name().unwrap().to_string_lossy(), "ErgoHub설정_백업_20260928_090807_2.zip");
    let names = zip_names(&p);
    assert!(names.contains(&"raw/settings.json".to_string()));
    assert!(names.contains(&"files/data/todo/tasks/t1.json".to_string())); // 백업에는 사용자 자료도 포함
    let b = sio::read_bundle(&p).unwrap();
    assert_eq!(b.tools(), sio::TOOL_ORDER);
    assert_eq!(b.manifest["backup"], "가져오기 전");
}

#[test]
fn apply_backup_before_change() {
    let e = Env::new();
    e.fill_a();
    let z = e.tmp().join("bc.zip");
    sio::export_zip(&z, Some(&tools(&["bom_compare"])), &no_opts(), None).unwrap();
    settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/바뀐폴더"}), None).unwrap();
    let res = sio::apply(&sio::read_bundle(&z).unwrap(), None, "replace", true, None).unwrap();
    let old: Value = serde_json::from_slice(&zip_read(Path::new(res.backup.as_ref().unwrap()), "sections/bom_compare.json")).unwrap();
    assert_eq!(old["last_export_dir"], "C:/가짜/바뀐폴더"); // 적용 전 값이 백업에
    assert_eq!(settings::load(None)["bom_compare"]["last_export_dir"], "C:/가짜/out");
}

/// 원본 `drawing_index.search_index` 선택 폴더 — 켜면 들어가고 끄면 빠진다(`options` 에 기록)
#[test]
fn optional_search_index_folder() {
    let e = Env::new();
    e.fill_a();
    let idx = e.root().join("data/drawing_search");
    fs::create_dir_all(&idx).unwrap();
    fs::write(idx.join("index.json"), r#"{"rows": []}"#).unwrap();
    let z = e.tmp().join("di.zip");
    let off = sio::export_zip(&z, Some(&tools(&["drawing_index"])), &no_opts(), None).unwrap();
    assert_eq!(off.files, 0);
    let on_opts: BTreeMap<String, bool> = [("search_index".to_string(), true)].into();
    let on = sio::export_zip(&z, Some(&tools(&["drawing_index"])), &on_opts, None).unwrap();
    assert_eq!(on.files, 1);
    let man: Value = serde_json::from_slice(&zip_read(&z, "manifest.json")).unwrap();
    assert_eq!(man["options"], json!({"search_index": true}));
    e.use_("B");
    let res = sio::apply(&sio::read_bundle(&z).unwrap(), None, "replace", false, None).unwrap();
    assert_eq!(res.files, vec!["data/drawing_search/index.json"]);
}

/// 인스턴스 섹션(`name#2`)도 그 도구와 함께 가고 온다
#[test]
fn instance_sections_travel_with_tool() {
    let e = Env::new();
    settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/1"}), None).unwrap();
    settings::update_section("bom_compare#2", &json!({"last_export_dir": "C:/가짜/2"}), None).unwrap();
    let z = e.tmp().join("inst.zip");
    let r = sio::export_zip(&z, Some(&tools(&["bom_compare"])), &no_opts(), None).unwrap();
    assert_eq!(r.sections, 2);
    e.use_("B");
    let res = sio::apply(&sio::read_bundle(&z).unwrap(), None, "replace", false, None).unwrap();
    assert_eq!(res.sections, vec!["bom_compare", "bom_compare#2"]);
    assert_eq!(settings::load(None)["bom_compare#2"]["last_export_dir"], "C:/가짜/2");
}

/// PC 표식 키는 안 보내고, 받아도 이 PC 값을 지킨다(업데이트 키·시계 자리·마지막 배포 폴더·최근 검색)
#[test]
fn local_only_keys_stay_on_this_pc() {
    let e = Env::new();
    settings::update_section("ui", &json!({"update_dir": "C:/가짜/업데이트", "update_skip": "9.9.9", "font_scale": 1.1}), None).unwrap();
    settings::update_section("drawing_path", &json!({"last_distribute": "C:/가짜/배포", "excel": "C:/가짜/a.xlsx"}), None).unwrap();
    settings::update_section("drawing_index", &json!({"recent_queries": ["가"], "last_path": "C:/가짜/x"}), None).unwrap();
    settings::update_section("clock", &json!({"desktop": {"on": true}, "color": "#112233"}), None).unwrap();
    let z = e.tmp().join("l.zip");
    sio::export_zip(&z, None, &no_opts(), None).unwrap();
    for (sec, key) in [("ui", "update_dir"), ("ui", "update_skip"), ("drawing_path", "last_distribute"), ("drawing_index", "recent_queries"), ("drawing_index", "last_path"), ("clock", "desktop")] {
        let v: Value = serde_json::from_slice(&zip_read(&z, &format!("sections/{sec}.json"))).unwrap();
        assert!(v.get(key).is_none(), "{sec}.{key} 가 내보내짐");
    }
    e.use_("B");
    settings::update_section("ui", &json!({"update_dir": "C:/다른PC/업데이트"}), None).unwrap();
    settings::update_section("drawing_path", &json!({"last_distribute": "C:/다른PC/배포"}), None).unwrap();
    sio::apply(&sio::read_bundle(&z).unwrap(), None, "replace", false, None).unwrap();
    let d = settings::load(None);
    assert_eq!(d["ui"]["update_dir"], "C:/다른PC/업데이트");
    assert_eq!(d["drawing_path"]["last_distribute"], "C:/다른PC/배포");
    assert_eq!(d["drawing_path"]["excel"], "C:/가짜/a.xlsx");
    assert_eq!(d["ui"]["font_scale"], json!(1.1));
}

/// 옛 묶음의 없어진 규칙 키는 보내지도 받지도 않는다(`REMOVED_KEYS`)
#[test]
fn removed_keys_dropped() {
    let e = Env::new();
    settings::update_section("drawing_index", &json!({"bundle_skip_prefixes": ["가"], "all_folder_roots": ["나"]}), None).unwrap();
    let z = e.tmp().join("r.zip");
    sio::export_zip(&z, Some(&tools(&["drawing_index"])), &no_opts(), None).unwrap();
    let v: Value = serde_json::from_slice(&zip_read(&z, "sections/drawing_index.json")).unwrap();
    assert!(v.get("bundle_skip_prefixes").is_none() && v.get("all_folder_roots").is_none());
    // 옛 묶음(키가 들어 있는 zip)도 받을 때 뺀다
    let data = br#"{"bundle_skip_prefixes": ["x"], "mode": "keep"}"#;
    let man = json!({"kind": sio::KIND, "format": 1, "tools": ["drawing_index"], "entries": [entry("sections/drawing_index.json", data, json!({"tool": "drawing_index", "type": "section", "section": "drawing_index"}))]});
    let p = e.tmp().join("old.zip");
    write_raw_zip(&p, Some(&man), &[("sections/drawing_index.json", data)]);
    sio::apply(&sio::read_bundle(&p).unwrap(), None, "replace", false, None).unwrap();
    let d = settings::load(None)["drawing_index"].clone();
    assert!(d.get("bundle_skip_prefixes").is_none());
    assert_eq!(d["mode"], "keep");
}

/// 뺀 도구(worknote·flow·memo·bom_drawing) 항목이 든 옛 묶음은 그 항목만 건너뛰고 나머지를 받는다
#[test]
fn removed_tools_are_skipped() {
    let e = Env::new();
    let d1 = r#"{"last_export_dir": "C:/가짜/o"}"#.as_bytes();
    let d2 = br#"{"a": 1}"#;
    let man = json!({"kind": sio::KIND, "format": 1, "tools": ["bom_compare", "worknote"], "entries": [
        entry("sections/worknote.json", d2, json!({"tool": "worknote", "type": "section", "section": "worknote"})),
        entry("sections/bom_compare.json", d1, json!({"tool": "bom_compare", "type": "section", "section": "bom_compare"})),
    ]});
    let p = e.tmp().join("oldtools.zip");
    write_raw_zip(&p, Some(&man), &[("sections/worknote.json", d2), ("sections/bom_compare.json", d1)]);
    let b = sio::read_bundle(&p).unwrap();
    assert_eq!(b.sections.keys().cloned().collect::<Vec<_>>(), vec!["bom_compare"]);
}

// ── RejectTest ──

/// 이름 검사를 우회해 `..`·절대경로 이름도 그대로 zip 에 쓴다(시험 자료용). 원본 시험의 `zipfile.writestr` 와 같다.
fn write_raw_zip(p: &Path, manifest: Option<&Value>, members: &[(&str, &[u8])]) {
    fs::write(p, raw_zip_bytes(manifest, members)).unwrap();
}

fn raw_zip_bytes(manifest: Option<&Value>, members: &[(&str, &[u8])]) -> Vec<u8> {
    // 가장 단순한 저장(무압축) zip 을 직접 쓴다 — 로컬 헤더·중앙 디렉터리·끝 기록. 이름은 손대지 않는다.
    let mut files: Vec<(String, Vec<u8>)> = vec![];
    if let Some(m) = manifest {
        files.push((sio::MANIFEST.to_string(), serde_json::to_string(m).unwrap().into_bytes()));
    }
    for (n, d) in members {
        files.push((n.to_string(), d.to_vec()));
    }
    let crc = |d: &[u8]| -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in d {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
            }
        }
        !c
    };
    let mut out: Vec<u8> = vec![];
    let mut central: Vec<u8> = vec![];
    for (n, d) in &files {
        let off = out.len() as u32;
        let (nb, c) = (n.as_bytes(), crc(d));
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20u8, 0, 0, 8, 0, 0, 0, 0, 0, 0]); // 버전·플래그(UTF-8)·저장·시간
        out.extend(c.to_le_bytes());
        out.extend((d.len() as u32).to_le_bytes());
        out.extend((d.len() as u32).to_le_bytes());
        out.extend((nb.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(nb);
        out.extend(d);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20u8, 0, 20, 0, 0, 8, 0, 0, 0, 0, 0, 0]);
        central.extend(c.to_le_bytes());
        central.extend((d.len() as u32).to_le_bytes());
        central.extend((d.len() as u32).to_le_bytes());
        central.extend((nb.len() as u16).to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(off.to_le_bytes());
        central.extend(nb);
    }
    let cd_off = out.len() as u32;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(cd_off.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

fn good_manifest(entries: Vec<Value>, tools: &[&str]) -> Value {
    json!({"kind": sio::KIND, "format": 1, "tools": tools, "entries": entries})
}

fn rejected(p: &Path, text: &str) -> String {
    let e = sio::read_bundle(p).expect_err("거부되어야 함");
    assert!(e.0.contains(text), "문구 `{text}` 없음: {}", e.0);
    e.0
}

#[test]
fn not_zip_and_corrupt() {
    let e = Env::new();
    let t = e.tmp();
    fs::write(t.join("a.zip"), b"PK\x03\x04 garbage").unwrap();
    rejected(&t.join("a.zip"), "zip");
    fs::write(t.join("b.zip"), b"not a zip at all").unwrap();
    rejected(&t.join("b.zip"), "zip");
    assert!(!sio::is_settings_zip(&t.join("b.zip")));
    rejected(&t.join("없음.zip"), "zip");
    // 정상 zip 을 중간에서 잘라 손상
    e.fill_a();
    let z = t.join("ok.zip");
    sio::export_zip(&z, None, &no_opts(), None).unwrap();
    let raw = fs::read(&z).unwrap();
    fs::write(t.join("cut.zip"), &raw[..raw.len() / 2]).unwrap();
    assert!(sio::read_bundle(&t.join("cut.zip")).is_err());
}

#[test]
fn other_kind_and_missing_manifest() {
    let e = Env::new();
    let t = e.tmp();
    write_raw_zip(&t.join("k.zip"), Some(&json!({"kind": "drawbom-update", "format": 1, "entries": []})), &[]);
    rejected(&t.join("k.zip"), "설정 파일이 아닙니다");
    assert_eq!(sio::peek_kind(&t.join("없음.zip")), None);
    assert_eq!(sio::peek_kind(&t.join("k.zip")).as_deref(), Some("drawbom-update"));
    assert!(!sio::is_settings_zip(&t.join("k.zip")));
    write_raw_zip(&t.join("m.zip"), None, &[("a.txt", b"x")]);
    rejected(&t.join("m.zip"), "manifest");
    write_raw_zip(&t.join("f.zip"), Some(&json!({"kind": sio::KIND, "format": 99, "entries": []})), &[]);
    rejected(&t.join("f.zip"), "형식");
    write_raw_zip(&t.join("j.zip"), None, &[("manifest.json", b"{not json")]);
    rejected(&t.join("j.zip"), "manifest");
}

#[test]
fn sha_mismatch() {
    let e = Env::new();
    let data = br#"{"last_export_dir": "x"}"#;
    let mut en = entry("sections/bom_compare.json", data, json!({"tool": "bom_compare", "type": "section", "section": "bom_compare"}));
    en["sha256"] = json!("0".repeat(64));
    let p = e.tmp().join("s.zip");
    write_raw_zip(&p, Some(&good_manifest(vec![en], &["bom_compare"])), &[("sections/bom_compare.json", data)]);
    rejected(&p, "검사값");
}

#[test]
fn zip_slip() {
    let e = Env::new();
    let t = e.tmp();
    let evil: &[u8] = b"evil";
    for (i, name) in ["../evil.txt", "files/../../evil.txt", "C:/evil.txt", "/evil.txt"].iter().enumerate() {
        let p = t.join(format!("slip{i}.zip"));
        write_raw_zip(&p, Some(&good_manifest(vec![], &["bom_compare"])), &[(name, evil)]);
        rejected(&p, "안전하지 않은");
    }
    // manifest 항목만 탈출 경로(zip 안에는 없음)
    let en = entry("files/../../evil.txt", evil, json!({"tool": "todo", "type": "file", "rel": "../../evil.txt"}));
    write_raw_zip(&t.join("slip_m.zip"), Some(&good_manifest(vec![en], &["todo"])), &[]);
    rejected(&t.join("slip_m.zip"), "안전하지 않은");
    // 허용 자리 밖 파일(settings.json 을 파일로 덮어쓰려는 것)
    let en = entry("files/settings.json", evil, json!({"tool": "todo", "type": "file", "rel": "settings.json"}));
    write_raw_zip(&t.join("out.zip"), Some(&good_manifest(vec![en], &["todo"])), &[("files/settings.json", evil)]);
    rejected(&t.join("out.zip"), "허용");
    // 다른 도구 자리의 파일
    let en = entry("files/data/todo/board.json", evil, json!({"tool": "bom_compare", "type": "file", "rel": "data/todo/board.json"}));
    write_raw_zip(&t.join("own.zip"), Some(&good_manifest(vec![en], &["bom_compare"])), &[("files/data/todo/board.json", evil)]);
    rejected(&t.join("own.zip"), "도구");
    assert!(!t.join("evil.txt").exists());
    assert!(!t.parent().unwrap().join("evil.txt").exists());
}

#[test]
fn wrong_section_and_types() {
    let e = Env::new();
    let t = e.tmp();
    let data: &[u8] = b"{}";
    let en = entry("sections/ui.json", data, json!({"tool": "bom_compare", "type": "section", "section": "ui"}));
    write_raw_zip(&t.join("w.zip"), Some(&good_manifest(vec![en], &["bom_compare"])), &[("sections/ui.json", data)]);
    rejected(&t.join("w.zip"), "섹션");
    let en = entry("sections/bom_compare.json", b"[1]", json!({"tool": "bom_compare", "type": "section", "section": "bom_compare"}));
    write_raw_zip(&t.join("l.zip"), Some(&good_manifest(vec![en], &["bom_compare"])), &[("sections/bom_compare.json", b"[1]")]);
    rejected(&t.join("l.zip"), "형식");
    let en = entry("sections/bom_compare.json", data, json!({"tool": "없는도구", "type": "section", "section": "bom_compare"}));
    write_raw_zip(&t.join("t.zip"), Some(&good_manifest(vec![en], &["bom_compare"])), &[("sections/bom_compare.json", data)]);
    rejected(&t.join("t.zip"), "모르는 도구");
    let en = entry("sections/bom_compare.json", data, json!({"tool": "bom_compare", "type": "section", "section": "bom_compare"}));
    write_raw_zip(&t.join("miss.zip"), Some(&good_manifest(vec![en], &["bom_compare"])), &[]);
    rejected(&t.join("miss.zip"), "없는 항목");
}

#[test]
fn export_needs_tools() {
    let e = Env::new();
    assert!(sio::export_zip(&e.tmp().join("x.zip"), Some(&[]), &no_opts(), None).is_err());
    assert!(!e.tmp().join("x.zip").exists());
}

/// manifest 의 키 순서·들여쓰기 — 파이썬 판이 쓴 것과 바이트 단위로 같은 꼴(`ensure_ascii=False, indent=2` + 줄바꿈)
#[test]
fn manifest_shape_matches_original() {
    let e = Env::new();
    settings::update_section("bom_compare", &json!({"last_export_dir": "C:/가짜/out"}), None).unwrap();
    let z = e.tmp().join("m.zip");
    sio::export_zip(&z, Some(&tools(&["bom_compare"])), &no_opts(), Some(dt(2026, 9, 28, 10, 0, 0))).unwrap();
    let man = String::from_utf8(zip_read(&z, "manifest.json")).unwrap();
    let keys: Vec<&str> = man.lines().filter(|l| l.starts_with("  \"")).map(|l| l.split('"').nth(1).unwrap()).collect();
    assert_eq!(keys, ["kind", "format", "app", "app_version", "created", "tools", "options", "entries"]);
    assert!(man.ends_with("}\n"));
    assert!(man.contains("\"app\": \"DrawBOM\""));
    let v: Value = serde_json::from_str(&man).unwrap();
    let ent = &v["entries"][0];
    assert_eq!(ent["path"], "sections/bom_compare.json");
    let ek: Vec<&String> = ent.as_object().unwrap().keys().collect();
    assert_eq!(ek, ["path", "tool", "type", "section", "size", "sha256"]);
    let sec = zip_read(&z, "sections/bom_compare.json");
    assert_eq!(ent["sha256"], hex(&sec));
    assert!(String::from_utf8(sec).unwrap().contains("\"last_export_dir\": \"C:/가짜/out\""));
}

// ── 옛 동기화(0.1.4 까지)가 설정 파일에 남긴 값 — 새 판은 읽지 않되 오류 없이 지나가고 지우지도 않는다 ──

/// 동기화 값이 남은 설정 파일을 읽어도 오류·보정 문구가 없고, 다른 섹션을 고쳐 저장해도 남은 값은 그대로다(새 판은 쓰는 곳이 없을 뿐)
#[test]
fn leftover_sync_values_in_settings_cause_no_error_and_are_kept() {
    let e = Env::new();
    let p = e.root().join(settings::SETTINGS_FILE);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let mut data = settings::defaults();
    data["sync"] = json!({"url": "https://sync.example", "device": "집 PC", "auto": true, "areas": {"hub_todo": true, "note": true}});
    data["ui"]["sync_auto"] = json!(true);
    settings::save(&data, Some(&p)).unwrap();

    let (loaded, err) = settings::load_ex(Some(&p), true).expect("남은 동기화 값이 있어도 읽힌다");
    assert_eq!(err, "", "보정·경고 문구가 없다");
    assert_eq!(loaded["sync"]["device"], "집 PC");
    assert_eq!(loaded["ui"]["sync_auto"], true);
    assert_eq!(settings::get_section("ui", Some(&p))["sync_auto"], true, "섹션 읽기도 남은 값을 지우지 않는다");

    // 새 판이 다른 섹션을 고쳐 저장해도 남은 값은 그대로
    let mut next = loaded.clone();
    next["ui"]["font_scale"] = json!(1.25);
    settings::save(&next, Some(&p)).unwrap();
    let again = settings::load(Some(&p));
    assert_eq!(again["ui"]["font_scale"], 1.25);
    assert_eq!(again["sync"], data["sync"], "옛 동기화 값은 지우지 않는다");
    assert_eq!(again["ui"]["sync_auto"], true);
}

// ── 옛 할 일 동기화(0.1.4 까지)의 폴더 표식 — 새 판은 읽지 않는다 ──

/// 내보내기는 표식 파일을 싣지 않는다 — 남아 있는 옛 표식이 다른 PC 로 퍼지지 않게
#[test]
fn export_leaves_out_the_todo_sync_folder_mark() {
    let e = Env::new();
    e.fill_a();
    let mark = drawbom_core::paths::LEGACY_SYNC_FOLDER_MARK;
    fs::write(e.root().join("data/todo").join(mark), "abc123\n").unwrap();
    let z = e.tmp().join("out").join("설정.zip");
    sio::export_zip(&z, None, &no_opts(), None).unwrap();
    let names = zip_names(&z);
    assert!(names.contains(&"files/data/todo/tasks/t1.json".to_string()));
    assert!(!names.iter().any(|n| n.contains(mark)), "{names:?}");
}

/// 옛 묶음에 표식이 들어 있어도 가져올 때 쓰지 않는다(미리보기에도 나오지 않는다)
#[test]
fn import_ignores_a_folder_mark_inside_an_old_bundle() {
    let e = Env::new();
    e.fill_a();
    let mark = drawbom_core::paths::LEGACY_SYNC_FOLDER_MARK;
    let z = e.tmp().join("out").join("설정.zip");
    sio::export_zip(&z, None, &no_opts(), None).unwrap();
    // 옛 묶음 흉내 — 표식 항목을 더해 다시 묶는다
    let old = e.tmp().join("out").join("옛 설정.zip");
    {
        let mut src = zip::ZipArchive::new(fs::File::open(&z).unwrap()).unwrap();
        let mut w = zip::ZipWriter::new(fs::File::create(&old).unwrap());
        let opt = zip::write::SimpleFileOptions::default();
        let rel = format!("data/todo/{mark}");
        let data = b"abc123\n";
        for i in 0..src.len() {
            let mut f = src.by_index(i).unwrap();
            let name = f.name().unwrap().to_string();
            let mut buf = vec![];
            f.read_to_end(&mut buf).unwrap();
            if name == "manifest.json" {
                let mut m: Value = serde_json::from_slice(&buf).unwrap();
                m["entries"].as_array_mut().unwrap().push(entry(&format!("files/{rel}"), data, json!({"type": "file", "tool": "todo", "rel": rel})));
                buf = serde_json::to_vec(&m).unwrap();
            }
            w.start_file(name, opt).unwrap();
            std::io::Write::write_all(&mut w, &buf).unwrap();
        }
        w.start_file(format!("files/{rel}"), opt).unwrap();
        std::io::Write::write_all(&mut w, data).unwrap();
        w.finish().unwrap();
    }
    assert!(zip_names(&old).iter().any(|n| n.contains(mark)), "옛 묶음에는 표식이 들어 있다");
    e.use_("B");
    let b = sio::read_bundle(&old).unwrap();
    let pv = sio::preview(&b, None, "replace", None);
    assert!(!pv.tools.iter().flat_map(|t| t.files_new.iter().chain(&t.files_overwrite).chain(&t.files_same)).any(|f| f.contains(mark)));
    let res = sio::apply(&b, None, "replace", false, None).unwrap();
    assert!(!res.files.iter().any(|f| f.contains(mark)), "{:?}", res.files);
    assert!(!e.tmp().join("B/data/todo").join(mark).exists());
    assert!(e.tmp().join("B/data/todo/tasks/t1.json").is_file());
}
