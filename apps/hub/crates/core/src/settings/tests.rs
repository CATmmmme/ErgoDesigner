//! 설정 시험 — 원본 tests/test_drawbom_settings_read_guard.py(읽지 못한 설정의 덮어쓰기 방지 [사용자 2026-11-13]) 의 설정 쪽
//! 사례를 옮기고, 파이썬 판이 쓴 파일(`testdata/settings_*.json`, `testdata/make_fixtures.py` 로 뽑음)과 바이트로 견준다.
//! `settings_io`(내보내기·가져오기, W9) 쪽 사례는 그 모듈과 함께 옮긴다. 모든 입출력은 임시 폴더 안에서만 한다.

use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const CHANGE: &str = "changed";

fn td() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn sf(d: &tempfile::TempDir) -> PathBuf {
    d.path().join(SETTINGS_FILE)
}

fn change() -> Value {
    json!({"last_export_dir": CHANGE})
}

fn expected() -> Value {
    deep_merge(&defaults(), &json!({"bom_compare": change()}))
}

fn broken(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(p.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|f| f.file_name().unwrap().to_string_lossy().starts_with("settings.json.broken_"))
        .collect();
    v.sort();
    v
}

fn prev(p: &Path) -> PathBuf {
    PathBuf::from(format!("{}{}", p.display(), PREV_SUFFIX))
}

fn write_count() -> u32 {
    WRITE_HOOK.with(|h| h.borrow().1)
}

fn set_write_fail(fail: bool) {
    WRITE_HOOK.with(|h| *h.borrow_mut() = (fail, 0));
}

#[derive(Clone, Copy, Debug)]
enum Op {
    UpdateSection,
    Modify,
    Save,
}
const OPS: [Op; 3] = [Op::UpdateSection, Op::Modify, Op::Save];

fn run(p: &Path, op: Op) -> Result<(), Error> {
    match op {
        Op::UpdateSection => update_section("bom_compare", &change(), Some(p)).map(|_| ()),
        Op::Modify => modify(
            |d| {
                d["bom_compare"].as_object_mut().unwrap().insert("last_export_dir".into(), json!(CHANGE));
            },
            Some(p),
        )
        .map(|_| ()),
        Op::Save => save(&expected(), Some(p)),
    }
}

fn read_json(p: &Path) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}

/// 권한을 빼서 읽기·만들기를 막는 시험은 root 에서는 막히지 않으므로 건너뛴다.
#[cfg(unix)]
fn permissions_enforced(d: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let probe = d.join("probe");
    fs::write(&probe, b"x").unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o000)).unwrap();
    let blocked = fs::read(&probe).is_err();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o600)).unwrap();
    blocked
}

// ── 원본 test_golden_broken_original_preserved_before_saving
#[test]
fn golden_broken_original_preserved_before_saving() {
    for op in OPS {
        for raw in [&b"{\"bad\":"[..], b"[]", b"null", b"\xff"] {
            for previous in [None, Some(&b"last good copy"[..])] {
                let d = td();
                let p = sf(&d);
                fs::write(&p, raw).unwrap();
                if let Some(pv) = previous {
                    fs::write(prev(&p), pv).unwrap();
                }
                run(&p, op).unwrap();
                assert_eq!(read_json(&p), expected(), "{op:?} {raw:?}");
                let b = broken(&p);
                assert_eq!(b.len(), 1, "{op:?} {raw:?}");
                let name = b[0].file_name().unwrap().to_string_lossy().into_owned();
                let stamp = name.strip_prefix("settings.json.broken_").unwrap();
                assert!(stamp.len() == 15 && stamp.as_bytes()[8] == b'_' && stamp.bytes().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit()), "{name}");
                assert_eq!(fs::read(&b[0]).unwrap(), raw);
                match previous {
                    None => assert!(!prev(&p).exists()),
                    Some(pv) => assert_eq!(fs::read(prev(&p)).unwrap(), pv),
                }
            }
        }
    }
}

