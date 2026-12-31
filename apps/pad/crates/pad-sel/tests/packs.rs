//! 팩(.odpack) 확인·설치·목록·지우기·시작 정리. 작은 가짜 팩은 scripts/make_test_packs.py 가 tests/fixtures/packs/ 에 만든다 — 서명이 있는 것
//! (시험 키 `test` = 오디세이 키 역, `other` = 개인 키 역)과 서명 없는 것(`NOSIGA`·`UNS*`·`UNEW`·`RNEWU`·`TESTA-s400`, 서명은 필요 없다). 바꾼 팩은 같은 pack.json·서명을 다시 묶어 만든다.
mod common;
use common::TestResult;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use pad_sel::Manifest;
use pad_sel::pack::{Consent, Hold, Installed, PackError, PackState, PackStore, Stage, Staged};
use serde_json::{Value, json};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/packs")
        .join(name)
}

fn key_line(stem: &str) -> String {
    let text = fs::read_to_string(fixture(&format!("{stem}.pub"))).unwrap_or_default();
    text.lines().nth(1).unwrap_or_default().to_string()
}

/// 시험마다 새 작업 폴더(target 아래).
fn work(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("pad-sel-packs")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

fn engine_with(pack_api: Option<u64>, tools: &[&str], files: &[&str]) -> Manifest {
    let rows: Vec<Value> = files
        .iter()
        .map(|p| json!({"path": p, "bytes": 1, "sha256": "0"}))
        .collect();
    let mut text = json!({"selector": {"commit": "c"}, "tools": tools, "catalogs": {}, "files": rows,
        "pdf_manifest": {"path": "p", "sha256": "0"}});
    if let Some(n) = pack_api {
        text["pack_api"] = json!(n);
    }
    Manifest::parse(&text.to_string()).unwrap_or_else(|e| panic!("{e}"))
}

fn engine() -> Manifest {
    engine_with(Some(1), &["test"], &[])
}

fn store(root: &Path) -> PackStore {
    PackStore::with_keys(root, &[&key_line("test")])
}

fn install(
    s: &PackStore,
    odpack: &Path,
    consent: Consent,
) -> Result<Result<Installed, Hold>, PackError> {
    s.install(odpack, &engine(), consent)
}

fn installed(r: Result<Result<Installed, Hold>, PackError>) -> Installed {
    match r {
        Ok(Ok(i)) => i,
        other => panic!("설치돼야 함: {other:?}"),
    }
}

fn rejected(r: Result<Result<Installed, Hold>, PackError>) -> PackError {
    match r {
        Err(e) => e,
        other => panic!("거절돼야 함: {other:?}"),
    }
}

fn held(r: Result<Result<Installed, Hold>, PackError>) -> Hold {
    match r {
        Ok(Err(h)) => h,
        other => panic!("확인 요청이어야 함: {other:?}"),
    }
}

/// 폴더 안 이름들(정렬).
fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn no_leftovers(root: &Path) {
    let left: Vec<String> = names(root)
        .into_iter()
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(left.is_empty(), "임시·.old 가 남음: {left:?}");
}

// ---- 바꾼 팩 만들기 ----

struct Item {
    name: String,
    kind: tar::EntryType,
    data: Vec<u8>,
    link: Option<String>,
}

fn read_items(src: &Path) -> Result<Vec<Item>, Box<dyn std::error::Error>> {
    let mut archive = tar::Archive::new(GzDecoder::new(fs::File::open(src)?));
    let mut items = Vec::new();
    for entry in archive.entries()? {
        let mut entry = entry?;
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        items.push(Item {
            name: String::from_utf8(entry.path_bytes().into_owned())?,
            kind: entry.header().entry_type(),
            data,
            link: None,
        });
    }
    Ok(items)
}

fn item(name: &str, data: &[u8]) -> Item {
    Item {
        name: name.into(),
        kind: tar::EntryType::Regular,
        data: data.to_vec(),
        link: None,
    }
}

/// `..` 가 든 이름도 쓰려고 헤더 이름 칸에 바이트로 직접 쓴다.
fn write_items(items: &[Item], dest: &Path) -> TestResult {
    let mut builder =
        tar::Builder::new(GzEncoder::new(fs::File::create(dest)?, Compression::fast()));
    for it in items {
        let mut header = tar::Header::new_gnu();
        header.as_old_mut().name[..it.name.len()].copy_from_slice(it.name.as_bytes());
        header.set_entry_type(it.kind);
        header.set_size(if it.kind == tar::EntryType::Regular {
            it.data.len() as u64
        } else {
            0
        });
        header.set_mode(0o644);
        if let Some(link) = &it.link {
            header.set_link_name(link)?;
        }
        header.set_cksum();
        builder.append(&header, &it.data[..])?;
    }
    builder.into_inner()?.finish()?;
    Ok(())
}

fn rebuild(
    w: &Path,
    src: &str,
    edit: impl FnOnce(&mut Vec<Item>),
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut items = read_items(&fixture(src))?;
    edit(&mut items);
    let dest = w.join(format!("edited-{src}"));
    write_items(&items, &dest)?;
    Ok(dest)
}

fn pos(items: &[Item], name: &str) -> usize {
    items
        .iter()
        .position(|i| i.name == name)
        .unwrap_or(usize::MAX)
}

// ---- 설치와 목록 ----

#[test]
fn intact_pack_installs_and_lists() -> TestResult {
    let w = work("ok");
    let root = w.join("packs");
    let s = store(&root);
    let i = installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    assert_eq!(
        (i.name.as_str(), i.version.as_str(), i.replaced),
        ("TESTA", "v100", false)
    );
    assert_eq!(i.tools, ["alpha"]);
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 100\n"
    );
    assert!(
        root.join("TESTA/pack.json").is_file() && root.join("TESTA/pack.json.minisig").is_file()
    );
    no_leftovers(&root);
    let list = s.list(&engine());
    assert_eq!(list.len(), 1);
    let (p, json) = (&list[0], list[0].to_json());
    assert_eq!(
        (p.name.as_str(), p.state.as_str(), p.signer.as_str()),
        ("TESTA", "정상", "오디세이")
    );
    assert_eq!(json["tools"], json!(["alpha"]));
    assert_eq!(json["version"], "v100");
    Ok(())
}

#[test]
fn engine_without_pack_api_refuses_packs() -> TestResult {
    let w = work("no-pack-api");
    let s = store(&w.join("packs"));
    let old = engine_with(None, &["test"], &[]);
    let e = rejected(s.install(&fixture("TESTA-s100.odpack"), &old, Consent::default()));
    assert_eq!(e, PackError::NoPackSupport);
    assert_eq!(e.to_string(), "이 판은 팩을 쓰지 않습니다");
    assert!(names(&w.join("packs")).is_empty());
    Ok(())
}

#[test]
fn pack_api_must_equal_the_engines() -> TestResult {
    let w = work("api");
    let s = store(&w.join("packs"));
    let e = rejected(install(&s, &fixture("TESTX-s1.odpack"), Consent::default()));
    assert_eq!(e, PackError::Incompatible { pack: 2, engine: 1 });
    assert!(e.to_string().contains("팩 2, 엔진 1"));
    assert!(names(&w.join("packs")).is_empty());
    Ok(())
}

// ---- 서명 ----

#[test]
fn changed_pack_json_breaks_the_signature() -> TestResult {
    let w = work("badsig");
    let s = store(&w.join("packs"));
    let p = rebuild(&w, "TESTA-s100.odpack", |items| {
        let j = String::from_utf8_lossy(&items[0].data).replace("TESTA 시험 팩", "TESTA 바뀐 팩");
        items[0].data = j.into_bytes();
    })?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(matches!(e, PackError::BadSignature(_)), "{e:?}");
    assert!(names(&w.join("packs")).is_empty());
    Ok(())
}

#[test]
fn garbled_signature_file_is_rejected() -> TestResult {
    let w = work("garbled-sig");
    let s = store(&w.join("packs"));
    let p = rebuild(&w, "TESTA-s100.odpack", |items| {
        items[1].data = b"not a signature".to_vec()
    })?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(
        matches!(&e, PackError::BadSignature(m) if m.contains("pack.json.minisig")),
        "{e:?}"
    );
    Ok(())
}

#[test]
fn signature_by_an_unknown_key_without_claim_is_rejected() -> TestResult {
    let w = work("unknown-key");
    let s = store(&w.join("packs"));
    // 믿음을 줘도 소용없다: 후보 키가 없어 서명을 확인할 수 없다.
    let e = rejected(install(
        &s,
        &fixture("TESTU-s1.odpack"),
        Consent {
            trust_fingerprint: Some("0".repeat(16)),
            ..Consent::default()
        },
    ));
    assert!(matches!(e, PackError::BadSignature(_)), "{e:?}");
    assert!(!w.join("trusted_keys.json").exists());
    Ok(())
}

/// 개인 키 팩을 처음 받는 확인(`Hold::NeedsTrust`)에 '믿음' 으로 답해 설치한다.
fn install_trusting(s: &PackStore, pack: &str) -> Installed {
    let consent = held(install(s, &fixture(pack), Consent::default()))
        .consent()
        .unwrap_or_default();
    installed(install(s, &fixture(pack), consent))
}

