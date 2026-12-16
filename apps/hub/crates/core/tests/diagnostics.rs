//! 진단 기록 — 원본 tests/test_drawbom_v1220_notes_diagnostics.py · test_drawbom_v1370_stability.py 의 규칙 시험(머리줄·회전·상한·실패 무시·잠금·화면 응답 지연·실행 표식).
//! 임시 폴더만 쓴다. 값은 모두 지어낸 것. (패닉 훅 설치는 전역이라 tests/diagnostics_install.rs 에 따로 둔다.)

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use drawbom_core::diagnostics as D;
use serde_json::json;

struct T {
    _t: tempfile::TempDir,
    dir: PathBuf,
}

fn t() -> T {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("logs");
    T { _t: t, dir }
}

fn rec(d: &Path) -> Recorder {
    D::Recorder::new(Some(d), D::MAX_BYTES, D::BACKUPS, D::STALL_SECONDS)
}
type Recorder = D::Recorder;

fn read(r: &Recorder) -> String {
    fs::read_to_string(&r.path).unwrap_or_default()
}

fn count(s: &str, pat: &str) -> usize {
    s.matches(pat).count()
}

fn count_files(d: &Path, prefix: &str, ext: &str) -> usize {
    fs::read_dir(d).map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(prefix) && e.file_name().to_string_lossy().ends_with(ext)).count()).unwrap_or(0)
}

#[test]
fn header_has_version_time_pid_and_kind() {
    let x = t();
    let r = rec(&x.dir);
    assert!(r.write("exception", "Traceback\nValueError: 기록 확인"));
    let s = read(&r);
    assert!(s.contains(&format!("ErgoHub {}", env!("CARGO_PKG_VERSION"))), "{s}");
    assert!(s.contains(&format!("pid={}", std::process::id())));
    assert!(s.contains("[exception]"));
    let re_ok = s.lines().any(|l| l.len() > 20 && l.as_bytes()[4] == b'-' && l.as_bytes()[10] == b'T' && l.as_bytes()[13] == b':');
    assert!(re_ok, "시각 모양(YYYY-MM-DDTHH:MM:...)이 아님: {s}");
    assert!(s.contains("ValueError: 기록 확인"));
}

#[test]
fn default_path_is_logs_runtime_log_under_local_root() {
    let x = t();
    // LOCALAPPDATA 를 바꾸므로 이 시험만 환경을 만진다(다른 시험은 폴더를 직접 넘긴다)
    std::env::set_var("LOCALAPPDATA", &x.dir);
    let r = D::Recorder::with_defaults();
    std::env::remove_var("LOCALAPPDATA");
    assert_eq!(r.path, x.dir.join("ErgoHub").join("logs").join("runtime.log"));
}

#[test]
fn byte_and_file_limits_hold_for_large_korean_record() {
    let x = t();
    let r = D::Recorder::new(Some(&x.dir), 512, 2, 5.0);
    for _ in 0..12 {
        assert!(r.write("test", &"한글".repeat(2000)));
    }
    let files: Vec<_> = fs::read_dir(&x.dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("runtime.log")).collect();
    assert_eq!(files.len(), 4, "현재 + 백업 둘 + 고정 잠금 파일: {:?}", files.iter().map(|e| e.file_name()).collect::<Vec<_>>());
    for f in &files {
        assert!(f.metadata().unwrap().len() <= 512, "{:?}", f.file_name());
    }
    assert!(read(&r).contains("[truncated]"));
    // 자른 글이 글자 중간에서 깨지지 않는다
    assert!(!read(&r).contains('\u{fffd}'));
}

