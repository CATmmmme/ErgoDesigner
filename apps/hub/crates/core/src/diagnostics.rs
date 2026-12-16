//! 진단 기록(원본 `drawbom/core/diagnostics.py`, 사용자 2026-10-27·2026-11-06 "튕김·비정상 종료 기록") — 창 없는 exe 도 예외·화면 응답 지연·비정상 종료를 남긴다.
//! **기록이 실패해도 앱으로 보내지 않는다**(모든 쓰기는 false 만 돌려줌).
//!
//! - 기록 자리: `%LOCALAPPDATA%\ErgoHub\logs\runtime.log`(R0688 — 옛 `…\DrawBOM\logs` 는 DrawBOM 의 것이라 읽지도 쓰지도 않는다. 원본은 같은 자리를 썼다).
//! - 회전: 한 파일 [`MAX_BYTES`](2 MiB) × (현재 + [`BACKUPS`] 3개) + 잠금 파일 1개. 한 기록이 상한보다 크면 `[truncated]` 로 자른다.
//!   다른 창이 기록 중이면(잠금을 바로 못 얻으면) 그 기록은 건너뛴다(설정 잠금과 별개).
//! - 실행 표식: 시작하면 `run-<pid>-<토큰>.json`(+`.lock`)을 만들어 잠가 두고 정상 종료 때 `clean=true` 로 바꾼다. 다음 시작이 잠기지 않은 표식을 찾아
//!   `clean` 이 아니면 `[unclean-exit]` 로 한 번 적는다([`Recorder::recover`]). 표식을 쥔 프로세스가 살아 있으면 건드리지 않는다.
//! - 화면 응답 지연: 화면이 1초마다 [`Recorder::heartbeat`] 를 부르고, [`STALL_SECONDS`] 동안 없으면 `[stall]` 을 한 번 적는다(다시 신호가 오면 되살아남).
//!   화면이 안 보이는 동안(최소화)은 [`Recorder::pause`] 로 쉰다.
//! - 패닉: [`install`] 이 패닉 훅을 이어 달아 `[exception]` 으로 적고 원래 훅도 그대로 부른다(스레드 패닉 포함).
//!
//! 원본과 다른 점: ① 파이썬 `faulthandler`(네이티브 충돌 때 모든 스레드 호출 기록)는 이 판에 대응이 없다 — 충돌(abort·접근 위반)은 다음 시작의 `[unclean-exit]` 로만 남는다.
//! 다만 파이썬 판이 남긴 `run-*.crash` 가 있으면 읽어 적는다. ② `[stall]` 에는 스레드별 호출 기록이 없다(마지막 신호 뒤 경과 시간만).
//! ③ `native_dialog()`(OS 대화상자가 입력을 맡는 동안 감시 쉼)는 옮기지 않았다 — 이 판의 대화상자는 화면 안 모달이라 화면이 멈추지 않는다.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::paths;

// [AI 제안, 원본 그대로] 공용 로그 2 MiB × 4개(잠금 파일 1개 별도), 화면 5초 무응답 때 한 번 기록.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const BACKUPS: usize = 3;
pub const STALL_SECONDS: f64 = 5.0;
/// 실행 방식 표시(원본 `modes`) — 인자에 있으면 그 이름, 없으면 "main"
pub const MODES: [&str; 7] = ["--selftest", "--float-host", "--clock", "--toolbox", "--meeting", "--window", "--memo"];
/// 화면이 보내는 글 한 건의 상한(바이트가 아니라 글자 수)
pub const REPORT_CHARS: usize = 8000;

static SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct RunState {
    guard: Option<File>,
    run: Option<File>,
    meta: Option<Value>,
}

pub struct Recorder {
    pub path: PathBuf,
    max_bytes: usize,
    backups: usize,
    stall: Duration,
    gate: Mutex<()>,
    run: Mutex<RunState>,
    last: Mutex<Option<Instant>>,
    stalled: AtomicBool,
    stop: AtomicBool,
    watch: Mutex<Option<JoinHandle<()>>>,
    recovery_pending: AtomicBool,
}

fn try_lock(f: &File) -> bool {
    f.try_lock().is_ok()
}

fn iso_now() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.6f%:z").to_string()
}

