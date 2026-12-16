//! 동기화 서버와의 HTTP — 사용자가 넣은 주소로만 부른다(이동 따라가기·시스템 프록시 없음). 서버 계약은 노트 동기화 서버(`ergo-note-server`)의 `/api/*` 그대로.
//! 주소 규칙(노트의 `allow_sync_server` 와 같다): https 는 어디든, http 는 이 PC 자신(127.0.0.1·localhost·[::1])만 — 시험·같은 PC 서버용.

use std::time::Duration;

use serde_json::Value;

use super::area::DEFAULT_BODY_LIMIT;
use super::{ErrKind, SyncError};

/// 429 + Retry-After 를 기다렸다 다시 보내는 상한(초)·횟수. Retry-After 없는 429(등록 잠금 15분)는 그대로 오류
const RETRY_MAX_WAIT: u64 = 30;
const RETRY_TRIES: u32 = 3;

/// 주소를 규칙에 맞게 다듬는다: 끝의 `/` 제거, https 또는 이 PC 자신의 http 만, 사용자 정보(`user@`)·질의·조각 불가.
/// 문자열을 자르지 않고 URL 파서(`http::Uri`, 이미 의존성 나무에 있는 ureq 의 것)로 스킴·호스트·포트를 뽑는다(R0688 검토 14) —
/// `http://[::1].evil.example`·`http://[::1]evil.example`·범위 밖 포트·빈 포트가 이 PC 자신으로 통과하지 않게. 스킴은 대소문자를 가리지 않고 소문자로 맞춘다.
pub fn check_url(raw: &str) -> Result<String, SyncError> {
    use ureq::http::Uri;
    let bad = |m: &str| SyncError::new(ErrKind::Config, m);
    let shape = || bad("서버 주소 모양이 맞지 않아요(사용자 정보·질의·공백은 쓸 수 없어요).");
    let t = raw.trim();
    let scheme_ok = |p: &str| t.len() > p.len() && t[..p.len()].eq_ignore_ascii_case(p);
    let https = if scheme_ok("https://") {
        true
    } else if scheme_ok("http://") {
        false
    } else {
        return Err(bad("서버 주소는 https:// 로 시작해야 해요."));
    };
    if t.contains(['@', '?', '#', '\\']) || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(shape());
    }
    let uri: Uri = t.parse().map_err(|_| shape())?;
    let auth = uri.authority().ok_or_else(shape)?;
    let host = uri.host().filter(|h| !h.is_empty()).ok_or_else(shape)?;
    // 호스트 바로 뒤는 비었거나 `:포트`(0~65535 숫자)여야 한다 — 대괄호 뒤에 글자가 붙은 꼴을 여기서 거른다
    let rest = auth.as_str().strip_prefix(host).ok_or_else(shape)?;
    if !rest.is_empty() && (!rest.starts_with(':') || auth.port_u16().is_none()) {
        return Err(shape());
    }
    if !https && !(host.eq_ignore_ascii_case("localhost") || host == "127.0.0.1" || host == "[::1]") {
        return Err(bad("http:// 는 이 PC 자신(127.0.0.1·localhost)일 때만 쓸 수 있어요. 다른 PC 의 서버는 https:// 로 넣어 주세요."));
    }
    Ok(format!("{}://{}{}", if https { "https" } else { "http" }, auth.as_str(), uri.path().trim_end_matches('/')))
}

fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

pub struct Resp {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Resp {
    pub fn json(&self) -> Result<Value, SyncError> {
        serde_json::from_slice(&self.body).map_err(|_| SyncError::new(ErrKind::Server, "서버 답을 읽지 못했어요(동기화 서버가 아닌 곳일 수 있어요)."))
    }
}

pub struct Api {
    base: String,
    key: Option<String>,
    agent: ureq::Agent,
    body_limit: u64,
}

impl Api {
    /// `base` 는 `check_url` 을 거친 값
    pub fn new(base: &str, device_key: Option<&str>) -> Api {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(false) // 상태 코드는 아래에서 우리가 판단한다(409 는 오류가 아니다)
            .max_redirects(0) // 넣은 주소 밖으로 따라가지 않는다
            .proxy(None) // 시스템 프록시를 타지 않는다 — tailnet 주소가 회사 프록시로 새지 않게
            .build()
            .into();
        Api { base: base.trim_end_matches('/').to_string(), key: device_key.map(str::to_string), agent, body_limit: DEFAULT_BODY_LIMIT }
    }

    /// 받는 본문 상한을 정한다(기본 `DEFAULT_BODY_LIMIT` = 8 MB — 서버가 커다란 본문을 보내도 메모리를 다 쓰지 않게, 영역이 `Area::max_body` 로 바꿀 수 있다)
    pub fn with_body_limit(mut self, limit: u64) -> Api {
        self.body_limit = limit;
        self
    }

