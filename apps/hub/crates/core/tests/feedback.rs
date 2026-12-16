//! 개선 요청 쓰기 — 원본 tests/test_drawbom_feedback.py 의 규칙 시험(파일 이름·내용·같은 이름 번호·동시 쓰기·보관함·시간 초과·저장 폴더 순서·안내 한 번).
//! 임시 폴더만 쓴다(실제 공유 폴더에 쓰지 않는다). 값은 모두 지어낸 것.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, NaiveDateTime};
use drawbom_core::feedback as F;
use serde_json::json;

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 9, 30).unwrap().and_hms_opt(14, 3, 22).unwrap()
}

fn req_with(title: &str, body: &str, tab: &str, user: &str) -> F::Request {
    F::make_request(title, body, "DrawBOM", "1.1.0", tab, now(), user, "PC-TEST").unwrap()
}

fn req() -> F::Request {
    req_with("표 열 너비 기억", "줄1\n줄2", "도면 검색", "tester")
}

struct Dirs {
    _t: tempfile::TempDir,
    share: PathBuf,
    outbox: PathBuf,
    root: PathBuf,
}

fn dirs() -> Dirs {
    let t = tempfile::tempdir().unwrap();
    let share = t.path().join("share");
    fs::create_dir(&share).unwrap();
    let outbox = t.path().join("outbox");
    let root = t.path().to_path_buf();
    Dirs { _t: t, share, outbox, root }
}

fn names(d: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    v.sort();
    v
}

const T5: Duration = Duration::from_secs(5);

#[test]
fn file_name_matches_original() {
    assert_eq!(F::file_name(&req()), "20260930-140322_tester_표 열 너비 기억.md");
    let r = req_with("a/b\\c:d*e?f\"g<h>i|j 가나다라마바사아자차카", "x", "", "dom\\user");
    let n = F::file_name(&r);
    for ch in "/\\:*?\"<>|".chars() {
        assert!(!n.contains(ch), "{n}");
    }
    assert_eq!(n, "20260930-140322_dom_user_a_b_c_d_e_f_g_h_i_j.md"); // 앞 20자 뒤 끝 공백 제거
}

#[test]
fn title_is_one_line_and_required() {
    assert_eq!(req_with("  두\n줄  ", "x", "", "u").title, "두 줄");
    assert_eq!(F::make_request("  ", "x", "p", "v", "", now(), "u", "h").unwrap_err(), F::TITLE_REQUIRED);
    assert_eq!(F::make_request("t", "\n \n", "p", "v", "", now(), "u", "h").unwrap_err(), F::BODY_REQUIRED);
}

#[test]
fn render_has_all_fields_and_tab_only_when_present() {
    let t = F::render(&req());
    for s in ["# 표 열 너비 기억", "2026-09-30 14:03:22", "tester", "PC-TEST", "DrawBOM", "1.1.0", "보던 탭: 도면 검색", "줄1\n줄2"] {
        assert!(t.contains(s), "{s}");
    }
    assert!(!F::render(&req_with("t", "b", "", "u")).contains("보던 탭"));
}

#[test]
fn sent_and_numbering_without_leftovers() {
    let d = dirs();
    let r1 = F::save(&req(), d.share.to_str().unwrap(), Some(&d.outbox), T5);
    let r2 = F::save(&req(), d.share.to_str().unwrap(), Some(&d.outbox), T5);
    assert_eq!((r1.status, r2.status), ("sent", "sent"));
    assert_eq!(names(&d.share), vec!["20260930-140322_tester_표 열 너비 기억.md", "20260930-140322_tester_표 열 너비 기억_2.md"]);
    assert!(fs::read_to_string(&r1.path).unwrap().contains("줄1"));
    assert!(!d.outbox.exists());
}

#[test]
fn concurrent_writes_do_not_overwrite() {
    let d = dirs();
    let share = d.share.to_str().unwrap().to_string();
    let hs: Vec<_> = (0..8)
        .map(|_| {
            let (s, o) = (share.clone(), d.outbox.clone());
            std::thread::spawn(move || F::save(&req(), &s, Some(&o), T5))
        })
        .collect();
    let out: Vec<_> = hs.into_iter().map(|h| h.join().unwrap()).collect();
    assert!(out.iter().all(|r| r.status == "sent"), "{out:?}");
    let files = names(&d.share);
    assert_eq!(files.len(), 8);
    assert!(!files.iter().any(|n| n.ends_with(".tmp")));
}

#[test]
fn missing_folder_is_kept_then_resent() {
    let d = dirs();
    let gone = d.root.join("offline");
    let r = F::save(&req(), gone.to_str().unwrap(), Some(&d.outbox), T5);
    assert_eq!(r.status, "kept");
    assert_eq!(r.message, F::KEPT_TEXT);
    assert!(!gone.exists(), "공유 폴더는 만들지 않는다");
    assert_eq!(F::pending(Some(&d.outbox)).len(), 1);
    // 폴더가 여전히 없으면 남는다
    assert_eq!(F::resend_outbox(gone.to_str().unwrap(), Some(&d.outbox), T5).sent, 0);
    assert_eq!(F::pending(Some(&d.outbox)).len(), 1);
    // 폴더가 생기면 옮긴다(같은 이름이 이미 있으면 번호)
    fs::create_dir(&gone).unwrap();
    fs::write(gone.join(Path::new(&r.path).file_name().unwrap()), "다른 사람").unwrap();
    let res = F::resend_outbox(gone.to_str().unwrap(), Some(&d.outbox), T5);
    assert_eq!((res.sent, res.left), (1, 0));
    assert!(F::pending(Some(&d.outbox)).is_empty());
    assert_eq!(names(&gone).len(), 2);
}

