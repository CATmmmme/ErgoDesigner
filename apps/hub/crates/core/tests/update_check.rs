//! 업데이트 확인 폴더·업데이트 화면 글 — 원본 tests/test_drawbom_v050.py(`VersionTest`)·test_drawbom_v1262_fix.py(`SkipLeftVersionTest`)·
//! test_drawbom_v1260_update.py(`RollbackUiTest`)·test_drawbom_v173.py·test_drawbom_v180_float.py(save_fail_text)·test_drawbom_update.py(confirm_text)의
//! 같은 입력·같은 기대값.

mod update_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use drawbom_core::appinfo;
use drawbom_core::update::{self as U, Inspect, RollbackInfo};
use drawbom_core::update_check as UC;
use serde_json::{json, Value};
use update_common::*;

/// 가짜 배포 zip `<app>-<판>.zip`(원본 `make_release` — 실제 모양, 내용은 가짜). `changelog` 가 있으면 `_internal/drawbom/changelog.json` 도 넣는다.
fn make_release(root: &Path, version: &str, app_name: &str, changelog: Option<Value>) -> PathBuf {
    // 최상위 폴더·zip 이름·exe 이름은 `pack`·`exe_name()`(R0656), update.json 의 app 은 내부 이름 그대로
    let prof = appinfo::by_name(app_name).unwrap();
    let (pack, exe) = (prof.pack.clone(), prof.exe_name());
    let mut entries: Vec<(String, Vec<u8>)> = vec![
        (format!("{pack}/{exe}"), format!("MZ fake {version}").into_bytes()),
        (format!("{pack}/_internal/lib.bin"), vec![b'x'; 100]),
    ];
    if let Some(vs) = changelog {
        entries.push((format!("{pack}/_internal/drawbom/changelog.json"), serde_json::to_vec(&json!({"versions": vs})).unwrap()));
    }
    let files: Vec<Value> = entries.iter().map(|(n, d)| json!({"path": n.strip_prefix(&format!("{pack}/")).unwrap(), "size": d.len(), "sha256": hex_sha(d)})).collect();
    let man = json!({"kind": "drawbom-update", "format": 1, "app": app_name, "version": version, "built": "2026-09-29T10:00:00+0900", "commit": "abc1234", "files": files});
    entries.push((format!("{pack}/update.json"), serde_json::to_vec_pretty(&man).unwrap()));
    let refs: Vec<(&str, Vec<u8>)> = entries.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    fs::create_dir_all(root).unwrap();
    write_zip(&root.join(format!("{pack}-{version}.zip")), &refs)
}

fn opts(cur: &str) -> UC::CheckOpts {
    UC::CheckOpts::new(cur, appinfo::drawbom())
}

fn names(v: &[(String, PathBuf)]) -> Vec<String> {
    v.iter().map(|(a, _)| a.clone()).collect()
}

