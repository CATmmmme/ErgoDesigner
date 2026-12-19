//! 팩 WASM 한 벌을 부리는 공통 호스트: 가둠 값·실패 갈래·인스턴스 풀과 ABI v1 글자 주고받기.
//! 실행기(wasmi·wasmtime)마다 다른 것은 `Machine`(살아 있는 인스턴스)·`Compiled`(번역한 모듈) 두 트레이트 뒤에 두고, 흐름은 여기 한 벌이다.
//!
//! 팩 ABI v1(셀렉터 `docs/설계도.md` 'Rust 이전' — `wasm32-unknown-unknown` cdylib, 호스트 import 0개, 글자는 UTF-8 JSON, 글자 반환은 `(ptr<<32)|len` 한 `u64`):
//! `pack_abi_version()->u32` · `pack_alloc(len)->ptr` · `pack_free(ptr,len)` · `pack_info()->u64` · `pack_load_catalog(name, data)->u64(0 이면 성공)` · `pack_call(tool, input)->u64`.
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// 이 호스트가 받는 팩 ABI 판.
pub const ABI_VERSION: u32 = crate::wasm_decl::PACK_ABI;

/// 호출 하나의 벽시계 상한 30 초 `[사용자 2026-11-08 — 옛 파이썬 길의 계산 한 번 제한과 같다]`.
pub const CALL_WALL_LIMIT: Duration = Duration::from_secs(30);

/// 한 호출·한 인스턴스의 상한. 값의 근거는 셀렉터 `docs/설계도.md` 'Rust 이전' 가둠 값 표의 실측 `[AI 제안]`(오디세이가 2026-11-21 그대로 받음) —
/// 호출 하나(`pack_alloc`·`pack_call`·`pack_free` 각각)의 연료 총량·선형 메모리·호출 깊이를 건다. 연료 1 은 실행기의 계량 단위라 wasmi 와 wasmtime 의 숫자가 다르다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// 한 호출의 연료 총량.
    pub max_fuel: u64,
    /// wasmi 만: 연료를 이 크기 조각으로 나눠 주고 조각 사이가 호스트가 끼어들 자리다(wasmtime 은 조각 없이 호출 앞에서 채운다).
    pub fuel_slice: u64,
    /// 선형 메모리 상한(바이트). 표·인스턴스·메모리는 각 1(패드 `pad-core/src/builtin/wasm.rs` 와 같다).
    pub max_memory: usize,
    /// wasmi 호출 깊이(패드 플러그인 실행기와 같은 200).
    pub max_call_depth: usize,
    /// 값 스택 256 KiB(wasmi `set_max_stack_height`·wasmtime `max_wasm_stack`).
    pub max_stack_bytes: usize,
    /// 호출 하나(요청 하나 — 풀 대기·인스턴스 만들기·입출력 칸 잡기와 풀기까지 모두)의 벽시계 상한. 옛 파이썬 길의 `CALC_TIMEOUT`(30 s, `[사용자 2026-11-08]`)과 같다. 연료가 못 막는 것(느린 호스트·연료 계량이 거친 명령)의 마지막 상한이다.
    pub max_wall: Duration,
}

impl Limits {
    /// wasmi 연료 상한 2×10^10 — 팩 줄이기 전 실측 최대 8.05×10^9(후보 한 줄, 1.6 s)의 약 2.5배, 줄인 뒤 최대 2.2×10^9 의 약 9배.
    pub const WASMI: Limits = Limits { max_fuel: 20_000_000_000, fuel_slice: 50_000_000, max_memory: 64 << 20, max_call_depth: 200, max_stack_bytes: (crate::wasm_decl::DEFAULT_MAX_STACK_KIB as usize) << 10, max_wall: CALL_WALL_LIMIT };
    /// wasmtime 연료 상한 1×10^10 — 실측 최대 4.46×10^8(같은 줄, 38.7 ms)의 약 22배, 그 PC 에서 약 0.9 s. 연료 단위가 달라(같은 일에 wasmtime 이 약 1/5) 총량만 따로 둔다.
    pub const WASMTIME: Limits = Limits { max_fuel: 10_000_000_000, ..Limits::WASMI };
}

