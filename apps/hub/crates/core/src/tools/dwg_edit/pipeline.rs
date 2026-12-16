//! 도면 수정 공통 틀(작업 종류와 무관) — 원본 `dwgedit/pipeline.py`(로고갈이 pipeline.py·excel.py 에서 옮김).
//!
//! 폴더 둘: 도면 폴더(읽기만 — write_guard 가 막음) · 결과 폴더. 결과 폴더 안 `_작업/` 에 상태 파일(state.json)·
//! 실행 잠금(run.lock)을 두고, 실행마다 새 하위 폴더(run_<시각>_<임의>)에 작업용 복사본·콘솔 스크립트·콘솔 출력을
//! 새 파일로만 만든다(미리 놓인 파일·링크를 열어 덮지 않게). 끝난 뒤에도 남긴다(이어 하기).
//! 도면마다: 작업 폴더에 복사(복사 중 원본이 바뀌면 오류) → 복사본으로 판정 → 할 일 없음: 그 복사본 / 할 일: 콘솔 →
//! 검사(그대로 복사한 것도) → 통과·수정됨·사람 확인 필요·오류.
//! 결과는 작업 폴더에서 다 만든 뒤 상태에 '배치 예정'을 적고 결과 폴더의 같은 상대 위치로 옮긴다. 이미 있는 다른 파일은 덮어쓰지 않는다.
//! 이어 하기: 상태에 적은 원본·결과 지문(크기·수정 시각)이 실제 파일과 다르면 그 도면을 다시 한다. '배치 예정'으로 남은 도면과
//! 검사 때문에 '사람 확인 필요'였던 도면은 결과 폴더의 파일을 다시 검사만 한다(변환·덮어쓰기 없음).
//! 진행·기록·중지는 [`Job`]으로 알린다.
//!
//! 원본과 다른 점: ① 상태 파일·결과 기록은 `serde_json::Map`(파이썬 dict 순서 그대로) — 같은 결과 폴더를 두 판이 이어 받을 수 있다.
//! ② 결과를 옮길 때 Windows `os.rename` 은 대상이 있으면 실패하지만 리눅스는 덮으므로, 대상이 있는지 먼저 본다.
//! ③ 시험이 파이썬에서는 `mock.patch` 로 바꾸던 곳(상태 저장·복사 직후)은 [`Env`] 의 후크로 낸다.

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Instant, UNIX_EPOCH};

use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde_json::{Map, Value};

use super::acad::{self, Env};
use super::rulekinds::{Kind, KindSel, Vals};
use crate::settings;
use crate::tools::bom_check::dwg::mkdtemp;
use crate::tools::bom_compare::export::width_px;

pub const PASS: &str = "통과";
pub const EDITED: &str = "수정됨";
pub const HUMAN: &str = "사람 확인 필요";
pub const ERROR: &str = "오류";
pub const RESULTS: [&str; 4] = [PASS, EDITED, HUMAN, ERROR];
pub const WORK: &str = "_작업";
/// 엑셀 셀 하나의 글자 수 한도
pub const CELL_MAX: usize = 32767;

/// 시작 전 문제나 중지.
#[derive(Debug, Clone, PartialEq)]
pub enum DwgError {
    /// 폴더·같은 결과 폴더로 이미 실행 중·규칙이 틀림/없음/지난 실행과 다름
    Folder(String),
    /// AutoCAD 콘솔 없음
    AutoCad(String),
    /// 중지 요청(미리 보기 도중)
    Cancelled,
}

impl std::fmt::Display for DwgError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DwgError::Folder(s) | DwgError::AutoCad(s) => f.write_str(s),
            DwgError::Cancelled => f.write_str("멈췄습니다"),
        }
    }
}

impl std::error::Error for DwgError {}

impl From<super::rules::RuleError> for DwgError {
    fn from(e: super::rules::RuleError) -> Self {
        DwgError::Folder(e.0)
    }
}

/// 진행·기록·중지를 알리는 자리(원본 `ui.tasks.Job` 모양). 여러 스레드가 부르므로 `Sync`.
pub trait Job: Sync {
    fn progress(&self, frac: f64, text: &str);
    fn log(&self, msg: &str);
    /// 중지 요청이 왔는가(원본 `check_cancel()` 이 예외를 던지는 자리)
    fn cancelled(&self) -> bool;
}

/// 알릴 곳이 없을 때(원본 `job=None`).
pub struct NoJob;

impl Job for NoJob {
    fn progress(&self, _: f64, _: &str) {}
    fn log(&self, _: &str) {}
    fn cancelled(&self) -> bool {
        false
    }
}

/// 도면 하나의 기록(상태 파일에 그대로 적힘).
pub type Rec = Map<String, Value>;

fn s(v: &str) -> Value {
    Value::String(v.to_string())
}

fn rstr<'a>(r: &'a Rec, k: &str) -> &'a str {
    r.get(k).and_then(Value::as_str).unwrap_or("")
}

// ---------- 폴더 ----------

/// 실제 경로에서 확장 표기(`\\?\` · `\\?\UNC\`)를 뗀 글 — 같은 폴더를 다르게 적어도 같게 비교하려고.
pub fn strip_extended(s: &str) -> String {
    if s.len() >= 8 && s[..8].eq_ignore_ascii_case("\\\\?\\UNC\\") {
        return format!("\\\\{}", &s[8..]);
    }
    s.strip_prefix("\\\\?\\").unwrap_or(s).to_string()
}

/// 원본 `_plain` — 파이썬 `os.path.realpath`(없는 경로도 됨)와 같게 있는 데까지만 실제 경로로 풀고 나머지는 이어 붙인다.
pub fn plain(p: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = vec![];
    let mut cur = p.to_path_buf();
    let base = loop {
        if let Ok(c) = fs::canonicalize(&cur) {
            break c;
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent().map(Path::to_path_buf)) {
            (Some(n), Some(par)) => {
                tail.push(n);
                cur = par;
            }
            _ => break cur.clone(),
        }
    };
    let mut out = PathBuf::from(strip_extended(&base.to_string_lossy()));
    for t in tail.into_iter().rev() {
        out.push(t);
    }
    out
}

