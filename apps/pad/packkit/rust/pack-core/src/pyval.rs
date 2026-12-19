//! JSON 값을 파이썬 값처럼 다루는 도우미 — 오류 문구의 `{v!r}`·`bool(v)`·정수/실수 크기 비교·`str.splitlines()`.
//! 입력 값은 어떤 JSON 이든 올 수 있고, 파이썬 어댑터는 그 값을 그대로 문구에 찍거나 비교하므로 같은 글자·같은 판정이 필요하다.

use std::cmp::Ordering;

use pycompat::json::Value;
use pycompat::{repr_float, repr_str};

use crate::util::E;

/// `type(v).__name__`.
pub fn type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Int(_) | Value::BigInt(_) => "int",
        Value::Float(_) => "float",
        Value::Str(_) | Value::Raw(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// `repr(v)`.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        Value::Int(i) => i.to_string(),
        Value::BigInt(s) => s.clone(),
        Value::Float(f) => repr_float(*f),
        Value::Str(s) => repr_str(s),
        Value::Raw(s) => s.to_string(),
        Value::Array(items) => format!("[{}]", items.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(items) => format!(
            "{{{}}}",
            items
                .iter()
                .map(|(k, x)| format!("{}: {}", repr_str(k), py_repr(x)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// `str(v)` — 글자는 그대로, 나머지는 `repr` 과 같다.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::Str(s) => s.clone(),
        other => py_repr(other),
    }
}

/// `bool(v)`.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(i) => *i != 0,
        Value::BigInt(_) => true,
        Value::Float(f) => *f != 0.0,
        Value::Str(s) => !s.is_empty(),
        Value::Raw(_) => true,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `isinstance(v, int)` — `bool` 도 `int` 의 하위 종류라 참이다.
pub fn is_int(v: &Value) -> bool {
    matches!(v, Value::Int(_) | Value::BigInt(_) | Value::Bool(_))
}

/// `isinstance(v, (int, float))` 이면서 `bool` 이 아닌 값.
pub fn is_plain_number(v: &Value) -> bool {
    matches!(v, Value::Int(_) | Value::BigInt(_) | Value::Float(_))
}

/// 정수 값(`bool` 포함)의 십진 글자와 부호 — 크기 비교용.
fn int_parts(v: &Value) -> Option<(bool, String)> {
    let s = match v {
        Value::Int(i) => i.to_string(),
        Value::BigInt(s) => s.clone(),
        Value::Bool(b) => u8::from(*b).to_string(),
        _ => return None,
    };
    Some(match s.strip_prefix('-') {
        Some(rest) => (true, rest.to_string()),
        None => (false, s),
    })
}

/// 정수끼리(`bool` 포함) 크기 비교. 정수가 아니면 `None`.
pub fn int_cmp(a: &Value, b: &Value) -> Option<Ordering> {
    let ((na, da), (nb, db)) = (int_parts(a)?, int_parts(b)?);
    let zero = |d: &str| d == "0";
    let (na, nb) = (na && !zero(&da), nb && !zero(&db));
    Some(match (na, nb) {
        (false, true) => Ordering::Greater,
        (true, false) => Ordering::Less,
        _ => {
            let mag = da.len().cmp(&db.len()).then_with(|| da.cmp(&db));
            if na { mag.reverse() } else { mag }
        }
    })
}

/// `format(v, "02d")` — 정수 값(`bool` 포함)의 십진 글자, 한 자리면 앞에 0.
pub fn int_02d(v: &Value) -> Option<String> {
    let (neg, d) = int_parts(v)?;
    let s = if neg { format!("-{d}") } else { d };
    Some(if s.len() < 2 { format!("0{s}") } else { s })
}

/// 정수(작은 것·큰 것)·실수를 실수 `f` 와 **정확히** 견준다(`bool` 은 받지 않는다). `NaN` 이 끼면 `None`.
pub fn cmp_number_f64(v: &Value, f: f64) -> Option<Ordering> {
    match v {
        Value::Float(x) => x.partial_cmp(&f),
        Value::Int(i) => pycompat::Num::Int(*i).compare(pycompat::Num::Float(f)),
        Value::BigInt(s) => {
            if f.is_nan() {
                return None;
            }
            let neg = s.starts_with('-');
            if f.is_infinite() {
                return Some(if f > 0.0 { Ordering::Less } else { Ordering::Greater });
            }
            let f_neg = f < 0.0;
            // 64비트를 넘는 정수는 0 이 아니고, 부호가 다르면 부호로 정해진다(f 가 0 이어도)
            if neg != f_neg && f != 0.0 || f == 0.0 {
                return Some(if neg { Ordering::Less } else { Ordering::Greater });
            }
            let digits = s.trim_start_matches('-');
            let int_part = format!("{:.0}", f.abs().trunc());
            let mag = digits
                .len()
                .cmp(&int_part.len())
                .then_with(|| digits.cmp(int_part.as_str()))
                .then_with(|| {
                    if f.abs().fract() > 0.0 {
                        Ordering::Less
                    } else {
                        Ordering::Equal
                    }
                });
            Some(if neg { mag.reverse() } else { mag })
        }
        _ => None,
    }
}

/// `str.splitlines()` — `\n`·`\r`·`\r\n`·`\v`·`\f`·`\x1c-\x1e`·`\x85`·` `·` ` 에서 나눈다(끝 줄바꿈 뒤 빈 줄은 없다).
pub fn splitlines(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(std::mem::take(&mut cur));
            }
            '\n' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn type_err(msg: String) -> E {
    E::Internal(format!("TypeError: {msg}"))
}

/// `list(v)` — 목록은 그대로, 글자는 글자별, 사전은 키. 그 밖은 `TypeError`.
pub fn py_iter(v: &Value) -> Result<Vec<Value>, E> {
    match v {
        Value::Array(a) => Ok(a.clone()),
        Value::Str(s) => Ok(s.chars().map(|c| Value::Str(c.to_string())).collect()),
        Value::Object(o) => Ok(o.iter().map(|(k, _)| Value::Str(k.clone())).collect()),
        other => Err(type_err(format!("'{}' object is not iterable", type_name(other)))),
    }
}

/// `len(v)`.
pub fn py_len(v: &Value) -> Result<usize, E> {
    match v {
        Value::Array(a) => Ok(a.len()),
        Value::Str(s) => Ok(s.chars().count()),
        Value::Object(o) => Ok(o.len()),
        other => Err(type_err(format!("object of type '{}' has no len()", type_name(other)))),
    }
}

/// `d.get(key)` — 사전이 아니면 `AttributeError`.
pub fn py_get<'a>(v: &'a Value, key: &str) -> Result<Option<&'a Value>, E> {
    match v {
        Value::Object(_) => Ok(v.get(key)),
        other => Err(E::Internal(format!(
            "AttributeError: '{}' object has no attribute 'get'",
            type_name(other)
        ))),
    }
}

/// `v[key]` (사전·목록·글자). 없으면 `KeyError`·`IndexError`, 종류가 안 맞으면 `TypeError`.
pub fn py_getitem(v: &Value, key: &Value) -> Result<Value, E> {
    match (v, key) {
        (Value::Object(_), Value::Str(k)) => v.get(k).cloned().ok_or_else(|| E::Key(k.clone())),
        (Value::Object(_), other) => match other {
            Value::Array(_) | Value::Object(_) => Err(type_err(format!("unhashable type: '{}'", type_name(other)))),
            _ => Err(E::Internal(format!("KeyError: {}", py_repr(other)))),
        },
        (Value::Array(_) | Value::Str(_), Value::Int(_) | Value::Bool(_)) => {
            let i = match key {
                Value::Int(i) => *i,
                Value::Bool(b) => i64::from(*b),
                _ => 0,
            };
            let (len, name) = match v {
                Value::Array(a) => (a.len() as i64, "list"),
                Value::Str(s) => (s.chars().count() as i64, "string"),
                _ => (0, ""),
            };
            let at = if i < 0 { i + len } else { i };
            if at < 0 || at >= len {
                return Err(E::Internal(format!("IndexError: {name} index out of range")));
            }
            Ok(match v {
                Value::Array(a) => a[at as usize].clone(),
                Value::Str(s) => Value::Str(s.chars().nth(at as usize).map(String::from).unwrap_or_default()),
                _ => Value::Null,
            })
        }
        (Value::Array(_) | Value::Str(_), _) => Err(type_err(format!(
            "{} indices must be integers or slices, not {}",
            if matches!(v, Value::Array(_)) { "list" } else { "string" },
            type_name(key)
        ))),
        (other, _) => Err(type_err(format!("'{}' object is not subscriptable", type_name(other)))),
    }
}

/// `v["key"]` 줄임.
pub fn py_item(v: &Value, key: &str) -> Result<Value, E> {
    py_getitem(v, &Value::Str(key.to_string()))
}

/// `"sep".join(items)` — 글자가 아닌 항목이 끼면 `TypeError`.
pub fn py_join(sep: &str, items: &[Value]) -> Result<String, E> {
    let mut out = String::new();
    for (n, it) in items.iter().enumerate() {
        match it {
            Value::Str(s) => {
                if n > 0 {
                    out.push_str(sep);
                }
                out.push_str(s);
            }
            other => {
                return Err(type_err(format!(
                    "sequence item {n}: expected str instance, {} found",
                    type_name(other)
                )));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repr_and_truthiness_follow_python() {
        let v = pycompat::json::loads(
            r#"{"a": [1, 2.5, "x'y", null, true], "b": {}, "c": 1e400}"#,
            pycompat::json::LoadOptions::default(),
        )
        .unwrap();
        assert_eq!(py_repr(&v), "{'a': [1, 2.5, \"x'y\", None, True], 'b': {}, 'c': inf}");
        assert!(!truthy(&Value::Float(0.0)) && !truthy(&Value::Str(String::new())) && truthy(&Value::Float(f64::NAN)));
        assert_eq!(type_name(&Value::BigInt("123456789012345678901".into())), "int");
    }

    #[test]
    fn big_integers_compare_exactly() {
        let big = Value::BigInt("9223372036854775808".into()); // 2^63
        assert_eq!(cmp_number_f64(&big, 9.223_372_036_854_776e18), Some(Ordering::Equal));
        assert_eq!(cmp_number_f64(&big, 1e19), Some(Ordering::Less));
        assert_eq!(
            cmp_number_f64(&Value::BigInt("-9223372036854775809".into()), -1e19),
            Some(Ordering::Greater)
        );
        assert_eq!(cmp_number_f64(&big, f64::INFINITY), Some(Ordering::Less));
        assert_eq!(cmp_number_f64(&big, 360.0), Some(Ordering::Greater));
        assert_eq!(cmp_number_f64(&Value::Int(5), 5.5), Some(Ordering::Less));
        assert_eq!(int_cmp(&Value::Bool(true), &Value::Int(1)), Some(Ordering::Equal));
        assert_eq!(
            int_cmp(&Value::Int(-3), &Value::BigInt("-9223372036854775809".into())),
            Some(Ordering::Greater)
        );
        assert_eq!(int_02d(&Value::Int(7)).as_deref(), Some("07"));
        assert_eq!(int_02d(&Value::Int(-7)).as_deref(), Some("-7"));
        assert_eq!(int_02d(&Value::Bool(true)).as_deref(), Some("01"));
    }

    #[test]
    fn splitlines_matches_python() {
        assert_eq!(splitlines("a\nb\r\nc\rd\u{2028}e\n"), vec!["a", "b", "c", "d", "e"]);
        assert_eq!(splitlines(""), Vec::<String>::new());
        assert_eq!(splitlines("\n\nx"), vec!["", "", "x"]);
    }
}
