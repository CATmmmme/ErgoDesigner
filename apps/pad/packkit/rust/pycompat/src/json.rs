//! 파이썬 `json.loads` / `json.dumps(ensure_ascii=False, allow_nan=False)` 와 같은 읽기·쓰기.
//!
//! 엔진이 응답 글자를 `json.dumps(..., ensure_ascii=False, allow_nan=False)` 로 만들고 입력을 `json.loads` 로 읽으므로
//! 같은 글자 모양이 필요하다. 차이가 나기 쉬운 곳: 객체 키 순서(삽입 순서, 중복 키는 값만 갈아 끼우고 자리는 처음 것), 정수/실수 구분(`1` 과 `1.0`),
//! 실수 글자(`repr`), `, `·`: ` 구분자, 비ASCII 는 그대로, 제어 문자 이스케이프(`\u00XX` 소문자 16진).
//! 오류 문구는 CPython 3.14 `JSONDecodeError` 와 같다(`Expecting value: line 1 column 1 (char 0)` …).
//!
//! 파이썬과 다른 점(`PyErrorKind::Unsupported` 로 드러난다): 외톨이 대리쌍 `"\ud800"`(Rust 문자열에 담을 수 없다).

use crate::error::{PyError, PyResult};
use crate::floatfmt::repr_float;

/// JSON 값. 객체는 삽입 순서를 지킨다.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// 64비트에 들어가는 정수.
    Int(i64),
    /// 64비트를 넘는 정수(파이썬은 임의 정밀도). 십진 글자 그대로.
    BigInt(String),
    Float(f64),
    Str(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
    /// 이미 `dumps` 로 찍어 둔 JSON 조각. 같은 값을 여러 번 싣는 곳(출처 목록)에서 복제·서식 비용을 한 번으로 줄인다.
    /// 읽기 쪽(`loads`)은 만들지 않고, `dumps` 는 글자를 그대로 낸다 — 담는 쪽이 올바른 JSON 임을 보장한다.
    Raw(std::sync::Arc<str>),
}

impl Value {
    pub fn str(s: impl Into<String>) -> Value {
        Value::Str(s.into())
    }
    pub fn object(pairs: Vec<(&str, Value)>) -> Value {
        Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }
    /// 객체에서 키로 찾는다(객체가 아니면 `None`).
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }
    /// `float(x)` — 정수·실수를 실수로(큰 정수가 `f64` 를 넘으면 `OverflowError`). 그 밖은 `None`.
    pub fn to_f64(&self) -> Option<PyResult<f64>> {
        match self {
            Value::Int(i) => Some(Ok(*i as f64)),
            Value::Float(f) => Some(Ok(*f)),
            Value::BigInt(s) => {
                let f: f64 = s.parse().unwrap_or(f64::INFINITY);
                Some(if f.is_infinite() {
                    Err(PyError::overflow("int too large to convert to float"))
                } else {
                    Ok(f)
                })
            }
            _ => None,
        }
    }
    /// 객체의 키 자리에 값을 넣는다(있으면 값만 바꾸고 자리는 그대로 — 파이썬 `dict[k] = v`).
    pub fn set(&mut self, key: &str, value: Value) {
        if let Value::Object(items) = self {
            if let Some(slot) = items.iter_mut().find(|(k, _)| k == key) {
                slot.1 = value;
            } else {
                items.push((key.to_string(), value));
            }
        }
    }
}

// ---------------------------------------------------------------- 읽기

/// 외톨이 대리쌍을 대신하는 글자(U+10FFFF, 비문자). `LoadOptions::lone_surrogate` 에 넣어 쓴다.
pub const LONE_SURROGATE: char = '\u{10FFFF}';

