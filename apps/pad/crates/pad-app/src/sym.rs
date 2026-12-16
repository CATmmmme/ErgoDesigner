//! 묶인 기호 엔진(`py-sympy`)을 pad-core 의 [`SymbolicEngine`] 경계에 맞춘다(design-plan 4절, W5-6 S6).
//! 보조는 처음 필요할 때 띄우고(`pad_sym::Service`), 문서를 모두 닫거나 앱이 끝나면 끈다(Service 가 떨어질 때 프로세스 트리를 끈다 —
//! 앱이 먼저 죽어도 stdin 이 닫혀 파이썬이 스스로 끝난다).
//! 문서 옆 `<이름>.odpad.results.json`: 마지막으로 풀린 답을 담아 두었다가 다음에 열 때 `stale`(검증 전)로 먼저 보여 준다.
//! 전체 다시 계산(F5)이 `verify` 모드로 보조에 실제로 다시 물어 확정한다.
use pad_core::{NO_ENGINE, SymbolicEngine, SymbolicReply};
use pad_parse::Source;
use pad_sym::{Answer, Arg, Config, Dim, Kind, Query, Scope, Service, decode_expr};
use pad_units::{Ratio, exponent};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// 옆 파일 한 건의 상한(메모리 LRU 와 같은 2,000 건 `[사용자 2026-11-08 Q-L ①]`).
const MAX_ENTRIES: usize = 2000;
/// 옆 파일 바이트 상한: 읽기·쓰기 모두 같은 값을 지킨다.
const MAX_BYTES: u64 = 16 << 20;
const RESULTS_VERSION: u64 = 1;

/// 옆 파일에 남기는 답(시간 초과·취소·오류는 남기지 않는다).
#[derive(Clone)]
struct Stored {
    kind: Kind,
    value: Option<Value>,
    dim: Dim,
    note: Option<String>,
    latex: Option<String>,
}

const KINDS: [(&str, Kind); 4] = [("expr", Kind::Expr), ("solutions", Kind::Solutions), ("no_solution", Kind::NoSolution), ("partial", Kind::Partial)];

impl Stored {
    fn of(a: &Answer) -> Option<Self> {
        KINDS.iter().any(|(_, k)| *k == a.kind).then(|| Self { kind: a.kind, value: a.value.clone(), dim: a.dim.clone(), note: a.note.clone(), latex: a.latex.clone() })
    }

    fn answer(&self) -> Answer {
        let expr = self.value.as_ref().and_then(|v| decode_expr(v).ok());
        Answer { kind: self.kind, value: self.value.clone(), expr, dim: self.dim.clone(), note: self.note.clone(), latex: self.latex.clone(), cached: true }
    }

    fn json(&self) -> Value {
        let kind = KINDS.iter().find(|(_, k)| *k == self.kind).map_or("expr", |(n, _)| n);
        let dim: Vec<[i32; 2]> = self.dim.exponents().iter().map(|r| [*r.numer(), *r.denom()]).collect();
        json!({ "kind": kind, "value": self.value, "dim": dim, "note": self.note, "latex": self.latex })
    }

    fn from_json(v: &Value) -> Option<Self> {
        let kind = KINDS.iter().find(|(n, _)| v["kind"] == *n)?.1;
        let ex: Vec<Ratio<i32>> = v["dim"]
            .as_array()?
            .iter()
            // 조작된 옆 파일(분모 0·i32 최솟값 등)은 패닉 대신 그 항목만 버린다.
            .map(|p| exponent(i32::try_from(p[0].as_i64()?).ok()?, i32::try_from(p[1].as_i64()?).ok()?).ok())
            .collect::<Option<_>>()?;
        let dim = Dim::new(ex.try_into().ok()?).ok()?;
        let text = |k: &str| v[k].as_str().map(str::to_owned);
        Some(Self { kind, value: v.get("value").filter(|x| !x.is_null()).cloned(), dim, note: text("note"), latex: text("latex") })
    }
}

#[derive(Default)]
struct State {
    service: Option<Service>,
    /// 이번 실행에서 보조(또는 확정된 캐시)로 얻은 답.
    fresh: BTreeMap<String, Stored>,
    /// 옆 파일에서 읽은 아직 검증 안 된 답.
    stale: BTreeMap<String, Stored>,
    /// 마지막 확인된 SymPy 판(옆 파일에 적는다).
    sympy: Option<String>,
}