// ── 원본 test_regression_read_oserror_never_writes_defaults / test_golden_nonstrict_read_failure_returns_defaults_and_old_message
// 읽기 거부는 권한으로 만든다(원본은 Path.read_bytes 를 가로챈다). transient(첫 읽기만 실패)는 재현할 수 없어 옮기지 않았다.
#[cfg(unix)]
#[test]
fn read_oserror_never_writes_defaults() {
    use std::os::unix::fs::PermissionsExt;
    let probe = td();
    if !permissions_enforced(probe.path()) {
        return;
    }
    for op in OPS {
        let d = td();
        let p = sf(&d);
        let raw = br#"{"schema": 1, "custom": {"keep": true}}"#;
        fs::write(&p, raw).unwrap();
        fs::write(prev(&p), b"previous").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).unwrap();
        let err = run(&p, op).unwrap_err();
        assert!(matches!(&err, Error::Io(e) if e.kind() == io::ErrorKind::PermissionDenied), "{op:?}: {err}");
        assert!(err.to_string().contains("설정 파일을 읽지 못했습니다(PermissionError: "), "{err}");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(fs::read(&p).unwrap(), raw);
        assert_eq!(fs::read(prev(&p)).unwrap(), b"previous");
        assert!(broken(&p).is_empty());
    }
}

#[cfg(unix)]
#[test]
fn nonstrict_read_failure_returns_defaults_and_old_message() {
    use std::os::unix::fs::PermissionsExt;
    let probe = td();
    if !permissions_enforced(probe.path()) {
        return;
    }
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"custom": "keep"}"#).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).unwrap();
    let (data, msg) = load_ex(Some(&p), false).unwrap();
    assert_eq!(data, defaults());
    assert!(msg.starts_with("설정 파일을 읽지 못해 기본값을 씁니다(PermissionError: "), "{msg}");
    assert_eq!(load(Some(&p)), defaults());
    fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read(&p).unwrap(), br#"{"custom": "keep"}"#);
}

// ── 원본 test_edge_missing_settings_creates_new_file
#[test]
fn missing_settings_creates_new_file() {
    for op in OPS {
        let d = td();
        let p = sf(&d);
        run(&p, op).unwrap();
        assert_eq!(read_json(&p), expected());
        assert!(!prev(&p).exists());
        assert!(broken(&p).is_empty());
    }
}

// ── 원본 test_edge_preservation_failure_aborts_write — 보존 파일을 못 만들면(폴더가 막힘) 아무것도 쓰지 않는다
#[cfg(unix)]
#[test]
fn preservation_failure_aborts_write() {
    use std::os::unix::fs::PermissionsExt;
    let probe = td();
    if !permissions_enforced(probe.path()) {
        return;
    }
    for op in OPS {
        let d = td();
        let p = sf(&d);
        fs::write(&p, b"{broken").unwrap();
        fs::write(format!("{}{}", p.display(), LOCK_SUFFIX), b"").unwrap(); // 잠금 파일은 미리 — 폴더가 막혀도 열 수 있게
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o555)).unwrap();
        let err = run(&p, op).unwrap_err();
        fs::set_permissions(d.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(matches!(err, Error::Io(_)), "{op:?}: {err}");
        assert_eq!(fs::read(&p).unwrap(), b"{broken");
        assert!(!prev(&p).exists());
        assert!(broken(&p).is_empty());
    }
}

// ── 원본 test_regression_identical_save_returns_without_writing
#[test]
fn identical_save_returns_without_writing() {
    for op in OPS {
        let d = td();
        let p = sf(&d);
        run(&p, Op::UpdateSection).unwrap();
        fs::write(prev(&p), b"previous").unwrap();
        let before = fs::read(&p).unwrap();
        set_write_fail(false);
        run(&p, op).unwrap();
        assert_eq!(write_count(), 0, "{op:?}");
        assert_eq!(fs::read(&p).unwrap(), before);
        assert_eq!(fs::read(prev(&p)).unwrap(), b"previous");
    }
}

// ── 원본 test_edge_broken_filename_collision_keeps_both_originals
#[test]
fn broken_filename_collision_keeps_both_originals() {
    let d = td();
    let p = sf(&d);
    FIXED_NOW.with(|c| c.set(Some(1_800_000_000)));
    fs::write(&p, b"{first").unwrap();
    run(&p, Op::UpdateSection).unwrap();
    fs::write(&p, b"{second").unwrap();
    run(&p, Op::Modify).unwrap();
    FIXED_NOW.with(|c| c.set(None));
    let b = broken(&p);
    assert_eq!(b.len(), 2);
    let mut got: Vec<Vec<u8>> = b.iter().map(|f| fs::read(f).unwrap()).collect();
    got.sort();
    assert_eq!(got, vec![b"{first".to_vec(), b"{second".to_vec()]);
}

