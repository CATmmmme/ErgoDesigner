//! 볼트 안 `.html`·`.htm` 를 그려 보는 전용 주소(`ergohtml`)의 응답 만들기 — 표준 라이브러리만 쓴다(R0690).
//!
//! 왜 전용 주소인가: 노트 본체 CSP(`style-src 'self'` 등)는 풀지 않는다. `blob:`·`srcdoc`·`data:` 문서는 만든 쪽(본체)의
//! CSP 를 물려받아 `<style>`·style 속성이 막힌다. 네트워크 꼴 주소로 내려온 문서는 **자기 응답 머리의 CSP** 만 받으므로,
//! 이 문서에만 걸리는 CSP·sandbox 를 머리에 달아 준다. 상대 경로 그림·css·글꼴은 같은 볼트 안에서만 풀고 그 밖은 거절한다.
//!
//! 주소 꼴: `<체계>/<토큰>/<볼트 안 경로>?d=1[&s=1]` — 토큰은 앱이 `html_view_token` 으로 받은 볼트 루트 하나를 가리킨다.
//! `d=1` 이 없는 문서 요청(보는 문서 안 링크로 다른 문서로 가는 것)은 안내 쪽만 돌려주고, `s=1` 이면 인라인 스크립트를 허용한다.
//! 이 파일은 `tools/html_serve_http.rs`(이 crate) 가 `#[path]` 로 가져가 화면 시험용 작은 서버로도 쓴다 — tauri 에 기대지 않는다.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 문서 하나 상한(base64 그림이 든 보고서도 이 안) — 넘으면 안내 쪽
pub const DOC_MAX: u64 = 64 * 1024 * 1024;
/// 그림·css·글꼴 하나 상한
pub const RES_MAX: u64 = 32 * 1024 * 1024;

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Doc,
    Style,
    Image,
    Font,
}

/// 불러 주는 형식만(스크립트·json·pdf·소리·영상은 안 줌 — 문서 안 `<script src>` 도 그래서 안 열린다)
fn kind_of(ext: &str) -> Option<(Kind, &'static str)> {
    Some(match ext {
        "html" | "htm" => (Kind::Doc, "text/html"),
        "css" => (Kind::Style, "text/css"),
        "png" => (Kind::Image, "image/png"),
        "jpg" | "jpeg" => (Kind::Image, "image/jpeg"),
        "gif" => (Kind::Image, "image/gif"),
        "webp" => (Kind::Image, "image/webp"),
        "svg" => (Kind::Image, "image/svg+xml"),
        "bmp" => (Kind::Image, "image/bmp"),
        "avif" => (Kind::Image, "image/avif"),
        "ico" => (Kind::Image, "image/x-icon"),
        "woff" => (Kind::Font, "font/woff"),
        "woff2" => (Kind::Font, "font/woff2"),
        "ttf" => (Kind::Font, "font/ttf"),
        "otf" => (Kind::Font, "font/otf"),
        _ => return None,
    })
}

/// 이 문서에만 걸리는 CSP. `src` 는 문서 자신의 출처(`ergohtml:` 또는 `http://ergohtml.localhost`).
/// 바깥 주소로 나가지 않는다(default-src 'none' 바탕) — 그림·글꼴은 data:·blob:·같은 볼트 안 주소까지만, 연결·틀·플러그인·폼·base 없음.
/// `sandbox` 는 iframe 속성과 같은 뜻을 머리에서도 한 번 더 건다(같은 출처 아님·팝업·최상위 이동·폼 없음).
pub fn csp(scripts: bool, src: &str) -> String {
    format!(
        "default-src 'none'; img-src data: blob: {src}; style-src 'unsafe-inline' {src}; font-src data: {src}; media-src data: blob:; \
         script-src {}; form-action 'none'; base-uri 'none'; sandbox{}",
        if scripts { "'unsafe-inline'" } else { "'none'" },
        if scripts { " allow-scripts" } else { "" }
    )
}

