//! AutoCAD 콘솔(accoreconsole, 화면 없는 AutoCAD)로 스크립트 돌리기 — 원본 `dwgedit/acad.py`(로고갈이 acad.py 에서 옮김).
//!
//! 한글 경로: .scr 안에는 경로를 쓰지 않는다. 저장 위치는 콘솔이 연 도면의 폴더(DWGPREFIX)에 ascii 파일 이름을
//! 붙여 AutoCAD 안에서 만든다([`beside`]). 한글이 든 경로는 명령줄(/i·/s)에만 간다.
//!
//! 리눅스에는 AutoCAD 도 cadbridge 도 없다 — 콘솔 실행·도면 읽기는 [`Env`] 뒤에 숨겨 시험은 가짜로 돈다.
//! 원본과 다른 점: 콘솔의 표준 오류를 표준 출력에 합치지 않고(`stderr=STDOUT`) 표준 출력 뒤에 이어 붙인다(콘솔은 표준 출력에만 쓴다).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

use crate::tools::bom_check::dwg::{self, Bridge, RunError, SystemBridge};

/// 콘솔 제한 시간(초) — 로고갈이 '콘솔_제한시간_초' 기본값
pub const TIMEOUT: u64 = 300;

#[derive(Debug, Clone, PartialEq)]
pub struct AutoCadError(pub String);

impl std::fmt::Display for AutoCadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AutoCadError {}

/// 도면 수정이 밖(AutoCAD·cadbridge)에 기대는 곳 — 시험은 가짜로 바꿔 끼운다. 원본 시험이 `read_drawing`·`readable`·`subprocess.run` 을 바꾸던 자리.
pub trait Env: Send + Sync {
    /// cadbridge `--format json` 결과(레이어 표·모형 공간 개체·블록). 못 읽으면 `cadbridge 로 읽지 못했습니다: …`.
    fn read_drawing(&self, path: &Path) -> Result<Value, String>;
    /// cadbridge 로 path 를 DXF 로 바꿔 본다. 읽히면 `Some("")`, 못 읽으면 `Some(실패 글)`, 변환기를 못 찾으면 `None`. 원본 `saveas.readable`.
    fn readable(&self, path: &Path, work: &Path) -> Option<String>;
    /// 설정에 적은 콘솔 경로(파일이 있을 때) → 설치된 가장 새 판. 없으면 None. 원본 `acad.console_path`.
    fn console_path(&self, configured: Option<&str>) -> Option<PathBuf>;
    /// 콘솔 명령을 돌려 (종료 코드, 출력 바이트)를 받는다. 원본 `subprocess.run(cmd, …)`.
    fn run(&self, cmd: &[String], timeout: Duration) -> Result<(i32, Vec<u8>), RunError>;
    /// 시험이 끼우는 자리(원본 시험이 `Pipeline._save_state` 를 바꾸던 곳) — n 번째 상태 저장 직전에 부른다. 오류를 돌려주면 그 저장이 실패한다.
    fn save_state_hook(&self, _nth: usize) -> Result<(), String> {
        Ok(())
    }
    /// 시험이 끼우는 자리(원본 시험이 `Pipeline._copy` 를 바꾸던 곳) — 원본을 작업 폴더로 복사한 직후에 부른다.
    fn after_copy(&self, _src: &Path) {}
}

/// 실제 환경 — cadbridge.exe·accoreconsole.exe.
pub struct SystemEnv;

impl Env for SystemEnv {
    fn read_drawing(&self, path: &Path) -> Result<Value, String> {
        let base = std::env::temp_dir();
        let tmp = dwg::mkdtemp("dwgedit_", &base).map_err(|e| format!("cadbridge 로 읽지 못했습니다: {e}"))?;
        let result = (|| -> Result<Value, String> {
            let (out, _) = dwg::convert(&SystemBridge, path, &tmp, "json").map_err(|e| e.to_string())?;
            let text = fs::read_to_string(out).map_err(|e| e.to_string())?;
            serde_json::from_str(&text).map_err(|e| e.to_string())
        })();
        let _ = fs::remove_dir_all(&tmp);
        result.map_err(|e| format!("cadbridge 로 읽지 못했습니다: {e}"))
    }

    fn readable(&self, path: &Path, work: &Path) -> Option<String> {
        SystemBridge.exe().ok()?;
        match dwg::convert(&SystemBridge, path, work, "dxf") {
            Err(e) => {
                let s = e.to_string();
                Some(if s.is_empty() { "읽기 실패".to_string() } else { s })
            }
            Ok((out, _)) => {
                if let Some(parent) = out.parent() {
                    let _ = fs::remove_dir_all(parent);
                }
                Some(String::new())
            }
        }
    }

    fn console_path(&self, configured: Option<&str>) -> Option<PathBuf> {
        console_path(configured)
    }