#[test]
fn timeout_goes_to_outbox_and_late_writer_writes_nothing() {
    let d = dirs();
    // 느린 공유 폴더 — 0.6 초 뒤에야 쓰려 한다. 시간 초과(0.2 초)로 보관함에 가고, 늦게 깬 쪽은 abort 를 보고 아무것도 쓰지 않는다
    let slow: F::Writer = Arc::new(|dir, name, data, make, abort| {
        if !make {
            std::thread::sleep(Duration::from_millis(600));
        }
        F::write_file(dir, name, data, make, abort)
    });
    let r = F::save_with(&req(), d.share.to_str().unwrap(), Some(&d.outbox), Duration::from_millis(200), slow);
    assert_eq!(r.status, "kept");
    assert!(r.error.contains("TimedOut"), "{}", r.error);
    std::thread::sleep(Duration::from_millis(900));
    assert!(names(&d.share).is_empty(), "늦게 끝난 쪽은 쓰지 않는다: {:?}", names(&d.share));
}

#[test]
fn nofolder_and_error_statuses() {
    let d = dirs();
    assert_eq!(F::save(&req(), "", Some(&d.outbox), T5).status, "nofolder");
    // 보관함도 못 만드는 곳(파일이 폴더 자리에 있음) → error
    let blocker = d.root.join("blocker");
    fs::write(&blocker, "x").unwrap();
    let r = F::save(&req(), d.root.join("none").to_str().unwrap(), Some(&blocker.join("sub")), T5);
    assert_eq!(r.status, "error");
    assert!(r.message.starts_with("개선 요청을 저장하지 못했습니다"));
}

#[test]
fn write_file_abort_removes_temp_and_numbers_up() {
    let d = dirs();
    let stop = AtomicBool::new(true);
    let e = F::write_file(&d.share, "a.md", b"x", false, &stop).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::TimedOut);
    assert!(names(&d.share).is_empty(), "임시 파일이 남지 않는다");
    let go = AtomicBool::new(false);
    for _ in 0..3 {
        F::write_file(&d.share, "a.md", b"x", false, &go).unwrap();
    }
    assert_eq!(names(&d.share), vec!["a.md", "a_2.md", "a_3.md"]);
    assert!(!go.load(Ordering::SeqCst));
}

#[test]
fn site_folder_order() {
    let d = dirs();
    let (site, cfg) = (d.root.join("site.json"), d.root.join("config.local.json"));
    fs::write(&cfg, json!({"feedback_dir": "C:/cfg"}).to_string()).unwrap();
    // site.json 없음: 개발 실행이면 config, 배포판이면 빈 값
    assert_eq!(F::feedback_dir(Some(&site), Some(&cfg), false), "C:/cfg");
    assert_eq!(F::feedback_dir(Some(&site), Some(&cfg), true), "");
    // site.json 값이 우선
    fs::write(&site, json!({"feedback_dir": "C:/site"}).to_string()).unwrap();
    assert_eq!(F::feedback_dir(Some(&site), Some(&cfg), true), "C:/site");
    assert_eq!(F::feedback_dir(Some(&site), Some(&cfg), false), "C:/site");
    // 둘 다 없음 · 깨진 파일 · BOM
    assert_eq!(F::feedback_dir(Some(&d.root.join("x.json")), Some(&d.root.join("y.json")), false), "");
    fs::write(&site, "{깨짐").unwrap();
    assert_eq!(F::feedback_dir(Some(&site), Some(&d.root.join("y.json")), true), "");
    fs::write(&site, "\u{feff}{\"feedback_dir\": \"  C:/bom  \"}").unwrap();
    assert_eq!(F::feedback_dir(Some(&site), None, true), "C:/bom");
}

#[test]
fn site_payload_keeps_only_the_folder_key() {
    let d = dirs();
    let cfg = d.root.join("config.local.json");
    fs::write(&cfg, json!({"feedback_dir": "C:/fb", "work_root": "C:/w"}).to_string()).unwrap();
    assert_eq!(F::site_payload(&cfg), json!({"feedback_dir": "C:/fb"}));
    assert_eq!(F::site_payload(&d.root.join("none.json")), json!({"feedback_dir": ""}));
}

#[test]
fn hint_shows_once() {
    let mut sec = json!({});
    assert!(F::should_show_hint(&sec, false, false));
    sec[F::HINT_KEY] = json!(true); // 한 번 보이면 설정에 적는다
    assert!(!F::should_show_hint(&sec, false, false));
    assert!(!F::should_show_hint(&json!({}), true, false));
    assert!(!F::should_show_hint(&json!({}), false, true));
    assert!(F::should_show_hint(&json!(null), false, false));
}

#[test]
fn outbox_follows_user_dir_env() {
    // 환경변수를 바꾸므로 이 파일의 다른 시험과 섞이지 않게 한 시험에서만 만진다(다른 시험은 outbox 를 직접 넘긴다)
    let d = dirs();
    std::env::set_var("ERGOHUB_USER_DIR", d.root.join("u"));
    assert_eq!(F::outbox_dir(), d.root.join("u").join(F::OUTBOX_NAME));
    std::env::remove_var("ERGOHUB_USER_DIR");
}
