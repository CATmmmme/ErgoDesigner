//! 다시 시작 — 새 프로세스를 띄우고 옛 프로세스가 끝나길 기다린다(원본 `settings_dialog.spawn_restart`·`restart`).
//! 원본(DearPyGui)은 새 프로세스를 먼저 띄워도 됐지만, 이 판은 한 개만 실행하는 장치(single-instance)가 있어 옛 창이 살아 있으면 새 프로세스가
//! 곧바로 물러난다 — 그래서 새 프로세스에 옛 프로세스 번호를 환경 변수로 넘겨 시작하자마자 그 프로세스가 끝나기를 기다리게 한다.

use std::time::{Duration, Instant};

/// 새 프로세스가 기다릴 옛 프로세스 번호(환경 변수 이름)
pub const ENV_WAIT_PID: &str = "ERGOHUB_RESTART_WAIT_PID";
/// 기다리는 상한 — 이만큼 지나면 그냥 시작한다(옛 창이 안 닫히는 경우에도 새 창이 영영 안 뜨지 않게)
pub const WAIT_LIMIT: Duration = Duration::from_secs(30);
/// 살아 있는지 보는 간격
pub const POLL: Duration = Duration::from_millis(100);

/// 시험 표식(스모크) 환경 변수 — 다시 시작한 프로세스에 넘기지 않는다(원본 `spawn_restart` 의 `ERGOHUB_SMOKE*`)
pub const SMOKE_ENV: [&str; 5] = ["ERGOHUB_SMOKE", "ERGOHUB_SMOKE_SHOT", "ERGOHUB_SMOKE_DROP", "ERGOHUB_SMOKE_OPEN", "ERGOHUB_SMOKE_REPORT"];

/// `pid` 가 끝날 때까지 기다린다 — 끝났으면 true, 상한이 지나도 살아 있으면 false. 살아 있는지·잠자기를 바꿔 시험한다.
pub fn wait_for_exit_with(pid: u32, limit: Duration, alive: &dyn Fn(u32) -> bool, sleep: &dyn Fn(Duration), now: &dyn Fn() -> Instant) -> bool {
    let start = now();
    while alive(pid) {
        if now().duration_since(start) >= limit {
            return false;
        }
        sleep(POLL);
    }
    true
}

/// 환경 변수에 적힌 옛 프로세스를 기다린다(없거나 숫자가 아니면 바로 돌아옴). 기다림을 마쳤거나 시간을 넘겼으면 환경 변수를 지운다.
pub fn wait_for_previous() -> Option<bool> {
    let pid: u32 = std::env::var(ENV_WAIT_PID).ok()?.trim().parse().ok()?;
    std::env::remove_var(ENV_WAIT_PID);
    if pid == std::process::id() {
        return None;
    }
    Some(wait_for_exit_with(pid, WAIT_LIMIT, &pid_alive, &std::thread::sleep, &Instant::now))
}

/// 그 번호의 프로세스가 살아 있나
#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        fn WaitForSingleObject(handle: isize, ms: u32) -> u32;
        fn CloseHandle(handle: isize) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    // SAFETY: 프로세스 핸들을 열어 상태만 한 번 보고 바로 닫는다(읽기 전용 호출).
    unsafe {
        let h = OpenProcess(SYNCHRONIZE, 0, pid);
        if h == 0 {
            return false; // 없는 프로세스(이미 끝남)
        }
        let r = WaitForSingleObject(h, 0);
        CloseHandle(h);
        r == WAIT_TIMEOUT
    }
}

#[cfg(not(windows))]
pub fn pid_alive(pid: u32) -> bool {
    std::path::Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn waits_until_process_ends() {
        let polls = Cell::new(0);
        let alive = |_: u32| {
            polls.set(polls.get() + 1);
            polls.get() < 4
        };
        let slept = Cell::new(Duration::ZERO);
        let t0 = Instant::now();
        let ok = wait_for_exit_with(7, Duration::from_secs(30), &alive, &|d| slept.set(slept.get() + d), &|| t0 + slept.get());
        assert!(ok);
        assert_eq!(slept.get(), POLL * 3, "살아 있는 동안만 기다린다");
    }

    #[test]
    fn gives_up_after_limit() {
        let slept = Cell::new(Duration::ZERO);
        let t0 = Instant::now();
        let ok = wait_for_exit_with(7, Duration::from_secs(1), &|_| true, &|d| slept.set(slept.get() + d), &|| t0 + slept.get());
        assert!(!ok, "상한을 넘기면 포기하고 시작한다");
        assert_eq!(slept.get(), Duration::from_secs(1));
    }

    #[test]
    fn already_gone_returns_at_once() {
        let ok = wait_for_exit_with(7, WAIT_LIMIT, &|_| false, &|_| panic!("기다리지 않아야 한다"), &Instant::now);
        assert!(ok);
    }

    #[test]
    fn own_pid_is_alive_and_env_is_consumed() {
        assert!(pid_alive(std::process::id()));
        let _g = crate::testutil::EnvGuard::new(&[(ENV_WAIT_PID, Some("not-a-number"))]);
        assert_eq!(wait_for_previous(), None, "숫자가 아니면 기다리지 않는다");
    }
}