/// 호출 하나가 실패한 갈래. 어느 것이든 그 인스턴스는 버린다(트랩 뒤 선형 메모리는 믿지 않는다) — 다음 호출이 새 인스턴스를 만들고 카탈로그를 다시 올린다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    Fuel,
    /// 벽시계 상한(`Limits::max_wall`)을 넘음 — 호출이 도는 중이었거나 풀에서 인스턴스를 기다리는 중이었다.
    Timeout,
    Memory,
    Trap(String),
    Abi(String),
}

impl Fail {
    /// 응답의 `error.code` — 셀렉터 팩 호스트와 같은 이름.
    pub fn code(&self) -> &'static str {
        match self {
            Fail::Fuel => "pack_fuel_limit",
            Fail::Timeout => "pack_timeout",
            Fail::Memory => "pack_memory_limit",
            Fail::Trap(_) => "pack_trap",
            Fail::Abi(_) => "pack_abi",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Fail::Fuel => "연료 상한을 넘었습니다".into(),
            Fail::Timeout => "시간 초과 — 호출이 시간 상한을 넘었습니다".into(),
            Fail::Memory => "메모리 상한을 넘었습니다".into(),
            Fail::Trap(m) => format!("실행 중 오류: {m}"),
            Fail::Abi(m) => format!("팩 ABI 오류: {m}"),
        }
    }

    /// 엔진 응답과 같은 꼴의 오류 글 `{"ok": false, "error": {"code", "message"}, "tool"}` — 패드는 `error.code` 를 영역 오류 코드로 쓴다.
    pub fn response(&self, tool: &str) -> String {
        let q = |s: &str| serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
        format!("{{\"ok\": false, \"error\": {{\"code\": {}, \"message\": {}}}, \"tool\": {}}}", q(self.code()), q(&self.message()), q(tool))
    }
}

/// 팩이 내보낸 글자 함수 둘(입력 두 칸을 받는다).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Export {
    Call,
    LoadCatalog,
}

/// 살아 있는 인스턴스 하나. 선형 메모리·연료 계량이 인스턴스마다 따로다. 스레드 사이로 옮겨 다닌다(`Send`) — 한 번에 한 스레드만 쓴다.
pub(super) trait Machine: Send {
    fn abi_version(&mut self) -> Result<u32, Fail>;
    fn alloc(&mut self, len: u32) -> Result<u32, Fail>;
    fn free(&mut self, ptr: u32, len: u32) -> Result<(), Fail>;
    fn write(&mut self, ptr: u32, bytes: &[u8]) -> Result<(), Fail>;
    fn read(&self, ptr: u32, len: u32) -> Result<Vec<u8>, Fail>;
    /// `pack_call`·`pack_load_catalog`(인자 넷: 첫 칸 ptr·len, 둘째 칸 ptr·len) 한 번.
    fn call(&mut self, export: Export, args: [u32; 4]) -> Result<u64, Fail>;
    /// `pack_info()`.
    fn info(&mut self) -> Result<u64, Fail>;
    /// 이 시각을 넘기면 도는 호출을 끊고 `Fail::Timeout` 으로 돌려준다(이미 넘겼으면 부르기 전에 돌려준다). 호출 앞마다 새로 정한다 — 인스턴스를 쥔 쪽이 요청 하나의 마감을 넘긴다.
    fn set_deadline(&mut self, at: Instant);
    /// 다음 호출들의 연료 총량 상한을 정한다(`Some`) 또는 인스턴스를 만들 때의 값으로 되돌린다(`None`) — 요청 이름별 연료 한도(`wasm.tool_limits`)가 요청마다 건다.
    fn set_fuel_limit(&mut self, max: Option<u64>);
    /// 지난번 부른 뒤로 쓴 연료(읽으면 0 으로 돌린다).
    fn take_fuel(&mut self) -> u64;
    fn memory_bytes(&self) -> usize;
}

