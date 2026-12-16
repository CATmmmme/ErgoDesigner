//! 기존 업데이트(파이썬 판 `drawbom/core/update.py`)와의 계약 — 설계도 3절 2·3.
//!
//! 교체 스크립트가 새 exe 를 띄운 뒤 60초 안에 `%LOCALAPPDATA%\ErgoHub\update\started.json` 이 없으면(또는 그 `stamp` 가 자기
//! stamp 와 다르면) 업데이트를 되돌린다. 그래서 새 판은 첫 화면을 그린 뒤 [`write_started`] 로 '정상 시작' 표식을 남긴다.
//! 교체 스크립트가 남긴 결과(`last_result.json`)는 다음 실행 때 한 번만 알린다([`read_result`]·[`mark_result_reported`]).
//! 원본: `update.py` 72–76·112–118줄(이름·자리), 795–815줄(결과 읽기), 817–850줄(`write_started`·`read_started`),
//! 교체 스크립트 쪽 읽기는 538–555줄(`Started`).

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::settings::atomic_write_text as write_atomic;

/// 프로그램 내부 이름 — 표식·update.json 의 `app` 값(원본 `appinfo.DRAWBOM`, 기존 표지와 묶여 그대로 — 설계도 3.2절).
/// 폴더 이름이 아니다: 업데이트 자리는 허브 전용 `%LOCALAPPDATA%\ErgoHub\update`(R0688 — 옛 `…\DrawBOM\update` 는 DrawBOM 의 것이라 읽지도 쓰지도 않는다)
pub const APP: &str = "DrawBOM";
pub const STARTED_NAME: &str = "started.json";
pub const STARTED_KIND: &str = "drawbom-started";
pub const RESULT_NAME: &str = "last_result.json";
pub const LOG_NAME: &str = "update.log";
/// 시험용 — 풀기·로그 자리 강제(원본 `ENV_UPDATE_DIR`)
pub const ENV_UPDATE_DIR: &str = "ERGOHUB_UPDATE_DIR";
/// `0` 이면 표식을 안 남긴다 — 원본 `update_ui.start_mark_enabled`(`scripts/update_smoke.py` 의 '멈춘 새 판' 흉내)
pub const ENV_START_MARK: &str = "ERGOHUB_SMOKE_START_MARK";
/// 교체 스크립트가 표식을 기다리는 상한(초)
pub const MARK_WAIT_SEC: u64 = 60;

/// 업데이트 풀기·결과·표식 자리 — `ERGOHUB_UPDATE_DIR` > `%LOCALAPPDATA%\ErgoHub\update` > `~/.cache/ErgoHub/update`. 만들지 않는다.
pub fn update_root_from(env: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    let get = |k: &str| env(k).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if let Some(p) = get(ENV_UPDATE_DIR) {
        return PathBuf::from(p);
    }
    crate::paths::local_root_from(env).join("update")
}

pub fn update_root() -> PathBuf {
    update_root_from(&|k| std::env::var(k).ok())
}
pub fn started_path() -> PathBuf {
    update_root().join(STARTED_NAME)
}
pub fn result_path() -> PathBuf {
    update_root().join(RESULT_NAME)
}
pub fn log_path() -> PathBuf {
    update_root().join(LOG_NAME)
}

/// 표식을 남기는 실행인가 — 시연판은 업데이트 대상이 아니고, `ERGOHUB_SMOKE_START_MARK=0` 이면 안 남긴다
pub fn start_mark_enabled(portable: bool, env: &dyn Fn(&str) -> Option<String>) -> bool {
    !portable && env(ENV_START_MARK).is_none_or(|v| v.trim() != "0")
}

fn read_json(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok() // utf-8-sig — 윈도 PowerShell 이 BOM 을 붙일 수 있다
}

/// '정상 시작' 표식을 원자적으로 쓰고 쓴 값을 돌려준다(원본 `write_started`). `stamp` 는 교체 스크립트가 새 판을 띄우기 전에 쓴
/// 결과 파일(`result_file`)에서 가져온다(없거나 깨졌으면 ""). 쓰기 실패는 `io::Error`.
pub fn write_started(version: &str, path: &Path, result_file: &Path, pid: u32, now: &str) -> io::Result<Value> {
    write_started_as(APP, version, path, result_file, pid, now)
}

