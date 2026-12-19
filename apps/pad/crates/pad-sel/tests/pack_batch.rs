//! 팩 여러 개를 한 번에 넣고 빼기(`PackStore::batch_stage`·`BatchReady::commit`·`remove_many`). 작은 가짜 팩은 scripts/make_test_packs.py(`TEST*`·`WASM*`·`R*`, 키 `test`·`other`)와
//! scripts/make_batch_fixtures.py(tests/fixtures/packs-batch/, 키 `batch`·`batchother`)가 만든다. `TEST*` 는 옛 파이썬 모양이라 `pack_api` 1 엔진으로, 나머지는 wasm 호스트 엔진으로 넣는다.
//! 옛 PARTS 를 새 팩들이 나눠 가진 경우의 대역: `OLDALL`(echo·cats·trap) 이 옛 팩, `NEWA`(echo·cats) + `NEWB`(trap) 이 새 팩들.
mod common;
use common::TestResult;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use pad_sel::Manifest;
use pad_sel::pack::{BatchAsks, BatchConsent, BatchDone, BatchLine, BatchPrep, BatchRun, Outcome, PackError, PackStore};
use serde_json::{Value, json};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs").join(name)
}

fn bfix(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/packs-batch").join(name)
}

fn key_line(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default().lines().nth(1).unwrap_or_default().to_string()
}

fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-sel-batch").join(name);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 기존 시험 팩(`TEST*`·`WASM*`·`R*`)을 믿는 폴더.
fn store(root: &Path) -> PackStore {
    PackStore::with_keys(root, &[&key_line(&fixture("test.pub"))])
}

/// 한꺼번에 넣기 시험 팩(packs-batch)을 믿는 폴더 — `batchother` 가 서명한 팩은 '처음 보는 개인 키' 다.
fn bstore(root: &Path) -> PackStore {
    PackStore::with_keys(root, &[&key_line(&bfix("batch.pub"))])
}

fn host() -> Manifest {
    Manifest::wasm_host()
}

/// 옛 파이썬 모양 팩용 엔진(`pack_api` 1).
fn py_engine() -> Manifest {
    let text = json!({"selector": {"commit": "c"}, "tools": ["test"], "catalogs": {}, "files": [], "pack_api": 1, "pdf_manifest": {"path": "p", "sha256": "0"}});
    Manifest::parse(&text.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|n| fixture(n)).collect()
}

fn bpaths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(|n| bfix(n)).collect()
}

/// 확인 없이 끝까지 간다(확인이 나오면 실패).
fn run_done(s: &PackStore, engine: &Manifest, files: &[PathBuf], consent: &BatchConsent) -> BatchDone {
    match run(s, engine, files, consent) {
        BatchRun::Done(d) => d,
        BatchRun::Ask(a) => panic!("확인 없이 끝나야 함: {a:?}"),
    }
}

fn run(s: &PackStore, engine: &Manifest, files: &[PathBuf], consent: &BatchConsent) -> BatchRun {
    match s.batch_stage(files, engine, consent).unwrap_or_else(|e| panic!("{e}")) {
        BatchPrep::Ask(a) => BatchRun::Ask(a),
        BatchPrep::Ready(r) => r.commit().unwrap_or_else(|e| panic!("{e}")),
    }
}

fn asked(s: &PackStore, engine: &Manifest, files: &[PathBuf]) -> BatchAsks {
    match run(s, engine, files, &BatchConsent::default()) {
        BatchRun::Ask(a) => a,
        BatchRun::Done(d) => panic!("확인이 나와야 함: {d:?}"),
    }
}

fn dir_names(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect();
    v.sort();
    v
}

fn no_leftovers(root: &Path) {
    let left: Vec<String> = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with('.')).collect();
    assert!(left.is_empty(), "임시·.old·.del·기록이 남음: {left:?}");
}

fn line<'a>(d: &'a BatchDone, file: &str) -> &'a BatchLine {
    d.lines.iter().find(|l| l.file == file).unwrap_or_else(|| panic!("{file} 줄이 없음: {:?}", d.lines))
}

fn installed_lines(d: &BatchDone) -> Vec<&str> {
    d.lines.iter().filter(|l| matches!(l.outcome, Outcome::Installed { .. })).map(|l| l.file.as_str()).collect()
}

fn failed_reason<'a>(d: &'a BatchDone, file: &str) -> &'a str {
    match &line(d, file).outcome {
        Outcome::Failed(why) => why,
        other => panic!("{file} 은 실패여야 함: {other:?}"),
    }
}