/// 번역을 마친 모듈 — 인스턴스를 얼마든지 찍어 낸다(번역은 한 번).
pub(super) trait Compiled: Send + Sync {
    fn instantiate(&self) -> Result<Box<dyn Machine>, Fail>;
}

/// 팩이 돌려준 `(ptr, len)` 이 선형 메모리(`mem_len` 바이트) 안인지 먼저 본다 — 거짓 길이(최대 4 GiB)대로 읽을 칸을 먼저 잡지 않게 한다.
pub(super) fn check_range(ptr: u32, len: u32, mem_len: usize) -> Result<(), Fail> {
    match (ptr as usize).checked_add(len as usize) {
        Some(end) if end <= mem_len => Ok(()),
        _ => Err(Fail::Abi(format!("팩이 돌려준 범위(ptr {ptr}, len {len})가 선형 메모리({mem_len} 바이트)를 벗어난다"))),
    }
}

fn to_u32(n: usize, what: &str) -> Result<u32, Fail> {
    u32::try_from(n).map_err(|_| Fail::Abi(format!("{what} 가 4 GiB 를 넘는다")))
}

/// 입력 두 칸을 넣고 내보낸 함수를 부른 뒤 글자 결과를 읽는다(적재 호출은 0 = 성공이라 `None`). 칸은 호출 끝에 돌려준다.
/// 어느 단계든 실패하면 칸을 돌려주지 못한 채 나가므로 호출자는 그 인스턴스를 버려야 한다.
pub(super) fn exchange(m: &mut dyn Machine, export: Export, first: &str, second: &[u8]) -> Result<Option<String>, Fail> {
    let a = first.as_bytes();
    let (a_len, b_len) = (to_u32(a.len(), "입력")?, to_u32(second.len(), "입력")?);
    let a_ptr = m.alloc(a_len)?;
    m.write(a_ptr, a)?;
    let b_ptr = m.alloc(b_len)?;
    m.write(b_ptr, second)?;
    let packed = m.call(export, [a_ptr, a_len, b_ptr, b_len])?;
    let text = if packed == 0 {
        None
    } else {
        let (ptr, len) = ((packed >> 32) as u32, (packed & 0xffff_ffff) as u32);
        let bytes = m.read(ptr, len)?;
        m.free(ptr, len)?;
        Some(String::from_utf8(bytes).map_err(|e| Fail::Abi(format!("결과가 UTF-8 이 아니다: {e}")))?)
    };
    m.free(a_ptr, a_len)?;
    m.free(b_ptr, b_len)?;
    Ok(text)
}

/// `pack_info()` 의 글.
pub(super) fn info_text(m: &mut dyn Machine) -> Result<String, Fail> {
    let packed = m.info()?;
    if packed == 0 {
        return Err(Fail::Abi("pack_info 가 빈 글을 냈다".into()));
    }
    let (ptr, len) = ((packed >> 32) as u32, (packed & 0xffff_ffff) as u32);
    let bytes = m.read(ptr, len)?;
    m.free(ptr, len)?;
    String::from_utf8(bytes).map_err(|e| Fail::Abi(format!("pack_info 가 UTF-8 이 아니다: {e}")))
}

/// 인스턴스에 팩의 카탈로그를 모두 올린다. 한 파일이라도 오류 글이 오면 실패.
pub(super) fn load_catalogs(m: &mut dyn Machine, catalogs: &[(String, Vec<u8>)]) -> Result<(), Fail> {
    for (name, data) in catalogs {
        if let Some(why) = exchange(m, Export::LoadCatalog, name, data)? {
            return Err(Fail::Abi(format!("카탈로그 {name}: {why}")));
        }
    }
    Ok(())
}

