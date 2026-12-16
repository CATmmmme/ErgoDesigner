//! 도면 복사의 공유 색인 시험 — 원본 tests/test_drawbom_shared_inventory.py(26건)를 옮긴 것.
//! 임시 폴더에서 직접 검색(`build_direct_index`)과 공유 색인(`CopyIndex::build`)의 결과를 맞춰 보고,
//! 원본이 `os.scandir`·`os.walk` 호출을 가로채 세던 자리는 `Inventory.reused/read`·`read_paths`(시험 전용)와 로그로 대신한다.
//! 폴더·파일 이름은 모두 지어낸 것. 설정·색인 파일은 임시 폴더 파일 경로를 직접 넘긴다(원본의 환경변수 대신).
//!
//! 옮기지 않은 시험 둘:
//! - `test_regression_only_selected_files_are_statted` 의 `os.stat` 호출 수 세기 — 호출을 가로챌 자리가 없다. 같은 뜻을
//!   (100개 가운데 하나를 찾아도 다시 훑지 않음)으로 바꿔 `only_selected_files_are_checked` 에 둔다.
//! - `test_edge_directory_stat_failure_does_not_reuse_that_directory` — `directory_stamp` 를 실패하게 바꿀 자리가 없다.
//!   코드는 `(None, _) => 재사용 안 함` 한 줄(inventory.rs `entries`)이고, 폴더가 아예 없어진 경우는 `walk` 가 건너뛴다.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::{json, Value};

use super::index::{build_direct_index, find_files_in, CopyIndex, FileIndex, IndexCfg};
use super::{norm_subst, process_cfg};
use crate::testutil::{os, set_mtime};
use crate::tools::drawing_index::inventory::{path_key, InvEnv, KEY};
use crate::tools::drawing_index::search as ds;
use crate::tools::drawing_index::{load_rules, rules_from_value, save_rules, Rules};

struct Fx {
    _tmp: tempfile::TempDir,
    base: PathBuf,
    root: PathBuf,
    settings: PathBuf,
    index_file: PathBuf,
    rules: Rules,
}

impl Fx {
    fn new() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().to_path_buf();
        let root = base.join("도면");
        std::fs::create_dir_all(&root).unwrap();
        let settings = base.join("settings.json");
        let rules = rules_from_value(&json!({"exclude_classes": [], "exclude_keywords": []}));
        save_rules(&rules, Some(&settings)).unwrap();
        let index_file = base.join("index.json");
        Fx { _tmp: tmp, base, root, settings, index_file, rules }
    }

    fn env(&self) -> InvEnv {
        InvEnv { index_file: Some(self.index_file.clone()), settings_path: Some(self.settings.clone()) }
    }

    fn touch(&self, rel: &str, data: &[u8]) -> String {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, data).unwrap();
        os(p)
    }

    fn rootp(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }

    fn cfg(&self, over: Value) -> IndexCfg {
        let mut c = json!({"dirs": [self.rootp()], "exts": "dwg|pdf|dxf", "excl_kws": ""});
        for (k, v) in over.as_object().unwrap() {
            c[k] = v.clone();
        }
        IndexCfg::from_process(&process_cfg(&c))
    }

    fn scan(&self, roots: &[String], rules: &Rules) -> ds::Index {
        ds::scan(roots, rules, None, None, None, &|_: &str| (true, String::new()), true, Some(&self.index_file)).unwrap().index.unwrap()
    }

    fn scan_default(&self) -> ds::Index {
        self.scan(&[self.rootp()], &self.rules)
    }

    fn write_raw(&self, raw: &Value) {
        std::fs::write(&self.index_file, serde_json::to_string(raw).unwrap()).unwrap();
    }

    fn direct(&self, cfg: &IndexCfg) -> (FileIndex, HashSet<String>) {
        build_direct_index(cfg, &mut |_| {}, None, None).unwrap()
    }

    fn shared(&self, cfg: &IndexCfg) -> (CopyIndex, Vec<String>) {
        let mut logs = Vec::new();
        let ci = CopyIndex::build(cfg, &mut |m| logs.push(m.to_string()), Some(Arc::new(AtomicBool::new(false))), &self.env()).unwrap();
        (ci, logs)
    }

    /// 파일·폴더를 색인 시각보다 확실히 앞에 만든 가상의 기존 색인(원본 `legacy`)
    fn legacy(&self) -> Value {
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for d in dirs_under(&self.root) {
            set_mtime(&d, old);
        }
        let mut raw = self.scan_default().to_json();
        raw.as_object_mut().unwrap().shift_remove(KEY);
        self.write_raw(&raw);
        raw
    }
}

