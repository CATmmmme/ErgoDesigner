//! 요청 경로 처리 — `sync_server.py` 의 `make_handler` 안 `Handler` 와 같은 경로·상태 코드·오류 글을 낸다.

use crate::format::*;
use crate::http::*;
use crate::pairing::{Pairing, RateLimiter};
use crate::store::{StoreError, SyncStore};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

pub struct App {
    pub store: Arc<SyncStore>,
    pub pairing: Arc<Pairing>,
    pub limiter: RateLimiter,
    pub web_root: PathBuf,
    pub log: Log,
}

/// 파이썬 핸들러에서 잡히지 않는 예외(응답 없이 연결이 닫힘)·소켓 오류도 같이 담는다
pub enum Fail {
    Value(String),
    Store(StoreError),
    /// 파이썬이 잡지 못하고 연결을 끊는 경우(JSON 이 객체가 아님 등)
    Crash,
    Io(io::Error),
}

impl From<StoreError> for Fail {
    fn from(e: StoreError) -> Self {
        Fail::Store(e)
    }
}
impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Self {
        Fail::Io(e)
    }
}

type FR<T = ()> = Result<T, Fail>;

fn vfail<T>(m: &str) -> FR<T> {
    Err(Fail::Value(m.to_string()))
}

const MSG_NOT_FOUND_UPLOAD: &str = "올리기가 없어요(끊겼거나 오래돼 정리됨). 처음부터 다시 올려 주세요.";

// ---------- 주소 해석 ----------
pub fn percent_decode(s: &str, plus: bool) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() => {
                out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'%'));
                i += 3;
            }
            b'+' if plus => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `urllib.parse.urlsplit(path)` 의 경로·질의와 `parse_qs(keep_blank_values=True)` 첫 값 — 파이썬 `Handler._query`
pub fn split_target(target: &str) -> (String, HashMap<String, String>) {
    let mut t = target;
    // 절대 주소 꼴(http://host/path)은 경로만
    if let Some(r) = t.strip_prefix("http://").or_else(|| t.strip_prefix("https://")) {
        t = match r.find(['/', '?', '#']) {
            Some(i) => &r[i..],
            None => "",
        };
    }
    let t = t.split('#').next().unwrap_or("");
    let (path, query) = match t.split_once('?') {
        Some((p, q)) => (p, q),
        None => (t, ""),
    };
    let mut path = path.to_string();
    if path.starts_with("//") {
        path = format!("/{}", path.trim_start_matches('/'));
    }
    let mut q: HashMap<String, String> = HashMap::new();
    for item in query.split('&') {
        if item.is_empty() {
            continue;
        }
        let (k, v) = item.split_once('=').unwrap_or((item, ""));
        q.entry(percent_decode(k, true)).or_insert_with(|| percent_decode(v, true));
    }
    (path, q)
}

/// 파이썬 `re.fullmatch(r"bytes=(\d*)-(\d*)", header.strip())` — 숫자 둘(빈 칸 가능)
fn parse_range(h: &str) -> Option<(&str, &str)> {
    let r = h.trim().strip_prefix("bytes=")?;
    let (a, b) = r.split_once('-')?;
    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    (digits(a) && digits(b)).then_some((a, b))
}

fn sat_int(s: &str) -> i128 {
    s.bytes().fold(0i128, |v, c| v.saturating_mul(10).saturating_add((c - b'0') as i128))
}

pub fn mime_for(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match ext.as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "md" => "text/markdown",
        "txt" | "text" | "conf" | "def" | "list" | "log" | "in" | "ksh" | "pl" | "bat" | "c" | "h" => "text/plain",
        "csv" => "text/csv",
        "py" => "text/x-python",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpe" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/vnd.microsoft.icon",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "xml" => "application/xml",
        "xhtml" | "xht" => "application/xhtml+xml",
        "webmanifest" => "application/manifest+json",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "wav" => "audio/x-wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => return None,
    })
}

// ---------- 연결 ----------
struct Ctx<'a> {
    app: &'a App,
    conn: &'a mut Conn,
    req: &'a Request,
    peer: &'a str,
    body_done: bool,
    close: bool,
    head_only: bool,
}