#[test]
fn personal_key_is_asked_once_then_trusted() -> TestResult {
    let w = work("trust");
    let root = w.join("packs");
    let s = store(&root);
    let hold = held(install(&s, &fixture("TESTP-s1.odpack"), Consent::default()));
    let Hold::NeedsTrust {
        name,
        tools,
        fingerprint,
        ..
    } = &hold
    else {
        panic!("믿음을 물어야 함");
    };
    assert_eq!(
        (name.as_str(), tools.as_slice()),
        ("TESTP", ["gamma".to_string()].as_slice())
    );
    assert_eq!(fingerprint.len(), 16);
    // 묻는 동안엔 아무것도 바뀌지 않는다.
    assert!(!w.join("trusted_keys.json").exists() && names(&root).is_empty());
    let i = installed(install(
        &s,
        &fixture("TESTP-s1.odpack"),
        hold.consent().unwrap_or_default(),
    ));
    assert_eq!(i.name, "TESTP");
    assert!(!w.join("trusted_keys.json.tmp").exists());
    let trusted: Value = serde_json::from_str(&fs::read_to_string(w.join("trusted_keys.json"))?)?;
    assert_eq!(trusted["keys"], json!([key_line("other")]));
    assert_eq!(s.list(&engine())[0].signer, format!("개인 {fingerprint}"));
    // 같은 키로 서명한 다음 팩(밝힌 키 없음)은 묻지 않고 받는다.
    let i = installed(install(&s, &fixture("TESTU-s1.odpack"), Consent::default()));
    assert_eq!(i.name, "TESTU");
    Ok(())
}

#[test]
fn trust_never_overrides_a_wrong_signature() -> TestResult {
    let w = work("trust-bad");
    let s = store(&w.join("packs"));
    let p = rebuild(&w, "TESTP-s1.odpack", |items| {
        let j = String::from_utf8_lossy(&items[0].data).replace("TESTP 시험 팩", "TESTP 바뀐 팩");
        items[0].data = j.into_bytes();
    })?;
    let e = rejected(install(
        &s,
        &p,
        Consent {
            trust_fingerprint: Some("0".repeat(16)),
            ..Consent::default()
        },
    ));
    assert!(matches!(e, PackError::BadSignature(_)), "{e:?}");
    assert!(!w.join("trusted_keys.json").exists());
    Ok(())
}

// ---- 첫 항목·크기 ----

#[test]
fn first_entry_must_be_pack_json() -> TestResult {
    let w = work("order");
    let s = store(&w.join("packs"));
    // 서명이 pack.json 앞에 오면 팩 꼴이 아니다.
    let p = rebuild(&w, "TESTA-s100.odpack", |items| items.swap(0, 1))?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(
        matches!(&e, PackError::NotPack(m) if m.contains("첫 항목")),
        "{e:?}"
    );
    // 항목이 하나도 없는 묶음.
    let p = rebuild(&w, "TESTA-s100.odpack", |items| items.clear())?;
    assert!(matches!(
        rejected(install(&s, &p, Consent::default())),
        PackError::NotPack(_)
    ));
    // 서명 항목이 빠지면 서명 없는 팩으로 읽는다 — 몸통 파일이 없으니 내용이 pack.json 과 다르다고 거절한다.
    let p = rebuild(&w, "TESTA-s100.odpack", |items| items.truncate(1))?;
    assert!(matches!(
        rejected(install(&s, &p, Consent::default())),
        PackError::Content(_)
    ));
    assert!(names(&w.join("packs")).is_empty());
    Ok(())
}

#[test]
fn oversized_pack_json_and_odpack_are_rejected_before_anything_else() -> TestResult {
    let w = work("limits");
    let s = store(&w.join("packs"));
    let p = rebuild(&w, "TESTA-s100.odpack", |items| {
        items[0].data.extend(vec![b' '; (1 << 20) + 1])
    })?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(
        matches!(&e, PackError::TooLarge(m) if m.contains("pack.json")),
        "{e:?}"
    );
    let big = w.join("big.odpack");
    fs::File::create(&big)?.set_len((200 << 20) + 1)?;
    let e = rejected(install(&s, &big, Consent::default()));
    assert!(
        matches!(&e, PackError::TooLarge(m) if m.contains(".odpack")),
        "{e:?}"
    );
    fs::File::create(&big)?.set_len(0)?; // 큰 임시 파일은 비워 둔다
    assert!(names(&w.join("packs")).is_empty());
    Ok(())
}

// ---- 풀기 대조 ----

fn assert_tamper_rejected(
    name: &str,
    edit: impl FnOnce(&mut Vec<Item>),
    reason: &str,
) -> TestResult {
    let w = work(name);
    let root = w.join("packs");
    let s = store(&root);
    let p = rebuild(&w, "TESTA-s100.odpack", edit)?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(
        matches!(&e, PackError::Content(m) if m.contains(reason)),
        "{reason}: {e:?}"
    );
    assert!(
        names(&root).is_empty(),
        "임시 폴더·팩이 남음: {:?}",
        names(&root)
    );
    Ok(())
}

#[test]
fn same_size_content_change_is_caught_by_sha256() -> TestResult {
    assert_tamper_rejected(
        "tamper-sha",
        |items| {
            let i = pos(items, "app/tools/alpha.py");
            items[i].data = b"# TESTA 999\n".to_vec();
        },
        "sha256 다름: app/tools/alpha.py",
    )
}

#[test]
fn size_change_is_caught() -> TestResult {
    assert_tamper_rejected(
        "tamper-size",
        |items| {
            let i = pos(items, "app/tools/alpha.py");
            items[i].data.push(b'x');
        },
        "크기 다름 app/tools/alpha.py",
    )
}

#[test]
fn extra_entry_is_caught() -> TestResult {
    assert_tamper_rejected(
        "tamper-extra",
        |items| items.push(item("app/tools/evil.py", b"x")),
        "files 에 없는 항목: app/tools/evil.py",
    )?;
    assert_tamper_rejected(
        "tamper-dotdot",
        |items| items.push(item("app/../evil.py", b"x")),
        "files 에 없는 항목: app/../evil.py",
    )
}

#[test]
fn missing_entry_is_caught() -> TestResult {
    assert_tamper_rejected(
        "tamper-missing",
        |items| {
            let i = pos(items, "data/tools/alpha/tool.json");
            items.remove(i);
        },
        "빠진 파일 data/tools/alpha/tool.json",
    )
}

#[test]
fn links_and_directories_are_refused() -> TestResult {
    assert_tamper_rejected(
        "tamper-symlink",
        |items| {
            let i = pos(items, "app/tools/alpha.py");
            items[i].kind = tar::EntryType::Symlink;
            items[i].link = Some("C:/Windows/win.ini".into());
        },
        "일반 파일이 아닌 항목: app/tools/alpha.py",
    )?;
    assert_tamper_rejected(
        "tamper-hardlink",
        |items| {
            let i = pos(items, "app/tools/alpha.py");
            items[i].kind = tar::EntryType::Link;
            items[i].link = Some("pack.json".into());
        },
        "일반 파일이 아닌 항목",
    )?;
    assert_tamper_rejected(
        "tamper-dir",
        |items| {
            let mut dir = item("app/", b"");
            dir.kind = tar::EntryType::Directory;
            items.insert(2, dir);
        },
        "일반 파일이 아닌 항목: app/",
    )
}

#[test]
fn duplicate_entry_is_caught() -> TestResult {
    assert_tamper_rejected(
        "tamper-dup",
        |items| {
            let again = item(
                "app/tools/alpha.py",
                &items[pos(items, "app/tools/alpha.py")].data.clone(),
            );
            items.push(again);
        },
        "같은 항목이 두 번: app/tools/alpha.py",
    )
}

// ---- 겹침 ----

#[test]
fn same_tool_in_two_packs_is_refused_but_replacing_oneself_is_fine() -> TestResult {
    let w = work("overlap");
    let s = store(&w.join("packs"));
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let e = rejected(install(&s, &fixture("TESTE-s1.odpack"), Consent::default()));
    assert_eq!(
        e,
        PackError::Conflict("도구 alpha 는 팩 TESTA 에 이미 있음".into())
    );
    assert!(
        installed(install(
            &s,
            &fixture("TESTA-s200.odpack"),
            Consent::default()
        ))
        .replaced
    );
    Ok(())
}

#[test]
fn tool_or_file_in_the_engine_is_refused() -> TestResult {
    let w = work("overlap-engine");
    let s = store(&w.join("packs"));
    let with_alpha = engine_with(Some(1), &["test", "alpha"], &[]);
    let e = rejected(s.install(
        &fixture("TESTA-s100.odpack"),
        &with_alpha,
        Consent::default(),
    ));
    assert_eq!(
        e,
        PackError::Conflict("도구 alpha 는 엔진에 이미 있음".into())
    );
    let with_file = engine_with(Some(1), &["test"], &["runtime/app/tools/alpha.py"]);
    let e = rejected(s.install(
        &fixture("TESTA-s100.odpack"),
        &with_file,
        Consent::default(),
    ));
    assert_eq!(
        e,
        PackError::Conflict("파일 app/tools/alpha.py 는 엔진 파일과 같음".into())
    );
    Ok(())
}

