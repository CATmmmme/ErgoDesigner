//! 계산 제어(W4-8 X8): 휘발 함수. 값이 입력이 아니라 실행 시각에 달린 함수는 전체 다시 계산(F5) 때만 다시 평가된다
//! (증분 재계산은 지문이 같은 영역을 다시 평가하지 않는다 — engine.rs).
//! `time(z)`: PTC Mathcad Prime 12 "Timing Execution" — 상대 시스템 시간을 돌려주고 인수 z 는 값에 영향이 없다(실행 시간 재기용).
//! 단위·기준 시각은 도움말에 없어 `[사용자 2026-11-09]`: 초(s), 프로세스 안 첫 호출 시각이 0.
use super::{arity, convert::scalar_value};
use crate::{Value, value::Work};
use pad_units::{Axis, Dim, Meta};
use std::{sync::OnceLock, time::Instant};

pub(super) const NAMES: &[&str] = &["time"];

/// 전체 다시 계산 때만 값이 바뀌는 함수. 새 휘발 함수는 `NAMES` 와 여기에 함께 더한다.
const VOLATILE: &[&str] = &["time"];

pub(crate) fn volatile(name: &str) -> bool {
    VOLATILE.contains(&name)
}

pub(super) fn call(_: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    static START: OnceLock<Instant> = OnceLock::new();
    match (name, args) {
        ("time", [_]) => Ok(scalar_value(
            START.get_or_init(Instant::now).elapsed().as_secs_f64(),
            Meta::linear(Dim::base(Axis::Time)),
        )),
        _ => Err(arity(name)),
    }
}
