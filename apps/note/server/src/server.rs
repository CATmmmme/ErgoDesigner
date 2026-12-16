//! 설정·바인딩·수락 루프 — `sync_server.py` 의 `load_config`·`build_server`·`console_loop`.

use crate::format::*;
use crate::handler::{serve_connection, App, Log};
use crate::pairing::{Announce, Pairing, RateLimiter};
use crate::store::{disk_free, system_clock, Clock, FreeFn, OpenMode, StoreError, SyncStore};
use serde_json::Value;
use std::io::BufRead;
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const DEFAULT_PORT: i64 = 8765;

pub struct Config {
    pub data_path: String,
    pub host: String,
    pub port: i64,
    pub cert_file: String,
    pub key_file: String,
    pub history_days: f64,
    /// 웹 앱 폴더(없으면 실행 파일 옆 web → 현재 폴더의 web)
    pub web_dir: String,
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// 파이썬 `Path.expanduser()` — 맨 앞 `~` 만 홈으로
pub fn expanduser(p: &str) -> PathBuf {
    if p == "~" {
        return home_dir();
    }
    match p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        Some(rest) => home_dir().join(rest),
        None => PathBuf::from(p),
    }
}

impl Config {
    pub fn defaults() -> Config {
        Config {
            data_path: home_dir().join("OdysseyNotesSync").join("data").to_string_lossy().to_string(),
            host: "127.0.0.1".into(),
            port: DEFAULT_PORT,
            cert_file: String::new(),
            key_file: String::new(),
            history_days: 365.0,
            web_dir: String::new(),
        }
    }

    /// 설정 파일(json)을 읽어 기본값 위에 덮는다. 파일이 없으면 기본값 그대로(파이썬 `load_config` 와 같다)
    pub fn load(path: Option<&Path>) -> Result<Config, String> {
        let mut c = Config::defaults();
        let Some(p) = path.filter(|p| p.exists()) else { return Ok(c) };
        let text = std::fs::read_to_string(p).map_err(|e| format!("설정 파일을 읽지 못했어요({}): {e}", p.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("설정 파일 json 이 올바르지 않아요({}): {e}", p.display()))?;
        let Some(m) = v.as_object() else { return Err("설정 파일은 json 객체여야 해요".into()) };
        let s = |k: &str, dst: &mut String| {
            if let Some(x) = m.get(k) {
                *dst = match x {
                    Value::String(t) => t.clone(),
                    Value::Null => String::new(),
                    o => o.to_string(),
                };
            }
        };
        s("data_path", &mut c.data_path);
        s("host", &mut c.host);
        s("cert_file", &mut c.cert_file);
        s("key_file", &mut c.key_file);
        s("web_dir", &mut c.web_dir);
        if let Some(p) = m.get("port") {
            c.port = match p {
                Value::Number(n) => n.as_i64().ok_or("port 가 올바르지 않아요")?,
                Value::String(t) => py_int(t).ok().and_then(|n| i64::try_from(n).ok()).ok_or("port 가 올바르지 않아요")?,
                _ => return Err("port 가 올바르지 않아요".into()),
            };
        }
        if let Some(h) = m.get("history_days") {
            c.history_days = match h {
                Value::Number(n) => n.as_f64().unwrap_or(365.0),
                Value::String(t) => t.trim().parse().map_err(|_| "history_days 가 올바르지 않아요")?,
                _ => return Err("history_days 가 올바르지 않아요".into()),
            };
        }
        Ok(c)
    }
}

/// 시험 전용 훅 — 환경 변수로만 켠다(운영 단위에는 설정하지 않는다). 켜면 시작 줄에 알린다
#[derive(Default)]
pub struct Hooks {
    pub clock: Option<Clock>,
    pub rate: Option<(f64, f64)>,
    pub free: Option<FreeFn>,
    pub notes: Vec<String>,
}

impl Hooks {
    pub fn from_env() -> Hooks {
        let mut h = Hooks::default();
        if let Some(f) = std::env::var_os("ERGO_TEST_CLOCK_FILE").map(PathBuf::from) {
            let real = system_clock();
            h.clock = Some(Arc::new(move || std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse::<f64>().ok()).unwrap_or_else(|| real())));
            h.notes.push("ERGO_TEST_CLOCK_FILE(시계를 파일 값으로)".into());
        }
        if let Ok(r) = std::env::var("ERGO_TEST_RATE") {
            if let Some((a, b)) = r.split_once(',') {
                if let (Ok(a), Ok(b)) = (a.trim().parse(), b.trim().parse()) {
                    h.rate = Some((a, b));
                    h.notes.push("ERGO_TEST_RATE(요청 속도 제한 값)".into());
                }
            }
        }
        if let Some(f) = std::env::var_os("ERGO_TEST_FREE_FILE").map(PathBuf::from) {
            // 디스크 여유 = 파일에 적힌 값 - 올리기 폴더에 이미 쓴 .part 바이트(실제 디스크를 비우지 않고 공간 부족을 흉내)
            h.free = Some(Arc::new(move |uploads: &Path| {
                let base: i128 = std::fs::read_to_string(&f).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
                let mut written = 0i128;
                if let Ok(rd) = std::fs::read_dir(uploads) {
                    for e in rd.flatten() {
                        if e.path().extension().and_then(|x| x.to_str()) == Some("part") {
                            written += e.metadata().map(|m| m.len() as i128).unwrap_or(0);
                        }
                    }
                }
                Ok(base - written)
            }));
            h.notes.push("ERGO_TEST_FREE_FILE(디스크 여유를 파일 값으로)".into());
        }
        h
    }
}

