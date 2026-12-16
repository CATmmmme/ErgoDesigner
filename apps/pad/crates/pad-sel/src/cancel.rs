//! 취소 신호 — 옛 파이썬 보조 클라이언트(기능 `py-oracle`)가 쓴다.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// 취소 신호. `either` 로 묶은 신호는 어느 한쪽만 서도 취소로 본다(앱 종료 신호 + 호출자의 취소).
#[derive(Clone, Default)]
pub struct Cancellation {
    own: Arc<AtomicBool>,
    also: Vec<Arc<AtomicBool>>,
}

impl Cancellation {
    pub fn cancel(&self) {
        self.own.store(true, Ordering::SeqCst);
    }
    /// 다음 일을 위해 되돌린다(`either` 로 묶어 간 쪽에서도 같은 깃발을 본다).
    pub(crate) fn reset(&self) {
        self.own.store(false, Ordering::SeqCst);
    }
    pub(crate) fn either(&self, other: &Cancellation) -> Cancellation {
        let mut also = self.also.clone();
        also.push(other.own.clone());
        also.extend(other.also.iter().cloned());
        Cancellation {
            own: self.own.clone(),
            also,
        }
    }
    pub(crate) fn cancelled(&self) -> bool {
        self.own.load(Ordering::SeqCst) || self.also.iter().any(|f| f.load(Ordering::SeqCst))
    }
}