/// 글자 중간에서 잘리지 않게 바이트 수로 자른다(원본 `decode("utf-8", errors="ignore")`)
fn cut_utf8(b: &[u8], n: usize) -> String {
    String::from_utf8_lossy(&b[..n.min(b.len())]).trim_end_matches('\u{fffd}').to_string()
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => if *b { "True" } else { "False" }.into(),
        _ => "?".into(),
    }
}

impl Recorder {
    /// `directory` 가 없으면 기본 자리(`local_root()/logs`)
    pub fn new(directory: Option<&Path>, max_bytes: usize, backups: usize, stall_seconds: f64) -> Self {
        let dir = directory.map(Path::to_path_buf).unwrap_or_else(|| paths::local_root().join("logs"));
        Recorder {
            path: dir.join("runtime.log"),
            max_bytes: max_bytes.max(256),
            backups: backups.max(1),
            stall: Duration::from_secs_f64(stall_seconds.max(0.01)),
            gate: Mutex::new(()),
            run: Mutex::new(RunState::default()),
            last: Mutex::new(None),
            stalled: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            watch: Mutex::new(None),
            recovery_pending: AtomicBool::new(false),
        }
    }

    pub fn with_defaults() -> Self {
        Self::new(None, MAX_BYTES, BACKUPS, STALL_SECONDS)
    }

    fn dir(&self) -> PathBuf {
        self.path.parent().map(Path::to_path_buf).unwrap_or_default()
    }

    fn lock_path(&self) -> PathBuf {
        let mut s = self.path.clone().into_os_string();
        s.push(".lock");
        PathBuf::from(s)
    }

    fn numbered(&self, i: usize) -> PathBuf {
        let mut s = self.path.clone().into_os_string();
        s.push(format!(".{i}"));
        PathBuf::from(s)
    }

    /// 한 기록도 상한에 맞춘다. 즉시 얻는 OS 잠금만 쓴다 — 못 얻거나 쓰지 못하면 false(앱에는 영향 없음).
    pub fn write(&self, kind: &str, detail: &str) -> bool {
        let Ok(_gate) = self.gate.try_lock() else { return false };
        let head = format!("\n{} ErgoHub {} pid={} [{}]\n", iso_now(), env!("CARGO_PKG_VERSION"), std::process::id(), kind);
        let mut data = format!("{head}{detail}").into_bytes();
        if data.len() + 1 >= self.max_bytes {
            let mark = b"\n[truncated]\n";
            data.truncate(self.max_bytes.saturating_sub(mark.len() + 2));
            data = cut_utf8(&data, data.len()).into_bytes();
            data.extend_from_slice(mark);
        }
        let mut wire = cut_utf8(&data, data.len()).into_bytes();
        wire.push(b'\n');
        if fs::create_dir_all(self.dir()).is_err() {
            return false;
        }
        let Ok(lock) = OpenOptions::new().read(true).append(true).create(true).open(self.lock_path()) else { return false };
        if !try_lock(&lock) {
            return false;
        }
        let ok = self.append_rotating(&wire).is_ok();
        let _ = lock.unlock();
        ok
    }

    /// 열린 파일을 창 사이에 남기지 않아 윈도에서도 회전할 수 있다(원본 `RotatingFileHandler.doRollover` 와 같은 이름 규칙)
    fn append_rotating(&self, wire: &[u8]) -> std::io::Result<()> {
        let size = OpenOptions::new().append(true).create(true).open(&self.path)?.seek(SeekFrom::End(0))? as usize;
        if size + wire.len() > self.max_bytes {
            let _ = fs::remove_file(self.numbered(self.backups));
            for i in (1..self.backups).rev() {
                if self.numbered(i).exists() {
                    let _ = fs::rename(self.numbered(i), self.numbered(i + 1));
                }
            }
            let _ = fs::remove_file(self.numbered(1));
            fs::rename(&self.path, self.numbered(1))?;
        }
        let mut f = OpenOptions::new().append(true).create(true).open(&self.path)?;
        f.write_all(wire)
    }

    // ── 실행 표식·비정상 종료 ─────────────────────────────────────────────────

    /// 시작 — 실행 표식을 만들어 잠그고, 지난 실행의 비정상 종료를 한 번 적는다. 실패해도 앱은 평소대로.
    pub fn start(&self, args: &[String]) {
        let _ = self.try_start(args);
    }