fn dirs_under(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.to_path_buf()];
    let mut i = 0;
    while i < out.len() {
        let cur = out[i].clone();
        for e in std::fs::read_dir(&cur).unwrap().flatten() {
            if e.file_type().unwrap().is_dir() {
                out.push(e.path());
            }
        }
        i += 1;
    }
    out
}

fn same(a: &(FileIndex, HashSet<String>), b: &(FileIndex, HashSet<String>)) {
    same_idx(&a.0, &b.0);
    assert_eq!(a.1, b.1, "복사 제외 파일 집합");
}

fn same_idx(a: &FileIndex, b: &FileIndex) {
    assert_eq!(a.flat, b.flat, "flat");
    assert_eq!(a.by_name, b.by_name, "by_name");
    assert_eq!(a.by_stem, b.by_stem, "by_stem");
    assert_eq!(a.by_norm, b.by_norm, "by_norm");
}

fn pair(ci: &CopyIndex) -> (FileIndex, HashSet<String>) {
    (ci.idx.clone(), ci.excluded.clone())
}

/// 원본 `dp.find_files(key, direct_idx, True)`
fn find_direct(key: &str, idx: &FileIndex) -> (Vec<String>, String) {
    find_files_in(key, idx, true, &norm_subst(None))
}

fn keys(paths: &[String]) -> Vec<String> {
    paths.iter().map(|p| path_key(p)).collect()
}

fn time_text(dt: chrono::NaiveDateTime) -> String {
    dt.format(ds::TIME_FMT).to_string()
}

fn now_local() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

#[test]
fn golden_fresh_mixed_extensions_preserve_order_without_enumeration() {
    let fx = Fx::new();
    for n in ["A-1.dwg", "A-1.pdf", "z/A-1.dxf", "a/A-1.dwg", "a/A-1.pdf", "a/NOTE.txt"] {
        fx.touch(n, b"test");
    }
    let cfg = fx.cfg(json!({}));
    let expected = fx.direct(&cfg);
    fx.scan_default();
    let (mut ci, logs) = fx.shared(&cfg);
    assert_eq!(ci.inventory.read, 0, "새 열거 불필요");
    same(&pair(&ci), &expected);
    assert_eq!(ci.find_files("A-1", true, None, &mut |_| {}), find_direct("A-1", &expected.0));
    assert!(logs.iter().any(|l| l.contains("폴더 3개 재사용 · 0개 추가 검색")), "{logs:?}");
}

#[test]
fn golden_nonrecursive_matches_listdir_including_folder_names() {
    let fx = Fx::new();
    fx.touch("ROOT.dwg", b"test");
    fx.touch("sub.pdf/CHILD.dwg", b"test");
    fx.scan_default();
    for exts in ["", "dwg", "dwg|pdf"] {
        let cfg = fx.cfg(json!({"recursive": false, "exts": exts}));
        let expected = fx.direct(&cfg);
        let (ci, _) = fx.shared(&cfg);
        assert_eq!(ci.inventory.read, 0, "열거 없음 exts={exts:?}");
        same(&pair(&ci), &expected);
    }
}

#[test]
fn golden_overlapping_and_multiple_roots_keep_duplicates_and_priority() {
    let fx = Fx::new();
    fx.touch("z/A.dwg", b"test");
    fx.touch("a/A.dwg", b"test");
    fx.touch("a/A.pdf", b"test");
    let other = fx.base.join("다른도면");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("A.dwg"), b"other").unwrap();
    let other_s = other.to_string_lossy().into_owned();
    fx.scan(&[fx.rootp(), other_s.clone()], &fx.rules);
    let cfg = fx.cfg(json!({"dirs": [other_s, fx.root.join("a").to_string_lossy(), fx.rootp(), fx.rootp()]}));
    let expected = fx.direct(&cfg);
    let (mut ci, _) = fx.shared(&cfg);
    assert_eq!(ci.inventory.read, 0, "열거 없음");
    same(&pair(&ci), &expected);
    assert_eq!(ci.find_files("A", true, None, &mut |_| {}), find_direct("A", &expected.0));
}