pub struct SymHost {
    /// 보조 위치. 설치본에 런타임이 없으면 None(`available` 이 안내를 낸다).
    config: Option<Config>,
    state: Mutex<State>,
    verify: AtomicBool,
    /// 읽기 전용 보조 없음(링크 카드 미리보기용): 보조를 띄우지 않고 옆 파일의 저장된 답만 쓴다. 저장된 답이 없는 요청은 [`PEEK_NEEDS_OPEN`] 오류.
    saved_only: bool,
}

/// 안 열린 문서의 미리보기가 저장된 답을 못 찾았을 때의 오류 글(카드가 "패드에서 열어야 구할 수 있어요"로 보인다 — `lib.rs` `PeekJob::run`)
pub const PEEK_NEEDS_OPEN: &str = "패드에서 열어야 구할 수 있어요";

impl SymHost {
    pub fn new(config: Option<Config>) -> Self {
        Self { config, state: Mutex::new(State::default()), verify: AtomicBool::new(false), saved_only: false }
    }

    /// 보조를 띄우지 않는 읽기 전용 호스트 — `load_results` 로 읽은 옆 파일의 답만 돌려준다(링크 카드 미리보기가 안 열린 문서를 읽을 때).
    pub fn saved_only() -> Self {
        Self { saved_only: true, ..Self::new(None) }
    }

    /// 설치본의 `sympy-runtime/`(실행 파일 옆, 환경변수 `PAD_SYMPY_RUNTIME` 이 먼저). 없으면 보조 없음.
    pub fn discover() -> Self {
        let config = runtime_dir().map(Config::from_runtime).filter(|c| c.python.is_file() && c.script.is_file());
        Self::new(config)
    }

    /// 보조를 끈다(다음 요청이 다시 띄운다). 옆 파일에 쓸 답은 그대로 둔다.
    pub fn shutdown(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.service = None;
        }
    }

    /// 지금 떠 있는 보조의 PID(시험·진단용).
    pub fn pid(&self) -> Option<u32> {
        self.state.lock().ok()?.service.as_ref()?.pid()
    }

    /// 전체 다시 계산 중에는 옆 파일의 검증 전 답을 쓰지 않고 보조에 다시 묻는다.
    pub fn set_verify(&self, on: bool) {
        self.verify.store(on, Ordering::SeqCst);
    }

    /// 옆 파일을 읽어 검증 전 답으로 더한다. 없거나 읽을 수 없으면 조용히 무시(캐시일 뿐이다).
    pub fn load_results(&self, path: &Path) {
        // 캐시일 뿐이다: 링크를 따라 엉뚱한 큰 파일을 읽지 않게 보통 파일·크기 상한(16 MiB)만 받는다.
        match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() && m.len() > MAX_BYTES => {
                // shortcut: 열기 길에는 경고를 올릴 통로가 없어 표준 오류에만 남긴다, 통로가 생기면 summary 경고로.
                eprintln!("기호 결과 옆 파일 {} 이(가) {MAX_BYTES} 바이트 상한을 넘어 무시합니다", path.display());
                return;
            }
            Ok(m) if m.is_file() => {}
            _ => return,
        }
        let Some(file) = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
        if file["version"] != RESULTS_VERSION {
            return;
        }
        let Some(entries) = file["entries"].as_object() else { return };
        if let Ok(mut s) = self.state.lock() {
            for (key, v) in entries.iter().take(MAX_ENTRIES) {
                if let Some(stored) = Stored::from_json(v)
                    && !s.fresh.contains_key(key)
                {
                    s.stale.insert(key.clone(), stored);
                }
            }
        }
    }

    /// 옆 파일 내용: 확정된 답과 아직 검증 안 된 답(확정된 쪽이 우선). 담을 것이 없으면 None.
    pub fn results_json(&self, keys: &BTreeSet<String>) -> Option<Value> {
        let s = self.state.lock().ok()?;
        // 오래된 순서: 옆 파일에서 온 묵은 답이 먼저, 이번 실행에서 얻은 답이 뒤. 상한을 넘으면 앞(오래된 쪽)부터 뺀다.
        let mut all: Vec<(&String, &Stored)> = s.stale.iter().filter(|(k, _)| keys.contains(*k) && !s.fresh.contains_key(*k)).collect();
        all.extend(s.fresh.iter().filter(|(k, _)| keys.contains(*k)));
        if all.is_empty() {
            return None;
        }
        let mut bytes = 1024; // 머리말 몫
        let kept: Vec<_> = all
            .iter()
            .rev()
            .map(|(k, v)| (k, v.json()))
            .take(MAX_ENTRIES)
            .take_while(|(k, j)| {
                bytes += k.len() as u64 + j.to_string().len() as u64 + 8;
                bytes <= MAX_BYTES
            })
            .collect();
        let trimmed = all.len() - kept.len();
        let entries: serde_json::Map<String, Value> = kept.into_iter().map(|(k, j)| ((*k).clone(), j)).collect();
        Some(json!({ "version": RESULTS_VERSION, "sympy": s.sympy, "entries": entries, "trimmed": trimmed }))
    }
}