/// 옛 팩 하나만 깔린 팩 폴더.
fn with_old(name: &str, old: &str) -> (PathBuf, PackStore) {
    let w = work(name);
    let s = bstore(&w.join("packs"));
    let done = run_done(&s, &host(), &bpaths(&[old]), &BatchConsent::default());
    assert_eq!(installed_lines(&done), [old], "{:?}", done.lines);
    (w.join("packs"), s)
}

// ---- tar 고쳐 묶기(깨진 팩 만들기) ----

type Items = Vec<(String, Vec<u8>)>;

fn read_items(src: &Path) -> Result<Items, Box<dyn std::error::Error>> {
    let mut archive = tar::Archive::new(GzDecoder::new(fs::File::open(src)?));
    let mut items = Vec::new();
    for entry in archive.entries()? {
        let mut entry = entry?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        items.push((String::from_utf8(entry.path_bytes().into_owned())?, data));
    }
    Ok(items)
}

fn write_items(items: &[(String, Vec<u8>)], dest: &Path) -> TestResult {
    let mut builder = tar::Builder::new(GzEncoder::new(fs::File::create(dest)?, Compression::fast()));
    for (name, data) in items {
        let mut header = tar::Header::new_gnu();
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_size(data.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder.append(&header, &data[..])?;
    }
    builder.into_inner()?.finish()?;
    Ok(())
}

/// 시험 팩 하나를 서명 없는 다른 이름·판의 팩으로 고쳐 묶는다(`replaces` 도 정한다).
fn remake(src: &Path, dest: &Path, name: &str, serial: u64, tools: &[&str], replaces: &[&str]) -> TestResult {
    let mut items: Items = read_items(src)?.into_iter().filter(|(n, _)| n != "pack.json.minisig").collect();
    for (n, data) in items.iter_mut() {
        if n == "pack.json" {
            let mut meta: Value = serde_json::from_slice(data)?;
            meta["name"] = json!(name);
            meta["serial"] = json!(serial);
            meta["tools"] = json!(tools);
            meta["replaces"] = json!(replaces);
            *data = serde_json::to_vec(&meta)?;
        }
    }
    write_items(&items, dest)
}

// ---- 여러 개 한 번에 넣고 빼기 ----

#[test]
fn golden_four_packs_install_in_one_go_and_two_come_out_in_one_go() -> TestResult {
    let w = work("four");
    let root = w.join("packs");
    let s = store(&root);
    let files = paths(&["TESTA-s100.odpack", "TESTB-s1.odpack", "TESTK-s1.odpack", "TESTS-s1.odpack"]);
    let done = run_done(&s, &py_engine(), &files, &BatchConsent::default());
    assert_eq!(installed_lines(&done), ["TESTA-s100.odpack", "TESTB-s1.odpack", "TESTK-s1.odpack", "TESTS-s1.odpack"]);
    assert!(done.removed.is_empty());
    assert_eq!(dir_names(&root), ["TESTA", "TESTB", "TESTK", "TESTS"]);
    no_leftovers(&root);
    let scanned = s.scan(&py_engine());
    assert!(scanned.len() == 4 && scanned.iter().all(|p| p.is_ok()), "{scanned:?}");
    // 빼기도 한 번에: 둘을 지우면 나머지 둘만 남고 임시 흔적이 없다.
    s.remove_many(&["TESTK".into(), "TESTS".into()])?;
    assert_eq!(dir_names(&root), ["TESTA", "TESTB"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn golden_old_pack_whose_tools_the_new_packs_split_between_them_leaves_with_one_question() -> TestResult {
    // 옛 PARTS 가 THK·NSK·IKO·선정기로 갈라진 꼴의 대역: 옛 OLDALL(echo·cats·trap) → 새 NEWA(echo·cats) + NEWB(trap)
    let (root, s) = with_old("split", "OLDALL-s1.odpack");
    let files = bpaths(&["NEWA-s1.odpack", "NEWB-s1.odpack"]);
    let asks = asked(&s, &host(), &files);
    assert!(asks.trust.is_empty() && asks.older.is_empty());
    assert_eq!(asks.remove.len(), 1, "{asks:?}");
    let r = &asks.remove[0];
    assert_eq!((r.name.as_str(), r.tools, r.by.as_slice()), ("OLDALL", 3, ["NEWA".to_string(), "NEWB".to_string()].as_slice()));
    // 묻는 동안은 아무것도 바뀌지 않는다.
    assert_eq!(dir_names(&root), ["OLDALL"]);
    no_leftovers(&root);
    let done = run_done(&s, &host(), &files, &asks.consent());
    assert_eq!(installed_lines(&done), ["NEWA-s1.odpack", "NEWB-s1.odpack"]);
    assert_eq!(done.removed.iter().map(|r| (r.name.as_str(), r.tools)).collect::<Vec<_>>(), [("OLDALL", 3)]);
    let Outcome::Installed { superseded, .. } = &line(&done, "NEWA-s1.odpack").outcome else { panic!() };
    assert_eq!(superseded, &["OLDALL".to_string()]);
    assert_eq!(dir_names(&root), ["NEWA", "NEWB"]);
    no_leftovers(&root);
    let scanned = s.scan(&host());
    assert!(scanned.len() == 2 && scanned.iter().all(|p| p.is_ok()), "{scanned:?}");
    Ok(())
}

#[test]
fn regression_old_pack_stays_when_the_new_packs_leave_some_of_its_tools_uncovered() -> TestResult {
    // 옛 OLDALL(echo·cats·trap) 에 새 NEWA(echo·cats) 만 — trap 이 남으므로 옛 팩을 빼지 않고 NEWA 는 남는 도구 이름과 함께 실패한다.
    let (root, s) = with_old("uncovered", "OLDALL-s1.odpack");
    let done = run_done(&s, &host(), &bpaths(&["NEWA-s1.odpack"]), &BatchConsent::default());
    let why = failed_reason(&done, "NEWA-s1.odpack");
    assert!(why.contains("OLDALL") && why.contains("trap") && !why.contains("cats"), "{why}");
    assert!(done.removed.is_empty());
    assert_eq!(dir_names(&root), ["OLDALL"]);
    no_leftovers(&root);
    // 같은 묶음에 trap 을 가진 NEWB 도 함께 오면 도구를 다 갖춘 것이라 OLDALL 을 같이 뺀다(허락을 받은 뒤).
    let both = run_done(&s, &host(), &bpaths(&["NEWA-s1.odpack", "NEWB-s1.odpack"]), &BatchConsent::default_remove(&["OLDALL"]));
    assert_eq!(installed_lines(&both), ["NEWA-s1.odpack", "NEWB-s1.odpack"]);
    assert_eq!(dir_names(&root), ["NEWA", "NEWB"]);
    Ok(())
}

#[test]
fn regression_one_failing_file_does_not_block_the_others_when_an_old_pack_is_only_partly_covered() -> TestResult {
    // 옛 OLDG(echo·cats·loop) 에 새 NEWA(echo·cats) 와 겹치지 않는 NEWB(trap) — NEWA 만 실패하고 NEWB 는 들어간다.
    let (root, s) = with_old("partly", "OLDG-s1.odpack");
    let done = run_done(&s, &host(), &bpaths(&["NEWA-s1.odpack", "NEWB-s1.odpack"]), &BatchConsent::default());
    let why = failed_reason(&done, "NEWA-s1.odpack");
    assert!(why.contains("OLDG") && why.contains("loop"), "{why}");
    assert_eq!(installed_lines(&done), ["NEWB-s1.odpack"]);
    assert_eq!(dir_names(&root), ["NEWB", "OLDG"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn regression_a_new_pack_signed_by_another_party_now_takes_over_an_old_pack_by_tools_alone() -> TestResult {
    // 서명은 필요 없다: 서명한 쪽이 다른 새 팩(OTHERALL: echo·cats·trap)도 옛 OLDALL 의 도구를 모두 덮으면 대신한다.
    // 서명이 있어 처음 보는 만든 이를 믿을지 묻는 것만 남는다(서명 없는 팩은 묻지 않는다).
    let (root, s) = with_old("other-signer", "OLDALL-s1.odpack");
    let asks = asked(&s, &host(), &bpaths(&["OTHERALL-s1.odpack"]));
    assert_eq!(asks.trust.len(), 1, "{asks:?}");
    assert_eq!(asks.remove.len(), 1, "{asks:?}");
    assert_eq!(dir_names(&root), ["OLDALL"]); // 묻는 동안은 그대로
    let done = run_done(&s, &host(), &bpaths(&["OTHERALL-s1.odpack"]), &asks.consent());
    assert_eq!(installed_lines(&done), ["OTHERALL-s1.odpack"]);
    assert_eq!(dir_names(&root), ["OTHERALL"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn regression_unsigned_packs_go_in_together_with_signed_ones_and_ask_nothing_about_trust() -> TestResult {
    let w = work("batch-unsigned");
    let root = w.join("packs");
    let s = PackStore::with_keys(&root, &[&key_line(&fixture("test.pub"))]);
    let files = paths(&["NOSIGA-s100.odpack", "TESTA-s100.odpack", "TESTB-s1.odpack"]); // 서명 없음 · 서명 있음(우리 키) 둘
    let done = run_done(&s, &py_engine(), &files, &BatchConsent::default()); // 확인이 나오면 여기서 실패한다
    assert_eq!(installed_lines(&done), ["NOSIGA-s100.odpack", "TESTA-s100.odpack", "TESTB-s1.odpack"]);
    assert_eq!(dir_names(&root), ["NOSIGA", "TESTA", "TESTB"]);
    // 서명 없는 팩이 서명 있는 팩을 같은 묶음에서 높은 판으로 덮는다(같은 이름이 두 번 오면 높은 판 하나).
    let again = run_done(&s, &py_engine(), &paths(&["TESTA-s100.odpack", "TESTA-s400.odpack"]), &BatchConsent::default());
    assert_eq!(installed_lines(&again), ["TESTA-s400.odpack"]);
    assert_eq!(s.list(&py_engine()).iter().find(|p| p.name == "TESTA").map(|p| p.signer.clone()), Some(String::new()));
    no_leftovers(&root);
    Ok(())
}

#[test]
fn edge_batch_reports_a_broken_signature_per_line_but_installs_unsigned_files() -> TestResult {
    let w = work("batch-broken-sig");
    let root = w.join("packs");
    let s = PackStore::with_keys(&root, &[&key_line(&fixture("test.pub"))]);
    let broken = {
        let mut items = read_items(&fixture("TESTA-s100.odpack"))?;
        items[0].1 = String::from_utf8_lossy(&items[0].1).replace("TESTA 시험 팩", "TESTA 바뀐 팩").into_bytes();
        let dest = w.join("TESTA-broken.odpack");
        write_items(&items, &dest)?;
        dest
    };
    let done = run_done(&s, &py_engine(), &[broken, fixture("NOSIGA-s100.odpack")], &BatchConsent::default());
    assert_eq!(installed_lines(&done), ["NOSIGA-s100.odpack"]);
    assert!(failed_reason(&done, "TESTA-broken.odpack").contains("서명"), "{:?}", done.lines);
    assert_eq!(dir_names(&root), ["NOSIGA"]);
    Ok(())
}

#[test]
fn regression_lower_serial_and_replaced_names_still_need_their_own_consent() -> TestResult {
    let w = work("anti-rollback");
    let root = w.join("packs");
    let s = store(&root);
    run_done(&s, &py_engine(), &paths(&["TESTA-s200.odpack"]), &BatchConsent::default());
    // 낮은 판은 허락 없이 들어가지 않고, 허락은 본 판에만 통한다.
    let asks = asked(&s, &py_engine(), &paths(&["TESTA-s100.odpack"]));
    assert_eq!(asks.older.len(), 1, "{asks:?}");
    assert_eq!((asks.older[0].installed_serial, asks.older[0].incoming_serial), (200, 100));
    let wrong = BatchConsent { older: vec![("TESTA".into(), 200, 50)], ..BatchConsent::default() };
    assert!(matches!(run(&s, &py_engine(), &paths(&["TESTA-s100.odpack"]), &wrong), BatchRun::Ask(_)));
    assert_eq!(fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?, "# TESTA 200\n");
    let done = run_done(&s, &py_engine(), &paths(&["TESTA-s100.odpack"]), &asks.consent());
    assert_eq!(installed_lines(&done), ["TESTA-s100.odpack"]);
    // 이미 새 팩이 이름을 대신한 옛 팩은 다시 들어가지 않는다(RNEW 가 WASMA·WASMB 를 대신).
    let w2 = work("anti-rollback-replaced");
    let s2 = store(&w2.join("packs"));
    run_done(&s2, &host(), &paths(&["RNEW-s1.odpack"]), &BatchConsent::default());
    let done = run_done(&s2, &host(), &paths(&["WASMA-s1.odpack", "WASMB-s1.odpack"]), &BatchConsent::default());
    for f in ["WASMA-s1.odpack", "WASMB-s1.odpack"] {
        assert!(failed_reason(&done, f).contains("RNEW"), "{f}: {:?}", done.lines);
    }
    assert_eq!(dir_names(&w2.join("packs")), ["RNEW"]);
    Ok(())
}

#[test]
fn golden_unknown_signer_is_asked_once_for_all_its_packs_and_remembered() -> TestResult {
    let w = work("trust");
    let root = w.join("packs");
    let s = bstore(&root);
    let files = bpaths(&["OTHERZ-s1.odpack", "OTHERY-s1.odpack", "KEEP-s1.odpack"]);
    let asks = asked(&s, &host(), &files);
    assert_eq!(asks.trust.len(), 1, "같은 키는 한 번만 묻는다: {asks:?}");
    assert_eq!(asks.trust[0].packs.len(), 2);
    assert!(dir_names(&root).is_empty(), "묻는 동안은 바뀌지 않는다");
    // 다른 지문에 대한 허락은 통하지 않는다.
    let wrong = BatchConsent { trust: vec!["0".repeat(16)], ..BatchConsent::default() };
    assert!(matches!(run(&s, &host(), &files, &wrong), BatchRun::Ask(_)));
    let done = run_done(&s, &host(), &files, &asks.consent());
    assert_eq!(installed_lines(&done).len(), 3);
    assert_eq!(s.trusted_keys().len(), 1);
    // 믿은 키는 다음 묶음에서 다시 묻지 않는다.
    let again = run_done(&s, &host(), &bpaths(&["OTHERZ-s1.odpack"]), &BatchConsent::default());
    assert!(matches!(line(&again, "OTHERZ-s1.odpack").outcome, Outcome::Unchanged(_)));
    Ok(())
}

#[test]
fn regression_new_packs_with_a_higher_serial_replace_an_old_pack_that_names_them_in_replaces() -> TestResult {
    // 실제 옛 PARTS 는 `replaces` 에 THK·NSK 를 적은 채 낮은 판으로 깔려 있다. 재편으로 같은 이름의 새 THK·NSK 가 나오면
    // 거꾸로 막는 규칙이 이 새 팩들을 "이미 대신함" 으로 돌려보내, 도구가 줄어든 옛 팩을 못 빼 나머지도 실패했다(0.1.7 VM 시험).
    let w = work("reorg-over-old-names");
    let root = w.join("packs");
    let s = bstore(&root);
    let (old_parts, old_cyl) = (w.join("OLDPARTS-s1.odpack"), w.join("OLDCYL-s1.odpack"));
    remake(&bfix("OLDALL-s1.odpack"), &old_parts, "OLDPARTS", 1, &["echo", "cats", "trap"], &["NEWA", "NEWB"])?;
    remake(&bfix("KEEP-s1.odpack"), &old_cyl, "OLDCYL", 1, &["keep"], &[])?;
    run_done(&s, &host(), &[old_parts, old_cyl], &BatchConsent::default());
    assert_eq!(dir_names(&root), ["OLDCYL", "OLDPARTS"]);
    let (a, b, c) = (w.join("NEWA-s2.odpack"), w.join("NEWB-s2.odpack"), w.join("NEWC-s2.odpack"));
    remake(&bfix("NEWA-s1.odpack"), &a, "NEWA", 2, &["echo", "cats"], &[])?;
    remake(&bfix("NEWB-s1.odpack"), &b, "NEWB", 2, &["trap"], &[])?;
    remake(&bfix("KEEP-s1.odpack"), &c, "NEWC", 2, &["keep"], &["OLDCYL"])?;
    let files = vec![a, b, c];
    // 갈아 끼우기 확인은 한 번에 둘(옛 PARTS 와 옛 CYL)을 묻고, 새 팩 셋이 모두 들어간다.
    let asks = asked(&s, &host(), &files);
    let mut gone: Vec<&str> = asks.remove.iter().map(|r| r.name.as_str()).collect();
    gone.sort();
    assert_eq!(gone, ["OLDCYL", "OLDPARTS"], "{asks:?}");
    assert_eq!(dir_names(&root), ["OLDCYL", "OLDPARTS"]);
    let done = run_done(&s, &host(), &files, &asks.consent());
    assert_eq!(installed_lines(&done), ["NEWA-s2.odpack", "NEWB-s2.odpack", "NEWC-s2.odpack"], "{:?}", done.lines);
    let mut removed: Vec<&str> = done.removed.iter().map(|r| r.name.as_str()).collect();
    removed.sort();
    assert_eq!(removed, ["OLDCYL", "OLDPARTS"]);
    assert_eq!(dir_names(&root), ["NEWA", "NEWB", "NEWC"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn regression_an_old_pack_with_a_lower_serial_than_its_replacer_is_still_refused() -> TestResult {
    // 대신한 새 팩(NEWC, 판 2)이 깔린 뒤에는 판이 같거나 낮은 옛 OLDCYL 을 다시 넣지 않는다 — 앞선 시험이 푼 규칙이 되돌림 방지까지 풀면 안 된다.
    let w = work("old-after-new");
    let root = w.join("packs");
    let s = bstore(&root);
    let (new_c, old_low, old_same) = (w.join("NEWC-s2.odpack"), w.join("OLDCYL-s1.odpack"), w.join("OLDCYL-s2.odpack"));
    remake(&bfix("KEEP-s1.odpack"), &new_c, "NEWC", 2, &["keep"], &["OLDCYL"])?;
    remake(&bfix("KEEP-s1.odpack"), &old_low, "OLDCYL", 1, &["keep"], &[])?;
    remake(&bfix("KEEP-s1.odpack"), &old_same, "OLDCYL", 2, &["keep"], &[])?;
    run_done(&s, &host(), &[new_c], &BatchConsent::default());
    for f in [old_low, old_same] {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        let done = run_done(&s, &host(), &[f], &BatchConsent::default());
        assert!(failed_reason(&done, &name).contains("NEWC"), "{name}: {:?}", done.lines);
    }
    assert_eq!(dir_names(&root), ["NEWC"]);
    Ok(())
}

// ---- 경계 ----

#[test]
fn edge_same_pack_twice_goes_in_once_and_the_higher_serial_wins() -> TestResult {
    let w = work("twice");
    let root = w.join("packs");
    let s = store(&root);
    // 같은 파일 두 번 → 한 번만 넣고 둘째 줄은 '바꿀 것 없음'
    let done = run_done(&s, &host(), &paths(&["WASMA-s1.odpack", "WASMA-s1.odpack"]), &BatchConsent::default());
    assert_eq!(done.lines.len(), 2);
    assert!(matches!(done.lines[0].outcome, Outcome::Installed { .. }), "{:?}", done.lines);
    assert!(matches!(&done.lines[1].outcome, Outcome::Unchanged(w) if w.contains("두 번")), "{:?}", done.lines);
    assert_eq!(dir_names(&root), ["WASMA"]);
    // 같은 팩의 다른 판 둘 → 높은 판이 들어가고 낮은 판은 실패
    let w2 = work("twice-serial");
    let s2 = store(&w2.join("packs"));
    let done = run_done(&s2, &py_engine(), &paths(&["TESTA-s100.odpack", "TESTA-s200.odpack"]), &BatchConsent::default());
    assert!(matches!(line(&done, "TESTA-s200.odpack").outcome, Outcome::Installed { .. }));
    assert!(failed_reason(&done, "TESTA-s100.odpack").contains("200"));
    assert_eq!(fs::read_to_string(w2.join("packs/TESTA/app/tools/alpha.py"))?, "# TESTA 200\n");
    // 이미 깔린 같은 판을 다시 넣으면 바꿀 것 없음
    let again = run_done(&s2, &py_engine(), &paths(&["TESTA-s200.odpack"]), &BatchConsent::default());
    assert!(matches!(line(&again, "TESTA-s200.odpack").outcome, Outcome::Unchanged(_)));
    Ok(())
}

#[test]
fn edge_broken_files_are_reported_per_line_and_the_good_ones_still_go_in() -> TestResult {
    let w = work("broken");
    let root = w.join("packs");
    let s = store(&root);
    let junk = w.join("junk.odpack");
    fs::write(&junk, b"this is not a pack at all")?;
    let cut = w.join("cut.odpack");
    let whole = fs::read(fixture("WASMB-s1.odpack"))?;
    fs::write(&cut, &whole[..whole.len() / 2])?;
    // 서명이 어긋난 팩: pack.json 한 글자를 바꿔 묶는다
    let mut items = read_items(&fixture("TESTU-s1.odpack"))?;
    let json_at = items.iter().position(|(n, _)| n == "pack.json").unwrap_or(usize::MAX);
    items[json_at].1.push(b' ');
    let forged = w.join("forged.odpack");
    write_items(&items, &forged)?;
    // 본문이 바뀐 팩: 서명은 맞지만 files 의 sha256 이 어긋난다
    let mut items = read_items(&fixture("TESTK-s1.odpack"))?;
    let body_at = items.iter().position(|(n, _)| n.starts_with("app/")).unwrap_or(usize::MAX);
    items[body_at].1.push(b'#');
    let tampered = w.join("tampered.odpack");
    write_items(&items, &tampered)?;
    let missing = w.join("nowhere.odpack");
    let files = vec![junk, fixture("TESTB-s1.odpack"), cut, forged, tampered, missing, fixture("TESTS-s1.odpack")];
    let done = run_done(&s, &py_engine(), &files, &BatchConsent::default());
    assert_eq!(installed_lines(&done), ["TESTB-s1.odpack", "TESTS-s1.odpack"]);
    for bad in ["junk.odpack", "cut.odpack", "forged.odpack", "tampered.odpack", "nowhere.odpack"] {
        assert!(!failed_reason(&done, bad).is_empty(), "{bad} 의 까닭이 비어 있음");
    }
    assert!(failed_reason(&done, "forged.odpack").contains("서명"), "{}", failed_reason(&done, "forged.odpack"));
    assert!(failed_reason(&done, "tampered.odpack").contains("sha256") || failed_reason(&done, "tampered.odpack").contains("크기"), "{}", failed_reason(&done, "tampered.odpack"));
    // 팩 파일이 아닌 것(글·잘린 파일)은 쉬운 말로, 영어 원인은 detail 에만 — 서명·내용 문제는 detail 이 없다.
    for bad in ["junk.odpack", "cut.odpack"] {
        assert_eq!(failed_reason(&done, bad), pad_sel::pack::NOT_PACK_TEXT, "{bad}");
        let detail = line(&done, bad).detail.as_deref().unwrap_or_default();
        assert!(!detail.is_empty() && !failed_reason(&done, bad).contains(detail), "{bad}: detail {detail:?}");
        assert!(!detail.contains(w.to_string_lossy().as_ref()), "원인에 경로가 샘: {detail}");
    }
    assert_eq!(line(&done, "forged.odpack").detail, None);
    assert_eq!(line(&done, "tampered.odpack").detail, None);
    // 까닭에 경로가 새지 않는다.
    for l in &done.lines {
        if let Outcome::Failed(why) = &l.outcome {
            assert!(!why.contains(w.to_string_lossy().as_ref()), "경로가 샘: {why}");
        }
    }
    assert_eq!(dir_names(&root), ["TESTB", "TESTS"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn edge_empty_list_changes_nothing_and_unknown_names_abort_a_removal() -> TestResult {
    let w = work("empty");
    let root = w.join("packs");
    let s = store(&root);
    let done = run_done(&s, &py_engine(), &[], &BatchConsent::default());
    assert!(done.lines.is_empty() && done.removed.is_empty());
    assert!(!root.exists() || dir_names(&root).is_empty());
    run_done(&s, &py_engine(), &paths(&["TESTB-s1.odpack", "TESTK-s1.odpack"]), &BatchConsent::default());
    // 없는 이름이 하나라도 있으면 아무것도 지우지 않는다. 같은 이름을 두 번 줘도 한 번만 센다. 빈 목록은 아무 일도 아니다.
    assert_eq!(s.remove_many(&["TESTB".into(), "NOPE".into()]), Err(PackError::NotFound("NOPE".into())));
    assert_eq!(dir_names(&root), ["TESTB", "TESTK"]);
    s.remove_many(&[])?;
    s.remove_many(&["TESTB".into(), "TESTB".into()])?;
    assert_eq!(dir_names(&root), ["TESTK"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn edge_update_in_the_same_batch_keeps_the_old_pack_until_the_new_one_is_in_place() -> TestResult {
    let w = work("update");
    let root = w.join("packs");
    let s = store(&root);
    run_done(&s, &py_engine(), &paths(&["TESTA-s100.odpack"]), &BatchConsent::default());
    let done = run_done(&s, &py_engine(), &paths(&["TESTA-s200.odpack", "TESTB-s1.odpack"]), &BatchConsent::default());
    assert!(matches!(&line(&done, "TESTA-s200.odpack").outcome, Outcome::Installed { replaced: true, .. }), "{:?}", done.lines);
    assert_eq!(fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?, "# TESTA 200\n");
    no_leftovers(&root);
    Ok(())
}

// ---- 중간에 멈추면 넣기 전으로 ----

#[test]
fn regression_a_failure_midway_puts_the_pack_folder_back_as_it_was() -> TestResult {
    // 믿는 키 목록을 쓰는 마지막 걸음을 막는다(임시 파일 자리에 폴더) — 그때는 새 팩이 이미 놓이고 옛 팩이 옆으로 옮겨진 뒤다.
    let w = work("midway");
    let root = w.join("packs");
    let s = bstore(&root);
    run_done(&s, &host(), &bpaths(&["OLDALL-s1.odpack", "KEEP-s1.odpack"]), &BatchConsent::default());
    let before = dir_names(&root);
    fs::create_dir(w.join("trusted_keys.json.tmp"))?;
    // 옛 OLDALL 을 같이 빼고 · KEEP 을 높은 판으로 갈아 끼우고 · 모르는 키의 OTHERZ 까지 — 한꺼번에 허락한다.
    let files = bpaths(&["NEWA-s1.odpack", "NEWB-s1.odpack", "KEEP-s2.odpack", "OTHERZ-s1.odpack"]);
    let mut consent = BatchConsent::default();
    let mut outcome = None;
    for _ in 0..3 {
        match s.batch_stage(&files, &host(), &consent) {
            Ok(BatchPrep::Ask(a)) => consent = a.consent(),
            Ok(BatchPrep::Ready(r)) => {
                outcome = Some(r.commit().err().map(|e| e.to_string()).unwrap_or_default());
                break;
            }
            Err(e) => panic!("{e}"),
        }
    }
    let err = outcome.unwrap_or_else(|| panic!("묶음이 끝까지 가지 못함"));
    assert!(err.contains("되돌렸습니다"), "{err}");
    assert_eq!(dir_names(&root), before, "넣기 전 폴더가 그대로여야 함");
    no_leftovers(&root);
    let meta: Value = serde_json::from_str(&fs::read_to_string(root.join("KEEP/pack.json"))?)?;
    assert_eq!(meta["serial"], 1, "갈아 끼우던 KEEP 도 옛 판으로");
    assert!(!w.join("trusted_keys.json").exists(), "믿는 키 목록도 넣기 전(없음)으로");
    let scanned = s.scan(&host());
    assert!(scanned.len() == 2 && scanned.iter().all(|p| p.is_ok()), "{scanned:?}");
    Ok(())
}

#[test]
fn regression_a_batch_the_process_died_in_the_middle_of_is_undone_at_the_next_start() -> TestResult {
    let w = work("crash");
    let root = w.join("packs");
    let s = store(&root);
    run_done(&s, &py_engine(), &paths(&["TESTB-s1.odpack", "TESTA-s100.odpack"]), &BatchConsent::default());
    // 죽은 자리를 손으로 만든다: TESTB 는 옆으로(.del-), TESTA 는 갈아 끼우다 옆으로(.old-) 옮겨졌고 새 폴더가 놓였으며, 새 팩 NEWX 도 놓였다.
    fs::write(root.join(".batch.json"), json!({"new": ["TESTA", "NEWX"], "replaced": ["TESTA"], "removed": ["TESTB"], "trusted_before": Value::Null}).to_string())?;
    fs::rename(root.join("TESTB"), root.join(".del-TESTB"))?;
    fs::rename(root.join("TESTA"), root.join(".old-TESTA"))?;
    fs::create_dir(root.join("TESTA"))?;
    fs::create_dir(root.join("NEWX"))?;
    s.cleanup();
    assert_eq!(dir_names(&root), ["TESTA", "TESTB"]);
    no_leftovers(&root);
    assert_eq!(fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?, "# TESTA 100\n");
    let scanned = s.scan(&py_engine());
    assert!(scanned.len() == 2 && scanned.iter().all(|p| p.is_ok()), "{scanned:?}");
    Ok(())
}

#[test]
fn edge_unreadable_journal_is_dropped_so_it_does_not_block_every_start() -> TestResult {
    let w = work("bad-journal");
    let root = w.join("packs");
    let s = store(&root);
    run_done(&s, &py_engine(), &paths(&["TESTB-s1.odpack"]), &BatchConsent::default());
    fs::write(root.join(".batch.json"), "{ 깨짐")?;
    s.cleanup();
    no_leftovers(&root);
    assert_eq!(dir_names(&root), ["TESTB"]);
    Ok(())
}

trait Remove {
    fn default_remove(names: &[&str]) -> BatchConsent;
}

impl Remove for BatchConsent {
    fn default_remove(names: &[&str]) -> BatchConsent {
        BatchConsent { remove: names.iter().map(|n| (*n).to_string()).collect(), ..BatchConsent::default() }
    }
}