#[test]
fn regression_search_and_copy_exclusions_are_different() {
    let fx = Fx::new();
    fx.touch("keep/A.dwg", b"test");
    fx.touch("Old_backup/A.dwg", b"test");
    fx.scan_default();
    for mode in ["search", "copy"] {
        let cfg = fx.cfg(json!({"excl_kws": "old", "excl_mode": mode}));
        let expected = fx.direct(&cfg);
        let (ci, _) = fx.shared(&cfg);
        same(&pair(&ci), &expected);
        assert_eq!(ci.excluded.len(), if mode == "copy" { 1 } else { 0 }, "{mode}");
    }
}

#[test]
fn regression_index_excluded_folders_only_need_missing_scope_scan() {
    let fx = Fx::new();
    fx.touch("keep/A.dwg", b"test");
    fx.touch("archive/B.pdf", b"test");
    let mut rules = fx.rules.clone();
    rules.exclude_classes = vec!["archive".to_string()];
    fx.scan(&[fx.rootp()], &rules);
    let cfg = fx.cfg(json!({}));
    let expected = fx.direct(&cfg);
    let (ci, _) = fx.shared(&cfg);
    same(&pair(&ci), &expected);
    assert_eq!(keys(&ci.inventory.read_paths), keys(&[fx.root.join("archive").to_string_lossy().into_owned()]));
}

#[test]
fn regression_changed_rules_preserve_new_inventory_and_copy_rules() {
    let fx = Fx::new();
    fx.touch("old/A.dwg", b"test");
    fx.touch("keep/B.dwg", b"test");
    fx.scan_default();
    let mut changed = fx.rules.clone();
    changed.exclude_keywords = vec!["old".to_string()];
    save_rules(&changed, Some(&fx.settings)).unwrap();
    let cfg = fx.cfg(json!({"excl_kws": "keep", "excl_mode": "search"}));
    let (ci, _) = fx.shared(&cfg);
    assert_eq!(ci.inventory.read, 0);
    same(&pair(&ci), &fx.direct(&cfg));
}

#[test]
fn regression_changed_directory_and_new_subfolder_only_rescan_changed() {
    let fx = Fx::new();
    fx.touch("keep/OLD.dwg", b"test");
    fx.touch("changed/A.dwg", b"test");
    fx.scan_default();
    fx.touch("changed/NEW.pdf", b"test");
    fx.touch("changed/new/DEEP.dwg", b"test");
    // 파일 시스템 시간 해상도에 기대지 않고 확실히 다른 시각으로
    set_mtime(&fx.root.join("changed"), std::time::SystemTime::now() + std::time::Duration::from_secs(1));
    let cfg = fx.cfg(json!({}));
    let (ci, _) = fx.shared(&cfg);
    let got: HashSet<String> = keys(&ci.inventory.read_paths).into_iter().collect();
    let want: HashSet<String> = [fx.root.join("changed"), fx.root.join("changed/new")].iter().map(|p| path_key(&p.to_string_lossy())).collect();
    assert_eq!(got, want);
    same(&pair(&ci), &fx.direct(&cfg));
}

#[test]
fn edge_new_file_after_loading_is_found_on_miss() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    fx.scan_default();
    let cfg = fx.cfg(json!({}));
    let (mut ci, _) = fx.shared(&cfg);
    let new_path = fx.touch("NEW.dwg", b"test");
    let mut logs: Vec<String> = Vec::new();
    assert_eq!(ci.find_files("NEW", true, None, &mut |m| logs.push(m.to_string())), (vec![new_path], "이름일치".to_string()));
    ci.find_files("MISSING", true, None, &mut |m| logs.push(m.to_string()));
    // 다시 훑기는 한 번뿐
    assert_eq!(logs.iter().filter(|l| l.contains("검색 폴더를 다시 확인합니다")).count(), 1, "{logs:?}");
    assert_eq!(logs.iter().filter(|l| l.contains("[색인] 검색 중:")).count(), 1, "{logs:?}");
}

#[test]
fn edge_deleted_selected_candidate_refreshes_and_keeps_duplicate_order() {
    let fx = Fx::new();
    let deleted = fx.touch("first/A.dwg", b"test");
    let keep = fx.touch("second/A.dwg", b"test");
    fx.scan_default();
    let (mut ci, _) = fx.shared(&fx.cfg(json!({})));
    // 색인을 읽은 뒤 임시 폴더 안에서 지운다(원본은 exists·walk 를 가로채 흉내 냈다)
    std::fs::remove_file(&deleted).unwrap();
    assert_eq!(ci.find_files("A", true, None, &mut |_| {}), (vec![keep], "이름일치".to_string()));
}

