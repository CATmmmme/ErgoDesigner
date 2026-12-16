//! 파이썬 원본과 맞춰 보는 시험(`#[ignore]`) 공용 — 원본 폴더와 실행 파일은 환경변수로만 받는다.

/// (`DRAWBOM_REF` 원본 폴더, `DRAWBOM_PYTHON` 파이썬 실행 파일)
pub fn original() -> (String, String) {
    let need = |k: &str| std::env::var(k).unwrap_or_else(|_| panic!("환경변수 {k} 를 정하세요(DRAWBOM_REF = 파이썬 원본 폴더, DRAWBOM_PYTHON = 파이썬 실행 파일)"));
    (need("DRAWBOM_REF"), need("DRAWBOM_PYTHON"))
}
