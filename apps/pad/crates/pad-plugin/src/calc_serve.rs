//! 팩에 든 계산기 화면(`screens`, R0768)을 격리 틀에 내주는 전용 주소(`ergocalc`)의 응답 — tauri 에 기대지 않는다.
//! 설계 원본: Odyssey `work/engineer/ergodesigner/팩-화면-설계.md` 2단계 '격리'. 교재(`book_serve`)와 같은 방식이고 그 읽기·대조 함수를 그대로 쓴다.
//!
//! 주소 꼴: `<체계>/<팩>/<화면 id>.html?d=1`. 내주는 것은 서명된 pack.json 의 `screens` 에 적힌 html 뿐이고, 응답마다 그 파일의 sha256 을 서명된 `files` 행과 다시 대조한다.
//! 화면은 바깥 자원 없는 한 파일이다 — 파일·인터넷·부모 문서에 닿는 길은 CSP 와 sandbox 가 막고, 앱과는 인사 때 받은 포트로만 말한다.
use crate::book_serve::{ReadErr, Reply, percent_decode, read_verified};
use pad_sel::screen_decl::{MAX_SCREEN_BYTES, Screen};
use serde_json::{Value, json};
use std::path::PathBuf;

/// 전용 주소 체계 이름.
pub const SCHEME: &str = "ergocalc";

/// 정상 팩의 화면 하나 — `root` 는 설치 폴더, 크기와 sha256 은 서명된 `files` 행.
#[derive(Clone, Debug)]
pub struct ScreenEntry {
    pub pack: String,
    pub version: String,
    pub root: PathBuf,
    pub screen: Screen,
    pub bytes: u64,
    pub sha256: String,
}

/// 메뉴를 만드는 목록(`calc_screens` 명령의 응답). 파일 경로는 내보내지 않는다.
pub fn list(screens: &[ScreenEntry], base: &str) -> Value {
    let rows: Vec<Value> = screens
        .iter()
        .map(|s| json!({"pack": s.pack, "version": s.version, "id": s.screen.id, "title": s.screen.title, "tool": s.screen.tool, "wants": s.screen.wants, "src": format!("{base}{}/{}.html?d=1", s.pack, s.screen.id)}))
        .collect();
    json!({"screens": rows})
}

/// 이 화면에만 걸리는 CSP: 인라인 스크립트·스타일과 data: 그림·글꼴만. 연결·틀·플러그인·폼·base 없음, eval 없음.
pub fn csp() -> &'static str {
    "default-src 'none'; img-src data:; style-src 'unsafe-inline'; font-src data:; script-src 'unsafe-inline'; form-action 'none'; base-uri 'none'; sandbox allow-scripts"
}

fn reply(status: u16, csp: &str, body: Vec<u8>) -> Reply {
    let headers = [
        ("Content-Type", "text/html; charset=utf-8"),
        ("Content-Security-Policy", csp),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        ("Cache-Control", "no-store"),
    ];
    Reply { status, headers: headers.into_iter().map(|(k, v)| (k, v.to_string())).collect(), body }
}

fn notice(status: u16, msg: &str) -> Reply {
    let page = format!("<!doctype html><html lang=\"ko\"><meta charset=\"utf-8\"><style>body{{padding:24px;font:14px/1.6 system-ui,sans-serif}}</style><p>{msg}</p>");
    reply(status, "default-src 'none'; style-src 'unsafe-inline'; sandbox", page.into_bytes())
}

/// '/팩/화면.html' → (팩, 화면 id)
fn split_path(path: &str) -> Option<(String, String)> {
    let mut parts = path.strip_prefix('/')?.split('/').map(percent_decode);
    let (pack, file) = (parts.next()??, parts.next()??);
    if parts.next().is_some() || [&pack, &file].iter().any(|s| s.is_empty() || s.starts_with('.') || s.contains(['/', '\\', ':', '\0'])) {
        return None;
    }
    Some((pack, file.strip_suffix(".html")?.to_string()))
}

pub fn respond(screens: &[ScreenEntry], path: &str, query: &str) -> Reply {
    let Some((pack, id)) = split_path(path) else { return notice(400, "이 보기에서 열 수 없는 주소입니다.") };
    if !query.split('&').any(|p| p == "d=1") {
        return notice(403, "이 보기에서는 다른 문서나 바깥 주소로 옮겨 가지 않습니다.");
    }
    let Some(s) = screens.iter().find(|s| s.pack == pack && s.screen.id == id) else { return notice(404, "계산기 화면을 찾지 못했습니다. 팩을 다시 들여오세요.") };
    match read_verified(&s.root, &s.screen.entry, s.bytes, &s.sha256, MAX_SCREEN_BYTES) {
        Ok(body) => reply(200, csp(), body),
        Err(ReadErr::Changed) => notice(409, "팩 파일이 바뀌었습니다. 팩을 다시 들여오세요."),
        Err(ReadErr::TooBig) => notice(413, "화면 파일이 너무 큽니다."),
        Err(ReadErr::Missing) => notice(404, "화면 파일을 찾지 못했습니다. 팩을 다시 들여오세요."),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::book_serve::sha256_hex;

    fn entry(dir: &std::path::Path) -> ScreenEntry {
        let body = b"<!doctype html><p>sample</p>";
        std::fs::create_dir_all(dir.join("app/screens")).unwrap();
        std::fs::write(dir.join("app/screens/s.html"), body).unwrap();
        let screen = Screen { id: "s".into(), title: "표본".into(), tool: "sample".into(), entry: "app/screens/s.html".into(), needs: vec![], wants: vec![] };
        ScreenEntry { pack: "SAMPLE".into(), version: "1".into(), root: dir.into(), screen, bytes: body.len() as u64, sha256: sha256_hex(body) }
    }

    #[test]
    fn only_a_listed_unchanged_screen_is_served_with_its_own_policy() {
        let dir = std::env::temp_dir().join(format!("pad-calc-serve-{}", std::process::id()));
        let list = [entry(&dir)];
        let ok = respond(&list, "/SAMPLE/s.html", "d=1");
        assert_eq!((ok.status, ok.body.as_slice()), (200, b"<!doctype html><p>sample</p>".as_slice()));
        let policy = &ok.headers.iter().find(|(k, _)| *k == "Content-Security-Policy").unwrap().1;
        assert!(policy.starts_with("default-src 'none'") && policy.ends_with("sandbox allow-scripts") && !policy.contains("http"), "{policy}");
        for (path, query, status) in [
            ("/SAMPLE/s.html", "", 403),
            ("/SAMPLE/t.html", "d=1", 404),
            ("/OTHER/s.html", "d=1", 404),
            ("/SAMPLE/../s.html", "d=1", 400),
            ("/SAMPLE/%2e%2e%2fpack.html", "d=1", 400),
            ("/SAMPLE/app/screens/s.html", "d=1", 400),
            ("/SAMPLE/pack.json", "d=1", 400),
        ] {
            let r = respond(&list, path, query);
            assert_eq!(r.status, status, "{path}?{query}");
            assert!(r.headers.iter().any(|(k, v)| *k == "Content-Security-Policy" && !v.contains("script")), "안내 쪽은 스크립트가 없다");
        }
        std::fs::write(dir.join("app/screens/s.html"), b"<!doctype html><p>simple</p>").unwrap();
        assert_eq!(respond(&list, "/SAMPLE/s.html", "d=1").status, 409, "크기가 같아도 바뀐 파일은 내주지 않는다");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