/// 모듈 바이트의 최상위 구역 아이디 목록(`0` 사용자 정의·`8` 시작 함수 …). 시작 함수를 가진 모듈을 만들기 전에 거절하는 데 쓴다 —
/// wasmi 는 설정(`allow_start_fn(false)`)으로, wasmtime 에는 그런 설정이 없어 이 검사가 둘 다를 같은 규칙으로 묶는다.
pub(super) fn has_start_section(wasm: &[u8]) -> bool {
    let mut at = 8; // 머리: 매직 4 + 판 4
    while at < wasm.len() {
        let id = wasm[at];
        at += 1;
        let (mut size, mut shift) = (0usize, 0u32);
        loop {
            let Some(&byte) = wasm.get(at) else { return false };
            at += 1;
            size |= usize::from(byte & 0x7f).checked_shl(shift).unwrap_or(0);
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 35 {
                return false; // 모양이 틀린 모듈 — 검증이 거절한다
            }
        }
        if id == 8 {
            return true;
        }
        at = at.saturating_add(size);
    }
    false
}

/// 인스턴스 풀 한 벌의 상태 숫자(시험·진단).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PoolStats {
    /// 지금까지 만든 인스턴스 수(처음 것 포함, 트랩으로 다시 만든 것도 센다).
    pub created: u32,
    /// 놀고 있는 인스턴스 수.
    pub idle: usize,
    /// 살아 있는 인스턴스 수(놀고 있는 것 + 일하는 것).
    pub live: usize,
}

struct PoolState {
    idle: Vec<Box<dyn Machine>>,
    live: usize,
    created: u32,
}

/// 같은 모듈에서 찍은 인스턴스 최대 `max` 개의 풀. 계산 요청은 놀고 있는 인스턴스를 빌려 쓰고 돌려준다 — 잠금은 빌리고 돌려줄 때만 잡고 실행 중에는 쥐지 않는다.
/// 실패한 인스턴스는 돌려받지 않고 버린다(그 자리는 다음 요청이 새로 만든다).
pub(super) struct Pool {
    compiled: Box<dyn Compiled>,
    catalogs: Vec<(String, Vec<u8>)>,
    max: usize,
    /// 요청 하나의 벽시계 상한(`Limits::max_wall`) — 풀 대기에서 계산 끝까지 한 마감을 쓴다.
    wall: Duration,
    /// 요청 이름 → 그 요청만의 연료 한도(`wasm.tool_limits`). 없는 요청은 인스턴스의 기본 한도.
    tool_fuel: BTreeMap<String, u64>,
    state: Mutex<PoolState>,
    freed: Condvar,
}

/// 빌린 인스턴스. `keep()` 으로 표시하지 않고 떨어지면(실패·패닉) 인스턴스를 버린다.
struct Lease<'a> {
    pool: &'a Pool,
    machine: Option<Box<dyn Machine>>,
    healthy: bool,
}

impl Lease<'_> {
    fn machine(&mut self) -> Result<&mut Box<dyn Machine>, Fail> {
        self.machine.as_mut().ok_or_else(|| Fail::Abi("빌린 인스턴스가 없다".into()))
    }
}

/// 새 인스턴스를 찍는 동안 잡아 둔 풀 자리. 만들기가 실패하거나 패닉으로 풀리면(unwind) 떨어지면서 자리를 돌려준다 — 안 돌려주면 `live` 가 줄지 않아
/// 풀 크기 1 에서는 다음 요청이 영원히 기다린다. 만들기에 성공하면 `forget` 해서 자리를 인스턴스가 이어받는다.
struct Reserved<'a>(&'a Pool);

impl Drop for Reserved<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.live = state.live.saturating_sub(1);
        drop(state);
        self.0.freed.notify_one();
    }
}

impl Drop for Lease<'_> {
    fn drop(&mut self) {
        let mut state = self.pool.state();
        match self.machine.take() {
            Some(machine) if self.healthy => state.idle.push(machine),
            _ => state.live = state.live.saturating_sub(1),
        }
        drop(state);
        self.pool.freed.notify_one();
    }
}

