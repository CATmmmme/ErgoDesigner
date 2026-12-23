//! 업데이트 zip 판정·풀기·설치 폴더·백업·교체 스크립트 본문 — 원본 tests/test_drawbom_update.py 의 같은 입력·같은 기대값.
//! (교체 스크립트를 실제로 돌려 보는 시험은 update_swap.rs)

mod update_common;

use std::fs;
use std::path::Path;

use drawbom_core::appinfo;
use drawbom_core::update as U;
use serde_json::json;
use update_common::*;

fn app() -> appinfo::AppProfile {
    appinfo::drawbom()
}

fn inspect(p: &Path, cur: &str) -> U::Inspect {
    U::inspect_zip(p, cur, &app())
}

fn man(files: &[(&str, &str)]) -> serde_json::Value {
    json!({"kind": "drawbom-update", "format": 1, "app": "DrawBOM", "version": "0.1.1",
           "files": files.iter().map(|(p, d)| json!({"path": p, "size": d.len(), "sha256": "0".repeat(64)})).collect::<Vec<_>>()})
}

fn j(v: &serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

// ── 버전·안전한 경로 ─────────────────────────────────────────────────────
#[test]
fn versions() {
    assert_eq!(U::parse_version("0.1.10"), Some([0, 1, 10, 0]));
    assert_eq!(U::parse_version(" 2.0 "), Some([2, 0, 0, 0]));
    for bad in ["", "새판", "1.2.3.4.5", "1..2", "v1.0", "1.0-beta"] {
        assert_eq!(U::parse_version(bad), None, "{bad}");
    }
    assert_eq!(U::compare_versions("0.1.10", "0.1.9"), Some("new")); // 원본 test_ok_new_same_older
    assert_eq!(U::compare_versions("1.43.2", "1.43.2"), Some("same"));
    assert_eq!(U::compare_versions("1.43.1", "1.43.2"), Some("older"));
    assert_eq!(U::compare_versions("x", "1.0"), None);
    // 1.26.0 부터 표식(v1260_update)
    assert!(U::writes_start_mark("1.26.0") && U::writes_start_mark("2.0.0"));
    assert!(!U::writes_start_mark("1.25.9") && !U::writes_start_mark("") && !U::writes_start_mark("새판"));
}

#[test]
fn safe_rel_rules() {
    assert_eq!(U::safe_rel("ErgoHub/_internal/a.dll", "ErgoHub").as_deref(), Some("_internal/a.dll"));
    assert_eq!(U::safe_rel("ErgoHub\\_internal\\a.dll", "ErgoHub").as_deref(), Some("_internal/a.dll"));
    for n in ["ErgoHub/..", "ErgoHub//a", "Other/a", "ErgoHub", "D:/ErgoHub/a", "ErgoHub/./a", "/ErgoHub/a", "ErgoHub/a/../../b", "ErgoHub/a\0b", ""] {
        assert_eq!(U::safe_rel(n, "ErgoHub"), None, "{n:?}");
    }
}

// ── inspect_zip ──────────────────────────────────────────────────────────
#[test]
fn inspect_ok_new_same_older() {
    let d = tempfile::tempdir().unwrap();
    let src = make_app_folder(&d.path().join("s"), Layout::Python, "0.1.1", None, 0, None);
    let zp = make_release_zip(&src, &d.path().join("ErgoHub-0.1.1.zip"), "0.1.1");
    let i = inspect(&zp, "0.1.0");
    assert!(i.is_update && i.ok, "{}", i.error);
    assert_eq!((i.version.as_str(), i.compare.as_deref(), i.files, i.commit.as_str()), ("0.1.1", Some("new"), 4, "abc1234"));
    assert!(i.size > 3000);
    assert_eq!(inspect(&zp, "0.1.1").compare.as_deref(), Some("same"));
    let older = inspect(&zp, "0.2.0");
    assert!(older.ok);
    assert_eq!(older.compare.as_deref(), Some("older"));
}

#[test]
fn inspect_other_kind_passes_to_other_handlers() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let s1 = write_zip(&p.join("settings.zip"), &[("manifest.json", j(&json!({"kind": "drawbom-settings", "app": "DrawBOM"}))), ("files/a.json", b"{}".to_vec())]);
    let s2 = write_zip(&p.join("ErgoHub-x.zip"), &[("ErgoHub/update.json", j(&json!({"kind": "drawbom-settings", "app": "DrawBOM"})))]);
    let s3 = write_zip(&p.join("other.zip"), &[("a.txt", b"x".to_vec())]);
    for z in [&s1, &s2, &s3] {
        let i = inspect(z, "1.0.0");
        assert!(!i.is_update && !i.ok, "{}", z.display());
    }
    let txt = p.join("a.txt");
    fs::write(&txt, "x").unwrap();
    assert!(!inspect(&txt, "1.0.0").is_update);
    assert!(!inspect(&p.join("없음.zip"), "1.0.0").is_update);
}