fn normcase(p: &Path) -> String {
    let s = strip_extended(&p.to_string_lossy());
    if cfg!(windows) {
        s.to_lowercase().replace('/', "\\")
    } else {
        s
    }
}

pub fn is_inside(child: &Path, parent: &Path) -> bool {
    let (c, p) = (normcase(&plain(child)), normcase(&plain(parent)));
    let p = p.trim_end_matches(['\\', '/']);
    c == p || c.starts_with(&format!("{p}{}", std::path::MAIN_SEPARATOR))
}

/// 도면 폴더·결과 폴더 검사. 문제가 있으면 [`DwgError::Folder`](사람이 읽을 이유).
pub fn check_folders(src: &Path, out: &Path) -> Result<(), DwgError> {
    if !src.is_dir() {
        return Err(DwgError::Folder(format!("도면 폴더가 없습니다: {}", src.display())));
    }
    if is_inside(out, src) {
        return Err(DwgError::Folder(format!("결과 폴더가 도면 폴더와 같거나 그 안에 있습니다. 도면 폴더에는 아무것도 쓰지 않으므로 다른 폴더를 고르세요: {}", out.display())));
    }
    if is_inside(src, out) {
        return Err(DwgError::Folder(format!("도면 폴더가 결과 폴더 안에 있습니다. 서로 겹치지 않는 폴더를 고르세요: {}", out.display())));
    }
    Ok(())
}

/// 동시에 처리할 도면 수: 논리 코어의 절반, 최대 8.
pub fn auto_workers() -> usize {
    (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 8)
}

/// 도면 폴더 기준 상대 경로(예: 'A동/배관/X.dwg'). 결과 폴더에도 이 구조 그대로 둔다.
pub fn rel(src: &Path, p: &Path) -> String {
    p.strip_prefix(src).unwrap_or(p).components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, out),
            Ok(_) if p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dwg")) => out.push(p),
            _ => {}
        }
    }
}

/// 하위 폴더까지 DWG 목록(상대 경로 순).
pub fn list_dwgs(src: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    walk(src, &mut v);
    v.sort_by_key(|p| rel(src, p).to_lowercase());
    v
}

/// 파일 지문(크기·수정 시각 ns). 없거나 못 읽으면 None.
/// 한계: 크기와 수정 시각을 둘 다 그대로 둔 채 내용만 바꾸면 알아채지 못한다(해시는 쓰지 않는다).
pub fn fp(path: &Path) -> Option<Value> {
    let m = fs::metadata(path).ok()?;
    let ns = m.modified().ok().map(|t| match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i64,
        Err(e) => -(e.duration().as_nanos() as i64),
    })?;
    let mut o = Map::new();
    o.insert("크기".into(), Value::from(m.len()));
    o.insert("수정 시각".into(), Value::from(ns));
    Some(Value::Object(o))
}

fn fp_val(path: &Path) -> Value {
    fp(path).unwrap_or(Value::Null)
}

// ---------- 미리 보기 ----------