#[test]
fn edge_miss_does_not_repeat_uncovered_root_enumeration() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    let other = fx.base.join("미색인");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("B.dwg"), b"b").unwrap();
    fx.scan_default();
    let (mut ci, _) = fx.shared(&fx.cfg(json!({"dirs": [fx.rootp(), other.to_string_lossy()]})));
    let mut logs: Vec<String> = Vec::new();
    ci.find_files("MISSING", true, None, &mut |m| logs.push(m.to_string()));
    let walked: Vec<&String> = logs.iter().filter(|l| l.contains("[색인] 검색 중:")).collect();
    assert_eq!(walked.len(), 1, "{logs:?}");
    assert!(walked[0].ends_with(&fx.rootp()), "{walked:?}");
}

#[test]
fn edge_stale_missing_broken_old_schema_and_partial_records_fall_back() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    let cfg = fx.cfg(json!({}));
    let expected = fx.direct(&cfg);
    let fresh = fx.scan_default().to_json();
    let mut old = fresh.clone();
    old["created_at"] = json!(time_text(now_local() - chrono::Duration::days(8)));
    let mut partial = fresh.clone();
    partial[KEY]["directories"] = json!([{"path": fx.rootp(), "entries": "broken"}]);
    let mut schema = fresh.clone();
    schema["schema"] = json!(999);
    for (name, raw) in [("old", old), ("partial", partial), ("schema", schema), ("rows만", json!({"rows": []}))] {
        fx.write_raw(&raw);
        let (ci, _) = fx.shared(&cfg);
        same(&pair(&ci), &expected);
        assert!(ci.inventory.read > 0, "{name}");
    }
    std::fs::write(&fx.index_file, "{broken").unwrap();
    same(&pair(&fx.shared(&cfg).0), &expected);
    let none = InvEnv { index_file: Some(fx.base.join("no-index.json")), settings_path: Some(fx.settings.clone()) };
    let ci = CopyIndex::build(&cfg, &mut |_| {}, None, &none).unwrap();
    same(&pair(&ci), &expected);
}

#[test]
fn regression_stale_days_setting_is_reused() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    let mut index = fx.scan_default();
    index.meta.insert("created_at".into(), json!(time_text(now_local() - chrono::Duration::days(8))));
    ds::save_index(&index, Some(&fx.index_file)).unwrap();
    ds::save_search_settings(&json!({"stale_days": 0}), Some(&fx.settings)).unwrap();
    let (ci, _) = fx.shared(&fx.cfg(json!({})));
    assert_eq!(ci.inventory.read, 0, "오래됨 끄기 설정");
    assert_eq!(ci.idx.flat.len(), 1);
}

#[test]
fn regression_legacy_dwg_can_reuse_without_first_full_scan() {
    let fx = Fx::new();
    let path = fx.touch("deep/A.dwg", b"test");
    fx.legacy();
    let (mut ci, _) = fx.shared(&fx.cfg(json!({"exts": "DWG"})));
    assert_eq!(ci.inventory.read, 0, "기존 기록 재사용");
    assert_eq!(ci.find_files("A", true, None, &mut |_| {}), (vec![path], "이름일치".to_string()));
    assert!(!ci.refreshed);
    assert!(ci.inventory.legacy);
    assert!(ci.inventory.reused > 0);
}

#[test]
fn regression_legacy_multiple_matches_restore_original_order() {
    let fx = Fx::new();
    fx.touch("z/A.dwg", b"test");
    fx.touch("a/A.dwg", b"test");
    fx.legacy();
    let cfg = fx.cfg(json!({"exts": "dwg"}));
    let expected = fx.direct(&cfg);
    let (mut ci, _) = fx.shared(&cfg);
    let mut logs: Vec<String> = Vec::new();
    assert_eq!(ci.find_files("A", true, None, &mut |m| logs.push(m.to_string())), find_direct("A", &expected.0));
    // 옛 색인은 열거 순서를 모르므로 후보가 둘 이상이면 직접 다시 읽는다
    assert!(ci.refreshed, "{logs:?}");
    assert!(logs.iter().any(|l| l.contains("기존 색인의 중복 순서")), "{logs:?}");
}