// ---- 판(serial) ----

#[test]
fn serial_equal_lower_higher() -> TestResult {
    let w = work("serial");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let h = held(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    assert_eq!(
        h,
        Hold::AlreadyInstalled {
            name: "TESTA".into(),
            version: "v100".into()
        }
    );
    let h = held(install(
        &s,
        &fixture("TESTA-s50.odpack"),
        Consent::default(),
    ));
    assert_eq!(
        h,
        Hold::NeedsOlder {
            name: "TESTA".into(),
            installed_version: "v100".into(),
            incoming_version: "v50".into(),
            installed_serial: 100,
            incoming_serial: 50
        }
    );
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 100\n"
    ); // 확인 전엔 그대로
    let i = installed(install(
        &s,
        &fixture("TESTA-s50.odpack"),
        h.consent().unwrap_or_default(),
    ));
    assert!(i.replaced);
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 50\n"
    );
    let i = installed(install(
        &s,
        &fixture("TESTA-s200.odpack"),
        Consent::default(),
    ));
    assert!(i.replaced);
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 200\n"
    );
    no_leftovers(&root);
    Ok(())
}

#[test]
fn failed_replacement_keeps_the_old_pack() -> TestResult {
    let w = work("keep-old");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let p = rebuild(&w, "TESTA-s200.odpack", |items| {
        let i = pos(items, "app/tools/alpha.py");
        items[i].data = b"# evil 200\n".to_vec(); // 같은 크기, 다른 내용
    })?;
    assert!(matches!(
        rejected(install(&s, &p, Consent::default())),
        PackError::Content(_)
    ));
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 100\n"
    );
    assert_eq!(s.list(&engine())[0].state, "정상");
    no_leftovers(&root);
    Ok(())
}

// ---- 시작 정리·지우기 ----

#[test]
fn cleanup_removes_staging_and_restores_or_drops_old() -> TestResult {
    let w = work("cleanup");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    installed(install(&s, &fixture("TESTB-s1.odpack"), Consent::default()));
    fs::create_dir_all(root.join(".staging-1-1/app"))?;
    fs::write(root.join(".staging-1-1/app/x.py"), "x")?;
    // 바꾸다 멈춘 모양: TESTA 는 `.old` 만 있음, TESTB 는 둘 다 있음.
    fs::rename(root.join("TESTA"), root.join(".old-TESTA"))?;
    fs::create_dir_all(root.join(".old-TESTB"))?;
    s.cleanup();
    assert_eq!(names(&root), ["TESTA", "TESTB"]);
    assert!(root.join("TESTA/pack.json").is_file() && root.join("TESTB/pack.json").is_file());
    assert!(s.list(&engine()).iter().all(|p| p.state == "정상"));
    Ok(())
}

#[test]
fn remove_deletes_by_installed_name_only() -> TestResult {
    let w = work("remove");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    installed(install(&s, &fixture("TESTB-s1.odpack"), Consent::default()));
    fs::write(w.join("keep.txt"), "x")?;
    for outside in [
        "..",
        ".",
        "../keep.txt",
        "keep.txt",
        "TESTA/app",
        "testc",
        "",
    ] {
        assert!(
            matches!(s.remove(outside), Err(PackError::NotFound(_))),
            "{outside:?}"
        );
    }
    assert!(w.join("keep.txt").is_file() && root.join("TESTA").is_dir());
    s.remove("TESTA")?;
    assert_eq!(names(&root), ["TESTB"]);
    assert_eq!(s.list(&engine()).len(), 1);
    Ok(())
}

// ---- 처음 계산 때 다시 대조(scan) ----

fn first_state(s: &PackStore, engine: &Manifest) -> String {
    s.list(engine)
        .first()
        .map(|p| p.state.clone())
        .unwrap_or_default()
}

#[test]
fn scan_flags_each_kind_of_damage() -> TestResult {
    let w = work("scan");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let alpha = root.join("TESTA/app/tools/alpha.py");
    assert_eq!(first_state(&s, &engine()), "정상");
    // 엔진 규약 번호가 달라지면 '엔진과 맞지 않음', 옛 엔진도 마찬가지.
    assert_eq!(
        first_state(&s, &engine_with(Some(2), &["test"], &[])),
        "엔진과 맞지 않음"
    );
    assert_eq!(
        first_state(&s, &engine_with(None, &["test"], &[])),
        "엔진과 맞지 않음"
    );
    fs::write(&alpha, "# TESTA 999\n")?;
    assert_eq!(
        first_state(&s, &engine()),
        "손상: files: 내용 다름 app/tools/alpha.py"
    );
    fs::write(&alpha, "# short\n")?;
    assert!(first_state(&s, &engine()).starts_with("손상: files: 크기 다름 app/tools/alpha.py"));
    fs::write(&alpha, "# TESTA 100\n")?;
    fs::write(root.join("TESTA/app/tools/evil.py"), "x")?;
    assert_eq!(first_state(&s, &engine()), "손상: 여분 app/tools/evil.py");
    fs::remove_file(root.join("TESTA/app/tools/evil.py"))?;
    fs::remove_file(&alpha)?;
    assert_eq!(
        first_state(&s, &engine()),
        "손상: files: 없음 app/tools/alpha.py"
    );
    fs::write(&alpha, "# TESTA 100\n")?;
    assert_eq!(first_state(&s, &engine()), "정상");
    // pack.json 이 바뀌면 서명이 깨진다.
    let json_path = root.join("TESTA/pack.json");
    let original = fs::read_to_string(&json_path)?;
    fs::write(
        &json_path,
        original
            .replace("\"serial\": 100", "\"serial\": 101")
            .replace("\"serial\":100", "\"serial\":101"),
    )?;
    assert!(first_state(&s, &engine()).starts_with("손상: 팩 서명을 믿을 수 없음"));
    fs::write(&json_path, &original)?;
    // 서명 파일을 없애면 서명 없는 팩이 된다(서명은 필요 없다) — files 대조는 그대로라 정상이다. 서명 글만 망가뜨리면 손상이다.
    fs::remove_file(root.join("TESTA/pack.json.minisig"))?;
    assert_eq!(first_state(&s, &engine()), "정상");
    assert_eq!(s.list(&engine())[0].signer, "");
    fs::write(root.join("TESTA/pack.json.minisig"), "not a signature")?;
    assert!(first_state(&s, &engine()).starts_with("손상: 팩 서명을 믿을 수 없음"));
    Ok(())
}

#[test]
fn scan_flags_a_distrusted_key_and_a_renamed_folder() -> TestResult {
    let w = work("scan-trust");
    let root = w.join("packs");
    let s = store(&root);
    install_trusting(&s, "TESTP-s1.odpack");
    assert_eq!(first_state(&s, &engine()), "정상");
    fs::write(w.join("trusted_keys.json"), "{\"keys\": []}")?; // 사용자가 믿음을 거둠
    assert_eq!(first_state(&s, &engine()), "손상: 서명한 키를 믿지 않음");
    fs::write(
        w.join("trusted_keys.json"),
        json!({"keys": [key_line("other")]}).to_string(),
    )?;
    fs::rename(root.join("TESTP"), root.join("RENAMED"))?;
    assert!(first_state(&s, &engine()).contains("폴더 이름 RENAMED"));
    Ok(())
}

#[test]
fn scan_keeps_going_past_a_broken_pack_and_flags_new_overlaps() -> TestResult {
    let w = work("scan-overlap");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    installed(install(&s, &fixture("TESTB-s1.odpack"), Consent::default()));
    fs::write(root.join("TESTA/app/tools/alpha.py"), "# TESTA 999\n")?;
    let scanned = s.scan(&engine());
    let states: Vec<(&str, bool)> = scanned
        .iter()
        .map(|p| (p.name.as_str(), p.is_ok()))
        .collect();
    assert_eq!(states, [("TESTA", false), ("TESTB", true)]);
    assert!(matches!(&scanned[0].state, PackState::Broken(m) if m.contains("내용 다름")));
    // 엔진이 나중에 같은 도구를 갖게 되면 그 팩만 빠진다.
    let scanned = s.scan(&engine_with(Some(1), &["test", "beta"], &[]));
    assert!(
        matches!(&scanned[1].state, PackState::Broken(m) if m == "도구 beta 는 엔진에 이미 있음"),
        "{:?}",
        scanned[1].state
    );
    Ok(())
}

// ---- 보안 결함 찾기 1차 수정(pack-p2-fix) ----

fn ready(r: Result<Stage, PackError>) -> Staged {
    match r {
        Ok(Stage::Ready(staged)) => *staged,
        Ok(Stage::Hold(h)) => panic!("풀어 둔 팩이어야 함: {h:?}"),
        Err(e) => panic!("풀어 둔 팩이어야 함: {e:?}"),
    }
}

