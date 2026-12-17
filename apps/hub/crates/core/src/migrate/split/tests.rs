//! DrawBOM → ErgoHub 복사 시험(R0688) — 임시 폴더와 지어낸 표본만 쓴다. 실제 `%APPDATA%`·사용자 자료는 열지 않는다.
//! 환경(APPDATA 등)은 `EnvGuard` 로 임시 폴더에 돌린다.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{json, Value};
use tempfile::TempDir;

use super::*;
use crate::migrate::location;
use crate::testutil::EnvGuard;

pub(crate) struct Env {
    pub(crate) g: EnvGuard,
    td: TempDir,
    appdata: PathBuf,
}

impl Env {
    pub(crate) fn old(&self) -> PathBuf {
        self.appdata.join("DrawBOM")
    }
    pub(crate) fn now(&self) -> PathBuf {
        self.appdata.join("ErgoHub")
    }
}

pub(crate) fn env() -> Env {
    let td = tempfile::Builder::new().prefix("hub_split_").tempdir().unwrap();
    let appdata = td.path().join("AppData");
    fs::create_dir_all(&appdata).unwrap();
    let g = EnvGuard::new(&[
        (paths::ENV_USER_DIR, None),
        (paths::ENV_PORTABLE_BASE, Some(td.path().join("설치 없음").to_str().unwrap())),
        ("APPDATA", Some(appdata.to_str().unwrap())),
        ("LOCALAPPDATA", Some(td.path().join("Local").to_str().unwrap())),
        ("USERNAME", Some("가짜사용자")),
        ("COMPUTERNAME", Some("PC-시험")),
    ]);
    paths::reset_location_cache();
    Env { g, td, appdata }
}