pub struct Server {
    pub app: Arc<App>,
    pub listener: TcpListener,
    pub addr: SocketAddr,
}

/// 웹 앱 폴더 고르기: 설정(web_dir)·`--web` → 실행 파일 옆 web → 현재 폴더 web
pub fn pick_web_dir(explicit: &str) -> PathBuf {
    if !explicit.is_empty() {
        return expanduser(explicit);
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("web"))).filter(|p| p.is_dir()) {
        return d;
    }
    PathBuf::from("web")
}

/// 설정 파일 고르기(`--config` 가 없을 때): 실행 파일 옆 `sync_config.json` → 현재 폴더의 것 — 웹 폴더(`pick_web_dir`)와 같은 순서.
/// 둘 다 없으면 실행 파일 옆 경로를 돌려준다(없는 파일이라 기본값으로 시작하고, 시작 줄에 그 경로를 찾지 못했다고 적는다). 파이썬 판은 스크립트 옆 것
pub fn default_config_path() -> PathBuf {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("sync_config.json")));
    let cwd = PathBuf::from("sync_config.json");
    match beside {
        Some(b) if b.exists() => b,
        Some(b) if !cwd.exists() => b,
        _ => cwd,
    }
}

/// 시작 줄 — 어느 설정 파일을 읽었는지(또는 못 찾아 기본값인지). 파이썬 `config_line` 과 같은 글
pub fn config_line(path: &Path) -> String {
    if path.exists() {
        format!("설정 파일: {}", std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()).display())
    } else {
        format!("설정 파일: 없음 — 기본값으로 시작해요({} 를 찾지 못했어요)", path.display())
    }
}

/// 저장소를 못 연 까닭 — 자료 폴더를 다른 서버가 쥔 경우는 따로(`--revoke` 가 다른 말로 알린다)
pub enum OpenFail {
    Locked(PathBuf),
    Other(String),
}

impl std::fmt::Display for OpenFail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenFail::Locked(d) => write!(f, "이 저장 폴더({})는 다른 서버가 쓰고 있어요 — 그 서버를 먼저 멈춰 주세요.", d.display()),
            OpenFail::Other(m) => f.write_str(m),
        }
    }
}

pub fn open_store(cfg: &Config, hooks: &Hooks, mode: OpenMode) -> Result<SyncStore, OpenFail> {
    let clock = hooks.clock.clone().unwrap_or_else(system_clock);
    let free = hooks.free.clone().unwrap_or_else(|| Arc::new(|p: &Path| disk_free(p)));
    let dir = expanduser(&cfg.data_path);
    SyncStore::open_with(&dir, cfg.history_days, clock, free, mode).map_err(|e| match e {
        StoreError::Locked(d) => OpenFail::Locked(d),
        e => OpenFail::Other(format!("저장 폴더를 열지 못했어요({}): {e:?}", dir.display())),
    })
}