/// 서명 확인 전에 거대한 GNU longname 머리를 읽지 않는다(A).
#[test]
fn longname_header_bomb_is_stopped_before_the_signature() -> TestResult {
    let w = work("bomb");
    let bomb = w.join("bomb.odpack");
    let claimed: u64 = 16 << 20; // 첫 두 항목 몫(≈1 MiB)을 훨씬 넘는 확장 머리
    let mut gz = GzEncoder::new(fs::File::create(&bomb)?, Compression::fast());
    let mut header = tar::Header::new_gnu();
    header.as_old_mut().name[..13].copy_from_slice(b"././@LongLink");
    header.set_entry_type(tar::EntryType::GNULongName);
    header.set_size(claimed);
    header.set_mode(0o644);
    header.set_cksum();
    gz.write_all(header.as_bytes())?;
    gz.write_all(&vec![0u8; claimed as usize])?;
    gz.write_all(&[0u8; 1024])?;
    gz.finish()?;
    let s = store(&w.join("packs"));
    let e = rejected(install(&s, &bomb, Consent::default()));
    assert!(matches!(e, PackError::TooLarge(_)), "{e:?}");
    assert!(!w.join("packs").exists() || names(&w.join("packs")).is_empty());
    Ok(())
}

/// 믿음 답은 사용자가 본 키 지문에만 통한다(B).
#[test]
fn trust_consent_is_bound_to_the_fingerprint_that_was_shown() -> TestResult {
    let w = work("consent-fp");
    let root = w.join("packs");
    let s = store(&root);
    let seen = held(install(&s, &fixture("TESTP-s1.odpack"), Consent::default()));
    let consent = seen.consent().unwrap_or_default();
    // 같은 답으로 다른 개인 키 팩을 넣으면 그 키의 지문으로 다시 묻는다.
    let again = held(install(&s, &fixture("TESTQ-s1.odpack"), consent.clone()));
    let (Hold::NeedsTrust { fingerprint: a, .. }, Hold::NeedsTrust { fingerprint: b, .. }) =
        (&seen, &again)
    else {
        panic!("믿음을 물어야 함: {seen:?} {again:?}");
    };
    assert_ne!(a, b);
    assert!(!w.join("trusted_keys.json").exists() && names(&root).is_empty());
    installed(install(&s, &fixture("TESTP-s1.odpack"), consent));
    Ok(())
}

/// 낮은 판 허락은 그 이름·설치된 판·들어오는 판에만 통한다(B).
#[test]
fn older_consent_is_bound_to_the_name_and_both_serials() -> TestResult {
    let w = work("consent-older");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s200.odpack"),
        Consent::default(),
    ));
    let to_50 = held(install(
        &s,
        &fixture("TESTA-s50.odpack"),
        Consent::default(),
    ));
    let consent = to_50.consent().unwrap_or_default();
    // s50 에 대한 허락으로 s100 을 넣으려 해도 다시 묻는다.
    let h = held(install(&s, &fixture("TESTA-s100.odpack"), consent.clone()));
    assert!(
        matches!(
            h,
            Hold::NeedsOlder {
                incoming_serial: 100,
                ..
            }
        ),
        "{h:?}"
    );
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 200\n"
    );
    installed(install(&s, &fixture("TESTA-s50.odpack"), consent));
    Ok(())
}

/// 같은 이름 팩은 서명한 쪽이 아니라 이름과 판 번호로 가린다: 다른 키가 서명한 높은 판은 들어가고, 낮은 판은 여전히 묻는다.
#[test]
fn regression_same_name_is_judged_by_name_and_serial_not_by_signer() -> TestResult {
    let w = work("signer-change");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    install_trusting(&s, "TESTP-s1.odpack"); // 개인 키를 믿은 적 있다
    // 개인 키가 서명한 높은 판(300)이 오디세이 키가 서명한 100 을 바꿔 끼운다.
    let i = installed(install(
        &s,
        &fixture("TESTA-s300.odpack"),
        Consent::default(),
    ));
    assert_eq!((i.name.as_str(), i.replaced), ("TESTA", true));
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 300\n"
    );
    assert!(s.list(&engine()).iter().any(|p| p.name == "TESTA" && p.signer.starts_with("개인 ")));
    // 낮은 판은 서명한 쪽과 상관없이 허락을 묻는다.
    let h = held(install(
        &s,
        &fixture("TESTA-s200.odpack"),
        Consent::default(),
    ));
    assert!(matches!(h, Hold::NeedsOlder { installed_serial: 300, incoming_serial: 200, .. }), "{h:?}");
    no_leftovers(&root);
    Ok(())
}

/// 이름이 대소문자만 달라도 같은 팩이다 — 판·허락을 건너뛰어 덮지 못한다(D).
#[cfg(windows)] // 대소문자만 다른 이름이 같은 폴더가 되는 건 대소문자 무시 파일계(윈도)뿐 — 리눅스는 다른 폴더
#[test]
fn names_differing_only_in_case_are_the_same_pack() -> TestResult {
    let w = work("case");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let hold = held(install(&s, &fixture("testa-s1.odpack"), Consent::default()));
    assert!(
        matches!(&hold, Hold::NeedsOlder { name, .. } if name == "testa"),
        "{hold:?}"
    );
    assert_eq!(names(&root), ["TESTA"]);
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 100\n"
    );
    let i = installed(install(
        &s,
        &fixture("testa-s1.odpack"),
        hold.consent().unwrap_or_default(),
    ));
    assert!(i.replaced, "기존 팩을 바꾼 것으로 알려야 함");
    let list = s.list(&engine());
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].tools.as_slice(), list[0].state.as_str()),
        (["kappa".to_string()].as_slice(), "정상")
    );
    no_leftovers(&root);
    Ok(())
}

/// 지우다 멈춘 흔적은 되살아나지 않고, 교체가 멈춘 흔적만 되돌린다(F).
#[test]
fn a_removed_pack_never_comes_back() -> TestResult {
    let w = work("remove-revive");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    // 지우기가 옮기기만 하고 멈춘 모양, 그리고 옛 교체 잔여가 남은 모양.
    fs::create_dir_all(root.join(".old-TESTA/app"))?;
    s.remove("TESTA")?;
    assert!(names(&root).is_empty(), "{:?}", names(&root));
    fs::create_dir_all(root.join(".del-TESTA/app"))?;
    installed(install(&s, &fixture("TESTB-s1.odpack"), Consent::default()));
    assert_eq!(names(&root), ["TESTB"]);
    s.cleanup();
    assert_eq!(names(&root), ["TESTB"]);
    assert_eq!(s.list(&engine()).len(), 1);
    // 교체가 멈춘 `.old` 만 있는 모양은 여전히 되돌린다.
    fs::rename(root.join("TESTB"), root.join(".old-TESTB"))?;
    s.cleanup();
    assert_eq!(names(&root), ["TESTB"]);
    assert_eq!(s.list(&engine())[0].state, "정상");
    Ok(())
}

/// 지우다 못 지우면 성공으로 속이지 않는다(F). 파일을 쥐고 있으면 이름 바꾸기나 지우기 어느 한쪽이 실패한다.
#[cfg(windows)]
#[test]
fn removing_a_pack_that_cannot_be_deleted_is_an_error() -> TestResult {
    use std::os::windows::fs::OpenOptionsExt;
    let w = work("remove-fail");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let held_open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1) // FILE_SHARE_READ: 지우기·이름 바꾸기를 막는다
        .open(root.join("TESTA/app/tools/alpha.py"))?;
    let e = s.remove("TESTA");
    assert!(matches!(e, Err(PackError::Io(_))), "{e:?}");
    drop(held_open);
    s.cleanup();
    assert!(
        names(&root).iter().all(|n| !n.starts_with('.')),
        "{:?}",
        names(&root)
    );
    Ok(())
}

/// 윈도 장치 이름이 든 경로는 거절한다(G).
#[test]
fn device_names_in_paths_are_refused() -> TestResult {
    let w = work("devices");
    let root = w.join("packs");
    let s = store(&root);
    for pack in ["TESTN-s1.odpack", "TESTM-s1.odpack"] {
        let e = rejected(install(&s, &fixture(pack), Consent::default()));
        assert!(matches!(&e, PackError::Path(_)), "{pack}: {e:?}");
    }
    assert!(!root.exists() || names(&root).is_empty());
    Ok(())
}

/// 믿는 키 목록이 깨졌으면 덮어쓰지 않고 오류로 멈춘다(H).
#[test]
fn a_corrupt_trusted_keys_file_is_never_overwritten() -> TestResult {
    let w = work("trust-corrupt");
    let root = w.join("packs");
    let s = store(&root);
    let broken = "{\"keys\": [\"RWQ";
    fs::create_dir_all(&w)?;
    fs::write(w.join("trusted_keys.json"), broken)?;
    let consent = held(install(&s, &fixture("TESTP-s1.odpack"), Consent::default()))
        .consent()
        .unwrap_or_default();
    let e = rejected(install(&s, &fixture("TESTP-s1.odpack"), consent));
    assert!(
        matches!(&e, PackError::Io(m) if m.contains("깨짐")),
        "{e:?}"
    );
    assert_eq!(fs::read_to_string(w.join("trusted_keys.json"))?, broken);
    assert!(names(&root).is_empty(), "{:?}", names(&root));
    // 멀쩡한 목록에는 기존 키를 지키며 더한다.
    fs::write(
        w.join("trusted_keys.json"),
        json!({"keys": ["RWQold"]}).to_string(),
    )?;
    install_trusting(&s, "TESTP-s1.odpack");
    let trusted: Value = serde_json::from_str(&fs::read_to_string(w.join("trusted_keys.json"))?)?;
    assert_eq!(trusted["keys"], json!(["RWQold", key_line("other")]));
    assert!(!w.join("trusted_keys.json.tmp").exists());
    Ok(())
}

