//! 진단 기록 설치(패닉 훅은 전역) — 스레드 패닉이 `[exception]` 으로 남고, 두 번 설치해도 같은 기록기이며, 원래 훅도 계속 불린다.

use std::sync::atomic::{AtomicBool, Ordering};

use drawbom_core::diagnostics as D;

static OLD_CALLED: AtomicBool = AtomicBool::new(false);

#[test]
fn panic_hook_records_and_keeps_original_hook() {
    // 실행 표식은 프로세스가 끝날 때까지 잠겨 있고 윈도는 잠긴 파일을 못 읽는다 — 기록은 자식 프로세스(이 시험을 다시 부름)가 하고 표식은 끝난 뒤에 읽는다
    const CHILD: &str = "DIAG_INSTALL_TEST_DIR";
    let Some(dir) = std::env::var_os(CHILD) else {
        let t = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let out = std::process::Command::new(exe).args(["--exact", "panic_hook_records_and_keeps_original_hook"]).env(CHILD, t.path()).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        let marker = std::fs::read_dir(t.path().join("ErgoHub").join("logs")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
        assert!(std::fs::read_to_string(marker).unwrap().contains("\"clean\":true"));
        return;
    };
    std::env::set_var("LOCALAPPDATA", dir);
    std::panic::set_hook(Box::new(|_| OLD_CALLED.store(true, Ordering::SeqCst))); // 원래 훅(시험 틀의 출력 대신)
    let r1 = D::install(&["--selftest".to_string()]);
    let r2 = D::install(&[]);
    assert!(std::ptr::eq(r1, r2), "두 번 설치해도 같은 기록기");
    let _ = std::thread::spawn(|| panic!("스레드 실패 가짜")).join();
    let log = std::fs::read_to_string(&r1.path).unwrap();
    assert!(log.contains("[start]") && log.contains("--selftest"), "{log}");
    assert!(log.contains("[exception]") && log.contains("스레드 실패 가짜"), "{log}");
    assert!(OLD_CALLED.load(Ordering::SeqCst), "원래 훅도 불린다");
    D::record_report("js-error", "화면 오류 가짜");
    assert!(std::fs::read_to_string(&r1.path).unwrap().contains("[js-error]"));
    D::shutdown();
}
