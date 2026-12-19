//! wasmi 로 팩 WASM 을 돌린다(비트 교차 확인용 실행기, 해석 방식). 가둠 설정은 패드 플러그인 실행기(`pad-core/src/builtin/wasm.rs`)와 같은 도구 —
//! 연료 총량·조각·메모리·표·호출 깊이·값 스택 높이·`EnforcedLimits::strict()`·시작 함수 금지 — 에 값만 `Limits` 로 다르다.
use super::host::{Compiled, Export, Fail, Limits, Machine, check_range, has_start_section};
use std::time::Instant;
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, Extern, Func, Linker, Memory, Module, ResumableCall, Store, StoreLimits, StoreLimitsBuilder, TrapCode, Val,
};

fn trapped(e: &wasmi::Error) -> Fail {
    match e.as_trap_code() {
        Some(TrapCode::OutOfFuel) => Fail::Fuel,
        Some(TrapCode::GrowthOperationLimited) => Fail::Memory,
        _ if e.to_string().contains("resource limiter denied") => Fail::Memory,
        _ => Fail::Trap(e.to_string()),
    }
}

pub(super) struct WasmiCompiled {
    engine: Engine,
    module: Module,
    limits: Limits,
}

/// 모듈을 검증·번역한다. import 가 하나라도 있거나 시작 함수가 있으면 거절한다.
pub(super) fn compile(wasm: &[u8], limits: Limits) -> Result<WasmiCompiled, Fail> {
    if has_start_section(wasm) {
        return Err(Fail::Abi("시작 함수가 있는 모듈은 실행하지 않습니다".into()));
    }
    let mut config = Config::default();
    config
        .consume_fuel(true)
        // 통째 번역: 지연 번역은 첫 호출의 번역 비용을 연료에서 빼서 정상 함수가 연료 상한으로 끝날 수 있다(패드 플러그인 실행기와 같은 까닭).
        .compilation_mode(CompilationMode::Eager)
        .allow_start_fn(false)
        .set_max_recursion_depth(limits.max_call_depth)
        .set_max_stack_height(limits.max_stack_bytes)
        .enforced_limits(EnforcedLimits::strict());
    let engine = Engine::new(&config);
    let module = Module::new(&engine, wasm).map_err(|e| Fail::Abi(format!("올바른 WASM 바이너리가 아닙니다: {e}")))?;
    if let Some(import) = module.imports().next() {
        return Err(Fail::Abi(format!("가져오기('{}.{}')가 있는 모듈은 실행하지 않습니다 — 호스트·WASI 함수를 주지 않는 팩만 받습니다", import.module(), import.name())));
    }
    Ok(WasmiCompiled { engine, module, limits })
}

impl Compiled for WasmiCompiled {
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
        store.set_fuel(l.fuel_slice).map_err(|e| Fail::Abi(e.to_string()))?;
        let instance = Linker::<StoreLimits>::new(&self.engine).instantiate_and_start(&mut store, &self.module).map_err(|e| trapped(&e))?;
        let func = |store: &Store<StoreLimits>, name: &str| match instance.get_export(store, name) {
            Some(Extern::Func(f)) => Ok(f),
            _ => Err(Fail::Abi(format!("내보내기 '{name}' 이(가) 없다"))),
        };
        let memory = match instance.get_export(&store, "memory") {
            Some(Extern::Memory(m)) => m,
            _ => return Err(Fail::Abi("내보내기 'memory' 가 없다".into())),
        };
        Ok(Box::new(WasmiMachine {
            memory,
            abi: func(&store, "pack_abi_version")?,
            alloc: func(&store, "pack_alloc")?,
            free: func(&store, "pack_free")?,
            call: func(&store, "pack_call")?,
            load: func(&store, "pack_load_catalog")?,
            info: func(&store, "pack_info")?,
            store,
            limits: l,
            used: 0,
            deadline: Instant::now() + l.max_wall,
            fuel_cap: None,
        }))
    }
}

struct WasmiMachine {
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
    /// 이 시각을 넘기면 호출을 끊는다 — 연료 조각 사이에서 본다(`Machine::set_deadline`).
    deadline: Instant,
    /// 요청 이름별 연료 한도가 있으면 그 값(`Machine::set_fuel_limit`) — 없으면 `limits.max_fuel`.
    fuel_cap: Option<u64>,
}

impl WasmiMachine {
    /// 연료를 조각으로 나눠 주며 부른다. 총량이 `max_fuel` 을 넘으면 `Fail::Fuel`. 쓴 연료는 `used` 에 쌓는다.
    fn invoke(&mut self, func: Func, args: &[Val], out: &mut [Val]) -> Result<(), Fail> {
        let l = self.limits;
        if Instant::now() >= self.deadline {
            return Err(Fail::Timeout);
        }
        self.store.set_fuel(l.fuel_slice).map_err(|e| Fail::Abi(e.to_string()))?;
        let mut granted = l.fuel_slice;
        let mut step = func.call_resumable(&mut self.store, args, out).map_err(|e| trapped(&e));
        // 어느 길로 끝나든 쓴 만큼은 센다(트랩으로 끝난 호출도).
        let result = loop {
            match step {
                Ok(ResumableCall::Finished) => break Ok(()),
                Ok(ResumableCall::OutOfFuel(pending)) => {
                    let next = l.fuel_slice.max(pending.required_fuel());
                    granted = granted.saturating_add(next);
                    if granted > self.fuel_cap.unwrap_or(l.max_fuel) {
                        break Err(Fail::Fuel);
                    }
                    if Instant::now() >= self.deadline {
                        break Err(Fail::Timeout);
                    }
                    if let Err(e) = self.store.set_fuel(next) {
                        break Err(Fail::Abi(e.to_string()));
                    }
                    step = pending.resume(&mut self.store, out).map_err(|e| trapped(&e));
                }
                Ok(ResumableCall::HostTrap(_)) => break Err(Fail::Trap("호스트 함수가 없는 모듈이 호스트 오류를 냈다".into())),
                Err(fail) => break Err(fail),
            }
        };
        let left = self.store.get_fuel().unwrap_or(0);
        // 마지막 조각에서 남은 만큼을 뺀다(앞 조각은 모두 소진됐다).
        self.used = self.used.saturating_add(granted.saturating_sub(left));
        result
    }
}

impl Machine for WasmiMachine {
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