// ── 원본 test_regression_repeated_write_failure_keeps_one_broken_copy
#[test]
fn repeated_write_failure_keeps_one_broken_copy() {
    for op in OPS {
        let d = td();
        let p = sf(&d);
        fs::write(&p, b"{broken").unwrap();
        fs::write(prev(&p), b"last good copy").unwrap();
        set_write_fail(true);
        for _ in 0..3 {
            let e = run(&p, op).unwrap_err();
            assert!(e.to_string().contains("offline"), "{e}");
        }
        set_write_fail(false);
        assert_eq!(fs::read(&p).unwrap(), b"{broken");
        assert_eq!(broken(&p).len(), 1);
        assert_eq!(fs::read(&broken(&p)[0]).unwrap(), b"{broken");
        run(&p, op).unwrap();
        assert_eq!(broken(&p).len(), 1);
        assert_eq!(fs::read(prev(&p)).unwrap(), b"last good copy");
    }
}

// ── 원본 settings.py 의 형식 번호 규칙(1.25.0)
#[test]
fn newer_schema_is_never_overwritten() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"schema": 2, "future": {"a": 1}}"#).unwrap();
    for op in OPS {
        let e = run(&p, op).unwrap_err();
        assert!(matches!(e, Error::NewerSchema(_)), "{op:?}");
        assert!(e.to_string().contains("형식 2") && e.to_string().contains("형식 1"), "{e}");
    }
    assert_eq!(fs::read(&p).unwrap(), br#"{"schema": 2, "future": {"a": 1}}"#);
    assert!(!prev(&p).exists() && broken(&p).is_empty());
    // 큰 정수도 새 형식
    assert_eq!(file_schema(&serde_json::from_str(r#"{"schema": 123456789012345678901234567890}"#).unwrap()), i64::MAX);
}

#[test]
fn file_schema_rules() {
    for (text, want) in [
        (r#"{}"#, 1),
        (r#"{"schema": 3}"#, 3),
        (r#"{"schema": 0}"#, 1),
        (r#"{"schema": -4}"#, 1),
        (r#"{"schema": true}"#, 1),
        (r#"{"schema": 2.0}"#, 1),
        (r#"{"schema": "2"}"#, 1),
        (r#"{"schema": null}"#, 1),
    ] {
        assert_eq!(file_schema(&serde_json::from_str(text).unwrap()), want, "{text}");
    }
    assert_eq!(file_schema(&json!([])), 1);
    assert_eq!(MIGRATIONS.len() as i64, SCHEMA - 1);
    assert_eq!(newer_warning(&json!({"schema": 1})), "");
    assert!(newer_warning(&json!({"schema": 2})).starts_with("설정 파일을 더 새 판(형식 2)이 저장해, 이 판(형식 1)은 설정을 저장하지 않습니다"));
}

#[test]
fn load_messages_for_broken_files() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, b"{\"bad\":").unwrap();
    let (data, msg) = load_ex(Some(&p), false).unwrap();
    assert_eq!(data, defaults());
    assert!(msg.starts_with("설정 파일을 읽지 못해 기본값을 씁니다(JSONDecodeError: "), "{msg}");
    fs::write(&p, b"[]").unwrap();
    assert_eq!(load_ex(Some(&p), false).unwrap().1, "설정 파일 형식이 맞지 않아 기본값을 씁니다(최상위가 객체가 아님)");
    fs::write(&p, b"\xff").unwrap();
    let msg = load_ex(Some(&p), false).unwrap().1;
    assert!(msg.contains("UnicodeDecodeError: 'utf-8' codec can't decode byte 0xff in position 0: invalid start byte"), "{msg}");
    // 파일 없음은 오류가 아니다
    let (data, msg) = load_ex(Some(&d.path().join("없음.json")), true).unwrap();
    assert_eq!((data, msg.as_str()), (defaults(), ""));
    // UTF-8 BOM 은 허용(원본 utf-8-sig)
    fs::write(&p, b"\xef\xbb\xbf{\"todo\": {\"page\": \"board\"}}").unwrap();
    let (data, msg) = load_ex(Some(&p), false).unwrap();
    assert_eq!((data["todo"]["page"].as_str(), msg.as_str()), (Some("board"), ""));
    assert_eq!(data["todo"]["hide_done"], json!(false), "빠진 키는 기본값으로");
}

#[test]
fn get_section_and_non_object_section() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"todo": 5, "bom_compare": {"x": 1}}"#).unwrap();
    // 객체가 아닌 섹션 값은 deep_merge 에서 그대로 덮는다(원본과 같음)
    assert_eq!(get_section("todo", Some(&p)), json!({}));
    assert_eq!(get_section("bom_compare", Some(&p)), json!({"last_export_dir": "", "x": 1}));
    assert_eq!(get_section("nope", Some(&p)), json!({}));
}

#[test]
fn bom_compare_drops_last_files_and_keeps_order() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"bom_compare": {"last_file_a": "A", "keep1": 1, "last_file_b": "B", "keep2": 2}}"#).unwrap();
    let data = update_section("bom_compare#2", &json!({"keep3": 3}), Some(&p)).unwrap();
    // "bom_compare#2"(같은 도구의 둘째 창) 은 다른 섹션 이름이라 그대로 새 섹션
    assert_eq!(data["bom_compare#2"], json!({"keep3": 3}));
    assert_eq!(data["bom_compare"]["last_file_a"], json!("A"));
    let data = update_section("bom_compare", &json!({"keep2": 22}), Some(&p)).unwrap();
    let keys: Vec<&String> = data["bom_compare"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["last_export_dir", "keep1", "keep2"]);
}

// ── 파이썬 판이 쓴 파일과 바이트로 견준다(testdata/make_fixtures.py)
const FIX_IN: &str = include_str!("../../testdata/settings_in.json");
const FIX_RESAVED: &str = include_str!("../../testdata/settings_resaved.json");
const FIX_UPDATED_BOM: &str = include_str!("../../testdata/settings_updated_bom.json");
const FIX_UPDATED_DP: &str = include_str!("../../testdata/settings_updated_dp.json");
const FIX_DEFAULTS: &str = include_str!("../../testdata/settings_defaults.json");

#[test]
fn defaults_dump_equals_python_defaults() {
    assert_eq!(dumps(&defaults()) + "\n", FIX_DEFAULTS);
}

#[test]
fn python_file_is_read_and_rewritten_identically() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, FIX_IN).unwrap();
    // 읽어서 그대로 되쓰기 — 키 순서 정규화·모르는 키 보존·숫자 글자·이스케이프까지 파이썬과 같다
    let data = load(Some(&p));
    assert_eq!(dumps(&data) + "\n", FIX_RESAVED);
    modify(|_| {}, Some(&p)).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), FIX_RESAVED);
    assert_eq!(fs::read_to_string(prev(&p)).unwrap(), FIX_IN, "고치기 전 정상 원본은 .prev 로");
    // 이미 정규화된 파일을 다시 되쓰면 바뀌지 않는다
    set_write_fail(false);
    modify(|_| {}, Some(&p)).unwrap();
    assert_eq!(write_count(), 0);
}

#[test]
fn update_section_matches_python_bytes() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, FIX_IN).unwrap();
    update_section("bom_compare", &json!({"last_export_dir": "X:/지어낸/새 출력", "status_filter": "변경"}), Some(&p)).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), FIX_UPDATED_BOM);
    fs::write(&p, FIX_IN).unwrap();
    update_section("drawing_path", &json!({"dirs": ["X:/다른"], "hyperlink": false}), Some(&p)).unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), FIX_UPDATED_DP);
}

