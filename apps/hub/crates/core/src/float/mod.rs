//! 떠 있는 창(W8) — 새 창으로 열기(탭·도구 모음)·바탕화면 시계·회의 창·알람·트레이의 **규칙**. 창을 만들고 소리를 내는 일은 허브 플러그인 `float`(`hub-plugin/src/float.rs`)와 ErgoDesigner 껍데기의 몫이고
//! 여기는 창·운영체제 의존이 없다(가짜 모니터 목록·가짜 드라이버로 리눅스에서 시험한다).
//! 원본: drawbom/core/{float_window,float_bundle,screen,clockstyle,breaks}.py · ui/{desk_clock,tray,meeting_desk,alarm_ui,breaks_ui,toolbox_window,float_window}.py 의 순수 부분.
//! 한 프로세스에 창이 여럿인 구조라(원본은 창마다 프로세스 — 뮤텍스·pid·우편함·감독이 있었다) 그 틀은 [`tracker`]·[`control`] 로 갈음했다. 대응은 docs/stage3/float.md.

pub mod alarm;
pub mod breaks;
pub mod clockstyle;
pub mod control;
pub mod desk;
pub mod geom;
pub mod meet_desk;
pub mod screen;
pub mod tracker;
pub mod tray;

#[cfg(test)]
mod tests;