#[test]
fn pick_highest_ignore_bad() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("배포");
    for v in ["0.4.0", "0.5.1", "0.6.0"] {
        make_release(&folder, v, "DrawBOM", None);
    }
    make_release(&folder, "0.9.0", "DrawBOM_filer", None); // 다른 앱 — 이름부터 다름
    fs::write(folder.join("ErgoHub-0.7.0.zip"), b"not a zip").unwrap(); // 손상
    let bad_ver = make_release(tmp.path(), "0.6.5", "DrawBOM", None); // 이름과 update.json 판이 다름
    fs::copy(&bad_ver, folder.join("ErgoHub-0.6.9.zip")).unwrap();
    fs::write(folder.join("ErgoHub-x.zip"), b"").unwrap(); // 판이 아닌 이름
    let cands = UC::list_candidates(&folder, "ErgoHub", None).unwrap();
    assert_eq!(names(&cands), ["0.7.0", "0.6.9", "0.6.0", "0.5.1", "0.4.0"]);
    let r = UC::check_folder(folder.to_str().unwrap(), &opts("0.5.0"));
    assert_eq!((r.status.as_str(), r.version.as_str()), ("new", "0.6.0"));
    assert_eq!(Path::new(&r.path).file_name().unwrap(), "ErgoHub-0.6.0.zip");
    let reasons: std::collections::HashMap<_, _> = r.ignored.iter().cloned().collect();
    assert!(reasons.contains_key("ErgoHub-0.7.0.zip"));
    assert!(reasons["ErgoHub-0.6.9.zip"].contains('판'));
    // filer 는 자기 zip 만
    let r2 = UC::check_folder(folder.to_str().unwrap(), &UC::CheckOpts::new("0.5.0", appinfo::filer()));
    assert_eq!((r2.status.as_str(), r2.version.as_str()), ("new", "0.9.0"));
    // 같거나 낮은 판 = 최신, 건너뛰기, 폴더 없음·읽기 실패
    assert_eq!(UC::check_folder(folder.to_str().unwrap(), &opts("0.6.0")).status, "latest");
    let mut sk = opts("0.5.0");
    sk.skip = "0.6.0".into();
    assert_eq!(UC::check_folder(folder.to_str().unwrap(), &sk).status, "skipped");
    assert_eq!(UC::check_folder("", &opts("0.5.0")).status, "nofolder");
    assert_eq!(UC::check_folder(tmp.path().join("없는 폴더").to_str().unwrap(), &opts("0.5.0")).status, "error");
    let empty = tmp.path().join("빈 폴더");
    fs::create_dir(&empty).unwrap();
    assert_eq!(UC::check_folder(empty.to_str().unwrap(), &opts("0.5.0")).status, "none");
}

/// R0688 — 같은 확인 폴더에 DrawBOM 의 배포 zip(`DrawBOM-<판>.zip`, 최상위 `DrawBOM/`, 높은 판)이 있어도 허브는 후보로도 올리지 않는다.
#[test]
fn drawbom_zip_in_the_same_folder_is_not_a_candidate() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("배포");
    fs::create_dir_all(&folder).unwrap();
    // 파이썬 판이 만든 배포 zip 모양: DrawBOM/DrawBOM.exe + DrawBOM/update.json(app DrawBOM)
    let entries: Vec<(&str, Vec<u8>)> = vec![("DrawBOM/DrawBOM.exe", b"MZ".to_vec())];
    let files = vec![json!({"path": "DrawBOM.exe", "size": 2, "sha256": hex_sha(b"MZ")})];
    let man = json!({"kind": "drawbom-update", "format": 1, "app": "DrawBOM", "version": "9.0.0", "built": "t", "commit": "c", "files": files});
    let mut all = entries;
    let man_bytes = serde_json::to_vec_pretty(&man).unwrap();
    all.push(("DrawBOM/update.json", man_bytes));
    write_zip(&folder.join("DrawBOM-9.0.0.zip"), &all);
    assert_eq!(UC::check_folder(folder.to_str().unwrap(), &opts("2.0.0")).status, "none", "허브 zip 이 없으면 아무것도 없다");
    make_release(&folder, "2.1.0", "DrawBOM", None); // 허브 것(ErgoHub-2.1.0.zip)
    let r = UC::check_folder(folder.to_str().unwrap(), &opts("2.0.0"));
    assert_eq!((r.status.as_str(), r.version.as_str()), ("new", "2.1.0"));
    assert!(r.ignored.iter().all(|(n, _)| !n.starts_with("DrawBOM")), "{:?}", r.ignored);
}

