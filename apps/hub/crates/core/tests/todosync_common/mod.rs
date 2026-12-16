//! 할 일 동기화 종단 시험 공용 — 서버 실행 파일 찾기와 '못 읽는·못 쓰는 파일' 만들기.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

/// 동기화 서버 실행 파일: 환경변수 `ERGO_NOTE_SERVER_BIN` → 이 저장소 `apps/note/server/target/release/`
pub fn server_bin() -> Option<PathBuf> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../note/server/target/release").join(format!("ergo-note-server{}", std::env::consts::EXE_SUFFIX));
    std::env::var_os("ERGO_NOTE_SERVER_BIN").map(PathBuf::from).into_iter().chain([built]).find(|p| p.is_file())
}

/// 들고 있는 동안 파일·폴더를 못 읽게(`read`) 하거나 파일을 못 바꾸게(`replace`) 한다. 놓으면 되돌아온다.
/// 유닉스는 권한 비트로, 윈도는 다른 프로그램이 공유를 막고 연 것과 같은 핸들(공유 위반)로 만든다.
pub struct Deny {
    #[cfg(windows)]
    _held: fs::File,
    #[cfg(unix)]
    old: (PathBuf, fs::Permissions),
}

#[cfg(windows)]
impl Deny {
    pub fn read(p: &Path) -> Deny {
        Deny::hold(p, 0)
    }

    pub fn replace(p: &Path) -> Deny {
        Deny::hold(p, 1) // FILE_SHARE_READ — 읽기만 같이 쓴다
    }

    fn hold(p: &Path, share: u32) -> Deny {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS — 폴더도 열린다
        Deny { _held: fs::OpenOptions::new().read(true).share_mode(share).custom_flags(0x0200_0000).open(p).unwrap() }
    }
}

#[cfg(unix)]
impl Deny {
    pub fn read(p: &Path) -> Deny {
        Deny::chmod(p, 0o000)
    }

    /// 바꿔치기(임시 파일 → 이름 바꾸기)는 폴더의 쓰기 권한으로 막힌다
    pub fn replace(p: &Path) -> Deny {
        Deny::chmod(p.parent().unwrap(), 0o555)
    }

    fn chmod(p: &Path, mode: u32) -> Deny {
        use std::os::unix::fs::PermissionsExt;
        let old = fs::metadata(p).unwrap().permissions();
        fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
        Deny { old: (p.to_path_buf(), old) }
    }
}

#[cfg(unix)]
impl Drop for Deny {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.old.0, self.old.1.clone());
    }
}