#[test]
fn failure_never_escapes_and_held_lock_skips() {
    let x = t();
    // 기록 자리를 만들 수 없음(파일이 폴더 자리에 있다) → false, 패닉 없음
    fs::write(&x.dir, "파일").unwrap();
    let bad = rec(&x.dir.join("sub"));
    assert!(!bad.write("test", "실패"));
    bad.exception("실패");
    fs::remove_file(&x.dir).unwrap();
    let r = rec(&x.dir);
    assert!(r.write("test", "다음 기록"));
    assert!(read(&r).contains("다음 기록"));
    // 다른 창이 잠금을 쥐고 있으면 그 기록은 건너뛴다
    let lock = fs::OpenOptions::new().read(true).append(true).create(true).open(x.dir.join("runtime.log.lock")).unwrap();
    assert!(lock.try_lock().is_ok());
    assert!(!r.write("test", "다른 창이 기록 중"));
    lock.unlock().unwrap();
    drop(lock);
    assert!(!read(&r).contains("다른 창이 기록 중"));
    assert!(r.write("test", "잠금이 풀린 뒤"));
}

#[test]
fn watchdog_records_once_then_recovers() {
    let x = t();
    let r = Arc::new(D::Recorder::new(Some(&x.dir), D::MAX_BYTES, D::BACKUPS, 0.03));
    r.heartbeat();
    let end = Instant::now() + Duration::from_secs(2);
    while !r.path.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(r.path.exists(), "감시 스레드가 지연을 적어야 한다");
    r.close(); // 읽기와 감시 쓰기가 겹치지 않게
    let s = read(&r);
    assert!(s.contains("[stall]") && s.contains("화면 응답 없음"), "{s}");
    r.check_stall(); // 이미 적었다 — 한 번만
    assert_eq!(read(&r), s);
    r.heartbeat(); // 신호가 오면 되살아난다
    assert!(!r.stalled());
    r.check_stall_at(Instant::now() + Duration::from_secs(1));
    assert_eq!(count(&read(&r), "[stall]"), 2);
}

#[test]
fn watchdog_waits_for_first_signal_and_pause_prevents_false_stall() {
    let x = t();
    let r = Arc::new(D::Recorder::new(Some(&x.dir), D::MAX_BYTES, D::BACKUPS, 5.0));
    r.check_stall_at(Instant::now() + Duration::from_secs(100)); // 첫 신호 전
    assert!(!r.path.exists());
    r.heartbeat();
    r.check_stall(); // 막 신호를 받음
    assert!(!r.path.exists());
    r.pause(); // 화면이 안 보임
    r.check_stall_at(Instant::now() + Duration::from_secs(100));
    assert!(!r.path.exists());
    r.close();
}

#[test]
fn stall_write_failure_is_still_marked_stalled() {
    let x = t();
    fs::write(&x.dir, "파일").unwrap();
    let r = Arc::new(D::Recorder::new(Some(&x.dir.join("sub")), D::MAX_BYTES, D::BACKUPS, 5.0));
    r.heartbeat_at(Instant::now() - Duration::from_secs(10));
    r.check_stall();
    assert!(r.stalled(), "기록에 실패해도 다시 시도해 앱을 흔들지 않는다");
    r.close();
}

fn marker(dir: &Path, name: &str, body: &str) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let p = dir.join(format!("run-{name}.json"));
    fs::write(&p, body).unwrap();
    p
}

#[test]
fn unclean_marker_is_reported_once_and_removed() {
    let x = t();
    let r = rec(&x.dir);
    let m = marker(&x.dir, "1-aa", &json!({"version": "1.9.9", "pid": 4242, "started_at": "2026-11-01T09:00:00+09:00", "mode": "--clock", "clean": false}).to_string());
    r.recover();
    let s = read(&r);
    assert_eq!(count(&s, "[unclean-exit]"), 1, "{s}");
    assert!(s.contains("previous_version=1.9.9 previous_pid=4242 previous_started_at=2026-11-01T09:00:00+09:00 previous_mode=--clock"), "{s}");
    assert!(!m.exists());
    r.recover();
    assert_eq!(count(&read(&r), "[unclean-exit]"), 1, "두 번째에는 적을 것이 없다");
}

