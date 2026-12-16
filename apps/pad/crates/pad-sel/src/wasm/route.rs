//! 도구별 길잡이: 팩이 맡은 도구는 WASM, 나머지는 안쪽 엔진(지금의 파이썬 엔진)으로 — 이전 기간 동안 둘이 같이 산다(설계도).
//!
//! - 길은 요청 이름(`<도구>`·`<도구>:candidates`) 단위로 정해진다. 팩 설정이 밝힌 `tools` 에 있으면 WASM, 없으면 안쪽 엔진. 도구 목록·핀 단위·`input_keys` 는 안쪽 엔진 것을 그대로 쓴다.
//!   WASM 이 계산하는 도구의 **판(`tool_version`)과 카탈로그 지문(`tool().catalog_sha256`)** 은 팩이 실제로 쓰는 wasm·카탈로그의 지문을 따른다 —
//!   캐시 키·핀·낡음 판정이 이 둘로 정해지므로, 안쪽 엔진 값을 그대로 내놓으면 파이썬 결과와 WASM 결과가 같은 키로 섞인다.
//! - 시작 때 컴파일은 팩마다 뒤 스레드가 한다([`WasmPacks::start`]). 화면 스레드는 기다리지 않는다. 컴파일이 끝나기 전에 온 **계산**은 끝나길 기다린다(보통 앱이 뜨는 동안 끝나 있다).
//!   판·지문을 묻는 호출(화면 명령에서도 불린다)은 파일 읽기와 지문 계산(수 ms)만 기다리고 컴파일은 기다리지 않는다.
//! - 팩이 시작에 실패하면 그 팩의 도구는 오류(`Err`)다 — 조용히 파이썬으로 돌리지 않는다(어긋남이 가려지지 않게).
//! - 환경 변수가 **설정돼 있는데** 쓸 수 없으면(설정 파일을 못 읽음·틀림, 실행기 이름 오타) 모든 계산·후보가 그 오류로 끝난다. 변수가 없거나 비어 있을 때만 파이썬으로 간다.
use super::dev::{ENV_BACKEND, ENV_DIR, Identity, PackSpec, WasmPack, read_dev_config};
use super::{Backend, Limits};
use pad_core::{SelectorEngine, ToolInfo};
use serde_json::Value;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

enum State {
    /// 시작 중. 파일을 읽고 지문을 재고 나면 지문이 채워진다(번역은 그 뒤).
    Building(Option<Identity>),
    Ready(Arc<WasmPack>),
    /// 실패. 읽기·지문 계산까지 갔다면 그 지문을 남긴다 — 실패 뒤에도 판이 같은 값이어야 시작 때 잰 낡음 판정이 뒤집히지 않는다(계산은 어차피 오류).
    Failed(String, Option<Identity>),
}

struct Slot {
    name: String,
    tools: BTreeSet<String>,
    state: Mutex<State>,
    changed: Condvar,
}

impl Slot {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn finish(&self, outcome: Result<WasmPack, String>) {
        let mut state = self.lock();
        let known = match &*state {
            State::Building(identity) => identity.clone(),
            _ => None,
        };
        *state = match outcome {
            Ok(pack) => State::Ready(Arc::new(pack)),
            Err(why) => State::Failed(why, known),
        };
        drop(state);
        self.changed.notify_all();
    }

    /// 파일 읽기·지문 계산이 끝났음을 알린다(번역은 아직).
    fn publish(&self, identity: Identity) {
        let mut state = self.lock();
        if matches!(&*state, State::Building(_)) {
            *state = State::Building(Some(identity));
        }
        drop(state);
        self.changed.notify_all();
    }

