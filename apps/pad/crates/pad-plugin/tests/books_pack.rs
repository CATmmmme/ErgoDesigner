//! 교재 판 S2 통합 시험(창 없음): 진짜 시험 키 팩 BOOKT(지어낸 쪽 둘, `scripts/make_test_packs.py book`)를 `PackStore` 로 설치하고
//! `Books`(색인·응답·진도)가 그 폴더에서 읽는 길을 끝까지 본다 — 서명된 색인 → 응답 → sha256 대조 → 변조 거절 → 팩 지우면 사라짐.
use ergo_pad_plugin::book_serve::{MAX_BOOK_BYTES, THEME_NAMES};
use ergo_pad_plugin::books::Books;
use pad_sel::Manifest;
use pad_sel::pack::{Consent, PackStore};
use std::fs;
use std::path::{Path, PathBuf};

fn packs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs")
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-plugin-books").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("작업 폴더");
    dir
}

/// 시험 키를 믿는 저장소에 BOOKT 를 설치한 `Books`
fn installed(name: &str) -> (Books, PathBuf) {
    let w = work(name);
    let line = fs::read_to_string(packs_dir().join("test.pub")).unwrap_or_default().lines().nth(1).unwrap_or_default().to_string();
    let store = PackStore::with_keys(&w.join("packs"), &[&line]);
    match store.install(&packs_dir().join("BOOKT-s1.odpack"), &Manifest::wasm_host(), Consent::default()) {
        Ok(Ok(_)) => {}
        other => panic!("BOOKT 설치 실패: {other:?}"),
    }
    (Books::new(store, w.join("state")), w)
}

fn text(r: &ergo_pad_plugin::book_serve::Reply) -> String {
    String::from_utf8_lossy(&r.body).into_owned()
}

#[test]
fn installed_pack_gives_the_index_and_serves_both_chapters_with_the_theme_block() {
    let (books, _w) = installed("serve");
    let j = books.index(true).to_json();
    let chapters = j["packs"][0]["books"][0]["chapters"].as_array().expect("장 목록");
    assert_eq!((j["packs"][0]["pack"].as_str(), j["packs"][0]["books"][0]["id"].as_str(), chapters.len()), (Some("BOOKT"), Some("physbook"), 2));
    assert!(j["problems"].as_array().is_some_and(Vec::is_empty), "{j}");
    for ch in ["hertz", "beam"] {
        for (theme, bg) in [("dark", "--background:#0c0d11;"), ("light", "--background:#f6f7f9;")] {
            let r = books.respond(&format!("/BOOKT/physbook/{ch}.html"), &format!("d=1&s=1&t={theme}"), "ergobook:");
            let body = text(&r);
            assert_eq!(r.status, 200, "{ch} {theme}: {}", &body[..body.len().min(200)]);
            assert!(!body.contains("<!--ergo-theme-->") && body.contains(bg) && body.contains(&format!("content=\"{theme}\"")), "{ch} {theme}");
            assert!(THEME_NAMES.iter().all(|n| body.contains(&format!("{n}:"))), "{ch} {theme}: 변수 열둘");
            let csp = r.headers.iter().find(|(k, _)| *k == "Content-Security-Policy").map(|(_, v)| v.as_str()).expect("CSP");
            assert!(csp.ends_with("sandbox allow-scripts") && !csp.contains("connect-src"), "{csp}");
        }
    }
    const { assert!(MAX_BOOK_BYTES > 1_000_000) };
    // 목록에 없는 파일·팩은 안 준다
    assert_ne!(books.respond("/BOOKT/physbook/books.html", "d=1", "ergobook:").status, 200);
    assert_ne!(books.respond("/WASMA/physbook/hertz.html", "d=1", "ergobook:").status, 200);
    // 판정(인용용): 같은 판·바뀐 판·없는 장
    let sha = chapters[0]["sha256"].as_str().expect("sha").to_string();
    assert_eq!(books.status("BOOKT", "physbook", "hertz", Some(&sha), &[], false)["state"], "same");
    assert_eq!(books.status("BOOKT", "physbook", "hertz", Some(&"0".repeat(64)), &[], false)["state"], "changed");
    assert_eq!(books.status("BOOKT", "physbook", "none", None, &[], false)["state"], "missing");
    assert_eq!(books.status("NOPE", "physbook", "hertz", None, &[], false)["state"], "missing");
}

