#![allow(dead_code)] // 시험 파일마다 쓰는 도우미가 다르다
#[cfg(feature = "py-oracle")]
use pad_sel::{Cancellation, Client, Manifest};
#[cfg(feature = "py-oracle")]
use serde_json::{Value, json};
#[cfg(feature = "py-oracle")]
use std::{fs::File, time::Duration};
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// 가짜 보조를 돌릴 파이썬. `PAD_SEL_PYTHON` 이 우선, 없으면 `py -3` 의 실행 파일. 둘 다 없으면 None(시험은 건너뜀을 출력).
pub fn python() -> Option<&'static Path> {
    static PYTHON: OnceLock<Option<PathBuf>> = OnceLock::new();
    PYTHON
        .get_or_init(|| {
            if let Some(p) = std::env::var_os("PAD_SEL_PYTHON") {
                return Some(PathBuf::from(p));
            }
            let out = Command::new("py")
                .args(["-3", "-c", "import sys; print(sys.executable)"])
                .output()
                .ok()?;
            let path = String::from_utf8(out.stdout).ok()?.trim().to_string();
            (out.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
        })
        .as_deref()
}

pub fn skip(why: &str) {
    eprintln!("건너뜀: {why}");
}

pub fn log_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-sel");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

#[cfg(feature = "py-oracle")]
/// 가짜 보조를 `mode` 로 띄우고 init 응답의 pid 를 함께 돌려준다(Client 직접 사용 — manifest 대조 없음).
pub fn start(mode: &str) -> Result<Option<(Client, u32)>, Box<dyn std::error::Error>> {
    let Some(python) = python() else {
        skip("파이썬을 찾지 못함(PAD_SEL_PYTHON 또는 py -3)");
        return Ok(None);
    };
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stub_sidecar.py");
    let mut client = Client::spawn(
        python,
        &script,
        &[mode],
        File::create(log_dir().join(format!("{mode}.stderr.log")))?,
    )?;
    let ready = client.request(
        json!({"type": "init", "request_id": u64::MAX}),
        Duration::from_secs(10),
        &Cancellation::default(),
    )?;
    let pid = ready["pid"].as_u64().ok_or("pid 없음")? as u32;
    Ok(Some((client, pid)))
}
#[cfg(feature = "py-oracle")]
pub fn calc_request() -> Value {
    json!({"type": "calc", "id": 3, "request_id": 2, "tool": "test", "input": {}})
}
#[cfg(feature = "py-oracle")]
pub fn stub_manifest() -> Manifest {
    Manifest::parse(
        r#"{"selector":{"commit":"c"},"tools":["test"],"catalogs":{"test":"aa"},
            "files":[],"pdf_manifest":{"path":"pdf.json","sha256":"00"}}"#,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(feature = "py-oracle")]
#[cfg(feature = "py-oracle")]
/// 가짜 보조로 만든 묶음 폴더(manifest.json·runtime/sidecar.py·data/extra.txt·pdf.json). 보조 동작은 `mode`.
/// pdf.json 은 CRLF 로 써서 지문이 줄끝 정규화(CRLF→LF) 뒤 값임을 함께 시험한다.
pub fn stub_engine(name: &str, mode: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = log_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("runtime"))?;
    std::fs::create_dir_all(dir.join("data"))?;
    let stub = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/stub_sidecar.py");
    std::fs::write(
        dir.join("runtime/sidecar.py"),
        format!(
            "import runpy, sys\nsys.argv[1:] = [{mode:?}] + sys.argv[1:]\nrunpy.run_path({:?}, run_name='__main__')\n",
            stub.to_string_lossy()
        ),
    )?;
    std::fs::write(dir.join("data/extra.txt"), "hello")?;
    std::fs::write(dir.join("pdf.json"), "{}\r\n")?;
    let rows: Vec<Value> = ["runtime/sidecar.py", "data/extra.txt", "pdf.json"]
        .iter()
        .map(|p| {
            let bytes = std::fs::read(dir.join(p)).unwrap_or_default();
            json!({"path": p, "bytes": bytes.len(), "sha256": sha256_hex(&bytes)})
        })
        .collect();
    let manifest = json!({
        "selector": {"commit": "c"}, "tools": ["test"], "catalogs": {"test": "aa"}, "pack_api": 1,
        "files": rows, "pdf_manifest": {"path": "pdf.json", "sha256": sha256_hex(b"{}\n")},
    });
    std::fs::write(dir.join("manifest.json"), manifest.to_string())?;
    Ok(dir)
}

/// 프로세스가 5초 안에 끝났는지.
#[cfg(windows)]
pub fn exited(pid: u32) -> bool {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    unsafe {
        let handle = OpenProcess(0x00100000, 0, pid); // SYNCHRONIZE
        if handle.is_null() {
            return true;
        }
        let result = WaitForSingleObject(handle, 5000);
        CloseHandle(handle);
        result == 0
    }
}
/// 리눅스: /proc/<pid>/stat 가 없어지거나 상태가 Z(끝났지만 부모가 거두지 않음)가 되면 끝난 것이다. 5초까지 기다린다.
#[cfg(not(windows))]
pub fn exited(pid: u32) -> bool {
    let alive = || std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| !r.trim_start().starts_with('Z')));
    let start = std::time::Instant::now();
    while alive() && start.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    !alive()
}

/// scripts/make_test_packs.py 가 만든 시험 팩 파일.
pub fn fixture_pack(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/packs")
        .join(name)
}

/// 시험 키(오디세이 키 역)의 공개 키 한 줄.
pub fn test_key_line() -> String {
    key_line(&fixture_pack("test.pub"))
}

/// 밖에서 받는 진짜 팩을 서명한 공개 키 한 줄: `PAD_PACKS_TEST_PUB`(minisign 공개 키 파일), 없으면 시험 키.
pub fn real_pack_key_line() -> String {
    std::env::var_os("PAD_PACKS_TEST_PUB").map_or_else(test_key_line, |file| key_line(Path::new(&file)))
}

fn key_line(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    text.lines().nth(1).unwrap_or_default().trim().to_string()
}
