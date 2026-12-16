// 화면 시험 도구(R0690): html_serve.rs(앱이 쓰는 그 응답 만들기)를 작은 HTTP 서버로 돌린다 — 브라우저(WebView2 와 같은 엔진)에서 CSP·sandbox 를 실제로 보려고.
// 앱 빌드에는 들어가지 않는다. 빌드: rustc --edition 2021 -O crates/ergo-note-plugin/tools/html_serve_http.rs -o <출력>
// 사용: html_serve_http <볼트 폴더> <포트> [문서 출처 CSP 표현, 기본 http://ergohtml.localhost] — 토큰은 t0, 127.0.0.1 에만 묶는다.
#[path = "../src/html_serve.rs"]
#[allow(dead_code)]
mod html_serve;

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("사용: html_serve_http <볼트 폴더> <포트> [출처]");
        std::process::exit(2);
    }
    let base = std::fs::canonicalize(&a[1]).expect("볼트 폴더");
    let src = a.get(3).cloned().unwrap_or_else(|| "http://ergohtml.localhost".into());
    let roots: HashMap<String, std::path::PathBuf> = HashMap::from([("t0".to_string(), base)]);
    let l = TcpListener::bind(("127.0.0.1", a[2].parse().expect("포트"))).expect("포트 열기");
    println!("ready");
    for conn in l.incoming() {
        let Ok(mut s) = conn else { continue };
        let (roots, src) = (roots.clone(), src.clone());
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match s.read(&mut chunk) { Ok(0) | Err(_) => return, Ok(n) => buf.extend_from_slice(&chunk[..n]) }
            }
            let head = String::from_utf8_lossy(&buf).to_string();
            let target = head.lines().next().unwrap_or("").split(' ').nth(1).unwrap_or("/").to_string();
            let (path, query) = target.split_once('?').unwrap_or((&target, ""));
            let r = html_serve::respond(&roots, &|_| false, path, query, &src);
            let mut out = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", r.status, r.body.len());
            for (k, v) in &r.headers { out.push_str(&format!("{k}: {v}\r\n")); }
            out.push_str("\r\n");
            let _ = s.write_all(out.as_bytes());
            let _ = s.write_all(&r.body);
        });
    }
}
