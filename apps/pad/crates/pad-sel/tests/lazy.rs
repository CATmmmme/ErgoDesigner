//! 지연 시작기 계약: 묶음 파일 대조(누락·변경·PDF 목록 지문)와 초기화 중 종료·취소. 가짜 보조 묶음 폴더 사용.
#![cfg(feature = "py-oracle")] // 파이썬 보조 클라이언트(정답지) 시험 — 기본 빌드(wasm)에는 없다(M8-S8)
mod common;
use common::{TestResult, fixture_pack, log_dir, python, skip, stub_engine, test_key_line};
use pad_sel::pack::{Consent, Hold, PackError, PackStore};
use pad_sel::{Cancellation, Error, Outcome, Selector};
use serde_json::json;
use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

fn call(s: &Selector, cancel: &Cancellation) -> Result<Outcome, Error> {
    s.calc("test", json!({"x": 1}), Duration::from_secs(10), cancel)
}

/// 가짜 묶음을 만들어 Selector 에 물린다. 파이썬이 없으면 None.
fn engine(
    name: &str,
    mode: &str,
) -> Result<Option<(Selector, std::path::PathBuf)>, Box<dyn std::error::Error>> {
    let Some(py) = python() else {
        skip("파이썬을 찾지 못함(PAD_SEL_PYTHON 또는 py -3)");
        return Ok(None);
    };
    let dir = stub_engine(name, mode)?;
    let selector = Selector::default();
    selector.configure(&dir, &log_dir());
    selector.use_python(py);
    Ok(Some((selector, dir)))
}

fn mismatches(r: Result<Outcome, Error>) -> Vec<String> {
    match r {
        Err(Error::Mismatch(d)) => d,
        other => panic!("대조 오류가 아님: {other:?}"),
    }
}

#[test]
fn intact_bundle_starts_and_calculates() -> TestResult {
    let Some((selector, _)) = engine("lazy-ok", "normal")? else {
        return Ok(());
    };
    let outcome = call(&selector, &Cancellation::default())?;
    assert!(matches!(outcome, Outcome::Result { .. }), "{outcome:?}");
    selector.shutdown();
    Ok(())
}

#[test]
fn missing_or_changed_files_are_named_and_nothing_is_started() -> TestResult {
    let Some((selector, dir)) = engine("lazy-files", "normal")? else {
        return Ok(());
    };
    std::fs::remove_file(dir.join("data/extra.txt"))?; // 누락
    std::fs::write(dir.join("runtime/sidecar.py"), "# 바뀜")?; // 내용·크기 변경
    let d = mismatches(call(&selector, &Cancellation::default()));
    assert!(d.iter().any(|m| m == "files: 없음 data/extra.txt"), "{d:?}");
    assert!(
        d.iter()
            .any(|m| m.starts_with("files: 크기 다름 runtime/sidecar.py")),
        "{d:?}"
    );
    assert_eq!(selector.pid(), None); // 보조는 띄우지 않았다
    Ok(())
}

#[test]
fn same_size_content_change_and_pdf_manifest_change_are_caught() -> TestResult {
    let Some((selector, dir)) = engine("lazy-content", "normal")? else {
        return Ok(());
    };
    std::fs::write(dir.join("data/extra.txt"), "HELLO")?; // 같은 5바이트, 다른 내용
    std::fs::write(dir.join("pdf.json"), "{ }\r\n")?;
    let d = mismatches(call(&selector, &Cancellation::default()));
    assert!(
        d.iter().any(|m| m == "files: 내용 다름 data/extra.txt"),
        "{d:?}"
    );
    assert!(
        d.iter().any(|m| m == "pdf_manifest: 지문 다름 pdf.json"),
        "{d:?}"
    );
    // 고치면(되돌리면) 같은 Selector 가 다시 대조해 통과한다 — 실패한 manifest 를 캐시하지 않는다.
    std::fs::write(dir.join("data/extra.txt"), "hello")?;
    std::fs::write(dir.join("pdf.json"), "{}\r\n")?;
    assert!(matches!(
        call(&selector, &Cancellation::default())?,
        Outcome::Result { .. }
    ));
    Ok(())
}