/// `json.loads` 옵션. `reject_constants` 는 `parse_constant` 가 `ValueError` 를 내는 sidecar 와 같다.
#[derive(Debug, Clone, Copy, Default)]
pub struct LoadOptions {
    pub reject_constants: bool,
    /// 읽을 수 있는 가장 깊은 중첩(넘으면 `RecursionError`). 파이썬은 약 5만 8천 겹까지 읽지만 Rust 쪽은 재귀라 스택이 버티는 만큼만 받는다(`None` 은 제한 없음).
    pub max_depth: Option<usize>,
    /// 파이썬 `int()` 의 글자 수 상한(`sys.int_info.default_max_str_digits` = 4300) — 넘는 정수 글자는 `ValueError`.
    pub max_int_digits: Option<usize>,
    /// 외톨이 대리쌍 `"\ud800"` 을 이 글자 하나로 읽는다(Rust 문자열에 대리쌍을 담을 수 없다). `None` 이면 `Unsupported`.
    /// shortcut: 진짜 그 글자와 구별되지 않는다 — 부르는 쪽이 드문 글자(비문자)를 골라 '인코딩 못 하는 글자' 로만 쓴다.
    pub lone_surrogate: Option<char>,
}

struct Reader<'a> {
    text: &'a str,
    bytes: &'a [u8],
    opts: LoadOptions,
    depth: std::cell::Cell<usize>,
}

/// `json.loads(text)`. 오류는 `ValueError`(JSONDecodeError 는 ValueError 의 하위 종류) 문구 그대로.
pub fn loads(text: &str, opts: LoadOptions) -> PyResult<Value> {
    let r = Reader {
        text,
        bytes: text.as_bytes(),
        opts,
        depth: std::cell::Cell::new(0),
    };
    let start = r.skip_ws(0);
    let (value, end) = r.value(start)?;
    let end2 = r.skip_ws(end);
    if end2 != r.bytes.len() {
        return Err(r.err("Extra data", end2));
    }
    Ok(value)
}