impl Server {
    pub fn bind(cfg: &Config, hooks: &Hooks, announce: Announce, log: Log) -> Result<Server, String> {
        // 포트 0 은 운영체제가 빈 포트를 골라 준다(파이썬 판도 설정 파일의 0 을 그렇게 받는다). 범위 밖을 `as u16` 으로 접으면 70000 이 4464 가 된다
        let port = u16::try_from(cfg.port).map_err(|_| format!("포트는 0~65535 사이여야 해요(받은 값: {})", cfg.port))?;
        let tls = !cfg.cert_file.is_empty();
        if !tls && !LOOPBACK.contains(&cfg.host.as_str()) {
            // http 는 이 PC 안에서만(브라우저도 다른 주소의 http 에서는 WebCrypto 를 막는다)
            return Err("이 PC 밖에서 접속하려면 HTTPS 인증서가 필요해요(README 'HTTPS' 절). cert_file·key_file 을 설정해 주세요.".into());
        }
        if tls {
            return Err("cert_file 이 설정돼 있어요 — 이 Rust 서버는 HTTPS 를 직접 처리하지 않아요. 127.0.0.1 에서 http 로 띄우고 앞단(tailscale serve 등)에서 HTTPS 를 맡겨 주세요.".into());
        }
        let web = pick_web_dir(&cfg.web_dir);
        let web_root = std::fs::canonicalize(&web).map_err(|e| format!("웹 앱 폴더를 열지 못했어요({}): {e}", web.display()))?;
        // 포트를 먼저 잡는다 — 이미 쓰이는 포트면 자료 폴더를 건드리기(만들기·정리·잠금) 전에 실패한다.
        // "localhost" 는 파이썬 판(AF_INET)처럼 IPv4 로만 — getaddrinfo 순서대로면 [::1] 에만 묶일 수 있다
        let bind_host = if cfg.host == "localhost" { "127.0.0.1" } else { cfg.host.as_str() };
        let listener = TcpListener::bind((bind_host, port)).map_err(|e| format!("{}:{} 에 못 열었어요: {e}", cfg.host, cfg.port))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let store = Arc::new(open_store(cfg, hooks, OpenMode::SERVE).map_err(|e| e.to_string())?);
        let clock = hooks.clock.clone().unwrap_or_else(system_clock);
        let pairing = Arc::new(Pairing::new(announce, clock));
        let (rate, burst) = hooks.rate.unwrap_or((50.0, 400.0));
        let app = Arc::new(App { store, pairing, limiter: RateLimiter::new(rate, burst, RateLimiter::monotonic()), web_root, log });
        Ok(Server { app, listener, addr })
    }

    /// 연결마다 스레드 하나(파이썬 ThreadingHTTPServer 와 같다)
    pub fn serve(self) {
        for s in self.listener.incoming() {
            match s {
                Ok(stream) => {
                    let app = self.app.clone();
                    let _ = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || serve_connection(&app, stream));
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
    }
}

/// 서버 창 명령: 코드 · 기기 · 해제 <기기ID> · 정리
pub fn console_loop(store: Arc<SyncStore>, pairing: Arc<Pairing>) {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let line = line.trim().to_string();
        let (cmd, arg) = line.split_once(' ').unwrap_or((line.as_str(), ""));
        match cmd {
            "코드" | "code" => {
                pairing.new_code();
            }
            "기기" | "devices" => {
                for d in store.list_devices() {
                    println!("  {}", device_line(&d));
                }
            }
            "해제" | "revoke" => println!("{}", if store.revoke(arg.trim()).unwrap_or(false) { "해제했어요." } else { "그런 기기가 없어요." }),
            "정리" | "prune" => println!("오래된 판 {}개를 지웠어요.", store.prune().unwrap_or(0)),
            "" => {}
            _ => println!("명령: 코드 · 기기 · 해제 <기기ID> · 정리"),
        }
    }
}

/// `{id}  {name}  등록 {created}  마지막 {last_seen or '-'}`
pub fn device_line(d: &Value) -> String {
    let g = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let last = g("last_seen");
    format!("{}  {}  등록 {}  마지막 {}", g("id"), g("name"), g("created"), if last.is_empty() { "-".to_string() } else { last })
}