    /// 컴파일이 끝날 때까지 기다린다(끝나 있으면 바로).
    fn ready(&self) -> Result<Arc<WasmPack>, String> {
        let mut state = self.lock();
        loop {
            match &*state {
                State::Ready(pack) => return Ok(pack.clone()),
                State::Failed(why, _) => return Err(format!("WASM 팩 '{}' 을 시작하지 못했습니다: {why}", self.name)),
                State::Building(_) => state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner),
            }
        }
    }

    /// 지문이 나올 때까지만 기다린다(컴파일은 기다리지 않는다). 시작에 실패했으면 None.
    fn identity(&self) -> Option<Identity> {
        let mut state = self.lock();
        loop {
            match &*state {
                State::Ready(pack) => return Some(pack.identity().clone()),
                State::Failed(_, identity) => return identity.clone(),
                State::Building(Some(identity)) => return Some(identity.clone()),
                State::Building(None) => state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner),
            }
        }
    }
}

/// 앞뒤 공백을 다듬고 비면 None(글자가 아닌 값은 그대로).
fn trim_os(v: &OsStr) -> Option<&OsStr> {
    match v.to_str() {
        Some(text) => Some(text.trim()).filter(|t| !t.is_empty()).map(OsStr::new),
        None => Some(v).filter(|v| !v.is_empty()),
    }
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload.downcast_ref::<&str>().map(|s| (*s).to_owned()).or_else(|| payload.downcast_ref::<String>().cloned()).unwrap_or_else(|| "알 수 없는 패닉".into())
}

/// 개발용 WASM 팩 모음. 팩마다 뒤 스레드가 시작(파일 읽기·컴파일·첫 인스턴스)을 하고, 계산은 끝난 팩으로 간다.
pub struct WasmPacks {
    slots: Vec<Arc<Slot>>,
    backend: Backend,
    /// 환경 변수가 설정돼 있는데 팩 설정을 쓸 수 없을 때의 이유. 있으면 팩은 하나도 없고 모든 계산·후보 호출이 이 오류로 끝난다.
    config_error: Option<String>,
}

/// 풀 크기: 코어 수와 4 중 작은 쪽(인스턴스 하나의 선형 메모리는 실측 최대 12.6 MB — 셀렉터 설계도). 계산 풀(코어 수−1)이 한꺼번에 여러 영역을 부르는 경우의 병렬이다.
pub(super) fn pool_size() -> usize {
    std::thread::available_parallelism().map_or(2, usize::from).clamp(1, 4)
}

impl WasmPacks {
    /// 팩마다 시작 스레드를 띄워 돌려준다(기다리지 않는다). `limits` 가 없으면 실행기 기본값.
    pub fn start(specs: Vec<PackSpec>, backend: Backend, limits: Option<Limits>, max_instances: usize) -> Arc<WasmPacks> {
        let limits = limits.unwrap_or_else(|| backend.limits());
        Self::start_with(specs, backend, move |spec, publish| {
            let files = WasmPack::read_files(spec)?;
            publish(files.identity().clone());
            WasmPack::from_files(spec, files, backend, limits, max_instances)
        })
    }

    /// `start` 의 몸통: 팩 하나를 읽고 만드는 일(`job`, 지문이 나오면 `publish` 로 알린다)을 팩마다 뒤 스레드에서 돌린다.
    /// `job` 이 패닉해도 칸은 '실패'로 닫힌다(안 닫으면 그 팩의 계산이 영원히 기다린다). 시험이 `job` 을 바꿔 끼운다.
    fn start_with(specs: Vec<PackSpec>, backend: Backend, job: impl Fn(&PackSpec, &dyn Fn(Identity)) -> Result<WasmPack, String> + Send + Sync + 'static) -> Arc<WasmPacks> {
        let job = Arc::new(job);
        let slots: Vec<Arc<Slot>> = specs
            .iter()
            .map(|s| Arc::new(Slot { name: s.name.clone(), tools: s.tools.clone(), state: Mutex::new(State::Building(None)), changed: Condvar::new() }))
            .collect();
        for (spec, slot) in specs.into_iter().zip(&slots) {
            let (slot, job) = (slot.clone(), job.clone());
            // 컴파일(cranelift)의 재귀가 깊어질 수 있어 스택을 넉넉히 준다.
            let spawned = std::thread::Builder::new().name(format!("pad-sel-wasm-{}", spec.name)).stack_size(16 << 20).spawn({
                let slot = slot.clone();
                move || {
                    let outcome = catch_unwind(AssertUnwindSafe(|| job(&spec, &|identity| slot.publish(identity)))).unwrap_or_else(|p| Err(format!("시작 중 패닉: {}", panic_text(p.as_ref()))));
                    if let Err(why) = &outcome {
                        // 화면·문서에 실리는 오류 글에는 파일 이름만 있다 — 전체 경로는 여기 표준 오류에만.
                        eprintln!("pad-sel: WASM 팩 '{}' 시작 실패: {why} (wasm {}, 카탈로그 폴더 {})", spec.name, spec.wasm.display(), spec.catalog_dir.display());
                    }
                    slot.finish(outcome);
                }
            });
            if let Err(e) = spawned {
                slot.finish(Err(format!("시작 스레드를 못 띄움: {e}")));
            }
        }
        Arc::new(WasmPacks { slots, backend, config_error: None })
    }