#[test]
fn regression_legacy_file_added_during_scan_wins_over_partial_match() {
    let fx = Fx::new();
    fx.touch("A-1_rev.dwg", b"test");
    let mut raw = fx.legacy();
    let exact = fx.touch("A-1.dwg", b"test");
    let ended = now_local() - chrono::Duration::seconds(5);
    raw["created_at"] = json!(time_text(ended));
    raw["elapsed"] = json!(120.0);
    // 폴더는 전체 훑기가 끝나기 전, 이 폴더를 읽은 뒤에 바뀌었다
    let during = local_ts(ds::parse_time(raw["created_at"].as_str().unwrap()).unwrap()) - 30.0;
    set_mtime(&fx.root, ts_time(during));
    fx.write_raw(&raw);
    let cfg = fx.cfg(json!({"exts": "dwg"}));
    let (mut ci, _) = fx.shared(&cfg);
    assert_eq!(ci.inventory.read, 1, "바뀐 폴더 하나만 다시 읽음");
    assert_eq!(ci.find_files("A-1", true, None, &mut |_| {}), (vec![exact], "이름일치".to_string()));
    assert_eq!(ci.find_files("A-1", true, None, &mut |_| {}), find_direct("A-1", &fx.direct(&cfg).0));
}

fn local_ts(dt: chrono::NaiveDateTime) -> f64 {
    dt.and_local_timezone(chrono::Local).earliest().unwrap().timestamp() as f64
}

fn ts_time(secs: f64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(secs)
}

#[test]
fn edge_legacy_start_time_accounts_for_saved_clock_rounding() {
    let fx = Fx::new();
    fx.touch("A-1_rev.dwg", b"test");
    let mut raw = fx.legacy();
    let exact = fx.touch("A-1.dwg", b"test");
    raw["created_at"] = json!(time_text(now_local() - chrono::Duration::seconds(5)));
    let ended = local_ts(ds::parse_time(raw["created_at"].as_str().unwrap()).unwrap());
    for elapsed in [0.0, 120.0, 120.01] {
        raw["elapsed"] = json!(elapsed);
        // elapsed 반올림과 초 단위 created_at 경계 안의 변경은 재사용하지 않는다
        set_mtime(&fx.root, ts_time(ended - elapsed - 0.5));
        fx.write_raw(&raw);
        let (mut ci, _) = fx.shared(&fx.cfg(json!({"exts": "dwg"})));
        assert_eq!(ci.inventory.reused, 0, "elapsed={elapsed}");
        assert_eq!(ci.find_files("A-1", true, None, &mut |_| {}), (vec![exact.clone()], "이름일치".to_string()), "elapsed={elapsed}");
    }
}

#[test]
fn edge_legacy_missing_or_invalid_elapsed_falls_back() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    let raw = fx.legacy();
    let cfg = fx.cfg(json!({"exts": "dwg"}));
    let expected = fx.direct(&cfg);
    // NaN·Infinity 는 JSON 글자로 써 넣는다(서식이 깨진 파일이 되어 읽기 단계에서 걸러진다 — 결과는 같은 "직접 검색")
    for (name, text) in [("없음", None), ("문자열", Some("\"1.0\"")), ("음수", Some("-1")), ("참", Some("true")), ("NaN", Some("NaN")), ("inf", Some("Infinity"))] {
        let mut r = raw.clone();
        r.as_object_mut().unwrap().shift_remove("elapsed");
        let mut body = serde_json::to_string(&r).unwrap();
        if let Some(t) = text {
            body = body.replacen('{', &format!("{{\"elapsed\":{t},"), 1);
        }
        std::fs::write(&fx.index_file, body).unwrap();
        let (ci, _) = fx.shared(&cfg);
        assert_eq!(ci.inventory.reused, 0, "{name}");
        same_idx(&ci.idx, &expected.0);
    }
}