#[test]
fn inspect_corrupt_and_no_manifest() {
    let d = tempfile::tempdir().unwrap();
    let bad = d.path().join("ErgoHub-0.1.1.zip");
    fs::write(&bad, b"PK\x03\x04 not really a zip".repeat(10)).unwrap();
    let i = inspect(&bad, "1.0.0");
    assert!(i.is_update && !i.ok);
    assert!(i.error.contains("손상"), "{}", i.error);
    // 옛 이름(DrawBOM-…zip)은 DrawBOM 의 배포 zip 이름이다 — 허브는 손상 판정으로도 다루지 않고 다른 처리기에게 넘긴다(R0688, R0656 에서는 배포 zip 모양으로 봤다)
    let old = d.path().join("DrawBOM-0.1.1.zip");
    fs::write(&old, b"PK\x03\x04 not really a zip".repeat(10)).unwrap();
    let i = inspect(&old, "1.0.0");
    assert!(!i.is_update && !i.ok, "{i:?}");
    let other = d.path().join("무관.zip");
    fs::write(&other, b"garbage").unwrap();
    assert!(!inspect(&other, "1.0.0").is_update); // 이름이 배포 zip 같지 않으면 다른 처리기에게
    let noman = write_zip(&d.path().join("old.zip"), &[("ErgoHub/ergo-hub.exe", b"x".to_vec())]);
    let i = inspect(&noman, "1.0.0");
    assert!(i.is_update && !i.ok);
    assert!(i.error.contains("update.json"));
}

