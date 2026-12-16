//! 손 시험 합성 문서(scripts/make_manual_test_doc.py)가 실제 읽기 경로(Docs::open → pad-file)로 열리고 모든 수식이 오류 없이 계산되는지.
//! 환경변수 ERGO_PAD_MANUAL_DOC 에 파일 경로, ERGO_PAD_MANUAL_DOC_REGIONS 에 기대 영역 수가 있을 때만 검사한다(없으면 건너뜀 — 생성 파일은 저장소에 없다).
use pad_app::Docs;
use std::path::PathBuf;

#[test]
fn generated_manual_doc_opens_without_errors() {
    let (Some(path), Some(n)) = (std::env::var_os("ERGO_PAD_MANUAL_DOC"), std::env::var("ERGO_PAD_MANUAL_DOC_REGIONS").ok()) else {
        return;
    };
    let n: usize = n.parse().expect("ERGO_PAD_MANUAL_DOC_REGIONS 는 정수");
    let summary = Docs::default().open(&PathBuf::from(path)).expect("열기");
    assert_eq!(summary["regions"].as_array().map(Vec::len), Some(n));
    let errors = summary["results"].as_object().map_or(usize::MAX, |o| o.values().filter(|v| v.get("error").is_some()).count());
    assert_eq!(errors, 0);
    assert_eq!(summary["warnings"].as_array().map(Vec::len), Some(0));
}