/// 묶인 파이썬 런타임 폴더: 환경변수 `PAD_SYMPY_RUNTIME` 이 먼저, 없으면 실행 파일 옆 `sympy-runtime/`. 사용자 함수 보조(`userfunc.rs`)도 같은 폴더를 쓴다.
pub(crate) fn runtime_dir() -> Option<PathBuf> {
    std::env::var_os("PAD_SYMPY_RUNTIME").map(PathBuf::from).or_else(|| Some(std::env::current_exe().ok()?.parent()?.join("sympy-runtime")))
}

/// 문서 옆 결과 파일 경로: `<이름>.odpad` → `<이름>.odpad.results.json`.
pub fn results_path(doc: &Path) -> PathBuf {
    let mut name = doc.as_os_str().to_owned();
    name.push(".results.json");
    PathBuf::from(name)
}

fn printed(e: &pad_parse::Expr) -> String {
    pad_parse::print(&Source::Fragment(e.clone()))
}

/// 요청을 가리키는 글 키: 문서가 바뀌어도 같은 요청이면 같다. shortcut: sha256 대신 정규 글 그대로(2,000 건 상한 안에서 충분).
fn request_key(q: &Query, scope: &Scope) -> String {
    let args: Vec<String> = q.args.iter().map(|a| match a {
        Arg::Expr(e) => printed(e),
        Arg::Dir(d) => format!("dir:{d}"),
    }).collect();
    format!("{}|{}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}", q.op, printed(&q.expr), q.vars, q.mods, args, q.assume, q.precision, scope.symbols)
}

fn reply(a: Answer, stale: bool) -> SymbolicReply {
    SymbolicReply { answer: a, stale }
}

impl SymbolicEngine for SymHost {
    fn available(&self) -> Result<(), String> {
        if self.saved_only {
            return Ok(()); // 저장된 답이 있는지는 요청 때 본다
        }
        self.config.as_ref().map(|_| ()).ok_or_else(|| NO_ENGINE.to_owned())
    }

    fn run(&self, q: &Query, scope: &Scope, cancelled: &dyn Fn() -> bool) -> Result<SymbolicReply, String> {
        self.run_keyed(q, scope, cancelled).map(|(r, _)| r)
    }
}