impl Pool {
    pub(super) fn new(compiled: Box<dyn Compiled>, catalogs: Vec<(String, Vec<u8>)>, max: usize, wall: Duration) -> Pool {
        Pool { compiled, catalogs, max: max.max(1), wall, tool_fuel: BTreeMap::new(), state: Mutex::new(PoolState { idle: Vec::new(), live: 0, created: 0 }), freed: Condvar::new() }
    }

    pub(super) fn set_tool_fuel(&mut self, fuel: BTreeMap<String, u64>) {
        self.tool_fuel = fuel;
    }

    fn state(&self) -> MutexGuard<'_, PoolState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 새 인스턴스: 찍고 ABI 판을 확인하고 카탈로그를 올린다. 올리는 호출도 `deadline` 안이어야 한다.
    pub(super) fn create(&self, deadline: Instant) -> Result<Box<dyn Machine>, Fail> {
        let mut machine = self.compiled.instantiate()?;
        machine.set_deadline(deadline);
        let abi = machine.abi_version()?;
        if abi != ABI_VERSION {
            return Err(Fail::Abi(format!("팩 ABI 판 {abi} — 이 호스트는 {ABI_VERSION} 만 받는다")));
        }
        load_catalogs(machine.as_mut(), &self.catalogs)?;
        // 카탈로그를 올리는 데 쓴 연료는 요청 연료에 섞이지 않게 비운다.
        machine.take_fuel();
        self.state().created += 1;
        Ok(machine)
    }

    /// 처음 인스턴스를 풀에 넣어 둔다(번역·적재 실패를 시작 때 알리고, 첫 요청이 기다리지 않게 한다). 만든 인스턴스로 `f` 를 먼저 한 번 돌린다(`pack_info` 확인).
    pub(super) fn seed<R>(&self, f: impl FnOnce(&mut dyn Machine) -> Result<R, Fail>) -> Result<R, Fail> {
        let mut machine = self.create(Instant::now() + self.wall)?;
        let out = f(machine.as_mut())?;
        // `f`(pack_info·pack_free)가 쓴 연료는 첫 요청 연료에 섞이지 않게 비운다.
        machine.take_fuel();
        let mut state = self.state();
        state.live += 1;
        state.idle.push(machine);
        Ok(out)
    }

