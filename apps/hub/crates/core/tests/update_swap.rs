//! 교체 스크립트를 실제 PowerShell(리눅스 pwsh 7)로 돌려 가짜 설치 폴더를 바꿔 본다 — 원본 tests/test_drawbom_update.py `UpdaterScriptTest`
//! 와 test_drawbom_v1260_update.py 의 같은 흐름·같은 기대값. pwsh 가 없으면(`find_pwsh`) 건너뛴다.
//!
//! 윈도에서만 되는 것은 못 한다: 설치 폴더 exe 로 도는 다른 프로세스를 기다리는 시험(`Win32_Process`)·열린 파일이 이름 바꾸기를 막는 시험.
//! 그 둘은 docs/stage3/conf.md 의 '윈도 실기에서 볼 것'.
//!
//! 두 방향(파이썬 판 `_internal/` 모양 ↔ 이 판 모양)·이전 판으로·실패 되돌리기에서 설치 폴더에 남는 파일이 **정확히** zip 의 목록(+update.json)인지
//! 파일 목록으로 비교한다.

mod update_common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use drawbom_core::appinfo;
use drawbom_core::update as U;
use drawbom_core::update_mark as M;
use update_common::*;

const STAMP: &str = "20261028-140301";

fn now(sec: u32) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDate::from_ymd_opt(2026, 10, 28).unwrap().and_hms_opt(14, 3, sec)
}

struct Rig {
    _t: tempfile::TempDir,
    root: PathBuf,
    inst: PathBuf,
    update_root: PathBuf,
    marker: PathBuf,
    ps: String,
    pids: Vec<u32>,
}

impl Rig {
    /// `<임시>/한글 ' 폴더/설치/ErgoHub` — 한글·작은따옴표·공백이 든 경로에서도 도는지 같이 본다
    fn new(ps: String, layout: Layout, version: &str, exit_code: i32) -> Rig {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("한글 ' 폴더");
        let marker = root.join("launched.txt");
        let update_root = root.join("update");
        fs::create_dir_all(&update_root).unwrap();
        let inst = make_app_folder(&root.join("설치"), layout, version, Some(&marker), exit_code, None);
        Rig { _t: t, root, inst, update_root, marker, ps, pids: vec![] }
    }

    fn sleeper(&mut self, sec: &str) -> u32 {
        let mut c: Child = Command::new("sleep").arg(sec).spawn().unwrap();
        let pid = c.id();
        self.pids.push(pid);
        // 끝나면 바로 거둔다 — 안 거두면 좀비로 남아 PowerShell 의 Get-Process 가 계속 '살아 있다'고 본다
        std::thread::spawn(move || {
            let _ = c.wait();
        });
        pid
    }

    fn opts(&self, pid: u32, from: &str, to: &str) -> U::ScriptOpts {
        let mut o = U::ScriptOpts::new(&self.update_root, pid, Path::new("ergo-hub.exe"), from, to);
        o.check_seconds = 3;
        o.script_dir = Some(self.root.join("scripts"));
        o.now = now(1);
        o
    }