/// 고치지 않고 도면별 판정만. AutoCAD 가 없어도 된다. rules = 규칙 Value(레이어 정리·글자 찾아 바꾸기).
/// 돌려주는 값: 줄마다 `{"도면": 상대 경로, "바꿀 것": "바꿈"·"그대로"·"새 형식"(판정 없이 실행만 됨)·"오류", "이유": 글, 작업 종류 칸 값…}`.
pub fn preview(env: &dyn Env, job: &dyn Job, src: &Path, sel: KindSel, rules: Option<&Value>) -> Result<Vec<Map<String, Value>>, DwgError> {
    let kind = Kind::bind(sel, rules)?;
    let src = plain(src);
    if !src.is_dir() {
        return Err(DwgError::Folder(format!("도면 폴더가 없습니다: {}", src.display())));
    }
    let files = list_dwgs(&src);
    let mut rows = vec![];
    for (i, p) in files.iter().enumerate() {
        let i = i + 1;
        if job.cancelled() {
            return Err(DwgError::Cancelled);
        }
        job.progress(i as f64 / files.len() as f64, &format!("{i}/{} {}", files.len(), rel(&src, p)));
        let mut row = Map::new();
        row.insert("도면".into(), s(&rel(&src, p)));
        match kind.judge(env, p) {
            Ok(plan) => {
                let todo = plan.show.clone().unwrap_or_else(|| if plan.todo { "바꿈" } else { "그대로" }.to_string());
                row.insert("바꿀 것".into(), s(&todo));
                row.insert("이유".into(), s(&plan.why));
                for k in kind.columns() {
                    row.insert(k.to_string(), plan.vals.get(*k).cloned().unwrap_or_else(|| s("")));
                }
            }
            Err(e) => {
                row.insert("바꿀 것".into(), s(ERROR));
                row.insert("이유".into(), s(&e));
                for k in kind.columns() {
                    row.insert(k.to_string(), s(""));
                }
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

// ---------- 실행 ----------

/// 실행 인수 — 원본 `run(job, src, out, kind, workers, console, timeout, rules)` 의 선택 인수.
#[derive(Debug, Clone)]
pub struct RunOptions {
    /// 동시 처리 수(None = [`auto_workers`])
    pub workers: Option<usize>,
    /// 설정에 적은 accoreconsole 경로(없으면 자동 찾기)
    pub console: Option<String>,
    pub timeout: u64,
}

impl Default for RunOptions {
    fn default() -> Self {
        RunOptions { workers: None, console: None, timeout: acad::TIMEOUT }
    }
}

/// 실행 결과. 원본 `run` 이 돌려주던 dict.
#[derive(Debug, Clone)]
pub struct RunResult {
    /// "기록": 상대 경로 → 기록(순서에 든 것만 — 다시 하려다 못 한 도면은 빠지고 남음에 듦)
    pub records: Map<String, Value>,
    /// "순서": 상대 경로
    pub order: Vec<String>,
    /// "요약": 결과 → 장수(통과·수정됨·사람 확인 필요·오류 순)
    pub counts: Vec<(String, usize)>,
    /// "중지"
    pub stopped: bool,
    /// "남음": 이번에 하려던 것 중 못 끝낸 수
    pub remaining: usize,
    /// "엑셀": 못 만들면 None
    pub excel: Option<PathBuf>,
    /// "실행기록"
    pub log: PathBuf,
    /// "실패": 작업을 멈춘 오류 글(상태 저장 실패 등 — 비어 있으면 없음)
    pub failures: Vec<String>,
}

impl RunResult {
    pub fn count(&self, name: &str) -> usize {
        self.counts.iter().find(|(n, _)| n == name).map_or(0, |(_, c)| *c)
    }

    pub fn rec(&self, rel: &str) -> Option<&Rec> {
        self.records.get(rel).and_then(Value::as_object)
    }

    /// 화면으로 넘기는 꼴(원본 dict 의 열쇠 이름 그대로).
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("기록".into(), Value::Object(self.records.clone()));
        o.insert("순서".into(), Value::Array(self.order.iter().map(|x| s(x)).collect()));
        o.insert("요약".into(), Value::Object(self.counts.iter().map(|(k, v)| (k.clone(), Value::from(*v))).collect()));
        o.insert("중지".into(), Value::Bool(self.stopped));
        o.insert("남음".into(), Value::from(self.remaining));
        o.insert("엑셀".into(), self.excel.as_ref().map_or(Value::Null, |p| s(&p.to_string_lossy())));
        o.insert("실행기록".into(), s(&self.log.to_string_lossy()));
        o.insert("실패".into(), Value::Array(self.failures.iter().map(|x| s(x)).collect()));
        Value::Object(o)
    }
}

/// 도면 폴더의 도면에 작업 종류 하나를 적용한다. 시작 전 문제는 [`DwgError`].
pub fn run(env: &dyn Env, job: &dyn Job, src: &Path, out: &Path, sel: KindSel, rules: Option<&Value>, opts: &RunOptions) -> Result<RunResult, DwgError> {
    let kind = Kind::bind(sel, rules)?;
    let mut pl = Pipeline {
        env,
        job,
        kind,
        src: plain(src),
        out: plain(out),
        w: PathBuf::new(),
        nw: opts.workers.filter(|n| *n > 0).unwrap_or_else(auto_workers),
        console_cfg: opts.console.clone(),
        timeout: opts.timeout,
        console: PathBuf::new(),
        ts: String::new(),
        r: PathBuf::new(),
        state: Mutex::new(Map::new()),
        logfile: Mutex::new(None),
        done: AtomicUsize::new(0),
        saves: AtomicUsize::new(0),
    };
    pl.w = pl.out.join(WORK);
    pl.run()
}

struct Pipeline<'a> {
    env: &'a dyn Env,
    job: &'a dyn Job,
    kind: Kind,
    src: PathBuf,
    out: PathBuf,
    w: PathBuf,
    nw: usize,
    console_cfg: Option<String>,
    timeout: u64,
    console: PathBuf,
    ts: String,
    r: PathBuf,
    state: Mutex<Map<String, Value>>,
    logfile: Mutex<Option<File>>,
    done: AtomicUsize,
    saves: AtomicUsize,
}

struct Task {
    i: usize,
    p: PathBuf,
    note: String,
    prev: Option<Rec>,
}

fn io_msg(e: &io::Error) -> String {
    e.to_string()
}

impl Pipeline<'_> {
    // ---------- 쓰기 보호 ----------
    fn write_guard(&self, path: &Path) -> Result<(), String> {
        if is_inside(path, &self.src) {
            return Err(format!("도면 폴더에는 쓰지 않습니다: {}", path.display()));
        }
        Ok(())
    }

    /// a 를 새 파일 b 로 복사(b 가 이미 있으면 오류 — 미리 놓인 링크를 열어 덮지 않게). 복사 시각도 옮긴다(원본 `shutil.copystat`).
    /// 방금 만든 파일을 백신·색인이 잠깐 잡는 접근 거부는 다시 해 본다.
    fn copy(&self, a: &Path, b: &Path) -> Result<(), String> {
        self.write_guard(b)?;
        if let Some(parent) = b.parent() {
            fs::create_dir_all(parent).map_err(|e| io_msg(&e))?;
        }
        let mut f = settings::retry_permission(|| File::open(a), None).map_err(|e| io_msg(&e))?;
        let mut g = OpenOptions::new().write(true).create_new(true).open(b).map_err(|e| io_msg(&e))?;
        io::copy(&mut f, &mut g).map_err(|e| io_msg(&e))?;
        if let Ok(t) = fs::metadata(a).and_then(|m| m.modified()) {
            settings::retry_permission(|| g.set_modified(t), None).map_err(|e| io_msg(&e))?;
        }
        Ok(())
    }

    // ---------- 기록 ----------
    fn log(&self, msg: &str) {
        let line = format!("{} {msg}", chrono::Local::now().format("%H:%M:%S"));
        self.job.log(&line);
        if let Some(f) = self.logfile.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
    }

    fn progress(&self, n: usize, text: &str) {
        self.job.progress(if n > 0 { self.done.load(Ordering::SeqCst) as f64 / n as f64 } else { 1.0 }, text);
    }

    // ---------- 상태 파일 ----------
    fn fresh_state(&self) -> Map<String, Value> {
        let mut st = Map::new();
        st.insert("원본 폴더".into(), s(&self.src.to_string_lossy()));
        st.insert("작업 종류".into(), s(self.kind.name()));
        st.insert("규칙 지문".into(), s(self.kind.fingerprint()));
        st.insert("파일".into(), Value::Object(Map::new()));
        st
    }

    fn load_state(&self) -> Result<Map<String, Value>, DwgError> {
        let sp = self.w.join("state.json");
        if !sp.exists() {
            return Ok(self.fresh_state());
        }
        let st: Value = settings::read_bytes_retry(&sp, None)
            .map_err(|e| e.to_string())
            .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
            .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
            .map_err(|e| DwgError::Folder(format!("상태 파일을 읽지 못했습니다({}): {e}", sp.display())))?;
        let get = |k: &str| st.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        if normcase(&plain(Path::new(&get("원본 폴더")))) != normcase(&self.src) {
            return Err(DwgError::Folder(format!("이 결과 폴더에는 다른 도면 폴더({})의 작업 상태가 들어 있습니다. 새 폴더를 고르세요.", get("원본 폴더"))));
        }
        if get("작업 종류") != self.kind.name() {
            return Err(DwgError::Folder(format!("이 결과 폴더에는 다른 작업({})의 상태가 들어 있습니다. 새 폴더를 고르세요.", get("작업 종류"))));
        }
        if get("규칙 지문") != self.kind.fingerprint() {
            return Err(DwgError::Folder("규칙이 바뀌었습니다 — 새 결과 폴더를 고르세요".into()));
        }
        let mut st = st.as_object().cloned().unwrap_or_default();
        st.entry("파일").or_insert_with(|| Value::Object(Map::new()));
        Ok(st)
    }

    /// 상태 파일 저장 — `json.dumps(st, ensure_ascii=False, indent=1)`.
    fn save_state(&self, st: &Map<String, Value>) -> Result<(), String> {
        let n = self.saves.fetch_add(1, Ordering::SeqCst) + 1;
        self.env.save_state_hook(n)?;
        let path = self.w.join("state.json");
        self.write_guard(&path)?;
        let mut buf = Vec::new();
        {
            use serde::Serialize;
            let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
            st.serialize(&mut ser).map_err(|e| e.to_string())?;
        }
        settings::atomic_write_text(&path, &String::from_utf8_lossy(&buf)).map_err(|e| io_msg(&e))
    }

    /// 지난 실행에 끝난 도면을 다시 할 까닭(없으면 "").
    fn redo(&self, prev: &Rec, p: &Path) -> String {
        if prev.get("원본 지문").cloned().unwrap_or(Value::Null) != fp_val(p) {
            return "지난 실행 뒤 원본이 바뀜".into();
        }
        let dst = self.out.join(rel(&self.src, p));
        if !dst.is_file() {
            return "지난 결과 파일이 없어짐".into();
        }
        if prev.get("결과 지문").cloned().unwrap_or(Value::Null) != fp_val(&dst) {
            return "지난 결과 파일이 바뀜".into();
        }
        String::new()
    }

    // ---------- 실행 ----------
    fn run(&mut self) -> Result<RunResult, DwgError> {
        check_folders(&self.src, &self.out)?;
        let Some(console) = self.env.console_path(self.console_cfg.as_deref()) else {
            return Err(DwgError::AutoCad("AutoCAD 를 찾지 못했습니다 — 도면을 고치려면 이 PC 에 AutoCAD 가 설치돼 있어야 합니다. 미리 보기는 AutoCAD 없이 됩니다.".into()));
        };
        self.console = console;
        let files = list_dwgs(&self.src);
        if files.is_empty() {
            return Err(DwgError::Folder(format!("도면 폴더에 DWG 파일이 없습니다: {}", self.src.display())));
        }
        self.write_guard(&self.w).map_err(DwgError::Folder)?;
        fs::create_dir_all(&self.w).map_err(|e| DwgError::Folder(io_msg(&e)))?;
        // 결과 폴더 단위 실행 잠금: OS 잠금이라 다른 창·프로그램에도 통하고, 프로세스가 죽으면 OS 가 푼다.
        let lock = settings::retry_permission(|| OpenOptions::new().read(true).append(true).create(true).open(self.w.join("run.lock")), None).map_err(|e| DwgError::Folder(io_msg(&e)))?;
        if lock.try_lock().is_err() {
            return Err(DwgError::Folder(format!("이 결과 폴더로 이미 실행 중입니다. 그 실행이 끝난 뒤 다시 실행하세요: {}", self.out.display())));
        }
        let result = (|| {
            let st = self.load_state()?;
            let base = chrono::Local::now().format("%Y%m%d_%H%M%S").to_string();
            let (mut ts, mut k) = (base.clone(), 2);
            while self.taken(&ts) {
                ts = format!("{base}_{k}");
                k += 1;
            }
            self.ts = ts;
            self.r = mkdtemp(&format!("run_{}_", self.ts), &self.w).map_err(|e| DwgError::Folder(io_msg(&e)))?;
            let logpath = self.out.join(format!("실행기록_{}.txt", self.ts));
            self.write_guard(&logpath).map_err(DwgError::Folder)?;
            let f = OpenOptions::new().write(true).create_new(true).open(&logpath).map_err(|e| DwgError::Folder(io_msg(&e)))?;
            *self.logfile.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
            let res = self.run_all(st, &files, &logpath);
            *self.logfile.lock().unwrap_or_else(|e| e.into_inner()) = None;
            res
        })();
        let _ = lock.unlock();
        result
    }

    /// 같은 초에 다시 실행해도 지난 산출물을 덮지 않게 — 결과 폴더에 `*_<ts>.*` 가 이미 있는가.
    fn taken(&self, ts: &str) -> bool {
        let needle = format!("_{ts}.");
        fs::read_dir(&self.out).map(|rd| rd.filter_map(Result::ok).any(|e| e.file_name().to_string_lossy().contains(&needle))).unwrap_or(false)
    }

    fn run_all(&self, st: Map<String, Value>, files: &[PathBuf], logpath: &Path) -> Result<RunResult, DwgError> {
        let n = files.len();
        self.log(&format!("시작: {} · 도면 {n}개 · 동시 처리 {}개 · 도면 폴더 {} · 결과 폴더 {}", self.kind.name(), self.nw, self.src.display(), self.out.display()));
        self.log(&format!("AutoCAD 콘솔: {}", self.console.display()));
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = st;
        let mut queue: VecDeque<Task> = VecDeque::new();
        let mut queued: HashSet<String> = HashSet::new();
        for (i, p) in files.iter().enumerate() {
            let i = i + 1;
            let r = rel(&self.src, p);
            let prev: Option<Rec> = self.state.lock().unwrap_or_else(|e| e.into_inner())["파일"].get(&r).and_then(Value::as_object).cloned();
            let (mut note, mut again) = (String::new(), String::new());
            if let Some(pv) = &prev {
                if pv.contains_key("배치 예정") {
                    if self.out.join(&r).exists() {
                        again = "지난 실행에 옮긴 결과를 상태에 확정하지 못함".into();
                    } else {
                        note = "지난 실행에 결과를 옮기지 못함".into();
                    }
                } else if rstr(pv, "결과") != ERROR {
                    note = self.redo(pv, p);
                    if note.is_empty() && rstr(pv, "결과") == HUMAN && truthy(pv.get("다시 검사")) {
                        again = "지난 실행에 사람 확인 필요".into();
                    } else if note.is_empty() {
                        self.log(&format!("[{i}/{n}] {r}: 이미 끝남({}) — 건너뜀", rstr(pv, "결과")));
                        self.done.fetch_add(1, Ordering::SeqCst);
                        continue;
                    }
                }
            }
            if !again.is_empty() {
                self.log(&format!("[{i}/{n}] {r}: {again} — 결과 파일을 다시 검사만 합니다"));
            } else if !note.is_empty() {
                self.log(&format!("[{i}/{n}] {r}: {note} — 다시 합니다"));
            }
            queue.push_back(Task { i, p: p.clone(), note, prev: if again.is_empty() { None } else { prev } });
            queued.insert(r);
        }
        self.progress(n, &format!("{}/{n}", self.done.load(Ordering::SeqCst)));
        let workers = self.nw.min(queue.len().max(1));
        let queue = Mutex::new(queue);
        let handled: Mutex<HashSet<String>> = Mutex::new(HashSet::new());
        let failures: Mutex<Vec<String>> = Mutex::new(vec![]);
        let stopped = AtomicBool::new(false);
        std::thread::scope(|sc| {
            for _ in 0..workers {
                sc.spawn(|| loop {
                    if stopped.load(Ordering::SeqCst) || !failures.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
                        return;
                    }
                    if self.job.cancelled() {
                        stopped.store(true, Ordering::SeqCst);
                        return;
                    }
                    let Some(t) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front() else { return };
                    handled.lock().unwrap_or_else(|e| e.into_inner()).insert(rel(&self.src, &t.p));
                    let rec = match &t.prev {
                        Some(prev) => self.recheck(&t.p, prev),
                        None => self.process_one(t.i, &t.p, &t.note),
                    };
                    if let Err(e) = self.finish(t.i, n, &t.p, rec) {
                        failures.lock().unwrap_or_else(|e| e.into_inner()).push(format!("{}: {e}", rel(&self.src, &t.p)));
                        return;
                    }
                });
            }
        });
        let remaining = queue.lock().unwrap_or_else(|e| e.into_inner()).len(); // 이번에 하려던 것 중 잡지 못한 수(잡은 도면은 모두 기록이 있다)
        let failures = failures.into_inner().unwrap_or_default();
        let stopped = stopped.load(Ordering::SeqCst);
        for f in &failures {
            self.log(&format!("작업을 멈춘 오류 — {f}"));
        }
        if stopped || !failures.is_empty() {
            let why = if stopped { "중지 요청 — 하던 도면을 끝내고 멈췄습니다." } else { "오류로 멈췄습니다." };
            self.log(&format!("{why} 남은 도면 {remaining}개는 같은 폴더로 다시 실행하면 이어서 합니다."));
        }
        // 이번에 다시 하려다 못 한 도면의 지난 기록은 성공으로 세지 않는다 — 기록·순서에서 빼고 남음에만 든다
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let handled = handled.into_inner().unwrap_or_default();
        let filemap = st["파일"].as_object().cloned().unwrap_or_default();
        let order: Vec<String> = files.iter().map(|p| rel(&self.src, p)).filter(|r| filemap.contains_key(r) && (!queued.contains(r) || handled.contains(r))).collect();
        let records: Map<String, Value> = order.iter().map(|o| (o.clone(), filemap[o].clone())).collect();
        let counts: Vec<(String, usize)> = RESULTS.iter().map(|r| (r.to_string(), order.iter().filter(|o| rstr(records[*o].as_object().unwrap_or(&Map::new()), "결과") == *r).count())).collect();
        let xlsx = self.out.join(format!("도면수정_결과_{}.xlsx", self.ts));
        let excel = (|| -> Result<PathBuf, String> {
            self.write_guard(&xlsx)?;
            let when = chrono::NaiveDateTime::parse_from_str(&self.ts[..15], "%Y%m%d_%H%M%S").map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_default();
            let mut info: Vec<(String, String)> = vec![
                ("작업 종류".into(), self.kind.name().into()),
                ("도면 폴더".into(), self.src.to_string_lossy().into_owned()),
                ("결과 폴더".into(), self.out.to_string_lossy().into_owned()),
                ("시각".into(), when),
            ];
            info.extend(self.kind.info().iter().cloned());
            let tmp = write_excel(&self.r.join("result.xlsx"), self.kind.columns(), &records, &order, &counts, remaining, &info)?;
            if xlsx.exists() {
                return Err(format!("대상이 이미 있습니다: {}", xlsx.display()));
            }
            settings::retry_permission(|| fs::rename(&tmp, &xlsx), None).map_err(|e| io_msg(&e))?;
            Ok(xlsx.clone())
        })();
        let excel = match excel {
            Ok(p) => Some(p),
            Err(e) => {
                self.log(&format!("결과 엑셀을 만들지 못했습니다: {e}"));
                None
            }
        };
        self.log(&format!("결과: {} · 남음 {remaining}", counts.iter().map(|(r, c)| format!("{r} {c}")).collect::<Vec<_>>().join(" · ")));
        self.log(&format!("저장: {} · {}", excel.as_ref().and_then(|p| p.file_name()).map_or("(엑셀 없음)".to_string(), |n| n.to_string_lossy().into_owned()), logpath.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
        Ok(RunResult { records, order, counts, stopped, remaining, excel, log: logpath.to_path_buf(), failures })
    }

    /// 기록을 상태 파일에 저장. 저장하지 못하면 그 도면을 오류로 바꾸고(끝난 것으로 치지 않음) 오류를 올린다.
    fn finish(&self, i: usize, n: usize, p: &Path, mut rec: Rec) -> Result<(), String> {
        let r = rel(&self.src, p);
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        set_file(&mut guard, &r, &rec);
        if let Err(e) = self.save_state(&guard) {
            if truthy(rec.get("결과 경로")) {
                // 결과는 이미 옮겼다 — 이 기록이 나중에 저장되면 다음 실행이 다시 검사만 하게
                let fpv = rec.get("결과 지문").cloned().unwrap_or(Value::Null);
                let again = if truthy(rec.get("다시 검사")) { rec["다시 검사"].clone() } else { rec.get("결과").cloned().unwrap_or(Value::Null) };
                rec.insert("배치 예정".into(), fpv);
                rec.insert("다시 검사".into(), again);
            }
            let msg = format!("상태 파일을 저장하지 못해 끝난 것으로 치지 않습니다({e}) — 처리 결과는 {}: {}", rstr(&rec, "결과"), rstr(&rec, "이유"));
            rec.insert("결과".into(), s(ERROR));
            rec.insert("이유".into(), s(&msg));
            set_file(&mut guard, &r, &rec);
            drop(guard);
            self.log(&format!("[{i}/{n}] {r}: {ERROR} — {msg}"));
            return Err(e);
        }
        self.done.fetch_add(1, Ordering::SeqCst);
        drop(guard);
        self.log(&format!("[{i}/{n}] {r}: {} — {} ({}초)", rstr(&rec, "결과"), rstr(&rec, "이유"), rec.get("걸린 시간").map(|v| v.to_string()).unwrap_or_default()));
        self.progress(n, &format!("{}/{n} {r}", self.done.load(Ordering::SeqCst)));
        Ok(())
    }

    // ---------- 도면 하나 ----------
    fn new_rec(&self, p: &Path, fpv: &Option<Value>, result: &str, reason: &str, extra: &Vals) -> Rec {
        let mut r = Map::new();
        r.insert("도면".into(), s(&rel(&self.src, p)));
        r.insert("결과".into(), s(result));
        r.insert("이유".into(), s(reason));
        for (k, v) in extra {
            r.insert(k.clone(), v.clone());
        }
        r.insert("걸린 시간".into(), Value::from(0));
        r.insert("원본 경로".into(), s(&p.to_string_lossy()));
        r.insert("결과 경로".into(), s(""));
        r.insert("원본 지문".into(), fpv.clone().unwrap_or(Value::Null));
        r.insert("결과 지문".into(), Value::Null);
        r
    }

    /// 작업 폴더에서 다 만든 made 를 결과 폴더의 같은 상대 위치로 옮기고 rec["결과 경로"] 를 채운다.
    /// 옮기기 전에 상태에 '배치 예정'(made 의 지문 — 옮겨도 크기·수정 시각은 그대로)을 적어, 옮긴 뒤 상태 확정이 끊겨도
    /// 다음 실행이 그 파일을 알아보게 한다. 못 적으면 옮기지 않는다. 같은 내용이 이미 있으면 그대로, 다른 파일이면 오류.
    fn place(&self, made: &Path, rec: &mut Rec) -> Result<(), String> {
        let dst = self.out.join(rstr(rec, "도면"));
        self.write_guard(&dst)?;
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| io_msg(&e))?;
        }
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let mut pending = rec.clone();
            pending.insert("결과 경로".into(), s(&dst.to_string_lossy()));
            pending.insert("배치 예정".into(), fp_val(made));
            set_file(&mut guard, rstr(rec, "도면"), &pending);
            if let Err(e) = self.save_state(&guard) {
                return Err(format!("상태 파일에 배치 예정을 적지 못해 결과를 옮기지 않았습니다({e})"));
            }
        }
        if dst.exists() {
            let same = dst.is_file() && fs::read(made).ok() == fs::read(&dst).ok();
            if !same {
                return Err(format!("결과 폴더에 같은 이름의 다른 파일이 있어 덮어쓰지 않습니다: {}", rstr(rec, "도면")));
            }
        } else {
            settings::retry_permission(|| fs::rename(made, &dst), None).map_err(|e| io_msg(&e))?;
        }
        rec.insert("결과 경로".into(), s(&dst.to_string_lossy()));
        Ok(())
    }

    /// 도면 하나. note = 다시 하는 까닭(오류 이유 앞에 붙임). 판정·변환·검사는 모두 작업 폴더의 복사본으로 한다.
    fn process_one(&self, i: usize, p: &Path, note: &str) -> Rec {
        let t0 = Instant::now();
        let mut extra: Vals = self.kind.columns().iter().map(|k| (k.to_string(), s(""))).collect();
        let fpv = fp(p);
        let res = (|| -> Result<Rec, String> {
            let work = self.r.join(format!("d{i:04}.dwg"));
            self.copy(p, &work)?;
            self.env.after_copy(p);
            if fp(p) != fpv {
                return Err("처리 중 원본이 바뀜 — 다시 실행하면 다시 처리".into());
            }
            let plan = self.kind.judge(self.env, &work)?;
            for k in self.kind.columns() {
                if let Some(v) = plan.vals.get(*k) {
                    extra.insert(k.to_string(), v.clone());
                }
            }
            let mut edited = plan.todo;
            let (mut made, code) = if edited { self.edit(i, &work)? } else { (work.clone(), 0) };
            let chk = self.kind.check(self.env, &made, &self.r, Some(&plan))?; // 그대로 복사하는 것도 검사
            if edited {
                for k in self.kind.columns() {
                    if let Some(v) = chk.vals.get(*k) {
                        extra.insert(k.to_string(), v.clone());
                    }
                }
                if chk.same && code == 0 {
                    // 콘솔이 바꾼 것이 없다(새 형식 도면) — 원본 복사본을 그대로 놓는다
                    made = work.clone();
                    edited = false;
                }
            }
            let mut human: Vec<String> = vec![];
            human.extend(chk.human.clone().filter(|x| !x.is_empty()));
            human.extend(chk.fixed.clone().filter(|x| !x.is_empty()));
            if code != 0 {
                human.push(format!("AutoCAD 콘솔이 비정상 종료했습니다(종료 코드 {code})"));
            }
            let ok = if edited { EDITED } else { PASS };
            let mut parts = vec![plan.why.clone(), chk.why.clone()];
            parts.extend(human.iter().cloned());
            let mut rec = self.new_rec(p, &fpv, if human.is_empty() { ok } else { HUMAN }, &parts.join("; "), &extra);
            if chk.human.as_deref().is_some_and(|x| !x.is_empty()) && chk.fixed.as_deref().is_none_or(str::is_empty) && code == 0 {
                rec.insert("다시 검사".into(), s(ok)); // 결과 상태 검사만 걸렸다 — 다음 실행에서 결과 파일을 다시 검사해 되면 이 결과로
            }
            self.place(&made, &mut rec)?;
            Ok(rec)
        })();
        let mut rec = match res {
            Ok(r) => r,
            Err(e) => self.new_rec(p, &fpv, ERROR, &if note.is_empty() { e } else { format!("{note}: {e}") }, &extra),
        };
        finish_times(&mut rec, t0);
        rec
    }

    /// 결과 폴더에 있는 지난 결과 파일을 다시 검사만 한다(변환·덮어쓰기 없음). 대상: '배치 예정'(그 파일의 지문)으로
    /// 남은 것 · 검사 때문에 '사람 확인 필요'였던 것. '다시 검사' = 검사가 되면 될 결과.
    fn recheck(&self, p: &Path, prev: &Rec) -> Rec {
        let t0 = Instant::now();
        let dst = self.out.join(rel(&self.src, p));
        let pending = prev.contains_key("배치 예정");
        let target = if truthy(prev.get("다시 검사")) { rstr(prev, "다시 검사").to_string() } else { rstr(prev, "결과").to_string() };
        let mut rec: Rec = prev.iter().filter(|(k, _)| k.as_str() != "배치 예정" && k.as_str() != "다시 검사").map(|(k, v)| (k.clone(), v.clone())).collect();
        if pending && fp(&dst) != prev.get("배치 예정").cloned() {
            rec.insert("결과".into(), s(ERROR));
            rec.insert("결과 경로".into(), s(""));
            rec.insert("이유".into(), s(&format!("결과 폴더에 같은 이름의 다른 파일이 있어 덮어쓰지 않습니다(지난 실행에 옮긴 파일과 다름): {}", rstr(&rec, "도면"))));
        } else {
            match self.kind.check(self.env, &dst, &self.r, None) {
                Err(e) => {
                    // 검사 못 함: 오류로 두되 다음 실행도 다시 검사만 하게
                    rec.insert("결과".into(), s(ERROR));
                    rec.insert("이유".into(), s(&format!("지난 결과 파일을 다시 검사하지 못했습니다({e})")));
                    rec.insert("배치 예정".into(), fp_val(&dst));
                    rec.insert("다시 검사".into(), s(&target));
                }
                Ok(chk) => {
                    let human = chk.human.clone().filter(|x| !x.is_empty());
                    if human.is_some() || (!pending && chk.unknown.is_some()) {
                        let why = if rstr(prev, "결과") == HUMAN { rstr(prev, "이유").to_string() } else { format!("{}; {}", rstr(prev, "이유"), human.unwrap_or_default()) };
                        rec.insert("결과".into(), s(HUMAN));
                        rec.insert("이유".into(), s(&why));
                        if target != HUMAN {
                            rec.insert("다시 검사".into(), s(&target));
                        }
                    } else {
                        rec.insert("결과".into(), s(&target));
                        rec.insert("이유".into(), s(&format!("{} → 다시 확인해 읽힘", rstr(prev, "이유"))));
                    }
                }
            }
        }
        finish_times(&mut rec, t0);
        rec
    }

    /// 작업용 복사본을 콘솔로 열어 같은 폴더에 <tag>_out.dwg 로 저장. 돌려주는 값: (결과 파일, 종료 코드).
    fn edit(&self, i: usize, work: &Path) -> Result<(PathBuf, i32), String> {
        let tag = format!("d{i:04}");
        let (res, scr, out_log) = (self.r.join(format!("{tag}_out.dwg")), self.r.join(format!("{tag}.scr")), self.r.join(format!("{tag}.txt")));
        self.write_guard(&scr)?;
        let lines = self.kind.script(res.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default().as_str());
        let (code, text) = acad::run_console(self.env, &self.console, work, &lines, &scr, self.timeout).map_err(|e| e.0)?;
        self.write_guard(&out_log)?;
        let mut f = OpenOptions::new().write(true).create_new(true).open(&out_log).map_err(|e| io_msg(&e))?;
        f.write_all(text.as_bytes()).map_err(|e| io_msg(&e))?;
        if !res.is_file() {
            let errs: Vec<String> = acad::console_errors(&text).into_iter().take(3).collect();
            let why = if errs.is_empty() { format!("콘솔 종료 코드 {code}") } else { errs.join(" / ") };
            return Err(format!("도면을 열거나 저장하지 못했습니다: {why}"));
        }
        Ok((res, code))
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Bool(true)) => true,
    }
}