#[test]
fn same_version_only_when_allowed() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("배포");
    make_release(&folder, "0.5.0", "DrawBOM", None);
    make_release(&folder, "0.6.0", "DrawBOM", None);
    let f = folder.to_str().unwrap();
    let same = |cur: &str| {
        let mut o = opts(cur);
        o.allow_same = true;
        o
    };
    assert_eq!(UC::check_folder(f, &opts("0.6.0")).status, "latest"); // 자동 확인 — 같은 판은 묻지 않음
    let r = UC::check_folder(f, &same("0.6.0"));
    assert_eq!((r.status.as_str(), r.version.as_str()), ("same", "0.6.0"));
    assert_eq!(Path::new(&r.path).file_name().unwrap(), "ErgoHub-0.6.0.zip");
    assert_eq!(r.info.as_ref().unwrap().compare.as_deref(), Some("same"));
    assert!(r.message.contains("같은 판(0.6.0)"));
    assert_eq!(UC::check_folder(f, &same("0.7.0")).status, "latest"); // 낮은 판
    assert_eq!(UC::check_folder(f, &same("0.5.5")).version, "0.6.0"); // 새 판 우선
    assert_eq!(UC::check_folder(f, &same("0.5.5")).status, "new");
    fs::write(folder.join("ErgoHub-0.8.0.zip"), b"not a zip").unwrap(); // 손상된 같은 판 — 무시
    let r = UC::check_folder(f, &same("0.8.0"));
    assert_eq!(r.status, "latest");
    assert!(r.ignored.iter().any(|(n, _)| n == "ErgoHub-0.8.0.zip"));
    let r = UC::check_with_timeout(f, 5.0, &same("0.6.0"));
    assert_eq!(r.status, "same");
}

#[test]
fn timeout_and_fetch_and_changelog() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("배포");
    fs::create_dir(&folder).unwrap();
    let mut o = opts("0.5.0");
    o.lister = Some(Arc::new(|d: &Path| {
        std::thread::sleep(Duration::from_secs(2));
        UC::scan_dir(d)
    }));
    let t0 = Instant::now();
    let r = UC::check_with_timeout(folder.to_str().unwrap(), 0.3, &o);
    assert!(t0.elapsed() < Duration::from_millis(1500));
    assert_eq!(r.status, "error");
    assert!(r.message.contains("시간 초과"), "{}", r.message);
    assert_eq!(r.message, "업데이트 확인 폴더에 접근하지 못했습니다(0.3초 시간 초과)");
    let z = make_release(
        &folder,
        "0.6.0",
        "DrawBOM",
        Some(json!([
            {"version": "0.6.0", "items": [{"text": "가짜 새 기능", "apps": ["drawbom"]}]},
            {"version": "0.5.0", "items": [{"text": "옛 기능", "apps": ["drawbom"]}]}
        ])),
    );
    let local = UC::fetch_local(&z, Some(&tmp.path().join("로컬"))).unwrap();
    assert_ne!(local.parent().unwrap(), folder);
    assert!(U::inspect_zip(&local, "0.5.0", &appinfo::drawbom()).ok);
    let ents = UC::zip_changelog(&z, "0.5.0", "DrawBOM", "ErgoHub");
    assert_eq!(ents.iter().map(|e| e.version.as_str()).collect::<Vec<_>>(), ["0.6.0"]);
    assert_eq!(ents[0].items, ["가짜 새 기능"]);
    assert!(UC::zip_changelog(&tmp.path().join("없음.zip"), "0.5.0", "DrawBOM", "ErgoHub").is_empty());
    // 변경 내역 파일이 없는 zip(이 판의 zip) — 빈 목록
    let z2 = make_release(&tmp.path().join("b"), "0.7.0", "DrawBOM", None);
    assert!(UC::zip_changelog(&z2, "0.5.0", "DrawBOM", "ErgoHub").is_empty());
}

#[test]
fn state_defaults_and_local_only_keys() {
    let st = UC::state(&json!({"update_dir": "X", "update_on_start": "yes", "update_skip": 3}));
    assert_eq!(serde_json::to_value(&st).unwrap(), json!({"update_dir": "X", "update_on_start": true, "update_skip": "", "update_last": {}, "update_ask_off": false}));
    assert!(UC::should_ask_folder(&UC::state(&json!({}))));
    assert!(!UC::should_ask_folder(&UC::state(&json!({"update_dir": " D "}))));
    assert!(!UC::should_ask_folder(&UC::state(&json!({"update_ask_off": true}))));
    assert_eq!(UC::KEYS.len(), 5);
}

fn scandir(names: &[&str]) -> Arc<UC::Lister> {
    let v: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    Arc::new(move |_d: &Path| Ok(v.iter().map(|n| (n.clone(), PathBuf::from("F").join(n), true)).collect()))
}