pub fn serve_connection(app: &App, stream: TcpStream) {
    let peer = stream.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    // 머리·본문을 따로 쓰면 Nagle + 지연 ACK 로 요청마다 루프백 21~42ms 를 기다린다(파이썬 서버 결함 찾기 2026-11-19)
    let _ = stream.set_nodelay(true);
    let mut conn = Conn::new(stream);
    loop {
        let req = match conn.read_head() {
            Ok(r) => r,
            Err(HeadErr::Closed) => return,
            Err(HeadErr::Reply { code, message, explain, bare }) => {
                let _ = write_error(&mut conn.stream, &ErrOut { code, message: &message, explain: explain.as_deref(), head_only: false, bare }, &*app.log, "");
                return;
            }
        };
        let close = req.close;
        if req.ge11() && req.header("Expect").is_some_and(|e| e.eq_ignore_ascii_case("100-continue")) && conn.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").is_err() {
            return;
        }
        let mut ctx = Ctx { app, conn: &mut conn, req: &req, peer: &peer, body_done: false, close, head_only: req.method == "HEAD" };
        let res = match req.method.as_str() {
            "GET" | "HEAD" => ctx.do_get(),
            "POST" => ctx.do_post(),
            "PUT" => ctx.do_put(),
            "DELETE" => ctx.do_delete(),
            m => {
                let msg = format!("Unsupported method ({})", py_repr(m));
                ctx.close = true;
                write_error(&mut ctx.conn.stream, &ErrOut { code: 501, message: &msg, explain: None, head_only: false, bare: req.v09() }, &*app.log, &req.requestline).map_err(Fail::Io)
            }
        };
        match res {
            Ok(()) if !ctx.close => {}
            Ok(()) => return,
            Err(Fail::Io(_)) => return,
            Err(Fail::Crash) => {
                (app.log)(&format!("처리하지 못한 요청이라 연결을 닫았어요: \"{}\"", req.requestline));
                return;
            }
            Err(_) => return,
        }
    }
}

impl<'a> Ctx<'a> {
    fn log(&self, code: u16) {
        (self.app.log)(&format!("\"{}\" {} -", self.req.requestline, code));
    }

    /// 본문을 안 읽고 답하면(401·429·오류) 남은 본문이 다음 요청으로 읽히지 않게 연결을 닫는다
    fn close_header(&mut self) -> bool {
        let cl = self.req.header("Content-Length").filter(|s| !s.is_empty()).unwrap_or("0");
        let unread = !self.body_done && cl != "0";
        if unread {
            self.close = true;
        }
        unread && matches!(self.req.method.as_str(), "PUT" | "POST")
    }

    fn send_head(&mut self, code: u16, length: u64, ctype: &str, extra: &[(String, String)]) -> FR {
        let ch = self.close_header();
        let h = if self.req.v09() { String::new() } else { head_text(code, length, ctype, ch, extra) };
        self.log(code);
        self.conn.stream.write_all(h.as_bytes())?;
        Ok(())
    }

    fn send(&mut self, code: u16, body: &[u8], ctype: &str, extra: &[(String, String)]) -> FR {
        let ch = self.close_header();
        let mut out = if self.req.v09() { Vec::new() } else { head_text(code, body.len() as u64, ctype, ch, extra).into_bytes() };
        self.log(code);
        if !self.head_only {
            out.extend_from_slice(body);
        }
        self.conn.stream.write_all(&out)?;
        Ok(())
    }

    fn json(&mut self, code: u16, v: &Value, extra: &[(String, String)]) -> FR {
        self.send(code, dumps(v, Style::RESPONSE).as_bytes(), "application/json; charset=utf-8", extra)
    }

    fn err(&mut self, code: u16, msg: &str) -> FR {
        self.json(code, &json!({ "error": msg }), &[])
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.req.header(name)
    }

    fn length(&self) -> FR<i128> {
        let n = py_int_or0(self.header("Content-Length")).map_err(Fail::Value)?;
        if n < 0 {
            return vfail("Content-Length 가 올바르지 않습니다");
        }
        Ok(n)
    }

    fn body(&mut self, limit: i128) -> FR<Vec<u8>> {
        let n = self.length()?;
        if n > limit {
            return vfail("파일이 너무 큽니다");
        }
        let mut data = Vec::new();
        if n > 0 {
            let got = Read::take(&mut *self.conn, n as u64).read_to_end(&mut data)?;
            if (got as i128) < n {
                return Err(Fail::Io(io::Error::from(io::ErrorKind::UnexpectedEof)));
            }
        }
        self.body_done = true;
        Ok(data)
    }