impl Reader<'_> {
    fn skip_ws(&self, mut i: usize) -> usize {
        while i < self.bytes.len() && matches!(self.bytes[i], b' ' | b'\t' | b'\n' | b'\r') {
            i += 1;
        }
        i
    }

    /// `JSONDecodeError` 문구: `msg: line L column C (char N)` (N 은 글자(code point) 위치).
    fn err(&self, msg: &str, byte_pos: usize) -> PyError {
        let prefix = &self.text[..byte_pos.min(self.text.len())];
        let pos = prefix.chars().count();
        let lineno = prefix.matches('\n').count() + 1;
        let colno = match prefix.rfind('\n') {
            Some(nl) => prefix[nl + 1..].chars().count() + 1,
            None => pos + 1,
        };
        PyError::value(format!("{msg}: line {lineno} column {colno} (char {pos})"))
    }

    fn value(&self, i: usize) -> PyResult<(Value, usize)> {
        let Some(&c) = self.bytes.get(i) else {
            return Err(self.err("Expecting value", i));
        };
        match c {
            b'"' => self.string(i + 1).map(|(s, e)| (Value::Str(s), e)),
            b'{' => self.nested(|| self.object(i)),
            b'[' => self.nested(|| self.array(i)),
            b'n' if self.bytes[i..].starts_with(b"null") => Ok((Value::Null, i + 4)),
            b't' if self.bytes[i..].starts_with(b"true") => Ok((Value::Bool(true), i + 4)),
            b'f' if self.bytes[i..].starts_with(b"false") => Ok((Value::Bool(false), i + 5)),
            b'N' if self.bytes[i..].starts_with(b"NaN") => self.constant("NaN", f64::NAN, i + 3),
            b'I' if self.bytes[i..].starts_with(b"Infinity") => self.constant("Infinity", f64::INFINITY, i + 8),
            b'-' if self.bytes[i..].starts_with(b"-Infinity") => self.constant("-Infinity", f64::NEG_INFINITY, i + 9),
            _ => self.number(i),
        }
    }

    /// 중첩 깊이를 세며 읽는다.
    fn nested(&self, f: impl FnOnce() -> PyResult<(Value, usize)>) -> PyResult<(Value, usize)> {
        let d = self.depth.get() + 1;
        if self.opts.max_depth.is_some_and(|m| d > m) {
            return Err(PyError::recursion(
                "maximum recursion depth exceeded while decoding a JSON document",
            ));
        }
        self.depth.set(d);
        let r = f();
        self.depth.set(d - 1);
        r
    }

    fn constant(&self, name: &str, v: f64, end: usize) -> PyResult<(Value, usize)> {
        if self.opts.reject_constants {
            return Err(PyError::value(format!("JSON 에 없는 값입니다: {name}")));
        }
        Ok((Value::Float(v), end))
    }

    /// `(-?(?:0|[1-9]\d*))(\.\d+)?([eE][-+]?\d+)?` — 맞는 게 없으면 `Expecting value`.
    fn number(&self, start: usize) -> PyResult<(Value, usize)> {
        let b = self.bytes;
        let mut i = start;
        if b.get(i) == Some(&b'-') {
            i += 1;
        }
        match b.get(i) {
            Some(b'0') => i += 1,
            Some(b'1'..=b'9') => {
                while b.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
            }
            _ => return Err(self.err("Expecting value", start)),
        }
        let int_end = i;
        let mut is_float = false;
        if b.get(i) == Some(&b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
            i += 1;
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            is_float = true;
        }
        if matches!(b.get(i), Some(b'e' | b'E')) {
            let mut j = i + 1;
            if matches!(b.get(j), Some(b'+' | b'-')) {
                j += 1;
            }
            if b.get(j).is_some_and(u8::is_ascii_digit) {
                while b.get(j).is_some_and(u8::is_ascii_digit) {
                    j += 1;
                }
                i = j;
                is_float = true;
            }
        }
        let token = &self.text[start..i];
        if is_float {
            return Ok((Value::Float(token.parse().unwrap_or(f64::NAN)), i));
        }
        debug_assert_eq!(int_end, i);
        if let Some(max) = self.opts.max_int_digits {
            let digits = token.trim_start_matches('-').len();
            if digits > max {
                return Err(PyError::value(format!(
                    "Exceeds the limit ({max} digits) for integer string conversion: value has {digits} digits; use sys.set_int_max_str_digits() to increase the limit"
                )));
            }
        }
        Ok((
            token
                .parse::<i64>()
                .map_or_else(|_| Value::BigInt(token.to_string()), Value::Int),
            i,
        ))
    }

    /// 여는 따옴표 다음(`i`)부터. 닫는 따옴표 다음 위치를 함께 돌려준다.
    fn string(&self, mut i: usize) -> PyResult<(String, usize)> {
        let begin = i - 1;
        let mut out = String::new();
        loop {
            let run_start = i;
            while i < self.bytes.len() && !matches!(self.bytes[i], b'"' | b'\\') && self.bytes[i] >= 0x20 {
                i += 1;
            }
            out.push_str(&self.text[run_start..i]);
            let Some(&c) = self.bytes.get(i) else {
                return Err(self.err("Unterminated string starting at", begin));
            };
            match c {
                b'"' => return Ok((out, i + 1)),
                b'\\' => {
                    let Some(&esc) = self.bytes.get(i + 1) else {
                        return Err(self.err("Unterminated string starting at", begin));
                    };
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let (ch, next) = self.unicode_escape(i)?;
                            out.push(ch);
                            i = next;
                            continue;
                        }
                        _ => return Err(self.err("Invalid \\escape", i)),
                    }
                    i += 2;
                }
                _ => return Err(self.err("Invalid control character at", i)),
            }
        }
    }

    fn hex4(&self, at: usize, backslash: usize) -> PyResult<u32> {
        let slice = self.bytes.get(at..at + 4).filter(|s| s.iter().all(u8::is_ascii_hexdigit));
        match slice {
            Some(s) => Ok(u32::from_str_radix(std::str::from_utf8(s).unwrap_or("0"), 16).unwrap_or(0)),
            None => Err(self.err("Invalid \\uXXXX escape", backslash + 1)),
        }
    }

    /// `i` 는 역슬래시 자리. 글자와 다음 위치.
    fn unicode_escape(&self, i: usize) -> PyResult<(char, usize)> {
        let hi = self.hex4(i + 2, i)?;
        if (0xD800..0xDC00).contains(&hi) && self.bytes[i + 6..].starts_with(b"\\u") {
            let lo = self.hex4(i + 8, i + 6)?;
            if (0xDC00..0xE000).contains(&lo) {
                let cp = 0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00);
                return Ok((char::from_u32(cp).unwrap_or('\u{fffd}'), i + 12));
            }
        }
        match char::from_u32(hi).or(self.opts.lone_surrogate) {
            Some(c) => Ok((c, i + 6)),
            None => Err(PyError::unsupported("외톨이 대리쌍(\\ud800 꼴)은 Rust 문자열에 담을 수 없다")),
        }
    }

    fn array(&self, open: usize) -> PyResult<(Value, usize)> {
        let mut i = self.skip_ws(open + 1);
        let mut items = Vec::new();
        if self.bytes.get(i) == Some(&b']') {
            return Ok((Value::Array(items), i + 1));
        }
        loop {
            let (v, end) = self.value(i)?;
            items.push(v);
            i = self.skip_ws(end);
            match self.bytes.get(i) {
                Some(b']') => return Ok((Value::Array(items), i + 1)),
                Some(b',') => {
                    let comma = i;
                    i = self.skip_ws(i + 1);
                    if self.bytes.get(i) == Some(&b']') {
                        return Err(self.err("Illegal trailing comma before end of array", comma));
                    }
                }
                _ => return Err(self.err("Expecting ',' delimiter", i)),
            }
        }
    }

    fn object(&self, open: usize) -> PyResult<(Value, usize)> {
        let mut i = self.skip_ws(open + 1);
        let mut items: Vec<(String, Value)> = Vec::new();
        if self.bytes.get(i) == Some(&b'}') {
            return Ok((Value::Object(items), i + 1));
        }
        loop {
            if self.bytes.get(i) != Some(&b'"') {
                return Err(self.err("Expecting property name enclosed in double quotes", i));
            }
            let (key, after_key) = self.string(i + 1)?;
            i = self.skip_ws(after_key);
            if self.bytes.get(i) != Some(&b':') {
                return Err(self.err("Expecting ':' delimiter", i));
            }
            i = self.skip_ws(i + 1);
            let (v, end) = self.value(i)?;
            match items.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = v,
                None => items.push((key, v)),
            }
            i = self.skip_ws(end);
            match self.bytes.get(i) {
                Some(b'}') => return Ok((Value::Object(items), i + 1)),
                Some(b',') => {
                    let comma = i;
                    i = self.skip_ws(i + 1);
                    if self.bytes.get(i) == Some(&b'}') {
                        return Err(self.err("Illegal trailing comma before end of object", comma));
                    }
                }
                _ => return Err(self.err("Expecting ',' delimiter", i)),
            }
        }
    }
}

