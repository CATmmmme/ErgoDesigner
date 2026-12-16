//! 작업 종류 '저장 형식 바꾸기': AutoCAD 콘솔로 열어 R2000(파일 머리 AC1015)으로 다시 저장한다 — 원본 `dwgedit/saveas.py`.
//!
//! 작업 종류의 모양(pipeline 이 부르는 것)은 [`super::rulekinds::Kind`] — name·columns·fingerprint·info·judge·script·check.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use serde_json::{Map, Value};

use super::acad::{beside, Env};
use super::rulekinds::{Check, Plan};

/// 파일 머리 6글자 → 판 이름 (AutoCAD 판별 DWG 형식)
pub const FORMATS: [(&str, &str); 13] = [
    ("AC1002", "R2.5"),
    ("AC1003", "R2.6"),
    ("AC1004", "R9"),
    ("AC1006", "R10"),
    ("AC1009", "R11/R12"),
    ("AC1012", "R13"),
    ("AC1014", "R14"),
    ("AC1015", "R2000"),
    ("AC1018", "R2004"),
    ("AC1021", "R2007"),
    ("AC1024", "R2010"),
    ("AC1027", "R2013"),
    ("AC1032", "R2018"),
];
/// R2000 고정 [사용자 2026-11-16]
pub const TARGET: &str = "AC1015";

/// 파일 머리 6글자(ascii 글자가 아닌 바이트는 ? — 엑셀에 못 넣는 제어 문자도). 못 읽으면 `파일을 읽지 못했습니다: …`.
pub fn head_of(path: &Path) -> Result<String, String> {
    let mut buf = [0u8; 6];
    let n = File::open(path).and_then(|mut f| f.read(&mut buf)).map_err(|e| format!("파일을 읽지 못했습니다: {e}"))?;
    Ok(buf[..n].iter().map(|&b| if (32..127).contains(&b) { b as char } else { '?' }).collect())
}

/// 'AC1032' → 'R2018 (AC1032)'. 표에 없는 AC 머리는 '알 수 없는 판 (…)'. DWG 가 아니면 오류.
pub fn format_name(head: &str) -> Result<String, String> {
    if !head.starts_with("AC") {
        return Err(format!("DWG 파일이 아닙니다(파일 머리 '{head}')"));
    }
    Ok(match FORMATS.iter().find(|(h, _)| *h == head) {
        Some((h, n)) => format!("{n} ({h})"),
        None => format!("알 수 없는 판 ({head})"),
    })
}

fn cols(pairs: &[(&str, &str)]) -> Map<String, Value> {
    pairs.iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect()
}

pub fn judge(path: &Path) -> Result<Plan, String> {
    let head = head_of(path)?;
    let fmt = format_name(&head)?;
    if head == TARGET {
        return Ok(Plan { todo: false, why: "이미 R2000 — 그대로 복사".into(), vals: cols(&[("원래 형식", &fmt), ("바꾼 형식", "")]), show: None, expect: None });
    }
    Ok(Plan { todo: true, why: format!("{fmt} → R2000"), vals: cols(&[("원래 형식", &fmt), ("바꾼 형식", "")]), show: None, expect: None })
}

pub fn script(out_name: &str) -> Vec<String> {
    vec![format!("(command \"_.SAVEAS\" \"2000\" {})", beside(out_name))]
}

/// 머리가 AC1015 가 아니면 오류. 머리는 맞는데 cadbridge 가 못 읽으면 '확인 필요'.
pub fn check(env: &dyn Env, path: &Path, work: &Path) -> Result<Check, String> {
    let head = head_of(path)?;
    if head != TARGET {
        let got = format_name(&head).unwrap_or_else(|_| format!("'{head}'"));
        return Err(format!("저장한 파일이 R2000 이 아닙니다: {got}"));
    }
    let got = cols(&[("바꾼 형식", &format_name(&head)?)]);
    let mut c = Check { why: String::new(), vals: got, human: None, fixed: None, unknown: None, same: false };
    match env.readable(path, work) {
        None => {
            c.why = "결과 파일 머리 AC1015 확인(읽기 확인 안 함 — 변환기 cadbridge.exe 없음)".into();
            c.unknown = Some("변환기 cadbridge.exe 없음".into());
        }
        Some(fail) if !fail.is_empty() => {
            c.why = "결과 파일 머리 AC1015 확인".into();
            c.human = Some(format!("cadbridge 로 읽지 못했습니다: {fail}"));
        }
        Some(_) => c.why = "결과 파일 머리 AC1015·cadbridge 읽기 확인".into(),
    }
    Ok(c)
}