    /// 팩 설정을 쓸 수 없는 상태: 팩은 없고 모든 계산·후보가 `why` 로 끝난다.
    fn broken(why: String) -> Arc<WasmPacks> {
        Arc::new(WasmPacks { slots: Vec::new(), backend: Backend::preferred(), config_error: Some(why) })
    }

    /// 환경 변수 `PAD_WASM_PACKS_DIR`(팩 폴더)·`PAD_WASM_BACKEND`(실행기)로 시작한다.
    /// 팩 폴더 변수가 없거나 비어 있으면 None(길잡이는 모두 안쪽 엔진으로 간다). 설정돼 있는데 쓸 수 없으면 이유를 표준 오류에 적고 시작 오류 상태의 모음을 돌려준다.
    pub fn from_env() -> Option<Arc<WasmPacks>> {
        Self::from_vars(std::env::var_os(ENV_DIR).as_deref(), std::env::var_os(ENV_BACKEND).as_deref())
    }

    /// `from_env` 의 몸통(환경 변수 값을 받는다 — 시험이 프로세스 환경을 건드리지 않게).
    pub fn from_vars(dir: Option<&OsStr>, backend: Option<&OsStr>) -> Option<Arc<WasmPacks>> {
        // 셸에서 끄려고 `set X= ` 처럼 공백만 남기는 실수가 흔하다 — 앞뒤 공백을 다듬어 비면 없는 것.
        let dir = dir.and_then(trim_os)?;
        let fail = |why: String| {
            // 오류 글은 문서에 실릴 수 있어 폴더 경로를 넣지 않는다 — 경로는 표준 오류에만.
            eprintln!("pad-sel: {why} ({ENV_DIR}={})", dir.to_string_lossy());
            Some(WasmPacks::broken(why))
        };
        let quoted = |v: &OsStr| v.to_string_lossy().contains('"');
        if quoted(dir) {
            return fail(format!("{ENV_DIR}: 값에 따옴표(\")가 들어 있습니다 — 따옴표를 빼세요"));
        }
        let backend = match backend.and_then(trim_os) {
            None => Backend::preferred(),
            Some(name) if quoted(name) => return fail(format!("{ENV_BACKEND}: 값에 따옴표(\")가 들어 있습니다 — 따옴표를 빼세요")),
            Some(name) => match name.to_str().ok_or_else(|| "글자(UTF-8)가 아닌 값".to_owned()).and_then(Backend::parse) {
                Ok(backend) => backend,
                Err(why) => return fail(format!("{ENV_BACKEND}: {why}")),
            },
        };
        match read_dev_config(Path::new(dir)) {
            Ok(specs) => Some(WasmPacks::start(specs, backend, None, pool_size())),
            Err(why) => fail(format!("{ENV_DIR}: {why}")),
        }
    }

