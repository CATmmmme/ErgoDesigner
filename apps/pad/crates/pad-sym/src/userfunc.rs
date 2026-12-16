//! Python 사용자 함수 보조(`py-userfunc`, W9-2 UF1)의 클라이언트 — `py_call("파일.py", "함수", 인자…)` 가 부르는 넷째 보조(design-plan 45행·X21).
//! 기호(`py-sympy`)와 **다른 프로세스**다: 사용자 함수가 멈춰 시간 초과로 프로세스를 끄더라도 기호 계산은 함께 죽지 않는다. 전송은 기호 보조와 같은 `Link`(한 줄 JSON·`request_id`)를 쓴다.
//! 호출은 한 번에 하나(보조는 요청 한 건씩 처리한다). 시간 초과·취소·응답 상한 초과·보조가 죽음은 프로세스 트리를 끄고, 다음 호출이 새로 띄운다 — **같은 호출을 다시 보내지 않는다**(사용자 코드를 두 번 실행하지 않는다).
//! 이 클라이언트도 사용자 코드를 가두지 않는다. 막는 것은 호출하는 쪽의 신뢰 규칙 하나뿐이다(신뢰하지 않은 문서에서는 이 서비스를 만들지도, 부르지도 않는다).
use crate::{
    Error,
    link::{Link, flag},
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// 호출 한 건의 시간 상한 `[AI 제안]` — 기호 보조(10 s `[사용자 2026-11-03]`)와 같은 값. 시간이 길면 프로세스를 끄고 다음 호출이 다시 띄운다.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// init(파이썬 시작) 여유 `[AI 제안]` — 기호 보조(60 s)와 같다. 이 보조는 SymPy 를 가져오지 않아 보통 한 자리 ms 에서 끝난다.
const INIT_TIMEOUT: Duration = Duration::from_secs(60);
/// 문서 닫힘 알림(`forget`) 응답 상한 `[AI 제안]` — 놀고 있는 보조는 수 ms 안에 답한다. 2 s 면 느린 PC 에도 넉넉하고, 넘으면 보조를 끈다(호출을 막지 않는다).
const FORGET_TIMEOUT: Duration = Duration::from_secs(2);
/// 응답 한 줄 상한 `[AI 제안]` — 정상 응답은 100 바이트 안팎이다. 64 KiB 면 오류 문장(400 글자 상한)에 넉넉하고 사용자 코드가 응답 통로로 거대한 글을 흘려도 메모리가 부풀지 않는다.
pub const MAX_REPLY_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug)]
pub struct UserFuncConfig {
    pub python: PathBuf,
    pub script: PathBuf,
    pub timeout: Duration,
}

impl UserFuncConfig {
    /// 설치본 `sympy-runtime/`(scripts/build_sympy_runtime.py 산출: `python.exe` + `py/*.py`) — 기호 보조와 같은 파이썬을 쓰고 보조 파일만 다르다.
    pub fn from_runtime(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self { python: dir.join("python.exe"), script: dir.join("py").join("userfunc_sidecar.py"), timeout: CALL_TIMEOUT }
    }
}

/// 호출 한 건. 인자는 호출하는 쪽이 이미 유한한 수로 걸렀다(보조가 다시 본다).
pub struct Call<'a> {
    /// 문서 번호 — 보조가 모듈(전역 상태)을 문서마다 따로 두는 열쇠. 같은 문서는 늘 같은 값이어야 한다(0 = 문서 없음).
    pub scope: u64,
    pub path: &'a str,
    pub fingerprint: u64,
    pub source: &'a str,
    pub function: &'a str,
    pub args: &'a [f64],
}

/// 호출 실패: 오류 값의 code 와 사람이 읽을 문장.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallError {
    pub code: String,
    pub message: String,
}

impl CallError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.into(), message: message.into() }
    }
}

pub struct UserFuncService {
    cfg: UserFuncConfig,
    link: Option<Link>,
    next_no: u64,
    cancel: Arc<AtomicBool>,
    spawns: u32,
}

impl UserFuncService {
    pub fn new(cfg: UserFuncConfig) -> Self {
        Self { cfg, link: None, next_no: 1, cancel: flag(), spawns: 0 }
    }

    /// 앱의 '계산 중지'가 켜는 깃발. 켜면 진행 중 호출은 프로세스를 끄고 `cancelled` 로 끝난다(깃발은 그때 내려간다).
    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// 지금 떠 있는 보조의 PID.
    pub fn pid(&self) -> Option<u32> {
        self.link.as_ref().map(Link::pid)
    }

    /// 보조를 띄운 횟수(재시작 포함).
    pub fn spawns(&self) -> u32 {
        self.spawns
    }

    fn number(&mut self) -> u64 {
        self.next_no += 1;
        self.next_no
    }