impl SymHost {
    /// `run` 인데 요청 키를 함께 돌려준다(문서별 옆 파일 몫을 가리는 데 쓴다).
    fn run_keyed(&self, q: &Query, scope: &Scope, cancelled: &dyn Fn() -> bool) -> Result<(SymbolicReply, String), String> {
        let config = if self.saved_only { None } else { Some(self.config.clone().ok_or_else(|| NO_ENGINE.to_owned())?) };
        let key = request_key(q, scope);
        // 한 번에 하나: 보조는 요청 한 건씩 처리한다(병렬 계층의 기호 영역은 줄을 선다).
        let mut state = self.state.lock().map_err(|_| "기호 보조 잠금 실패".to_owned())?;
        if let Some(hit) = state.fresh.get(&key) {
            return Ok((reply(hit.answer(), false), key));
        }
        if !self.verify.load(Ordering::SeqCst)
            && let Some(old) = state.stale.get(&key)
        {
            return Ok((reply(old.answer(), true), key));
        }
        let Some(config) = config else { return Err(PEEK_NEEDS_OPEN.to_owned()) }; // 읽기 전용: 저장된 답이 없으면 보조를 띄우지 않고 까닭만
        let service = state.service.get_or_insert_with(|| Service::new(config));
        let flag = service.cancel_handle();
        // 서비스는 다른 스레드에서 돌리고, 부른 스레드는 중지 신호를 지켜본다(신호가 켜지면 서비스가 프로세스 트리를 끈다).
        let outcome = std::thread::scope(|s| {
            let job = s.spawn(|| service.run(q, scope));
            while !job.is_finished() {
                if cancelled() {
                    flag.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            job.join()
        });
        flag.store(false, Ordering::SeqCst);
        let answer = outcome.map_err(|_| "기호 계산 스레드가 죽었습니다".to_owned())?.map_err(|e| e.to_string())?;
        if let Some(stored) = Stored::of(&answer) {
            if state.fresh.len() >= MAX_ENTRIES {
                state.fresh.clear(); // shortcut: 가득 차면 통째로 비운다(옆 파일은 최근 답만 남는다)
            }
            state.stale.remove(&key);
            state.fresh.insert(key.clone(), stored);
            let version = state.service.as_ref().and_then(Service::sympy_version).map(str::to_owned);
            if version.is_some() {
                state.sympy = version;
            }
        }
        Ok((reply(answer, false), key))
    }
}

/// 문서 하나가 보는 기호 엔진: 호스트를 그대로 쓰되 이 문서가 물은 요청 키를 적어 둔다.
pub struct DocSym {
    host: std::sync::Arc<SymHost>,
    /// 이 앱의 Python 사용자 함수 보조(`py_call`). 기호 요청 키와 무관하다 — 문서가 보는 엔진 묶음에 같이 실어 환경(`AppEnv`)이 하나로 닿게 한다.
    userfunc: std::sync::Arc<crate::userfunc::UserFuncHost>,
    /// 이 문서의 번호(1 부터, 만들 때마다 새로) — 사용자 함수 보조가 문서마다 모듈을 따로 두는 열쇠. 0 은 문서 없는 호출용.
    scope: u64,
    used: Mutex<BTreeSet<String>>,
}

/// 문서가 닫혀 이 보기가 버려지면 그 문서의 사용자 함수 모듈을 보조가 버리게 한다(보조 캐시 64칸 보호).
impl Drop for DocSym {
    fn drop(&mut self) {
        self.userfunc.forget_scope(self.scope);
    }
}

impl DocSym {
    pub fn new(host: std::sync::Arc<SymHost>, userfunc: std::sync::Arc<crate::userfunc::UserFuncHost>) -> Self {
        static NEXT_SCOPE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self { host, userfunc, scope: NEXT_SCOPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed), used: Mutex::new(BTreeSet::new()) }
    }

    /// 이 문서 몫의 옆 파일 내용. 담을 것이 없으면 None.
    pub fn results_json(&self) -> Option<Value> {
        let keys = self.used.lock().ok()?.clone();
        self.host.results_json(&keys)
    }
}

/// 이 문서의 Python 사용자 함수 엔진: 호스트를 부르되 문서 번호를 단다.
impl pad_core::UserFuncEngine for DocSym {
    fn call(&self, call: &pad_core::UserCall<'_>, cancelled: &dyn Fn() -> bool) -> Result<f64, pad_core::UserCallFailure> {
        self.userfunc.call_in(self.scope, call, cancelled)
    }
}

impl SymbolicEngine for DocSym {
    fn available(&self) -> Result<(), String> {
        self.host.available()
    }

