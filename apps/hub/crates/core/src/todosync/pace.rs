//! 자동 동기화의 걸음(R0688 검토 12) — 다음 동기화까지 얼마나 기다릴지(실패하면 두 배씩 늘려 15분까지)와 기다리는 중에 깨우기.
//! 깨우는 길 둘: `Wake::Reset` 은 늘어난 간격을 처음 값으로 되돌려 다시 재기([지금 동기화] 성공·설정 변경 때), `Wake::Now` 는 기다림을 끊고 바로 맞추러 가기(앱이 다시 앞에 왔을 때).
//! 이 모듈은 시간·잠금만 다루고 동기화 규칙은 모른다 — 스레드는 `crates/hub-plugin/src/sync.rs`.

use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

/// 처음(그리고 성공한 뒤) 간격(초)
pub const EVERY: u64 = 60;
/// 실패가 이어질 때 늘어나는 간격의 끝(초)
pub const BACKOFF_MAX: u64 = 15 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pacer {
    wait: u64,
}

impl Default for Pacer {
    fn default() -> Self {
        Pacer { wait: EVERY }
    }
}

impl Pacer {
    pub fn wait(&self) -> Duration {
        Duration::from_secs(self.wait)
    }
    /// 맞췄다(또 사용자가 끄거나 다른 동기화가 돌고 있어 건너뛴 경우도 같다) — 처음 간격
    pub fn ok(&mut self) {
        self.wait = EVERY;
    }
    /// 실패 — 간격을 두 배로(15분까지)
    pub fn failed(&mut self) {
        self.wait = (self.wait * 2).min(BACKOFF_MAX);
    }
    /// 늘어난 간격을 처음 값으로 되돌린다
    pub fn reset(&mut self) {
        self.wait = EVERY;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    Timeout,
    Reset,
    Now,
}

/// 기다리는 스레드를 깨우는 종 — `ring` 한 번은 다음 `wait` 가 받는다(기다리기 전에 울려도 잃지 않는다). `Now` 가 `Reset` 보다 세다
pub struct Bell {
    pending: Mutex<Option<Wake>>,
    cv: Condvar,
}

impl Default for Bell {
    fn default() -> Self {
        Self::new()
    }
}

impl Bell {
    pub const fn new() -> Bell {
        Bell { pending: Mutex::new(None), cv: Condvar::new() }
    }

    pub fn ring(&self, w: Wake) {
        let mut p = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        if *p != Some(Wake::Now) {
            *p = Some(w);
        }
        self.cv.notify_all();
    }

    /// 울림이 올 때까지 최대 `d` 기다린다. 울림이 이미 와 있으면 바로 돌아온다
    pub fn wait(&self, d: Duration) -> Wake {
        let guard = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut p, _) = self.cv.wait_timeout_while(guard, d, |p| p.is_none()).unwrap_or_else(PoisonError::into_inner);
        p.take().unwrap_or(Wake::Timeout)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    fn backoff_doubles_to_the_cap_and_reset_returns_to_the_start() {
        let mut p = Pacer::default();
        assert_eq!(p.wait(), Duration::from_secs(60));
        let seen: Vec<u64> = (0..7).map(|_| { p.failed(); p.wait().as_secs() }).collect();
        assert_eq!(seen, [120, 240, 480, 900, 900, 900, 900]);
        p.reset();
        assert_eq!(p.wait(), Duration::from_secs(60), "늘어난 간격을 처음 값으로");
        p.failed();
        p.failed();
        p.ok();
        assert_eq!(p.wait(), Duration::from_secs(60));
    }

    #[test]
    fn a_ring_before_waiting_is_not_lost_and_now_beats_reset() {
        let b = Bell::new();
        let t = Instant::now();
        b.ring(Wake::Reset);
        assert_eq!(b.wait(Duration::from_secs(30)), Wake::Reset);
        b.ring(Wake::Reset);
        b.ring(Wake::Now);
        b.ring(Wake::Reset);
        assert_eq!(b.wait(Duration::from_secs(30)), Wake::Now);
        assert!(t.elapsed() < Duration::from_secs(5), "기다리지 않고 바로 돌아온다");
        assert_eq!(b.wait(Duration::from_millis(40)), Wake::Timeout, "울림은 한 번만 받는다");
    }

    #[test]
    fn a_ring_from_another_thread_wakes_a_long_wait() {
        let b = std::sync::Arc::new(Bell::new());
        let b2 = b.clone();
        let h = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            b2.ring(Wake::Now);
        });
        let t = Instant::now();
        assert_eq!(b.wait(Duration::from_secs(60)), Wake::Now);
        assert!(t.elapsed() < Duration::from_secs(10));
        h.join().unwrap();
    }
}