#[test]
fn edge_legacy_incomplete_denied_carried_rules_and_extension_mismatch() {
    let fx = Fx::new();
    fx.touch("keep/A.dwg", b"test");
    fx.touch("old/B.pdf", b"test");
    let fresh = fx.legacy();
    let mut cases: Vec<Value> = Vec::new();
    for (key, val) in [("denied", json!(1)), ("carried", json!(1)), ("ok", json!(false))] {
        let mut raw = fresh.clone();
        raw["root_results"][0][key] = val;
        cases.push(raw);
    }
    let mut raw = fresh.clone();
    raw["dwg_rows"].as_array_mut().unwrap().push(json!(["bad"]));
    cases.push(raw);
    let mut raw = fresh.clone();
    raw["rules_stamp"] = json!("other");
    cases.push(raw);
    for raw in &cases {
        fx.write_raw(raw);
        let cfg = fx.cfg(json!({"exts": "dwg"}));
        let (ci, _) = fx.shared(&cfg);
        assert_eq!(ci.inventory.reused, 0, "{raw}");
        same_idx(&ci.idx, &fx.direct(&cfg).0);
    }
    fx.write_raw(&fresh);
    let cfg = fx.cfg(json!({"exts": "dwg|pdf"}));
    let (ci, _) = fx.shared(&cfg);
    assert_eq!(ci.inventory.reused, 0);
    same_idx(&ci.idx, &fx.direct(&cfg).0);
}

#[test]
fn edge_similar_prefix_and_unrequested_roots_are_not_included() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    let sibling = fx.base.join("도면_다른");
    std::fs::create_dir_all(&sibling).unwrap();
    std::fs::write(sibling.join("B.dwg"), b"b").unwrap();
    fx.scan(&[fx.rootp(), sibling.to_string_lossy().into_owned()], &fx.rules);
    let (ci, _) = fx.shared(&fx.cfg(json!({})));
    let paths: Vec<&String> = ci.idx.flat.iter().map(|(_, p)| p).collect();
    assert_eq!(paths, vec![&fx.root.join("A.dwg").to_string_lossy().into_owned()]);
}

#[test]
fn edge_cancelled_scan_preserves_saved_index_and_copy_stops() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    fx.scan_default();
    let before = std::fs::read(&fx.index_file).unwrap();
    let stop = AtomicBool::new(true);
    let res = ds::scan(&[fx.rootp()], &fx.rules, None, Some(&stop), None, &|_: &str| (true, String::new()), true, Some(&fx.index_file)).unwrap();
    assert!(res.cancelled);
    assert_eq!(std::fs::read(&fx.index_file).unwrap(), before, "취소하면 저장하지 않는다");
    let stop = Arc::new(AtomicBool::new(true));
    let ci = CopyIndex::build(&fx.cfg(json!({})), &mut |_| {}, Some(stop), &fx.env()).unwrap();
    assert!(ci.idx.flat.is_empty());
    assert_eq!(ci.inventory.read, 0, "취소 뒤 열거 금지");
}

#[cfg(unix)]
#[test]
fn edge_partial_access_and_broken_record_use_only_safe_directories() {
    use std::os::unix::fs::PermissionsExt;
    let fx = Fx::new();
    fx.touch("keep/A.dwg", b"test");
    fx.touch("denied/B.dwg", b"test");
    let denied = fx.root.join("denied");
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&denied).is_ok() {
        // 권한을 무시하는 사용자(root)로는 막을 수 없다
        std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o755)).unwrap();
        return;
    }
    let index = fx.scan_default();
    std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(index.meta["root_results"][0]["denied"].as_i64().unwrap() > 0);
    let cfg = fx.cfg(json!({}));
    let (ci, _) = fx.shared(&cfg);
    assert_eq!(keys(&ci.inventory.read_paths), keys(&[denied.to_string_lossy().into_owned()]));
    same(&pair(&ci), &fx.direct(&cfg));
}

#[test]
fn golden_matching_fallback_rules_are_unchanged() {
    let fx = Fx::new();
    for n in ["A-100.dwg", "AB-O00-9.pdf", "XY-7.dxf", "PRE-123_rev.dwg", "z-MID-456.dwg"] {
        fx.touch(n, b"test");
    }
    fx.scan_default();
    let cfg = fx.cfg(json!({}));
    let expected = fx.direct(&cfg);
    for key in ["A-100.dwg", "A-100", "A 100", "A-100 (memo)", "AB-O000-9", "XY-7B", "PRE-123", "MID-456", "none"] {
        // 못 찾으면 다시 훑으므로 키마다 새 공유 색인으로
        let (mut ci, _) = fx.shared(&cfg);
        assert_eq!(ci.find_files(key, true, None, &mut |_| {}), find_direct(key, &expected.0), "{key}");
    }
}

