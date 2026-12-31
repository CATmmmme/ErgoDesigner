//! 교재 판 화면 시험용 작은 서버(창 없음, 교재 팩 설계서 S2) — 앱이 쓰는 그 Rust(`PackStore` 설치·`Books`·`book_serve::respond`)를 http 로 내어 실제 Chrome 에서 틀을 본다.
//! 출처: ErgoNote `crates/ergo-note-plugin/tools/html_serve_http.rs`(R0690)의 방식(앱 Rust 응답 만들기를 작은 서버로 돌려 `--host-resolver-rules` 로 전용 주소에 잇는다)을 따랐다.
//! 사용: `book_http --packs <.odpack 폴더> --install BOOKT-s1.odpack[,…] --key <test.pub> --work <빈 폴더> [--extra <가짜 팩 뿌리> --extra-name SCREEN]`
//!   · 진짜 시험 키 팩은 `<work>/packs` 에 `PackStore::install` 로 설치한다(서명·files 대조를 그대로 탄다).
//!   · `--extra` 는 서명 없이 `app/books/` 구조만 가진 폴더 — 화면 시험 전용 교재(격리 점검·멈춤·메시지 범람)를 같은 처리기로 내주려는 것이고, 색인 읽기(`read_pack_books`)는 똑같이 files 행(폴더를 해시해 만든 행)과 대조한다.
//! 계산기 화면(R0768)은 `http://ergocalc.localhost:<포트>/<팩>/<화면>.html?d=1` → `calc_serve::respond`, 목록은 `calc_screens`.
//! 길: `GET <체계 아닌 http>/<팩>/<책>/<장>.html?…` → `book_serve::respond`(응답 머리는 그대로) · `POST /invoke {cmd,args}` → book_index·book_state_get·book_state_set·book_status 의 몸.
//! 시작하면 표준 출력에 `listening <포트>` 한 줄. 진짜 자료 폴더(`app.odyssey.pad`)는 열지 않는다 — 모든 상태는 `--work` 아래다.

