//! 알림 영역(트레이) 메뉴 글 — 원본 ui/tray.py 의 `menu_items` 글. 허브 단독판 트레이(`src-tauri/src/tray.rs`)와 그 규칙(`menu_items`·`close_action`·`icon_action`·`quit_plan`·닫기 감시 `watch_step`·`Choice` 따위)은
//! R0748(2026-12-12)로 걷었다 — 트레이는 ErgoDesigner 껍데기 것 하나(`shell/src/tray.rs`)이고, 거기서 쓰는 메뉴 글 둘만 남겼다. 옛 규칙은 걷기 직전 커밋 `cc4a4294` 의 이 파일에 있다.

pub const FLOAT_OFF_TEXT: &str = "플로팅 모두 끄기";
pub const FLOAT_ON_TEXT: &str = "플로팅 다시 띄우기";
