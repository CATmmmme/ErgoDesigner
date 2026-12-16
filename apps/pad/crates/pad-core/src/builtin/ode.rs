//! 상미분방정식 함수: `rkfixed`·`rkadapt`·`Radau`·`Adams`·`Bulstoer`(초기값), `sbval`·`bvalfit`(경계값, 사격법). pad-num `ode` 연결.
//! 이름·인수 순서는 PTC Mathcad 를 따른다(`rkfixed(y, x1, x2, npoints, D)` 꼴, 우변은 `D(x, y)` 함수 값이 열벡터 y 를 받아 도함수 벡터를 돌려준다).
//! https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/ode_solvers.html
//!
//! - `rkfixed`·`rkadapt`·`Radau`·`Adams`·`Bulstoer(y, x1, x2, npoints, D)`: (npoints+1)×(n+1) 표(열 0 = x, 열 1.. = y 성분, 첫 행 = 초기값).
//!   `Radau` 는 강성 풀이기(Radau5)이고 Mathcad `BDF`·`AdamsBDF` 의 대체다(pad-num `ode` 머리말).
//! - `sbval(v, x1, x2, D, load, score)`: `load(x1, v)` 가 x1 의 전체 초기 벡터, `score(x2, y)` 가 x2 의 경계 조건 차이(0 이면 맞음). x1 에서 정해지지 않은 초기값 v 를 돌려준다.
//! - `bvalfit(v1, v2, x1, x2, xf, D, load1, load2, score)`: x1·x2 양쪽에서 xf 로 쏴 `score(xf, y)` 가 같게 하는 x1 쪽 초기값 v1 을 돌려준다.
//!
//! 단위: 표·벡터가 열마다 단위가 다를 수 있어 결과 행렬에 한 단위를 못 얹으므로 모든 인수·함수 값은 무차원만 받는다(`unit_mismatch`, 2D PDE 와 같은 규칙).
//! 허용오차: 풀이기 기본값 그대로(pad-num `OdeTol`·`ShootOpts`) — 문서 옵션(TOL)으로 바꾸는 연결은 갈래 docopts 가 한다.
use super::convert::{CancelBridge, func_value, mat_value, num_error, real_vec, scalar_value, vec_value};
use crate::{
    Value,
    value::{MAX_ELEMENTS, Work, error, resource_limit},
};
use pad_num::{
    NumError,
    ode::{self, OdeTol, ShootOpts},
};
use pad_units::Meta;
use std::{
    cell::RefCell,
    sync::{
        Mutex,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

pub(super) const NAMES: &[&str] = &["rkfixed", "rkadapt", "Radau", "Adams", "Bulstoer", "sbval", "bvalfit"];

/// 사용자 함수 호출 한 번. 함수 안에서 난 오류 값은 첫 것만 담아 두었다가 풀이가 끝난 뒤 돌려준다(pad-num 의 `NumError` 로는 code 가 사라진다 — `Callback` 과 같은 방식).
pub(super) struct Host<'w, 'e> {
    work: &'w Work<'e>,
    bridge: CancelBridge,
    err: RefCell<Option<Value>>,
    /// 사격법용: 함수 값 오류를 그 시도의 실패로만 받고 다음 시도를 막지 않는다(풀이기가 보폭을 줄여 이어 간다).
    retry: bool,
}

impl<'w, 'e> Host<'w, 'e> {
    /// 첫 오류가 굳어 이후 호출을 모두 거절한다(풀이기가 첫 오류에서 멈추는 풀이용).
    pub(super) fn new(work: &'w Work<'e>) -> Self {
        Self { work, bridge: CancelBridge::new(), err: RefCell::new(None), retry: false }
    }

    /// 시도마다 실패할 수 있는 풀이(`sbval`·`bvalfit`)용. 오류는 마지막 것만 담고, 풀이가 끝내 실패할 때만 돌려준다.
    fn retrying(work: &'w Work<'e>) -> Self {
        Self { retry: true, ..Self::new(work) }
    }

    pub(super) fn token(&self) -> pad_num::Cancel<'_> {
        self.bridge.token()
    }

    /// 함수를 부르고 값을 한 번 더 `read` 로 읽는다. 오류는 담고 pad-num 오류로 돌려 풀이를 멈춘다.
    pub(super) fn run<T>(&self, f: &dyn Fn(&[Value]) -> Value, args: &[Value], read: impl FnOnce(Value) -> Result<T, Value>) -> pad_num::Result<T> {
        self.bridge.poll(self.work);
        if !self.retry && self.err.borrow().is_some() {
            return Err(NumError::Domain("앞선 함수 값 오류".into()));
        }
        read(f(args)).map_err(|e| {
            if self.retry {
                *self.err.borrow_mut() = Some(e);
            } else {
                self.err.borrow_mut().get_or_insert(e);
            }
            NumError::Domain("함수 값 오류".into())
        })
    }

    /// `f(x, y)` → 벡터.
    pub(super) fn vector(&self, f: &dyn Fn(&[Value]) -> Value, args: &[Value]) -> pad_num::Result<Vec<f64>> {
        self.run(f, args, |v| dimensionless_vec(self.work, &v))
    }

    /// pad-num 결과를 오류 값으로. 함수 안에서 난 오류가 있으면 그것이 먼저다.
    /// 다시 시도하는 풀이는 풀이가 성공하면 중간 오류를 버리고, 취소는 담긴 오류보다 먼저 알린다.
    pub(super) fn finish<T>(&self, r: pad_num::Result<T>) -> Result<T, Value> {
        match (self.err.borrow_mut().take(), r) {
            (_, Err(NumError::Cancelled)) if self.retry => Err(num_error(NumError::Cancelled)),
            (Some(e), Err(_)) => Err(e),
            (Some(e), Ok(_)) if !self.retry => Err(e),
            (_, r) => r.map_err(num_error),
        }
    }
}

/// 무차원 실수 벡터(행·열 하나, 스칼라는 길이 1). 오류 값이면 그대로 돌려준다.
pub(super) fn dimensionless_vec(work: &Work<'_>, v: &Value) -> Result<Vec<f64>, Value> {
    if v.is_error() {
        return Err(v.clone());
    }
    let (x, meta) = if matches!(v, Value::Quantity { .. } | Value::Complex { .. }) {
        let (x, meta) = v.real()?;
        (vec![x], meta)
    } else {
        real_vec(work, v)?
    };
    if !meta.dim.is_dimensionless() {
        return Err(error("unit_mismatch", "ODE·PDE 함수의 인수·값은 무차원이어야 합니다"));
    }
    Ok(x)
}

/// 1 이상의 정수(점 수). 상한은 값 원소 수 상한과 같다.
pub(super) fn count(v: &Value, what: &str) -> Result<usize, Value> {
    let n = v.real_number()?;
    if n.fract() != 0.0 || !(1.0..=MAX_ELEMENTS as f64).contains(&n) {
        return Err(error("domain_error", format!("{what} 은 1 이상의 정수여야 합니다")));
    }
    Ok(n as usize)
}

/// Radau5(russell_ode radau5.rs 124~150)는 상태 수 n 에 대해 n×n 크기로 잡는 COO 행렬 셋(야코비안·실수 K·복소 K, 원소당 16·16·24 바이트)을 풀이를 띄울 때 할당한다 —
/// 출력 표 크기만 보면 n=19998 에서 약 22 GB 를 놓친다. 행렬 원소 수 n² 를 값 원소 수 상한(`MAX_ELEMENTS`)과 같은 기준으로 막는다(n ≤ 4096, 약 0.9 GB).
pub(crate) fn stiff_state_limit(n: usize) -> Result<(), Value> {
    if n.saturating_mul(n) > MAX_ELEMENTS { Err(resource_limit()) } else { Ok(()) }
}

/// 풀이기를 따로 띄운 스레드에서 돌리고 사용자 함수는 부른 스레드(평가기가 있는 쪽)가 대신 부른다.
/// Radau5·`numol` 은 우변이 `Send + Sync` 여야 하는데 평가 기계(`Work`)는 그렇지 않다 — 요청·응답을 채널로 주고받아 안전한 코드만으로 잇는다.
pub(crate) struct Remote<Q> {
    tx: Sender<Q>,
    rx: Mutex<Receiver<pad_num::Result<Vec<f64>>>>,
}

impl<Q> Remote<Q> {
    /// 요청 하나를 보내고 답을 기다린다. 부른 쪽이 사라졌으면 `Cancelled`.
    pub(crate) fn ask(&self, q: Q) -> pad_num::Result<Vec<f64>> {
        let rx = self.rx.lock().map_err(|_| NumError::Cancelled)?;
        self.tx.send(q).map_err(|_| NumError::Cancelled)?;
        rx.recv().map_err(|_| NumError::Cancelled)?
    }
}

/// 풀이기 스레드 스택. 기본(2 MiB)은 Radau5 의 희소 분해에 빠듯해 넉넉히 준다 — 가상 주소만 잡는다.
const SOLVER_STACK: usize = 32 << 20;

pub(crate) fn offload<Q: Send, R: Send>(
    solve: impl FnOnce(&Remote<Q>) -> R + Send,
    mut serve: impl FnMut(Q) -> pad_num::Result<Vec<f64>>,
) -> Result<R, Value> {
    let (qtx, qrx) = channel();
    let (atx, arx) = channel();
    // move: 패닉으로 풀려 나갈 때도 응답 송신자 `atx` 가 scope 가 스레드를 기다리기 전에 닫혀, `recv()` 에서 기다리던 풀이 스레드가 깨어 끝난다.
    thread::scope(move |s| {
        let h = thread::Builder::new()
            .stack_size(SOLVER_STACK)
            .spawn_scoped(s, move || solve(&Remote { tx: qtx, rx: Mutex::new(arx) }))
            .map_err(|e| error("resource_limit", format!("풀이 스레드를 만들 수 없습니다: {e}")))?;
        // 풀이기가 끝나면 Remote 가 사라져 요청 채널이 닫힌다.
        for q in qrx {
            if atx.send(serve(q)).is_err() {
                break;
            }
        }
        h.join().map_err(|_| error("domain_error", "풀이기가 비정상 종료했습니다"))
    })
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], origin: &Value) -> Result<Value, Value> {
    match (name, args) {
        ("rkfixed" | "rkadapt" | "Radau" | "Adams" | "Bulstoer", [y, x1, x2, n, d]) => table(work, name, [y, x1, x2, n], d, origin),
        ("sbval", [v, x1, x2, d, load, score]) => {
            let (v, x1, x2) = (dimensionless_vec(work, v)?, x1.real_number()?, x2.real_number()?);
            let host = Host::retrying(work);
            let (d, load, score) = (func_value(work, d, origin)?, func_value(work, load, origin)?, func_value(work, score, origin)?);
            let r = ode::sbval(
                &v,
                x1,
                x2,
                &|x: f64, y: &[f64]| host.vector(&d, &[scalar(x), column(work, y)]),
                &|x: f64, w: &[f64]| host.vector(&load, &[scalar(x), column(work, w)]),
                &|x: f64, y: &[f64]| host.vector(&score, &[scalar(x), column(work, y)]),
                &ShootOpts::default(),
                host.token(),
            );
            Ok(vec_value(work, &host.finish(r)?, Meta::default()))
        }
        ("bvalfit", [v1, v2, x1, x2, xf, d, load1, load2, score]) => {
            let (v1, v2) = (dimensionless_vec(work, v1)?, dimensionless_vec(work, v2)?);
            let (x1, x2, xf) = (x1.real_number()?, x2.real_number()?, xf.real_number()?);
            let host = Host::retrying(work);
            let (d, l1, l2, score) = (func_value(work, d, origin)?, func_value(work, load1, origin)?, func_value(work, load2, origin)?, func_value(work, score, origin)?);
            let r = ode::bvalfit(
                &v1,
                &v2,
                x1,
                x2,
                xf,
                &|x: f64, y: &[f64]| host.vector(&d, &[scalar(x), column(work, y)]),
                &|x: f64, w: &[f64]| host.vector(&l1, &[scalar(x), column(work, w)]),
                &|x: f64, w: &[f64]| host.vector(&l2, &[scalar(x), column(work, w)]),
                &|x: f64, y: &[f64]| host.vector(&score, &[scalar(x), column(work, y)]),
                &ShootOpts::default(),
                host.token(),
            );
            Ok(vec_value(work, &host.finish(r)?, Meta::default()))
        }
        _ => Err(super::arity(name)),
    }
}

