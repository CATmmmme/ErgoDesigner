//! 파일 입출력 — 원본 core/todo.py 의 `dumps`·`_read_bytes`·`write_json_if_changed`·`update_json`·`write_if_changed`.
//! 저장은 `indent=2, ensure_ascii=False, sort_keys=True` + 끝 줄바꿈, 임시 파일 + 바꿔 끼우기, **바이트가 같으면 쓰지 않는다**.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;

use super::{Obj, Res};
use crate::settings;

/// 키를 문자 순서로 정렬한 사본(`sort_keys=True`)
pub fn sort_value(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            Value::Object(keys.into_iter().map(|k| (k.clone(), sort_value(&m[k]))).collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(sort_value).collect()),
        other => other.clone(),
    }
}

/// 원본 `dumps` — 들여쓰기 2·한글 그대로·키 정렬·끝 줄바꿈
pub fn dumps(v: &Value) -> String {
    let mut s = serde_json::to_string_pretty(&sort_value(v)).unwrap_or_else(|_| "null".to_string());
    s.push('\n');
    s
}

/// 파이썬 `==` 처럼 숫자는 값으로 견준다(1000 == 1000.0). 객체는 키 집합·값이 같으면 같다(순서 무관).
pub fn jeq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_i64(), y.as_i64()) {
            (Some(p), Some(q)) => p == q,
            _ => x.as_f64() == y.as_f64(),
        },
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| jeq(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| jeq(v, w))),
        // 파이썬에서 True == 1 이지만 이 자료에는 없다 — 종류가 다르면 다르다
        _ => a == b,
    }
}

pub fn obj_eq(a: &Obj, b: &Obj) -> bool {
    a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| jeq(v, w)))
}

/// 원본 `_without` — 키 하나를 뺀 사본
pub fn without(d: &Obj, key: &str) -> Obj {
    d.iter().filter(|(k, _)| k.as_str() != key).map(|(k, v)| (k.clone(), v.clone())).collect()
}

/// 파일 바이트, 없으면 None — 다른 창이 바꿔 끼우는 순간의 접근 거부는 잠깐 다시 읽는다. 그래도 못 읽으면: 저장 경로(`strict` 또는 그 파일의
/// 잠금 안 — 읽고-고쳐-쓰기)는 오류로 저장을 멈추고(없는 파일로 보고 덮어쓰지 않게), 잠금 밖 화면 표시용 읽기는 None.
pub fn read_bytes(path: &Path, strict: bool) -> io::Result<Option<Vec<u8>>> {
    match settings::read_bytes_retry(path, None) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => {
            if strict || settings::holds_lock(path) {
                Err(e)
            } else {
                Ok(None)
            }
        }
    }
}

/// 읽은 바이트 → JSON(`utf-8-sig` — 머리 BOM 은 버린다). 깨졌으면 None
pub fn parse_json(raw: &[u8]) -> Option<Value> {
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(raw);
    serde_json::from_slice(raw).ok()
}

/// 파일 → JSON. 없으면 `Ok(None)`, 있는데 깨졌으면 `Ok(Some(Err(())))`… 대신 [`ReadJson`] 으로 구분한다.
pub enum ReadJson {
    Missing,
    Broken,
    Ok(Value),
}

pub fn read_json(path: &Path) -> io::Result<ReadJson> {
    Ok(match read_bytes(path, false)? {
        None => ReadJson::Missing,
        Some(b) => parse_json(&b).map(ReadJson::Ok).unwrap_or(ReadJson::Broken),
    })
}

/// `data` 가 디스크와 같으면 쓰지 않는다. 임시 파일 + 바꿔 끼우기. 실제로 썼으면 true. 부르는 쪽이 `settings::locked` 안이어야 한다.
pub fn write_if_changed(path: &Path, data: &[u8]) -> io::Result<bool> {
    if read_bytes(path, true)?.as_deref() == Some(data) {
        return Ok(false);
    }
    let text = String::from_utf8_lossy(data).into_owned();
    settings::atomic_write_text(path, &text)?;
    Ok(true)
}

/// `obj` 를 저장하되, 디스크 파일이 **읽은 내용으로 이미 같으면 쓰지 않는다**(BOM·키 순서·들여쓰기가 달라도 그대로 둔다).
/// 다르면 BOM 없이 정해진 모양으로 쓴다. 파일이 있는데 못 읽으면 오류(쓰지 않음).
pub fn write_json_if_changed(path: &Path, obj: &Value) -> io::Result<bool> {
    if let Some(raw) = read_bytes(path, true)? {
        if parse_json(&raw).is_some_and(|d| jeq(&d, obj)) {
            return Ok(false);
        }
    }
    write_if_changed(path, dumps(obj).as_bytes())
}

/// 잠금 안에서 디스크의 **최신** JSON(없거나 깨졌으면 None)으로 `f(최신) -> 쓸 값` 을 불러 [`write_json_if_changed`] 한다(1.25.0).
/// `on_broken(원본 bytes)`: 깨진 파일을 덮어쓰기 전에 부른다(보존 — 오류면 쓰지 않음). 실제로 썼으면 true.
pub type OnBroken<'a> = Option<&'a dyn Fn(&[u8]) -> Res<()>>;

pub fn update_json(path: &Path, f: impl FnOnce(Option<Value>) -> Value, on_broken: OnBroken) -> Res<bool> {
    let _lock = settings::locked(Some(path), None)?;
    let raw = read_bytes(path, true)?;
    let mut old = None;
    if let Some(raw) = raw {
        match parse_json(&raw) {
            Some(v) => old = Some(v),
            None => {
                if let Some(cb) = on_broken {
                    cb(&raw)?;
                }
            }
        }
    }
    Ok(write_json_if_changed(path, &f(old))?)
}

pub fn lock(path: &Path) -> Res<settings::SettingsLock> {
    Ok(settings::locked(Some(path), None)?)
}

pub fn mtime_size(path: &Path) -> Option<(u128, u64)> {
    let m = fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some((t, m.len()))
}