#[test]
fn only_selected_files_are_checked() {
    let fx = Fx::new();
    for i in 0..100 {
        fx.touch(&format!("many/ITEM-{i:03}.dwg"), b"test");
    }
    fx.scan_default();
    let (mut ci, _) = fx.shared(&fx.cfg(json!({})));
    assert_eq!(ci.inventory.read, 0);
    let want = os(fx.root.join("many/ITEM-053.dwg"));
    assert_eq!(ci.find_files("ITEM-053", true, None, &mut |_| {}), (vec![want], "이름일치".to_string()));
    assert!(!ci.refreshed, "후보 하나만 확인하고 다시 훑지 않는다");
}

#[test]
fn regression_schema_two_roundtrip_and_unknown_keys_survive() {
    let fx = Fx::new();
    fx.touch("A.dwg", b"test");
    let mut index = fx.scan_default();
    index.meta.insert("unrelated_setting".into(), json!({"keep": "yes"}));
    let saved = index.to_json();
    assert_eq!(saved["schema"], json!(2));
    ds::save_index(&ds::index_from_json(&saved).unwrap(), Some(&fx.index_file)).unwrap();
    let loaded = ds::load_index(&fx.index_file).unwrap();
    assert_eq!(loaded.meta[KEY], saved[KEY]);
    assert_eq!(loaded.meta["unrelated_setting"], json!({"keep": "yes"}));
    assert_eq!(ds::search(Some(loaded.dwg()), "A", "", 500).total, 1);
}

/// 새 통합 문서 — 머리글 "도면번호"와 두 줄
fn input_book(path: &Path) {
    let mut wb = rust_xlsxwriter::Workbook::new();
    let ws = wb.add_worksheet();
    ws.write_string(0, 0, "도면번호").unwrap();
    ws.write_string(1, 0, "A").unwrap();
    ws.write_string(2, 0, "B").unwrap();
    wb.save(path).unwrap();
}

fn read_cells(path: &str) -> Vec<Vec<Option<String>>> {
    let mut wb = super::xlsx::Xlsx::open(Path::new(path)).unwrap();
    let ws = wb.load_sheet(None).unwrap();
    (1..=ws.max_row()).map(|r| (1..=ws.max_column()).map(|c| ws.value(&wb, r, c).map(|v| v.py_str())).collect()).collect()
}

fn copied(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect()
}

#[test]
fn golden_workbook_and_copy_results_match_direct_search() {
    let fx = Fx::new();
    fx.touch("first/A.dwg", b"first");
    fx.touch("second/A.dwg", b"second");
    fx.touch("old/B.dwg", b"old");
    fx.scan_default();
    let book = fx.base.join("input.xlsx");
    input_book(&book);
    let make = |copy_dir: &str| {
        process_cfg(&json!({"dirs": [fx.rootp()], "exts": "dwg|pdf|dxf", "excel": book.to_string_lossy(), "source_col": "A", "write_col": "C", "status_col": "H",
                            "do_copy": true, "copy_all": true, "excl_kws": "old", "excl_mode": "copy", "copy_dir": copy_dir}))
    };
    let run = |name: &str, env: &InvEnv| {
        let stop = Arc::new(AtomicBool::new(false));
        let r = super::process::process(&make(name), &mut |_| {}, &stop, &mut |_, _| {}, env).unwrap();
        let rows = read_cells(&r.out);
        let files = copied(&fx.base.join(name));
        (r, rows, files)
    };
    // 직접 검색: 색인 파일이 없는 환경
    let direct_env = InvEnv { index_file: Some(fx.base.join("없음.json")), settings_path: Some(fx.settings.clone()) };
    let (before, rows, files) = run("direct", &direct_env);
    let (after, actual_rows, actual_files) = run("shared", &fx.env());
    assert_eq!(actual_rows, rows);
    assert_eq!(actual_files, files);
    assert!(!files.is_empty());
    for (a, b) in [(after.ok, before.ok), (after.multi, before.multi), (after.miss, before.miss), (after.cp_ok, before.cp_ok), (after.cp_skip, before.cp_skip), (after.cp_excl, before.cp_excl), (after.cp_fail, before.cp_fail)] {
        assert_eq!(a, b);
    }
    // 규칙 설정은 그대로(시험이 설정 파일을 읽기만 했는지)
    assert_eq!(load_rules(Some(&fx.settings)).exclude_classes, fx.rules.exclude_classes);
}