#[test]
fn inspect_zip_slip_and_mismatch() {
    let d = tempfile::tempdir().unwrap();
    let good = [("ergo-hub.exe", "x"), ("a.txt", "yy")];
    let z = d.path().join("s.zip");
    for evil in ["ErgoHub/../evil.txt", "/ErgoHub/abs.txt", "C:/evil.txt", "evil.txt", "ErgoHub\\..\\evil.txt", "ErgoHub/sub/../../evil.txt"] {
        write_zip(&z, &[("ErgoHub/update.json", j(&man(&good))), ("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec()), (evil, b"bad".to_vec())]);
        let i = inspect(&z, "0.1.0");
        assert!(i.is_update && !i.ok, "{evil}");
    }
    // manifest 경로가 위험
    let mut m = man(&good);
    m["files"].as_array_mut().unwrap().push(json!({"path": "../x", "size": 1, "sha256": "0".repeat(64)}));
    write_zip(&z, &[("ErgoHub/update.json", j(&m)), ("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec())]);
    assert!(!inspect(&z, "0.1.0").ok);
    // 목록에 있는데 없음 / 목록에 없는데 있음 / 크기 다름
    let cases: Vec<Vec<(&str, Vec<u8>)>> = vec![
        vec![("ErgoHub/ergo-hub.exe", b"x".to_vec())],
        vec![("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec()), ("ErgoHub/b.txt", b"z".to_vec())],
        vec![("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yyy".to_vec())],
    ];
    for mut ent in cases {
        ent.push(("ErgoHub/update.json", j(&man(&good))));
        write_zip(&z, &ent);
        let i = inspect(&z, "0.1.0");
        assert!(i.is_update && !i.ok, "{ent:?}");
    }
    // 버전 해석 불가
    let mut m = man(&good);
    m["version"] = json!("새판");
    write_zip(&z, &[("ErgoHub/update.json", j(&m)), ("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec())]);
    assert!(!inspect(&z, "0.1.0").ok);
    // 이름이 대소문자만 다른 중복 · exe 없음 · 형식이 더 높음 · sha256 모양 틀림
    write_zip(&z, &[("ErgoHub/update.json", j(&man(&good))), ("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec()), ("ErgoHub/A.TXT", b"yy".to_vec())]);
    assert!(inspect(&z, "0.1.0").error.contains("두 번"));
    let noexe = [("a.txt", "yy")];
    write_zip(&z, &[("ErgoHub/update.json", j(&man(&noexe))), ("ErgoHub/a.txt", b"yy".to_vec())]);
    assert!(inspect(&z, "0.1.0").error.contains("ergo-hub.exe"));
    let mut m = man(&good);
    m["format"] = json!(2);
    write_zip(&z, &[("ErgoHub/update.json", j(&m)), ("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec())]);
    assert!(inspect(&z, "0.1.0").error.contains("형식"));
    let mut m = man(&good);
    m["files"][0]["sha256"] = json!("zz");
    write_zip(&z, &[("ErgoHub/update.json", j(&m)), ("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/a.txt", b"yy".to_vec())]);
    assert!(inspect(&z, "0.1.0").error.contains("sha256"));
}

#[test]
fn inspect_demo_and_other_app() {
    let d = tempfile::tempdir().unwrap();
    // 시연판 zip(portable.json + exe) — 업데이트가 아님
    let z = write_zip(&d.path().join("ErgoHub-demo.zip"), &[("ErgoHub_시연/portable.json", b"{}".to_vec()), ("ErgoHub_시연/ergo-hub.exe", b"x".to_vec())]);
    let i = inspect(&z, "1.0.0");
    assert!(i.is_update && i.demo && !i.ok);
    assert!(i.error.contains("시연판"));
    // 다른 프로그램(filer)의 업데이트 — 거부하고 이름을 알려 준다
    let fm = json!({"kind": "drawbom-update", "format": 1, "app": "DrawBOM_filer", "version": "1.0.0", "files": []});
    let z = write_zip(&d.path().join("DrawBOM_filer-1.0.0.zip"), &[("DrawBOM_filer/update.json", j(&fm)), ("DrawBOM_filer/DrawBOM_filer.exe", b"x".to_vec())]);
    let i = inspect(&z, "0.9.0");
    assert!(i.is_update && !i.ok && i.other_app == "DrawBOM_filer", "{i:?}");
    assert!(i.error.contains("다른 프로그램"));
    // 반대로 filer 안에서 DrawBOM zip 을 놓으면 DrawBOM 이 다른 프로그램
    let src = make_app_folder(&d.path().join("s"), Layout::Rust, "2.0.0", None, 0, None);
    let zp = make_release_zip(&src, &d.path().join("ErgoHub-2.0.0.zip"), "2.0.0");
    let i = U::inspect_zip(&zp, "1.0.0", &appinfo::filer());
    assert!(i.is_update && !i.ok && i.other_app == "DrawBOM", "{i:?}");
}

/// R0688 — 허브는 DrawBOM(파이썬 판) 의 새 판 zip 을 자기 것으로 받지 않는다: 최상위 폴더(`DrawBOM/`)·exe(`DrawBOM.exe`)·이름(`DrawBOM-<판>.zip`)이 다르고
/// 업데이트 자리도 따로다. update.json 의 `app` 이 `DrawBOM` 이어도 최상위 폴더가 `ErgoHub/` 가 아니면 업데이트로 보지 않는다.
#[test]
fn inspect_does_not_take_drawbom_zip_as_own_update() {
    let d = tempfile::tempdir().unwrap();
    let files = [("DrawBOM.exe", "x"), ("a.txt", "yy")];
    let m = json!({"kind": "drawbom-update", "format": 1, "app": "DrawBOM", "version": "9.9.9", "built": "t", "commit": "c",
        "files": files.iter().map(|(p, c)| json!({"path": p, "size": c.len(), "sha256": "0".repeat(64)})).collect::<Vec<_>>()});
    let z = write_zip(&d.path().join("DrawBOM-9.9.9.zip"), &[("DrawBOM/update.json", j(&m)), ("DrawBOM/DrawBOM.exe", b"x".to_vec()), ("DrawBOM/a.txt", b"yy".to_vec())]);
    let i = inspect(&z, "2.0.0");
    assert!(!i.is_update && !i.ok && i.other_app.is_empty(), "{i:?}");
    // 허브 자신의 zip 안 update.json 을 DrawBOM 폴더 이름으로 옮겨 놓은 것도 같다
    let z2 = write_zip(&d.path().join("ErgoHub-9.9.9.zip"), &[("DrawBOM/update.json", j(&m)), ("DrawBOM/ergo-hub.exe", b"x".to_vec())]);
    assert!(!inspect(&z2, "2.0.0").is_update);
    // 확인 폴더(`ErgoHub-<판>.zip` 이름만 본다)는 DrawBOM-<판>.zip 을 후보로 올리지 않는다 — update_check 시험이 따로 고정한다
}

// ── 풀기 ─────────────────────────────────────────────────────────────────
fn env(root: &Path) -> U::StageEnv<'static> {
    // 풀 자리만 바뀌고 나머지는 늘 같다 — 프로그램은 한 번 만들어 둔다
    static APP: std::sync::OnceLock<appinfo::AppProfile> = std::sync::OnceLock::new();
    U::StageEnv { root: Box::leak(root.to_path_buf().into_boxed_path()), app: APP.get_or_init(appinfo::drawbom), current: "0.1.0", now: None }
}

fn stage_it(zip: &Path, root: &Path, cancel: &dyn Fn() -> bool) -> Result<U::Staged, U::StageError> {
    U::stage(zip, None, &env(root), &mut |_, _| {}, cancel)
}

#[test]
fn stage_ok_wipes_old_and_verifies() {
    let d = tempfile::tempdir().unwrap();
    let src = make_app_folder(&d.path().join("s"), Layout::Python, "0.1.1", None, 0, None);
    let zp = make_release_zip(&src, &d.path().join("ErgoHub-0.1.1.zip"), "0.1.1");
    let root = d.path().join("update");
    fs::create_dir_all(root.join("지난_흔적").join("ErgoHub")).unwrap();
    fs::write(root.join("update.log"), "로그는 남는다").unwrap();
    let mut seen = vec![];
    let st = U::stage(&zp, None, &env(&root), &mut |f, t| seen.push((f, t.to_string())), &|| false).unwrap();
    let dir = Path::new(&st.staged_dir);
    assert!(dir.starts_with(&root) && dir.ends_with("ErgoHub"));
    assert_eq!(fs::read_to_string(dir.join("ver.txt")).unwrap(), "0.1.1");
    assert!(dir.join("update.json").is_file());
    assert_eq!(fs::read_to_string(dir.join("_internal/sub/한글.txt")).unwrap(), "가나다 0.1.1");
    assert_eq!(st.files, 4);
    assert!(Path::new(&st.stage_root).file_name().unwrap().to_string_lossy().starts_with("0.1.1_"));
    assert!(!root.join("지난_흔적").exists()); // 다른 풀기 흔적은 지운다
    assert!(root.join("update.log").is_file()); // 파일은 건드리지 않는다
    assert!(seen.last().unwrap().0 > 0.99 && seen.last().unwrap().1 == "풀고 검증 4/4", "{seen:?}");
}

#[test]
fn stage_sha_mismatch_rejected_and_cleaned() {
    let d = tempfile::tempdir().unwrap();
    let src = make_app_folder(&d.path().join("s"), Layout::Python, "0.1.1", None, 0, None);
    let mut m = build_manifest(&src, "DrawBOM", "0.1.1");
    for f in m["files"].as_array_mut().unwrap() {
        if f["path"] == "ver.txt" {
            f["sha256"] = json!("f".repeat(64)); // 크기는 같고 내용 해시만 다르다
        }
    }
    let zp = make_zip_with(&src, &d.path().join("ErgoHub-0.1.1.zip"), &m);
    assert!(inspect(&zp, "0.1.0").ok); // 목록 검사는 통과(해시는 풀면서 본다)
    let root = d.path().join("update");
    let e = stage_it(&zp, &root, &|| false).unwrap_err();
    assert!(e.0.contains("ver.txt"), "{e}");
    let dirs: Vec<_> = fs::read_dir(&root).unwrap().flatten().filter(|e| e.path().is_dir()).collect();
    assert!(dirs.is_empty(), "푼 것이 남았다");
}

#[test]
fn stage_refuses_non_update_and_cancel() {
    let d = tempfile::tempdir().unwrap();
    let x = write_zip(&d.path().join("x.zip"), &[("a", b"b".to_vec())]);
    assert!(stage_it(&x, &d.path().join("u"), &|| false).is_err());
    let src = make_app_folder(&d.path().join("s"), Layout::Rust, "0.1.1", None, 0, None);
    let zp = make_release_zip(&src, &d.path().join("ErgoHub-0.1.1.zip"), "0.1.1");
    let root = d.path().join("u2");
    let e = stage_it(&zp, &root, &|| true).unwrap_err();
    assert_eq!(e.0, "취소했습니다.");
    assert!(fs::read_dir(&root).unwrap().flatten().all(|e| !e.path().is_dir()));
}

/// 풀기도 마지막 방어선이다 — 검사를 지나친 값(`Inspect`)을 직접 줘도 설치 폴더 밖으로 나가는 경로는 막는다
#[test]
fn stage_blocks_paths_that_escape() {
    let d = tempfile::tempdir().unwrap();
    let z = write_zip(&d.path().join("ErgoHub-9.9.9.zip"), &[("ErgoHub/ergo-hub.exe", b"x".to_vec()), ("ErgoHub/../evil.txt", b"bad".to_vec())]);
    for evil in ["../evil.txt", "a/../../evil.txt", "/abs.txt", "C:/x.txt", "a/./b"] {
        let m = json!({"kind": "drawbom-update", "format": 1, "app": "DrawBOM", "version": "9.9.9",
                       "files": [{"path": evil, "size": 3, "sha256": hex_sha(b"bad")}]});
        let mut info = inspect(&z, "1.0.0");
        info.ok = true; // 일부러 거짓으로 통과시킨 값
        info.manifest = Some(m);
        info.version = "9.9.9".into();
        let root = d.path().join("update");
        let e = U::stage(&z, Some(info), &U::StageEnv { root: &root, app: &app(), current: "1.0.0", now: None }, &mut |_, _| {}, &|| false).unwrap_err();
        assert!(e.0.contains("위험한 경로"), "{evil}: {e}");
        assert!(!d.path().join("evil.txt").exists() && !root.join("evil.txt").exists());
    }
}

// ── 설치 폴더 ────────────────────────────────────────────────────────────
#[test]
fn install_info_rules() {
    let d = tempfile::tempdir().unwrap();
    let inst = make_app_folder(&d.path().join("inst"), Layout::Rust, "0.1.0", None, 0, None);
    let exe = inst.join("ergo-hub.exe");
    let w = |_: &Path| String::new();
    let i = U::install_info(&exe, true, false, &app(), &w);
    assert!(!i.ok && i.dev && i.reason.contains("개발 실행"));
    let i = U::install_info(&exe, false, true, &app(), &w);
    assert!(!i.ok && i.reason.contains("시연판") && i.reason.contains("ErgoHub_data"));
    // 이 판은 `_internal` 이 없어도 된다(원본과 다른 점) — 파이썬 판 폴더도 마찬가지
    let i = U::install_info(&exe, false, false, &app(), &w);
    assert!(i.ok, "{}", i.reason);
    assert_eq!(Path::new(&i.install_dir), U::resolve_path(&inst));
    let py = make_app_folder(&d.path().join("py"), Layout::Python, "0.1.0", None, 0, None);
    assert!(U::install_info(&py.join("ergo-hub.exe"), false, false, &app(), &w).ok);
    // exe 이름이 다르면 거절
    fs::write(inst.join("Other.exe"), "x").unwrap();
    assert!(!U::install_info(&inst.join("Other.exe"), false, false, &app(), &w).ok);
    // 쓸 권한이 없으면(설치 폴더 · 상위 폴더 각각) 거절하고 어느 쪽인지 말한다
    let deny_inst = |p: &Path| if p == U::resolve_path(&inst) { "액세스가 거부되었습니다".to_string() } else { String::new() };
    let i = U::install_info(&exe, false, false, &app(), &deny_inst);
    assert!(!i.ok && i.reason.contains("권한") && i.reason.contains("설치 폴더에"), "{}", i.reason);
    let deny_parent = |p: &Path| if p == U::resolve_path(inst.parent().unwrap()) { "거부".to_string() } else { String::new() };
    assert!(U::install_info(&exe, false, false, &app(), &deny_parent).reason.contains("상위 폴더"));
    // 실제로 쓸 수 있는 폴더는 통과, 없는 폴더는 오류 문구
    assert_eq!(U::can_write_dir(&inst), "");
    assert!(!U::can_write_dir(&inst.join("없는폴더")).is_empty());
    assert!(fs::read_dir(&inst).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(".drawbom_wtest_")));
    // 드라이브 맨 위(부모 없음)
    let i = U::install_info(Path::new("/ergo-hub.exe"), false, false, &app(), &w);
    assert!(!i.ok, "{}", i.reason);
}

// ── 백업·이전 판 ─────────────────────────────────────────────────────────
#[test]
fn backups_and_rollback_info() {
    let d = tempfile::tempdir().unwrap();
    let inst = make_app_folder(&d.path().join("i"), Layout::Rust, "2.0.0", None, 0, None);
    let parent = inst.parent().unwrap().to_path_buf();
    assert_eq!(U::backup_stamp("ErgoHub.bak_20261028-140301", "ErgoHub"), "20261028-140301");
    for n in ["ErgoHub.rollback_20261028-140301", "ErgoHub.failed_20261028-140301", "ErgoHub.bak_old", "Other.bak_20261028-140301", "ErgoHub.bak_20261028-14030"] {
        assert_eq!(U::backup_stamp(n, "ErgoHub"), "", "{n}");
    }
    assert_eq!(U::stamp_text("20261028-140301"), "2026-10-28 14:03");
    assert_eq!(U::stamp_text("모름"), "모름");
    let ok = U::InstallInfo { ok: true, reason: String::new(), install_dir: inst.display().to_string(), exe: String::new(), dev: false };
    let r = U::rollback_info(&ok, "ergo-hub.exe");
    assert!(!r.ok && r.reason.contains("되돌릴 이전 판이 없습니다"));
    let mk = |name: &str, with_exe: bool, ver: Option<&str>| {
        let b = parent.join(name);
        fs::create_dir_all(&b).unwrap();
        if with_exe {
            fs::write(b.join("ergo-hub.exe"), "x").unwrap();
        }
        if let Some(v) = ver {
            fs::write(b.join("update.json"), format!("{{\"version\": \"{v}\"}}")).unwrap();
        }
    };
    mk("ErgoHub.bak_20261001-090000", true, Some("1.43.2"));
    mk("ErgoHub.bak_20261015-090000", true, None);
    mk("ErgoHub.bak_20261020-090000", false, Some("9.9.9")); // 실행 파일이 없으면 뺀다
    mk("ErgoHub.bak_old", true, None);
    let baks = U::list_backups(&inst, "ergo-hub.exe");
    assert_eq!(baks.iter().map(|b| b.stamp.as_str()).collect::<Vec<_>>(), ["20261015-090000", "20261001-090000"]);
    assert_eq!(baks[1].version, "1.43.2");
    let r = U::rollback_info(&ok, "ergo-hub.exe");
    assert!(r.ok && r.stamp == "20261015-090000" && r.version.is_empty() && r.backups.len() == 2);
    // 설치 폴더 조건을 못 지키면 그 이유 그대로
    let no = U::InstallInfo { ok: false, reason: "시연판".into(), ..ok.clone() };
    let r = U::rollback_info(&no, "ergo-hub.exe");
    assert!(!r.ok && r.reason == "시연판" && r.backups.is_empty());
}

// ── 교체 스크립트 본문 — 원본이 만든 것과 한 글자도 다르지 않다 ───────────────────
#[cfg(unix)]
fn golden(name: &str) -> String {
    let raw = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/conf").join(name)).unwrap();
    raw.trim_start_matches('\u{feff}').replace("\r\n", "\n")
}

fn golden_opts() -> U::ScriptOpts {
    let root = Path::new("/srv/upd/update");
    let mut o = U::ScriptOpts::new(root, 4242, Path::new("DrawBOM.exe"), "1.43.2", "2.0.0");
    o.expected_files = Some(7);
    o.now = chrono::NaiveDate::from_ymd_opt(2026, 10, 28).unwrap().and_hms_opt(14, 3, 1);
    o
}

/// 파이썬 `write_updater_script`(update.py 688–751줄)가 같은 인수로 만든 파일 — `tests/fixtures/conf/golden_*.ps1`
#[cfg(unix)]
// 교체 스크립트 본문은 파이썬 원본이 만든 기준 파일과 글자까지 같아야 한다 — 경로·exe 이름은 임의 값이라 옛 글자 그대로 둔다(R0656)
#[test]
fn script_text_equals_python_output() {
    let o = golden_opts();
    let t = U::script_text(Path::new("/srv/upd/update/2.0.0_20261028-140301/DrawBOM"), Path::new("/srv/inst/DrawBOM"), "update", &o).unwrap();
    assert_eq!(t, golden("golden_update.ps1"));
    let t = U::script_text(Path::new("/srv/inst/DrawBOM.bak_20261001-090000"), Path::new("/srv/inst/DrawBOM"), "rollback", &o).unwrap();
    assert_eq!(t, golden("golden_rollback.ps1"));
    assert!(U::script_text(Path::new("/a"), Path::new("/b"), "엉뚱", &o).is_err());
}

#[test]
fn script_file_is_bom_crlf_and_named() {
    let d = tempfile::tempdir().unwrap();
    let mut o = golden_opts();
    o.script_dir = Some(d.path().join("scripts"));
    let p = U::write_updater_script(Path::new("/srv/upd/update/2.0.0_x/DrawBOM"), Path::new("/srv/inst/DrawBOM"), "update", &o).unwrap();
    let raw = fs::read(&p).unwrap();
    assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]));
    let body = String::from_utf8(raw[3..].to_vec()).unwrap();
    assert!(!body.replace("\r\n", "").contains('\n'), "줄바꿈이 CRLF 로만");
    assert!(p.file_name().unwrap().to_string_lossy().starts_with("drawbom_update_20261028-140301_"));
    let r = U::write_rollback_script(Path::new("/srv/inst/DrawBOM.bak_20261001-090000"), Path::new("/srv/inst/DrawBOM"), &o).unwrap();
    assert!(r.file_name().unwrap().to_string_lossy().starts_with("drawbom_rollback_"));
}

#[test]
fn script_values() {
    // 표식 대기 기본: 1.26.0 이상 판으로 가면 60초, 더 옛 판이면 0(예전 확인), 되돌리기는 늘 0
    let d = Path::new("/srv/upd/update");
    let staged = Path::new("/srv/upd/update/9.0.0_x/DrawBOM");
    let inst = Path::new("/srv/inst/DrawBOM");
    let get = |to: &str, mode: &str, f: &dyn Fn(&mut U::ScriptOpts)| {
        let mut o = U::ScriptOpts::new(d, 1, Path::new("DrawBOM.exe"), "1.0.0", to);
        o.expected_files = Some(3);
        f(&mut o);
        U::script_text(staged, inst, mode, &o).unwrap()
    };
    assert!(get("2.0.0", "update", &|_| {}).contains("$MarkSec     = 60\n"));
    assert!(get("1.25.0", "update", &|_| {}).contains("$MarkSec     = 0\n"));
    assert!(get("2.0.0", "rollback", &|_| {}).contains("$MarkSec     = 0\n"));
    assert!(get("2.0.0", "update", &|o| o.mark_seconds = Some(15)).contains("$MarkSec     = 15\n"));
    // 범위 보정(원본 max)
    let t = get("2.0.0", "update", &|o| { o.rename_retries = 0; o.keep_backups = 0; o.others_seconds = -5; o.check_seconds = -1 });
    for l in ["$Retries     = 1\n", "$KeepBak     = 1\n", "$OthersSec   = 0\n", "$CheckSec    = 0\n"] {
        assert!(t.contains(l), "{l}");
    }
    // 작은따옴표가 든 경로도 문자열이 깨지지 않는다
    assert_eq!(U::ps_quote("a'b"), "'a''b'");
    // 푼 폴더가 풀기 자리 바로 밑이면(위 폴더가 풀기 자리 자체) 풀기 폴더를 지우라고 하지 않는다
    let t = U::script_text(Path::new("/srv/upd/update/DrawBOM"), inst, "update", &U::ScriptOpts::new(d, 1, Path::new("DrawBOM.exe"), "1.0.0", "2.0.0")).unwrap();
    assert!(t.contains("$StageRoot   = ''\n"));
    assert!(U::script_text(Path::new("/x"), inst, "update", &U::ScriptOpts::new(d, 1, Path::new("DrawBOM.exe"), "1.0.0", "2.0.0")).unwrap().contains("$StageRoot   = ''\n"));
    // 실행 명령
    let c = U::updater_command("powershell.exe", Path::new("a.ps1"));
    #[cfg(windows)]
    assert_eq!(c, ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", "a.ps1"]);
    #[cfg(not(windows))]
    assert_eq!(c, ["powershell.exe", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", "a.ps1"]);
}

// ── 허브가 아닌 프로그램(ErgoDesigner 통합 앱, R0714 3차)이 같은 core 를 이름만 바꿔 쓴다 ──────────────────
fn designer() -> appinfo::AppProfile {
    appinfo::AppProfile { name: "ErgoDesigner".into(), pack: "ErgoDesigner".into(), exe_stem: "ergo-designer".into(), ..appinfo::drawbom() }
}

#[test]
fn other_program_profile_inspects_its_own_zip_and_names() {
    let d = tempfile::tempdir().unwrap();
    let exe = b"MZ-exe".to_vec();
    let m = json!({"kind": "drawbom-update", "format": 1, "app": "ErgoDesigner", "version": "0.1.1",
        "files": [{"path": "ergo-designer.exe", "size": exe.len(), "sha256": hex_sha(&exe)}]});
    let ok = write_zip(&d.path().join("ErgoDesigner-0.1.1.zip"), &[("ErgoDesigner/ergo-designer.exe", exe.clone()), ("ErgoDesigner/update.json", j(&m))]);
    let i = U::inspect_zip(&ok, "0.1.0", &designer());
    assert!(i.ok, "{}", i.error);
    assert_eq!((i.version.as_str(), i.compare.as_deref()), ("0.1.1", Some("new")));
    // 허브의 같은 zip 은 허브 프로필에서 업데이트가 아니다(app 이 다르다) — 서로 남의 zip 을 받지 않는다
    assert!(!U::inspect_zip(&ok, "2.0.0", &appinfo::drawbom()).ok);
    // 손상 판정은 자기 배포 이름(`<pack>-…zip`)에만 — 허브 이름은 통합 앱이 손상 판정으로 다루지 않고, 통합 앱 이름은 통합 앱이 손상으로 본다
    let bad = d.path().join("ErgoDesigner-0.1.2.zip");
    fs::write(&bad, b"PK\x03\x04 not really a zip".repeat(10)).unwrap();
    let i = U::inspect_zip(&bad, "0.1.0", &designer());
    assert!(i.is_update && !i.ok && i.error.contains("손상"), "{i:?}");
    assert!(!U::inspect_zip(&bad, "0.1.0", &appinfo::drawbom()).is_update);
    let hubname = d.path().join("ErgoHub-0.1.2.zip");
    fs::write(&hubname, b"PK\x03\x04 not really a zip".repeat(10)).unwrap();
    assert!(!U::inspect_zip(&hubname, "0.1.0", &designer()).is_update);
}

#[test]
fn started_mark_carries_the_program_name() {
    let d = tempfile::tempdir().unwrap();
    let (mark, res) = (d.path().join("started.json"), d.path().join("last_result.json"));
    fs::write(&res, r#"{"stamp": "20261130-101500"}"#).unwrap();
    let v = drawbom_core::update_mark::write_started_as("ErgoDesigner", "0.1.1", &mark, &res, 7, "2026-11-30T10:15:09").unwrap();
    assert_eq!((v["app"].as_str(), v["stamp"].as_str(), v["kind"].as_str()), (Some("ErgoDesigner"), Some("20261130-101500"), Some("drawbom-started")));
    assert_eq!(drawbom_core::update_mark::read_started(&mark).unwrap()["stamp"], json!("20261130-101500"));
}

// ── inspect_zip_with: 실행 파일이 없는 배포물(에르고캐드플러그인) ───────────────────────────
fn plugin_app() -> appinfo::AppProfile {
    appinfo::AppProfile { name: "ErgoCadPlugin".into(), pack: "ErgoCadPlugin".into(), exe_stem: "Install-TT".into(), display: "에르고캐드플러그인".into(), ..appinfo::drawbom() }
}

fn plugin_zip(path: &Path, version: &str, files: &[(&str, &[u8])], tamper: Option<&str>) -> std::path::PathBuf {
    let listed: Vec<_> = files.iter().map(|(p, d)| json!({"path": p, "size": d.len(), "sha256": update_common::hex_sha(d)})).collect();
    let man = json!({"kind": "drawbom-update", "format": 1, "app": "ErgoCadPlugin", "version": version, "built": "2026-12-18 17:00:00", "commit": "abc", "files": listed});
    let mut entries: Vec<(String, Vec<u8>)> = files.iter().map(|(p, d)| (format!("ErgoCadPlugin/{p}"), d.to_vec())).collect();
    if let Some(t) = tamper {
        entries.iter_mut().find(|(n, _)| n.ends_with(t)).unwrap().1.push(b'!'); // 크기·내용을 update.json 과 다르게
    }
    entries.push(("ErgoCadPlugin/update.json".to_string(), j(&man)));
    let refs: Vec<(&str, Vec<u8>)> = entries.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    update_common::write_zip(path, &refs)
}

#[test]
fn golden_inspect_with_required_file_accepts_pack_without_exe() {
    let d = tempfile::tempdir().unwrap();
    let files: &[(&str, &[u8])] = &[("Install-TT.ps1", b"# ps"), ("files/M3d.dll", b"MZ\x01\x02"), ("files/TT-version.txt", b"0.2.0\n")];
    let zp = plugin_zip(&d.path().join("ergo-cad-plugin-0.2.0.zip"), "0.2.0", files, None);
    let i = U::inspect_zip_with(&zp, "0.1.0", &plugin_app(), "Install-TT.ps1");
    assert!(i.is_update && i.ok, "{}", i.error);
    assert_eq!((i.version.as_str(), i.compare.as_deref(), i.files, i.app.as_str()), ("0.2.0", Some("new"), 3, "ErgoCadPlugin"));
    // 같은 zip 을 실행 파일 이름(Install-TT.exe)을 기대하는 옛 검사로 보면 거절 — 필수 파일 인자가 실제로 쓰인다
    let strict = U::inspect_zip(&zp, "0.1.0", &plugin_app());
    assert!(!strict.ok && strict.error.contains("Install-TT.exe"), "{}", strict.error);
}

#[test]
fn edge_inspect_with_required_missing_or_tampered_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let files: &[(&str, &[u8])] = &[("Install-TT.ps1", b"# ps"), ("files/M3d.dll", b"MZ\x01\x02")];
    let zp = plugin_zip(&d.path().join("a.zip"), "0.2.0", files, None);
    let missing = U::inspect_zip_with(&zp, "0.1.0", &plugin_app(), "Uninstall-TT.ps1");
    assert!(!missing.ok && missing.error.contains("Uninstall-TT.ps1"), "{}", missing.error);
    let bad = plugin_zip(&d.path().join("b.zip"), "0.2.0", files, Some("M3d.dll"));
    let i = U::inspect_zip_with(&bad, "0.1.0", &plugin_app(), "Install-TT.ps1");
    assert!(!i.ok && i.error.contains("크기가 update.json 과 다릅니다"), "{}", i.error);
    // 풀 때는 크기가 맞아도 내용(sha256)이 다르면 거절한다 — 같은 크기로 바꿔치기한 zip
    let sneaky = {
        let man_files = [("Install-TT.ps1", b"# ps".as_slice()), ("files/M3d.dll", b"MZ\x01\x02".as_slice())];
        let listed: Vec<_> = man_files.iter().map(|(p, dd)| json!({"path": p, "size": dd.len(), "sha256": update_common::hex_sha(dd)})).collect();
        let man = json!({"kind": "drawbom-update", "format": 1, "app": "ErgoCadPlugin", "version": "0.2.0", "files": listed});
        update_common::write_zip(&d.path().join("c.zip"), &[("ErgoCadPlugin/Install-TT.ps1", b"# ps".to_vec()), ("ErgoCadPlugin/files/M3d.dll", b"MZ\x09\x09".to_vec()), ("ErgoCadPlugin/update.json", j(&man))])
    };
    let info = U::inspect_zip_with(&sneaky, "0.1.0", &plugin_app(), "Install-TT.ps1");
    assert!(info.ok, "크기만 보는 목록 검사는 통과한다 — {}", info.error);
    let env = U::StageEnv { root: &d.path().join("stage"), app: &plugin_app(), current: "0.1.0", now: None };
    let err = U::stage(&sneaky, Some(info), &env, &mut |_, _| {}, &|| false).unwrap_err();
    assert!(err.0.contains("sha256") && err.0.contains("M3d.dll"), "{}", err.0);
}

#[test]
fn regression_inspect_zip_for_app_exe_is_unchanged() {
    // inspect_zip 은 그대로 실행 파일 이름(`<exe_stem>.exe`)을 필수로 본다 — 업데이트 zip 판정에 영향이 없다
    let d = tempfile::tempdir().unwrap();
    let src = make_app_folder(&d.path().join("s"), Layout::Python, "0.1.1", None, 0, None);
    let zp = make_release_zip(&src, &d.path().join("ErgoHub-0.1.1.zip"), "0.1.1");
    let a = U::inspect_zip(&zp, "0.1.0", &app());
    let b = U::inspect_zip_with(&zp, "0.1.0", &app(), &app().exe_name());
    assert!(a.ok);
    assert_eq!((a.ok, a.version, a.files, a.size, a.compare), (b.ok, b.version, b.files, b.size, b.compare));
}

#[test]
fn golden_powershell_made_release_zip_is_accepted_and_staged() {
    // 비공개 ErgoPlugins `m3d/install/Pack-Release.ps1`(New-ReleaseZip, pwsh 7.7.1 리눅스)가 만든 가짜 설치판 묶음 — 윈도 PowerShell 5.1 도 같은 항목 이름(/ 구분·UTF-8)을 쓴다.
    // 내용은 글자 몇 개짜리 틀(설치기·DLL 흉내)뿐이다. 다시 만들 때는 같은 스크립트로.
    let zp = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/ergo-cad-plugin-0.2.0.zip");
    let i = U::inspect_zip_with(&zp, "0.1.0", &plugin_app(), "Install-TT.ps1");
    assert!(i.is_update && i.ok, "{}", i.error);
    assert_eq!((i.version.as_str(), i.compare.as_deref(), i.files, i.app.as_str()), ("0.2.0", Some("new"), 5, "ErgoCadPlugin"));
    assert_eq!(i.commit, "golden");
    let d = tempfile::tempdir().unwrap();
    let env = U::StageEnv { root: d.path(), app: &plugin_app(), current: "0.1.0", now: None };
    let st = U::stage(&zp, Some(i), &env, &mut |_, _| {}, &|| false).unwrap();
    let top = Path::new(&st.staged_dir);
    assert_eq!(fs::read(top.join("files/M3d.dll")).unwrap(), b"MZ-stub-dll");
    assert!(top.join("설치.bat").is_file(), "한글 파일 이름도 풀린다");
    assert!(top.join("Install-TT.ps1").is_file() && top.join("lisp/PGA.lsp").is_file());
}