pub(crate) fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// 폴더 안 모든 것의 (이름 → 내용 해시 대신 내용·수정 시각) — 건드렸는지 가리는 사진. 폴더도 이름만 남긴다
pub(crate) fn snap(root: &Path) -> BTreeMap<String, (Option<Vec<u8>>, Option<SystemTime>)> {
    fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, (Option<Vec<u8>>, Option<SystemTime>)>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if p.is_dir() {
                out.insert(format!("{rel}/"), (None, None));
                walk(root, &p, out);
            } else {
                out.insert(rel, (fs::read(&p).ok(), fs::metadata(&p).and_then(|m| m.modified()).ok()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn names(root: &Path) -> Vec<String> {
    snap(root).keys().filter(|k| !k.ends_with('/')).cloned().collect()
}

/// DrawBOM 자리를 본뜬 지어낸 표본
fn make_old(old: &Path) {
    put(old, "settings.json", r#"{"format": 1, "ui": {"tab": "todo"}}"#);
    put(old, "settings.json.lock", "x");
    put(old, "data/todo/board.json", r#"{"week_start": 1, "columns": []}"#);
    put(old, "data/todo/tasks/t1.json", r#"{"id": "t1", "title": "시험 할 일"}"#);
    put(old, "data/todo/board.json.broken_20261101_100000", "깨진 것");
    put(old, "data/shortcuts.json", "{}");
    put(old, "data/drawing_search/index.json", r#"{"schema": 2}"#);
    put(old, "legacy/drawing_search_list.json", "[]");
    put(old, "bomcheck/규칙.yaml", "a: 1\n");
    put(old, "bomcheck/ERP열.json", "{\"가품번\": \"pn\"}");
    put(old, "bomcheck/기본규칙.yaml", "종류: {}\n");
    put(old, "migrated_from_mdesign.json", "{}");
    // 복사하지 않을 것
    put(old, "backups/settings_20261101.zip", "zip");
    put(old, "backups/raw/settings.json", "{}");
    put(old, "feedback_outbox/req1.md", "미전송");
    put(old, "float_bundle.json", r#"{"off": true}"#);
    put(old, "webview/cache.bin", "w");
    put(old, ".drawbom_owner.json", "{}");
    put(old, "data/x.tmp", "t");
}

pub(crate) fn json_of(p: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

/// 새 자리의 설정 = 옛 설정 + `ui.look` 하나
fn assert_only_look_added(new: &Path, old: &Path) {
    let mut want = json_of(&old.join("settings.json"));
    want["ui"]["look"] = json!("drawbom");
    assert_eq!(json_of(&new.join("settings.json")), want);
}

const COPIED: [&str; 10] = [
    "bomcheck/ERP열.json",
    "bomcheck/규칙.yaml",
    "bomcheck/기본규칙.yaml",
    "data/drawing_search/index.json",
    "data/shortcuts.json",
    "data/todo/board.json",
    "data/todo/tasks/t1.json",
    "legacy/drawing_search_list.json",
    "migrated_from_mdesign.json",
    "settings.json",
];

#[test]
fn copies_when_only_old_place_exists() {
    let e = env();
    make_old(&e.old());
    let before = snap(&e.old());
    let rep = run_if_needed().unwrap().expect("복사해야 한다");
    // 복사한 것은 정해진 열 개 + 표식
    let mut got = names(&e.now());
    assert!(got.contains(&MARKER_FILE.to_string()));
    got.retain(|n| n != MARKER_FILE);
    assert_eq!(got, COPIED.to_vec());
    assert_eq!(rep.files, 10);
    assert_only_look_added(&e.now(), &e.old());
    for rel in COPIED.into_iter().filter(|r| *r != "settings.json") {
        assert_eq!(fs::read(e.now().join(rel)).unwrap(), fs::read(e.old().join(rel)).unwrap(), "{rel}");
    }
    // 안 가져온 것의 수가 표식에 남는다
    assert_eq!(rep.skipped.get("backups"), Some(&2));
    assert_eq!(rep.skipped.get("feedback_outbox"), Some(&1));
    assert_eq!(rep.skipped.get("webview"), Some(&1));
    assert_eq!(rep.skipped.get("float_bundle.json"), Some(&1));
    assert_eq!(rep.skipped.get("tmp_lock"), Some(&2)); // settings.json.lock · data/x.tmp
    assert_eq!(rep.skipped.get("broken"), Some(&1));
    assert_eq!(rep.skipped.get(owner::OWNER_FILE), Some(&1));
    // 표식: 언제·어디서·파일 수
    let m: Value = serde_json::from_str(&fs::read_to_string(e.now().join(MARKER_FILE)).unwrap()).unwrap();
    assert_eq!(m["kind"], KIND);
    assert_eq!(m["files"], 10);
    assert_eq!(m["source"], e.old().display().to_string());
    assert_eq!(m["source_is"], "default");
    assert!(m["time"].as_str().unwrap().len() == 19, "{m}");
    assert!(m["location_json"].is_null());
    // 임시 자리는 남지 않고, 옛 자리는 한 바이트·수정 시각도 안 바뀐다
    assert!(!tmp_of(&e.now(), TMP_SUFFIX).exists());
    assert_eq!(snap(&e.old()), before);
    // 두 번째 실행은 아무것도 안 한다(새 자리가 이미 있음)
    let again = snap(&e.now());
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
    assert_eq!(snap(&e.now()), again);
    drop(e.g);
}

#[test]
fn leaves_alone_when_both_exist() {
    let e = env();
    make_old(&e.old());
    put(&e.now(), "settings.json", r#"{"mine": true}"#);
    let (old_before, new_before) = (snap(&e.old()), snap(&e.now()));
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
    assert_eq!(snap(&e.old()), old_before);
    assert_eq!(snap(&e.now()), new_before); // 표식도 임시 자리도 없다
    assert!(!tmp_of(&e.now(), TMP_SUFFIX).exists());
}

#[test]
fn nothing_when_old_place_missing_or_without_data() {
    let e = env();
    assert_eq!(run_if_needed().unwrap(), Err(Skip::NoData)); // 옛 자리 없음
    assert!(!e.now().exists(), "빈 새 자리는 만들지 않는다 — 이어서 평소처럼 시작한다");
    put(&e.old(), "location.json", "{}");
    put(&e.old(), "float_bundle.json", "{}");
    put(&e.old(), "backups/a.zip", "z");
    assert_eq!(run_if_needed().unwrap(), Err(Skip::NoData)); // 복사할 것이 없음
    assert!(!e.now().exists());
}

#[test]
fn empty_new_folder_counts_as_missing() {
    let e = env();
    make_old(&e.old());
    fs::create_dir_all(e.now()).unwrap();
    assert!(run_if_needed().unwrap().is_ok());
    assert!(e.now().join("settings.json").is_file());
}

#[test]
fn failure_in_the_middle_leaves_no_half_copy_and_retries_next_time() {
    let e = env();
    make_old(&e.old());
    let before = snap(&e.old());
    let plan = plan().unwrap();
    let calls = std::cell::Cell::new(0);
    let flaky = |a: &Path, b: &Path| -> io::Result<()> {
        calls.set(calls.get() + 1);
        if calls.get() == 4 {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "다른 프로그램이 쓰는 중"));
        }
        copy_default(a, b)
    };
    let err = run_plan_with(&plan, &flaky).unwrap_err();
    assert!(err.contains("복사하지 못했습니다") && err.contains("다른 프로그램이 쓰는 중") && err.contains("DrawBOM 의 자료는 그대로"), "{err}");
    assert!(err.contains("빈 자리로 시작하지 않으려고"), "{err}");
    assert!(!e.now().exists(), "반쪽 새 자리가 생기면 안 된다");
    assert!(!tmp_of(&e.now(), TMP_SUFFIX).exists(), "임시 자리도 치운다");
    assert_eq!(snap(&e.old()), before);
    // 다음 실행에 처음부터 다시
    let rep = run_if_needed().unwrap().unwrap();
    assert_eq!(rep.files, 10);
    assert!(e.now().join(MARKER_FILE).is_file());
}

#[test]
fn size_mismatch_after_copy_is_a_failure() {
    let e = env();
    make_old(&e.old());
    let plan = plan().unwrap();
    // 복사기가 반쪽만 쓴다 → 검증이 잡는다
    let half = |a: &Path, b: &Path| -> io::Result<()> {
        let t = fs::read(a)?;
        fs::write(b, &t[..t.len() / 2])
    };
    let err = run_plan_with(&plan, &half).unwrap_err();
    assert!(err.contains("복사 검증 실패"), "{err}");
    assert!(!e.now().exists() && !tmp_of(&e.now(), TMP_SUFFIX).exists());
}

#[test]
fn stale_copy_leftover_is_cleared() {
    let e = env();
    make_old(&e.old());
    put(&tmp_of(&e.now(), TMP_SUFFIX), "settings.json", "지난번 반쪽");
    put(&tmp_of(&e.now(), TMP_SUFFIX), "남은파일.txt", "x");
    run_if_needed().unwrap().unwrap();
    assert!(!tmp_of(&e.now(), TMP_SUFFIX).exists());
    assert!(!e.now().join("남은파일.txt").exists());
    assert_only_look_added(&e.now(), &e.old());
}

#[test]
fn location_json_pointing_elsewhere_copies_that_folder_and_does_not_carry_the_pointer() {
    let e = env();
    // DrawBOM 의 기본 자리에는 오래된 자료, 지정한 폴더에는 지금 쓰는 자료
    let shared = e.td.path().join("공유 자료");
    put(&e.old(), "settings.json", r#"{"where": "기본 자리(안 쓰는 것)"}"#);
    put(&e.old(), "location.json", &format!("{{\"user_root\": {}}}", serde_json::to_string(shared.to_str().unwrap()).unwrap()));
    put(&shared, "settings.json", r#"{"where": "지정한 폴더"}"#);
    put(&shared, "data/todo/board.json", "{}");
    put(&shared, ".drawbom_owner.json", "{}");
    let (old_before, shared_before) = (snap(&e.old()), snap(&shared));
    let rep = run_if_needed().unwrap().unwrap();
    assert!(rep.location_used);
    assert_eq!(rep.location_json.as_deref(), shared.to_str());
    assert_only_look_added(&e.now(), &shared);
    assert!(!e.now().join("location.json").exists(), "가리킴을 가져오면 허브가 DrawBOM 폴더를 같이 쓴다");
    assert!(!e.now().join(owner::OWNER_FILE).exists());
    assert!(e.now().join("data/todo/board.json").is_file());
    // 두 곳 모두 건드리지 않았다
    assert_eq!(snap(&e.old()), old_before);
    assert_eq!(snap(&shared), shared_before);
    // 허브는 이제 새 기본 자리를 쓴다 — 지정 폴더가 아니라
    paths::reset_location_cache();
    assert_eq!(paths::user_root().unwrap(), e.now());
    assert_eq!(paths::location_chosen(), None);
    let m: Value = serde_json::from_str(&fs::read_to_string(e.now().join(MARKER_FILE)).unwrap()).unwrap();
    assert_eq!(m["source_is"], "location_json");
    assert_eq!(m["location_json"], shared.to_str().unwrap());
    assert!(rep.notice_text().contains("그 지정은 가져오지 않았습니다"));
    paths::reset_location_cache();
}

/// DrawBOM 이 정한 저장 위치에 닿지 않으면 기본 자리의 옛 사본을 복사하지 않고 실패로 끝낸다(기본 자리에 자료가 없어도). 닿으면 다음 실행에 그 폴더를 복사한다
#[test]
fn regression_an_unreachable_location_json_fails_instead_of_copying_the_stale_default() {
    let e = env();
    let gone = e.td.path().join("사라진 폴더");
    put(&e.old(), "location.json", &json!({"user_root": &gone}).to_string());
    for with_data in [false, true] {
        if with_data {
            put(&e.old(), "settings.json", r#"{"where": "기본 자리"}"#);
        }
        let before = snap(&e.old());
        let err = run_if_needed().unwrap_err();
        assert!(err.contains(gone.to_str().unwrap()) && err.contains("DrawBOM 설정에서 저장 위치를 바꾸세요"), "{err}");
        assert!(!e.now().exists() && !tmp_of(&e.now(), TMP_SUFFIX).exists());
        assert_eq!(snap(&e.old()), before);
    }
    put(&gone, "settings.json", r#"{"where": "지정한 폴더"}"#);
    assert!(run_if_needed().unwrap().unwrap().location_used);
    assert_only_look_added(&e.now(), &gone);
    paths::reset_location_cache();
}

/// 새 자리에 자료가 있으면 저장 위치에 닿지 않아도 그 자료로 시작하고, 지정이 기본 자리 자신이면 보통처럼 복사한다
#[test]
fn edge_location_json_does_not_matter_with_hub_data_or_when_it_names_the_default() {
    let e = env();
    put(&e.old(), "settings.json", "{}");
    put(&e.old(), "location.json", &json!({"user_root": e.old()}).to_string());
    let rep = run_if_needed().unwrap().unwrap();
    assert!(!rep.location_used && !rep.notice_text().contains("저장 위치"), "{}", rep.notice_text());
    put(&e.old(), "location.json", &json!({"user_root": e.td.path().join("사라진 폴더")}).to_string());
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
    paths::reset_location_cache();
}

#[test]
fn portable_copies_inside_the_install_folder_only() {
    let e = env();
    let base = e.td.path().join("설치 폴더");
    put(&base, paths::PORTABLE_MARK, "{}");
    put(&base, "DrawBOM_data/settings.json", r#"{"demo": true}"#);
    put(&base, "DrawBOM_data/data/todo/board.json", "{}");
    put(&base, "DrawBOM_data/webview/Default/x", "w");
    // 같은 PC 의 %APPDATA%\DrawBOM 은 시연판이 보지도 쓰지도 않는다
    make_old(&e.old());
    let appdata_before = snap(&e.appdata);
    let mut g = e.g;
    g.set(paths::ENV_PORTABLE_BASE, Some(base.to_str().unwrap()));
    let rep = run_if_needed().unwrap().unwrap();
    assert!(rep.portable);
    assert_eq!(names(&base.join("ErgoHub_data")), vec!["data/todo/board.json".to_string(), "settings.json".into(), MARKER_FILE.into()]);
    assert_only_look_added(&base.join("ErgoHub_data"), &base.join("DrawBOM_data"));
    assert_eq!(snap(&e.appdata), appdata_before, "%APPDATA% 는 그대로");
    assert!(base.join("DrawBOM_data/settings.json").is_file(), "옛 시연판 폴더는 남는다");
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
    drop(g);
}

#[test]
fn forced_user_dir_skips() {
    let e = env();
    make_old(&e.old());
    let new = e.now();
    let forced = e.td.path().join("시험 자리");
    let mut g = e.g;
    g.set(paths::ENV_USER_DIR, Some(forced.to_str().unwrap()));
    assert_eq!(plan(), None);
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Elsewhere));
    assert!(!new.exists());
}

#[test]
fn after_the_copy_hub_writes_only_into_its_own_place() {
    let e = env();
    make_old(&e.old());
    run_if_needed().unwrap().unwrap();
    let old_before = snap(&e.old());
    paths::reset_location_cache();
    // 허브가 하는 쓰기들: 설정 저장·사용자 자리 파일·할 일 자리·백업 자리·피드백 보관함 경로
    assert_eq!(paths::user_root().unwrap(), e.now());
    settings::update_section("ui", &json!({"probe": 1}), None).unwrap();
    fs::write(paths::user_path("data/todo/probe.json").unwrap(), "{}").unwrap();
    fs::write(paths::user_path("backups/probe.zip").unwrap(), "z").unwrap();
    assert!(crate::feedback::outbox_dir().starts_with(e.now()) || crate::feedback::outbox_dir() == e.now().join("feedback_outbox"));
    assert!(crate::diagnostics::Recorder::with_defaults().path.starts_with(e.td.path().join("Local").join("ErgoHub")));
    assert!(crate::update_mark::update_root().starts_with(e.td.path().join("Local").join("ErgoHub")));
    assert!(!e.td.path().join("Local").join("DrawBOM").exists());
    // 위치 글이 가리키는 자리도 허브 것
    assert_eq!(paths::default_root(), e.now());
    assert_eq!(snap(&e.old()), old_before, "옛 자리는 한 바이트도 안 바뀐다");
    paths::reset_location_cache();
}

#[test]
fn drawbom_folders_cannot_be_chosen_as_hub_storage() {
    let e = env();
    make_old(&e.old());
    let other = e.td.path().join("내 서버 폴더");
    fs::create_dir_all(&other).unwrap();
    // DrawBOM 기본 자리·그 안
    let p = location::plan_with(e.old().to_str().unwrap(), &|_| false).unwrap();
    assert!(p.drawbom && p.blocked && p.warnings.iter().any(|w| w.contains("DrawBOM 이 쓰는")));
    let p = location::plan_with(e.old().join("data").to_str().unwrap(), &|_| false).unwrap();
    assert!(p.drawbom && p.blocked);
    assert!(matches!(location::set_location(Some(&e.old())), Err(location::LocationError::Value(_))));
    assert!(!e.now().join(paths::LOCATION_FILE).exists());
    // 복사 때 DrawBOM 이 지정해 둔 폴더도 같다
    let shared = e.td.path().join("공유 자료");
    put(&e.old(), "location.json", &format!("{{\"user_root\": {}}}", serde_json::to_string(shared.to_str().unwrap()).unwrap()));
    put(&shared, "settings.json", "{}");
    run_if_needed().unwrap().unwrap();
    paths::reset_location_cache();
    let p = location::plan_with(shared.to_str().unwrap(), &|_| false).unwrap();
    assert!(p.drawbom && p.blocked);
    // 보통 폴더는 고를 수 있다
    let p = location::plan_with(other.to_str().unwrap(), &|_| false).unwrap();
    assert!(!p.drawbom && !p.blocked);
    paths::reset_location_cache();
}

#[test]
fn symlinks_are_skipped_not_followed() {
    #[cfg(unix)]
    {
        let e = env();
        make_old(&e.old());
        let outside = e.td.path().join("바깥");
        put(&outside, "비밀.txt", "s");
        std::os::unix::fs::symlink(&outside, e.old().join("링크")).unwrap();
        let rep = run_if_needed().unwrap().unwrap();
        assert_eq!(rep.skipped.get("symlink"), Some(&1));
        assert!(!e.now().join("링크").exists());
    }
}

/// 사용자가 허브에서 색을 골라 `ui.look` 을 지운 뒤에는 다음 실행이 되살리지 않고, 옛 자리는 그대로다
#[test]
fn regression_the_next_run_does_not_bring_the_look_back() {
    let e = env();
    make_old(&e.old());
    let old_before = snap(&e.old());
    run_if_needed().unwrap().unwrap();
    put(&e.now(), "settings.json", r#"{"ui": {"tab": "todo"}}"#);
    let new_before = snap(&e.now());
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
    assert_eq!(snap(&e.now()), new_before);
    assert_eq!(snap(&e.old()), old_before);
}

/// 설정 파일이 없으면 그 칸만 있는 설정이 생기고, 나머지는 읽을 때 기본값이 채운다
#[test]
fn edge_without_settings_only_the_look_is_written() {
    let e = env();
    put(&e.old(), "data/shortcuts.json", "{}");
    run_if_needed().unwrap().unwrap();
    let p = e.now().join("settings.json");
    assert_eq!(json_of(&p), json!({"ui": {"look": "drawbom"}}));
    let (mut data, err) = settings::load_ex(Some(&p), true).unwrap();
    assert_eq!(data.as_object_mut().unwrap().shift_remove("ui"), Some(json!({"look": "drawbom"})));
    assert_eq!((data, err), (settings::defaults(), String::new()));
    assert!(!e.old().join("settings.json").exists());
}

/// 깨졌거나 더 새 형식인 설정은 한 바이트도 안 바꾸고 복사만 한다
#[test]
fn edge_broken_or_newer_settings_are_copied_untouched() {
    for text in [r#"{"ui": {"tab": "#, "[1, 2]", "", r#"{"schema": 99, "ui": {}}"#] {
        let e = env();
        put(&e.old(), "settings.json", text);
        run_if_needed().unwrap().unwrap();
        assert_eq!(fs::read_to_string(e.now().join("settings.json")).unwrap(), text);
        assert_eq!(names(&e.now()), vec!["settings.json".to_string(), MARKER_FILE.into()], "{text}");
    }
}

/// 테마를 쓰던 사용자의 설정: `ui.look` 만 더해지고(BOM 은 허브 형식대로 빠진다) 곁가지 파일(`.prev`·`.lock`)이 없으며 옛 자리는 그대로다
#[test]
fn golden_the_copied_settings_gain_only_the_look() {
    let e = env();
    put(&e.old(), "settings.json", "\u{feff}{\"ui\": {\"theme\": {\"preset\": \"cad\", \"gen\": 2}, \"font_scale\": 1.2}, \"모르는 칸\": [1, 2.50, null]}");
    let before = snap(&e.old());
    run_if_needed().unwrap().unwrap();
    assert_eq!(
        json_of(&e.now().join("settings.json")),
        // 숫자는 적힌 글자 그대로 남는다(2.50)
        serde_json::from_str::<Value>(r#"{"ui": {"theme": {"preset": "cad", "gen": 2}, "font_scale": 1.2, "look": "drawbom"}, "모르는 칸": [1, 2.50, null]}"#).unwrap()
    );
    assert_eq!(names(&e.now()), vec!["settings.json".to_string(), MARKER_FILE.into()]);
    assert_eq!(snap(&e.old()), before);
}

/// 복사가 실패한 실행에서 다른 코드가 허브 자리에 빈 폴더를 만들어도, 저장 위치에 닿으면 다음 실행이 복사한다
#[test]
fn regression_empty_folders_left_by_a_failed_run_do_not_block_the_copy() {
    let e = env();
    let gone = e.td.path().join("사라진 폴더");
    put(&e.old(), "location.json", &json!({"user_root": &gone}).to_string());
    assert!(run_if_needed().is_err());
    paths::user_path("data/todo/tasks/t1.json").unwrap();
    paths::user_path("data/shortcuts.json").unwrap();
    assert!(e.now().join("data/todo/tasks").is_dir());
    assert!(run_if_needed().is_err(), "아직 닿지 않으면 또 실패한다");
    put(&gone, "settings.json", "{}");
    put(&gone, "data/todo/board.json", "{}");
    assert!(run_if_needed().unwrap().unwrap().location_used);
    assert_eq!(names(&e.now()), vec!["data/todo/board.json".to_string(), "settings.json".into(), MARKER_FILE.into()]);
    assert!(!e.now().join("data/todo/tasks").exists());
}

/// 빈 폴더 사이에 파일이 하나라도 있으면(0바이트여도) 허브 자료로 보고 아무것도 지우지 않는다
#[test]
fn edge_one_file_among_empty_folders_means_already() {
    let e = env();
    make_old(&e.old());
    fs::create_dir_all(e.now().join("data/todo/tasks")).unwrap();
    put(&e.now(), "data/z/깊은/빈 파일", "");
    let before = snap(&e.now());
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
    assert_eq!(snap(&e.now()), before);
    assert!(remove_empty_dirs(&e.now()).is_err());
    assert!(e.now().join("data/z/깊은/빈 파일").is_file());
}

/// 저장 위치 폴더가 다른 사용자의 것이면 DrawBOM 처럼 기본 자리를 쓴다
#[test]
fn regression_another_users_location_copies_the_default_place() {
    let mut e = env();
    make_old(&e.old());
    let shared = e.td.path().join("공유 자료");
    put(&shared, "settings.json", r#"{"where": "다른 사용자"}"#);
    e.g.set("USERNAME", Some("다른사용자"));
    owner::claim(&shared).unwrap();
    e.g.set("USERNAME", Some("가짜사용자"));
    put(&e.old(), "location.json", &json!({"user_root": &shared}).to_string());
    let before = snap(&shared);
    let rep = run_if_needed().unwrap().unwrap();
    assert!(!rep.location_used && !rep.notice_text().contains("저장 위치"), "{}", rep.notice_text());
    assert_only_look_added(&e.now(), &e.old());
    assert_eq!(snap(&shared), before);
}

/// [DrawBOM 자료 없이 시작]: 고르는 것만으로 허브 자리가 생기지 않고, 그 뒤로는 자료에 닿아도 복사하지 않는다. 가져오기로 합치면 보통 허브가 된다
#[test]
fn golden_starting_without_drawbom_data_lasts_until_the_import() {
    let e = env();
    let gone = e.td.path().join("사라진 폴더");
    put(&e.old(), "location.json", &json!({"user_root": &gone}).to_string());
    let err = run_if_needed().unwrap_err();
    assert!(err.contains("[DrawBOM 자료 없이 시작]"), "{err}");
    choose_empty().unwrap();
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Declined));
    put(&gone, "data/todo/tasks/d1.json", r#"{"id": "d1", "title": "시험 할 일"}"#);
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Declined));
    assert!(!e.now().exists());
    put(&e.now(), "settings.json", "{}"); // 빈 허브로 쓰기 시작
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Declined));
    crate::migrate::import::request().unwrap();
    assert_eq!(crate::migrate::import::run_if_requested().unwrap().unwrap().level, "ok");
    assert!(e.now().join("data/todo/tasks/d1.json").is_file());
    assert_eq!(run_if_needed().unwrap(), Err(Skip::Already));
}

/// 고른 기록이 깨졌거나 다른 허브 자리의 것이면 보통처럼 복사한다
#[test]
fn edge_a_broken_or_foreign_choice_is_ignored() {
    let e = env();
    make_old(&e.old());
    let f = empty_file();
    put(f.parent().unwrap(), "start_without_drawbom.json", "깨짐");
    assert!(!is_empty_chosen(&e.now()));
    put(f.parent().unwrap(), "start_without_drawbom.json", &json!({"root": e.td.path().join("다른 자리")}).to_string());
    assert!(run_if_needed().unwrap().is_ok());
    forget_empty(&e.now());
    assert!(f.is_file());
}
