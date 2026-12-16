//! PDF 내보내기(design-plan 8.5): 숨은 인쇄 창(visible false, 작업 표시줄 없음)에 web/print.html 을 띄워 문서 요약을 정적 HTML 로 다 그리게 하고,
//! 창이 "다 그렸다"를 알리면(doc_print_ready) WebView2 `ICoreWebView2_7::PrintToPdf` 로 파일에 쓴 뒤 창을 닫는다.
//! 요약은 명령을 받은 순간의 값 복사라 인쇄 중 편집은 다음 인쇄에 반영된다. 창은 어떤 경로로 끝나도 `Cleanup` 이 닫는다.
use pad_app::{PrintWaits, snapshot_page_mm};
use serde_json::Value;
use std::{
    path::Path,
    sync::mpsc::{self, RecvTimeoutError},
    time::Duration,
};
use crate::Options;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

/// 창이 요약을 다 그리고 신호를 낼 때까지. 200쪽 PDF ≤ 20 s 목표(design-plan 8.4)의 세 배.
const READY_TIMEOUT: Duration = Duration::from_secs(60);
/// PrintToPdf 완료까지.
const PRINT_TIMEOUT: Duration = Duration::from_secs(120);

/// 창을 닫고 준비 신호 등록을 지운다(Drop 이라 오류·시간 초과·성공 모두).
struct Cleanup<'a> {
    window: WebviewWindow,
    waits: &'a PrintWaits,
    label: String,
}

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        self.waits.forget(&self.label);
        let _ = self.window.destroy();
    }
}

async fn wait<T: Send + 'static>(rx: mpsc::Receiver<T>, limit: Duration, what: &str) -> Result<T, String> {
    let got = tauri::async_runtime::spawn_blocking(move || rx.recv_timeout(limit)).await.map_err(|e| format!("{what} 기다리기 실패: {e}"))?;
    got.map_err(|e| match e {
        RecvTimeoutError::Timeout => format!("{what}: 시간 초과({}초)", limit.as_secs()),
        RecvTimeoutError::Disconnected => format!("{what}: 인쇄 창이 답 없이 닫혔습니다"),
    })
}

/// `snapshot`(Docs::print_snapshot)을 `path` 의 PDF 로 쓴다. 인쇄 화면 주소와 웹 자료 폴더는 `options` 가 정한다. `path` 는 pad_app::pdf_path 로 이미 거른 것.
pub async fn export(app: &AppHandle, options: &Options, mut snapshot: Value, path: &Path) -> Result<(), String> {
    stamp_saved(&mut snapshot);
    let page = snapshot_page_mm(&snapshot)?;
    let waits = app.state::<PrintWaits>();
    let (label, ready) = waits.register()?;
    // 요약은 창을 만들 때 심는다: 페이지 스크립트가 도는 순간 이미 있다(CSP 대상이 아닌 WebView2 문서 생성 스크립트).
    let mut builder = WebviewWindowBuilder::new(app, &label, options.print_url())
        .title("PDF 내보내기")
        .visible(false)
        .initialization_script(format!("window.__PAD_PRINT__ = {snapshot};"));
    #[cfg(desktop)]
    {
        builder = builder.skip_taskbar(true).focused(false); // 모바일 창 빌더에는 없다(PDF 인쇄 창은 데스크톱 몫)
    }
    if let Some(dir) = (options.web_data_dir)(app) {
        builder = builder.data_directory(dir);
    }
    if let Some(args) = options.browser_args {
        builder = builder.additional_browser_args(args);
    }
    let window = builder
        .build()
        .map_err(|e| {
            waits.forget(&label);
            format!("인쇄 창을 만들지 못했습니다: {e}")
        })?;
    let _cleanup = Cleanup { window: window.clone(), waits: &waits, label };

    wait(ready, READY_TIMEOUT, "인쇄 화면 그리기").await??;

    let (tx, done) = mpsc::channel();
    let target = path.to_path_buf();
    window
        .with_webview(move |view| {
            if let Err(e) = start(&view, &target, page, &tx) {
                let _ = tx.send(Err(e));
            }
        })
        .map_err(|e| format!("인쇄 화면에 접근하지 못했습니다: {e}"))?;
    wait(done, PRINT_TIMEOUT, "PDF 쓰기").await?
}

#[cfg(not(windows))]
fn start(_: &tauri::webview::PlatformWebview, _: &Path, _: (f64, f64), _: &mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    Err("PDF 내보내기는 Windows(WebView2)에서만 됩니다".into())
}