    /// 프로세스 안에서 한 번만 시작한다(앱이 엔진을 팩 설치·지우기 때마다 새로 만들어도 컴파일은 다시 하지 않는다).
    pub fn shared_from_env() -> Option<Arc<WasmPacks>> {
        static SHARED: OnceLock<Option<Arc<WasmPacks>>> = OnceLock::new();
        SHARED.get_or_init(WasmPacks::from_env).clone()
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// 환경 변수 설정을 쓸 수 없어 시작 오류 상태이면 그 이유.
    pub fn config_error(&self) -> Option<&str> {
        self.config_error.as_deref()
    }

    fn config_failure(&self) -> Option<String> {
        self.config_error.as_ref().map(|why| format!("WASM 팩을 시작하지 못했습니다({why})"))
    }

    fn slot(&self, wire: &str) -> Option<&Arc<Slot>> {
        self.slots.iter().find(|s| s.tools.contains(wire))
    }

    /// 이 요청 이름을 WASM 이 맡는가(컴파일이 끝났는지와 무관 — 길은 설정으로 정해진다). 설정을 쓸 수 없는 상태면 모든 이름을 맡아 오류로 답한다.
    pub fn handles(&self, wire: &str) -> bool {
        self.config_error.is_some() || self.slot(wire).is_some()
    }

    /// 이 도구를 맡은 팩이 실제로 쓰는 wasm·카탈로그의 지문. 컴파일은 기다리지 않는다. 팩이 맡지 않거나 시작에 실패했으면 None.
    pub fn identity_of(&self, wire: &str) -> Option<Identity> {
        self.slot(wire)?.identity()
    }

    /// 모든 팩의 시작이 끝나길 기다린다. 끝난 팩이 모두 정상이면 true. 시간 안에 안 끝났거나 실패한 팩이 있으면 false(시험·측정).
    pub fn wait_ready(&self, timeout: Duration) -> bool {
        if self.config_error.is_some() {
            return false;
        }
        let deadline = std::time::Instant::now() + timeout;
        self.slots.iter().all(|slot| {
            let mut state = slot.lock();
            loop {
                match &*state {
                    State::Ready(_) => return true,
                    State::Failed(..) => return false,
                    State::Building(_) => {
                        let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) else { return false };
                        state = slot.changed.wait_timeout(state, left).unwrap_or_else(PoisonError::into_inner).0;
                    }
                }
            }
        })
    }

    /// 시작이 끝난 팩(이름으로). 아직이거나 실패면 None.
    pub fn pack(&self, name: &str) -> Option<Arc<WasmPack>> {
        let slot = self.slots.iter().find(|s| s.name == name)?;
        match &*slot.lock() {
            State::Ready(pack) => Some(pack.clone()),
            _ => None,
        }
    }

    /// 시작에 실패한 팩의 이름과 이유(설정을 쓸 수 없으면 `("(설정)", 이유)` 하나).
    pub fn failures(&self) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = self.config_error.iter().map(|why| ("(설정)".to_owned(), why.clone())).collect();
        out.extend(self.slots.iter().filter_map(|s| match &*s.lock() {
            State::Failed(why, _) => Some((s.name.clone(), why.clone())),
            _ => None,
        }));
        out
    }

    /// 요청 하나를 WASM 으로 돌린다. 이 이름을 맡은 팩이 없으면 None(안쪽 엔진 몫). 설정을 쓸 수 없는 상태면 모든 이름이 시작 오류(`Err`)다.
    /// 입력은 안쪽 `BoundSelector` 와 같이 JSON 으로 읽어 다시 쓴다(깨진 글은 같은 오류 문장) — 파이썬이 받는 글과 같은 글이 팩에 간다.
    /// 실행 실패(연료·메모리·트랩)는 엔진 오류 꼴 응답 글(`Ok`)이고, 팩이 시작하지 못한 경우만 `Err`.
    pub fn run(&self, wire: &str, input: &str) -> Option<Result<String, String>> {
        if let Some(why) = self.config_failure() {
            return Some(Err(why));
        }
        let slot = self.slot(wire)?;
        Some(slot.ready().and_then(|pack| {
            let value: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
            Ok(pack.run(wire, &value.to_string()))
        }))
    }
}

