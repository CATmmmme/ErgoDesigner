//! Python 사용자 함수(W9-2 UF1, design-plan 45행·X21): `py_call("파일.py", "함수", 인자…)` `[AI 제안]`(이름) — 문서 폴더의 `.py` 에 쓴 함수를 식에서 부른다(C/Fortran DLL 대체).
//! 파일 함수와 같은 통로다: 파일은 **그 식 영역에 직접 적은 글 상수**여야 하고, 호스트가 문서 폴더 아래 `.py` 만(include 와 같은 경로 검사) 읽어 넣은 소스 글(`FileKind::Py`)을 쓴다 —
//! 이 파일은 경로를 열지 않는다. 호출은 `Environment::userfunc` 엔진(넷째 보조, 기호·셀렉터·솔버 보조와 다른 프로세스)이 한다.
//! 형 `[AI 제안]`: 인자·결과는 유한한 무차원 실수 스칼라뿐(단위 붙은 값·복소수·행렬·글은 거절, 결과가 수가 아니거나 NaN·무한이면 오류 값). 함수 이름은 밑줄로 시작하지 않는 식별자만.
//! 신뢰하지 않은 문서(`code_allowed` 가 false)는 보조를 부르기 전에 `unsupported` — 이 규칙 하나가 Python 코드를 막는 유일한 장치다(코드 자체는 가둘 수 없다).
use super::{
    arity,
    convert::scalar_value,
    fileio::{BLOCKED, loaded_file},
};
use crate::{
    UserCall, Value,
    files::{FileKind, FileValue},
    value::{Work, error},
};
use pad_units::Meta;

pub(super) const NAMES: &[&str] = &["py_call"];

/// 한 호출의 인자 수 상한 `[AI 제안]` — 손으로 쓴 수치 함수에 넉넉하고 요청 한 줄이 작게 남는다.
const MAX_ARGS: usize = 16;

pub(super) const NO_ENGINE: &str = "Python 사용자 함수 보조가 설치되어 있지 않아 py_call 을 쓸 수 없습니다 — 설치 프로그램을 다시 실행해 기호 계산 구성요소를 설치하세요";

/// 부를 수 있는 함수 이름: 비지 않고 밑줄로 시작하지 않는 식별자(보조가 `str.isidentifier` 로 다시 본다).
fn callable_name(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_alphabetic()) && chars.all(|c| c == '_' || c.is_alphanumeric())
}

/// 인자 하나 → 유한한 무차원 실수. 단위·복소수·불완전한 값·글·행렬은 거절.
fn number_arg(v: &Value, n: usize) -> Result<f64, Value> {
    let (x, meta) = v.real().map_err(|e| match e {
        Value::Error { code, .. } if code == "type_error" => error("type_error", format!("py_call 의 {n}번째 인자는 실수 스칼라여야 합니다")),
        other => other,
    })?;
    if meta != Meta::default() {
        return Err(error("unit_mismatch", format!("py_call 의 {n}번째 인자에 단위가 있습니다 — 단위로 나눈 수를 넘기세요")));
    }
    Ok(x)
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    if !work.env().code_allowed() {
        return Err(error("unsupported", BLOCKED));
    }
    work.check()?;
    let [Value::Str(path), Value::Str(function), rest @ ..] = args else {
        return Err(if args.len() < 2 { arity(name) } else { error("type_error", "py_call 의 앞 두 인자(파일 경로, 함수 이름)는 글이어야 합니다") });
    };
    if rest.len() > MAX_ARGS {
        return Err(error("arity_error", format!("py_call 은 함수 인자를 {MAX_ARGS}개까지 받습니다")));
    }
    if !callable_name(function) {
        return Err(error("domain_error", "함수 이름은 밑줄로 시작하지 않는 식별자여야 합니다"));
    }
    let numbers = rest.iter().enumerate().map(|(i, v)| number_arg(v, i + 1)).collect::<Result<Vec<_>, _>>()?;
    let file = loaded_file(work, FileKind::Py, path)?;
    let source = match &file.value {
        Ok(FileValue::Text(s)) => s,
        Ok(_) => return Err(error("file_error", "Python 파일 해독 결과가 글이 아닙니다")),
        Err(e) => return Err(error("file_error", e.clone())),
    };
    let Some(engine) = work.env().userfunc() else { return Err(error("unsupported", NO_ENGINE)) };
    let call = UserCall { path, fingerprint: file.fingerprint, source, function, args: &numbers };
    let x = engine.call(&call, &|| work.env().cancelled()).map_err(|f| error(&f.code, f.message))?;
    if !x.is_finite() {
        return Err(error("py_bad_result", "함수의 결과가 유한한 수가 아닙니다"));
    }
    Ok(scalar_value(x, Meta::default()))
}

#[cfg(test)]
mod tests {
    use super::callable_name;

    #[test]
    fn edge_callable_names() {
        assert!(callable_name("f") && callable_name("kappa_2") && callable_name("응력"));
        assert!(!callable_name("") && !callable_name("_f") && !callable_name("__import__") && !callable_name("2f") && !callable_name("a.b") && !callable_name("a b"));
    }
}
