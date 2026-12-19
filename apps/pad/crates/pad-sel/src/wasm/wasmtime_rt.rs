//! wasmtime(JIT)로 팩 WASM 을 돌린다 — 제품 실행기(오디세이 2026-11-21). `wasmi_rt` 와 같은 뜻의 가둠: 연료·메모리·표·호출(스택) 깊이, 가져오기·시작 함수 금지.
//! 연료는 호출마다 `max_fuel` 로 채워 부른다(조각 없음). 연료 위에 **벽시계 상한**(`Limits::max_wall`)을 epoch 중단으로 건다(M8-R1 A3): 엔진마다 epoch 를 올리는 시계 스레드(아래 `ticker`)가 50 ms 마다 칸을 올리고,
//! 호출 앞에서 마감까지 남은 시간만큼의 칸을 마감으로 정하면 넘는 호출은 `Trap::Interrupt` 로 끊겨 `Fail::Timeout` 이 된다. 칸 단위라 상한은 ±50 ms 오차가 있다.
//! 대량 메모리 명령(`memory.fill`·`memory.copy`)은 epoch 를 시작 때만 보지만 연료는 바이트당 1 로 센다(wasmtime 51 기본 `OperatorCost::variable`) — 한 명령이 한도 메모리(64 MiB 기본)를 훑는 시간은 연료와 선형 메모리 상한이 묶는다.
//! features 는 `std`·`runtime`·`cranelift` 뿐이다(네트워크·WASI·async 없음).
use super::host::{Compiled, Export, Fail, Limits, Machine, check_range, has_start_section};
use std::time::{Duration, Instant};
use wasmtime::{Config, Engine, Extern, Func, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder, Trap, Val};

/// epoch 한 칸의 길이. 벽시계 상한은 이 칸 수로 정해진다.
const TICK: Duration = Duration::from_millis(50);

/// epoch 시계(M8-R1 A3): 호출이 하나라도 도는 동안에만 등록된 엔진의 epoch 를 `TICK` 마다 올린다. 놀 때는 조건 변수에서 잠자므로 대기 중 비용이 없다.
mod ticker {
    use super::{Engine, Fail, TICK};
    use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
    use wasmtime::EngineWeak;

    #[derive(Default)]
    struct State {
        engines: Vec<EngineWeak>,
        inflight: usize,
    }

    struct Ticker {
        state: Mutex<State>,
        wake: Condvar,
    }

    impl Ticker {
        fn lock(&self) -> MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    fn get() -> Result<&'static Arc<Ticker>, Fail> {
        static TICKER: OnceLock<Option<Arc<Ticker>>> = OnceLock::new();
        TICKER
            .get_or_init(|| {
                let ticker = Arc::new(Ticker { state: Mutex::new(State::default()), wake: Condvar::new() });
                let thread = ticker.clone();
                std::thread::Builder::new().name("pad-sel-wasm-clock".into()).spawn(move || loop {
                    let mut state = thread.lock();
                    while state.inflight == 0 {
                        state = thread.wake.wait(state).unwrap_or_else(PoisonError::into_inner);
                    }
                    state.engines.retain(|weak| weak.upgrade().map(|engine| engine.increment_epoch()).is_some());
                    drop(state);
                    std::thread::sleep(TICK);
                }).ok().map(|_| ticker)
            })
            .as_ref()
            .ok_or_else(|| Fail::Abi("시간 감시 스레드를 띄우지 못했습니다".into()))
    }

    /// 새 엔진을 시계에 올린다(엔진이 없어지면 시계가 알아서 뺀다).
    pub(super) fn register(engine: &Engine) -> Result<(), Fail> {
        get()?.lock().engines.push(engine.weak());
        Ok(())
    }