#[test]
fn json_text_edge_cases_round_trip() {
    let d = td();
    let p = sf(&d);
    let raw = "{\n  \"x\": {\"a\": [], \"b\": {}, \"c\": 1.0, \"d\": 1E5, \"e\": 0.1, \"f\": -0, \"g\": \"\\u00e9\\ud83d\\ude00\"}\n}";
    fs::write(&p, raw).unwrap();
    let data = load(Some(&p));
    // 같은 값(숫자는 읽은 글자 모양 그대로 — 파이썬 판은 1E5 를 100000.0, -0 을 0 으로 다시 쓴다: 값은 같고 글자만 다른 알려진 차이),
    // 한글·이모지는 이스케이프 없이
    let text = dumps(&data);
    assert!(text.contains("\"c\": 1.0") && text.contains("\"d\": 1e+5") && text.contains("\"f\": -0"), "{text}");
    assert!(text.contains("\"g\": \"é😀\""), "{text}");
    assert!(text.contains("\"a\": []") && text.contains("\"b\": {}"), "{text}");
}

// ── 잠금(원본 `locked`·`holds_lock`)
#[test]
fn locked_is_reentrant_per_thread_and_reports_holder() {
    let d = td();
    let p = sf(&d);
    assert!(!holds_lock(&p));
    {
        let _a = locked(Some(&p), None).unwrap();
        assert!(holds_lock(&p));
        {
            let _b = locked(Some(&p), None).unwrap(); // 같은 스레드·같은 경로 — 바깥에서만 잠근다
            assert!(holds_lock(&p));
        }
        assert!(holds_lock(&p), "안쪽을 놓아도 바깥은 그대로");
        // 중첩 저장(update_section 안에서 save 가 다시 잠금)이 막히지 않는다
        update_section("todo", &json!({"page": "board"}), Some(&p)).unwrap();
    }
    assert!(!holds_lock(&p));
    // 끝난 뒤 다시 잡을 수 있다
    drop(locked(Some(&p), None).unwrap());
}