    fn json_body(&mut self, limit: i128) -> FR<Value> {
        let b = self.body(limit)?;
        if b.is_empty() {
            return Ok(json!({}));
        }
        let t = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b);
        serde_json::from_slice(t).map_err(|e| Fail::Value(format!("JSON 을 읽지 못했어요: {e}")))
    }

    fn big(&self) -> bool {
        self.header("X-Big") == Some("1")
    }

    /// 같은 PC 의 대리 서버(tailscale serve 등) 뒤에서는 모든 요청이 127.0.0.1 로 보인다 — 넘겨받은 주소가 있으면 바깥 기기로 본다(등록 코드 발급·잠금·속도 제한)
    fn ip(&self) -> String {
        let via = self.header("X-Forwarded-For").unwrap_or("").split(',').next().unwrap_or("").trim();
        if !via.is_empty() && LOOPBACK.contains(&self.peer) {
            via.to_string()
        } else {
            self.peer.to_string()
        }
    }

    fn limited(&mut self) -> FR<bool> {
        let wait = self.app.limiter.wait(&self.ip());
        if wait == 0 {
            return Ok(false);
        }
        self.json(429, &json!({"error": "요청이 너무 많아요. 잠시 뒤에 다시 해 주세요."}), &[("Retry-After".into(), wait.to_string())])?;
        Ok(true)
    }

    fn auth(&mut self) -> FR<Option<(String, String)>> {
        let key = self.header("X-Device-Key").map(str::to_string);
        match self.app.store.device_for_key(key.as_deref()) {
            Some(d) => {
                self.app.store.touch_device(&d.0)?;
                Ok(Some(d))
            }
            None => {
                self.err(401, "등록되지 않은 기기입니다. 기기 등록 코드를 넣어 주세요.")?;
                Ok(None)
            }
        }
    }

    // ---------- GET·HEAD ----------
    fn do_get(&mut self) -> FR {
        let (path, q) = split_target(&self.req.target);
        if !path.starts_with("/api/") {
            return self.static_file(&path);
        }
        if self.limited()? {
            return Ok(());
        }
        match self.get_api(&path, &q) {
            Err(Fail::Store(StoreError::NotFound)) => self.err(404, "파일이 없습니다"),
            Err(Fail::Value(m)) | Err(Fail::Store(StoreError::Value(m))) => self.err(400, &m),
            Err(Fail::Store(StoreError::Io(e))) => Err(Fail::Io(e)),
            Err(Fail::Store(_)) => Err(Fail::Crash),
            r => r,
        }
    }

    fn get_api(&mut self, path: &str, q: &HashMap<String, String>) -> FR {
        let qs = |k: &str| q.get(k).map(String::as_str);
        if path == "/api/info" {
            let v = self.app.store.get_vault().is_some();
            return self.json(200, &json!({"app": "ErgoNote Sync", "version": APP_VERSION, "vault": v, "big": true}), &[]);
        }
        let Some(dev) = self.auth()? else { return Ok(()) };
        match path {
            "/api/whoami" => self.json(200, &json!({"device_id": dev.0, "name": dev.1}), &[]),
            "/api/vault" => match self.app.store.get_vault() {
                Some(v) => self.json(200, &v, &[]),
                None => self.err(404, "아직 볼트 암호가 정해지지 않았어요"),
            },
            "/api/changes" => {
                let since = py_int_or0(qs("since")).map_err(Fail::Value)?;
                let v = self.app.store.changes(since, self.big());
                self.json(200, &v, &[])
            }
            "/api/entry" => match self.app.store.entry(qs("id").unwrap_or(""))? {
                Some(e) => self.json(200, &json!({"entry": e}), &[]),
                None => self.err(404, "파일이 없습니다"),
            },
            "/api/file" => {
                let ver = match qs("version") {
                    Some(v) if !v.is_empty() => Some(py_int(v).map_err(Fail::Value)?),
                    _ => None,
                };
                let (fh, size, info) = self.app.store.open_blob(qs("id").unwrap_or(""), ver)?;
                let extra = vec![("X-Version".to_string(), info.version.to_string()), ("X-Hmac".to_string(), info.hmac.clone().unwrap_or_default())];
                if size as i128 > BIG_MIN as i128 && !self.big() {
                    // 옛 앱은 큰 암호문을 풀지 못한다 — 통째로 보내지 않고 빈 본문(풀기 실패 → 건너뜀)
                    return self.send(200, b"", "application/octet-stream", &extra);
                }
                self.send_blob(fh, size, extra)
            }
            "/api/history" => {
                let v = self.app.store.history(qs("id").unwrap_or(""), self.big())?;
                self.json(200, &json!({"versions": v}), &[])
            }
            "/api/deleted" => {
                let v = self.app.store.deleted_files();
                self.json(200, &json!({"files": v}), &[])
            }
            "/api/devices" => {
                let v = self.app.store.list_devices();
                self.json(200, &json!({"devices": v, "me": dev.0}), &[])
            }
            _ => self.err(404, "없는 주소입니다"),
        }
    }

    /// 파일을 STREAM_PIECE 씩 흘려 보낸다. Range: bytes=a-b / a- / -n 한 구간이면 206
    fn send_blob(&mut self, mut fh: fs::File, size: u64, mut extra: Vec<(String, String)>) -> FR {
        let size = size as i128;
        let (mut start, mut end, mut code) = (0i128, size - 1, 200u16);
        if let Some((a, b)) = self.header("Range").and_then(parse_range) {
            if !a.is_empty() || !b.is_empty() {
                if !a.is_empty() {
                    start = sat_int(a);
                    end = if b.is_empty() { size - 1 } else { sat_int(b) }.min(size - 1);
                } else {
                    start = (size - sat_int(b)).max(0);
                }
                if start >= size || start > end {
                    return self.send(416, b"", "application/octet-stream", &[("Content-Range".into(), format!("bytes */{size}"))]);
                }
                code = 206;
                extra.push(("Content-Range".into(), format!("bytes {start}-{end}/{size}")));
            }
        }
        let n = if size > 0 { end - start + 1 } else { 0 };
        extra.push(("Accept-Ranges".into(), "bytes".into()));
        self.send_head(code, n as u64, "application/octet-stream", &extra)?;
        if self.head_only {
            return Ok(());
        }
        fh.seek(SeekFrom::Start(start as u64))?;
        let mut left = n as usize;
        let mut buf = vec![0u8; STREAM_PIECE.min(left.max(1))];
        while left > 0 {
            let want = STREAM_PIECE.min(left);
            let got = fh.read(&mut buf[..want])?;
            if got == 0 {
                self.close = true; // 파일이 줄어듦 — 약속한 길이를 못 채웠으니 연결을 끊는다
                return Ok(());
            }
            self.conn.stream.write_all(&buf[..got])?;
            left -= got;
        }
        Ok(())
    }

    fn static_file(&mut self, path: &str) -> FR {
        let decoded = percent_decode(path, false);
        let rel = decoded.trim_start_matches('/');
        let rel = if rel.is_empty() { "index.html" } else { rel.trim_end_matches('/') }; // 파이썬 Path 는 끝 슬래시를 버린다(index.html/ 도 파일)
        let rel = if rel.is_empty() { "index.html" } else { rel };
        if rel.contains('\0') {
            return Err(Fail::Crash); // 파이썬 Path.resolve() 가 ValueError 로 응답 없이 끊는다
        }
        let root: &Path = &self.app.web_root;
        let Ok(full) = fs::canonicalize(root.join(rel)) else { return self.err(404, "없음") };
        if !full.starts_with(root) {
            return self.err(404, "없음");
        }
        let full = if full.is_dir() { full.join("index.html") } else { full };
        if !full.is_file() {
            return self.err(404, "없음");
        }
        let name = full.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut ctype = mime_for(&name).unwrap_or("application/octet-stream").to_string();
        if ctype.starts_with("text/") || ctype == "application/json" {
            ctype.push_str("; charset=utf-8");
        }
        let data = fs::read(&full)?;
        self.send(200, &data, &ctype, &[])
    }

    // ---------- POST ----------
    fn do_post(&mut self) -> FR {
        let (path, q) = split_target(&self.req.target);
        if self.limited()? {
            return Ok(());
        }
        match self.post_api(&path, &q) {
            Err(Fail::Value(m)) | Err(Fail::Store(StoreError::Value(m))) => self.err(400, &m),
            Err(Fail::Store(StoreError::NotFound)) => self.err(404, MSG_NOT_FOUND_UPLOAD),
            Err(Fail::Store(StoreError::DiskFull(m))) => self.err(507, &m),
            Err(Fail::Store(StoreError::Io(e))) => Err(Fail::Io(e)),
            Err(Fail::Store(_)) => Err(Fail::Crash),
            r => r,
        }
    }

    fn post_api(&mut self, path: &str, q: &HashMap<String, String>) -> FR {
        let qs = |k: &str| q.get(k).map(String::as_str);
        match path {
            "/api/pair-code" => {
                if !LOOPBACK.contains(&self.ip().as_str()) {
                    return self.err(403, "새 코드는 서버 PC 에서만 받을 수 있어요");
                }
                // 접속 주소가 루프백이어도 DNS 되묶기 페이지는 Host 가 자기 이름이고 브라우저가 Origin 을 붙인다. Host 가 없는 요청은 거절(브라우저는 항상 보낸다)
                if !self.header("Host").is_some_and(is_loopback_authority) || !self.header("Origin").is_none_or(is_loopback_origin) {
                    return self.err(403, "새 코드는 서버 PC 의 127.0.0.1 주소로 연 화면에서만 받을 수 있어요");
                }
                let code = self.app.pairing.new_code();
                self.json(200, &json!({ "code": code }), &[])
            }
            "/api/pair" => {
                let body = self.json_body(MAX_PAIR_BODY)?; // 인증 전이라 작은 상한
                let Value::Object(obj) = body else { return Err(Fail::Crash) };
                let ip = self.ip();
                if self.app.pairing.ip_locked(&ip) {
                    return self.err(429, "여러 번 틀려서 잠시 막았어요. 15분 뒤에 다시 해 주세요.");
                }
                let code = py_str_for_code(obj.get("code"));
                let ok = self.app.pairing.check(code.trim(), &ip).map_err(|_| Fail::Crash)?;
                if !ok {
                    return self.err(403, "코드가 맞지 않거나 시간이 지났어요. 서버 창의 새 코드를 넣어 주세요.");
                }
                let name = match obj.get("name") {
                    None => String::new(),
                    Some(Value::String(s)) => s.clone(),
                    Some(v) if !py_truthy(v) => String::new(),
                    Some(_) => return Err(Fail::Crash),
                };
                let (dev_id, key) = self.app.store.add_device(&name)?;
                let shown = sanitize_device_name(&name);
                (self.app.log)(&format!("기기 등록: {shown} ({dev_id})"));
                self.json(200, &json!({"device_id": dev_id, "device_key": key, "name": shown}), &[])
            }
            "/api/upload" | "/api/upload/finish" => {
                let Some(dev) = self.auth()? else { return Ok(()) };
                let res = if path == "/api/upload" {
                    let size = py_int_or0(self.header("X-Size")).map_err(Fail::Value)?;
                    let meta = self.header("X-Meta").unwrap_or("").to_string();
                    let hmac = self.header("X-Hmac").unwrap_or("").to_string();
                    let base = py_int_or0(qs("base")).map_err(Fail::Value)?;
                    self.app.store.upload_start(qs("id").unwrap_or(""), size, &meta, &hmac, base, &dev.0)?
                } else {
                    self.app.store.upload_finish(qs("upload").unwrap_or(""), &dev.0)?
                };
                let code = if res.get("status").and_then(Value::as_str) == Some("conflict") { 409 } else { 200 };
                self.json(code, &res, &[])
            }
            "/api/vault" => {
                if self.auth()?.is_none() {
                    return Ok(());
                }
                let body = self.json_body(MAX_BODY)?;
                let Value::Object(obj) = body else { return Err(Fail::Crash) };
                let null = Value::Null;
                let kdf = match obj.get("kdf") {
                    Some(k) if py_truthy(k) => k.clone(),
                    _ => json!({}),
                };
                if !self.app.store.init_vault(obj.get("salt").unwrap_or(&null), obj.get("check").unwrap_or(&null), &kdf)? {
                    return self.err(409, "이미 볼트 암호가 정해져 있어요");
                }
                let v = self.app.store.get_vault().unwrap_or(Value::Null);
                self.json(200, &v, &[])
            }
            _ => self.err(404, "없는 주소입니다"),
        }
    }

    // ---------- PUT ----------
    fn do_put(&mut self) -> FR {
        let (path, q) = split_target(&self.req.target);
        if self.limited()? {
            return Ok(());
        }
        let Some(dev) = self.auth()? else { return Ok(()) };
        match self.put_api(&path, &q, &dev) {
            Err(Fail::Store(StoreError::Offset(have))) => self.json(409, &json!({"error": "조각 위치가 맞지 않아요", "offset": have as i64}), &[]),
            Err(Fail::Store(StoreError::NotFound)) => self.err(404, MSG_NOT_FOUND_UPLOAD),
            Err(Fail::Store(StoreError::DiskFull(m))) => self.err(507, &m),
            Err(Fail::Value(m)) | Err(Fail::Store(StoreError::Value(m))) => self.err(400, &m),
            Err(Fail::Store(StoreError::Io(e))) => Err(Fail::Io(e)),
            r => r,
        }
    }

    fn put_api(&mut self, path: &str, q: &HashMap<String, String>, dev: &(String, String)) -> FR {
        let qs = |k: &str| q.get(k).map(String::as_str);
        if path == "/api/upload" {
            let n = self.length()?;
            if n > MAX_BODY {
                return vfail("조각이 너무 큽니다");
            }
            let offset = py_int_or0(qs("offset")).map_err(Fail::Value)?;
            let uid = qs("upload").unwrap_or("").to_string();
            let have = self.app.store.upload_append(&uid, &dev.0, offset, &mut *self.conn, n)?;
            self.body_done = true;
            return self.json(200, &json!({ "offset": have as i64 }), &[]);
        }
        if path != "/api/file" {
            return self.err(404, "없는 주소입니다");
        }
        // 파이썬과 같은 평가 순서: 본문을 먼저 다 읽고, 그다음 머리글·base 를 해석한다
        let data = self.body(MAX_BODY)?;
        let meta = self.header("X-Meta").unwrap_or("").to_string();
        let hmac = self.header("X-Hmac").unwrap_or("").to_string();
        let base = py_int_or0(qs("base")).map_err(Fail::Value)?;
        let res = self.app.store.put(qs("id").unwrap_or(""), &data, &meta, &hmac, base, &dev.1)?;
        let code = if res.get("status").and_then(Value::as_str) == Some("conflict") { 409 } else { 200 };
        self.json(code, &res, &[])
    }

    // ---------- DELETE ----------
    fn do_delete(&mut self) -> FR {
        let (path, q) = split_target(&self.req.target);
        if self.limited()? {
            return Ok(());
        }
        let Some(dev) = self.auth()? else { return Ok(()) };
        match self.delete_api(&path, &q, &dev) {
            Err(Fail::Store(StoreError::NotFound)) => self.err(404, "올리기가 없어요"),
            Err(Fail::Value(m)) | Err(Fail::Store(StoreError::Value(m))) => self.err(400, &m),
            Err(Fail::Store(StoreError::Io(e))) => Err(Fail::Io(e)),
            Err(Fail::Store(_)) => Err(Fail::Crash),
            r => r,
        }
    }

    fn delete_api(&mut self, path: &str, q: &HashMap<String, String>, dev: &(String, String)) -> FR {
        let qs = |k: &str| q.get(k).map(String::as_str);
        match path {
            "/api/file" => {
                let base = py_int_or0(qs("base")).map_err(Fail::Value)?;
                let meta = self.header("X-Meta").map(str::to_string);
                let res = self.app.store.delete(qs("id").unwrap_or(""), base, &dev.1, meta.as_deref())?;
                let code = if res.get("status").and_then(Value::as_str) == Some("conflict") { 409 } else { 200 };
                self.json(code, &res, &[])
            }
            "/api/upload" => {
                self.app.store.upload_abort(qs("upload").unwrap_or(""), &dev.0)?;
                self.json(200, &json!({"aborted": true}), &[])
            }
            "/api/devices" => {
                let ok = self.app.store.revoke(qs("id").unwrap_or(""))?;
                self.json(if ok { 200 } else { 404 }, &json!({ "revoked": ok }), &[])
            }
            _ => self.err(404, "없는 주소입니다"),
        }
    }
}