    /// 호출이 도는 동안 쥔다 — 쥐고 있는 동안 시계가 간다.
    pub(super) struct InFlight(&'static Ticker);

    impl InFlight {
        pub(super) fn new() -> Result<InFlight, Fail> {
            let ticker = get()?;
            let mut state = ticker.lock();
            state.inflight += 1;
            if state.inflight == 1 {
                ticker.wake.notify_one();
            }
            Ok(InFlight(ticker))
        }
    }

    impl Drop for InFlight {
        fn drop(&mut self) {
            let mut state = self.0.lock();
            state.inflight = state.inflight.saturating_sub(1);
        }
    }
}

fn trapped(e: &wasmtime::Error) -> Fail {
    match e.downcast_ref::<Trap>() {
        Some(Trap::OutOfFuel) => Fail::Fuel,
        Some(Trap::Interrupt) => Fail::Timeout,
        Some(t) => Fail::Trap(t.to_string()),
        None => {
            let m = e.to_string();
            if m.contains("grow") || (m.contains("memory") && m.contains("limit")) {
                Fail::Memory
            } else {
                Fail::Trap(m)
            }
        }
    }
}

pub(super) struct WasmtimeCompiled {
    engine: Engine,
    module: Module,
    limits: Limits,
}

pub(super) fn config(l: &Limits) -> Config {
    let mut c = Config::new();
    c.consume_fuel(true).epoch_interruption(true).max_wasm_stack(l.max_stack_bytes);
    // SIMD 를 끈다: wasmi 도 SIMD 모듈은 거절하고(기능 없이 빌드), wasmtime 의 relaxed SIMD 는 기본이 켜짐·CPU 마다 결과가 다를 수 있는 비결정 쪽이다(`relaxed_simd_deterministic` 기본 false).
    c.wasm_simd(false).wasm_relaxed_simd(false);
    c.wasm_backtrace_max_frames(None);
    c
}

/// 모듈을 검증·컴파일한다(시작 때 약 0.3 s — 호출자가 화면을 막지 않는 스레드에서 부른다). import 가 하나라도 있거나 시작 함수가 있으면 거절한다.
pub(super) fn compile(wasm: &[u8], limits: Limits) -> Result<WasmtimeCompiled, Fail> {
    if has_start_section(wasm) {
        return Err(Fail::Abi("시작 함수가 있는 모듈은 실행하지 않습니다".into()));
    }
    let engine = Engine::new(&config(&limits)).map_err(|e| Fail::Abi(e.to_string()))?;
    let module = Module::new(&engine, wasm).map_err(|e| Fail::Abi(format!("올바른 WASM 바이너리가 아닙니다: {e}")))?;
    if let Some(import) = module.imports().next() {
        return Err(Fail::Abi(format!("가져오기('{}.{}')가 있는 모듈은 실행하지 않습니다 — 호스트·WASI 함수를 주지 않는 팩만 받습니다", import.module(), import.name())));
    }
    ticker::register(&engine)?;
    Ok(WasmtimeCompiled { engine, module, limits })
}

impl Compiled for WasmtimeCompiled {
    fn instantiate(&self) -> Result<Box<dyn Machine>, Fail> {
        let l = self.limits;
        let limits = StoreLimitsBuilder::new()
            .memory_size(l.max_memory)
            .table_elements(10_000)
            .instances(1)
            .tables(1)
            .memories(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store: Store<StoreLimits> = Store::new(&self.engine, limits);
        store.limiter(|x| x);
        store.set_fuel(l.max_fuel).map_err(|e| Fail::Abi(e.to_string()))?;
        store.set_epoch_deadline(1 << 32); // 호출 앞마다 마감에 맞춰 다시 정한다(`invoke`) — 인스턴스를 찍는 동안은 wasm 코드가 돌지 않는다
        let instance: Instance = Linker::<StoreLimits>::new(&self.engine).instantiate(&mut store, &self.module).map_err(|e| trapped(&e))?;
        let mut func = |name: &str| match instance.get_export(&mut store, name) {
            Some(Extern::Func(f)) => Ok(f),
            _ => Err(Fail::Abi(format!("내보내기 '{name}' 이(가) 없다"))),
        };
        let (abi, alloc, free, call, load, info) =
            (func("pack_abi_version")?, func("pack_alloc")?, func("pack_free")?, func("pack_call")?, func("pack_load_catalog")?, func("pack_info")?);
        let memory = match instance.get_export(&mut store, "memory") {
            Some(Extern::Memory(m)) => m,
            _ => return Err(Fail::Abi("내보내기 'memory' 가 없다".into())),
        };
        Ok(Box::new(WasmtimeMachine { store, memory, abi, alloc, free, call, load, info, limits: l, used: 0, deadline: Instant::now() + l.max_wall, fuel_cap: None }))
    }
}

struct WasmtimeMachine {
    store: Store<StoreLimits>,
    memory: Memory,
    abi: Func,
    alloc: Func,
    free: Func,
    call: Func,
    load: Func,
    info: Func,
    limits: Limits,
    used: u64,
    /// 이 시각을 넘기면 호출을 끊는다(`Machine::set_deadline`).
    deadline: Instant,
    /// 요청 이름별 연료 한도가 있으면 그 값(`Machine::set_fuel_limit`) — 없으면 `limits.max_fuel`.
    fuel_cap: Option<u64>,
}

impl WasmtimeMachine {
    /// 호출마다 연료를 `max_fuel` 로 채워 부른다(호출 하나의 총량 상한). 쓴 연료는 `used` 에 쌓는다(트랩으로 끝난 호출도).
    fn invoke(&mut self, func: Func, args: &[Val], out: &mut [Val]) -> Result<(), Fail> {
        let max = self.fuel_cap.unwrap_or(self.limits.max_fuel);
        let left = self.deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or(Fail::Timeout)?;
        self.store.set_fuel(max).map_err(|e| Fail::Abi(e.to_string()))?;
        // 마감까지 남은 시간을 칸 수로(올림 없이 한 칸 더) — 시계가 도는 동안 그 칸 수가 지나면 `Trap::Interrupt`.
        self.store.set_epoch_deadline(u64::try_from(left.as_millis() / TICK.as_millis()).unwrap_or(u64::MAX).saturating_add(1));
        let _running = ticker::InFlight::new()?;
        let result = func.call(&mut self.store, args, out).map_err(|e| trapped(&e));
        let left = self.store.get_fuel().unwrap_or(0);
        self.used = self.used.saturating_add(max.saturating_sub(left));
        result
    }
}

impl Machine for WasmtimeMachine {
    fn abi_version(&mut self) -> Result<u32, Fail> {
        let mut out = [Val::I32(0)];
        self.invoke(self.abi, &[], &mut out)?;
        match out[0] {
            Val::I32(v) => Ok(v as u32),
            _ => Err(Fail::Abi("pack_abi_version 결과가 i32 가 아니다".into())),
        }
    }