fn set_file(st: &mut Map<String, Value>, rel: &str, rec: &Rec) {
    if let Some(Value::Object(files)) = st.get_mut("파일") {
        files.insert(rel.to_string(), Value::Object(rec.clone()));
    }
}

/// 걸린 시간(초, 소수 한 자리)·결과 지문을 채운다.
fn finish_times(rec: &mut Rec, t0: Instant) {
    let secs: f64 = format!("{:.1}", t0.elapsed().as_secs_f64()).parse().unwrap_or(0.0);
    rec.insert("걸린 시간".into(), serde_json::Number::from_f64(secs).map_or(Value::from(0), Value::Number));
    let fpv = if truthy(rec.get("결과 경로")) { fp_val(Path::new(rstr(rec, "결과 경로"))) } else { Value::Null };
    rec.insert("결과 지문".into(), fpv);
}

// ---------- 결과 엑셀 ----------

/// 엑셀에 못 넣는 제어 문자를 빼고 셀 한도로 자른다(openpyxl `ILLEGAL_CHARACTERS_RE` 와 같은 범위).
fn clean(v: &str) -> String {
    v.chars().filter(|c| !matches!(*c as u32, 0..=8 | 0x0b | 0x0c | 0x0e..=0x1f)).take(CELL_MAX).collect()
}