    fn ensure_link(&mut self) -> Result<&mut Link, CallError> {
        if self.link.is_none() {
            let unavailable = |why: String| CallError::new("unsupported", format!("Python 사용자 함수 보조를 띄우지 못했습니다: {why}"));
            let mut link = Link::spawn(&self.cfg.python, &self.cfg.script, MAX_REPLY_BYTES, true).map_err(|e| unavailable(e.to_string()))?;
            self.spawns += 1;
            let no = self.number();
            let ready = link.request(&json!({"type": "init", "request_id": no}), "ready", INIT_TIMEOUT, &self.cancel).map_err(|e| match e {
                Error::Cancelled => CallError::new("cancelled", "계산이 취소되었습니다"),
                other => unavailable(other.to_string()),
            })?;
            if ready["sidecar"] != "py-userfunc" || !ready["commands"].as_array().is_some_and(|c| c.iter().any(|x| x == "call")) {
                return Err(unavailable("보조가 call 명령을 받지 않음".into()));
            }
            self.link = Some(link);
        }
        self.link.as_mut().ok_or_else(|| CallError::new("py_protocol", "보조 세션이 없습니다"))
    }

    /// 닫힌 문서(scope)의 모듈을 버리라고 보조에 알린다 — 보조가 안 떠 있으면 아무것도 안 한다(이 일로 띄우지 않는다). 실패하면 보조가 꺼지고 다음 호출이 새로 띄운다(캐시도 새로 시작).
    pub fn forget(&mut self, scope: u64) {
        let no = self.number();
        let Some(link) = self.link.as_mut() else { return };
        match link.request(&json!({"type": "forget", "id": no, "request_id": no, "scope": scope}), "forgotten", FORGET_TIMEOUT, &flag()) {
            Err(e) if !matches!(e, Error::Rejected(_)) => self.link = None, // request 가 이미 프로세스 트리를 끈 뒤
            _ => {}
        }
    }

    /// 호출 한 건. 성공은 유한한 실수.
    pub fn call(&mut self, call: &Call<'_>) -> Result<f64, CallError> {
        let no = self.number();
        let cancel = self.cancel.clone();
        let timeout = self.cfg.timeout;
        let request = json!({
            "type": "call", "id": no, "request_id": no, "scope": call.scope, "path": call.path, "fingerprint": call.fingerprint, "source": call.source,
            "func": call.function, "args": call.args, "timeout_ms": u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX).max(1),
        });
        let link = self.ensure_link()?;
        let result = link.request(&request, "call_result", timeout, &cancel);
        if matches!(&result, Err(e) if !matches!(e, Error::Rejected(_))) {
            self.link = None; // request 가 이미 프로세스 트리를 끈 뒤 — 다음 호출이 새로 띄운다
        }
        match result {
            Ok(reply) => reply_value(&reply),
            Err(Error::Timeout) => Err(CallError::new("timeout", format!("함수가 {} 초 안에 끝나지 않아 보조를 껐습니다 — 다음 호출 때 다시 띄웁니다", timeout.as_secs()))),
            Err(Error::Cancelled) => {
                self.cancel.store(false, Ordering::SeqCst);
                Err(CallError::new("cancelled", "계산이 취소되었습니다"))
            }
            Err(Error::Closed) => Err(CallError::new("py_helper_closed", "보조 프로세스가 끝났습니다(함수가 프로세스를 끝냈거나 죽었습니다) — 다음 호출 때 다시 띄웁니다")),
            Err(e) => Err(CallError::new("py_protocol", e.to_string())),
        }
    }
}

/// 보조가 오류 code 로 낸 글이 이 형이 아니면 일반 오류로 본다(code 는 오류 값의 이름표다).
fn code_of(text: &str) -> &str {
    if text.starts_with("py_") && text.len() <= 32 && text.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') { text } else { "py_error" }
}

fn reply_value(reply: &Value) -> Result<f64, CallError> {
    match reply["ok"].as_bool() {
        Some(true) => reply["value"].as_f64().filter(|x| x.is_finite()).ok_or_else(|| CallError::new("py_bad_result", "함수의 결과가 유한한 수가 아닙니다")),
        Some(false) => Err(CallError::new(code_of(reply["code"].as_str().unwrap_or("")), reply["message"].as_str().unwrap_or("사용자 함수가 실패했습니다"))),
        None => Err(CallError::new("py_protocol", "응답에 ok 가 없습니다")),
    }
}

#[cfg(test)]
mod tests {
    use super::{code_of, reply_value};
    use serde_json::json;

    #[test]
    fn edge_reply_codes_are_sanitized_and_values_must_be_finite() {
        assert_eq!(code_of("py_error"), "py_error");
        for bad in ["", "unsupported", "py_Error", "py_error\n", &"py_".repeat(20)] {
            assert_eq!(code_of(bad), "py_error", "{bad}");
        }
        assert_eq!(reply_value(&json!({"ok": true, "value": 2.5})), Ok(2.5));
        assert_eq!(reply_value(&json!({"ok": true, "value": "2"})).map_err(|e| e.code), Err("py_bad_result".to_owned()));
        assert_eq!(reply_value(&json!({"ok": false, "code": "py_no_function", "message": "없음"})).map_err(|e| (e.code, e.message)), Err(("py_no_function".to_owned(), "없음".to_owned())));
        assert_eq!(reply_value(&json!({})).map_err(|e| e.code), Err("py_protocol".to_owned()));
    }
}