use ergo_pad_plugin::book_serve::{self, BookIndex, Reply, sha256_hex};
use ergo_pad_plugin::books::Books;
use ergo_pad_plugin::calc_serve;
use pad_sel::Manifest;
use pad_sel::pack::{Consent, PackStore};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// 가짜 팩 뿌리(`app/books/**`)를 훑어 files 행(경로 → (크기, sha256))을 만든다.
fn rows_of(root: &Path) -> BTreeMap<String, (u64, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<String, (u64, String)>) {
        for e in std::fs::read_dir(dir).expect("폴더 읽기") {
            let p = e.expect("항목").path();
            if p.is_dir() {
                walk(&p, root, out);
            } else {
                let bytes = std::fs::read(&p).expect("파일 읽기");
                let rel = p.strip_prefix(root).expect("뿌리 안").to_string_lossy().replace('\\', "/");
                out.insert(rel, (bytes.len() as u64, sha256_hex(&bytes)));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(&root.join("app/books"), root, &mut out);
    out
}

struct Server {
    books: Books,
    extra: Option<(String, PathBuf)>,
    port: u16,
    /// 시험 전용: 색인에서 감춘 장 키(`<팩>/<책>/<장>`) — 판이 색인을 읽은 뒤 팩에서 장이 사라진 상황(404 안내)을 만든다
    hidden: std::sync::Mutex<Vec<String>>,
}

impl Server {
    /// 진짜 설치 팩 + 가짜 팩의 합친 색인(요청마다 새로 — 시험 서버라 빠르다)
    fn index(&self) -> BookIndex {
        let mut idx = BookIndex::clone(&self.books.index(true));
        if let Some((name, root)) = &self.extra {
            match book_serve::read_pack_books(name, "screen", root, &rows_of(root)) {
                Ok(Some(p)) => idx.packs.push(p),
                Ok(None) => {}
                Err(why) => idx.problems.push(why),
            }
        }
        let hidden = self.hidden.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        for p in &mut idx.packs {
            for b in &mut p.books {
                b.chapters.retain(|c| !hidden.contains(&format!("{}/{}/{}", p.pack, b.id, c.id)));
            }
        }
        idx
    }

    fn base(&self) -> String {
        format!("http://ergobook.localhost:{}/", self.port)
    }

    fn invoke(&self, cmd: &str, a: &Value) -> Result<Value, String> {
        match cmd {
            "book_index" => {
                let mut v = self.index().to_json();
                v["base"] = json!(self.base());
                Ok(v)
            }
            "calc_screens" => Ok(calc_serve::list(&self.index().screens, &format!("http://{}.localhost:{}/", calc_serve::SCHEME, self.port))),
            "book_state_get" => Ok(self.books.state_get()),
            "book_state_set" => {
                let key = a["key"].as_str().ok_or("key 없음")?;
                self.books.state_set(key, a["opened"].as_u64(), a["step"].as_str(), a["seen"].as_bool(), a["opening"].as_bool())
            }
            "book_status" => Ok(Books::status_in(&self.index(), a["pack"].as_str().unwrap_or(""), a["book"].as_str().unwrap_or(""), a["chapter"].as_str().unwrap_or(""), a["sha256"].as_str(), &a["anchors"].as_array().map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default(), a["withCite"].as_bool().or(a["with_cite"].as_bool()).unwrap_or(false))),
            "book_test_hide" => {
                self.hidden.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(a["key"].as_str().ok_or("key 없음")?.to_string());
                Ok(Value::Null)
            }
            // 앱 화면이 시작할 때 부르는 나머지 명령은 화면 시험 대역이 답한다(여기서는 모른다).
            other => Err(format!("모르는 명령: {other}")),
        }
    }

    fn handle(&self, mut s: TcpStream) {
        let mut reader = BufReader::new(s.try_clone().expect("소켓 복제"));
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            return;
        }
        let (method, target) = {
            let mut it = line.split_whitespace();
            (it.next().unwrap_or("").to_string(), it.next().unwrap_or("/").to_string())
        };
        let (mut len, mut host) = (0usize, String::new());
        loop {
            let mut h = String::new();
            if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                break;
            }
            let low = h.to_ascii_lowercase();
            if let Some(v) = low.strip_prefix("content-length:") {
                len = v.trim().parse().unwrap_or(0);
            } else if let Some(v) = low.strip_prefix("host:") {
                host = v.trim().to_string();
            }
        }
        let mut body = vec![0u8; len];
        let _ = reader.read_exact(&mut body);
        let (path, query) = target.split_once('?').unwrap_or((&target, ""));
        let reply = if method == "POST" && path == "/invoke" {
            let req: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
            let ok = self.invoke(req["cmd"].as_str().unwrap_or(""), &req["args"]);
            let out = match ok {
                Ok(v) => json!({"ok": v}),
                Err(e) => json!({"err": e}),
            };
            Reply { status: 200, headers: vec![("Content-Type", "application/json".into()), ("Cache-Control", "no-store".into())], body: out.to_string().into_bytes() }
        } else if host.starts_with(&format!("{}.", calc_serve::SCHEME)) {
            calc_serve::respond(&self.index().screens, path, query)
        } else {
            // 윈도 WebView2 의 사용자 정의 체계 꼴(`http://ergobook.localhost`)과 같은 출처 표현 — 시험에서는 포트가 붙는다.
            let src = format!("http://{host}");
            book_serve::respond(&self.index(), path, query, &src)
        };
        let mut head = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", reply.status, reply.body.len());
        for (k, v) in &reply.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        let _ = s.write_all(head.as_bytes()).and_then(|()| s.write_all(&reply.body));
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let packs = PathBuf::from(arg(&args, "--packs").expect("--packs"));
    let work = PathBuf::from(arg(&args, "--work").expect("--work"));
    let key_line = std::fs::read_to_string(arg(&args, "--key").expect("--key")).expect("키 파일").lines().nth(1).unwrap_or_default().to_string();
    std::fs::create_dir_all(&work).expect("작업 폴더");
    let store = PackStore::with_keys(&work.join("packs"), &[&key_line]);
    for name in arg(&args, "--install").unwrap_or_default().split(',').filter(|n| !n.is_empty()) {
        match store.install(&packs.join(name), &Manifest::wasm_host(), Consent::default()) {
            Ok(Ok(_)) => {}
            other => panic!("{name} 설치 실패: {other:?}"),
        }
    }
    let extra = arg(&args, "--extra").map(|root| (arg(&args, "--extra-name").unwrap_or_else(|| "SCREEN".into()), PathBuf::from(root)));
    let listener = TcpListener::bind("127.0.0.1:0").expect("포트");
    let port = listener.local_addr().expect("주소").port();
    let server = Arc::new(Server { books: Books::new(store, work.join("state")), extra, port, hidden: std::sync::Mutex::new(Vec::new()) });
    println!("listening {port}");
    let _ = std::io::stdout().flush();
    for conn in listener.incoming().flatten() {
        let server = server.clone();
        std::thread::spawn(move || server.handle(conn));
    }
}