#[test]
fn a_tampered_file_on_disk_is_never_served_and_a_removed_pack_leaves_no_books() {
    let (books, w) = installed("tamper");
    let page = w.join("packs/BOOKT/app/books/physbook/hertz.html");
    let mut bytes = fs::read(&page).expect("교재 파일");
    let n = bytes.len();
    bytes[n / 2] ^= 0x01; // 크기는 그대로, 내용만 한 비트
    fs::write(&page, &bytes).expect("변조");
    // 캐시된 색인이 있어도(응답마다 다시 대조) 변조된 바이트는 안 나간다. 팩이 깨졌으니 색인을 다시 만들면 그 팩 교재가 빠진다.
    let r = books.respond("/BOOKT/physbook/hertz.html", "d=1", "ergobook:");
    assert_ne!(r.status, 200);
    assert!(!text(&r).contains("<!doctype") || text(&r).contains("팩"), "교재 본문이 아니라 안내여야 한다");
    assert!(books.index(true).packs.is_empty(), "깨진 팩의 교재는 색인에서 빠진다");
    assert_eq!(books.status("BOOKT", "physbook", "beam", None, &[], false)["state"], "missing");
}

#[test]
fn progress_file_is_shared_by_path_and_survives_a_new_books_instance() {
    let (books, w) = installed("state");
    assert_eq!(books.state_get()["items"].as_object().map(|o| o.len()), Some(0));
    books.state_set("BOOKT/physbook/hertz", Some(1234), Some("step4"), Some(true), Some(true)).expect("쓰기");
    let again = Books::new(PackStore::new(&w.join("packs")), w.join("state"));
    let s = again.state_get();
    assert_eq!(s["last"], "BOOKT/physbook/hertz");
    assert_eq!(s["items"]["BOOKT/physbook/hertz"]["step"], "step4");
    assert_eq!(s["items"]["BOOKT/physbook/hertz"]["opening"], true);
    assert!(again.state_set("../x", Some(1), None, None, None).is_err());
    // 단계 지우기는 빈 글(JSON null 은 '생략'과 같다)
    assert_eq!(again.state_set("BOOKT/physbook/hertz", None, Some(""), None, None).expect("지움")["items"]["BOOKT/physbook/hertz"]["step"], serde_json::Value::Null);
}

#[test]
fn only_404_and_409_may_rebuild_the_index_and_not_more_often_than_the_gap() {
    use std::time::Duration;
    let (books, _w) = installed("rebuild");
    books.set_refresh_gap(Duration::ZERO);
    assert_eq!(books.respond("/BOOKT/physbook/hertz.html", "d=1", "ergobook:").status, 200);
    let base = books.builds();
    assert_eq!(base, 1);
    // 400(잘못된 주소)·403(d=1 없음)은 색인과 상관없으니 다시 만들지 않는다
    for _ in 0..5 {
        assert_eq!(books.respond("/BOOKT/physbook/hertz.html", "", "ergobook:").status, 403);
        assert_eq!(books.respond("/x", "d=1", "ergobook:").status, 400);
    }
    assert_eq!(books.builds(), base, "400·403 은 모든 팩을 다시 훑지 않는다");
    // 404 는 팩을 막 바꾼 경우라 한 번 다시 만들어 보되(간격 0 이면 요청마다 허용)…
    assert_eq!(books.respond("/BOOKT/physbook/nope.html", "d=1", "ergobook:").status, 404);
    assert_eq!(books.builds(), base + 1);
    // …간격 안에서는 몇 번을 두드려도 다시 만들지 않는다
    books.set_refresh_gap(Duration::from_secs(3600));
    for _ in 0..10 {
        assert_eq!(books.respond("/BOOKT/physbook/nope.html", "d=1", "ergobook:").status, 404);
    }
    assert_eq!(books.builds(), base + 1, "간격 안의 404 는 다시 만들지 않는다");
}