    fn run(&self, cmd: &[String], timeout: Duration) -> Result<(i32, Vec<u8>), RunError> {
        let (code, mut out, err) = dwg::run_process_bytes(Path::new(&cmd[0]), &cmd[1..], None, timeout)?;
        out.extend(err);
        Ok((code, out))
    }
}

/// `.../AutoCAD 2025/accoreconsole.exe` → 2025 (판 번호가 없으면 0).
fn year(p: &Path) -> u32 {
    let name = p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.split(|c: char| !c.is_ascii_digit()).rfind(|s| !s.is_empty()).and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// `base`(Program Files\Autodesk) 안 `AutoCAD 20*\accoreconsole.exe` 중 가장 새 판.
pub fn newest_console(base: &Path) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(base)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("AutoCAD 20"))
        .map(|e| e.path().join("accoreconsole.exe"))
        .filter(|p| p.is_file())
        .collect();
    found.sort_by_key(|p| year(p));
    found.pop()
}

/// 설정에 적은 콘솔 경로(파일이 있을 때) → Program Files\Autodesk\AutoCAD 20xx 중 accoreconsole.exe 가 있는 가장 새 판.
/// 못 찾으면 None(AutoCAD LT 처럼 콘솔이 없는 판도). 원본 `console_path`.
pub fn console_path(configured: Option<&str>) -> Option<PathBuf> {
    if let Some(c) = configured.filter(|c| !c.is_empty()) {
        if Path::new(c).is_file() {
            return Some(PathBuf::from(c));
        }
    }
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    newest_console(&Path::new(&pf).join("Autodesk"))
}

/// 콘솔이 연 도면과 같은 폴더의 파일 경로를 만드는 LISP 식. name 은 ascii 파일 이름.
pub fn beside(name: &str) -> String {
    assert!(name.is_ascii() && !name.contains('"') && !name.contains('\\'), "{name}");
    format!("(strcat (getvar \"DWGPREFIX\") \"{name}\")")
}

/// dwg 를 콘솔로 열어 lines(LISP 식·명령 줄)를 돌린다. 돌려주는 값: (종료 코드, 콘솔 출력).
/// 시간 초과·실행 실패는 [`AutoCadError`]. scr 는 새로 만든다(이미 있으면 오류 — 남의 파일·링크를 덮지 않게). 원본 `run_console`.
pub fn run_console(env: &dyn Env, console: &Path, dwg: &Path, lines: &[String], scr: &Path, timeout: u64) -> Result<(i32, String), AutoCadError> {
    let body = format!("{}\n", lines.join("\n"));
    if !body.is_ascii() {
        return Err(AutoCadError("스크립트에 ascii 가 아닌 글자가 있습니다".into()));
    }
    let mut f = OpenOptions::new().write(true).create_new(true).open(scr).map_err(|e| AutoCadError(e.to_string()))?;
    f.write_all(body.as_bytes()).map_err(|e| AutoCadError(e.to_string()))?;
    drop(f);
    let cmd: Vec<String> = [console, Path::new("/i"), dwg, Path::new("/s"), scr, Path::new("/l"), Path::new("en-US")].iter().map(|p| p.to_string_lossy().into_owned()).collect();
    match env.run(&cmd, Duration::from_secs(timeout)) {
        Ok((code, out)) => Ok((code, decode(&out))),
        Err(RunError::Timeout) => Err(AutoCadError(format!("AutoCAD 콘솔이 {timeout}초 안에 끝나지 않아 끊었습니다"))),
        Err(RunError::Os(e)) => Err(AutoCadError(format!("AutoCAD 콘솔을 실행하지 못했습니다: {e}"))),
    }
}

fn utf16(b: &[u8], big: bool) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| if big { u16::from_be_bytes(*c) } else { u16::from_le_bytes(*c) }).collect();
    String::from_utf16_lossy(&units)
}

/// 콘솔 출력 해독: BOM 이 있으면 그것대로, 없으면 NUL 바이트가 10% 넘을 때 UTF-16LE(콘솔 기본), 아니면 UTF-8 → cp949. 원본 `_decode`.
pub fn decode(b: &[u8]) -> String {
    if b.starts_with(&[0xff, 0xfe]) {
        return utf16(&b[2..], false);
    }
    if b.starts_with(&[0xfe, 0xff]) {
        return utf16(&b[2..], true);
    }
    if b.starts_with(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8_lossy(&b[3..]).into_owned();
    }
    if b.iter().filter(|x| **x == 0).count() * 10 > b.len() {
        return utf16(b, false);
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return s.to_string();
    }
    if let Some(s) = encoding_rs::EUC_KR.decode_without_bom_handling_and_without_replacement(b) {
        return s.into_owned();
    }
    String::from_utf8_lossy(b).into_owned()
}

/// 콘솔 출력에서 LISP 오류 줄만 뽑음. 원본 `console_errors`.
pub fn console_errors(out: &str) -> Vec<String> {
    dwg::splitlines(out).into_iter().map(|l| l.trim().to_string()).filter(|l| l.starts_with("; 오류") || l.to_lowercase().starts_with("; error")).collect()
}
