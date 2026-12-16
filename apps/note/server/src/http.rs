//! HTTP/1.1 연결 처리 — 요청 머리를 직접 읽고(파이썬 `parse_request`·email 머리글 읽기와 같은 규칙) 답을 쓴다. 파이썬 `BaseHTTPRequestHandler` 의 동작을 옮겼다.
//!
//! 연결마다 스레드 하나(파이썬 `ThreadingHTTPServer` 와 같다). 본문은 Content-Length 만 읽고, 안 읽고 답하면 연결을 닫아 남은 본문이 다음 요청으로 읽히지 않게 한다.

use crate::format::*;
use std::io::{self, Read, Write};
use std::net::TcpStream;

const MAX_LINE: usize = 65536;
const MAX_HEADERS: usize = 100;

pub struct Request {
    pub method: String,
    /// 요청 줄의 두 번째 낱말 그대로(경로+질의)
    pub target: String,
    pub requestline: String,
    /// 파이썬 `request_version` — 요청 줄 끝 낱말 그대로(두 낱말짜리 HTTP/0.9 는 "HTTP/0.9")
    pub version: String,
    /// 이 요청 뒤 연결을 닫는가(파이썬 `close_connection` — 버전·Connection 머리글로 정해진다)
    pub close: bool,
    pub headers: Vec<(String, String)>,
}

impl Request {
    /// 이름은 대소문자를 가리지 않고, 같은 이름이 여럿이면 첫 값(파이썬 `headers.get`)
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    /// HTTP/0.9 는 답에 상태 줄·머리글을 쓰지 않는다(파이썬 `send_response_only`·`send_header`·`end_headers`)
    pub fn v09(&self) -> bool {
        self.version == "HTTP/0.9"
    }

    /// 파이썬 `self.request_version >= "HTTP/1.1"`(글자 비교)
    pub fn ge11(&self) -> bool {
        self.version.as_str() >= "HTTP/1.1"
    }
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|c| *c as char).collect()
}

/// 파이썬 `str.split()` 이 가르는 공백(라틴-1 범위): \t\n\v\f\r, \x1c-\x1f, 공백, \x85, \xa0
fn py_split(s: &str) -> Vec<&str> {
    s.split(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)).filter(|w| !w.is_empty()).collect()
}

pub enum HeadErr {
    /// 연결이 끝났거나 낱말이 없는 줄 — 답 없이 닫는다
    Closed,
    /// send_error 로 답할 오류. bare = 아직 버전을 정하지 못해(HTTP/0.9) 상태 줄·머리글 없이 본문만 나간다
    Reply { code: u16, message: String, explain: Option<String>, bare: bool },
}

fn reply(code: u16, message: impl Into<String>, bare: bool) -> HeadErr {
    HeadErr::Reply { code, message: message.into(), explain: None, bare }
}