#[test]
fn pdf_manifest_line_endings_do_not_matter() -> TestResult {
    let Some((selector, dir)) = engine("lazy-lf", "normal")? else {
        return Ok(());
    };
    // 파일 대조(files)는 바이트 그대로라 줄끝을 바꾸면 걸리지만, pdf 지문 규칙(CRLF→LF)은 걸리지 않아야 한다.
    std::fs::write(dir.join("pdf.json"), "{}\n")?;
    let d = mismatches(call(&selector, &Cancellation::default()));
    assert_eq!(d, ["files: 크기 다름 pdf.json (3 ≠ manifest 4)"]);
    Ok(())
}

#[test]
fn shutdown_during_slow_init_returns_quickly() -> TestResult {
    let Some((selector, _)) = engine("lazy-slow-shutdown", "slow-init")? else {
        return Ok(());
    };
    let selector = Arc::new(selector);
    let worker = {
        let selector = selector.clone();
        thread::spawn(move || call(&selector, &Cancellation::default()))
    };
    thread::sleep(Duration::from_millis(600)); // 보조가 init 을 받고 자는 중
    let t = Instant::now();
    selector.shutdown();
    let took = t.elapsed();
    let result = worker.join().map_err(|_| "계산 스레드 panic")?;
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(took < Duration::from_secs(5), "shutdown 이 {took:?} 걸림");
    assert_eq!(selector.pid(), None);
    // 종료 신호는 한 번 쓰고 되돌린다: 다음 계산은 곧바로 취소되지 않고 자기 취소 신호만 따른다.
    let token = Cancellation::default();
    let other = token.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(600));
        other.cancel();
    });
    let t = Instant::now();
    let result = call(&selector, &token);
    canceller.join().map_err(|_| "취소 스레드 panic")?;
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(
        t.elapsed() >= Duration::from_millis(500),
        "종료 신호가 남아 있었음 {:?}",
        t.elapsed()
    );
    Ok(())
}

#[test]
fn caller_cancellation_during_slow_init_returns_quickly() -> TestResult {
    let Some((selector, _)) = engine("lazy-slow-cancel", "slow-init")? else {
        return Ok(());
    };
    let token = Cancellation::default();
    let other = token.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(600));
        other.cancel();
    });
    let t = Instant::now();
    let result = call(&selector, &token);
    canceller.join().map_err(|_| "취소 스레드 panic")?;
    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    assert_eq!(selector.pid(), None);
    Ok(())
}

// ---- 팩 ----

fn call_tool(s: &Selector, tool: &str) -> Result<Outcome, Error> {
    s.calc(
        tool,
        json!({"x": 1}),
        Duration::from_secs(10),
        &Cancellation::default(),
    )
}

fn is_result(r: Result<Outcome, Error>) -> bool {
    matches!(r, Ok(Outcome::Result { .. }))
}

fn is_unsupported(r: Result<Outcome, Error>) -> bool {
    matches!(r, Ok(Outcome::Unsupported))
}

/// 가짜 보조 묶음 + 비어 있는 팩 폴더(시험 키가 오디세이 키 역).
fn with_packs(
    name: &str,
) -> Result<Option<(Selector, std::path::PathBuf)>, Box<dyn std::error::Error>> {
    let Some((selector, _)) = engine(name, "normal")? else {
        return Ok(None);
    };
    let root = log_dir().join(format!("{name}-packs"));
    let _ = std::fs::remove_dir_all(&root);
    selector.set_packs(PackStore::with_keys(&root, &[&test_key_line()]));
    Ok(Some((selector, root)))
}

fn add(s: &Selector, pack: &str) -> TestResult {
    match s.install_pack(&fixture_pack(pack), Consent::default())? {
        Ok(_) => Ok(()),
        Err(hold) => Err(format!("{hold:?}").into()),
    }
}

