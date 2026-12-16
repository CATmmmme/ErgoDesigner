//! Python 사용자 함수 경계(W9-2 UF1, design-plan 45행·X21): `py_call("파일.py", "함수", 인자…)` 가 부르는 넷째 보조의 패드 쪽 계약.
//! pad-core 는 보조 프로세스를 모른다 — 호스트(pad-app)가 [`UserFuncEngine`] 을 채우고 `Environment::userfunc` 로 내놓는다.
//! 소스 글은 호스트가 검사한 핸들에서 읽어 `LoadedFile`(`FileKind::Py`)에 넣어 둔 것이고, 엔진은 그 글을 실행할 뿐 경로를 열지 않는다.

/// 호출 한 건. 인자·결과는 유한한 f64 스칼라(무차원)뿐이다.
pub struct UserCall<'a> {
    /// 문서 폴더 기준 상대 경로(식에 적은 글 상수 그대로) — 보조의 모듈 이름표·오류 위치에만 쓴다.
    pub path: &'a str,
    /// 소스 바이트 지문. 같은 경로에서 지문이 바뀌면 보조는 파일을 다시 읽어 들인다.
    pub fingerprint: u64,
    pub source: &'a str,
    pub function: &'a str,
    pub args: &'a [f64],
}

/// 호출 실패. `code` 는 오류 값의 code, `message` 는 사람이 읽을 문장.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserCallFailure {
    pub code: String,
    pub message: String,
}

impl UserCallFailure {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self { code: code.to_owned(), message: message.into() }
    }
}

/// 묶인 Python 사용자 함수 엔진. 구현은 pad-app(`pad_sym::UserFuncService` 를 감쌈), 시험은 가짜 엔진.
pub trait UserFuncEngine: Send + Sync {
    /// 호출 한 건. `cancelled` 가 참이 되면 진행 중 호출을 끊는다(보조 프로세스를 끈다).
    fn call(&self, call: &UserCall<'_>, cancelled: &dyn Fn() -> bool) -> Result<f64, UserCallFailure>;
}
