//! 화면 없는 규칙·자료(파이썬 판 drawbom/core 대응). Tauri·창 의존을 두지 않는다.

// W1 바탕 규칙 — 원본 drawbom/core/<같은 이름>.py
pub mod appinfo;
pub mod changelog;
pub mod dialogs;
pub mod excel_io;
pub mod explorer;
pub mod float;
pub mod labeltags;
pub mod owner;
pub mod paths;
pub mod proc;
mod py;
pub mod settings;
pub use drawbom_theme; // DrawBOM 테마 색 계산 — 화면 쪽(hub-plugin)도 같은 것을 쓴다

// W0 틀 — 작업 공간(탭·칸)·시작 표식
pub mod update_mark;
pub mod workspace;

// 도구별 규칙(W2~W7) — 도구마다 `tools/<키>/` 폴더 하나
pub mod tools;

// 할 일 동기화(R0688) — 동기화 서버와 할 일 자료 폴더를 맞춘다(종단간 암호)
pub mod todosync;

// W9 설정·업데이트 — 원본 drawbom/core/<같은 이름>.py
pub mod update;
pub mod update_check;
pub mod update_github;
pub mod settings_io;
pub mod migrate;
pub mod feedback;
pub mod diagnostics;

#[cfg(test)]
mod testutil;