#[test]
fn packs_add_tools_and_a_broken_pack_alone_is_dropped() -> TestResult {
    let Some((selector, root)) = with_packs("lazy-packs")? else {
        return Ok(());
    };
    assert!(is_unsupported(call_tool(&selector, "alpha"))); // 팩 전에는 엔진 도구만
    add(&selector, "TESTA-s100.odpack")?;
    add(&selector, "TESTB-s1.odpack")?;
    for tool in ["test", "alpha", "beta"] {
        assert!(is_result(call_tool(&selector, tool)), "{tool}");
    }
    let listed = selector.packs()?;
    assert_eq!(
        listed
            .iter()
            .map(|p| (p.name.as_str(), p.state.as_str()))
            .collect::<Vec<_>>(),
        [("TESTA", "정상"), ("TESTB", "정상")]
    );
    // 팩 폴더는 사용자가 쓸 수 있는 곳 — 바뀌면 다시 불러올 때 그 팩만 빠진다.
    std::fs::write(root.join("TESTB/app/tools/beta.py"), "# TESTB 9\n")?; // 같은 10 바이트
    selector.reload();
    assert_eq!(selector.pid(), None); // reload 가 보조를 끔
    assert!(is_result(call_tool(&selector, "alpha")));
    assert!(is_unsupported(call_tool(&selector, "beta")));
    assert!(is_result(call_tool(&selector, "test")));
    let listed = selector.packs()?;
    assert_eq!(listed[0].state, "정상");
    assert_eq!(listed[1].state, "손상: files: 내용 다름 app/tools/beta.py");
    selector.shutdown();
    Ok(())
}

#[test]
fn installing_or_removing_a_pack_restarts_the_sidecar_with_the_new_list() -> TestResult {
    let Some((selector, _)) = with_packs("lazy-packs-swap")? else {
        return Ok(());
    };
    add(&selector, "TESTA-s100.odpack")?;
    assert!(is_result(call_tool(&selector, "alpha")));
    let first = selector.pid();
    assert!(first.is_some());
    add(&selector, "TESTA-s200.odpack")?; // 같은 이름 바꿔 끼우기
    assert_eq!(selector.pid(), None);
    assert!(is_result(call_tool(&selector, "alpha")));
    assert_ne!(selector.pid(), first);
    selector.remove_pack("TESTA")?;
    assert_eq!(selector.pid(), None);
    assert!(is_unsupported(call_tool(&selector, "alpha")));
    assert!(is_result(call_tool(&selector, "test")));
    assert!(selector.packs()?.is_empty());
    selector.shutdown();
    Ok(())
}

#[test]
fn holds_pass_through_and_unconfigured_selectors_say_so() -> TestResult {
    let Some((selector, _)) = with_packs("lazy-packs-hold")? else {
        return Ok(());
    };
    add(&selector, "TESTA-s100.odpack")?;
    let again = selector.install_pack(&fixture_pack("TESTA-s100.odpack"), Consent::default())?;
    assert!(
        matches!(again, Err(Hold::AlreadyInstalled { .. })),
        "{again:?}"
    );
    let personal = selector.install_pack(&fixture_pack("TESTP-s1.odpack"), Consent::default())?;
    assert!(
        matches!(personal, Err(Hold::NeedsTrust { .. })),
        "{personal:?}"
    );
    assert!(selector.pid().is_none()); // 멈춘 설치는 보조를 건드리지 않는다
    let bare = Selector::default();
    assert_eq!(bare.packs().err(), Some(PackError::NotConfigured));
    assert_eq!(bare.remove_pack("TESTA"), Err(PackError::NotConfigured));
    Ok(())
}

// ---- 보안 결함 찾기 1차 수정(pack-p2-fix) ----