    fn alloc(&mut self, len: u32) -> Result<u32, Fail> {
        let mut out = [Val::I32(0)];
        self.invoke(self.alloc, &[Val::I32(len as i32)], &mut out)?;
        match out[0] {
            Val::I32(ptr) => Ok(ptr as u32),
            _ => Err(Fail::Abi("pack_alloc 결과가 i32 가 아니다".into())),
        }
    }

    fn free(&mut self, ptr: u32, len: u32) -> Result<(), Fail> {
        self.invoke(self.free, &[Val::I32(ptr as i32), Val::I32(len as i32)], &mut [])
    }

    fn write(&mut self, ptr: u32, bytes: &[u8]) -> Result<(), Fail> {
        self.memory.write(&mut self.store, ptr as usize, bytes).map_err(|e| Fail::Abi(format!("선형 메모리 쓰기: {e}")))
    }

    fn read(&self, ptr: u32, len: u32) -> Result<Vec<u8>, Fail> {
        check_range(ptr, len, self.memory.data_size(&self.store))?;
        let mut buf = vec![0u8; len as usize];
        self.memory.read(&self.store, ptr as usize, &mut buf).map_err(|e| Fail::Abi(format!("선형 메모리 읽기: {e}")))?;
        Ok(buf)
    }

    fn call(&mut self, export: Export, args: [u32; 4]) -> Result<u64, Fail> {
        let func = if export == Export::Call { self.call } else { self.load };
        let vals = args.map(|a| Val::I32(a as i32));
        let mut out = [Val::I64(0)];
        self.invoke(func, &vals, &mut out)?;
        match out[0] {
            Val::I64(v) => Ok(v as u64),
            _ => Err(Fail::Abi("결과가 i64 가 아니다".into())),
        }
    }

    fn info(&mut self) -> Result<u64, Fail> {
        let mut out = [Val::I64(0)];
        self.invoke(self.info, &[], &mut out)?;
        match out[0] {
            Val::I64(v) => Ok(v as u64),
            _ => Err(Fail::Abi("pack_info 결과가 i64 가 아니다".into())),
        }
    }

    fn set_deadline(&mut self, at: Instant) {
        self.deadline = at;
    }

    fn set_fuel_limit(&mut self, max: Option<u64>) {
        self.fuel_cap = max;
    }

    fn take_fuel(&mut self) -> u64 {
        std::mem::take(&mut self.used)
    }

    fn memory_bytes(&self) -> usize {
        self.memory.data_size(&self.store)
    }
}
