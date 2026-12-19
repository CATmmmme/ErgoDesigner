//! 파이썬 원본 계산기의 `error_result`·`calc`·`run_json` 을 옮긴 Rust 판 뼈대.
//! 도구 계산은 클로저로 받는다 — 어떤 실패도 오류 결과로, 결과는 `json.dumps(ensure_ascii=False, allow_nan=False)` 글자로.

use pycompat::json::{self, LoadOptions, Value};

use crate::util::Fail;

/// `{"ok": false, "error": {"code", "message"}, "tool"}`.
pub fn error_result(tool: &str, code: &str, message: &str) -> Value {
    Value::object(vec![
        ("ok", Value::Bool(false)),
        (
            "error",
            Value::object(vec![("code", Value::str(code)), ("message", Value::str(message))]),
        ),
        ("tool", Value::str(tool)),
    ])
}

/// `bridge.calc` 의 예외 처리 — 입력 오류는 정해진 코드·문구로, 그 밖의 예외는 `internal` 로.
pub fn calc_result(tool: &str, out: Result<Value, Fail>) -> Value {
    match out {
        Ok(v) => v,
        Err(Fail::Input { code, message }) => error_result(tool, code, &message),
        Err(Fail::Raise(e)) => error_result(tool, "internal", &format!("계산 중 예기치 않은 오류: {}", e.class_text())),
    }
}

/// `bridge.run_json(tool, input_json)` — 글자 입력 → 글자 결과. `calc` 는 읽은 입력 값으로 결과 값을 만든다.
pub fn run_json(tool: &str, input_json: &str, calc: impl FnOnce(&Value) -> Value) -> String {
    let inp = if input_json.is_empty() {
        Ok(Value::Object(Vec::new()))
    } else {
        json::loads(input_json, LoadOptions::default())
    };
    let result = match inp {
        Ok(v) => calc(&v),
        Err(e) => error_result(tool, "invalid_input", &format!("입력 JSON 을 읽지 못했습니다: {}", e.message)),
    };
    match json::dumps(&result) {
        Ok(s) => s,
        Err(e) => json::dumps(&error_result(
            tool,
            "internal",
            &format!("결과에 유한하지 않은 숫자가 있습니다: {}", e.message),
        ))
        .unwrap_or_default(),
    }
}

/// 자료가 다 올라오기 전의 호출.
pub fn not_ready(tool: &str) -> String {
    json::dumps(&error_result(tool, "internal", "카탈로그가 아직 올라오지 않았습니다.")).unwrap_or_default()
}