/// 단독판과 ErgoDesigner 패드 탭은 서로 다른 프로세스(= 서로 다른 `Books`)가 같은 진도 파일을 쓴다 — 파일 잠금이 없으면 나중 쓰기가 앞 쓰기를 덮는다.
#[test]
fn two_books_instances_on_one_folder_lose_no_progress() {
    let (a, w) = installed("two-writers");
    let b = Books::new(PackStore::new(&w.join("packs")), w.join("state"));
    let (a, b) = (std::sync::Arc::new(a), std::sync::Arc::new(b));
    let hs: Vec<_> = (0..2)
        .map(|t| {
            let books = if t == 0 { a.clone() } else { b.clone() };
            std::thread::spawn(move || {
                for i in 0..20 {
                    books.state_set(&format!("BOOKT/book{t}/c{i}"), Some(1), Some("s1"), Some(true), None).expect("쓰기");
                }
            })
        })
        .collect();
    for h in hs {
        h.join().unwrap();
    }
    assert_eq!(a.state_get()["items"].as_object().map(|o| o.len()), Some(40), "두 쪽이 동시에 써도 40 개 모두 남는다");
}

/// 보안1·F9: `book_status` 가 부를 때마다 팩 전체(서명·files)를 다시 대조하면 인용 영역 N 개를 연 문서가 N 번 훑는다 — 같은 팩 폴더면 색인을 다시 만들지 않는다.
#[test]
fn status_calls_reuse_the_index_while_the_pack_folder_is_unchanged() {
    use std::time::Instant;
    let (books, w) = installed("status-cache");
    let anchors = vec!["step1".to_string()];
    let n = 50;
    let t = Instant::now();
    for _ in 0..n {
        assert_eq!(books.status("BOOKT", "physbook", "hertz", None, &anchors, false)["state"], "same");
    }
    let took = t.elapsed();
    eprintln!("book_status x{n}: 색인 만든 횟수 {} · {} ms", books.builds(), took.as_millis());
    assert_eq!(books.builds(), 1, "{n}번 불러도 색인은 한 번");
    // 팩 폴더가 바뀌면(다른 프로세스가 지웠다 가정) 다음 판정이 알아챈다
    fs::remove_dir_all(w.join("packs").join("BOOKT")).expect("팩 폴더 지우기");
    assert_eq!(books.status("BOOKT", "physbook", "hertz", None, &anchors, false)["state"], "missing", "지운 팩은 바로 없다고 답한다");
    assert_eq!(books.builds(), 2, "바뀐 것을 알아채 한 번 다시 만든다");
    // 없는 장·없는 팩을 두드려도 간격(2초) 안에서는 다시 만들지 않는다(틀 안 스크립트가 아니라 문서의 인용 영역이지만 같은 보호)
    for _ in 0..20 {
        assert_eq!(books.status("NOPE", "physbook", "hertz", None, &anchors, false)["state"], "missing");
    }
    assert_eq!(books.builds(), 2);
}

/// 2회차 4번: 팩 폴더 안 장 파일만 바뀌어도(`pack.json`·서명은 그대로) 캐시를 믿지 않고 다시 대조한다 — 바뀐 장을 '같음'이라 답하지 않는다.
#[test]
fn status_notices_a_chapter_file_changed_inside_the_pack_folder() {
    fn first_html(dir: &Path) -> Option<PathBuf> {
        for e in fs::read_dir(dir).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(f) = first_html(&p) {
                    return Some(f);
                }
            } else if p.extension().is_some_and(|x| x == "html") {
                return Some(p);
            }
        }
        None
    }
    let (books, w) = installed("status-chapter-file");
    let anchors = vec!["step1".to_string()];
    assert_eq!(books.status("BOOKT", "physbook", "hertz", None, &anchors, false)["state"], "same");
    let base = books.builds();
    let file = first_html(&w.join("packs").join("BOOKT")).expect("장 파일");
    let mut body = fs::read(&file).expect("읽기");
    body.extend_from_slice(b"\n<!-- changed -->");
    fs::write(&file, body).expect("바꾸기");
    let after = books.status("BOOKT", "physbook", "hertz", None, &anchors, false);
    assert_eq!(books.builds(), base + 1, "장 파일이 바뀐 것을 알아채 다시 대조");
    assert_ne!(after["state"], "same", "바뀐 장을 같음이라 답하지 않는다: {after}");
}
