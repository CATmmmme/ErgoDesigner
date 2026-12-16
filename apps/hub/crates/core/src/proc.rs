//! 보조 프로세스 띄우기 — 떠 있는 창·도구 모음·회의·감독·시계·ErgoHub(옛 런처) 열기·다시 시작이 모두 [`start`] 를 거친다.
//! 원본: drawbom/core/proc.py (1.25.0 구조 비평 ①, 사용자 결정 2026-10-28)
//!
//! 자식 프로세스의 작업 폴더는 설치 폴더 밖(임시 폴더)이다 — 자식이 설치 폴더를 작업 폴더로 붙잡으면 업데이트가 그 폴더
//! 이름을 바꾸지 못한다(1.23.2 사건). 본 프로세스도 시작할 때 [`leave_install_dir`] 로 옮겨, 작업 폴더를 따로 주지 않는
//! 실행(탐색기·연결 프로그램 등)이 물려받지 않게 한다.
//!
//! 원본과 다른 점: 파이썬 판은 개발 실행(`python -m drawbom`)이 패키지를 찾으려고 저장소 자리를 작업 폴더로 둔다. 컴파일된
//! 실행 파일은 그런 구분이 없으므로(항상 배포판 쪽) `work_dir` 은 늘 임시 폴더다.

use std::ffi::OsStr;
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command};

/// DETACHED_PROCESS | CREATE_NO_WINDOW — 콘솔 없이 분리해 띄운다(Windows 생성 플래그).
pub const DETACHED: u32 = 0x0000_0008 | 0x0800_0000;

/// 보조 프로세스의 작업 폴더 — 임시 폴더.
pub fn work_dir() -> PathBuf {
    std::env::temp_dir()
}

/// 이 프로세스의 작업 폴더를 `work_dir` 로 옮기고 그 자리를, 못 옮기면 None. `chdir` 는 시험에서 바꿔 끼운다.
pub fn leave_install_dir_with(chdir: impl FnOnce(&PathBuf) -> io::Result<()>) -> Option<PathBuf> {
    let d = work_dir();
    chdir(&d).ok().map(|()| d)
}

pub fn leave_install_dir() -> Option<PathBuf> {
    leave_install_dir_with(|d| std::env::set_current_dir(d))
}

/// 띄울 명령 — 작업 폴더는 `work_dir`, `env` 가 있으면 그것만 환경으로(없으면 물려받음 — 파이썬 `env=` 와 같다).
/// Windows 는 `flags` 로 생성 플래그를 바꾼다(기본 [`DETACHED`]), 다른 OS 는 무시.
pub fn command<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: &[S],
    env: Option<&[(String, String)]>,
    flags: Option<u32>,
) -> Command {
    let mut c = Command::new(program);
    c.args(args).current_dir(work_dir());
    if let Some(env) = env {
        c.env_clear().envs(env.iter().map(|(k, v)| (k, v)));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(flags.unwrap_or(DETACHED));
    }
    #[cfg(not(windows))]
    let _ = flags;
    c
}

/// `program` 을 `work_dir` 에서 띄운다. 실패는 `io::Error` 그대로.
pub fn start<S: AsRef<OsStr>>(
    program: impl AsRef<OsStr>,
    args: &[S],
    env: Option<&[(String, String)]>,
    flags: Option<u32>,
) -> io::Result<Child> {
    command(program, args, env, flags).spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    // 원본: tests/test_drawbom_v1250_structure.py test_golden_work_dir_frozen_temp_dev_repo(배포판 쪽)
    #[test]
    fn work_dir_is_temp() {
        assert_eq!(work_dir(), std::env::temp_dir());
        assert_eq!(DETACHED, 0x0800_0008);
    }

    // 원본: 같은 파일 test_golden_leave_install_dir(배포판 쪽 — 옮기고 그 자리를, 못 옮기면 None)
    #[test]
    fn leave_install_dir_moves_or_none() {
        let mut moved: Vec<PathBuf> = vec![];
        assert_eq!(leave_install_dir_with(|d| { moved.push(d.clone()); Ok(()) }), Some(std::env::temp_dir()));
        assert_eq!(moved, [std::env::temp_dir()]);
        assert_eq!(leave_install_dir_with(|_| Err(io::Error::other("못 감"))), None);
    }

    // 원본: 같은 파일 test_golden_every_spawn_goes_through_start_outside_install · test_regression_dev_spawn_keeps_repo_cwd_and_env_rules
    #[test]
    fn command_has_temp_cwd_and_env_rules() {
        let c = command("x", &["a", "b"], None, None);
        assert_eq!(c.get_current_dir(), Some(std::env::temp_dir().as_path()));
        assert_eq!(c.get_args().collect::<Vec<_>>(), ["a", "b"]);
        // env 를 안 주면 물려받음(손대지 않음), 주면 그것만
        assert_eq!(c.get_envs().count(), 0);
        let env = vec![("K".to_string(), "V".to_string())];
        let c = command("x", &["a"], Some(&env), None);
        assert_eq!(c.get_envs().collect::<Vec<_>>(), [(OsStr::new("K"), Some(OsStr::new("V")))]);
    }

    // 원본: 같은 파일 test_edge_start_error_propagates_spawn_returns_none — 실행 실패는 그대로 전달
    #[test]
    fn start_error_propagates() {
        let none: [&str; 0] = [];
        assert!(start("이런-프로그램은-없다-drawbom", &none, None, None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn start_runs_in_work_dir() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("cwd.txt");
        let script = format!("pwd -P > '{}'", out.display());
        let mut child = start("sh", &["-c", script.as_str()], None, None).unwrap();
        assert!(child.wait().unwrap().success());
        let got = std::fs::read_to_string(&out).unwrap();
        assert_eq!(std::fs::canonicalize(got.trim()).unwrap(), std::fs::canonicalize(std::env::temp_dir()).unwrap());
    }
}