    /// 새 판 zip 을 검사·풀고 스크립트를 만들어 돌린다 → (종료코드, 푼 곳)
    fn update(&mut self, zip: &Path, from: &str, pid: u32, tweak: &dyn Fn(&mut U::ScriptOpts)) -> (i32, U::Staged) {
        let app = appinfo::drawbom();
        let info = U::inspect_zip(zip, from, &app);
        assert!(info.ok, "{}", info.error);
        let st = U::stage(zip, Some(info.clone()), &U::StageEnv { root: &self.update_root, app: &app, current: from, now: now(1) }, &mut |_, _| {}, &|| false).unwrap();
        #[cfg(unix)]
        {
            // 윈도 exe 와 달리 리눅스 가짜 exe(쉘 스크립트)는 실행 권한이 있어야 뜬다 — 풀기(stage)는 권한 비트를 다루지 않는다
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(Path::new(&st.staged_dir).join("ergo-hub.exe"), fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut o = self.opts(pid, from, &info.version);
        tweak(&mut o);
        let script = U::write_updater_script(Path::new(&st.staged_dir), &self.inst, "update", &o).unwrap();
        let raw = fs::read(&script).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "UTF-8 BOM");
        let rc = U::launch_updater(&self.ps, &script, true).unwrap().unwrap_or(-1);
        (rc, st)
    }

    fn rollback(&mut self, backup: &Path, from: &str, to: &str, pid: u32, tweak: &dyn Fn(&mut U::ScriptOpts)) -> i32 {
        let mut o = self.opts(pid, from, to);
        tweak(&mut o);
        let script = U::write_rollback_script(backup, &self.inst, &o).unwrap();
        U::launch_updater(&self.ps, &script, true).unwrap().unwrap_or(-1)
    }

    fn log(&self) -> String {
        M::log_tail(&self.update_root.join(M::LOG_NAME), 60)
    }

    fn result(&self) -> serde_json::Value {
        M::read_result(&self.update_root.join(M::RESULT_NAME)).expect("결과 파일")
    }

    fn ver(&self) -> String {
        fs::read_to_string(self.inst.join("ver.txt")).unwrap()
    }

    fn baks(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(self.inst.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("ErgoHub.bak_")).collect();
        v.sort();
        v
    }

    fn siblings_with(&self, mark: &str) -> Vec<PathBuf> {
        fs::read_dir(self.inst.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains(mark)).collect()
    }

    fn launched(&self) -> String {
        fs::read_to_string(&self.marker).unwrap_or_default()
    }

    /// 새 exe 가 떠서 marker 에 판을 적을 때까지(분리 실행이라 조금 늦을 수 있다)
    fn wait_marker(&self, text: &str) -> bool {
        for _ in 0..40 {
            if self.launched().contains(text) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        false
    }

    /// 새 판 폴더(zip 으로 만들 것)를 따로 지어 배포 zip 으로
    fn release(&self, layout: Layout, version: &str, exit_code: i32, started: Option<&str>) -> PathBuf {
        let src_root = self.root.join(format!("src_{version}_{layout:?}"));
        let st = self.update_root.join(M::STARTED_NAME);
        let res = self.update_root.join(M::RESULT_NAME);
        let tag = started.map(|s| if s == "@" { format!("@{}", res.display()) } else { s.to_string() });
        let src = make_app_folder(&src_root, layout, version, Some(&self.marker), exit_code, tag.as_deref().map(|t| (st.as_path(), t)));
        make_release_zip(&src, &self.root.join(format!("ErgoHub-{version}-{layout:?}.zip")), version)
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        for p in &self.pids {
            let _ = Command::new("kill").arg(p.to_string()).stderr(std::process::Stdio::null()).status();
        }
    }
}

fn manifest_files(zip: &Path) -> Vec<String> {
    let i = U::inspect_zip(zip, "0.0.1", &appinfo::drawbom());
    let mut v: Vec<String> = i.manifest.unwrap()["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().to_string()).collect();
    v.push("update.json".into());
    v.sort();
    v
}

// ── 원본 UpdaterScriptTest ────────────────────────────────────────────────
#[test]
fn success_replaces_and_keeps_two_backups() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    // 1.26.3 — 실행 파일이 든 폴더만 백업으로 센다
    let parent = r.inst.parent().unwrap().to_path_buf();
    let (oldest, older) = (parent.join("ErgoHub.bak_20000101-000000"), parent.join("ErgoHub.bak_20000102-000000"));
    for b in [&oldest, &older] {
        fs::create_dir_all(b).unwrap();
        fs::write(b.join("ergo-hub.exe"), "x").unwrap();
    }
    let hand_made = parent.join("ErgoHub.bak_old"); // 손으로 만든 이름은 건드리지 않는다
    fs::create_dir_all(&hand_made).unwrap();
    let zp = r.release(Layout::Python, "0.1.1", 0, None);
    let pid = r.sleeper("1");
    let (rc, st) = r.update(&zp, "0.1.0", pid, &|_| {});
    let log = r.log();
    assert_eq!(rc, 0, "{log}");
    assert_eq!(r.ver(), "0.1.1");
    assert_eq!(fs::read_to_string(r.inst.join("_internal/sub/한글.txt")).unwrap(), "가나다 0.1.1");
    assert!(r.inst.join("update.json").is_file());
    let baks = r.baks();
    assert_eq!(baks.len(), 3, "{baks:?}"); // 방금 것 + 그 전 것 2개, 가장 오래된 것은 지움 (+ 손으로 만든 .bak_old)
    assert!(!oldest.exists() && older.exists() && hand_made.exists());
    let newest = baks.iter().find(|b| b.to_string_lossy().ends_with(STAMP)).expect("방금 백업");
    assert_eq!(fs::read_to_string(newest.join("ver.txt")).unwrap(), "0.1.0");
    assert!(r.wait_marker("0.1.1"));
    assert!(!Path::new(&st.stage_root).exists(), "풀기 폴더를 지운다");
    let res = r.result();
    assert_eq!((res["status"].as_str(), res["from"].as_str(), res["to"].as_str()), (Some("ok"), Some("0.1.0"), Some("0.1.1")));
    assert!(log.contains("앱 종료 확인") && log.contains("성공 0.1.0 -> 0.1.1"), "{log}");
    M::mark_result_reported(&r.update_root.join(M::RESULT_NAME));
    assert!(M::read_result(&r.update_root.join(M::RESULT_NAME)).is_none());
}

#[test]
fn new_exe_fails_restores() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let zp = r.release(Layout::Python, "0.1.1", 3, None);
    let pid = r.sleeper("1");
    let (rc, st) = r.update(&zp, "0.1.0", pid, &|_| {});
    let log = r.log();
    assert_eq!(rc, 5, "{log}");
    assert_eq!(r.ver(), "0.1.0");
    assert!(r.baks().is_empty() && r.siblings_with(".failed_").is_empty());
    assert!(r.wait_marker("0.1.0"), "기존 버전을 다시 띄운다");
    let res = r.result();
    assert_eq!((res["status"].as_str(), res["running"].as_str()), (Some("fail"), Some("0.1.0")));
    assert!(log.contains("되돌림 완료"), "{log}");
    // 실패하면 푼 폴더는 남긴다(다음 stage 가 지운다) — 원본과 같다
    assert!(Path::new(&st.stage_root).exists());
}

/// 새 폴더를 놓은 뒤 파일 수가 기대와 다르면 되돌린다(원본 3) 의 `$Expected` 검사)
#[test]
fn wrong_file_count_restores() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let zp = r.release(Layout::Rust, "0.1.1", 0, None);
    let pid = r.sleeper("1");
    let (rc, _) = r.update(&zp, "0.1.0", pid, &|o| o.expected_files = Some(99));
    assert_eq!(rc, 4, "{}", r.log());
    assert_eq!(r.ver(), "0.1.0");
    assert!(r.inst.join("_internal").is_dir(), "옛 폴더가 그대로 돌아왔다");
    assert!(r.baks().is_empty() && r.siblings_with(".failed_").is_empty());
    assert_eq!(r.result()["status"], "fail");
    assert!(r.log().contains("파일 수가 다름"));
}