#[test]
fn other_thread_waits_then_gets_lock() {
    let d = td();
    let p = sf(&d);
    let g = locked(Some(&p), None).unwrap();
    let got = Arc::new(AtomicBool::new(false));
    let (p2, got2) = (p.clone(), got.clone());
    let th = std::thread::spawn(move || {
        let _g = locked(Some(&p2), None).unwrap();
        got2.store(true, Ordering::SeqCst);
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(!got.load(Ordering::SeqCst), "잡고 있는 동안 다른 스레드는 기다린다");
    drop(g);
    th.join().unwrap();
    assert!(got.load(Ordering::SeqCst));
}

/// 다른 프로세스(파이썬 판 포함)가 같은 잠금 파일을 잡고 있으면 시간 초과 — 같은 OS 잠금(flock)을 쓰므로 서로 막는다.
#[cfg(unix)]
#[test]
fn lock_held_by_another_process_times_out() {
    let d = td();
    let p = sf(&d);
    let lock_path = format!("{}{}", p.display(), LOCK_SUFFIX);
    let other = OpenOptions::new().read(true).append(true).create(true).open(&lock_path).unwrap();
    other.lock().unwrap(); // 다른 "프로세스"의 열린 파일 기술자 — flock 은 열린 파일 기준이라 같은 프로세스여도 서로 막는다
    let t0 = Instant::now();
    let e = locked(Some(&p), Some(0.3)).err().expect("잡혀 있으면 실패");
    assert!(matches!(e, Error::Timeout(_)), "{e}");
    assert_eq!(e.to_string(), "다른 창에서 저장 중입니다. 잠시 뒤 다시 저장하세요.");
    assert!(t0.elapsed() >= Duration::from_millis(250) && t0.elapsed() < Duration::from_secs(5));
    // 실패한 시도가 프로세스 잠금을 쥔 채 남지 않는다
    other.unlock().unwrap();
    drop(locked(Some(&p), Some(1.0)).unwrap());
}

#[test]
fn retry_permission_retries_then_gives_up() {
    use std::cell::Cell;
    let n = Cell::new(0);
    let r = retry_permission(
        || {
            n.set(n.get() + 1);
            if n.get() < 3 { Err(io::Error::from(io::ErrorKind::PermissionDenied)) } else { Ok(7) }
        },
        Some(2.0),
    );
    assert_eq!((r.unwrap(), n.get()), (7, 3));
    let t0 = Instant::now();
    let e = retry_permission(|| -> io::Result<()> { Err(io::Error::from(io::ErrorKind::PermissionDenied)) }, Some(0.15)).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    assert!(t0.elapsed() >= Duration::from_millis(140));
    // 다른 오류는 바로
    let m = Cell::new(0);
    let e = retry_permission(|| -> io::Result<()> { m.set(m.get() + 1); Err(io::Error::from(io::ErrorKind::NotFound)) }, Some(2.0)).unwrap_err();
    assert_eq!((e.kind(), m.get()), (io::ErrorKind::NotFound, 1));
}

#[test]
fn atomic_write_leaves_no_temp_and_replaces() {
    let d = td();
    let p = d.path().join("새폴더").join("a.json");
    atomic_write_text(&p, "{\"a\": 1}\n").unwrap();
    atomic_write_text(&p, "{\"a\": 2}\n").unwrap();
    assert_eq!(fs::read_to_string(&p).unwrap(), "{\"a\": 2}\n");
    let names: Vec<String> = fs::read_dir(p.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["a.json"]);
    assert_eq!(read_bytes_retry(&p, None).unwrap(), b"{\"a\": 2}\n");
    assert!(read_bytes_retry(&d.path().join("없음"), Some(0.05)).is_err());
}

#[test]
fn deep_merge_rules() {
    let base = json!({"a": {"x": 1, "y": 2}, "b": [1], "c": 3});
    let over = json!({"a": {"y": 20, "z": 30}, "b": {"k": 1}, "c": [9], "d": null});
    let m = deep_merge(&base, &over);
    assert_eq!(m, json!({"a": {"x": 1, "y": 20, "z": 30}, "b": {"k": 1}, "c": [9], "d": null}));
    let keys: Vec<&String> = m.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["a", "b", "c", "d"]);
    assert_eq!(base["a"]["y"], json!(2), "원본은 그대로");
}

// ── replace_in_section · get_instance_section (원본 ui/app.py replace_in_section · TabContext.section)
#[test]
fn replace_in_section_replaces_whole_keys_where_update_section_merges() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"schema": 1, "other": {"k": 1}, "classify": {"work_dir": "x", "class_map": {"A": "a", "B": "b"}}, "tail": 5}"#).unwrap();
    // update_section 은 안쪽 객체까지 합쳐 지운 분류 B 가 남는다
    let merged = update_section("classify", &json!({"class_map": {"A": "a2"}}), Some(&p)).unwrap();
    assert_eq!(merged["classify"]["class_map"], json!({"A": "a2", "B": "b"}));
    // replace_in_section 은 그 키를 통째로 바꾼다 — 다른 키(work_dir)·다른 섹션·키 순서는 그대로
    let data = replace_in_section("classify", &json!({"class_map": {"A": "a3"}}), Some(&p)).unwrap();
    assert_eq!(data["classify"]["class_map"], json!({"A": "a3"}));
    assert_eq!(data["classify"]["work_dir"], json!("x"));
    assert_eq!(data["other"], json!({"k": 1}));
    // 키 순서: 기본값 키가 먼저, 그 뒤에 파일에만 있던 키가 읽은 순서대로(파이썬 판과 같다) — 바꾼 섹션이 맨 뒤로 가지 않는다
    let keys: Vec<&str> = data.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(&keys[keys.len() - 2..], ["other", "tail"]);
    assert_eq!(keys[0], "schema");
    assert_eq!(read_json(&p)["classify"], data["classify"]);
}

