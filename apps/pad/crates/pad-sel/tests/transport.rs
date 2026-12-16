//! 전송 계약: 시간 초과·취소·막힌 쓰기·깨진/끊긴 응답·request_id 불일치 뒤에는 실제 Python 이 끝나고 세션이 닫힌다.
//! 가짜 보조(stub_sidecar.py)로 돌리며 셀렉터 엔진은 쓰지 않는다. 이식 원본: spikes/pysel/tests/transport.rs.
#![cfg(feature = "py-oracle")] // 파이썬 보조 클라이언트(정답지) 시험 — 기본 빌드(wasm)에는 없다(M8-S8)
mod common;
use common::{TestResult, calc_request, exited, start};
use pad_sel::{Cancellation, Error};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn timeout_kills_actual_python_and_closes_session() -> TestResult {
    let Some((mut client, pid)) = start("hang")? else {
        return Ok(());
    };
    let time = Instant::now();
    assert!(matches!(
        client.request(
            calc_request(),
            Duration::from_millis(40),
            &Cancellation::default()
        ),
        Err(Error::Timeout)
    ));
    assert!(time.elapsed() < Duration::from_secs(5));
    assert!(exited(pid));
    assert!(client.is_closed());
    assert!(matches!(
        client.request(
            calc_request(),
            Duration::from_secs(1),
            &Cancellation::default()
        ),
        Err(Error::Closed)
    ));
    Ok(())
}

#[test]
fn in_flight_cancellation_kills_actual_python() -> TestResult {
    let Some((mut client, pid)) = start("hang")? else {
        return Ok(());
    };
    let token = Cancellation::default();
    let other = token.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(40));
        other.cancel();
    });
    let result = client.request(calc_request(), Duration::from_secs(10), &token);
    canceller.join().map_err(|_| "취소 스레드 panic")?;
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(exited(pid));
    Ok(())
}

#[test]
fn blocked_write_obeys_timeout() -> TestResult {
    let Some((mut client, pid)) = start("no-read")? else {
        return Ok(());
    };
    let mut req = calc_request();
    req["input"] = json!({"large": "a".repeat(1024 * 1024)});
    assert!(matches!(
        client.request(req, Duration::from_millis(40), &Cancellation::default()),
        Err(Error::Timeout)
    ));
    assert!(exited(pid));
    Ok(())
}

#[test]
fn broken_responses_close_session_with_an_error_value() -> TestResult {
    // (방식, 기대하는 오류 종류) — 깨진 JSON·끊긴 줄·EOF·request_id 불일치·type 불일치·보조의 protocol_error
    for mode in [
        "bad-id",
        "bad-type",
        "malformed",
        "partial",
        "protocol-error",
    ] {
        let Some((mut client, pid)) = start(mode)? else {
            return Ok(());
        };
        let result = client.request(
            calc_request(),
            Duration::from_secs(10),
            &Cancellation::default(),
        );
        assert!(
            matches!(result, Err(Error::Protocol(_))),
            "{mode}: {result:?}"
        );
        assert!(exited(pid), "{mode}");
        assert!(client.is_closed(), "{mode}");
    }
    let Some((mut client, pid)) = start("eof")? else {
        return Ok(());
    };
    let result = client.request(
        calc_request(),
        Duration::from_secs(10),
        &Cancellation::default(),
    );
    assert!(matches!(result, Err(Error::Closed)), "{result:?}");
    assert!(exited(pid));
    Ok(())
}

#[test]
fn request_id_mismatch_message_names_the_cause() -> TestResult {
    let Some((mut client, _)) = start("bad-id")? else {
        return Ok(());
    };
    let result = client.request(
        calc_request(),
        Duration::from_secs(10),
        &Cancellation::default(),
    );
    assert!(
        matches!(&result, Err(Error::Protocol(m)) if m.contains("request_id")),
        "{result:?}"
    );
    Ok(())
}

#[test]
fn drop_kills_actual_python_and_restart_works() -> TestResult {
    let Some((client, pid)) = start("normal")? else {
        return Ok(());
    };
    drop(client);
    assert!(exited(pid));
    let Some((mut next, next_pid)) = start("normal")? else {
        return Ok(());
    };
    let reply = next.request(
        calc_request(),
        Duration::from_secs(10),
        &Cancellation::default(),
    )?;
    assert_eq!(reply["json"], "{}");
    next.terminate()?;
    assert!(exited(next_pid));
    Ok(())
}

#[test]
fn bad_requests_are_refused_before_sending_and_keep_the_session() -> TestResult {
    let Some((mut client, _)) = start("normal")? else {
        return Ok(());
    };
    let result = client.request(
        json!({"type": "shell", "request_id": 1}),
        Duration::from_secs(1),
        &Cancellation::default(),
    );
    assert!(matches!(result, Err(Error::Protocol(_))));
    let result = client.request(
        json!({"type": "calc", "id": 1}),
        Duration::from_secs(1),
        &Cancellation::default(),
    );
    assert!(matches!(result, Err(Error::Protocol(_)))); // request_id 없음
    assert!(!client.is_closed()); // 보내기 전 거절이라 세션은 그대로
    assert_eq!(
        client.request(
            calc_request(),
            Duration::from_secs(10),
            &Cancellation::default()
        )?["json"],
        "{}"
    );
    Ok(())
}