#[test]
fn clean_marker_is_silent_and_removed() {
    let x = t();
    let r = rec(&x.dir);
    let m = marker(&x.dir, "2-bb", &json!({"version": "2.0.0", "pid": 1, "started_at": "x", "mode": "main", "clean": true}).to_string());
    r.recover();
    assert!(read(&r).is_empty());
    assert!(!m.exists());
}

#[test]
fn clean_marker_with_crash_stack_is_reported_as_native_fault() {
    let x = t();
    let r = rec(&x.dir);
    let m = marker(&x.dir, "3-cc", &json!({"version": "1.43.2", "pid": 7, "started_at": "x", "mode": "main", "clean": true}).to_string());
    let crash = m.with_extension("crash");
    fs::write(&crash, "Fatal Python error: 가짜\nThread 1:\n").unwrap();
    r.recover();
    let s = read(&r);
    assert!(s.contains("[native-fault]") && s.contains("정상 종료 (clean=True)") && s.contains("Fatal Python error: 가짜"), "{s}");
    assert!(!s.contains("[unclean-exit]"));
    assert!(!m.exists() && !crash.exists());
}

#[test]
fn invalid_marker_is_reported_as_unclean_with_notice() {
    let x = t();
    let r = rec(&x.dir);
    for (i, body) in ["{깨짐", "[1,2]", "", "7"].iter().enumerate() {
        marker(&x.dir, &format!("4-{i}"), body);
    }
    r.recover();
    let s = read(&r);
    assert_eq!(count(&s, "[unclean-exit]"), 4);
    assert_eq!(count(&s, "[invalid-run-marker]"), 4);
    assert_eq!(count_files(&x.dir, "run-", ".json"), 0);
}

/// 기록기가 쥐고 있는 표식의 내용 — 윈도는 잠긴 파일을 다른 핸들로 못 읽으므로(코드 33) 잠겨 있음만 확인하고 None
fn held_meta(m: &Path) -> Option<serde_json::Value> {
    match fs::read_to_string(m) {
        Ok(s) => Some(serde_json::from_str(&s).unwrap()),
        Err(e) => {
            assert!(cfg!(windows) && e.raw_os_error() == Some(33), "{e}");
            None
        }
    }
}

#[test]
fn live_marker_is_left_alone_and_clean_close_leaves_no_unclean() {
    let x = t();
    let a = rec(&x.dir);
    a.start(&["--clock".to_string()]);
    assert_eq!(count_files(&x.dir, "run-", ".json"), 1);
    let m = fs::read_dir(&x.dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
    if let Some(meta) = held_meta(&m) {
        assert_eq!(meta["clean"], json!(false));
    }
    // 살아 있는 쪽(a)이 쥔 표식은 다른 기록기의 recover 가 건드리지 않는다
    let b = rec(&x.dir);
    b.recover();
    assert!(m.exists());
    assert!(read(&b).is_empty());
    // 정상 종료 → clean=true. 쥐고 있던 핸들이 풀린 뒤 다음 시작은 아무것도 적지 않는다
    a.close();
    drop(a);
    let meta: serde_json::Value = serde_json::from_str(&fs::read_to_string(&m).unwrap()).unwrap();
    assert_eq!((&meta["clean"], &meta["mode"], &meta["pid"]), (&json!(true), &json!("--clock"), &json!(std::process::id())));
    b.recover();
    assert!(!read(&b).contains("[unclean-exit]"));
    assert!(!m.exists());
}

#[test]
fn start_without_close_is_unclean_on_next_start() {
    let x = t();
    let a = rec(&x.dir);
    a.start(&[]);
    drop(a); // 프로세스가 끝난 것과 같다(닫지 않음 — 핸들만 풀림)
    let b = rec(&x.dir);
    b.start(&[]);
    assert_eq!(count(&read(&b), "[unclean-exit]"), 1, "{}", read(&b));
    b.close();
}