/// 안쪽 엔진 `E`(지금은 `BoundSelector`)를 감싸 WASM 팩이 맡은 도구의 계산·후보만 가로챈다. 팩이 없으면(`packs` 가 None) 모든 호출이 안쪽 엔진으로 그대로 간다.
pub struct WasmRouted<E> {
    inner: E,
    packs: Option<Arc<WasmPacks>>,
}

impl<E> WasmRouted<E> {
    /// 환경 변수 `PAD_WASM_PACKS_DIR` 가 없거나 비어 있으면 `inner` 와 똑같이 움직인다. 설정돼 있는데 쓸 수 없으면 모든 계산이 시작 오류로 끝난다([`WasmPacks::from_vars`]).
    pub fn from_env(inner: E) -> Self {
        Self { inner, packs: WasmPacks::shared_from_env() }
    }

    pub fn with_packs(inner: E, packs: Option<Arc<WasmPacks>>) -> Self {
        Self { inner, packs }
    }

    pub fn packs(&self) -> Option<&Arc<WasmPacks>> {
        self.packs.as_ref()
    }

    fn route(&self, wire: &str, input: &str) -> Option<Result<String, String>> {
        self.packs.as_ref()?.run(wire, input)
    }

    /// 이 도구를 WASM 이 계산하면 그 팩의 지문.
    fn wasm_identity(&self, tool_id: &str) -> Option<Identity> {
        self.packs.as_ref()?.identity_of(tool_id)
    }
}

impl<E: SelectorEngine> SelectorEngine for WasmRouted<E> {
    fn version(&self) -> String {
        self.inner.version()
    }

    /// WASM 이 계산하는 도구는 `<안쪽 판>+wasm:<팩>:<wasm 지문 앞 12자>` — 파이썬 결과와 키가 갈리고 팩이 바뀌면 핀이 바뀐다.
    fn tool_version(&self, tool_id: &str) -> String {
        let inner = self.inner.tool_version(tool_id);
        match self.wasm_identity(tool_id) {
            Some(id) => format!("{inner}+wasm:{}:{}", id.pack, &id.wasm_sha256[..12]),
            None => inner,
        }
    }

    fn pack_of(&self, tool_id: &str) -> Option<String> {
        self.inner.pack_of(tool_id)
    }

    /// 핀 단위·입력 키는 안쪽 엔진 것, 카탈로그 지문은 WASM 이 계산하는 도구면 팩이 실제로 올린 카탈로그의 지문.
    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        let mut info = self.inner.tool(tool_id)?;
        if let Some(id) = self.wasm_identity(tool_id) {
            info.catalog_sha256 = Some(id.catalog_sha256);
        }
        Some(info)
    }

    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.route(tool_id, input).unwrap_or_else(|| self.inner.calc(tool_id, input))
    }

    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.route(&format!("{tool_id}:candidates"), input).unwrap_or_else(|| self.inner.candidates(tool_id, input))
    }

    fn tool_list(&self) -> Vec<Value> {
        self.inner.tool_list()
    }

    fn has_workbench(&self, tool_id: &str) -> bool {
        self.inner.has_workbench(tool_id)
    }

    fn has_compat(&self, tool_id: &str) -> bool {
        self.inner.has_compat(tool_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn spec(name: &str) -> PackSpec {
        PackSpec::new(name, PathBuf::new(), PathBuf::new(), Vec::new(), ["t".to_owned()].into())
    }

    #[test]
    fn a_start_thread_that_panics_leaves_a_failed_slot_not_a_forever_building_one() {
        let packs = WasmPacks::start_with(vec![spec("p")], Backend::Wasmi, |_, _| panic!("시험용: 시작 스레드 패닉"));
        assert!(!packs.wait_ready(Duration::from_secs(5)));
        let failures = packs.failures();
        assert_eq!(failures.len(), 1, "시작이 패닉으로 끝나면 칸은 '실패'가 돼야 한다(계속 '시작 중'이면 그 팩의 계산이 영원히 기다린다)");
        assert!(failures[0].1.contains("시험용"), "{failures:?}");
        assert!(packs.run("t", "{}").is_some_and(|r| r.is_err_and(|e| e.contains("시작하지 못"))));
    }
}