// ---------------------------------------------------------------- 쓰기

/// `json.dumps(v, ensure_ascii=False, allow_nan=False)`. 유한하지 않은 실수는 `ValueError`.
pub fn dumps(v: &Value) -> PyResult<String> {
    let mut out = String::new();
    write_value(&mut out, v)?;
    Ok(out)
}

/// `json.dumps(v, ensure_ascii=False, allow_nan=False, indent=indent)` — 한 줄에 하나씩, 빈 목록·객체는 `[]`·`{}`.
pub fn dumps_indent(v: &Value, indent: usize) -> PyResult<String> {
    let mut out = String::new();
    write_indented(&mut out, v, indent, 0)?;
    Ok(out)
}

fn write_indented(out: &mut String, v: &Value, indent: usize, level: usize) -> PyResult<()> {
    let pad = |out: &mut String, n: usize| {
        out.push('\n');
        out.extend(core::iter::repeat_n(' ', indent * n));
    };
    match v {
        Value::Array(items) if !items.is_empty() => {
            out.push('[');
            for (n, item) in items.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                pad(out, level + 1);
                write_indented(out, item, indent, level + 1)?;
            }
            pad(out, level);
            out.push(']');
        }
        Value::Object(items) if !items.is_empty() => {
            out.push('{');
            for (n, (k, item)) in items.iter().enumerate() {
                if n > 0 {
                    out.push(',');
                }
                pad(out, level + 1);
                write_str(out, k);
                out.push_str(": ");
                write_indented(out, item, indent, level + 1)?;
            }
            pad(out, level);
            out.push('}');
        }
        other => write_value(out, other)?,
    }
    Ok(())
}

