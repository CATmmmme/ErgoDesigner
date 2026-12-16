// ErgoNote 설치형 진입점 — 앱 본체는 라이브러리(lib.rs)에 있고 안드로이드도 같은 `run` 을 쓴다(R0688).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// 한 파일 판: WebView2Loader.dll 을 exe 안에서 읽는다(윈도 GNU 대상만 — msvc 는 정적 .lib 로 이미 exe 안).
// 링커가 라이브러리 묶음에서 빼먹지 않게 실행 파일 쪽에 둔다(`#[no_mangle]` 로 wry 의 미해결 기호를 채우는 파일이라서).
#[cfg(all(windows, target_env = "gnu"))]
mod webview2_loader;

fn main() {
    ergo_note_lib::run();
}
