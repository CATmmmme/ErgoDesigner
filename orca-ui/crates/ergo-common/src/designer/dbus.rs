//! 리눅스: tauri-plugin-single-instance 2.5.5 가 세션 D-Bus 에 올려 둔 이름을 std 만으로 알아보고 `ExecuteCallback` 을 부른다.
//! D-Bus 줄 약속(dbus-specification)의 필요한 만큼만: 유닉스 소켓 · `AUTH EXTERNAL` · `Hello` · 메서드 호출 · 답 읽기. 빅엔디언 상대와 파일 기술자 넘기기는 안 한다.
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::time::Duration;

const SHORT: Duration = Duration::from_secs(3);
/// 받는 쪽 콜백이 끝날 때까지 기다리는 한도(윈도 쪽 `FORWARD_TIMEOUT_MS` 와 같게).
const FORWARD: Duration = Duration::from_secs(10);
const MAX_MSG: usize = 1 << 20;

fn bus_name(identifier: &str) -> String {
    format!("{identifier}.SingleInstance")
}

/// 플러그인이 `serve_at` 하는 경로: 이름의 `.` → `/`, `-` → `_`, 앞에 `/`.
fn object_path(identifier: &str) -> String {
    let p = bus_name(identifier).replace('.', "/").replace('-', "_");
    if p.starts_with('/') {
        p
    } else {
        format!("/{p}")
    }
}

pub fn running(identifier: &str) -> bool {
    let Some(mut c) = Conn::open(SHORT) else { return false };
    let mut body = Vec::new();
    put_str(&mut body, &bus_name(identifier));
    match c.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", "s", &body, SHORT) {
        Some(reply) if reply.ok => reply.body.get(..4).is_some_and(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) != 0),
        _ => false,
    }
}

pub fn forward(identifier: &str, argv: &[String], cwd: &str) -> bool {
    let Some(mut c) = Conn::open(SHORT) else { return false };
    let mut body = Vec::new();
    put_u32(&mut body, 0); // 배열 길이 자리
    let start = body.len();
    for a in argv {
        put_str(&mut body, a);
    }
    let n = (body.len() - start) as u32;
    body[..4].copy_from_slice(&n.to_le_bytes());
    put_str(&mut body, cwd);
    let reply = c.call(&bus_name(identifier), &object_path(identifier), "org.SingleInstance.DBus", "ExecuteCallback", "ass", &body, FORWARD);
    reply.is_some_and(|r| r.ok)
}

pub fn notify(msg: &str) {
    eprintln!("{msg}");
    let _ = std::process::Command::new("notify-send").args(["-a", "Ergo", "ErgoDesigner", msg]).status();
}

// ---- 연결 ----

struct Conn {
    s: UnixStream,
    serial: u32,
}

struct Reply {
    ok: bool,
    body: Vec<u8>,
}

impl Conn {
    fn open(timeout: Duration) -> Option<Conn> {
        let s = connect()?;
        s.set_read_timeout(Some(timeout)).ok()?;
        s.set_write_timeout(Some(timeout)).ok()?;
        let mut c = Conn { s, serial: 0 };
        let uid = std::fs::metadata("/proc/self").ok()?.uid().to_string();
        let hex: String = uid.bytes().map(|b| format!("{b:02x}")).collect();
        c.s.write_all(format!("\0AUTH EXTERNAL {hex}\r\n").as_bytes()).ok()?;
        let line = c.read_line()?;
        if !line.starts_with("OK") {
            return None;
        }
        c.s.write_all(b"BEGIN\r\n").ok()?;
        let hello = c.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", "", &[], timeout)?;
        hello.ok.then_some(c)
    }