    fn try_start(&self, args: &[String]) -> std::io::Result<()> {
        fs::create_dir_all(self.dir())?;
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let token = format!("run-{}-{:x}{:x}", std::process::id(), nanos, SEQ.fetch_add(1, Ordering::Relaxed));
        let guard = OpenOptions::new().read(true).write(true).create_new(true).open(self.dir().join(format!("{token}.lock")))?;
        if !try_lock(&guard) {
            return Err(std::io::Error::other("run lock unavailable"));
        }
        let run = OpenOptions::new().read(true).write(true).create_new(true).open(self.dir().join(format!("{token}.json")))?;
        if !try_lock(&run) {
            return Err(std::io::Error::other("run lock unavailable"));
        }
        let mode = MODES.iter().find(|m| args.iter().any(|a| a == *m)).copied().unwrap_or("main");
        let meta = json!({"version": env!("CARGO_PKG_VERSION"), "pid": std::process::id(), "started_at": iso_now(), "mode": mode, "clean": false});
        {
            let mut st = self.run.lock().map_err(|_| std::io::Error::other("lock"))?;
            st.guard = Some(guard);
            st.run = Some(run);
            st.meta = Some(meta);
            Self::save_run(&mut st)?;
        }
        self.recovery_pending.store(!self.try_recover(Duration::from_secs(1)), Ordering::SeqCst);
        Ok(())
    }

    fn save_run(st: &mut RunState) -> std::io::Result<()> {
        let (Some(run), Some(meta)) = (st.run.as_mut(), st.meta.as_ref()) else { return Ok(()) };
        run.seek(SeekFrom::Start(0))?;
        run.write_all(serde_json::to_string(meta).unwrap_or_default().as_bytes())?;
        let n = run.stream_position()?;
        run.set_len(n)?;
        run.flush()
    }