/// 폴더 이름을 못 바꾸면(상위 폴더에 쓸 수 없음) 아무것도 안 바꾼다 — 원본 test_rename_blocked_changes_nothing(윈도는 열린 파일, 여기는 권한)
#[cfg(unix)]
#[test]
fn rename_blocked_changes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let zp = r.release(Layout::Rust, "0.1.1", 0, None);
    let parent = r.inst.parent().unwrap().to_path_buf();
    let pid = r.sleeper("1");
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o555)).unwrap();
    let (rc, _) = r.update(&zp, "0.1.0", pid, &|o| o.rename_retries = 2);
    fs::set_permissions(&parent, fs::Permissions::from_mode(0o755)).unwrap();
    if rc != 3 && fs::create_dir(parent.join("권한시험")).is_ok() {
        eprintln!("건너뜀: 이 계정은 읽기 전용 폴더에도 쓸 수 있다(root)");
        return;
    }
    assert_eq!(rc, 3, "{}", r.log());
    assert_eq!(r.ver(), "0.1.0");
    assert!(r.baks().is_empty());
    assert_eq!(r.result()["status"], "fail");
    assert!(r.wait_marker("0.1.0"));
    assert!(r.log().contains("실패: 설치 폴더 이름을 바꾸지 못함"));
}

#[test]
fn app_not_exiting_times_out() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let zp = r.release(Layout::Rust, "0.1.1", 0, None);
    let pid = r.sleeper("30");
    let t0 = std::time::Instant::now();
    let (rc, _) = r.update(&zp, "0.1.0", pid, &|o| o.wait_seconds = 2);
    assert_eq!(rc, 2, "{}", r.log());
    assert!(t0.elapsed().as_secs() < 20);
    assert_eq!(r.ver(), "0.1.0");
    assert!(r.baks().is_empty());
    assert!(r.result()["message"].as_str().unwrap().contains("끝나지 않"));
    assert!(!r.marker.exists(), "아무것도 띄우지 않았다");
}

// ── 1.26.0 정상 시작 표식·되돌리기 모드 ─────────────────────────────────────
#[test]
fn mark_seen_confirms() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let zp = r.release(Layout::Rust, "0.1.1", 0, Some(STAMP));
    let pid = r.sleeper("1");
    let (rc, _) = r.update(&zp, "0.1.0", pid, &|o| o.mark_seconds = Some(15));
    let log = r.log();
    assert_eq!(rc, 0, "{log}");
    assert_eq!(r.ver(), "0.1.1");
    assert!(log.contains("정상 시작 표식 확인"), "{log}");
    assert_eq!(M::read_started(&r.update_root.join(M::STARTED_NAME)).unwrap()["stamp"], STAMP);
    assert_eq!(r.result()["status"], "ok");
}

