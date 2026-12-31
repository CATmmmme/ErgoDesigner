//! 패드의 셀렉터 팩 실행기(design-plan 5.1, M8): 설치된 팩(`.odpack`)을 읽고(`pack`·`packset`) 팩의 wasm 을 프로세스 안에서 돌린다(`wasm`).
//! 옛 파이썬 보조 클라이언트(`Client` = JSON Lines 전송, `Session` = init 대조 + calc, `Selector` = 지연 시작)는 기능 `py-oracle` 뒤에만 있다 —
//! 정답지 대조·새 골든 사례용이고 기본 빌드에는 들어가지 않는다.
pub mod bound;
#[cfg(feature = "py-oracle")]
mod cancel;
#[cfg(feature = "py-oracle")]
mod client;
mod engine;
pub mod listed;
#[cfg(feature = "py-oracle")]
mod lazy;
pub mod pack;
#[cfg(feature = "wasm")]
pub mod packset;
#[cfg(feature = "py-oracle")]
mod session;
pub mod screen_decl;
pub mod wasm_decl;
#[cfg(feature = "wasm")]
pub mod wasm;
#[cfg(all(windows, feature = "py-oracle"))]
mod windows;

#[cfg(feature = "py-oracle")]
pub use cancel::Cancellation;
#[cfg(feature = "py-oracle")]
pub use client::Client;
pub use engine::Manifest;
#[cfg(feature = "py-oracle")]
pub use lazy::Selector;
#[cfg(feature = "py-oracle")]
pub use session::{Outcome, Session};

#[derive(Debug)]
pub enum Error {
    Io(String),
    #[cfg(feature = "py-oracle")]
    Protocol(String),
    #[cfg(feature = "py-oracle")]
    Timeout,
    #[cfg(feature = "py-oracle")]
    Cancelled,
    #[cfg(feature = "py-oracle")]
    Closed,
    /// manifest.json 을 못 읽거나 모양이 틀림.
    Manifest(String),
    #[cfg(feature = "py-oracle")]
    /// init 응답이 manifest 와 다른 키 목록.
    Mismatch(Vec<String>),
    #[cfg(feature = "py-oracle")]
    /// 엔진 폴더를 아직 정하지 않음.
    NotConfigured,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(m) => write!(f, "셀렉터 엔진 입출력 오류: {m}"),
            #[cfg(feature = "py-oracle")]
            Self::Protocol(m) => write!(f, "셀렉터 엔진 응답 오류: {m}"),
            #[cfg(feature = "py-oracle")]
            Self::Timeout => write!(f, "셀렉터 계산 시간 초과"),
            #[cfg(feature = "py-oracle")]
            Self::Cancelled => write!(f, "셀렉터 계산 취소됨"),
            #[cfg(feature = "py-oracle")]
            Self::Closed => write!(f, "셀렉터 엔진 세션이 끝남"),
            Self::Manifest(m) => write!(f, "셀렉터 엔진 목록 오류: {m}"),
            #[cfg(feature = "py-oracle")]
            Self::Mismatch(d) => write!(f, "셀렉터 엔진이 묶음 목록과 다름: {}", d.join("; ")),
            #[cfg(feature = "py-oracle")]
            Self::NotConfigured => write!(f, "셀렉터 엔진 위치가 정해지지 않음"),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}