/// [`write_started`] 의 `app`(표식에 적는 프로그램 이름)을 고른 꼴 — 허브가 아닌 프로그램(ErgoDesigner 통합 앱, R0714)이 같은 교체 스크립트·표식을 쓴다. 표식을 읽는 쪽은 `kind` 와 `stamp` 만 본다.
pub fn write_started_as(app: &str, version: &str, path: &Path, result_file: &Path, pid: u32, now: &str) -> io::Result<Value> {
    let stamp = read_json(result_file).and_then(|r| r.get("stamp").and_then(stamp_text)).unwrap_or_default();
    let data = json!({"kind": STARTED_KIND, "app": app, "version": version, "stamp": stamp, "time": now, "pid": pid});
    write_atomic(path, &serde_json::to_string_pretty(&data).expect("Value 는 JSON"))?;
    Ok(data)
}

/// 파이썬 `str(res.get("stamp") or "")` — 문자열·숫자만 글자로
fn stamp_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) if n.as_f64().is_some_and(|f| f != 0.0) => Some(n.to_string()),
        _ => None,
    }
}

/// 지금 로컬 시각(초 단위, 파이썬 `isoformat(timespec="seconds")` 와 같은 꼴)
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// 이 실행이 쓰는 자리·시각으로 표식을 쓴다
pub fn write_started_now(version: &str) -> io::Result<Value> {
    write_started(version, &started_path(), &result_path(), std::process::id(), &now_iso())
}

/// '정상 시작' 표식(없거나 깨졌거나 종류가 다르면 None)
pub fn read_started(path: &Path) -> Option<Value> {
    read_json(path).filter(|d| d.get("kind").and_then(Value::as_str) == Some(STARTED_KIND))
}

/// 교체 스크립트가 남긴 마지막 결과(아직 안 알린 것만). 없거나 알렸으면 None.
pub fn read_result(path: &Path) -> Option<Value> {
    let data = read_json(path)?;
    let obj = data.as_object()?;
    if obj.get("reported").is_some_and(|v| match v {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }) {
        return None;
    }
    Some(data)
}

/// 알렸다고 표시(결과 파일에 `reported: true` 를 더해 되쓴다). 읽거나 쓰지 못하면 조용히 둔다(원본과 같게).
pub fn mark_result_reported(path: &Path) {
    let Some(mut data) = read_json(path) else { return };
    let Some(obj) = data.as_object_mut() else { return };
    obj.insert("reported".to_string(), Value::Bool(true));
    let _ = write_atomic(path, &serde_json::to_string_pretty(&data).expect("Value 는 JSON"));
}

