//! 도구별 규칙 — 도구 하나가 폴더 하나(`tools/<도구 키>/`)를 통째로 가진다. 한 묶음은 자기 폴더 안만 고치므로 여럿이 함께 일해도 겹치지 않는다.
//! 약속은 docs/설계도.md 5절 '도구별 파일 자리'. 여기 `pub mod` 줄은 틀이 미리 일곱 다 적어 두었다 — 도구를 옮길 때 이 파일은 고치지 않는다.

pub mod shortcuts; // W2 바로가기
pub mod drawing_path; // W3 도면 복사
pub mod drawing_index; // W4 도면 검색
pub mod bom_compare; // W5 BOM 비교
pub mod bom_check; // W6 BOM 검사
pub mod dwg_edit; // W6 도면 수정
pub mod todo; // W7 할 일 관리