/// 몸통 대조에서 거절된 팩은 키를 믿는 목록에 남기지 않는다(I).
#[test]
fn trust_is_recorded_only_after_the_body_checks_out() -> TestResult {
    let w = work("trust-late");
    let s = store(&w.join("packs"));
    let consent = held(install(&s, &fixture("TESTP-s1.odpack"), Consent::default()))
        .consent()
        .unwrap_or_default();
    let p = rebuild(&w, "TESTP-s1.odpack", |items| {
        let i = pos(items, "app/tools/gamma.py");
        let len = items[i].data.len();
        items[i].data = vec![b'x'; len]; // 같은 크기, 다른 내용
    })?;
    let e = rejected(install(&s, &p, consent));
    assert!(matches!(e, PackError::Content(_)), "{e:?}");
    assert!(!w.join("trusted_keys.json").exists());
    Ok(())
}

/// 모듈 이름(확장자·`__init__.py` 무시)이 같으면 파일 경로가 달라도 겹침이다(K).
#[test]
fn module_name_overlap_between_packs_is_refused() -> TestResult {
    let w = work("module-overlap");
    let s = store(&w.join("packs"));
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let e = rejected(install(&s, &fixture("TESTR-s1.odpack"), Consent::default()));
    assert!(
        matches!(&e, PackError::Conflict(m) if m.contains("모듈 tools/alpha")),
        "{e:?}"
    );
    Ok(())
}

/// 한쪽이 다른 쪽 경로의 앞부분인 모듈은 겹침이다. 패키지(`__init__.py`) 아래 하위 모듈은 아니다.
#[test]
fn module_prefix_overlap_is_refused_but_package_parent_is_fine() -> TestResult {
    let w = work("module-prefix");
    let s = store(&w.join("packs"));
    // TESTA 는 일반 모듈 tools/alpha.py 를 가진다 — 엔진에 tools/alpha/sub.py 가 있으면 가려진다.
    let below = engine_with(Some(1), &["test"], &["runtime/app/tools/alpha/sub.py"]);
    let e = rejected(s.install(&fixture("TESTA-s100.odpack"), &below, Consent::default()));
    assert!(
        matches!(&e, PackError::Conflict(m) if m.contains("모듈 tools/alpha")),
        "{e:?}"
    );
    // 거꾸로: 엔진에 일반 모듈 tools.py 가 있으면 tools/alpha 를 가져올 수 없다.
    let above = engine_with(Some(1), &["test"], &["runtime/app/tools.py"]);
    let e = rejected(s.install(&fixture("TESTA-s100.odpack"), &above, Consent::default()));
    assert!(
        matches!(&e, PackError::Conflict(m) if m.contains("모듈 tools")),
        "{e:?}"
    );
    // 엔진의 tools 가 패키지면 그 아래에 모듈을 더해도 된다.
    let pkg = engine_with(Some(1), &["test"], &["runtime/app/tools/__init__.py"]);
    installed(s.install(&fixture("TESTA-s100.odpack"), &pkg, Consent::default()));
    Ok(())
}

/// 본문만 손상된 설치 팩도 읽을 수 있는 pack.json 의 판으로 보호한다(서명한 쪽은 보지 않는다).
#[test]
fn body_damaged_pack_keeps_serial_protection() -> TestResult {
    let w = work("body-damaged");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s200.odpack"),
        Consent::default(),
    ));
    fs::write(root.join("TESTA/app/tools/alpha.py"), "# damaged\n")?;
    assert!(s.list(&engine())[0].state.starts_with("손상"));
    let h = held(install(
        &s,
        &fixture("TESTA-s50.odpack"),
        Consent::default(),
    ));
    assert!(
        matches!(
            h,
            Hold::NeedsOlder {
                installed_serial: 200,
                ..
            }
        ),
        "{h:?}"
    );
    // 같은 판·높은 판으로는 고쳐 넣을 수 있다.
    installed(install(
        &s,
        &fixture("TESTA-s200.odpack"),
        Consent::default(),
    ));
    assert_eq!(s.list(&engine())[0].state, "정상");
    // 서명한 쪽은 보지 않는다: 손상된 팩을 다른 키가 서명한 높은 판으로 고쳐 넣을 수 있다.
    install_trusting(&s, "TESTP-s1.odpack");
    fs::write(root.join("TESTA/app/tools/alpha.py"), "# damaged\n")?;
    installed(install(
        &s,
        &fixture("TESTA-s300.odpack"),
        Consent::default(),
    ));
    assert_eq!(s.list(&engine())[0].state, "정상");
    Ok(())
}

/// 풀어 둔 임시 폴더가 commit 전에 바뀌면 설치하지 않는다(L).
#[test]
fn staging_changed_before_commit_is_caught() -> TestResult {
    let w = work("staging-swap");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    for target in ["app/tools/alpha.py", "pack.json"] {
        let staged = ready(s.stage(&fixture("TESTA-s200.odpack"), &engine(), Consent::default()));
        let staging = names(&root)
            .into_iter()
            .find(|n| n.starts_with(".staging-"))
            .ok_or("임시 폴더가 없음")?;
        let file = root.join(&staging).join(target);
        let mut bytes = fs::read(&file)?;
        bytes[0] ^= 1;
        fs::write(&file, bytes)?;
        let e = staged.commit();
        assert!(matches!(&e, Err(PackError::Content(_))), "{target}: {e:?}");
        assert_eq!(names(&root), ["TESTA"], "{target}");
        assert_eq!(
            fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
            "# TESTA 100\n"
        );
    }
    Ok(())
}

/// 풀기와 commit 사이에 설치 상태가 바뀌면 commit 이 다시 판단한다(M).
#[test]
fn commit_judges_the_installed_state_again() -> TestResult {
    let w = work("commit-recheck");
    let root = w.join("packs");
    let s = store(&root);
    // 판: 둘 다 아무것도 없을 때 풀어 두고 높은 판을 먼저 넣으면 낮은 판은 허락 없이 덮지 못한다.
    let (low, high) = (
        ready(s.stage(&fixture("TESTA-s100.odpack"), &engine(), Consent::default())),
        ready(s.stage(&fixture("TESTA-s200.odpack"), &engine(), Consent::default())),
    );
    let i = high.commit()?.map_err(|h| format!("{h:?}"))?;
    assert!(!i.replaced);
    let h = low.commit()?.err();
    assert!(
        matches!(
            h,
            Some(Hold::NeedsOlder {
                incoming_serial: 100,
                ..
            })
        ),
        "{h:?}"
    );
    assert_eq!(
        fs::read_to_string(root.join("TESTA/app/tools/alpha.py"))?,
        "# TESTA 200\n"
    );
    assert_eq!(names(&root), ["TESTA"]);
    // 겹침: 같은 도구의 서로 다른 팩 둘을 풀어 두고 차례로 넣으면 뒤의 것은 거절된다.
    let w = work("commit-recheck-overlap");
    let s = store(&w.join("packs"));
    let (a, e) = (
        ready(s.stage(&fixture("TESTA-s100.odpack"), &engine(), Consent::default())),
        ready(s.stage(&fixture("TESTE-s1.odpack"), &engine(), Consent::default())),
    );
    a.commit()?.map_err(|h| format!("{h:?}"))?;
    let r = e.commit();
    assert!(matches!(&r, Err(PackError::Conflict(_))), "{r:?}");
    assert_eq!(names(&w.join("packs")), ["TESTA"]);
    Ok(())
}

/// 서명이 깨진 설치 팩은 다른 팩의 겹침·판 판단에서 빠진다(N).
#[test]
fn a_broken_installed_pack_does_not_block_others() -> TestResult {
    let w = work("broken-installed");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    let json_path = root.join("TESTA/pack.json");
    let original = fs::read_to_string(&json_path)?;
    fs::write(
        &json_path,
        original
            .replace("\"serial\": 100", "\"serial\": 101")
            .replace("\"serial\":100", "\"serial\":101"),
    )?;
    assert!(s.list(&engine())[0].state.starts_with("손상: 팩 서명"));
    // 도구 alpha 가 겹치는 TESTE 도 넣을 수 있다.
    installed(install(&s, &fixture("TESTE-s1.odpack"), Consent::default()));
    // 깨진 같은 이름 팩은 같은 판이어도 '이미 있음' 으로 막지 않고 고쳐 넣는다.
    fs::remove_dir_all(root.join("TESTE"))?;
    let i = installed(install(
        &s,
        &fixture("TESTA-s100.odpack"),
        Consent::default(),
    ));
    assert!(i.replaced);
    assert_eq!(s.list(&engine())[0].state, "정상");
    Ok(())
}