/// 목록으로 대조 결과가 캐시돼 있어도 보조를 띄울 때는 서명·files 를 다시 본다(J).
#[test]
fn packs_are_checked_again_whenever_the_sidecar_starts() -> TestResult {
    let Some((selector, root)) = with_packs("lazy-recheck")? else {
        return Ok(());
    };
    add(&selector, "TESTA-s100.odpack")?;
    assert_eq!(selector.packs()?[0].state, "정상"); // 대조 결과를 캐시에 채운다
    std::fs::write(root.join("TESTA/app/tools/alpha.py"), "# TESTA 999\n")?; // 같은 12 바이트, 다른 내용
    assert!(is_unsupported(call_tool(&selector, "alpha")));
    assert!(is_result(call_tool(&selector, "test")));
    assert!(
        selector.packs()?[0]
            .state
            .starts_with("손상: files: 내용 다름")
    );
    selector.shutdown();
    Ok(())
}

/// 팩 하나가 보조 init 을 어긋나게 하거나 보조를 죽여도 엔진 도구와 다른 팩은 계속 쓴다(E).
#[test]
fn a_pack_that_breaks_the_sidecar_start_is_dropped_alone() -> TestResult {
    for (bad, tool) in [("TESTS-s1.odpack", "sigma"), ("TESTK-s1.odpack", "tau")] {
        let Some((selector, _)) = with_packs(&format!("lazy-badpack-{tool}"))? else {
            return Ok(());
        };
        add(&selector, "TESTA-s100.odpack")?;
        add(&selector, bad)?;
        add(&selector, "TESTB-s1.odpack")?;
        assert!(is_unsupported(call_tool(&selector, tool)), "{tool}"); // 빠진 팩의 도구
        assert!(selector.pid().is_some()); // 보조는 나머지로 떠 있다
        for ok in ["test", "alpha", "beta"] {
            assert!(is_result(call_tool(&selector, ok)), "{tool}: {ok}");
        }
        let states: Vec<(String, String)> = selector
            .packs()?
            .into_iter()
            .map(|p| (p.name, p.state))
            .collect();
        assert_eq!(states[0], ("TESTA".into(), "정상".into()));
        assert_eq!(states[1], ("TESTB".into(), "정상".into()));
        assert!(
            states[2].1.starts_with("손상: 보조 시작 때 맞지 않아 뺌"),
            "{states:?}"
        );
        selector.shutdown();
    }
    Ok(())
}

/// 업그레이드 설치가 옛 판 도구 파일을 남긴 폴더(11-10 손 시험 17-3): 목록에 없는 코드 파일은 여분으로 잡고 __pycache__ 는 잡지 않는다.
#[test]
fn leftover_code_files_under_runtime_app_are_named() -> TestResult {
    let dir = common::stub_engine("lazy-extra", "normal")?;
    let manifest = pad_sel::Manifest::load(&dir.join("manifest.json"))?;
    manifest.verify_files(&dir)?; // 온전한 폴더(runtime/app 없음)는 통과
    std::fs::create_dir_all(dir.join("runtime/app/tools/__pycache__"))?;
    std::fs::write(dir.join("runtime/app/tools/__pycache__/actuator.pyc"), "x")?;
    manifest.verify_files(&dir)?;
    std::fs::write(dir.join("runtime/app/tools/actuator.py"), "# 옛 판")?;
    match manifest.verify_files(&dir) {
        Err(Error::Mismatch(d)) => assert_eq!(d, ["files: 여분 runtime/app/tools/actuator.py"]),
        other => panic!("여분을 못 잡음: {other:?}"),
    }
    Ok(())
}

#[test]
fn candidates_entry_goes_through_for_listed_tools_only() -> TestResult {
    let Some((selector, _)) = engine("lazy-cand", "normal")? else {
        return Ok(());
    };
    let cancel = Cancellation::default();
    let ask = |tool: &str| selector.calc(tool, json!({"x": 1}), Duration::from_secs(10), &cancel);
    // 가짜 보조는 이름을 가리지 않고 입력을 되돌린다 — 여기서는 묶음 목록 대조(`<도구>:candidates` 는 도구가 목록에 있을 때만)를 본다.
    assert!(matches!(ask("test:candidates")?, Outcome::Result { .. }));
    assert_eq!(ask("nope:candidates")?, Outcome::Unsupported);
    selector.shutdown();
    Ok(())
}