/// `HTTP/<숫자>.<숫자>` — 아니면 None(파이썬 parse_request 의 버전 검사)
fn parse_version(v: &str) -> Option<(u64, u64)> {
    let rest = v.strip_prefix("HTTP/")?;
    let parts: Vec<&str> = rest.split('.').collect();
    if parts.len() != 2 || parts.iter().any(|c| c.is_empty() || c.len() > 10 || !c.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some((parts[0].parse().ok()?, parts[1].parse().ok()?))
}

pub struct Conn {
    pub stream: TcpStream,
    buf: Vec<u8>,
    start: usize,
    end: usize,
}

impl Conn {
    pub fn new(stream: TcpStream) -> Conn {
        Conn { stream, buf: vec![0; 16 * 1024], start: 0, end: 0 }
    }

    fn fill(&mut self) -> io::Result<usize> {
        if self.start == self.end {
            self.start = 0;
            self.end = 0;
        } else if self.end == self.buf.len() {
            if self.start > 0 {
                self.buf.copy_within(self.start..self.end, 0);
                self.end -= self.start;
                self.start = 0;
            } else {
                let n = self.buf.len() * 2;
                self.buf.resize(n, 0);
            }
        }
        let n = self.stream.read(&mut self.buf[self.end..])?;
        self.end += n;
        Ok(n)
    }

    /// 파이썬 `rfile.readline(limit)` — 줄바꿈까지(포함) 또는 limit 바이트까지. 연결이 끝나면 남은 만큼(없으면 빈 값)
    fn read_line(&mut self, limit: usize) -> io::Result<Vec<u8>> {
        loop {
            let avail = &self.buf[self.start..self.end];
            let nl = avail.iter().position(|c| *c == b'\n');
            let take = match nl {
                Some(i) => Some((i + 1).min(limit)),
                None if avail.len() >= limit => Some(limit),
                None => None,
            };
            if let Some(n) = take {
                let out = avail[..n].to_vec();
                self.start += n;
                return Ok(out);
            }
            if self.fill()? == 0 {
                let out = self.buf[self.start..self.end].to_vec();
                self.start = self.end;
                return Ok(out);
            }
        }
    }

    /// 다음 요청의 머리를 읽는다 — 파이썬 `handle_one_request` + `parse_request` + `http.client.parse_headers`
    pub fn read_head(&mut self) -> Result<Request, HeadErr> {
        let raw = self.read_line(MAX_LINE + 1).map_err(|_| HeadErr::Closed)?;
        if raw.is_empty() {
            return Err(HeadErr::Closed);
        }
        if raw.len() > MAX_LINE {
            return Err(reply(414, reason(414), false));
        }
        let requestline = latin1(&raw).trim_end_matches(['\r', '\n']).to_string();
        let words = py_split(&requestline);
        if words.is_empty() {
            return Err(HeadErr::Closed);
        }
        let mut version = "HTTP/0.9".to_string();
        let mut close = true;
        if words.len() >= 3 {
            let v = words[words.len() - 1];
            let Some((major, minor)) = parse_version(v) else {
                return Err(reply(400, format!("Bad request version ({})", py_repr(v)), true));
            };
            if (major, minor) >= (1, 1) {
                close = false;
            }
            if major >= 2 {
                return Err(reply(505, format!("Invalid HTTP version ({})", &v[5..]), true));
            }
            version = v.to_string();
        }
        if !(2..=3).contains(&words.len()) {
            return Err(reply(400, format!("Bad request syntax ({})", py_repr(&requestline)), version == "HTTP/0.9"));
        }
        let (method, target) = (words[0].to_string(), words[1].to_string());
        if words.len() == 2 {
            close = true;
            if method != "GET" {
                return Err(reply(400, format!("Bad HTTP/0.9 request type ({})", py_repr(&method)), version == "HTTP/0.9"));
            }
            // HTTP/0.9 는 머리글을 읽지 않는다(파이썬 3.14: `self.headers = {}`)
            return Ok(Request { method, target, requestline, version, close, headers: Vec::new() });
        }
        // 머리글: 줄마다 65536 바이트·빈 줄까지 100줄 안(파이썬 http.client._read_headers)
        let mut block: Vec<Vec<u8>> = Vec::new();
        loop {
            let line = self.read_line(MAX_LINE + 1).map_err(|_| HeadErr::Closed)?;
            if line.len() > MAX_LINE {
                return Err(HeadErr::Reply { code: 431, message: "Line too long".into(), explain: Some(format!("got more than {MAX_LINE} bytes when reading header line")), bare: version == "HTTP/0.9" });
            }
            let end = line.is_empty() || line == b"\r\n" || line == b"\n";
            block.push(line);
            if block.len() > MAX_HEADERS {
                return Err(HeadErr::Reply { code: 431, message: "Too many headers".into(), explain: Some(format!("got more than {MAX_HEADERS} headers")), bare: version == "HTTP/0.9" });
            }
            if end {
                break;
            }
        }
        let headers = parse_header_block(&block);
        let conn = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Connection")).map(|(_, v)| v.to_ascii_lowercase());
        match conn.as_deref() {
            Some("close") => close = true,
            Some("keep-alive") => close = false,
            _ => {}
        }
        Ok(Request { method, target, requestline, version, close, headers })
    }

    /// 버퍼에 이미 읽힌 바이트를 먼저 주고, 모자라면 소켓에서 읽는다
    fn read_some(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.start < self.end {
            let n = out.len().min(self.end - self.start);
            out[..n].copy_from_slice(&self.buf[self.start..self.start + n]);
            self.start += n;
            return Ok(n);
        }
        self.stream.read(out)
    }
}

impl Read for Conn {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.read_some(out)
    }
}

pub fn reason(code: u16) -> &'static str {
    match code {
        100 => "Continue",
        200 => "OK",
        206 => "Partial Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        414 => "URI Too Long",
        416 => "Range Not Satisfiable",
        417 => "Expectation Failed",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        505 => "HTTP Version Not Supported",
        507 => "Insufficient Storage",
        _ => "",
    }
}

fn explain(code: u16) -> &'static str {
    match code {
        400 => "Bad request syntax or unsupported method",
        414 => "URI is too long",
        417 => "Expect condition could not be satisfied",
        431 => "The server is unwilling to process the request because its header fields are too large",
        501 => "Server does not support this operation",
        505 => "Cannot fulfill request",
        _ => "",
    }
}

