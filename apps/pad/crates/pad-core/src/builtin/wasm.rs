//! WASM 플러그인 호출(W9-3 P5-UF2, Q-WA ① wasmi `[사용자 note-0371]`): `wasm_call("파일.wasm", "함수", 인자…)` `[AI 제안]`(이름).
//! 파일 통로는 파일 함수와 같다 — 엔진이 식의 글 상수 경로를 뽑고(`FileKind::Wasm`) 호스트가 include 와 같은 경로 검사로 읽어 `FileValue::Bytes` 로 넣는다.
//! 신뢰하지 않은 문서(`code_allowed` 가 false)는 실행하지 않고 `unsupported`(program·파일 함수와 같은 규칙).
//!
//! 형 `[AI 제안]`: 인자·결과는 f64 스칼라뿐이다 — 무차원 실수만 받고(단위 값은 `unit_mismatch`), 내보낸 함수가 (f64…)→f64 가 아니면 거절한다.
//! i32·i64·메모리 주고받기·글·행렬은 하지 않는다(필요해지면 새 갈래). 호출마다 새 인스턴스를 만든다 — 호출 사이에 남는 상태가 없어 같은 인자는 같은 값이다.
//! 가둠 `[AI 제안]`: 가져오기(import)가 하나라도 있는 모듈은 거절(WASI·호스트 함수 없음) · start 함수 거절(만들 때 코드가 돌지 않게) ·
//! 연료 총량·메모리 크기·표 크기·스택 깊이·스택 높이·파일 크기 상한 · 연료를 조각으로 나눠 조각 사이마다 취소를 확인한다.
//! 모듈은 읽을 때마다 `Module::new`(검증 포함)로 검증하고, 같은 바이트(지문 + 전체 비교)일 때만 검증·번역한 모듈을 다시 쓴다.
use super::{arity, convert::scalar_value, fileio::{BLOCKED, loaded_file}};
use crate::{
    Value,
    files::{FileKind, FileValue, MAX_WASM_BYTES},
    value::{Work, error},
};
use pad_units::Meta;
use std::sync::{Arc, Mutex};
use wasmi::{CompilationMode, Config, EnforcedLimits, Engine, Extern, Linker, Module, ResumableCall, Store, StoreLimits, StoreLimitsBuilder, TrapCode, Val, ValType};

pub(super) const NAMES: &[&str] = &["wasm_call"];

/// 한 호출이 쓸 수 있는 연료 총량 `[AI 제안]` — 연료 1 = 명령 하나 안팎. 시험 `edge_infinite_loop_ends_in_fuel_limit` 로 잰 무한 반복의 종료 시간
/// (2026-11-16, 리눅스): release(LTO 끔) 0.53초 ≈ 초당 1.9억 명령, 디버그 빌드 10.0초. 총량이 곧 한 호출의 최악 시간 상한이라 release 기준 약 0.5초로 잡았다.
const MAX_FUEL: u64 = 100_000_000;
/// 연료를 이 크기 조각으로 나눠 주고 조각이 다 닳을 때마다 취소를 확인한다 `[AI 제안]`(취소 반응은 조각 하나를 도는 시간 안쪽).
const FUEL_SLICE: u64 = 1_000_000;
/// 선형 메모리 상한 `[AI 제안]`: 16 MiB(256쪽). 숫자 계산 플러그인의 작업 배열에 넉넉하고, 한 호출이 PC 메모리를 잡아먹지 못하게 한다.
const MAX_MEMORY_BYTES: usize = 16 * 1024 * 1024;
/// 표(table) 원소 상한 `[AI 제안]` — 간접 호출 표 정도만 필요하다.
const MAX_TABLE_ELEMENTS: usize = 10_000;
/// 호출 깊이 상한 `[AI 제안]`(wasmi 기본 1000) — 재귀로 푸는 숫자 함수도 수십 단계라 200 이면 충분하다.
const MAX_CALL_DEPTH: usize = 200;
/// 값 스택 높이 상한(바이트) `[AI 제안]`(wasmi 기본 1,000,000).
const MAX_STACK_BYTES: usize = 256 * 1024;
/// 같은 문서가 여러 플러그인을 쓸 때를 위한 모듈 캐시 크기.
const CACHE_LEN: usize = 8;

fn fail(message: impl Into<String>) -> Value {
    error("wasm_error", message)
}

fn limit(message: impl Into<String>) -> Value {
    error("wasm_limit", message)
}