/// 업데이트 로그 끝 `n` 줄(없으면 "")
pub fn log_tail(path: &Path, n: usize) -> String {
    let Ok(text) = std::fs::read_to_string(path) else { return String::new() };
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// 결과를 화면에 알리는 글(원본 `update_ui.after_update_check`): 성공 → "업데이트 완료: x → y"(되돌리기면 "이전 판으로 되돌렸습니다: x → y"),
/// 실패 → 원인과 로그 끝부분. 돌려주는 값 = (성공인가, 글).
pub fn result_notice(res: &Value, current_version: &str, log: &Path) -> (bool, String) {
    let get = |k: &str| res.get(k).and_then(Value::as_str).unwrap_or("");
    let rollback = get("mode") == "rollback";
    let from = if get("from").is_empty() { "?" } else { get("from") };
    let to = if rollback {
        if get("to").is_empty() { "이전 판" } else { get("to") }
    } else if get("to").is_empty() {
        "?"
    } else {
        get("to")
    };
    if get("status") == "ok" {
        let head = if rollback { "이전 판으로 되돌렸습니다" } else { "업데이트 완료" };
        return (true, format!("{head}: {from} → {to}"));
    }
    let tail = log_tail(log, 8);
    let head = if rollback { "이전 판으로 되돌리지 못했습니다" } else { "업데이트하지 못했습니다" };
    let mut text = format!("{head}({from} → {to}).\n\n{}\n\n지금 실행 중인 버전: {current_version}\n로그: {}", get("message"), log.display());
    if !tail.is_empty() {
        text.push_str("\n\n");
        text.push_str(&tail);
    }
    (false, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("drawbom_mark_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn started_takes_stamp_from_result_and_is_readable() {
        let d = temp_dir("started");
        let (res, mark) = (d.join(RESULT_NAME), d.join("sub").join(STARTED_NAME));
        // 교체 스크립트(PowerShell)는 BOM 없는 UTF-8 이지만 BOM 이 붙어도 읽는다
        std::fs::write(&res, "\u{feff}{\"status\": \"pending\", \"stamp\": \"20261122-130501\", \"from\": \"1.43.2\", \"to\": \"2.0.0\"}").unwrap();
        let data = write_started("2.0.0", &mark, &res, 4242, "2026-11-22T13:05:09").unwrap();
        let back = read_started(&mark).unwrap();
        assert_eq!(back, data);
        for (k, v) in [("kind", json!("drawbom-started")), ("app", json!("DrawBOM")), ("version", json!("2.0.0")),
                       ("stamp", json!("20261122-130501")), ("time", json!("2026-11-22T13:05:09")), ("pid", json!(4242))] {
            assert_eq!(back[k], v, "{k}");
        }
        assert!(!mark.with_file_name("started.json.tmp").exists()); // 임시 파일이 남지 않는다
        // 결과 파일이 없거나 깨졌으면 stamp 는 ""
        let none = write_started("2.0.0", &mark, &d.join("없음.json"), 1, "t").unwrap();
        assert_eq!(none["stamp"], json!(""));
        std::fs::write(&res, "깨짐").unwrap();
        assert_eq!(write_started("2.0.0", &mark, &res, 1, "t").unwrap()["stamp"], json!(""));
        // 종류가 다른 표식은 읽지 않는다
        std::fs::write(&mark, "{\"kind\": \"다름\"}").unwrap();
        assert!(read_started(&mark).is_none());
    }

    #[test]
    fn result_is_reported_once() {
        let d = temp_dir("result");
        let res = d.join(RESULT_NAME);
        assert!(read_result(&res).is_none()); // 없음
        std::fs::write(&res, "{\"status\": \"ok\", \"mode\": \"update\", \"from\": \"1.43.2\", \"to\": \"2.0.0\", \"stamp\": \"s1\"}").unwrap();
        let r = read_result(&res).unwrap();
        assert_eq!(result_notice(&r, "2.0.0", &d.join(LOG_NAME)), (true, "업데이트 완료: 1.43.2 → 2.0.0".to_string()));
        mark_result_reported(&res);
        assert!(read_result(&res).is_none()); // 한 번만
        let kept = read_json(&res).unwrap();
        assert_eq!((kept["reported"].clone(), kept["stamp"].clone()), (json!(true), json!("s1"))); // 다른 값은 그대로
    }

    #[test]
    fn notice_texts() {
        let d = temp_dir("notice");
        let log = d.join(LOG_NAME);
        let ok_rb = json!({"status": "ok", "mode": "rollback", "from": "2.0.0", "to": ""});
        assert_eq!(result_notice(&ok_rb, "1.43.2", &log), (true, "이전 판으로 되돌렸습니다: 2.0.0 → 이전 판".to_string()));
        std::fs::write(&log, (1..=12).map(|i| format!("줄{i}")).collect::<Vec<_>>().join("\n")).unwrap();
        let fail = json!({"status": "failed", "from": "1.43.2", "to": "2.0.0", "message": "표식이 없어 되돌림"});
        let (ok, text) = result_notice(&fail, "1.43.2", &log);
        assert!(!ok);
        assert!(text.starts_with("업데이트하지 못했습니다(1.43.2 → 2.0.0).\n\n표식이 없어 되돌림\n\n지금 실행 중인 버전: 1.43.2\n로그: "));
        assert!(text.ends_with("줄5\n줄6\n줄7\n줄8\n줄9\n줄10\n줄11\n줄12"));
        assert!(!text.contains("줄4"));
    }

    #[test]
    fn paths_and_switches() {
        let env = |pairs: Vec<(&'static str, &'static str)>| move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        assert_eq!(update_root_from(&env(vec![("ERGOHUB_UPDATE_DIR", "/u"), ("LOCALAPPDATA", "/l")])), PathBuf::from("/u"));
        assert_eq!(update_root_from(&env(vec![("DRAWBOM_UPDATE_DIR", "/u"), ("LOCALAPPDATA", "/l")])), PathBuf::from("/l/ErgoHub/update")); // 옛 이름은 읽지 않는다(R0688)
        assert_eq!(update_root_from(&env(vec![("LOCALAPPDATA", "/l")])), PathBuf::from("/l/ErgoHub/update")); // 옛 /l/DrawBOM/update 는 DrawBOM 의 것
        assert_eq!(update_root_from(&env(vec![("HOME", "/h")])), PathBuf::from("/h/.cache/ErgoHub/update"));
        assert!(start_mark_enabled(false, &env(vec![])));
        assert!(!start_mark_enabled(true, &env(vec![]))); // 시연판은 표식 없음
        assert!(!start_mark_enabled(false, &env(vec![("ERGOHUB_SMOKE_START_MARK", "0")])));
        assert!(start_mark_enabled(false, &env(vec![("ERGOHUB_SMOKE_START_MARK", "1")])));
        assert_eq!(now_iso().len(), 19);
    }
}
