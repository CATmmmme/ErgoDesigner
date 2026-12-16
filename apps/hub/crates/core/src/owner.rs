//! 저장 위치 소유 표시 — 설정 저장 위치는 한 사람 전용(사용자 결정 2026-09-29).
//! 원본: drawbom/core/owner.py (paths 의 저장 위치 판정이 쓴다).
//!
//! 사용자가 고른 저장 폴더에 `.drawbom_owner.json` 을 남긴다:
//! `{"format": 1, "user": <Windows 사용자 이름 해시>, "pc": <PC 이름 해시>, "first_used": "2026-09-29T10:20:30"}`
//!
//! - 이름은 그대로 적지 않고 해시(sha256, 앞에 "drawbom|" 를 붙이고 소문자)로만 적는다 — 파이썬 판과 같은 값.
//! - 다른 사용자의 표시가 있는 폴더는 쓰지 않는다. 같은 사용자의 다른 PC 는 허용하고 알리기만 한다.
//! - 기본 자리(%APPDATA%\ErgoHub)는 Windows 가 사용자마다 나누므로 표시를 쓰지 않는다.

use std::fs;
use std::io;
use std::path::Path;

use chrono::Local;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::settings;

pub const OWNER_FILE: &str = ".drawbom_owner.json";
pub const FORMAT: i64 = 1;

/// `check` 의 결과 — 원본의 문자열 "none"·"mine"·"mine_other_pc"·"other".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    None,
    Mine,
    MineOtherPc,
    Other,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::None => "none",
            Status::Mine => "mine",
            Status::MineOtherPc => "mine_other_pc",
            Status::Other => "other",
        }
    }

    /// 원본 `STATUS_TEXT`.
    pub fn text(self) -> &'static str {
        match self {
            Status::None | Status::Mine => "",
            Status::MineOtherPc => "같은 사용자가 다른 PC 에서 쓰던 폴더입니다(허용 — 두 PC 를 동시에 켜 두면 설정이 덮어써질 수 있습니다).",
            Status::Other => "다른 사용자가 쓰는 폴더라 고를 수 없습니다(저장 위치는 한 사람 전용).",
        }
    }
}

/// 이름 해시 — sha256("drawbom|" + 앞뒤 공백 뗀 소문자 이름) 16진수(원본 `_h`).
pub fn hash_name(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(format!("drawbom|{}", s.trim().to_lowercase()).as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// Windows 사용자 이름(`USERNAME`). 없으면 `LOGNAME`·`USER`(리눅스 시험용), 그래도 없으면 "".
pub fn user_name() -> String {
    env_nonempty("USERNAME")
        .or_else(|| env_nonempty("LOGNAME"))
        .or_else(|| env_nonempty("USER"))
        .unwrap_or_default()
}

/// PC 이름(`COMPUTERNAME`). 없으면 `HOSTNAME`·`/proc/sys/kernel/hostname`(리눅스 시험용), 그래도 없으면 "".
pub fn pc_name() -> String {
    env_nonempty("COMPUTERNAME")
        .or_else(|| env_nonempty("HOSTNAME"))
        .or_else(|| fs::read_to_string("/proc/sys/kernel/hostname").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()))
        .unwrap_or_default()
}

/// 이 사용자·PC 의 해시 `(user, pc)`.
pub fn me() -> (String, String) {
    (hash_name(&user_name()), hash_name(&pc_name()))
}

/// 폴더의 소유 표시(없거나 깨졌거나 `user` 가 글자가 아니면 None).
pub fn read(folder: &Path) -> Option<Value> {
    let text = fs::read_to_string(folder.join(OWNER_FILE)).ok()?;
    let raw: Value = serde_json::from_str(&text).ok()?;
    match raw.get("user") {
        Some(Value::String(_)) => Some(raw),
        _ => None,
    }
}

pub fn check(folder: &Path) -> Status {
    check_as(folder, &me())
}

fn check_as(folder: &Path, me: &(String, String)) -> Status {
    let Some(o) = read(folder) else { return Status::None };
    if o.get("user").and_then(Value::as_str) != Some(me.0.as_str()) {
        return Status::Other;
    }
    if o.get("pc").and_then(Value::as_str) == Some(me.1.as_str()) {
        Status::Mine
    } else {
        Status::MineOtherPc
    }
}

/// 표시가 없으면 이 사용자로 남긴다(있으면 그대로 — 처음 쓴 시각 유지). 남겼으면 true.
/// 다른 사용자 것이면 PermissionDenied.
pub fn claim(folder: &Path) -> io::Result<bool> {
    let st = check(folder);
    if st == Status::Other {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("다른 사용자가 쓰는 폴더입니다: {}", folder.display())));
    }
    if st != Status::None {
        return Ok(false);
    }
    fs::create_dir_all(folder)?;
    let (user, pc) = me();
    let data = json!({"format": FORMAT, "user": user, "pc": pc,
                      "first_used": Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()});
    let tmp = folder.join(format!("{OWNER_FILE}.tmp"));
    fs::write(&tmp, settings::dumps(&data) + "\n")?;
    fs::rename(&tmp, folder.join(OWNER_FILE))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::EnvGuard;

    // 원본에 owner 전용 시험 파일은 없다(test_drawbom_v040_stage2.py 의 저장 위치 시험이 쓴다) — 값은 원본 `_h` 로 뽑았다.
    #[test]
    fn hash_matches_python() {
        // python3 -c "import hashlib;print(hashlib.sha256(b'drawbom|alice').hexdigest())"
        assert_eq!(hash_name("  Alice "), "88ab859c8ac3ffc86e9224c7f8fe50bdac25e13e8ca31c7bf66be3ceb3d1f0cd");
    }

    #[test]
    fn claim_then_check() {
        let _g = EnvGuard::new(&[("USERNAME", Some("가짜사용자")), ("COMPUTERNAME", Some("PC-A"))]);
        let td = tempfile::tempdir().unwrap();
        let d = td.path().join("저장소");
        assert_eq!(check(&d), Status::None);
        assert!(claim(&d).unwrap());
        assert_eq!(check(&d), Status::Mine);
        assert!(!claim(&d).unwrap(), "이미 있으면 그대로");
        std::env::set_var("COMPUTERNAME", "PC-B");
        assert_eq!(check(&d), Status::MineOtherPc);
        std::env::set_var("USERNAME", "다른사람");
        assert_eq!(check(&d), Status::Other);
        let e = claim(&d).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
        // 파일은 지어낸 이름이 해시로만 들어 있다
        let text = fs::read_to_string(d.join(OWNER_FILE)).unwrap();
        assert!(!text.contains("가짜사용자") && !text.contains("PC-A"));
        assert!(text.ends_with("}\n") && text.contains("\"format\": 1"));
    }

    #[test]
    fn broken_or_foreign_shape_is_none() {
        let td = tempfile::tempdir().unwrap();
        fs::write(td.path().join(OWNER_FILE), "{broken").unwrap();
        assert_eq!(check(td.path()), Status::None);
        fs::write(td.path().join(OWNER_FILE), r#"{"user": 5}"#).unwrap();
        assert_eq!(check(td.path()), Status::None);
    }
}