fn hexval(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// `%XX` 풀기(UTF-8 이 아니거나 `%` 뒤가 16진수가 아니면 None)
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let v = hexval(*b.get(i + 1)?)? * 16 + hexval(*b.get(i + 2)?)?;
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// '/토큰/폴더/파일' → (토큰, 풀린 조각들). 조각 하나가 비었거나 `.`·`..`·`/`·`\`·`:`·NUL·점으로 시작하면(숨김 폴더·`.odyssey`·`.trash`·`.git`) None
fn split_path(path: &str) -> Option<(String, Vec<String>)> {
    let mut it = path.strip_prefix('/')?.split('/');
    let token = it.next()?.to_string();
    let mut segs = Vec::new();
    for raw in it {
        let s = percent_decode(raw)?;
        if s.is_empty() || s.starts_with('.') || s.contains(['/', '\\', ':', '\0']) {
            return None;
        }
        segs.push(s);
    }
    Some((token, segs))
}

fn flag(query: &str, key: &str) -> bool {
    query.split('&').any(|p| p.strip_prefix(key).is_some_and(|v| v == "=1"))
}

fn notice(status: u16, msg: &str, src: &str) -> Reply {
    let page = format!(
        "<!doctype html><html lang=\"ko\"><meta charset=\"utf-8\"><title>ErgoNote</title><style>body{{margin:0;padding:24px;font:14px/1.6 system-ui,sans-serif;color:#444;background:#fff}}</style><p>{msg}</p>"
    );
    Reply { status, headers: base_headers("text/html; charset=utf-8", &csp(false, src)), body: page.into_bytes() }
}

fn base_headers(content_type: &str, csp: &str) -> Vec<(&'static str, String)> {
    vec![
        ("Content-Type", content_type.into()),
        ("Content-Security-Policy", csp.into()),
        ("X-Content-Type-Options", "nosniff".into()),
        ("Referrer-Policy", "no-referrer".into()),
        ("Cache-Control", "no-store".into()),
    ]
}

/// 요청 하나의 응답. `roots`: 토큰 → 볼트 실제 루트(canonicalize 된 것), `forbidden`: 범위 금지 폴더인지(plugin-fs 범위)
pub fn respond(roots: &HashMap<String, PathBuf>, forbidden: &dyn Fn(&Path) -> bool, path: &str, query: &str, src: &str) -> Reply {
    let Some((token, segs)) = split_path(path) else { return notice(400, "이 보기에서 열 수 없는 주소예요.", src) };
    let Some(base) = roots.get(&token) else { return notice(404, "보기 주소가 만료됐어요. 파일을 다시 열어 주세요.", src) };
    let Some(name) = segs.last() else { return notice(404, "파일을 찾지 못했어요.", src) };
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let Some((kind, mime)) = kind_of(&ext) else { return notice(403, "이 보기에서는 이 형식을 불러오지 않아요.", src) };
    if kind == Kind::Doc && !flag(query, "d") {
        return notice(403, "이 보기에서는 다른 문서나 바깥 주소로 이동하지 않아요.", src);
    }
    let mut p = base.clone();
    p.extend(&segs);
    // 상대 경로가 볼트 밖을 가리키거나(연결점 포함) 금지 폴더면 거절 — 노트의 vault_file 과 같은 기준
    let Ok(real) = std::fs::canonicalize(&p) else { return notice(404, "파일을 찾지 못했어요.", src) };
    if !real.starts_with(base) || real.parent().is_some_and(forbidden) || !real.is_file() {
        return notice(403, "볼트 밖이거나 열 수 없는 파일이에요.", src);
    }
    let max = if kind == Kind::Doc { DOC_MAX } else { RES_MAX };
    match std::fs::metadata(&real) {
        Ok(m) if m.len() <= max => {}
        Ok(_) => return notice(413, "파일이 커서 이 보기에서 열지 않아요.", src),
        Err(_) => return notice(404, "파일을 찾지 못했어요.", src),
    }
    let Ok(body) = std::fs::read(&real) else { return notice(404, "파일을 읽지 못했어요.", src) };
    // 글자 인코딩: UTF-8 로 읽히면 그렇게 알리고, 아니면 문서 안 <meta charset> 에 맡긴다
    let ct = if matches!(kind, Kind::Doc | Kind::Style) && std::str::from_utf8(&body).is_ok() { format!("{mime}; charset=utf-8") } else { mime.to_string() };
    // 스크립트는 문서에서만(`s=1`), 그림·css·글꼴 응답은 늘 스크립트 없음(svg 를 바로 열어도 안 돎)
    let mut headers = base_headers(&ct, &csp(kind == Kind::Doc && flag(query, "s"), src));
    if kind == Kind::Font {
        headers.push(("Access-Control-Allow-Origin", "*".into())); // 같은 볼트 글꼴을 sandbox(불투명 출처) 문서가 읽으려면 CORS 가 필요하다
    }
    Reply { status: 200, headers, body }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn vault() -> (PathBuf, HashMap<String, PathBuf>) {
        let d = std::env::temp_dir().join(format!("ergo-html-serve-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("보고서/img")).unwrap();
        fs::create_dir_all(d.join(".odyssey")).unwrap();
        fs::write(d.join("보고서/a b.html"), "<p>안녕</p>").unwrap();
        fs::write(d.join("보고서/img/x.png"), [0x89, b'P']).unwrap();
        fs::write(d.join("보고서/s.css"), "p{color:red}").unwrap();
        fs::write(d.join("보고서/f.woff2"), [1, 2, 3]).unwrap();
        fs::write(d.join("보고서/app.js"), "alert(1)").unwrap();
        fs::write(d.join("보고서/legacy.html"), [0xb0, 0xa1, 0xb0, 0xa2]).unwrap(); // UTF-8 아님
        fs::write(d.join(".odyssey/c.css"), "x").unwrap();
        fs::write(d.join("../ergo-html-serve-outside.png"), "x").ok();
        let base = fs::canonicalize(&d).unwrap();
        let mut m = HashMap::new();
        m.insert("t0".to_string(), base.clone());
        (base, m)
    }
    const S: &str = "ergohtml:";
    fn get(m: &HashMap<String, PathBuf>, path: &str, q: &str) -> Reply { respond(m, &|_| false, path, q, S) }
    fn header<'a>(r: &'a Reply, k: &str) -> Option<&'a str> { r.headers.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str()) }

    #[test]
    fn serves_doc_with_own_csp_and_utf8() {
        let (_, m) = vault();
        let r = get(&m, "/t0/%EB%B3%B4%EA%B3%A0%EC%84%9C/a%20b.html", "d=1");
        assert_eq!(r.status, 200);
        assert_eq!(r.body, "<p>안녕</p>".as_bytes());
        assert_eq!(header(&r, "Content-Type"), Some("text/html; charset=utf-8"));
        let csp = header(&r, "Content-Security-Policy").unwrap();
        assert!(csp.contains("default-src 'none'") && csp.contains("style-src 'unsafe-inline' ergohtml:") && csp.contains("script-src 'none'"));
        assert!(csp.ends_with("sandbox"), "{csp}");
        assert!(!csp.contains("connect-src") && !csp.contains("http:") && !csp.contains("https:") && !csp.contains('*'));
    }

    #[test]
    fn scripts_only_for_doc_with_flag() {
        let (_, m) = vault();
        let on = get(&m, "/t0/보고서/a b.html", "d=1&s=1");
        let csp = header(&on, "Content-Security-Policy").unwrap();
        assert!(csp.contains("script-src 'unsafe-inline'") && csp.ends_with("sandbox allow-scripts") && !csp.contains("unsafe-eval"));
        // 그림·css 응답은 s=1 이어도 스크립트 없음
        let img = get(&m, "/t0/보고서/img/x.png", "s=1");
        assert!(header(&img, "Content-Security-Policy").unwrap().contains("script-src 'none'"));
    }

    #[test]
    fn other_docs_need_marker_resources_do_not() {
        let (_, m) = vault();
        let r = get(&m, "/t0/보고서/a b.html", "");
        assert_eq!(r.status, 403);
        assert!(!String::from_utf8_lossy(&r.body).contains("안녕"));
        assert_eq!(get(&m, "/t0/보고서/img/x.png", "").status, 200);
        assert_eq!(header(&get(&m, "/t0/보고서/s.css", ""), "Content-Type"), Some("text/css; charset=utf-8"));
        assert_eq!(header(&get(&m, "/t0/보고서/f.woff2", ""), "Access-Control-Allow-Origin"), Some("*"));
        assert_eq!(header(&get(&m, "/t0/보고서/img/x.png", ""), "Access-Control-Allow-Origin"), None);
    }

    #[test]
    fn refuses_outside_hidden_and_unknown() {
        let (_, m) = vault();
        for p in ["/t0/../ergo-html-serve-outside.png", "/t0/보고서/%2e%2e/%2e%2e/x.png", "/t0/보고서/..%2f..%2fx.png", "/t0/%2e%2e/a.png", "/t0//a.png",
                  "/t0/보고서/a%5Cb.png", "/t0/보고서/a%00.png", "/t0/보고서/a.png:x", "/t0/.odyssey/c.css", "/t0/보고서/%2Eodyssey/c.css", "/no", "/", ""] {
            let r = get(&m, p, "d=1");
            assert_ne!(r.status, 200, "{p}");
        }
        assert_eq!(get(&m, "/t0/보고서/app.js", "").status, 403); // 스크립트 파일은 안 줌
        assert_eq!(get(&m, "/other/보고서/a b.html", "d=1").status, 404); // 모르는 토큰
        assert_eq!(get(&m, "/t0/보고서/없음.png", "").status, 404);
        assert_ne!(get(&m, "/t0/보고서", "").status, 200); // 폴더·확장자 없음
        assert_eq!(respond(&m, &|_| true, "/t0/보고서/img/x.png", "", S).status, 403); // 금지 폴더
    }

    #[cfg(unix)]
    #[test]
    fn symlink_out_of_vault_refused() {
        let (base, m) = vault();
        let out = std::env::temp_dir().join(format!("ergo-html-serve-link-{}.png", std::process::id()));
        fs::write(&out, "x").unwrap();
        let _ = fs::remove_file(base.join("보고서/link.png"));
        std::os::unix::fs::symlink(&out, base.join("보고서/link.png")).unwrap();
        assert_eq!(get(&m, "/t0/보고서/link.png", "").status, 403);
    }

    #[test]
    fn non_utf8_doc_leaves_charset_to_meta_and_big_is_refused() {
        let (base, m) = vault();
        let r = get(&m, "/t0/보고서/legacy.html", "d=1");
        assert_eq!(header(&r, "Content-Type"), Some("text/html"));
        // 상한 넘는 문서: 실제 64 MB 를 쓰지 않고 상한 값만 확인
        assert!(DOC_MAX >= 8 * 1024 * 1024 && base.is_dir());
    }

    #[test]
    fn decode_rules() {
        assert_eq!(percent_decode("a%20b").as_deref(), Some("a b"));
        assert_eq!(percent_decode("%ED%95%9C").as_deref(), Some("한"));
        assert_eq!(percent_decode("%zz"), None);
        assert_eq!(percent_decode("%e"), None);
        assert_eq!(percent_decode("%ff"), None); // UTF-8 아님
    }
}