// ---- wasm 팩(pack_api 4, M8-S3) ----

fn wasm_store(w: &Path) -> PackStore {
    store(&w.join("packs"))
}

fn wasm_install(s: &PackStore, name: &str) -> Result<Result<Installed, Hold>, PackError> {
    s.install(&fixture(name), &Manifest::wasm_host(), Consent::default())
}

#[test]
fn wasm_packs_install_under_the_wasm_host_and_keep_their_files_apart() -> TestResult {
    let w = work("wasm-install");
    let s = wasm_store(&w);
    let a = installed(wasm_install(&s, "WASMA-s1.odpack"));
    assert_eq!(a.tools, ["echo", "cats"]);
    // 같은 `app/pack.wasm`·`app/cat/*` 경로의 둘째 팩 — 팩 폴더 안에서만 읽히므로 겹침이 아니다.
    installed(wasm_install(&s, "WASMB-s1.odpack"));
    let scanned = s.scan(&Manifest::wasm_host());
    assert!(scanned.len() == 2 && scanned.iter().all(|p| p.is_ok()), "{scanned:?}");
    for p in &scanned {
        let wasm = p.meta.as_ref().and_then(|m| m.wasm.as_ref()).unwrap_or_else(|| panic!("wasm 절 없음"));
        assert_eq!(wasm.catalog_dir.as_deref(), Some("cat"));
        assert_eq!(wasm.catalogs, ["CAT_A", "CAT_B"]);
    }
    // 도구 이름은 여전히 겹칠 수 없다.
    let e = rejected(wasm_install(&s, "WASMC-s1.odpack"));
    assert!(matches!(&e, PackError::Conflict(m) if m.contains("도구 echo") && m.contains("WASMA")), "{e}");
    // 호스트가 내장한 도구 이름은 팩이 못 가진다.
    let host = engine_with(Some(4), &["echo"], &[]);
    let e = rejected(s.install(&fixture("WASMC-s1.odpack"), &host, Consent::default()));
    assert!(matches!(&e, PackError::Conflict(m) if m.contains("엔진에 이미")), "{e}");
    no_leftovers(&w.join("packs"));
    Ok(())
}

#[test]
fn wasm_section_mistakes_are_refused_with_reasons() -> TestResult {
    let w = work("wasm-format");
    let s = wasm_store(&w);
    for (file, why) in [
        ("WASMX-s1.odpack", "wasm.sha256"),
        ("WASMY-s1.odpack", "wasm 절이 없음"),
        ("WASMZ-s1.odpack", "wasm 절이 있음"),
        ("WASMQ-s1.odpack", "카탈로그"),
    ] {
        let e = rejected(wasm_install(&s, file));
        assert!(matches!(&e, PackError::Format(m) if m.contains(why)), "{file}: {e}");
    }
    assert!(names(&w.join("packs")).is_empty());
    Ok(())
}

#[test]
fn old_python_packs_get_a_notice_not_a_crash_on_the_wasm_host() -> TestResult {
    let w = work("wasm-old");
    let s = wasm_store(&w);
    // 옛 판(파이썬 엔진, pack_api 3)에서 받은 팩이 이미 설치돼 있다가 새 호스트로 열렸을 때: 손상 아님·'맞지 않음' 으로 보이고 실행 명세에는 안 들어간다.
    let python = engine_with(Some(3), &["test"], &[]);
    installed(s.install(&fixture("OLD3-s1.odpack"), &python, Consent::default()));
    let listed = s.list(&Manifest::wasm_host());
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].state, "엔진과 맞지 않음");
    assert_eq!(s.scan(&Manifest::wasm_host())[0].state, PackState::Incompatible);
    // 새 호스트에 옛 팩을 가져오려는 경우.
    let w2 = work("wasm-old-install");
    let e = rejected(wasm_install(&wasm_store(&w2), "OLD3-s1.odpack"));
    assert_eq!(e, PackError::Incompatible { pack: 3, engine: 4 });
    assert!(e.to_string().contains("옛 형식") && e.to_string().contains("새 형식 판은 지금 제공되지 않습니다") && !e.to_string().contains("가져오세요"), "{e}");
    // 거꾸로: 파이썬 엔진(3)에 새 형식 팩.
    let e = rejected(s.install(&fixture("WASMA-s1.odpack"), &python, Consent::default()));
    assert_eq!(e, PackError::Incompatible { pack: 4, engine: 3 });
    assert!(e.to_string().contains("새 형식(wasm) 팩은"), "{e}");
    Ok(())
}

#[test]
fn a_tampered_wasm_pack_is_broken_not_run() -> TestResult {
    let w = work("wasm-tamper");
    let s = wasm_store(&w);
    installed(wasm_install(&s, "WASMA-s1.odpack"));
    let wasm = w.join("packs/WASMA/app/pack.wasm");
    let mut bytes = fs::read(&wasm)?;
    bytes.push(0);
    fs::write(&wasm, bytes)?;
    let scanned = s.scan(&Manifest::wasm_host());
    assert!(matches!(&scanned[0].state, PackState::Broken(m) if m.contains("app/pack.wasm")), "{:?}", scanned[0].state);
    Ok(())
}

/// 서명한 실제 팩을 앱과 같은 길(공개 키 `src/pack.pub`)로 받아 본다 — 릴리스에 올리기 전 확인.
/// `PAD_ENGINE_DIR`(manifest.json 이 든 engine 폴더)·`PAD_PACKS_DIR`(.odpack 폴더)가 없으면 건너뛴다.
#[test]
fn real_signed_packs_install_with_our_key() -> TestResult {
    let (Some(engine), Some(packs)) = (
        std::env::var_os("PAD_ENGINE_DIR"),
        std::env::var_os("PAD_PACKS_DIR"),
    ) else {
        common::skip("PAD_ENGINE_DIR·PAD_PACKS_DIR 없음 — 실제 팩 받기 시험");
        return Ok(());
    };
    let manifest = Manifest::parse(&fs::read_to_string(
        Path::new(&engine).join("manifest.json"),
    )?)?;
    let s = PackStore::new(&work("real-signed"));
    let mut n = 0;
    for entry in fs::read_dir(&packs)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "odpack") {
            match s.install(&path, &manifest, Consent::default()) {
                Ok(Ok(_)) => n += 1,
                Ok(Err(_)) => panic!("{}: 사용자 확인이 필요하다고 멈춤", path.display()),
                Err(e) => panic!("{}: {e}", path.display()),
            }
        }
    }
    assert!(n > 0, "팩이 없다");
    assert_eq!(s.scan(&manifest).iter().filter(|p| p.is_ok()).count(), n);
    Ok(())
}

// ---- 팩이 옛 팩을 대신함(`replaces`, R0716 ①-B) ----
// 옛 팩 WASMA(echo·cats)·WASMB(trap)을 새 팩 RNEW(셋 다 가짐)가 대신한다. 시험 키로 서명(`make_test_packs.py replace`).

fn host() -> Manifest {
    Manifest::wasm_host()
}

/// 옛 팩 둘이 깔린 팩 폴더.
fn with_old_two(name: &str) -> (PathBuf, PackStore) {
    let w = work(name);
    let s = wasm_store(&w);
    installed(wasm_install(&s, "WASMA-s1.odpack"));
    installed(wasm_install(&s, "WASMB-s1.odpack"));
    (w.join("packs"), s)
}

/// 대신하기를 묻는 확인에서 멈춘 `Hold` 의 동의 값.
fn replace_hold(r: Result<Result<Installed, Hold>, PackError>) -> (Hold, Consent) {
    let hold = held(r);
    let consent = hold.consent().unwrap_or_else(|| panic!("허락할 수 있는 멈춤이어야 함: {hold:?}"));
    (hold, consent)
}

fn dir_names(root: &Path) -> Vec<String> {
    names(root).into_iter().filter(|n| !n.starts_with('.')).collect()
}

#[test]
fn replace_asks_once_then_installs_new_and_removes_the_old() -> TestResult {
    let (root, s) = with_old_two("replace-once");
    let (hold, consent) = replace_hold(wasm_install(&s, "RNEW-s1.odpack"));
    let Hold::NeedsReplace { name, serial, replaced, .. } = &hold else { panic!("대신하기 확인이어야 함: {hold:?}") };
    assert_eq!((name.as_str(), *serial), ("RNEW", 1));
    let shown: Vec<(&str, usize)> = replaced.iter().map(|r| (r.name.as_str(), r.tools)).collect();
    assert_eq!(shown, [("WASMA", 2), ("WASMB", 1)]);
    // 묻는 동안은 아무것도 바뀌지 않는다.
    assert_eq!(dir_names(&root), ["WASMA", "WASMB"]);
    no_leftovers(&root);
    // 한 번 허락하면 새 팩이 들어가고 옛 팩 폴더는 사라진다. 다시 묻지 않는다.
    let done = installed(s.install(&fixture("RNEW-s1.odpack"), &host(), consent));
    assert_eq!((done.name.as_str(), done.replaced), ("RNEW", false));
    assert_eq!(done.superseded, ["WASMA", "WASMB"]);
    assert_eq!(dir_names(&root), ["RNEW"]);
    no_leftovers(&root);
    let scanned = s.scan(&host());
    assert!(scanned.len() == 1 && scanned[0].is_ok(), "{scanned:?}");
    let mut tools = scanned[0].meta.as_ref().map(|m| m.tools.clone()).unwrap_or_default();
    tools.sort();
    assert_eq!(tools, ["cats", "echo", "trap"]); // 옛 팩 도구가 그대로 있다
    // 같은 판을 또 넣으면 '이미 있음' 이다(옛 팩이 없으니 대신하기는 묻지 않는다).
    assert!(matches!(held(wasm_install(&s, "RNEW-s1.odpack")), Hold::AlreadyInstalled { .. }));
    Ok(())
}