#[test]
fn mark_missing_restores() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let zp = r.release(Layout::Rust, "0.1.1", 0, Some("19990101-000000")); // 다른 stamp 의 표식은 성공이 아님
    let pid = r.sleeper("1");
    let (rc, _) = r.update(&zp, "0.1.0", pid, &|o| o.mark_seconds = Some(15));
    let log = r.log();
    assert_eq!(rc, 5, "{log}");
    assert_eq!(r.ver(), "0.1.0");
    assert!(log.contains("정상 시작 표식을 남기기 전에 끝남"), "{log}");
    assert!(r.siblings_with(".failed_").is_empty());
    assert!(r.wait_marker("0.1.0"));
    assert_eq!(r.result()["status"], "fail");
}

/// 표식을 남기지 않고 멈춘 새 판(죽지는 않음) — 시간 안에 표식이 없으면 끝내고 되돌린다
#[test]
fn mark_timeout_kills_stuck_new_app_and_restores() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "0.1.0", 0);
    let stuck = r.root.join("stuck");
    let src = make_app_folder(&stuck, Layout::Rust, "0.1.1", Some(&r.marker), 0, None);
    write_exe(&src.join("ergo-hub.exe"), format!("#!/bin/sh\necho 0.1.1 >> {}\nsleep 60\n", sq(&r.marker.display().to_string())).as_bytes());
    let zp = make_release_zip(&src, &r.root.join("ErgoHub-0.1.1.zip"), "0.1.1");
    let pid = r.sleeper("1");
    let t0 = std::time::Instant::now();
    let (rc, _) = r.update(&zp, "0.1.0", pid, &|o| o.mark_seconds = Some(3));
    let log = r.log();
    assert_eq!(rc, 5, "{log}");
    assert!(t0.elapsed().as_secs() < 30);
    assert_eq!(r.ver(), "0.1.0");
    assert!(log.contains("정상 시작 표식을 남기지 않음") && log.contains("새 프로그램을 끝냄"), "{log}");
    assert!(r.baks().is_empty() && r.siblings_with(".failed_").is_empty());
}

#[test]
fn rollback_mode_swaps_to_backup() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Rust, "0.1.0", 0);
    let bk = make_app_folder(&r.root.join("bk"), Layout::Python, "0.0.9", Some(&r.marker), 0, None);
    let bak = r.inst.parent().unwrap().join("ErgoHub.bak_20000101-000000");
    fs::rename(&bk, &bak).unwrap();
    let pid = r.sleeper("1");
    let rc = r.rollback(&bak, "0.1.0", "0.0.9", pid, &|_| {});
    let log = r.log();
    assert_eq!(rc, 0, "{log}");
    assert_eq!(r.ver(), "0.0.9");
    assert!(!bak.exists(), "쓴 백업은 설치 폴더가 된다");
    assert!(r.siblings_with(".rollback_").is_empty(), "비켜 둔 판을 지운다");
    assert!(r.wait_marker("0.0.9"));
    let res = r.result();
    assert_eq!((res["status"].as_str(), res["mode"].as_str(), res["from"].as_str(), res["to"].as_str()), (Some("ok"), Some("rollback"), Some("0.1.0"), Some("0.0.9")));
    assert!(log.contains("이전 판으로 되돌림 성공"), "{log}");
    assert!(r.inst.join("_internal").is_dir() && !r.inst.join("resources").exists(), "파이썬 모양으로 돌아왔다");
}

#[test]
fn rollback_old_fails_returns_current() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Rust, "0.1.0", 0);
    let bk = make_app_folder(&r.root.join("bk"), Layout::Python, "0.0.9", Some(&r.marker), 3, None);
    let bak = r.inst.parent().unwrap().join("ErgoHub.bak_20000101-000000");
    fs::rename(&bk, &bak).unwrap();
    let pid = r.sleeper("1");
    let rc = r.rollback(&bak, "0.1.0", "0.0.9", pid, &|_| {});
    assert_eq!(rc, 5, "{}", r.log());
    assert_eq!(r.ver(), "0.1.0");
    assert_eq!(fs::read_to_string(bak.join("ver.txt")).unwrap(), "0.0.9", "백업은 제 이름으로 남는다");
    assert!(r.siblings_with(".rollback_").is_empty());
    let res = r.result();
    assert_eq!((res["status"].as_str(), res["mode"].as_str(), res["running"].as_str()), (Some("fail"), Some("rollback"), Some("0.1.0")));
}

