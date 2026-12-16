//! 시험 공용 — 환경 변수는 프로세스 전체가 같이 쓰므로 환경을 건드리는 시험은 이 잠금으로 줄을 세운다. 운영체제마다 다른 경로 구분자·수정 시각 바꾸기도 여기서 맞춘다.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

/// 경로 글자의 `/` 를 이 PC 구분자로(윈도 `\`) — `join("a/b")` 로 만든 경로를 제품이 내는 글자와 견줄 때
pub fn os(p: impl AsRef<Path>) -> String {
    p.as_ref().to_string_lossy().replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// 파일·폴더의 수정 시각을 바꾼다 — 윈도는 읽기 핸들로는 못 바꾸고 폴더는 따로 표시해야 열린다
pub fn set_mtime(p: &Path, t: std::time::SystemTime) {
    let mut o = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.access_mode(0x100).custom_flags(0x0200_0000); // FILE_WRITE_ATTRIBUTES · FILE_FLAG_BACKUP_SEMANTICS
    }
    #[cfg(not(windows))]
    o.read(true);
    o.open(p).unwrap().set_modified(t).unwrap();
}

static ENV_LOCK: Mutex<()> = Mutex::new(());

/// 환경 변수를 정해 두고(없애려면 None) 되돌리는 보호막. 잡고 있는 동안 다른 환경 시험은 기다린다.
pub struct EnvGuard {
    _lock: MutexGuard<'static, ()>,
    saved: Vec<(String, Option<String>)>,
}

impl EnvGuard {
    pub fn new(vars: &[(&str, Option<&str>)]) -> EnvGuard {
        let lock = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut saved = Vec::new();
        for (k, v) in vars {
            saved.push((k.to_string(), std::env::var(k).ok()));
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        EnvGuard { _lock: lock, saved }
    }

    pub fn set(&mut self, k: &str, v: Option<&str>) {
        if !self.saved.iter().any(|(n, _)| n == k) {
            self.saved.push((k.to_string(), std::env::var(k).ok()));
        }
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (k, v) in self.saved.drain(..).rev() {
            match v {
                Some(v) => std::env::set_var(&k, v),
                None => std::env::remove_var(&k),
            }
        }
    }
}