    /// 놀고 있는 인스턴스를 빌리거나(없고 자리가 있으면) 새로 찍는다. 자리가 없으면 `deadline` 까지만 기다리고 넘기면 `Fail::Timeout`.
    fn lease(&self, deadline: Instant) -> Result<Lease<'_>, Fail> {
        let mut state = self.state();
        loop {
            if let Some(machine) = state.idle.pop() {
                return Ok(Lease { pool: self, machine: Some(machine), healthy: false });
            }
            if state.live < self.max {
                state.live += 1; // 자리를 먼저 잡는다 — 만드는 동안 다른 스레드가 한도를 넘기지 않게
                drop(state);
                let reserved = Reserved(self);
                let machine = self.create(deadline)?;
                std::mem::forget(reserved);
                return Ok(Lease { pool: self, machine: Some(machine), healthy: false });
            }
            let left = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or(Fail::Timeout)?;
            state = self.freed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// 요청 하나: 글자 입력 → 글자 결과와 쓴 연료. 실패하면 그 인스턴스는 버려진다. 풀 대기·호출·결과 읽기가 모두 `Limits::max_wall` 한 마감 안이다.
    pub(super) fn run(&self, tool: &str, input: &str) -> Result<(String, u64), Fail> {
        let deadline = Instant::now() + self.wall;
        let mut lease = self.lease(deadline)?;
        let machine = lease.machine()?;
        machine.set_deadline(deadline);
        machine.set_fuel_limit(self.tool_fuel.get(tool).copied());
        let text = exchange(machine.as_mut(), Export::Call, tool, input.as_bytes())?.ok_or_else(|| Fail::Abi("pack_call 이 빈 결과를 냈다".into()))?;
        let fuel = machine.take_fuel();
        lease.healthy = true;
        Ok((text, fuel))
    }

    pub(super) fn stats(&self) -> PoolStats {
        let state = self.state();
        PoolStats { created: state.created, idle: state.idle.len(), live: state.live }
    }

    /// 놀고 있는 인스턴스 하나의 선형 메모리 크기(없으면 0).
    pub(super) fn memory_bytes(&self) -> usize {
        self.state().idle.last().map_or(0, |m| m.memory_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_section_is_found_only_at_the_top_level() {
        let header = b"\0asm\x01\0\0\0";
        // 빈 모듈, 사용자 정의 구역(id 0, 크기 2), 시작 함수 구역(id 8, 크기 1, 함수 0)
        assert!(!has_start_section(header));
        let custom: Vec<u8> = [header.as_slice(), &[0, 2, 0xAA, 0xBB]].concat();
        assert!(!has_start_section(&custom), "구역 안쪽 바이트 8 은 시작 구역이 아니다");
        let mut with_custom_8 = header.to_vec();
        with_custom_8.extend([0, 2, 8, 1]); // 사용자 정의 구역 안의 8
        assert!(!has_start_section(&with_custom_8));
        let start: Vec<u8> = [header.as_slice(), &[0, 2, 0xAA, 0xBB, 8, 1, 0]].concat();
        assert!(has_start_section(&start));
        let big: Vec<u8> = [header.as_slice(), &[1, 0x81, 0x01], &[0u8; 129], &[8, 1, 0]].concat();
        assert!(has_start_section(&big), "크기가 LEB128 두 바이트인 구역도 건너뛴다");
        assert!(!has_start_section(&[header.as_slice(), &[1, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]].concat()), "깨진 크기는 거절에 맡긴다");
    }

    #[test]
    fn result_ranges_outside_linear_memory_are_refused() {
        assert!(check_range(0, 65_536, 65_536).is_ok());
        assert!(check_range(65_536, 0, 65_536).is_ok(), "끝에 붙은 빈 범위");
        assert!(check_range(1, 65_536, 65_536).is_err());
        assert!(check_range(0, u32::MAX, 65_536).is_err(), "거짓 길이");
        assert!(check_range(u32::MAX, u32::MAX, 65_536).is_err(), "ptr+len 이 u32 를 넘는다");
    }

    /// 인스턴스를 찍다가 패닉하는 모듈(실행기 쪽 버그를 흉내 낸다).
    struct Panicky;

    impl Compiled for Panicky {
        fn instantiate(&self) -> Result<Box<dyn Machine>, Fail> {
            panic!("시험용: 인스턴스를 찍다 패닉");
        }
    }

    #[test]
    fn a_panic_while_creating_an_instance_gives_the_reserved_slot_back() {
        let pool = Pool::new(Box::new(Panicky), Vec::new(), 1, CALL_WALL_LIMIT);
        let first = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.run("echo", "{}")));
        assert!(first.is_err(), "패닉은 그대로 올라온다");
        assert_eq!(pool.stats().live, 0, "잡아 둔 자리가 풀려야 한다 — 안 풀리면 풀 크기 1 에서 다음 요청이 영원히 기다린다");
        let second = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| pool.run("echo", "{}")));
        assert!(second.is_err() && pool.stats().live == 0, "다음 요청도 기다리지 않고 같은 길로 간다");
    }

    #[test]
    fn failure_response_has_the_engine_error_shape() {
        let text = Fail::Fuel.response("bearing:candidates");
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!((v["ok"].as_bool(), v["error"]["code"].as_str(), v["tool"].as_str()), (Some(false), Some("pack_fuel_limit"), Some("bearing:candidates")), "{text}");
        let quoted = Fail::Trap("따옴표 \" 와 줄바꿈 \n".into()).response("x\"y");
        assert!(serde_json::from_str::<serde_json::Value>(&quoted).is_ok(), "이스케이프가 JSON 을 깨지 않는다: {quoted}");
    }
}
