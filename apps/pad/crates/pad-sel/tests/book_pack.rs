//! 교재가 든 팩(교재 팩 설계서 S0, docs/교재-팩.md 1절): 교재 html 은 팩 안 `app/books/…` 파일이라 **`pack_api` 4·ABI 지문을 건드리지 않고** 지금 호스트가 그대로 받는다.
//! 시험 팩은 scripts/make_test_packs.py `book` 이 pad-app tests/fixtures/books/ 의 지어낸 쪽 둘로 만든다 — BOOKT(정상), BOOKX(규칙 밖 경로 `data/book/…`).
//! 이 크레이트는 교재를 읽는 코드가 없다(읽는 곳은 pad-plugin `book_serve`) — 그래서 이 시험은 '교재를 모르는 옛 패드도 받아 두기만 한다'는 판정도 겸한다.
mod common;
use common::{TestResult, sha256_hex};
use pad_sel::Manifest;
use pad_sel::pack::{Consent, PackError, PackState, PackStore};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs").join(name)
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-sel-book-pack").join(name);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn store(root: &Path) -> PackStore {
    let line = fs::read_to_string(fixture("test.pub")).unwrap_or_default().lines().nth(1).unwrap_or_default().to_string();
    PackStore::with_keys(root, &[&line])
}

const HERTZ: &str = "app/books/physbook/hertz.html";

#[test]
fn a_pack_with_book_files_installs_under_pack_api_4_and_keeps_them_verbatim() -> TestResult {
    assert_eq!(Manifest::wasm_host().pack_api, Some(4), "호스트의 pack_api 는 4 그대로");
    let api: Value = serde_json::from_str(&fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/pack_api.json"))?)?;
    assert_eq!(api["pack_api"], 4);
    assert_eq!(api["abi_api_sha256"], "766be144b67f0d42ff72131e9690515091c7f727e86ed49a919ddeedc188524d", "ABI 지문이 바뀌면 안 된다");
    let w = work("install");
    let s = store(&w.join("packs"));
    let done = match s.install(&fixture("BOOKT-s1.odpack"), &Manifest::wasm_host(), Consent::default())? {
        Ok(done) => done,
        Err(hold) => panic!("확인 요청 없이 설치돼야 함: {hold:?}"),
    };
    assert_eq!(done.tools, ["echo"]);
    let scanned = s.scan(&Manifest::wasm_host());
    assert!(scanned.len() == 1 && scanned[0].is_ok(), "{scanned:?}");
    let meta = scanned[0].meta.as_ref().ok_or("meta 없음")?;
    assert_eq!(meta.pack_api, 4);
    // 교재 파일이 서명된 files 행에 있고(= pack.json 한 장이 덮는다), 풀린 바이트가 그 지문과 같다.
    let rows: Vec<&str> = meta.files.iter().map(|r| r.path.as_str()).filter(|p| p.starts_with("app/books/")).collect();
    assert_eq!(rows, ["app/books/books.json", "app/books/physbook/beam.html", HERTZ]);
    let index: Value = serde_json::from_slice(&fs::read(w.join("packs/BOOKT").join("app/books/books.json"))?)?;
    for ch in index["books"][0]["chapters"].as_array().ok_or("장 목록 없음")? {
        let path = format!("app/books/{}", ch["file"].as_str().ok_or("file 없음")?);
        let row = meta.files.iter().find(|r| r.path == path).ok_or("files 행 없음")?;
        let disk = fs::read(w.join("packs/BOOKT").join(&path))?;
        assert_eq!(row.sha256, sha256_hex(&disk), "{path}");
        assert_eq!(ch["sha256"], row.sha256.as_str(), "books.json 의 장 지문이 files 행과 같아야 한다: {path}");
        assert_eq!(row.bytes as usize, disk.len());
    }
    Ok(())
}

#[test]
fn a_tampered_book_file_makes_the_pack_broken() -> TestResult {
    let w = work("tamper");
    let s = store(&w.join("packs"));
    let _ = s.install(&fixture("BOOKT-s1.odpack"), &Manifest::wasm_host(), Consent::default())?;
    let page = w.join("packs/BOOKT").join(HERTZ);
    let original = fs::read(&page)?;
    // 크기가 같은 한 글자 바꿈 → sha256 이 잡고, 크기가 다른 덧붙임 → 크기가 먼저 잡는다.
    let mut same_size = original.clone();
    same_size[200] ^= 1;
    fs::write(&page, &same_size)?;
    let scanned = s.scan(&Manifest::wasm_host());
    assert!(matches!(&scanned[0].state, PackState::Broken(m) if m.contains("내용 다름") && m.contains(HERTZ)), "{:?}", scanned[0].state);
    let mut longer = original;
    longer.extend_from_slice(b"<script>alert(1)</script>");
    fs::write(&page, longer)?;
    let scanned = s.scan(&Manifest::wasm_host());
    assert!(matches!(&scanned[0].state, PackState::Broken(m) if m.contains("크기 다름") && m.contains(HERTZ)), "{:?}", scanned[0].state);
    Ok(())
}

#[test]
fn books_outside_app_books_are_refused_by_the_path_rules() -> TestResult {
    let w = work("path");
    let s = store(&w.join("packs"));
    match s.install(&fixture("BOOKX-s1.odpack"), &Manifest::wasm_host(), Consent::default()) {
        Err(PackError::Path(m)) => assert!(m.contains("data/book/"), "{m}"),
        other => panic!("규칙 밖 경로는 거절돼야 함: {other:?}"),
    }
    assert!(!w.join("packs/BOOKX").exists(), "거절된 팩이 폴더를 남기면 안 된다");
    Ok(())
}