    /// 요청 하나. `ok` 에 없는 상태 코드는 서버가 준 `error` 글과 함께 오류로
    pub fn call(&self, method: &str, path: &str, query: &[(&str, &str)], headers: &[(&str, &str)], body: Option<&[u8]>, ok: &[u16]) -> Result<Resp, SyncError> {
        let mut url = format!("{}{}", self.base, path);
        for (i, (k, v)) in query.iter().enumerate() {
            url.push(if i == 0 { '?' } else { '&' });
            url.push_str(&format!("{}={}", enc(k), enc(v)));
        }
        let mut tries = 0;
        loop {
            let r = self.send_once(method, &url, headers, body)?;
            if r.resp.status == 429 && tries < RETRY_TRIES {
                if let Some(w) = r.retry_after.filter(|w| *w <= RETRY_MAX_WAIT) {
                    tries += 1;
                    std::thread::sleep(Duration::from_secs(w));
                    continue;
                }
            }
            if ok.contains(&r.resp.status) {
                return Ok(r.resp);
            }
            return Err(status_error(r.resp.status, &r.resp.body));
        }
    }

    fn send_once(&self, method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<Sent, SyncError> {
        macro_rules! with_headers {
            ($req:expr) => {{
                let mut r = $req;
                if let Some(k) = &self.key {
                    r = r.header("X-Device-Key", k);
                }
                for (k, v) in headers {
                    r = r.header(*k, *v);
                }
                r
            }};
        }
        let result = match (method, body) {
            ("GET", _) => with_headers!(self.agent.get(url)).call(),
            ("DELETE", _) => with_headers!(self.agent.delete(url)).call(),
            ("POST", b) => with_headers!(self.agent.post(url)).send(b.unwrap_or(&[])),
            ("PUT", b) => with_headers!(self.agent.put(url)).send(b.unwrap_or(&[])),
            _ => return Err(SyncError::new(ErrKind::Local, "지원하지 않는 요청 방식")),
        };
        let mut resp = result.map_err(net_error)?;
        let status = resp.status().as_u16();
        let retry_after = resp.headers().get("Retry-After").and_then(|v| v.to_str().ok()).and_then(|s| s.trim().parse::<u64>().ok());
        let body = resp.body_mut().with_config().limit(self.body_limit).read_to_vec().map_err(net_error)?;
        Ok(Sent { resp: Resp { status, body }, retry_after })
    }
}

struct Sent {
    resp: Resp,
    retry_after: Option<u64>,
}

fn net_error(e: ureq::Error) -> SyncError {
    let why = match &e {
        ureq::Error::Timeout(_) => "시간이 너무 오래 걸렸어요".to_string(),
        ureq::Error::Io(io) => io.to_string(),
        other => other.to_string(),
    };
    SyncError::new(ErrKind::Offline, format!("동기화 서버에 닿지 못했어요. 서버가 켜져 있는지, 주소가 맞는지 봐 주세요. ({why})"))
}

fn status_error(status: u16, body: &[u8]) -> SyncError {
    let msg = serde_json::from_slice::<Value>(body).ok().and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string)).unwrap_or_else(|| format!("서버 오류({status})"));
    let kind = match status {
        401 | 403 => ErrKind::Auth,
        _ => ErrKind::Server,
    };
    SyncError::new(kind, msg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_policy_matches_notes_rule() {
        for ok in ["https://hub.example.ts.net", "https://hub.example.ts.net:8443/hub/", "http://127.0.0.1:8791", "http://localhost:1/", "http://[::1]:8791", " https://a.b "] {
            assert!(check_url(ok).is_ok(), "{ok}");
        }
        assert_eq!(check_url("https://a.b/c/").unwrap(), "https://a.b/c");
        // 대문자 스킴·호스트는 같은 뜻이다 — 받아들이되 스킴은 소문자로 맞춘다(R0688 검토 14)
        assert_eq!(check_url("HTTP://127.0.0.1:1").unwrap(), "http://127.0.0.1:1");
        assert_eq!(check_url("HTTPS://hub.example.ts.net/").unwrap(), "https://hub.example.ts.net");
        assert_eq!(check_url("http://LOCALHOST:8792").unwrap(), "http://LOCALHOST:8792");
        for bad in ["", "hub", "ftp://a.b", "http://192.168.0.5:8765", "http://hub.example.ts.net", "http://127.0.0.1.evil.com", "http://localhost.evil.com", "https://user@a.b", "https://a.b/?x=1", "https://a.b/#x", "https://", "http://127.0.0.1@evil.com", "https://a b",
            // 검토 14: 문자열 자르기가 놓친 꼴 — 대괄호 뒤에 글자가 붙은 호스트·범위 밖 포트·빈 포트·이웃 글자
            "http://[::1].evil.example", "http://[::1]evil.example", "http://[::1]:1@x", "https://a.b:99999", "http://127.0.0.1:99999", "http://localhost:/x", "http://localhost@evil.example", "HTTP://localhost@evil.example:80", "http://127.0.0.1\t.evil:1", "http://[::ffff:7f00:1]:1", "http://[0:0:0:0:0:0:0:1]:1", "https://a.b:", "http:///x", "http://:80"] {
            assert!(check_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(enc("a b/한"), "a%20b%2F%ED%95%9C");
        assert_eq!(enc("abc-_.~09"), "abc-_.~09");
    }
}
