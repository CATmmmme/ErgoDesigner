//! 볼트 안 `.html`·`.htm` 보기 — Tauri 쪽 연결(R0690). 응답 만들기는 `html_serve.rs`(표준 라이브러리만).
//! 웹 쪽이 `html_view_token` 으로 볼트 루트 하나의 토큰을 받아 `ergohtml` 주소(윈도 `http://ergohtml.localhost/…`, 그 밖 `ergohtml://localhost/…`)
//! 를 만들고 `sandbox` iframe 에 건다. 문서·그림·css 는 이 처리기가 같은 볼트 안에서만 읽어 응답 머리에 전용 CSP 를 달아 준다.

use crate::html_serve;
use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

pub const SCHEME: &str = "ergohtml";

#[derive(Default)]
pub struct HtmlViews(Mutex<HashMap<String, PathBuf>>);

/// 고른 볼트 폴더 하나의 보기 토큰(같은 볼트면 같은 토큰). 볼트 루트가 plugin-fs 범위에 없으면 거절한다.
#[tauri::command]
pub fn html_view_token(app: tauri::AppHandle, state: tauri::State<HtmlViews>, root: String) -> Result<String, String> {
    let base = crate::vault_cmd::vault_root(&app, &root)?;
    let mut map = state.0.lock().map_err(|_| "잠금 실패")?;
    if let Some((k, _)) = map.iter().find(|(_, v)| **v == base) {
        return Ok(k.clone());
    }
    // 추측하기 어려운 토큰(프로세스마다 다른 해시 씨앗) — 어차피 응답은 이 볼트 루트 안으로 한정된다
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_usize(map.len());
    let token = format!("{:016x}", h.finish());
    map.insert(token.clone(), base);
    Ok(token)
}

/// 문서 자신의 출처를 CSP 출처 표현으로: 맞춤 체계(`ergohtml://localhost`)는 체계만, 윈도의 `http://ergohtml.localhost` 는 그대로
fn source_of(uri: &tauri::http::Uri) -> String {
    match uri.scheme_str() {
        Some(s) if s == SCHEME => format!("{SCHEME}:"),
        Some(s) => format!("{s}://{}", uri.authority().map_or("", |a| a.as_str())),
        None => format!("{SCHEME}:"),
    }
}

pub fn handle<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: tauri::http::Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    let (path, query, src) = (req.uri().path().to_string(), req.uri().query().unwrap_or("").to_string(), source_of(req.uri()));
    // 큰 파일을 화면 스레드에서 읽지 않게 따로 돈다
    std::thread::spawn(move || {
        use tauri_plugin_fs::FsExt;
        let roots = app.state::<HtmlViews>().0.lock().map(|m| m.clone()).unwrap_or_default();
        let scope = app.fs_scope();
        let r = html_serve::respond(&roots, &|d: &Path| scope.is_forbidden(d), &path, &query, &src);
        let mut b = tauri::http::Response::builder().status(r.status);
        for (k, v) in r.headers {
            b = b.header(k, v);
        }
        responder.respond(b.body(r.body).unwrap_or_else(|_| tauri::http::Response::new(Vec::new())));
    });
}
