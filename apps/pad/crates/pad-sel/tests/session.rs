//! 세션 계약: init 응답 대조, 목록에 없는 도구, 응답 모양 검사, 지연 시작기의 시작 전 거절. 가짜 보조 사용.
#![cfg(feature = "py-oracle")] // 파이썬 보조 클라이언트(정답지) 시험 — 기본 빌드(wasm)에는 없다(M8-S8)
mod common;
use common::{TestResult, exited, log_dir, python, skip, stub_manifest};
use pad_sel::{Cancellation, Client, Error, Manifest, Outcome, Selector, Session};
use serde_json::json;
use std::{fs::File, path::Path, time::Duration};

/// (init 대조 결과, 보조 pid). 파이썬이 없으면 None.
type Attached = Option<(Result<Session, Error>, u32)>;

fn attach(mode: &str) -> Result<Attached, Box<dyn std::error::Error>> {
    let Some(python) = python() else {
        skip("파이썬을 찾지 못함(PAD_SEL_PYTHON 또는 py -3)");
        return Ok(None);
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stub_sidecar.py");
    let client = Client::spawn(
        python,
        &script,
        &[mode],
        File::create(log_dir().join(format!("session-{mode}.stderr.log")))?,
    )?;
    let pid = client.pid();
    Ok(Some((
        Session::attach(
            client,
            stub_manifest(),
            Duration::from_secs(10),
            &Cancellation::default(),
        ),
        pid,
    )))
}

#[test]
fn matching_init_gives_a_working_session() -> TestResult {
    let Some((session, pid)) = attach("normal")? else {
        return Ok(());
    };
    let mut session = session?;
    let outcome = session.calc(
        "test",
        json!({"x": 1}),
        Duration::from_secs(10),
        &Cancellation::default(),
    )?;
    let Outcome::Result {
        request_id,
        json,
        ms,
    } = outcome
    else {
        panic!("{outcome:?}")
    };
    assert_eq!(json, r#"{"x": 1}"#);
    assert_eq!((request_id, ms), (2, 0.5)); // init 이 1번, 첫 calc 가 2번
    let Outcome::Result { request_id, .. } = session.calc(
        "test",
        json!({}),
        Duration::from_secs(10),
        &Cancellation::default(),
    )?
    else {
        panic!("두 번째 calc")
    };
    assert_eq!(request_id, 3);
    session.terminate()?;
    assert!(exited(pid));
    Ok(())
}

#[test]
fn differing_init_ends_the_session_and_names_the_keys() -> TestResult {
    for (mode, expect) in [
        ("init-tools", "tools: 엔진에만 있음 other"),
        ("init-catalog", "catalogs[test]: 엔진 bb ≠ manifest aa"),
        ("init-no-catalogs", "catalogs: init 응답에 객체가 없음"),
    ] {
        let Some((session, pid)) = attach(mode)? else {
            return Ok(());
        };
        let Err(Error::Mismatch(diffs)) = session else {
            panic!("{mode}: 대조를 통과함")
        };
        assert!(diffs.iter().any(|d| d == expect), "{mode}: {diffs:?}");
        assert!(exited(pid), "{mode}: 불일치한 보조가 살아 있음");
    }
    Ok(())
}

#[test]
fn tool_missing_from_manifest_is_unsupported_without_sending() -> TestResult {
    let Some((session, _)) = attach("hang")? else {
        return Ok(());
    };
    let mut session = session?;
    // 'hang' 보조는 calc 에 답하지 않으므로, 보냈다면 시간 초과가 났을 것이다.
    let outcome = session.calc(
        "없는도구",
        json!({}),
        Duration::from_millis(50),
        &Cancellation::default(),
    )?;
    assert_eq!(outcome, Outcome::Unsupported);
    assert!(!session.is_closed());
    Ok(())
}

#[test]
fn reply_without_json_string_ends_the_session() -> TestResult {
    let Some((session, pid)) = attach("no-json")? else {
        return Ok(());
    };
    let mut session = session?;
    let result = session.calc(
        "test",
        json!({}),
        Duration::from_secs(10),
        &Cancellation::default(),
    );
    assert!(matches!(result, Err(Error::Protocol(_))), "{result:?}");
    assert!(session.is_closed() && exited(pid));
    Ok(())
}

#[test]
fn errors_close_the_session_for_every_failure_kind() -> TestResult {
    for mode in [
        "hang",
        "bad-id",
        "malformed",
        "partial",
        "eof",
        "protocol-error",
    ] {
        let Some((session, pid)) = attach(mode)? else {
            return Ok(());
        };
        let mut session = session?;
        let result = session.calc(
            "test",
            json!({}),
            Duration::from_millis(300),
            &Cancellation::default(),
        );
        assert!(result.is_err(), "{mode}");
        assert!(session.is_closed() && exited(pid), "{mode}");
    }
    Ok(())
}

#[test]
fn selector_refuses_before_starting_anything() -> TestResult {
    let selector = Selector::default();
    let call = |s: &Selector, tool| {
        s.calc(
            tool,
            json!({}),
            Duration::from_secs(1),
            &Cancellation::default(),
        )
    };
    assert!(matches!(call(&selector, "test"), Err(Error::NotConfigured)));
    let dir = log_dir().join("engine-none");
    let _ = std::fs::remove_dir_all(&dir); // 지난 실행이 남긴 manifest.json 이 없어야 한다
    std::fs::create_dir_all(&dir)?;
    selector.configure(&dir, &dir);
    assert!(matches!(call(&selector, "test"), Err(Error::Manifest(_)))); // manifest.json 없음
    std::fs::write(dir.join("pdf.json"), "{}")?;
    std::fs::write(
        dir.join("manifest.json"),
        format!(
            r#"{{"selector":{{"commit":"c"}},"tools":["test"],"catalogs":{{}},"files":[],
                "pdf_manifest":{{"path":"pdf.json","sha256":"{}"}}}}"#,
            common::sha256_hex(b"{}")
        ),
    )?;
    selector.configure(&dir, &dir);
    // 목록에 없는 도구는 runtime/ 이 없어도(= 보조를 띄우지 않고) Unsupported
    assert_eq!(call(&selector, "다른도구")?, Outcome::Unsupported);
    assert_eq!(selector.pid(), None);
    // 목록에 있는 도구는 보조를 띄우려다 runtime/python.exe 가 없어 입출력 오류 — 그래도 앱 상태는 멀쩡하다
    assert!(matches!(call(&selector, "test"), Err(Error::Io(_))));
    assert_eq!(selector.pid(), None);
    selector.shutdown();
    let parsed = Manifest::load(&dir.join("manifest.json"))?;
    assert!(parsed.supports("test"));
    Ok(())
}