    fn try_recover(&self, timeout: Duration) -> bool {
        let Ok(guard) = OpenOptions::new().read(true).append(true).create(true).open(self.dir().join("runs.lock")) else { return false };
        let deadline = Instant::now() + timeout;
        while !try_lock(&guard) {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        self.recover();
        let _ = guard.unlock();
        true
    }

    /// 잠기지 않은(= 쥔 프로세스가 없는) 실행 표식을 처리한다 — 비정상이면 한 번 적고 지운다. 기록을 못 하면 표식을 남겨 다음에 다시.
    pub fn recover(&self) {
        let Ok(rd) = fs::read_dir(self.dir()) else { return };
        let mut markers: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("run-")))
            .collect();
        markers.sort();
        for marker in markers {
            if self.recover_one(&marker).is_some() {
                let _ = fs::remove_file(&marker);
                let _ = fs::remove_file(marker.with_extension("lock"));
            }
        }
    }

    /// Some(()) = 처리 끝(표식을 지워도 됨), None = 쥔 프로세스가 있거나 기록을 못 해서 남김
    fn recover_one(&self, marker: &Path) -> Option<()> {
        let guard = OpenOptions::new().read(true).append(true).create(true).open(marker.with_extension("lock")).ok()?;
        let mut run = OpenOptions::new().read(true).write(true).open(marker).ok()?;
        if !try_lock(&guard) || !try_lock(&run) {
            return None;
        }
        let mut raw = Vec::new();
        let _ = (&mut run).take(self.max_bytes as u64).read_to_end(&mut raw);
        let previous: Value = match serde_json::from_slice::<Value>(&raw) {
            Ok(v @ Value::Object(_)) => v,
            _ => Value::Null,
        };
        let crash = marker.with_extension("crash");
        let mut stack = Vec::new();
        if let Ok(f) = File::open(&crash) {
            let _ = f.take(self.max_bytes as u64 + 1).read_to_end(&mut stack);
        }
        let clean = previous.get("clean") == Some(&Value::Bool(true));
        if !clean || !stack.is_empty() {
            let mut detail = format!(
                "previous_version={} previous_pid={} previous_started_at={} previous_mode={}\n",
                text_of(previous.get("version")),
                text_of(previous.get("pid")),
                text_of(previous.get("started_at")),
                text_of(previous.get("mode"))
            );
            if previous.is_null() {
                detail.push_str("[invalid-run-marker]\n");
            }
            if clean {
                detail.push_str("정상 종료 (clean=True)\n");
            }
            detail.push_str(&String::from_utf8_lossy(&stack));
            if !self.write(if clean { "native-fault" } else { "unclean-exit" }, &detail) {
                return None;
            }
        }
        let _ = fs::remove_file(&crash);
        let _ = run.unlock();
        let _ = guard.unlock();
        drop(run);
        drop(guard);
        Some(())
    }

    /// 정상 종료 — 감시를 멈추고 표식을 `clean=true` 로 바꾼다
    pub fn close(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.watch.lock().ok().and_then(|mut w| w.take()) {
            if h.thread().id() != std::thread::current().id() {
                let _ = h.join();
            }
        }
        if let Ok(mut st) = self.run.lock() {
            if let Some(m) = st.meta.as_mut() {
                m["clean"] = Value::Bool(true);
            }
            let _ = Self::save_run(&mut st);
        }
    }

    // ── 예외·화면 응답 지연 ───────────────────────────────────────────────────

    pub fn exception(&self, text: &str) {
        self.write("exception", text);
    }

    /// 화면 신호(원본 `heartbeat`) — 처음 부르면 감시 스레드를 띄운다. 쉬던 감시도 다시 센다.
    pub fn heartbeat(self: &Arc<Self>) {
        self.heartbeat_at(Instant::now());
    }

    pub fn heartbeat_at(self: &Arc<Self>, now: Instant) {
        if let Ok(mut l) = self.last.lock() {
            *l = Some(now);
        }
        self.stalled.store(false, Ordering::SeqCst);
        let Ok(mut w) = self.watch.lock() else { return };
        if w.is_none() && !self.stop.load(Ordering::SeqCst) {
            let me = self.clone();
            *w = std::thread::Builder::new()
                .name("DrawBOM-watchdog".into())
                .spawn(move || {
                    let step = Duration::from_millis(500).min(me.stall / 2);
                    while !me.stop.load(Ordering::SeqCst) {
                        std::thread::sleep(step);
                        me.check_stall();
                    }
                })
                .ok();
        }
    }

    /// 화면이 안 보이는 동안(최소화) 감시를 쉰다 — 다음 신호가 올 때까지 지연으로 세지 않는다
    pub fn pause(&self) {
        if let Ok(mut l) = self.last.lock() {
            *l = None;
        }
        self.stalled.store(false, Ordering::SeqCst);
    }

    pub fn check_stall(&self) {
        self.check_stall_at(Instant::now());
    }

    pub fn check_stall_at(&self, now: Instant) {
        let Some(last) = self.last.lock().ok().and_then(|l| *l) else { return };
        let gap = now.saturating_duration_since(last);
        if self.stalled.load(Ordering::SeqCst) || gap < self.stall {
            return;
        }
        self.stalled.store(true, Ordering::SeqCst);
        self.write("stall", &format!("화면 응답 없음 {:.3}s\n", gap.as_secs_f64()));
    }

    /// 감시 중인가(시험·점검용)
    pub fn stalled(&self) -> bool {
        self.stalled.load(Ordering::SeqCst)
    }

    pub fn recovery_pending(&self) -> bool {
        self.recovery_pending.load(Ordering::SeqCst)
    }
}

// ── 앱 하나에 하나 ──────────────────────────────────────────────────────────────

static CURRENT: OnceLock<Arc<Recorder>> = OnceLock::new();

pub fn current() -> Option<&'static Arc<Recorder>> {
    CURRENT.get()
}

/// 분기 전에 한 번 설치 — 기록기·실행 표식·패닉 훅(원래 훅은 그대로 이어 부른다). 두 번 불러도 같은 것.
pub fn install(args: &[String]) -> &'static Arc<Recorder> {
    CURRENT.get_or_init(|| {
        let rec = Arc::new(Recorder::with_defaults());
        let for_hook = rec.clone();
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let bt = std::backtrace::Backtrace::force_capture();
            for_hook.exception(&format!("{info}\n{bt}"));
            old(info);
        }));
        rec.start(args);
        rec.write("start", &args.join(" "));
        rec
    })
}

/// 정상 종료 표시 — 종료 경로에서 부른다(설치 안 됐으면 아무것도 안 함)
pub fn shutdown() {
    if let Some(r) = CURRENT.get() {
        r.close();
    }
}

/// 화면이 보낸 오류 한 건을 적는다(원본 `record_exception` — 화면 콜백의 예외) — 글자 수를 줄여서
pub fn record_report(kind: &str, text: &str) {
    if let Some(r) = CURRENT.get() {
        let t: String = text.chars().take(REPORT_CHARS).collect();
        r.write(kind, &t);
    }
}
