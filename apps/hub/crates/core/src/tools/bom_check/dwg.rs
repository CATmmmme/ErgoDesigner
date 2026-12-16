//! cadbridge 전용 DWG 변환 — 원본 `bomcheck/dwg.py`. 도면은 읽기만 하고 결과는 임시 작업 폴더에 둔다.
//!
//! cadbridge.exe 는 리눅스에 없다. 부르는 곳을 [`Bridge`] 뒤에 숨겨(실행 파일 찾기·실행) 시험은 가짜로, 실제는 [`SystemBridge`] 로 돈다.
//! 원본과 다른 점: 컴파일된 실행 파일은 늘 배포판 쪽이라 원본의 `is_frozen` 갈래가 없다 — 실행 파일 옆 `tools\cadbridge.exe` 를 먼저,
//! 없으면 환경 변수 `ERGOHUB_CADBRIDGE`(원본의 개발 실행 갈래) 를 본다. 원본 개발 실행의 `CARGO_TARGET_DIR\release\cadbridge.exe` 는 두지 않았다.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::BomError;
use crate::paths;

/// 변환 제한 시간(초) [사용자 2026-11-12]
pub const TIMEOUT: u64 = 300;

/// 변환기 실행 결과. 원본 `subprocess.CompletedProcess` 의 (returncode, stdout, stderr).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// 실행 실패 — 시간 초과(`TimeoutExpired`) 또는 OS 오류(`OSError`).
#[derive(Debug, Clone, PartialEq)]
pub enum RunError {
    Timeout,
    Os(String),
}

/// 변환기를 찾고 돌리는 경계. 시험은 가짜로 바꿔 끼운다.
pub trait Bridge {
    /// cadbridge.exe 자리(없으면 `찾지 못했습니다` 오류). 원본 `cadbridge_path`.
    fn exe(&self) -> Result<PathBuf, BomError>;
    /// `exe 인자…` 를 `timeout` 안에 돌려 결과를 받는다(창 없이, 글은 UTF-8 로 읽고 못 읽는 글자는 바꿈).
    fn run(&self, exe: &Path, args: &[String], timeout: Duration) -> Result<RunOutput, RunError>;
}

/// 실제 cadbridge.exe.
pub struct SystemBridge;

impl Bridge for SystemBridge {
    fn exe(&self) -> Result<PathBuf, BomError> {
        cadbridge_path()
    }
    fn run(&self, exe: &Path, args: &[String], timeout: Duration) -> Result<RunOutput, RunError> {
        run_process(exe, args, None, timeout)
    }
}

/// 찾을 자리 목록(앞이 먼저) — 배포판 `tools\cadbridge.exe`, 그다음 환경 변수.
pub fn cadbridge_candidates(bundled: PathBuf, env: Option<String>) -> Vec<PathBuf> {
    let mut v = vec![bundled];
    if let Some(e) = env.filter(|e| !e.is_empty()) {
        v.push(PathBuf::from(e));
    }
    v
}

/// 후보 중 파일인 첫 것. 원본 `cadbridge_path` 의 끝.
pub fn first_existing(candidates: &[PathBuf]) -> Result<PathBuf, BomError> {
    candidates.iter().find(|p| p.is_file()).cloned().ok_or_else(|| BomError("변환기(cadbridge.exe)를 찾지 못했습니다".to_string()))
}

/// 이 실행 파일이 쓸 cadbridge.exe. 원본 `cadbridge_path`.
pub fn cadbridge_path() -> Result<PathBuf, BomError> {
    first_existing(&cadbridge_candidates(paths::exe_dir().join("tools").join("cadbridge.exe"), std::env::var("ERGOHUB_CADBRIDGE").ok()))
}

/// 파이썬 `str.splitlines()` — \n·\r\n·\r·\x0b·\x0c·\x1c-\x1e·\x85· ·  에서 자른다(끝 줄바꿈 뒤의 빈 줄은 없음).
pub fn splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut iter) = (0usize, s.char_indices().peekable());
    while let Some((i, c)) = iter.next() {
        if matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}' | '\u{1d}' | '\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}') {
            out.push(&s[start..i]);
            let mut end = i + c.len_utf8();
            if c == '\r' && iter.peek().is_some_and(|(_, n)| *n == '\n') {
                end += 1;
                iter.next();
            }
            start = end;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// 프로세스를 창 없이 돌려 `timeout` 안에 끝나면 결과를, 아니면 죽이고 [`RunError::Timeout`] 을 돌려준다.
/// 글은 UTF-8(못 읽는 글자는 바꿈)로 읽고 줄바꿈은 `\n` 으로 통일한다(파이썬 텍스트 모드와 같게).
pub fn run_process(exe: &Path, args: &[String], cwd: Option<&Path>, timeout: Duration) -> Result<RunOutput, RunError> {
    let (code, out, err) = run_process_bytes(exe, args, cwd, timeout)?;
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).replace("\r\n", "\n").replace('\r', "\n");
    Ok(RunOutput { code, stdout: text(out), stderr: text(err) })
}