    fn run(&self, q: &Query, scope: &Scope, cancelled: &dyn Fn() -> bool) -> Result<SymbolicReply, String> {
        let (r, key) = self.host.run_keyed(q, scope, cancelled)?;
        if let Ok(mut used) = self.used.lock() {
            used.insert(key);
        }
        Ok(r)
    }
}

/// 옆 파일 쓰기: 링크·재분석 지점이면 따라가지 않고 거절, 아니면 같은 폴더 임시 파일 → sync → rename 으로 바꿔 놓는다(중간에 끊겨도 이전 결과가 남는다).
pub fn write_results(doc: &Path, json: &Value) -> Result<(), String> {
    use std::io::Write;
    let target = results_path(doc);
    match std::fs::symlink_metadata(&target) {
        Ok(m) if m.file_type().is_symlink() => return Err(format!("{} 는 링크라 쓰지 않습니다", target.display())),
        Ok(m) if !m.is_file() => return Err(format!("{} 는 파일이 아닙니다", target.display())),
        _ => {}
    }
    let body = json.to_string();
    if body.len() as u64 > MAX_BYTES {
        return Err(format!("{} 가 {MAX_BYTES} 바이트 상한을 넘어 쓰지 않습니다(이전 결과를 남김)", target.display()));
    }
    // 임시 파일은 create_new 로 내가 만든 것만 쓰고 지운다: 이름에 pid·순번, 겹치면 다음 번호(남의 파일은 건드리지 않는다).
    let (tmp, mut out) = (0..16)
        .find_map(|n| {
            let mut name = target.clone().into_os_string();
            name.push(format!(".{}.{n}.tmp", std::process::id()));
            let tmp = PathBuf::from(name);
            std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).ok().map(|f| (tmp, f))
        })
        .ok_or_else(|| format!("{} 옆에 임시 파일을 만들지 못했습니다", target.display()))?;
    let done = out.write_all(body.as_bytes()).and_then(|()| out.sync_all());
    drop(out);
    done.and_then(|()| std::fs::rename(&tmp, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn big_file(dir: &Path, name: &str, keys: &[&str]) -> Result<PathBuf, std::io::Error> {
        let entries: serde_json::Map<String, Value> = keys
            .iter()
            .map(|k| ((*k).to_owned(), json!({ "kind": "expr", "dim": vec![[0, 1]; 8], "note": "a".repeat(7 << 20) })))
            .collect();
        let path = dir.join(name);
        std::fs::write(&path, json!({ "version": RESULTS_VERSION, "entries": entries }).to_string())?;
        Ok(path)
    }

    #[test]
    fn regression_results_json_trims_oldest_to_byte_cap_and_reports() -> Result<(), Box<dyn std::error::Error>> {
        // 묵은 답 3개(각 약 7 MiB)는 상한 16 MiB 에 2개만 들어간다: 오래된 쪽(옆 파일에서 온 것)부터 빼고 뺀 수를 알린다.
        let dir = std::env::temp_dir().join(format!("pad-sym-cap-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let host = SymHost::new(None);
        let (a, b) = (big_file(&dir, "a.json", &["k1", "k2"])?, big_file(&dir, "b.json", &["k3"])?);
        host.load_results(&a);
        host.load_results(&b);
        let keys: BTreeSet<String> = ["k1", "k2", "k3"].map(String::from).into();
        let out = host.results_json(&keys).ok_or("담을 것 없음")?;
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(out["trimmed"], 1, "{}", out["trimmed"]);
        assert_eq!(out["entries"].as_object().map(serde_json::Map::len), Some(2));
        assert!(out.to_string().len() as u64 <= MAX_BYTES);
        Ok(())
    }

    /// 링크 카드 미리보기(안 열린 문서)의 읽기 전용 호스트: 옆 파일에 저장된 답은 그대로 쓰고(검증 전 표시), 없는 요청은 보조를 띄우지 않고 "패드에서 열어야 구할 수 있어요".
    #[test]
    fn saved_only_host_serves_saved_answers_and_never_starts_the_helper() -> Result<(), Box<dyn std::error::Error>> {
        let units = pad_units::UnitTable::builtin();
        let scope = Scope { units: &units, symbols: BTreeMap::new() };
        let saved = Query::new("simplify", pad_parse::Expr::Inf);
        let other = Query::new("expand", pad_parse::Expr::Inf);
        let dir = std::env::temp_dir().join(format!("pad-sym-saved-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let file = dir.join("a.odpad.results.json");
        let entry = Stored { kind: Kind::Expr, value: None, dim: Dim::default(), note: Some("저장된 답".into()), latex: Some("x".into()) };
        std::fs::write(&file, json!({ "version": RESULTS_VERSION, "entries": { request_key(&saved, &scope): entry.json() } }).to_string())?;
        let host = SymHost::saved_only();
        host.load_results(&file);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(host.available().is_ok(), "읽기 전용 호스트는 보조 없음 안내를 먼저 내지 않는다");
        let hit = host.run(&saved, &scope, &|| false).map_err(|e| e.to_string())?;
        assert!(hit.stale && hit.answer.latex.as_deref() == Some("x"), "저장된 답을 검증 전 표시로 돌려준다");
        assert_eq!(host.run(&other, &scope, &|| false).err().as_deref(), Some(PEEK_NEEDS_OPEN), "저장된 답이 없으면 까닭만");
        assert!(host.pid().is_none(), "보조는 띄우지 않았다");
        Ok(())
    }
}
