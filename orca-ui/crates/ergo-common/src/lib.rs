//! Ergo 앱들이 같이 쓰는 공용 crate (R0714) — std 만 쓴다(시험용 상대만 dev-dependency).
//!
//! - [`app_colors`]: 앱 대표색·테마 약속 v3. 원본은 이 파일 하나이고 ErgoNote·ErgoPad·ErgoHub(저장소 ErgoDesigner `apps/{note,pad,hub}`) 플러그인 crate 가 경로 의존으로 쓴다.
//!   ErgoViewer·ErgoLauncher 의 `app_colors.rs` 는 아직 바이트 복사본이다(이 파일과 sha256 이 같아야 한다).
//! - [`designer`]: ErgoDesigner(통합 앱)가 켜져 있는지 보고, 단독판을 그쪽 탭으로 넘긴다.
pub mod app_colors;
pub mod designer;
