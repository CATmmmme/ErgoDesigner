//! ErgoNote 동기화 서버(Rust 판) 실행 파일 — 명령줄은 `sync_server.py` 와 같다(`--config`·`--data`·`--host`·`--port`·`--list-devices`·`--revoke`).
//! Rust 판에만 있는 것: `--web`(웹 앱 폴더), `--prune`(오래된 판 정리 한 번), `--version`.

use note_server::format::*;
use note_server::server::*;
use note_server::store::OpenMode;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::sync::Arc;

const USAGE: &str = "사용법: ergo-note-server [--config 설정.json] [--data 폴더] [--host 주소] [--port 번호] [--web 웹폴더]\n\
       [--list-devices] [--revoke 기기ID] [--prune] [--version]";

struct Args {
    config: Option<String>,
    data: Option<String>,
    host: Option<String>,
    port: Option<i128>,
    web: Option<String>,
    list_devices: bool,
    revoke: Option<String>,
    prune: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { config: None, data: None, host: None, port: None, web: None, list_devices: false, revoke: None, prune: false };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut val = |what: &str| inline.clone().or_else(|| it.next()).ok_or_else(|| format!("{name}: {what} 값이 필요해요"));
        match name.as_str() {
            "--config" => a.config = Some(val("설정 파일")?),
            "--data" => a.data = Some(val("폴더")?),
            "--host" => a.host = Some(val("주소")?),
            "--port" => a.port = Some(py_int(&val("번호")?).map_err(|_| "--port: 정수여야 해요".to_string())?),
            "--web" => a.web = Some(val("웹 폴더")?),
            "--revoke" => a.revoke = Some(val("기기ID")?),
            "--list-devices" => a.list_devices = true,
            "--prune" => a.prune = true,
            "--version" => {
                println!("ergo-note-server {APP_VERSION}");
                std::process::exit(0);
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => return Err(format!("알 수 없는 인자예요: {other}")),
        }
    }
    Ok(a)
}

fn out(msg: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{msg}");
    let _ = o.flush();
}

fn fail(msg: &str, code: i32) -> ! {
    eprintln!("{msg}");
    std::process::exit(code);
}

fn main() {
    let a = parse_args().unwrap_or_else(|e| fail(&format!("{USAGE}\n오류: {e}"), 2));
    let cfg_path = a.config.clone().map(PathBuf::from).unwrap_or_else(default_config_path);
    let mut cfg = Config::load(Some(&cfg_path)).unwrap_or_else(|e| fail(&e, 1));
    if let Some(d) = a.data {
        cfg.data_path = d;
    }
    if let Some(h) = a.host.filter(|h| !h.is_empty()) {
        cfg.host = h;
    }
    if let Some(p) = a.port.filter(|p| *p != 0) {
        cfg.port = i64::try_from(p).unwrap_or(i64::MAX); // 범위 밖은 bind 가 거절한다(i64 를 넘는 값이 접혀 범위 안으로 들어오지 않게)
    }
    if let Some(w) = a.web {
        cfg.web_dir = w;
    }
    let hooks = Hooks::from_env();

    if a.list_devices || a.revoke.is_some() || a.prune {
        // 해제·정리는 자료 폴더 잠금을 쥐고 한다 — 서버가 도는 중이면 못 한다(도는 서버는 메모리의 기기표·판 표를 계속 쓰고 곧 파일을 덮는다).
        // 목록만 볼 때는 잠금도 정리도 없이 읽는다(서버가 도는 중에도 된다)
        let mode = if a.revoke.is_some() || a.prune { OpenMode::EDIT } else { OpenMode::READ };
        let store = open_store(&cfg, &hooks, mode).unwrap_or_else(|e| match e {
            OpenFail::Locked(_) => fail(if a.prune { "서버가 도는 중이라 못 해요 — 서버 창에서 '정리' 를 입력하거나 서버를 멈추고 하세요." } else { "서버가 도는 중이라 못 해요 — 앱에서 해제하거나 서버를 멈추고 하세요." }, 1),
            e => fail(&e.to_string(), 1),
        });
        if a.prune {
            // 한 번 정리하고 끝
            out(&format!("오래된 판 {}개를 지웠어요.", store.prune().unwrap_or_else(|e| fail(&e.to_string(), 1))));
            return;
        }
        if let Some(id) = &a.revoke {
            out(if store.revoke(id).unwrap_or(false) { "해제했어요." } else { "그런 기기가 없어요." });
        }
        for d in store.list_devices() {
            out(&device_line(&d));
        }
        return;
    }

    let announce: note_server::pairing::Announce = Arc::new(|m: &str| out(m));
    let log: note_server::handler::Log = Arc::new(|m: &str| out(m));
    let server = Server::bind(&cfg, &hooks, announce, log).unwrap_or_else(|e| fail(&e, 1));
    let store = server.app.store.clone();
    let pairing = server.app.pairing.clone();
    let shown = if matches!(cfg.host.as_str(), "0.0.0.0" | "" | "::") { "127.0.0.1" } else { cfg.host.as_str() };
    out(&format!("ErgoNote 동기화 서버 {APP_VERSION} (Rust)"));
    out(&config_line(&cfg_path));
    out(&format!("저장 폴더(암호문만): {}", store.root.display()));
    out(&format!("앱 주소: http://{shown}:{}/", cfg.port));
    for n in &hooks.notes {
        out(&format!("시험용 훅 켜짐: {n}"));
    }
    pairing.new_code();
    out("서버 창 명령: 코드 · 기기 · 해제 <기기ID> · 정리 — 끝내려면 Ctrl+C");
    if std::io::stdin().is_terminal() {
        let (s, p) = (store.clone(), pairing.clone());
        std::thread::spawn(move || console_loop(s, p));
    }
    on_ctrl_c();
    server.serve();
}

/// Ctrl+C: 파이썬 판처럼 "서버를 닫았어요." 를 찍고 종료 코드 0 으로 끝낸다(올리는 중 파일은 임시 파일이라 그대로 두어도 시작 때 정리됨).
#[cfg(unix)]
fn on_ctrl_c() {
    extern "C" fn handler(_: libc::c_int) {
        let msg = "서버를 닫았어요.\n";
        // SAFETY: write·_exit 는 신호 처리기 안에서 써도 되는 함수다
        unsafe {
            libc::write(1, msg.as_ptr().cast(), msg.len());
            libc::_exit(0);
        }
    }
    // SAFETY: 처리기는 위의 두 함수만 부른다
    unsafe {
        libc::signal(libc::SIGINT, handler as *const () as libc::sighandler_t);
    }
}

#[cfg(not(unix))]
fn on_ctrl_c() {}
