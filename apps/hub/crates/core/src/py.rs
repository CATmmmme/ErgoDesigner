//! 파이썬 값 규칙 도우미 — 설정·자료 JSON 을 원본 파이썬 판과 같은 뜻으로 읽는다.
//! 합친 것은 `truthy`(`bool(v)`)와 `py_repr` 뿐이다. `py_str`·`norm`·오류 글용 `py_repr`(dwg_edit/todo) 는 모듈마다 뜻이 달라 합치지 않았다.

use serde_json::Value;

/// 파이썬 `bool(v)` — 숫자는 0 이 아니면 참(`as_f64()` 가 None 인 거대·과대 숫자(`arbitrary_precision`)도 0 이 아니라 참).
pub(crate) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_none_or(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// 파이썬 `repr` 에 가까운 글 — 손으로 고친 이상한 값(리스트·사전)을 글자로 바꿀 때만.
pub(crate) fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => {
            let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
            let mut out = String::from(q);
            for c in s.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c == q => {
                        out.push('\\');
                        out.push(c);
                    }
                    c => out.push(c),
                }
            }
            out.push(q);
            out
        }
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py_repr(&Value::String(k.clone())), py_repr(v))).collect::<Vec<_>>().join(", ")),
    }
}