// ── 두 방향 · 남는 것 없음 ─────────────────────────────────────────────────
/// ① 파이썬 1.43.2(`_internal/` 있음)가 이 판 zip(exe + 자료) 을 바꾼다 ② 이 판이 파이썬 판 zip 을 바꾼다 ③ [이전 판으로] —
/// 매번 설치 폴더의 파일 목록이 zip 의 목록(+update.json)과 **정확히** 같고, 옛 모양의 파일이 하나도 남지 않는다.
#[test]
fn both_directions_leave_nothing_behind() {
    let Some(ps) = find_pwsh() else { return };
    let mut r = Rig::new(ps, Layout::Python, "1.43.2", 0);
    let py_files: Vec<String> = listing(&r.inst);
    assert!(py_files.iter().any(|f| f.starts_with("_internal/")));
    // ① 파이썬 → 이 판. 새 판은 실제처럼 결과 파일에서 stamp 를 읽어 표식을 남긴다(표식 대기 60초 규칙 그대로)
    let rust_zip = r.release(Layout::Rust, "2.0.0", 0, Some("@"));
    let pid = r.sleeper("1");
    let (rc, _) = r.update(&rust_zip, "1.43.2", pid, &|o| o.now = now(1));
    assert_eq!(rc, 0, "{}", r.log());
    let mut want = manifest_files(&rust_zip);
    want.sort();
    assert_eq!(listing(&r.inst), want, "① 이 판 모양 그대로 — 파이썬 판 파일이 남지 않았다");
    assert!(!r.inst.join("_internal").exists());
    assert_eq!(r.ver(), "2.0.0");
    assert!(r.wait_marker("2.0.0"));
    assert!(M::read_started(&r.update_root.join(M::STARTED_NAME)).unwrap()["stamp"] == STAMP);
    let bak1 = r.baks();
    assert_eq!(bak1.len(), 1);
    assert_eq!(listing(&bak1[0]), py_files, "백업에는 파이썬 판이 통째로 있다");
    // ② 이 판 → 파이썬 판(더 새 판 2.1.0 이 파이썬 모양이라고 가정 — 표식 없는 옛 방식도 같이 본다)
    let py_zip = r.release(Layout::Python, "2.1.0", 0, Some("@"));
    let pid = r.sleeper("1");
    let (rc, _) = r.update(&py_zip, "2.0.0", pid, &|o| o.now = now(2));
    assert_eq!(rc, 0, "{}", r.log());
    let mut want = manifest_files(&py_zip);
    want.sort();
    assert_eq!(listing(&r.inst), want, "② 파이썬 모양 그대로 — 이 판 파일이 남지 않았다");
    assert!(!r.inst.join("resources").exists());
    assert_eq!(r.baks().len(), 2, "백업은 직전 두 개");
    // ③ [이전 판으로] — 가장 최근 백업(= 2.0.0, 이 판 모양)으로
    let inst = U::InstallInfo { ok: true, reason: String::new(), install_dir: r.inst.display().to_string(), exe: String::new(), dev: false };
    let ri = U::rollback_info(&inst, "ergo-hub.exe");
    assert!(ri.ok && ri.stamp.ends_with("140302"), "{ri:?}");
    let pid = r.sleeper("1");
    let rc = r.rollback(Path::new(&ri.backup), "2.1.0", "2.0.0", pid, &|o| o.now = now(3));
    assert_eq!(rc, 0, "{}", r.log());
    assert_eq!(r.ver(), "2.0.0");
    assert!(!r.inst.join("_internal").exists() && r.inst.join("resources").is_dir(), "③ 이 판 모양으로 돌아왔다");
    assert!(r.siblings_with(".rollback_").is_empty());
    assert_eq!(r.baks().len(), 1, "쓴 백업은 설치 폴더가 되어 하나 줄었다");
    // 한 번 더 [이전 판으로] — 이번엔 파이썬 1.43.2 모양
    let ri = U::rollback_info(&inst, "ergo-hub.exe");
    assert!(ri.ok);
    let pid = r.sleeper("1");
    let rc = r.rollback(Path::new(&ri.backup), "2.0.0", "1.43.2", pid, &|o| o.now = now(4));
    assert_eq!(rc, 0, "{}", r.log());
    assert_eq!(listing(&r.inst), py_files, "처음 파이썬 판과 파일 하나 안 틀리게 돌아왔다");
    assert!(r.baks().is_empty() && r.siblings_with(".rollback_").is_empty() && r.siblings_with(".failed_").is_empty());
}