/// 메인 스레드에서 PrintToPdf 를 시작한다. 끝은 완료 처리기가 `tx` 로 알린다(여기서 기다리지 않는다 — 메시지 루프를 막지 않는다).
#[cfg(windows)]
fn start(view: &tauri::webview::PlatformWebview, path: &Path, page_mm: (f64, f64), tx: &mpsc::Sender<Result<(), String>>) -> Result<(), String> {
    use std::{iter::once, os::windows::ffi::OsStrExt};
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT, ICoreWebView2Environment6, ICoreWebView2_7},
        PrintToPdfCompletedHandler,
    };
    use windows_core::{Interface, PCWSTR};

    // A4(방향은 문서가 정함), 여백 15 mm(web/toc.js MARGIN_MM 과 같아야 함 — 머리글·바닥글은 화면이 쪽 상자 안에 그린다). 단위는 인치.
    // 가로여도 Orientation 은 PORTRAIT 로 두고 PageWidth/PageHeight 에 방향이 반영된 쪽 크기(297×210)를 그대로 준다:
    // 공식 문서(icorewebview2printsettings)는 Orientation 이 크기를 맞바꾸는지 밝히지 않아, LANDSCAPE 를 함께 주면 맞바꿈이 겹쳐 세로가 될 수 있다.
    let (page_w, page_h) = (page_mm.0 / 25.4, page_mm.1 / 25.4);
    const MARGIN: f64 = 15.0 / 25.4;
    let fail = |what: &'static str| move |e: windows_core::Error| format!("{what}: {e}");

    // SAFETY: WebView2 COM 호출. 메인 스레드(with_webview 가 보장)에서, 살아 있는 컨트롤러·환경에 대해서만 부른다.
    unsafe {
        let core = view.controller().CoreWebView2().map_err(fail("WebView2 얻기"))?;
        let core7: ICoreWebView2_7 = core.cast().map_err(fail("이 WebView2 런타임은 PrintToPdf 를 지원하지 않습니다"))?;
        let env6: ICoreWebView2Environment6 = view.environment().cast().map_err(fail("이 WebView2 런타임은 인쇄 설정을 지원하지 않습니다"))?;
        let settings = env6.CreatePrintSettings().map_err(fail("인쇄 설정 만들기"))?;
        settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT).map_err(fail("인쇄 설정"))?;
        settings.SetPageWidth(page_w).map_err(fail("인쇄 설정"))?;
        settings.SetPageHeight(page_h).map_err(fail("인쇄 설정"))?;
        settings.SetMarginTop(MARGIN).map_err(fail("인쇄 설정"))?;
        settings.SetMarginBottom(MARGIN).map_err(fail("인쇄 설정"))?;
        settings.SetMarginLeft(MARGIN).map_err(fail("인쇄 설정"))?;
        settings.SetMarginRight(MARGIN).map_err(fail("인쇄 설정"))?;
        settings.SetShouldPrintBackgrounds(true).map_err(fail("인쇄 설정"))?;
        settings.SetShouldPrintHeaderAndFooter(false).map_err(fail("인쇄 설정"))?;

        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
        let done = tx.clone();
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, success| {
            let outcome = match (result, success) {
                (Err(e), _) => Err(format!("PrintToPdf 실패: {e}")),
                (Ok(()), false) => Err("PrintToPdf 가 PDF 를 쓰지 못했다고 답했습니다".to_string()),
                (Ok(()), true) => Ok(()),
            };
            let _ = done.send(outcome);
            Ok(())
        }));
        core7.PrintToPdf(PCWSTR(wide.as_ptr()), &settings, &handler).map_err(fail("PrintToPdf 시작"))
    }
}

/// 요약의 `path`(문서 표시 경로)가 실제 파일이면 그 수정 시각(epoch ms)을 `saved_ms` 로 심는다 — 바닥글 `{saved}`(저장 날짜, 계획서 Q-H)용.
/// 파일이 아니면(새 문서·표시 경로가 실경로가 아님) 심지 않아 화면이 오늘 날짜를 쓴다. 날짜 글로 바꾸는 일은 지역 시간대를 아는 화면(toc.js savedDate)이 한다.
fn stamp_saved(snapshot: &mut Value) {
    let ms = snapshot["path"]
        .as_str()
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64);
    if let (Some(ms), Some(map)) = (ms, snapshot.as_object_mut()) {
        map.insert("saved_ms".into(), ms.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stamps_mtime_of_existing_file() {
        let file = std::env::temp_dir().join(format!("pad_print_stamp_{}.txt", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let mut s = json!({ "path": file.to_string_lossy() });
        stamp_saved(&mut s);
        let _ = std::fs::remove_file(&file);
        // 방금 쓴 파일이라 지금과 한 시간 안
        let ms = s["saved_ms"].as_u64().expect("saved_ms");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        assert!(ms <= now + 1000 && now - ms < 3_600_000);
    }

    #[test]
    fn no_stamp_without_file() {
        for path in [json!(null), json!("Z:/없는/폴더/없음.odpad"), json!("")] {
            let mut s = json!({ "path": path });
            stamp_saved(&mut s);
            assert!(s.get("saved_ms").is_none(), "{s}");
        }
    }
}