#[test]
fn replace_consent_is_bound_to_the_pack_serial_and_the_old_names() -> TestResult {
    let (root, s) = with_old_two("replace-bound");
    for wrong in [
        Consent { replace: Some(("RNEW".into(), 1, vec!["WASMA".into()])), ..Consent::default() }, // 옛 팩 하나만 보고 허락
        Consent { replace: Some(("RNEW".into(), 2, vec!["WASMA".into(), "WASMB".into()])), ..Consent::default() }, // 다른 판
        Consent { replace: Some(("RLESS".into(), 1, vec!["WASMA".into(), "WASMB".into()])), ..Consent::default() }, // 다른 팩
        Consent { older: Some(("RNEW".into(), 1, 1)), trust_fingerprint: Some("0".repeat(16)), ..Consent::default() }, // 다른 종류의 허락
    ] {
        assert!(matches!(held(s.install(&fixture("RNEW-s1.odpack"), &host(), wrong)), Hold::NeedsReplace { .. }));
    }
    assert_eq!(dir_names(&root), ["WASMA", "WASMB"]);
    Ok(())
}

#[test]
fn replace_with_only_some_old_packs_installed_lists_just_those() -> TestResult {
    let w = work("replace-some");
    let s = wasm_store(&w);
    installed(wasm_install(&s, "WASMB-s1.odpack"));
    let (hold, consent) = replace_hold(wasm_install(&s, "RNEW-s1.odpack"));
    assert!(matches!(&hold, Hold::NeedsReplace { replaced, .. } if replaced.len() == 1 && replaced[0].name == "WASMB"), "{hold:?}");
    installed(s.install(&fixture("RNEW-s1.odpack"), &host(), consent));
    assert_eq!(dir_names(&w.join("packs")), ["RNEW"]);
    Ok(())
}

#[test]
fn replace_on_a_clean_folder_installs_without_asking() -> TestResult {
    let w = work("replace-fresh");
    let s = wasm_store(&w);
    let done = installed(wasm_install(&s, "RNEW-s1.odpack"));
    assert!(done.superseded.is_empty());
    assert_eq!(dir_names(&w.join("packs")), ["RNEW"]);
    Ok(())
}