fn scalar(x: f64) -> Value {
    scalar_value(x, Meta::default())
}

fn column(work: &Work<'_>, v: &[f64]) -> Value {
    vec_value(work, v, Meta::default())
}

/// 초기값 풀이 다섯 가지: 인수 `[y, x1, x2, npoints]` 와 우변 `D`.
fn table(work: &Work<'_>, name: &str, [y, x1, x2, n]: [&Value; 4], d: &Value, origin: &Value) -> Result<Value, Value> {
    let (y0, x1, x2, n) = (dimensionless_vec(work, y)?, x1.real_number()?, x2.real_number()?, count(n, "npoints")?);
    // 표를 할당하기 전에 크기를 본다(pad-num 이 (n+1)×(성분+1) 행렬을 먼저 만든다).
    if (n + 1).saturating_mul(y0.len() + 1) > MAX_ELEMENTS {
        return Err(resource_limit());
    }
    if name == "Radau" {
        stiff_state_limit(y0.len())?;
    }
    let f = func_value(work, d, origin)?;
    let host = Host::new(work);
    let rhs = |x: f64, y: &[f64]| host.vector(&f, &[scalar(x), column(work, y)]);
    let tol = OdeTol::default();
    let r = match name {
        "rkfixed" => ode::rkfixed(&y0, x1, x2, n, &rhs, host.token()),
        "rkadapt" => ode::rkadapt(&y0, x1, x2, n, &rhs, tol, host.token()),
        "Adams" => ode::adams(&y0, x1, x2, n, &rhs, tol, host.token()),
        "Bulstoer" => ode::bulstoer(&y0, x1, x2, n, &rhs, tol, host.token()),
        _ => {
            let token = host.token();
            offload(
                move |remote: &Remote<(f64, Vec<f64>)>| ode::radau(&y0, x1, x2, n, &|x, y: &[f64]| remote.ask((x, y.to_vec())), tol, token),
                |(x, y)| rhs(x, &y),
            )?
        }
    };
    Ok(mat_value(work, &host.finish(r)?, Meta::default()))
}