/// 원본 시험의 `_inspect` — 파일 이름의 판을 update.json 판으로 흉내 낸다
fn fake_inspect() -> Arc<UC::Inspector> {
    Arc::new(|p: &Path, cur: &str| {
        let n = p.file_name().unwrap().to_string_lossy().to_string();
        let v = n.trim_start_matches("ErgoHub-").trim_end_matches(".zip").to_string();
        Inspect {
            is_update: true, ok: true, error: String::new(), path: p.to_string_lossy().to_string(), version: v.clone(), current: cur.to_string(),
            compare: U::compare_versions(&v, cur).map(str::to_string), files: 3, size: 1048576, built: String::new(), commit: String::new(),
            manifest: None, app: "DrawBOM".into(), other_app: String::new(), demo: false,
        }
    })
}

#[test]
fn skip_after_rollback_goldens() {
    assert_eq!(UC::skip_after_rollback("", "1.26.2"), "1.26.2");
    assert_eq!(UC::skip_after_rollback("1.26.1", "1.26.2"), "1.26.2");
    assert_eq!(UC::skip_after_rollback("1.26.2", "1.26.2"), "1.26.2");
    assert_eq!(UC::skip_after_rollback("1.27.0", "1.26.2"), "1.27.0"); // 더 높은 건너뛰기는 둠
    assert_eq!(UC::skip_after_rollback("모름", "1.26.2"), "1.26.2");
    assert_eq!(UC::skip_after_rollback("1.26.1", ""), "1.26.1");
}

#[test]
fn rolled_back_version_not_offered_newer_is() {
    let mut o = opts("1.26.1");
    o.skip = UC::skip_after_rollback("", "1.26.2");
    o.inspect = Some(fake_inspect());
    o.lister = Some(scandir(&["ErgoHub-1.26.2.zip", "ErgoHub-1.26.0.zip"]));
    let r = UC::check_folder("F", &o);
    assert_eq!((r.status.as_str(), r.version.as_str()), ("skipped", "1.26.2"));
    o.lister = Some(scandir(&["ErgoHub-1.26.2.zip", "ErgoHub-1.26.3.zip"]));
    let r = UC::check_folder("F", &o);
    assert_eq!((r.status.as_str(), r.version.as_str()), ("new", "1.26.3"));
}

#[test]
fn last_record_and_text() {
    let now = chrono::NaiveDate::from_ymd_opt(2026, 11, 22).unwrap().and_hms_opt(9, 5, 7).unwrap();
    let mut r = UC::check_folder("", &opts("1.0.0"));
    r.version = "1.2.0".into();
    let rec = UC::last_record(&r, Some(now));
    assert_eq!(rec, json!({"t": "2026-11-22T09:05:07", "status": "nofolder", "message": "업데이트 확인 폴더가 정해지지 않았습니다", "version": "1.2.0"}));
    assert_eq!(UC::last_text(&rec), "마지막 확인 2026-11-22 09:05 — 업데이트 확인 폴더가 정해지지 않았습니다");
    assert_eq!(UC::last_text(&json!({})), "아직 확인하지 않았습니다");
}

fn rb(version: &str, backups: usize) -> RollbackInfo {
    RollbackInfo {
        ok: true, reason: String::new(), install_dir: "i".into(), exe: "i/ergo-hub.exe".into(), backup: "i.bak_20261027-090000".into(),
        version: version.into(), stamp: "20261027-090000".into(),
        backups: (0..backups).map(|_| U::Backup { path: String::new(), stamp: String::new(), version: String::new() }).collect(),
    }
}

#[test]
fn rollback_line_and_confirm_text() {
    assert_eq!(UC::rollback_line(&rb("1.25.0", 2)), "1.25.0(2026-10-27 09:00 백업)으로 되돌립니다 — 그 전 판 백업 1개 더 있음.");
    assert_eq!(UC::rollback_line(&rb("", 1)), "이전 판(2026-10-27 09:00 백업)으로 되돌립니다.");
    let mut bad = rb("", 0);
    bad.ok = false;
    bad.reason = "까닭".into();
    assert_eq!(UC::rollback_line(&bad), "까닭");
    let t = UC::rollback_confirm_text(&rb("1.25.0", 2), "1.26.0");
    assert!(t.contains("→  이전 1.25.0 (2026-10-27 09:00 백업)"));
    assert!(t.contains("개인 설정·할 일은 그대로"));
}