#[test]
fn replace_in_section_creates_missing_or_non_object_section_and_keeps_broken_original() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"ui": 5}"#).unwrap();
    let data = replace_in_section("ui", &json!({"workspace": {"version": 1}}), Some(&p)).unwrap();
    assert_eq!(data["ui"], json!({"workspace": {"version": 1}}));
    assert_eq!(replace_in_section("brand_new", &json!({"a": [1, 2]}), Some(&p)).unwrap()["brand_new"], json!({"a": [1, 2]}));
    // 깨진 파일: 원본은 `.broken_…` 으로 보존한 뒤에야 새로 쓴다(보존하지 못하면 쓰지 않는다 — 위 preservation 시험)
    fs::write(&p, "{깨짐").unwrap();
    let data = replace_in_section("ui", &json!({"a": 1}), Some(&p)).unwrap();
    assert_eq!(data["ui"], json!({"a": 1}));
    assert_eq!(fs::read(&broken(&p)[0]).unwrap(), "{깨짐".as_bytes());
}

#[test]
fn instance_section_second_window_starts_from_tool_defaults() {
    let d = td();
    let p = sf(&d);
    fs::write(&p, br#"{"bom_compare": {"last_export_dir": "E"}, "bom_compare#2": {"extra": 1}, "todo#3": {"page": "board"}}"#).unwrap();
    assert_eq!(get_instance_section("bom_compare", Some(&p)), get_section("bom_compare", Some(&p)));
    assert_eq!(get_instance_section("bom_compare#2", Some(&p)), json!({"last_export_dir": "", "extra": 1})); // 2번은 기본값 위에 자기 값
    assert_eq!(get_instance_section("todo#3", Some(&p)), json!({"page": "board", "hide_done": false}));
    assert_eq!(get_instance_section("shortcuts#2", Some(&p)), json!({})); // 기본값이 없는 도구는 빈 객체
}
