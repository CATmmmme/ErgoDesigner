// .html 그려 보기 격리를 실제 Tauri 창(리눅스는 WebKitGTK, 윈도는 WebView2)에서 보는 시험 도구(R0690) — 앱 빌드에는 안 들어간다. 실행: scripts/html_probe.sh
// 앱과 같은 응답 처리기(html_serve.rs·html_view.rs)·같은 CSP(probe 설정은 tauri.conf.json 에서 그대로 복사)·같은 웹 코드(web/ 사본)를 쓰고,
// 문서가 새려는 곳(127.0.0.1 의 작은 서버)과 IPC 명령(probe_leak)에 닿는 것을 기록한다. 닿으면 '없어야 할 흔적'이다.
#[path = "../../crates/ergo-note-plugin/src/html_serve.rs"]
mod html_serve;
#[path = "../../crates/ergo-note-plugin/src/html_view.rs"]
mod html_view;

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::Manager;

/// html_view.rs 가 `crate::vault_cmd::vault_root` 를 부른다 — 시험에서는 범위 확인 없이 실제 경로만
mod vault_cmd {
    pub fn vault_root(_app: &tauri::AppHandle, root: &str) -> Result<std::path::PathBuf, String> {
        std::fs::canonicalize(root).map_err(|e| e.to_string())
    }
}

struct Report(Arc<Mutex<std::fs::File>>);

fn note(r: &Report, line: &str) {
    if let Ok(mut f) = r.0.lock() {
        let _ = writeln!(f, "{line}");
    }
}

#[tauri::command]
fn probe_args() -> serde_json::Value {
    serde_json::json!({ "vault": std::env::var("PROBE_VAULT").unwrap_or_default(), "netPort": std::env::var("PROBE_NETPORT").unwrap_or_default() })
}

#[tauri::command]
fn probe_report(r: tauri::State<Report>, text: String) {
    note(&r, &format!("PAGE {text}"));
}

/// 문서 안 스크립트가 IPC 로 이 명령에 닿으면 안 된다 — 닿으면 LEAK 줄이 남는다
#[tauri::command]
fn probe_leak(r: tauri::State<Report>) {
    note(&r, "LEAK ipc command reached from the page (probe_leak)");
}

#[tauri::command]
fn probe_exit(app: tauri::AppHandle) {
    app.exit(0);
}

fn main() {
    let out = PathBuf::from(std::env::var("PROBE_REPORT").expect("PROBE_REPORT"));
    let report = Report(Arc::new(Mutex::new(std::fs::File::create(out).expect("보고 파일"))));
    // 새는 곳: 문서가 바깥 주소로 나가면 여기 연결이 닿는다
    if let Ok(port) = std::env::var("PROBE_NETPORT") {
        let l = std::net::TcpListener::bind(("127.0.0.1", port.parse().expect("포트"))).expect("새는 곳 포트");
        let f = report.0.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut c = c;
                let mut b = [0u8; 512];
                let n = c.read(&mut b).unwrap_or(0);
                let line = String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or("").to_string();
                if let Ok(mut f) = f.lock() {
                    let _ = writeln!(f, "LEAK net hit: {line}");
                }
            }
        });
    }
    let log = report.0.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .manage(html_view::HtmlViews::default())
        .manage(report)
        .register_asynchronous_uri_scheme_protocol(html_view::SCHEME, move |ctx, req, responder| {
            if let Ok(mut f) = log.lock() {
                let _ = writeln!(f, "REQ {} {}?{}", req.uri().scheme_str().unwrap_or(""), req.uri().path(), req.uri().query().unwrap_or(""));
            }
            html_view::handle(ctx, req, responder)
        })
        .invoke_handler(tauri::generate_handler![html_view::html_view_token, probe_args, probe_report, probe_leak, probe_exit])
        .setup(|app| {
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .run(tauri::generate_context!("tools/probe/tauri.conf.json"))
        .expect("probe 시작 실패");
}