#[test]
fn save_fail_text_goldens() {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        UC::save_fail_text(&v(&["할 일 관리", "메모"]), "update"),
        "저장하지 못한 도구가 있습니다: 할 일 관리, 메모\n\n그래도 업데이트하면 이 도구의 마지막 편집이 저장되지 않았을 수 있습니다. 다른 도구는 저장했습니다."
    );
    assert!(UC::save_fail_text(&[], "update").contains("일부 도구"));
    assert!(UC::save_fail_text(&v(&["", ""]), "update").contains("일부 도구"));
    assert_eq!(UC::save_fail_text(&v(&["할 일 관리"]), "close"), "저장하지 못한 도구가 있습니다: 할 일 관리\n\n그래도 닫으면 이 도구의 마지막 편집이 저장되지 않았을 수 있습니다.");
    assert_eq!(UC::save_fail_text(&v(&["회의"]), "quit"), "저장하지 못한 도구가 있습니다: 회의\n\n그래도 종료하면 이 도구의 마지막 편집이 저장되지 않았을 수 있습니다. 다른 도구는 저장했습니다.");
    assert!(UC::save_fail_text(&v(&["회의"]), "rollback").contains("이전 판으로 되돌리면"));
    assert_eq!(UC::save_fail_yes("rollback"), "그래도 되돌리기");
    assert_eq!(UC::save_fail_yes("update"), "그래도 업데이트");
}

#[test]
fn confirm_text_goldens() {
    let mut i = (fake_inspect())(Path::new("ErgoHub-0.1.1.zip"), "0.1.0");
    i.built = "b".into();
    i.commit = "c".into();
    let (t, k) = UC::confirm_text(&i);
    assert!(t.contains("0.1.0  →  새 0.1.1"));
    assert!(t.contains("개인 설정·할 일은 그대로 유지됩니다"));
    assert!(t.contains("파일 3개, 1.0 MB"));
    assert!(t.contains("빌드 b  커밋 c"));
    assert_eq!(k, "question");
    let o = (fake_inspect())(Path::new("ErgoHub-0.1.1.zip"), "0.2.0");
    let (t, k) = UC::confirm_text(&o);
    assert_eq!(k, "warn");
    assert!(t.contains("낮은 버전"));
}

#[test]
fn new_and_same_version_text() {
    let mut o = opts("1.0.0");
    o.inspect = Some(fake_inspect());
    o.lister = Some(scandir(&["ErgoHub-1.1.0.zip"]));
    let r = UC::check_folder("F", &o);
    let t = UC::new_version_text(&r, "1.0.0");
    assert!(t.starts_with("새 버전 1.1.0 가 있습니다 — 업데이트할까요?\n\n현재 1.0.0  →  새 1.1.0\n파일: "));
    assert!(t.contains("파일 3개, 1.0 MB"));
    o.current = "1.1.0".into();
    o.allow_same = true;
    let r = UC::check_folder("F", &o);
    assert_eq!(r.status, "same");
    let t = UC::same_version_text(&r, "1.1.0");
    assert!(t.starts_with("같은 판(1.1.0)이 폴더에 있습니다 — 다시 설치할까요?"));
    assert!(t.contains("현재 1.1.0  →  폴더 1.1.0"));
}

/// 복사에 실패하면 스스로 만든 임시 폴더를 남기지 않는다
#[test]
fn edge_failed_copy_leaves_no_temp_folder() {
    let mine = format!("drawbom_update_dl_{}_", std::process::id());
    let tmp = tempfile::tempdir().unwrap();
    assert!(UC::fetch_local(&tmp.path().join("없음.zip"), None).is_err());
    assert!(!fs::read_dir(std::env::temp_dir()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(&mine)));
}