/// [`run_process`] 와 같되 출력을 바이트 그대로 돌려준다(종료 코드, 표준 출력, 표준 오류) — AutoCAD 콘솔은 UTF-16 으로 쓴다(도면 수정).
pub fn run_process_bytes(exe: &Path, args: &[String], cwd: Option<&Path>, timeout: Duration) -> Result<(i32, Vec<u8>, Vec<u8>), RunError> {
    let mut cmd = Command::new(exe);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| RunError::Os(e.to_string()))?;
    let reader = |mut r: Box<dyn Read + Send>| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            buf
        })
    };
    let out_t = child.stdout.take().map(|s| reader(Box::new(s)));
    let err_t = child.stderr.take().map(|s| reader(Box::new(s)));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) => {}
            Err(e) => return Err(RunError::Os(e.to_string())),
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RunError::Timeout);
        }
        thread::sleep(Duration::from_millis(20));
    };
    let bytes = |t: Option<thread::JoinHandle<Vec<u8>>>| t.and_then(|h| h.join().ok()).unwrap_or_default();
    Ok((status.code().unwrap_or(-1), bytes(out_t), bytes(err_t)))
}

static MKDTEMP: AtomicU64 = AtomicU64::new(0);

/// `tempfile.mkdtemp(prefix, dir)` — 겹치지 않는 새 폴더.
pub fn mkdtemp(prefix: &str, dir: &Path) -> std::io::Result<PathBuf> {
    loop {
        let n = MKDTEMP.fetch_add(1, Ordering::Relaxed);
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
        let p = dir.join(format!("{prefix}{:x}{:x}{:x}", std::process::id(), n, t));
        match fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// DXF 는 그대로, DWG 는 DXF 로 바꾼다. 원본 `to_dxf`.
pub fn to_dxf(bridge: &dyn Bridge, dwg: &Path, work: &Path) -> Result<(PathBuf, Vec<String>), BomError> {
    if dwg.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")) {
        return Ok((dwg.to_path_buf(), vec![]));
    }
    convert(bridge, dwg, work, "dxf")
}

/// 두 출력 방식(`dxf`·`texts`)에 같은 실행·실패·경고 규약을 적용한다. 돌려주는 것: 만든 파일, 변환기가 알린 '경고:' 줄. 원본 `convert`.
pub fn convert(bridge: &dyn Bridge, dwg: &Path, work: &Path, format: &str) -> Result<(PathBuf, Vec<String>), BomError> {
    let exe = bridge.exe()?;
    let dst = mkdtemp(&format!("{format}_"), work).map_err(|e| BomError(e.to_string()))?;
    let dwg_name = dwg.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let args: Vec<String> = ["convert", &dwg.to_string_lossy(), "--out", &dst.to_string_lossy(), "--format", format].iter().map(|s| s.to_string()).collect();
    let result = match bridge.run(&exe, &args, Duration::from_secs(TIMEOUT)) {
        Ok(r) => r,
        Err(RunError::Timeout) => return Err(BomError(format!("도면 읽기가 {TIMEOUT}초 안에 끝나지 않아 멈췄습니다. {dwg_name}"))),
        // [사용자 2026-11-12] OS 실행 오류는 변환기 이름과 원인을 함께 안내한다.
        Err(RunError::Os(e)) => return Err(BomError(format!("변환기(cadbridge.exe)를 실행하지 못했습니다: {e}"))),
    };
    let lines = splitlines(&result.stdout);
    let last = |l: &str| l.splitn(3, '\t').last().unwrap_or("").to_string();
    let failures: Vec<String> = lines.iter().filter(|l| l.starts_with("FAIL\t")).map(|l| last(l)).collect();
    if !failures.is_empty() || result.code != 0 {
        let mut reason = failures.join("\n");
        if reason.is_empty() {
            reason = result.stderr.trim().to_string();
        }
        if reason.is_empty() {
            reason = result.stdout.trim().to_string();
        }
        // 변환기가 돌려준 FAIL 이유는 그대로 보존한다.
        let mut version = [0u8; 6];
        let n = fs::File::open(dwg).and_then(|mut f| f.read(&mut version)).unwrap_or(0);
        let v = &version[..n];
        if v.starts_with(b"AC") && v.len() > 2 && v[2..].iter().all(u8::is_ascii_digit) {
            let num: u32 = std::str::from_utf8(&v[2..]).ok().and_then(|s| s.parse().ok()).unwrap_or(0);
            if num >= 1018 {
                reason.push_str("\nR2004 이후 형식이라 못 읽습니다 — AutoCAD 에서 R2000 형식으로 저장한 뒤 다시 넣으세요");
            }
        }
        return Err(BomError(if reason.is_empty() { format!("cadbridge 변환 실패(종료 코드 {})", result.code) } else { reason }));
    }
    let stem = dwg.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let out = dst.join(format!("{stem}{}", if format == "dxf" { ".dxf" } else { ".json" }));
    if !out.is_file() {
        let message = if format == "dxf" { "DWG 를 DXF 로 바꾸지 못했습니다" } else { "도면 글자 JSON을 만들지 못했습니다" };
        return Err(BomError(format!("{message}: {dwg_name}")));
    }
    let notes: Vec<String> = lines.iter().filter(|l| l.starts_with("NOTE\t")).map(|l| last(l)).filter(|n| n.starts_with("경고:")).collect();
    Ok((out, notes))
}