/// 모듈마다 엔진 하나 — wasmi 2.0.0 의 코드 저장소(`CodeMap`)는 더하기만 해서 엔진 하나를 오래 쓰면 캐시에서 밀려난 모듈의 코드도 남는다.
/// 엔진을 모듈과 함께 두면 캐시에서 밀려날 때(쓰던 호출이 끝나면) 같이 버려진다.
/// 통째 번역(eager): 지연 번역은 첫 호출 때 번역 비용을 연료에서 빼서, 번역 비용이 연료 조각(`FUEL_SLICE`)보다 큰 정상 함수가 `wasm_limit` 으로 끝났다.
/// 번역 시간은 파일 크기 상한(`MAX_WASM_BYTES`)이 막는다.
struct Plugin {
    engine: Engine,
    module: Module,
}

#[cfg(test)]
static LIVE_PLUGINS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
impl Drop for Plugin {
    fn drop(&mut self) {
        LIVE_PLUGINS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

fn compile(bytes: &[u8]) -> Result<Plugin, Value> {
    let mut config = Config::default();
    config
        .consume_fuel(true)
        .compilation_mode(CompilationMode::Eager)
        .allow_start_fn(false)
        .set_max_recursion_depth(MAX_CALL_DEPTH)
        .set_max_stack_height(MAX_STACK_BYTES)
        .enforced_limits(EnforcedLimits::strict());
    let engine = Engine::new(&config);
    let module = Module::new(&engine, bytes).map_err(|e| fail(format!("올바른 WASM 바이너리가 아닙니다: {e}")))?;
    if let Some(import) = module.imports().next() {
        return Err(fail(format!(
            "가져오기('{}.{}')가 있는 모듈은 실행하지 않습니다 — 호스트·WASI 함수를 주지 않는 플러그인만 받습니다",
            import.module(),
            import.name()
        )));
    }
    #[cfg(test)]
    LIVE_PLUGINS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(Plugin { engine, module })
}

struct Cached {
    fingerprint: u64,
    bytes: Vec<u8>,
    plugin: Arc<Plugin>,
}

/// 바이트 → 검증한 플러그인. 검증(`Module::new`)은 캐시에 없을 때마다 하고, 캐시는 지문이 같고 바이트도 같을 때만 쓴다.
fn module_of(bytes: &[u8], fingerprint: u64) -> Result<Arc<Plugin>, Value> {
    static CACHE: Mutex<Vec<Cached>> = Mutex::new(Vec::new());
    if bytes.len() > MAX_WASM_BYTES {
        return Err(limit(format!("플러그인 파일이 너무 큽니다({MAX_WASM_BYTES}바이트까지)")));
    }
    if let Ok(cache) = CACHE.lock()
        && let Some(hit) = cache.iter().find(|c| c.fingerprint == fingerprint && c.bytes == bytes)
    {
        return Ok(hit.plugin.clone());
    }
    let plugin = Arc::new(compile(bytes)?);
    if let Ok(mut cache) = CACHE.lock() {
        if cache.len() >= CACHE_LEN {
            cache.remove(0);
        }
        cache.push(Cached { fingerprint, bytes: bytes.to_vec(), plugin: plugin.clone() });
    }
    Ok(plugin)
}

fn fuel_limit() -> Value {
    limit("연료 상한을 넘었습니다(끝나지 않는 계산이거나 너무 큰 계산)")
}

/// 실행 중 오류 → 오류 값. 연료·스택·메모리 상한은 `wasm_limit`, 나머지(unreachable·0 나누기·범위 밖 접근 등)는 `wasm_error`.
fn trapped(e: &wasmi::Error) -> Value {
    match e.as_trap_code() {
        Some(TrapCode::OutOfFuel) => fuel_limit(),
        Some(TrapCode::StackOverflow) => limit(format!("호출이 너무 깊습니다({MAX_CALL_DEPTH}단계까지)")),
        Some(TrapCode::GrowthOperationLimited) => limit(format!("메모리·표 크기 상한을 넘었습니다(메모리 {} MiB, 표 {MAX_TABLE_ELEMENTS}칸까지)", MAX_MEMORY_BYTES >> 20)),
        _ => fail(format!("실행 중 오류: {e}")),
    }
}

fn execute(work: &Work<'_>, plugin: &Plugin, name: &str, args: &[f64]) -> Result<f64, Value> {
    let limits = StoreLimitsBuilder::new().memory_size(MAX_MEMORY_BYTES).table_elements(MAX_TABLE_ELEMENTS).instances(1).tables(1).memories(1).trap_on_grow_failure(true).build();
    let mut store: Store<StoreLimits> = Store::new(&plugin.engine, limits);
    store.limiter(|l| l);
    store.set_fuel(FUEL_SLICE).map_err(|e| fail(e.to_string()))?;
    let instance = Linker::<StoreLimits>::new(&plugin.engine).instantiate_and_start(&mut store, &plugin.module).map_err(|e| trapped(&e))?;
    let func = match instance.get_export(&store, name) {
        Some(Extern::Func(f)) => f,
        Some(_) => return Err(fail(format!("'{name}' 는 함수가 아닙니다"))),
        None => return Err(fail(format!("내보낸 함수 '{name}' 이(가) 없습니다"))),
    };
    let ty = func.ty(&store);
    if ty.params().len() != args.len() {
        return Err(error("arity_error", format!("'{name}' 은(는) 인자 {}개를 받는데 {}개를 넘겼습니다", ty.params().len(), args.len())));
    }
    if ty.params().iter().chain(ty.results()).any(|t| *t != ValType::F64) || ty.results().len() != 1 {
        return Err(fail(format!("'{name}' 의 꼴이 (f64…)→f64 가 아닙니다 — 인자·결과는 f64 하나씩만 받습니다")));
    }
    let inputs: Vec<Val> = args.iter().map(|x| Val::F64((*x).into())).collect();
    let mut out = [Val::F64(0.0.into())];
    let mut step = func.call_resumable(&mut store, &inputs, &mut out).map_err(|e| trapped(&e))?;
    let mut granted = FUEL_SLICE;
    loop {
        match step {
            ResumableCall::Finished => break,
            ResumableCall::OutOfFuel(pending) => {
                work.check()?;
                let next = FUEL_SLICE.max(pending.required_fuel());
                granted = granted.saturating_add(next);
                if granted > MAX_FUEL {
                    return Err(fuel_limit());
                }
                store.set_fuel(next).map_err(|e| fail(e.to_string()))?;
                step = pending.resume(&mut store, &mut out).map_err(|e| trapped(&e))?;
            }
            ResumableCall::HostTrap(_) => return Err(fail("호스트 함수가 없는 모듈이 호스트 오류를 냈습니다")),
        }
    }
    match out[0] {
        Val::F64(x) => Ok(x.to_float()),
        _ => Err(fail("결과가 f64 가 아닙니다")),
    }
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    if !work.env().code_allowed() {
        return Err(error("unsupported", BLOCKED));
    }
    work.check()?;
    let [Value::Str(path), Value::Str(func), numbers @ ..] = args else {
        return Err(if args.len() < 2 { arity(name) } else { error("type_error", "wasm_call 의 앞 두 인자(파일·함수 이름)는 글이어야 합니다") });
    };
    let xs: Vec<f64> = numbers.iter().map(Value::real_number).collect::<Result<_, _>>().map_err(|e| match e {
        Value::Error { ref code, .. } if code == "unit_mismatch" => error("unit_mismatch", "wasm_call 의 인자는 단위 없는 수여야 합니다 — 단위로 나눈 수를 넘기세요"),
        other => other,
    })?;
    let loaded: Arc<_> = loaded_file(work, FileKind::Wasm, path)?;
    let FileValue::Bytes(bytes) = loaded.value.as_ref().map_err(|e| error("file_error", e.clone()))? else {
        return Err(error("file_error", "WASM 해독 결과가 바이트가 아닙니다"));
    };
    let plugin = module_of(bytes, loaded.fingerprint)?;
    Ok(scalar_value(execute(work, &plugin, func, &xs)?, Meta::default()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    /// 내보낸 함수 `f`() → f64 하나만 있는 가장 작은 모듈. `k` 가 다르면 바이트가 다르다.
    fn tiny(k: u8) -> Vec<u8> {
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        out.extend([1, 5, 1, 0x60, 0, 1, 0x7C, 3, 2, 1, 0, 7, 5, 1, 1, b'f', 0, 0, 10, 13, 1, 11, 0, 0x44, k, 0, 0, 0, 0, 0, 0xF0, 0x3F, 0x0B]);
        out
    }

    /// 검토 pad-uf2-1 ①: 서로 다른 모듈을 캐시 크기보다 훨씬 많이 불러도 살아 있는 엔진·모듈(`Plugin`)은 캐시 크기를 넘지 않는다.
    /// 이 시험이 도는 시험 파일 안에서는 `wasm_call` 을 부르는 다른 시험이 없다(통합 시험은 따로 도는 파일).
    #[test]
    fn regression_evicted_modules_are_dropped_with_their_engines() {
        for k in 0..(3 * CACHE_LEN as u8) {
            let bytes = tiny(k);
            assert!(module_of(&bytes, u64::from(k)).is_ok_and(|p| p.module.exports().count() == 1));
        }
        assert_eq!(LIVE_PLUGINS.load(Ordering::SeqCst), CACHE_LEN);
    }
}