    /// 줄 끝(`\r\n`)까지 한 글자씩 — BEGIN 뒤 메시지를 먼저 읽어 버리지 않게.
    fn read_line(&mut self) -> Option<String> {
        let mut line = Vec::new();
        let mut b = [0u8; 1];
        while line.len() < 512 {
            self.s.read_exact(&mut b).ok()?;
            line.push(b[0]);
            if line.ends_with(b"\r\n") {
                return Some(String::from_utf8_lossy(&line).into_owned());
            }
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    fn call(&mut self, dest: &str, path: &str, iface: &str, member: &str, sig: &str, body: &[u8], timeout: Duration) -> Option<Reply> {
        self.serial += 1;
        let serial = self.serial;
        let mut fields = Vec::new();
        field_str(&mut fields, 1, 'o', path);
        field_str(&mut fields, 2, 's', iface);
        field_str(&mut fields, 3, 's', member);
        field_str(&mut fields, 6, 's', dest);
        if !sig.is_empty() {
            align(&mut fields, 8);
            fields.push(8);
            put_sig(&mut fields, "g");
            put_sig(&mut fields, sig);
        }
        let mut msg = vec![b'l', 1, 0, 1];
        put_u32(&mut msg, body.len() as u32);
        put_u32(&mut msg, serial);
        put_u32(&mut msg, fields.len() as u32);
        msg.extend_from_slice(&fields);
        align(&mut msg, 8);
        msg.extend_from_slice(body);
        self.s.set_read_timeout(Some(timeout)).ok()?;
        self.s.write_all(&msg).ok()?;
        loop {
            let (kind, reply_serial, body) = self.read_msg()?;
            if reply_serial == Some(serial) && (kind == 2 || kind == 3) {
                return Some(Reply { ok: kind == 2, body });
            }
        }
    }

    /// 메시지 하나: (종류, 답하는 호출 번호, 몸통). 시그널·남의 호출은 종류만 달리 돌려준다.
    fn read_msg(&mut self) -> Option<(u8, Option<u32>, Vec<u8>)> {
        let mut h = [0u8; 16];
        self.s.read_exact(&mut h).ok()?;
        if h[0] != b'l' {
            return None;
        }
        let body_len = u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize;
        let fields_len = u32::from_le_bytes([h[12], h[13], h[14], h[15]]) as usize;
        if body_len > MAX_MSG || fields_len > MAX_MSG {
            return None;
        }
        let mut fields = vec![0u8; fields_len + (8 - fields_len % 8) % 8]; // 필드 뒤 8 맞춤까지
        self.s.read_exact(&mut fields).ok()?;
        let mut body = vec![0u8; body_len];
        self.s.read_exact(&mut body).ok()?;
        Some((h[1], reply_serial(&fields[..fields_len]), body))
    }
}

fn connect() -> Option<UnixStream> {
    if let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
        for one in addr.split(';') {
            let Some(rest) = one.strip_prefix("unix:") else { continue };
            for kv in rest.split(',') {
                let s = if let Some(p) = kv.strip_prefix("path=") {
                    UnixStream::connect(p).ok()
                } else if let Some(a) = kv.strip_prefix("abstract=") {
                    SocketAddr::from_abstract_name(a.as_bytes()).ok().and_then(|sa| UnixStream::connect_addr(&sa).ok())
                } else {
                    None
                };
                if s.is_some() {
                    return s;
                }
            }
        }
        return None;
    }
    let uid = std::fs::metadata("/proc/self").ok()?.uid();
    UnixStream::connect(format!("/run/user/{uid}/bus")).ok()
}

// ---- 쓰기 도우미(리틀엔디언, 메시지 맨 앞에서부터의 자리로 맞춘다 — 필드·몸통 모두 시작이 8 의 배수라 따로 만들어도 같다) ----

fn put_u32(b: &mut Vec<u8>, v: u32) {
    align(b, 4);
    b.extend_from_slice(&v.to_le_bytes());
}

fn align(b: &mut Vec<u8>, n: usize) {
    while !b.len().is_multiple_of(n) {
        b.push(0);
    }
}

fn put_str(b: &mut Vec<u8>, s: &str) {
    put_u32(b, s.len() as u32);
    b.extend_from_slice(s.as_bytes());
    b.push(0);
}

fn put_sig(b: &mut Vec<u8>, s: &str) {
    b.push(s.len() as u8);
    b.extend_from_slice(s.as_bytes());
    b.push(0);
}

/// 머리 필드 하나: 8 맞춤 · 코드 · 변이(시그니처 + 값).
fn field_str(b: &mut Vec<u8>, code: u8, sig: char, v: &str) {
    align(b, 8);
    b.push(code);
    put_sig(b, &sig.to_string());
    put_str(b, v);
}

/// 머리 필드에서 REPLY_SERIAL(코드 5, `u`) 를 꺼낸다.
fn reply_serial(fields: &[u8]) -> Option<u32> {
    let mut i = 0usize;
    while i < fields.len() {
        i = (i + 7) & !7;
        let code = *fields.get(i)?;
        let siglen = *fields.get(i + 1)? as usize;
        let sig = fields.get(i + 2..i + 2 + siglen)?;
        i += 3 + siglen;
        let u32_at = |at: usize| fields.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        match sig {
            b"u" => {
                i = (i + 3) & !3;
                let v = u32_at(i)?;
                if code == 5 {
                    return Some(v);
                }
                i += 4;
            }
            b"s" | b"o" => {
                i = (i + 3) & !3;
                i += 4 + u32_at(i)? as usize + 1;
            }
            b"g" => i += 1 + *fields.get(i)? as usize + 1,
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_and_name_follow_the_plugin() {
        assert_eq!(bus_name("app.ergo.designer"), "app.ergo.designer.SingleInstance");
        assert_eq!(object_path("app.ergo.designer"), "/app/ergo/designer/SingleInstance");
        assert_eq!(object_path("a-b.c"), "/a_b/c/SingleInstance");
    }

    #[test]
    fn reply_serial_is_found_after_other_fields() {
        let mut f = Vec::new();
        field_str(&mut f, 6, 's', ":1.5"); // DESTINATION
        align(&mut f, 8);
        f.extend_from_slice(&[5, 1, b'u', 0]); // REPLY_SERIAL u
        f.extend_from_slice(&42u32.to_le_bytes());
        assert_eq!(reply_serial(&f), Some(42));
        assert_eq!(reply_serial(&f[..8]), None);
    }
}