fn xerr(e: rust_xlsxwriter::XlsxError) -> String {
    e.to_string()
}

/// 시트 '결과'(도면마다 한 행) + '요약'(결과별 장수·남은 도면·작업 정보). 값으로 적는다(수식 아님).
pub fn write_excel(path: &Path, columns: &[&str], records: &Map<String, Value>, order: &[String], counts: &[(String, usize)], remaining: usize, info: &[(String, String)]) -> Result<PathBuf, String> {
    let mut wb = Workbook::new();
    let head = Format::new().set_bold();
    {
        let ws = wb.add_worksheet();
        ws.set_name("결과").map_err(xerr)?;
        let mut header: Vec<String> = vec!["도면".into(), "결과".into(), "이유".into()];
        header.extend(columns.iter().map(|c| c.to_string()));
        header.push("걸린 시간(초)".into());
        for (c, h) in header.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, clean(h), &head).map_err(xerr)?;
        }
        for (r, o) in order.iter().enumerate() {
            let rec = records.get(o).and_then(Value::as_object).cloned().unwrap_or_default();
            let fill = match rstr(&rec, "결과") {
                HUMAN => Some(Color::RGB(0xFFE699)),
                ERROR => Some(Color::RGB(0xF4B6B6)),
                _ => None,
            };
            let mut cells: Vec<Value> = vec![rec.get("도면").cloned().unwrap_or(s("")), rec.get("결과").cloned().unwrap_or(s("")), rec.get("이유").cloned().unwrap_or(s(""))];
            cells.extend(columns.iter().map(|k| rec.get(*k).cloned().unwrap_or(s(""))));
            cells.push(rec.get("걸린 시간").cloned().unwrap_or(Value::Null));
            for (c, v) in cells.iter().enumerate() {
                let mut fmt = Format::new().set_align(FormatAlign::Top);
                if c == 2 {
                    fmt = fmt.set_text_wrap();
                }
                if let Some(color) = fill {
                    fmt = fmt.set_background_color(color).set_border(FormatBorder::None);
                }
                let (row, col) = (r as u32 + 1, c as u16);
                match v {
                    Value::String(t) => ws.write_string_with_format(row, col, clean(t), &fmt).map_err(xerr)?,
                    Value::Number(n) => ws.write_number_with_format(row, col, n.as_f64().unwrap_or(0.0), &fmt).map_err(xerr)?,
                    _ => ws.write_blank(row, col, &fmt).map_err(xerr)?,
                };
            }
        }
        let widths: Vec<f64> = [40.0, 14.0, 60.0].into_iter().chain(std::iter::repeat_n(18.0, columns.len())).chain([12.0]).collect();
        for (c, w) in widths.iter().enumerate() {
            ws.set_column_width_pixels(c as u16, width_px(*w)).map_err(xerr)?;   // 파일 안 너비 값이 openpyxl 이 쓰는 값과 같게
        }
        ws.set_freeze_panes(1, 0).map_err(xerr)?;
    }
    {
        let sm = wb.add_worksheet();
        sm.set_name("요약").map_err(xerr)?;
        sm.write_string_with_format(0, 0, "항목", &head).map_err(xerr)?;
        sm.write_string_with_format(0, 1, "값", &head).map_err(xerr)?;
        let mut row = 1u32;
        let mut put = |a: &str, b: Value| -> Result<(), String> {
            sm.write_string(row, 0, clean(a)).map_err(xerr)?;
            match b {
                Value::String(t) => sm.write_string(row, 1, clean(&t)).map_err(xerr)?,
                Value::Number(n) => sm.write_number(row, 1, n.as_f64().unwrap_or(0.0)).map_err(xerr)?,
                _ => &mut *sm,
            };
            row += 1;
            Ok(())
        };
        for (k, v) in counts {
            put(k, Value::from(*v))?;
        }
        put("합계", Value::from(counts.iter().map(|(_, c)| *c).sum::<usize>()))?;
        put("남은 도면", Value::from(remaining))?;
        for (k, v) in info {
            put(k, s(v))?;
        }
        sm.set_column_width_pixels(0, width_px(16.0)).map_err(xerr)?;
        sm.set_column_width_pixels(1, width_px(60.0)).map_err(xerr)?;
    }
    wb.save(path).map_err(xerr)?;
    Ok(path.to_path_buf())
}