fn write_value(out: &mut String, v: &Value) -> PyResult<()> {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Int(i) => out.push_str(&i.to_string()),
        Value::BigInt(s) => out.push_str(s),
        Value::Float(f) => {
            if !f.is_finite() {
                return Err(PyError::value(format!(
                    "Out of range float values are not JSON compliant: {}",
                    repr_float(*f)
                )));
            }
            out.push_str(&repr_float(*f));
        }
        Value::Str(s) => write_str(out, s),
        Value::Raw(s) => out.push_str(s),
        Value::Array(items) => {
            out.push('[');
            for (n, item) in items.iter().enumerate() {
                if n > 0 {
                    out.push_str(", ");
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        Value::Object(items) => {
            out.push('{');
            for (n, (k, item)) in items.iter().enumerate() {
                if n > 0 {
                    out.push_str(", ");
                }
                write_str(out, k);
                out.push_str(": ");
                write_value(out, item)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// `json.encoder.encode_basestring`(ensure_ascii=False): `"`·`\`·`\n`·`\r`·`\t`·`\b`·`\f` 와 나머지 제어 문자만 이스케이프한다.
pub fn write_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(s: &str) -> PyResult<Value> {
        loads(s, LoadOptions::default())
    }
    fn msg(s: &str) -> String {
        load(s).unwrap_err().to_string()
    }

    #[test]
    fn indent_one_matches_python() {
        let v = load(r#"{"a": [1, {"b": []}, {}], "c": "한", "d": 1.5}"#).unwrap();
        assert_eq!(
            dumps_indent(&v, 1).unwrap(),
            "{\n \"a\": [\n  1,\n  {\n   \"b\": []\n  },\n  {}\n ],\n \"c\": \"한\",\n \"d\": 1.5\n}"
        );
    }

    #[test]
    fn round_trip_shapes() {
        let v = load(r#"{"b": 1, "a": 1.0, "c": [true, null, "한글\n\u0001"], "b": 2}"#).unwrap();
        assert_eq!(dumps(&v).unwrap(), r#"{"b": 2, "a": 1.0, "c": [true, null, "한글\n\u0001"]}"#);
        assert_eq!(
            dumps(&load("[1e16, 1e-5, 0.1, -0, 12345678901234567890]").unwrap()).unwrap(),
            "[1e+16, 1e-05, 0.1, 0, 12345678901234567890]"
        );
    }

    #[test]
    fn error_messages_match_cpython() {
        assert_eq!(msg(""), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(
            msg(r#"{"a":1,}"#),
            "Illegal trailing comma before end of object: line 1 column 7 (char 6)"
        );
        assert_eq!(
            msg("[1,]"),
            "Illegal trailing comma before end of array: line 1 column 3 (char 2)"
        );
        assert_eq!(msg(r#"{"a" 1}"#), "Expecting ':' delimiter: line 1 column 6 (char 5)");
        assert_eq!(msg(r#"{"a":1 "b":2}"#), "Expecting ',' delimiter: line 1 column 8 (char 7)");
        assert_eq!(msg("\"abc"), "Unterminated string starting at: line 1 column 1 (char 0)");
        assert_eq!(msg("\"a\nb\""), "Invalid control character at: line 1 column 3 (char 2)");
        assert_eq!(msg("\"a\\qb\""), "Invalid \\escape: line 1 column 3 (char 2)");
        assert_eq!(msg("\"\\u12\""), "Invalid \\uXXXX escape: line 1 column 3 (char 2)");
        assert_eq!(msg(r#"{"a":1} x"#), "Extra data: line 1 column 9 (char 8)");
        assert_eq!(
            msg("{1:2}"),
            "Expecting property name enclosed in double quotes: line 1 column 2 (char 1)"
        );
        assert_eq!(msg("["), "Expecting value: line 1 column 2 (char 1)");
        assert_eq!(msg("01"), "Extra data: line 1 column 2 (char 1)");
        assert_eq!(msg("1."), "Extra data: line 1 column 2 (char 1)");
        assert_eq!(msg("한 x"), "Expecting value: line 1 column 1 (char 0)");
        assert_eq!(msg("[\"한\" x]"), "Expecting ',' delimiter: line 1 column 6 (char 5)");
    }

    #[test]
    fn constants_and_big_ints() {
        assert!(matches!(load("NaN").unwrap(), Value::Float(f) if f.is_nan()));
        let strict = loads(
            "NaN",
            LoadOptions {
                reject_constants: true,
                ..LoadOptions::default()
            },
        )
        .unwrap_err();
        assert_eq!(strict.to_string(), "JSON 에 없는 값입니다: NaN");
        assert_eq!(
            load("123456789012345678901234567890").unwrap(),
            Value::BigInt("123456789012345678901234567890".into())
        );
        assert_eq!(
            dumps(&Value::Float(f64::INFINITY)).unwrap_err().to_string(),
            "Out of range float values are not JSON compliant: inf"
        );
        assert_eq!(load(r#""\ud83d\ude00""#).unwrap(), Value::Str("😀".into()));
        assert_eq!(load(r#""\ud800""#).unwrap_err().class_name(), "Unsupported");
    }

    #[test]
    fn raw_fragment_dumps_like_the_value_it_was_made_from() {
        let v = Value::object(vec![
            (
                "a",
                Value::Array(vec![Value::Int(1), Value::Float(0.1), Value::str("한\n\"x"), Value::Null]),
            ),
            ("b", Value::Float(1e22)),
        ]);
        let raw = Value::Raw(dumps(&v).unwrap().into());
        let wrap = |x: Value| Value::object(vec![("k", x), ("n", Value::Int(2))]);
        assert_eq!(dumps(&wrap(raw)).unwrap(), dumps(&wrap(v)).unwrap());
    }

    #[test]
    fn load_limits_depth_int_digits_and_lone_surrogate() {
        let deep = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
        let capped = LoadOptions {
            max_depth: Some(10),
            ..LoadOptions::default()
        };
        assert!(loads(&deep(10), capped).is_ok());
        assert_eq!(loads(&deep(11), capped).unwrap_err().class_name(), "RecursionError");

        let digits = LoadOptions {
            max_int_digits: Some(4300),
            ..LoadOptions::default()
        };
        assert!(loads(&"9".repeat(4300), digits).is_ok());
        let e = loads(&"9".repeat(4301), digits).unwrap_err();
        assert_eq!(e.class_name(), "ValueError");
        assert!(e.to_string().starts_with("Exceeds the limit (4300 digits)"), "{e}");

        let lone = LoadOptions {
            lone_surrogate: Some(LONE_SURROGATE),
            ..LoadOptions::default()
        };
        assert_eq!(loads(r#""\ud800""#, lone).unwrap(), Value::Str(LONE_SURROGATE.to_string()));
    }
}