fn http_date() -> String {
    chrono::Utc::now().format("%a, %d %b %Y %H:%M:%S GMT").to_string()
}

pub const SERVER: &str = "OdysseyNotesSync/0.1.0 Rust";

/// 파이썬 `send_error` 가 내는 HTML 오류 쪽(`Connection: close`)
pub fn error_page(code: u16, message: &str, explain_text: Option<&str>) -> Vec<u8> {
    let esc = message.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        "<!DOCTYPE HTML>\n<html lang=\"en\">\n    <head>\n        <meta charset=\"utf-8\">\n        <style type=\"text/css\">\n            :root {{\n                color-scheme: light dark;\n            }}\n        </style>\n        <title>Error response</title>\n    </head>\n    <body>\n        <h1>Error response</h1>\n        <p>Error code: {code}</p>\n        <p>Message: {esc}.</p>\n        <p>Error code explanation: {code} - {}.</p>\n    </body>\n</html>\n",
        explain_text.map(|t| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")).unwrap_or_else(|| explain(code).to_string())
    )
    .into_bytes()
}

pub fn head_text(code: u16, length: u64, ctype: &str, close_header: bool, extra: &[(String, String)]) -> String {
    let mut h = format!("HTTP/1.1 {code} {}\r\nServer: {SERVER}\r\nDate: {}\r\nContent-Type: {ctype}\r\nContent-Length: {length}\r\n", reason(code), http_date());
    if close_header {
        h.push_str("Connection: close\r\n");
    }
    h.push_str("Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n");
    if ctype.starts_with("text/html") {
        h.push_str("Content-Security-Policy: ");
        h.push_str(CSP);
        h.push_str("\r\n");
    }
    for (k, v) in extra {
        h.push_str(k);
        h.push_str(": ");
        h.push_str(v);
        h.push_str("\r\n");
    }
    h.push_str("\r\n");
    h
}

/// send_error 와 같은 형태의 답(본문은 HTML, 연결은 닫는다). 상태 줄의 설명 글은 message 그대로(파이썬 `send_response(code, message)`).
/// bare 면(HTTP/0.9 — 아직 버전을 모를 때) 본문만 쓴다
pub struct ErrOut<'a> {
    pub code: u16,
    pub message: &'a str,
    pub explain: Option<&'a str>,
    pub head_only: bool,
    pub bare: bool,
}

pub fn write_error(stream: &mut TcpStream, e: &ErrOut, log: &dyn Fn(&str), requestline: &str) -> io::Result<()> {
    let ErrOut { code, message, explain, head_only, bare } = *e;
    let body = error_page(code, message, explain);
    let mut h = if bare {
        Vec::new()
    } else {
        format!(
            "HTTP/1.1 {code} {message}\r\nServer: {SERVER}\r\nDate: {}\r\nConnection: close\r\nContent-Type: text/html;charset=utf-8\r\nContent-Length: {}\r\n\r\n",
            http_date(),
            body.len()
        )
        .into_bytes()
    };
    if !head_only {
        h.extend_from_slice(&body);
    }
    log(&format!("code {code}, message {message}"));
    log(&format!("\"{requestline}\" {code} -"));
    stream.write_all(&h)
}

/// 파이썬 `email` 파서가 머리글을 읽는 방식: 이름은 [!-~]에서 ':' 뺀 글자 + ':' 이어야 하고, 아닌 줄을 만나면 거기서 머리글이 끝난다(나머지는 버려진다).
/// 공백·탭으로 시작하는 줄은 앞 머리글의 이어짐(줄바꿈 그대로 붙는다). 값은 ':' 뒤 앞쪽 공백·탭만 떼고 뒤쪽은 \r\n 만 뗀다
fn parse_header_block(lines: &[Vec<u8>]) -> Vec<(String, String)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for raw in lines {
        let line = latin1(raw);
        if line == "\r\n" || line == "\n" || line == "\r" || line.is_empty() {
            break;
        }
        if line.starts_with([' ', '\t']) {
            if let Some(last) = out.last_mut() {
                last.1.push(line);
            }
            continue; // 첫 줄이 이어짐이면 무시(파이썬은 결함으로만 기록)
        }
        let Some(colon) = line.find(':') else { break };
        let name = &line[..colon];
        if !name.chars().all(|c| ('\x21'..='\x7e').contains(&c)) {
            break;
        }
        out.push((name.to_string(), vec![line[colon + 1..].trim_start_matches([' ', '\t']).to_string()]));
    }
    out.into_iter().map(|(k, v)| (k, v.concat().trim_end_matches(['\r', '\n']).to_string())).collect()
}