#[test]
fn regression_replace_does_not_look_at_the_signer() -> TestResult {
    // 오디세이 키가 서명한 옛 팩을 개인 키 팩이 대신한다 — 서명한 쪽이 달라도 이름·도구로만 가린다. 처음 보는 개인 키라 믿음은 따로 묻는다(서명이 있는 팩만).
    let (root, s) = with_old_two("replace-signer");
    let hold = held(wasm_install(&s, "ROTHER-s1.odpack"));
    let Hold::NeedsTrust { fingerprint, .. } = &hold else { panic!("믿음을 먼저 물어야 함: {hold:?}") };
    assert_eq!(dir_names(&root), ["WASMA", "WASMB"]);
    let consent = Consent {
        trust_fingerprint: Some(fingerprint.clone()),
        replace: Some(("ROTHER".into(), 1, vec!["WASMA".into(), "WASMB".into()])),
        ..Consent::default()
    };
    let done = installed(s.install(&fixture("ROTHER-s1.odpack"), &host(), consent));
    assert_eq!(done.superseded, ["WASMA", "WASMB"]);
    assert_eq!(dir_names(&root), ["ROTHER"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn replace_listing_itself_or_a_bad_name_is_a_format_error() -> TestResult {
    let w = work("replace-self");
    let s = wasm_store(&w);
    let e = rejected(wasm_install(&s, "RSELF-s1.odpack"));
    assert!(matches!(&e, PackError::Format(m) if m.contains("replaces")), "{e}");
    assert!(dir_names(&w.join("packs")).is_empty());
    Ok(())
}

#[test]
fn replace_is_refused_when_the_new_pack_drops_an_old_tool() -> TestResult {
    let (root, s) = with_old_two("replace-tools");
    let e = rejected(wasm_install(&s, "RLESS-s1.odpack"));
    assert!(matches!(&e, PackError::Replace(m) if m.contains("WASMA") && m.contains("cats")), "{e}");
    assert_eq!(dir_names(&root), ["WASMA", "WASMB"]);
    // 옛 팩은 그대로 돈다.
    assert!(s.scan(&host()).iter().all(|p| p.is_ok()));
    no_leftovers(&root);
    Ok(())
}

#[test]
fn replace_refuses_putting_an_old_pack_back_after_it_was_replaced() -> TestResult {
    let (root, s) = with_old_two("replace-reverse");
    let (_, consent) = replace_hold(wasm_install(&s, "RNEW-s1.odpack"));
    installed(s.install(&fixture("RNEW-s1.odpack"), &host(), consent));
    for old in ["WASMA-s1.odpack", "WASMB-s1.odpack"] {
        let e = rejected(wasm_install(&s, old));
        assert!(matches!(&e, PackError::Replace(m) if m.contains("RNEW") && m.contains("이미 대신")), "{old}: {e}");
    }
    assert_eq!(dir_names(&root), ["RNEW"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn replace_clears_old_leftovers_so_a_replaced_pack_cannot_come_back() -> TestResult {
    let (root, s) = with_old_two("replace-leftover");
    // 옛 팩의 `.old-` 흔적이 있어도 지운 팩이 `settle` 로 되살아나면 안 된다.
    fs::create_dir_all(root.join(".old-WASMA"))?;
    fs::write(root.join(".old-WASMA/x"), b"x")?;
    let (_, consent) = replace_hold(wasm_install(&s, "RNEW-s1.odpack"));
    installed(s.install(&fixture("RNEW-s1.odpack"), &host(), consent));
    s.cleanup();
    assert_eq!(dir_names(&root), ["RNEW"]);
    no_leftovers(&root);
    Ok(())
}

#[test]
fn replace_interrupted_before_the_old_is_deleted_heals_on_the_next_start() -> TestResult {
    // 새 팩이 제자리에 놓인 뒤, 옛 팩을 지우기 전에 꺼진 모양을 만든다: 옛 팩 폴더를 되돌려 놓는다.
    let (root, s) = with_old_two("replace-crash");
    let keep = work("replace-crash-keep");
    for n in ["WASMA", "WASMB"] {
        copy_dir(&root.join(n), &keep.join(n))?;
    }
    let (_, consent) = replace_hold(wasm_install(&s, "RNEW-s1.odpack"));
    installed(s.install(&fixture("RNEW-s1.odpack"), &host(), consent));
    for n in ["WASMA", "WASMB"] {
        copy_dir(&keep.join(n), &root.join(n))?;
    }
    // 읽는 쪽(콘솔 등)은 정리하지 않아도 옛 팩을 싣지 않고, 새 팩은 겹침으로 깨지지 않는다.
    let scanned = s.scan(&host());
    let state = |n: &str| scanned.iter().find(|p| p.name == n).map(|p| p.state.clone());
    assert_eq!(state("RNEW"), Some(PackState::Ok));
    assert_eq!(state("WASMA"), Some(PackState::Replaced("RNEW".into())));
    assert_eq!(state("WASMB"), Some(PackState::Replaced("RNEW".into())));
    let list = s.list(&host());
    assert!(list.iter().any(|i| i.name == "WASMA" && i.state.contains("RNEW 팩이 대신함")), "{list:?}");
    assert_eq!(pad_sel::bound::pack_names(&scanned).get("echo").map(String::as_str), Some("RNEW"));
    // 앱의 시작 정리가 옛 폴더를 지운다.
    pad_sel::packset::PackSet::new(s.clone()).sweep_leftovers();
    assert_eq!(dir_names(&root), ["RNEW"]);
    no_leftovers(&root);
    // 정리 뒤에도 새 팩은 그대로 정상이다.
    assert!(s.scan(&host()).len() == 1 && s.scan(&host())[0].is_ok());
    Ok(())
}

#[test]
fn replace_interrupted_mid_delete_leaves_only_a_del_folder_that_cleanup_removes() -> TestResult {
    let (root, s) = with_old_two("replace-mid-delete");
    let (_, consent) = replace_hold(wasm_install(&s, "RNEW-s1.odpack"));
    installed(s.install(&fixture("RNEW-s1.odpack"), &host(), consent));
    fs::create_dir_all(root.join(".del-WASMA/app"))?; // 이름은 바꿨는데 지우다 꺼진 모양
    s.cleanup();
    assert_eq!(names(&root), ["RNEW"]);
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let dest = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &dest)?;
        } else {
            fs::copy(e.path(), dest)?;
        }
    }
    Ok(())
}

// ---- 서명은 필요 없다(서명 없는 팩) ----
// 서명 없는 시험 팩은 make_test_packs.py 의 `unsigned` 묶음(NOSIGA 50·100·200 서명 없음/300 서명 있음, TESTA-s400 서명 없음, UNSA·UNSB·UNEW·RNEWU·RNEWV).

#[test]
fn regression_an_unsigned_pack_installs_lists_and_scans_without_any_question() -> TestResult {
    let w = work("unsigned-ok");
    let root = w.join("packs");
    let s = PackStore::with_keys(&root, &[]); // 우리 키도 믿는 키도 없다
    let i = installed(install(&s, &fixture("NOSIGA-s100.odpack"), Consent::default()));
    assert_eq!((i.name.as_str(), i.version.as_str(), i.replaced), ("NOSIGA", "v100", false));
    assert_eq!(fs::read_to_string(root.join("NOSIGA/app/tools/nu.py"))?, "# NOSIGA 100\n");
    assert!(!root.join("NOSIGA/pack.json.minisig").exists() && !w.join("trusted_keys.json").exists());
    let list = s.list(&engine());
    assert_eq!((list[0].state.as_str(), list[0].signer.as_str()), ("정상", "")); // 서명자 표시는 없다
    assert!(s.scan(&engine()).iter().all(|p| p.is_ok()));
    no_leftovers(&root);
    Ok(())
}

#[test]
fn regression_unsigned_and_signed_packs_overwrite_each_other_by_name_and_serial() -> TestResult {
    let w = work("unsigned-overwrite");
    let root = w.join("packs");
    let s = store(&root);
    installed(install(&s, &fixture("NOSIGA-s100.odpack"), Consent::default()));
    // 높은 판은 들어간다(서명 없음 → 서명 없음, 서명 없음 → 서명 있음).
    assert!(installed(install(&s, &fixture("NOSIGA-s200.odpack"), Consent::default())).replaced);
    assert!(installed(install(&s, &fixture("NOSIGA-s300.odpack"), Consent::default())).replaced);
    assert_eq!(s.list(&engine())[0].signer, "오디세이");
    // 낮은 판은 서명 여부와 상관없이 묻는다.
    let h = held(install(&s, &fixture("NOSIGA-s200.odpack"), Consent::default()));
    assert!(matches!(h, Hold::NeedsOlder { installed_serial: 300, incoming_serial: 200, .. }), "{h:?}");
    // 서명 있는 TESTA 를 서명 없는 높은 판이 바꿔 끼운다(서명한 쪽 바뀜으로 막지 않는다).
    installed(install(&s, &fixture("TESTA-s100.odpack"), Consent::default()));
    assert!(installed(install(&s, &fixture("TESTA-s400.odpack"), Consent::default())).replaced);
    let a = s.list(&engine()).into_iter().find(|p| p.name == "TESTA").unwrap_or_else(|| panic!("TESTA 가 없음"));
    assert_eq!((a.version.as_str(), a.signer.as_str(), a.state.as_str()), ("v400", "", "정상"));
    // 같은 판을 또 넣으면 '이미 있음'.
    assert!(matches!(held(install(&s, &fixture("TESTA-s400.odpack"), Consent::default())), Hold::AlreadyInstalled { .. }));
    no_leftovers(&root);
    Ok(())
}

#[test]
fn regression_unsigned_packs_replace_old_packs_whether_those_are_signed_or_not() -> TestResult {
    // 서명 없는 UNEW 가 서명 없는 UNSA·UNSB 를, 서명 없는 RNEWU 가 서명 있는 WASMA·WASMB 를, 서명 있는 RNEWV 가 서명 없는 UNSA·UNSB 를 대신한다.
    for (name, new, olds) in [
        ("unsigned-replace-uu", "UNEW-s1.odpack", ["UNSA-s1.odpack", "UNSB-s1.odpack"]),
        ("unsigned-replace-us", "RNEWU-s1.odpack", ["WASMA-s1.odpack", "WASMB-s1.odpack"]),
        ("unsigned-replace-su", "RNEWV-s1.odpack", ["UNSA-s1.odpack", "UNSB-s1.odpack"]),
    ] {
        let w = work(name);
        let s = wasm_store(&w);
        for old in olds {
            installed(wasm_install(&s, old));
        }
        let (hold, consent) = replace_hold(wasm_install(&s, new));
        assert!(matches!(&hold, Hold::NeedsReplace { replaced, .. } if replaced.len() == 2), "{name}: {hold:?}");
        let done = installed(s.install(&fixture(new), &host(), consent));
        assert_eq!(done.superseded.len(), 2, "{name}");
        let stem = new.trim_end_matches("-s1.odpack");
        assert_eq!(dir_names(&w.join("packs")), [stem], "{name}");
        let scanned = s.scan(&host());
        assert!(scanned.len() == 1 && scanned[0].is_ok(), "{name}: {scanned:?}");
        no_leftovers(&w.join("packs"));
    }
    Ok(())
}

#[test]
fn regression_an_old_signed_pack_still_opens_and_keeps_its_signer_label() -> TestResult {
    let w = work("signed-still-opens");
    let s = store(&w.join("packs"));
    installed(install(&s, &fixture("TESTA-s100.odpack"), Consent::default()));
    let list = s.list(&engine());
    assert_eq!((list[0].state.as_str(), list[0].signer.as_str()), ("정상", "오디세이"));
    // 서명이 든 팩은 시작 정리·목록을 몇 번 거쳐도 그대로 열린다.
    s.cleanup();
    assert_eq!(s.list(&engine())[0].state, "정상");
    Ok(())
}

#[test]
fn edge_a_signed_pack_with_a_broken_signature_is_still_refused_and_unsigned_tamper_is_caught_by_files() -> TestResult {
    let w = work("signed-broken");
    let root = w.join("packs");
    let s = store(&root);
    // 서명은 있는데 pack.json 이 바뀌어 맞지 않는다 → 거절.
    let p = rebuild(&w, "TESTA-s100.odpack", |items| {
        let j = String::from_utf8_lossy(&items[0].data).replace("TESTA 시험 팩", "TESTA 바뀐 팩");
        items[0].data = j.into_bytes();
    })?;
    assert!(matches!(rejected(install(&s, &p, Consent::default())), PackError::BadSignature(_)));
    // 서명 파일이 비었다 → 서명이 없는 것으로 넘기지 않고 거절.
    let p = rebuild(&w, "TESTA-s100.odpack", |items| items[1].data.clear())?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(matches!(&e, PackError::BadSignature(m) if m.contains("비어")), "{e:?}");
    // 서명 없는 팩은 서명 대신 files 의 sha256 이 내용 변조를 막는다.
    let p = rebuild(&w, "NOSIGA-s100.odpack", |items| {
        let at = pos(items, "app/tools/nu.py");
        items[at].data = b"# tampered\n".to_vec();
    })?;
    let e = rejected(install(&s, &p, Consent::default()));
    assert!(matches!(e, PackError::Content(_)), "{e:?}");
    assert!(names(&root).is_empty());
    no_leftovers(&root);
    Ok(())
}

#[test]
fn edge_an_unsigned_pack_still_gets_the_shape_pack_api_and_path_checks() -> TestResult {
    let w = work("unsigned-checks");
    let root = w.join("packs");
    let s = store(&root);
    // pack_api 가 다르면 거절.
    let p = rebuild(&w, "NOSIGA-s100.odpack", |items| {
        let j = String::from_utf8_lossy(&items[0].data).replace("\"pack_api\": 1", "\"pack_api\": 2");
        items[0].data = j.into_bytes();
    })?;
    assert!(matches!(rejected(install(&s, &p, Consent::default())), PackError::Incompatible { pack: 2, engine: 1 }));
    // pack.json 이 JSON 이 아니면 팩 파일이 아니다.
    let p = rebuild(&w, "NOSIGA-s100.odpack", |items| items[0].data = b"not json".to_vec())?;
    assert!(matches!(rejected(install(&s, &p, Consent::default())), PackError::NotPack(_)));
    // files 에 없는 몸통 파일이 끼면 거절(서명 없는 팩에서 둘째 항목이 몸통 파일일 때도).
    let p = rebuild(&w, "NOSIGA-s100.odpack", |items| items.insert(1, item("app/extra.txt", b"x")))?;
    assert!(matches!(rejected(install(&s, &p, Consent::default())), PackError::Content(m) if m.contains("files 에 없는 항목")));
    // 빠진 몸통 파일도 거절.
    let p = rebuild(&w, "NOSIGA-s100.odpack", |items| { items.pop(); })?;
    assert!(matches!(rejected(install(&s, &p, Consent::default())), PackError::Content(_)));
    assert!(names(&root).is_empty());
    Ok(())
}
