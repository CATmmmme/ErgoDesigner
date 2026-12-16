//! Python 사용자 함수 보조(`py-userfunc`, W9-2 UF1)를 pad-core 의 [`UserFuncEngine`] 경계에 맞춘다(design-plan 45행·X21).
//! 보조는 처음 호출 때 띄우고(`pad_sym::UserFuncService`), 문서를 모두 닫거나 앱이 끝나면 끈다(서비스가 떨어질 때 프로세스를 끈다 — 앱이 먼저 죽어도 stdin 이 닫혀 파이썬이 스스로 끝난다).
//! 위치는 기호 보조와 같은 설치 폴더 `sympy-runtime/`(같은 파이썬, 보조 파일 `py/userfunc_sidecar.py` 만 다르다). 설치본에 이 파일이 없으면 보조 없음 — `py_call` 은 `unsupported`.
//! **신뢰하지 않은 문서는 이 호스트에 닿지 않는다**: `AppEnv::userfunc` 가 문서 신뢰를 먼저 보고(`code_allowed` 와 같은 값), `py_call` 자체도 `code_allowed` 가 false 면 보조를 부르기 전에 끝난다.
//! Python 코드는 가둘 수 없다 — 신뢰한 문서의 사용자 파일은 이 앱과 같은 권한으로 돈다.
use pad_core::{UserCall, UserCallFailure, UserFuncEngine};
use pad_sym::{UserCall as Call, UserFuncConfig, UserFuncService};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, TryLockError, mpsc};
use std::time::Duration;

pub(crate) const NO_ENGINE: &str = "Python 사용자 함수 보조가 설치되어 있지 않아 py_call 을 쓸 수 없습니다 — 설치 프로그램을 다시 실행해 기호 계산 구성요소를 설치하세요";

pub struct UserFuncHost {
    /// 보조 위치. 설치본에 파일이 없으면 None.
    config: Option<UserFuncConfig>,
    /// 처음 호출 때 만든다. 한 번에 한 호출만(보조는 요청 한 건씩 처리한다) — 기다리는 동안에도 취소를 본다.
    state: Mutex<Option<UserFuncService>>,
    /// 닫힌 문서의 번호 — 문서를 닫는 쪽이 보조의 호출을 기다리지 않게 적어 두고, 다음 호출이 보조에 알린다(보조 캐시 64칸을 닫힌 문서가 차지하지 않게).
    closed: Mutex<Vec<u64>>,
}

impl UserFuncHost {
    pub fn new(config: Option<UserFuncConfig>) -> Self {
        Self { config, state: Mutex::new(None), closed: Mutex::new(Vec::new()) }
    }

    /// 문서(scope)가 닫혔다. 보조에 닿는 일은 다음 호출 때 한다 — 이 일로 보조를 띄우지 않는다.
    pub(crate) fn forget_scope(&self, scope: u64) {
        if self.config.is_some() {
            self.closed.lock().unwrap_or_else(|p| p.into_inner()).push(scope);
        }
    }

    /// 설치본의 `sympy-runtime/`(기호 보조와 같은 폴더·같은 환경변수 `PAD_SYMPY_RUNTIME`). 파이썬이나 보조 파일이 없으면 보조 없음.
    pub fn discover() -> Self {
        let config = crate::sym::runtime_dir().map(UserFuncConfig::from_runtime).filter(|c| c.python.is_file() && c.script.is_file());
        Self::new(config)
    }

    /// 보조를 끈다(다음 호출이 다시 띄운다).
    pub fn shutdown(&self) {
        if let Ok(mut s) = self.state.lock() {
            *s = None;
        }
        self.closed.lock().unwrap_or_else(|p| p.into_inner()).clear(); // 새 보조는 빈 캐시로 시작한다
    }

    /// 지금 떠 있는 보조의 PID(시험·진단용).
    pub fn pid(&self) -> Option<u32> {
        self.state.lock().ok()?.as_ref()?.pid()
    }

    /// 지금 서비스가 띄운 횟수(재시작 포함, `shutdown` 하면 0 부터). 서비스가 아직 없으면 0 — 신뢰하지 않은 문서에서 보조를 띄우지 않았다는 시험이 쓴다.
    pub fn spawns(&self) -> u32 {
        self.state.lock().ok().and_then(|s| s.as_ref().map(UserFuncService::spawns)).unwrap_or(0)
    }
}

fn cancelled_failure() -> UserCallFailure {
    UserCallFailure::new("cancelled", "계산이 취소되었습니다")
}

impl UserFuncEngine for UserFuncHost {
    /// 문서 없는 호출(scope 0, 시험·직접 호출). 문서가 부르는 길은 [`DocSym`](crate::DocSym) 가 문서 번호를 달아 `call_in` 을 부른다.
    fn call(&self, call: &UserCall<'_>, cancelled: &dyn Fn() -> bool) -> Result<f64, UserCallFailure> {
        self.call_in(0, call, cancelled)
    }
}

impl UserFuncHost {
    /// `scope` = 문서 번호: 보조는 같은 (문서, 경로)의 모듈만 나눠 쓴다 — 다른 문서가 같은 내용의 파일을 써도 전역 상태가 섞이지 않는다.
    pub(crate) fn call_in(&self, scope: u64, call: &UserCall<'_>, cancelled: &dyn Fn() -> bool) -> Result<f64, UserCallFailure> {
        let Some(config) = self.config.clone() else { return Err(UserCallFailure::new("unsupported", NO_ENGINE)) };
        // 다른 호출이 보조를 쥐고 있으면 기다리되, 기다리는 동안에도 취소를 본다.
        let mut state = loop {
            match self.state.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(p)) => {
                    let mut guard = p.into_inner();
                    *guard = None; // 호출 스레드가 죽은 채 끝난 서비스는 믿지 않는다
                    break guard;
                }
                Err(TryLockError::WouldBlock) if cancelled() => return Err(cancelled_failure()),
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(2)),
            }
        };
        let service = state.get_or_insert_with(|| UserFuncService::new(config));
        let closed = std::mem::take(&mut *self.closed.lock().unwrap_or_else(|p| p.into_inner()));
        for scope in closed {
            service.forget(scope); // 보조가 안 떠 있으면 아무것도 안 한다
        }
        let flag = service.cancel_handle();
        let request = Call { scope, path: call.path, fingerprint: call.fingerprint, source: call.source, function: call.function, args: call.args };
        let (tx, rx) = mpsc::channel();
        // 서비스는 다른 스레드에서 돌리고, 부른 스레드는 중지 신호를 지켜본다(신호가 켜지면 서비스가 프로세스 트리를 끈다). 결과는 오는 즉시 받는다.
        let outcome = std::thread::scope(|s| {
            s.spawn(move || {
                let _ = tx.send(service.call(&request));
            });
            loop {
                match rx.recv_timeout(Duration::from_millis(2)) {
                    Ok(result) => break Some(result),
                    Err(mpsc::RecvTimeoutError::Timeout) if cancelled() => flag.store(true, Ordering::SeqCst),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break None,
                }
            }
        });
        flag.store(false, Ordering::SeqCst); // 결과와 겹쳐 켜진 낡은 중지 신호가 다음 호출을 끊지 않게
        outcome
            .ok_or_else(|| UserCallFailure::new("py_protocol", "사용자 함수 호출 스레드가 죽었습니다"))?
            .map_err(|e| UserCallFailure::new(&e.code, e.message))
    }
}
