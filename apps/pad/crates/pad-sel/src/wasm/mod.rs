//! 셀렉터 팩 WASM 실행기(R0625·R0626, 갈래 A) — 프로세스 안에서 팩 `.wasm` 을 돌려 [`pad_core::SelectorEngine`] 의 계산·후보 호출을 받는다.
//! 설계는 `docs/설계도.md` '셀렉터 팩 WASM 실행기'. 기능 `wasm`(wasmi)·`wasmtime`(제품 실행기 wasmtime 을 더함)을 켠 빌드에만 들어가고, 꺼져 있으면 빌드에 코드도 의존성도 없다.
//!
//! - [`host`] 공통: 가둠 값 `Limits`·실패 갈래 `Fail`·인스턴스 풀·ABI v1 글자 주고받기. 실행기별 차이는 `wasmi_rt`·`wasmtime_rt`.
//! - [`dev`] 개발용 팩 읽기(환경 변수 `PAD_WASM_PACKS_DIR` 가 가리키는 폴더의 `wasm-packs.json`)와 팩 하나(`WasmPack`). `.odpack` 안 wasm 형식은 `pack_api` 4(`wasm_decl`·`store`).
//! - [`store`] 설치된 팩 폴더(`PackStore`) → 실행 명세(M8-S3).
//! - [`route`] 도구별 길잡이 `WasmRouted`: 팩이 선언한 도구는 WASM, 나머지는 안쪽 엔진(지금의 파이썬 엔진)으로 보낸다. 시작 때 컴파일은 뒤 스레드에서 한다.
mod dev;
mod host;
mod route;
mod store;
mod wasmi_rt;
#[cfg(feature = "wasmtime")]
mod wasmtime_rt;

pub use dev::{DEV_CONFIG_FILE, ENV_BACKEND, ENV_DIR, Identity, PackFiles, PackSpec, PackTimings, WasmPack, read_dev_config};
pub use host::{Fail, Limits, PoolStats};
pub use route::{WasmPacks, WasmRouted};
pub use store::{spec_of, specs_from_store};

/// 팩을 돌리는 실행기.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    /// 해석 방식. 비트 교차 확인용(오디세이 2026-11-21) — 느리지만 번역이 필요 없고 시작이 짧다.
    Wasmi,
    /// JIT. 제품 실행기. 시작 때 컴파일 약 0.3 s(셀렉터 실측).
    #[cfg(feature = "wasmtime")]
    Wasmtime,
}

impl Backend {
    /// 기능에 따른 기본: wasmtime 이 들어 있으면 wasmtime, 아니면 wasmi.
    pub fn preferred() -> Backend {
        #[cfg(feature = "wasmtime")]
        return Backend::Wasmtime;
        #[cfg(not(feature = "wasmtime"))]
        Backend::Wasmi
    }

    pub fn parse(name: &str) -> Result<Backend, String> {
        match name {
            "wasmi" => Ok(Backend::Wasmi),
            #[cfg(feature = "wasmtime")]
            "wasmtime" => Ok(Backend::Wasmtime),
            #[cfg(not(feature = "wasmtime"))]
            "wasmtime" => Err("이 빌드에는 wasmtime 이 없습니다(기능 `wasmtime` 으로 빌드)".into()),
            other => Err(format!("모르는 실행기 '{other}' — wasmi 또는 wasmtime")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Backend::Wasmi => "wasmi",
            #[cfg(feature = "wasmtime")]
            Backend::Wasmtime => "wasmtime",
        }
    }

    /// 이 실행기의 기본 가둠 값.
    pub fn limits(self) -> Limits {
        match self {
            Backend::Wasmi => Limits::WASMI,
            #[cfg(feature = "wasmtime")]
            Backend::Wasmtime => Limits::WASMTIME,
        }
    }

    fn compile(self, wasm: &[u8], limits: Limits) -> Result<Box<dyn host::Compiled>, Fail> {
        match self {
            Backend::Wasmi => Ok(Box::new(wasmi_rt::compile(wasm, limits)?)),
            #[cfg(feature = "wasmtime")]
            Backend::Wasmtime => Ok(Box::new(wasmtime_rt::compile(wasm, limits)?)),
        }
    }
}
