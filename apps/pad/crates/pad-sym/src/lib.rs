//! 패드 기호 계산 보조(`py-sympy`, design-plan 1.3·4절, docs/symbolic-keywords.md) 클라이언트.
//!
//! 흐름: 패드 AST → [`encode_expr`](차원 검사·SI 정규화·꼬리표) → s-식 요청 → `Service`(캐시 → 보조 프로세스) → 응답 s-식 →
//! [`decode_expr`](패드 AST 로 재파싱) + 결과 차원. 시간 초과(기본 10 s)는 프로세스 트리를 끄고 다음 요청 때 다시 띄운다.
//! 보조 프로세스는 처음 필요할 때 띄운다(design-plan 1.1). 영역·문서 연결은 W5-6 S6 몫이다.
mod decode;
mod display;
mod encode;
mod link;
mod userfunc;

pub use display::{StatementView, result_latex, statement_view};
pub use encode::Scope;
pub use userfunc::{Call as UserCall, CallError as UserCallError, MAX_REPLY_BYTES, UserFuncConfig, UserFuncService};
pub use pad_units::{Dim, Meta};

use encode::ratio_of;
use link::{Link, flag};
use pad_parse::ast::Expr;
use pad_units::exponent;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// AST → (s-식, 차원). 차원이 안 맞거나 못 다루는 노드면 `Err(이유)`.
pub fn encode_expr(e: &Expr, scope: &Scope) -> Result<(Value, Meta), String> {
    encode::encode(e, scope).map(|x| (x.node, x.meta))
}

#[derive(Debug)]
pub enum Error {
    Io(String),
    Protocol(String),
    /// 파이썬이 요청 한 줄을 `protocol_error` 로 거절(우리 쪽 요청 모양 결함).
    Rejected(String),
    Timeout,
    Cancelled,
    Closed,
    /// 보조가 `init` 에 제대로 답하지 않음(명령 목록에 `sym` 없음 등).
    NotReady(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(m) => write!(f, "기호 보조 입출력 오류: {m}"),
            Self::Protocol(m) => write!(f, "기호 보조 응답 오류: {m}"),
            Self::Rejected(m) => write!(f, "기호 보조가 요청을 거절함: {m}"),
            Self::Timeout => write!(f, "기호 계산 시간 초과"),
            Self::Cancelled => write!(f, "기호 계산 취소됨"),
            Self::Closed => write!(f, "기호 보조 세션이 끝남"),
            Self::NotReady(m) => write!(f, "기호 보조가 준비되지 않음: {m}"),
        }
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// 보조 위치·한도.
#[derive(Clone, Debug)]
pub struct Config {
    pub python: PathBuf,
    pub script: PathBuf,
    /// 요청 한 건의 시간 초과. 기본 10 s `[사용자 2026-11-03]`(design-plan 4절).
    pub timeout: Duration,
    /// 메모리 LRU 건수. 2,000 `[사용자 2026-11-08 Q-L ① 권장안, note-0371]`.
    pub cache_capacity: usize,
}

impl Config {
    /// 설치본 `sympy-runtime/`(scripts/build_sympy_runtime.py 산출: `python.exe` + `py/sympy_sidecar.py`).
    pub fn from_runtime(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        Self {
            python: dir.join("python.exe"),
            script: dir.join("py").join("sympy_sidecar.py"),
            timeout: Duration::from_secs(10),
            cache_capacity: 2000,
        }
    }
}

/// `limit` 의 방향 등 AST 로 쓸 수 없는 인수까지 담는 인수.
#[derive(Clone, Debug)]
pub enum Arg {
    Expr(Expr),
    /// `"+"`·`"-"`·`"+-"`.
    Dir(String),
}

/// 기호 요청 하나(정의서 1.1: `op`, `expr`, `vars`, `assume`, `mods`, `args`, `precision`).
#[derive(Clone, Debug)]
pub struct Query {
    pub op: String,
    pub expr: Expr,
    pub vars: Vec<String>,
    pub args: Vec<Arg>,
    pub mods: Vec<String>,
    pub assume: BTreeMap<String, Vec<String>>,
    pub precision: Option<u32>,
    /// 이 요청만의 시간 초과(없으면 `Config::timeout`).
    pub timeout: Option<Duration>,
}

impl Query {
    pub fn new(op: &str, expr: Expr) -> Self {
        Self {
            op: op.into(),
            expr,
            vars: vec![],
            args: vec![],
            mods: vec![],
            assume: BTreeMap::new(),
            precision: None,
            timeout: None,
        }
    }
}

/// `sym_result.kind`(정의서 1.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Expr,
    Solutions,
    NoSolution,
    Partial,
    Unsupported,
    Timeout,
    Cancelled,
    Error,
}

#[derive(Clone, Debug)]
pub struct Answer {
    pub kind: Kind,
    /// 응답 s-식 원본(수치로 못 읽는 노드도 여기엔 남는다).
    pub value: Option<Value>,
    /// 재파싱한 패드 AST. 못 읽으면 `None`(이유는 `note`).
    pub expr: Option<Expr>,
    /// 결과의 차원(`value` 가 있는 종류만 뜻이 있다).
    pub dim: Dim,
    pub note: Option<String>,
    pub latex: Option<String>,
    /// 캐시에서 온 답.
    pub cached: bool,
}

impl Answer {
    fn bare(kind: Kind, note: impl Into<String>) -> Self {
        Self { kind, value: None, expr: None, dim: Dim::default(), note: Some(note.into()), latex: None, cached: false }
    }
}

/// 시간 초과 문구(design-plan 4절).
pub const TIMEOUT_NOTE: &str = "시간 초과 — 가정(assume)을 더하거나 수치로 바꾸세요";

/// 단순 LRU. shortcut: 가득 찬 뒤 넣을 때 가장 오래된 것을 O(n) 으로 찾는다 — 상한 2,000 건이고 기호 계산 한 건이 ms 단위라 충분, 수만 건으로 키우면 연결 리스트로.
struct Lru {
    cap: usize,
    tick: u64,
    map: HashMap<String, (Answer, u64)>,
}

impl Lru {
    fn get(&mut self, key: &str) -> Option<Answer> {
        self.tick += 1;
        let tick = self.tick;
        self.map.get_mut(key).map(|(a, t)| {
            *t = tick;
            a.clone()
        })
    }

    fn put(&mut self, key: String, answer: Answer) {
        if self.cap == 0 {
            return;
        }
        self.tick += 1;
        if self.map.len() >= self.cap
            && !self.map.contains_key(&key)
            && let Some(oldest) = self.map.iter().min_by_key(|(_, (_, t))| *t).map(|(k, _)| k.clone())
        {
            self.map.remove(&oldest);
        }
        self.map.insert(key, (answer, self.tick));
    }
}

pub struct Service {
    cfg: Config,
    link: Option<Link>,
    next_no: u64,
    version: Option<String>,
    cache: Lru,
    cancel: Arc<AtomicBool>,
    spawns: u32,
}

/// init(파이썬 시작 + SymPy 가져오기) 여유 [사용자 2026-11-09] — 백신 첫 검사·부하 중에도 넘지 않게 넉넉히.
const INIT_TIMEOUT: Duration = Duration::from_secs(60);

/// 보내기 전에 끝낸 준비물: 요청 본문(번호 없음), 결과 차원.
struct Prepared {
    body: Map<String, Value>,
    dim: Dim,
}

impl Service {
    pub fn new(cfg: Config) -> Self {
        let cap = cfg.cache_capacity;
        Self {
            cfg,
            link: None,
            next_no: 1,
            version: None,
            cache: Lru { cap, tick: 0, map: HashMap::new() },
            cancel: flag(),
            spawns: 0,
        }
    }

    /// 앱의 '계산 중지'가 켜는 깃발. 켜면 진행 중 요청은 프로세스를 끄고 `Cancelled` 로 끝난다(깃발은 그때 내려간다).
    pub fn cancel_handle(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// 지금 떠 있는 보조의 PID.
    pub fn pid(&self) -> Option<u32> {
        self.link.as_ref().map(Link::pid)
    }

    /// 보조를 띄운 횟수(재시작 포함).
    pub fn spawns(&self) -> u32 {
        self.spawns
    }

    /// 보조가 알린 SymPy 판(`init` 응답). 아직 띄운 적이 없으면 None.
    pub fn sympy_version(&self) -> Option<&str> {
        self.version.as_deref()
    }

    /// 캐시에 든 답의 수(시험 전용).
    #[doc(hidden)]
    pub fn cache_len(&self) -> usize {
        self.cache.map.len()
    }

    pub fn shutdown(&mut self) {
        self.link = None;
    }

    /// 요청 하나. 입력 오류(차원 등)는 `Ok(Answer{kind: Error})` — SymPy 에 가지 않는다. 보조가 죽거나 모양이 틀린 것은 `Err`.
    pub fn run(&mut self, q: &Query, scope: &Scope) -> Result<Answer, Error> {
        let prep = match prepare(q, scope) {
            Ok(p) => p,
            Err(note) => return Ok(Answer::bare(Kind::Error, note)),
        };
        let key = self.key(&prep.body);
        if let Some(mut hit) = self.cache.get(&key) {
            hit.cached = true;
            return Ok(hit);
        }
        let timeout = q.timeout.unwrap_or(self.cfg.timeout);
        let mut retried = false;
        let reply = loop {
            match self.exchange(&prep.body, timeout) {
                // 쉬는 동안 보조가 죽었을 수 있다 — 한 번만 다시 띄워 본다.
                Err(Error::Closed | Error::Io(_)) if !retried => retried = true,
                other => break other,
            }
        };
        match reply {
            Err(Error::Timeout) => Ok(Answer::bare(Kind::Timeout, TIMEOUT_NOTE)),
            Err(Error::Cancelled) => {
                self.cancel.store(false, Ordering::SeqCst);
                Ok(Answer::bare(Kind::Cancelled, "계산이 취소되었습니다"))
            }
            Err(e) => Err(e),
            Ok(reply) => {
                let answer = finish(&reply, prep.dim)?;
                // 처음 요청이라 버전을 몰랐을 때의 키와 달라질 수 있어 다시 만든다.
                let key = self.key(&prep.body);
                self.cache.put(key, answer.clone());
                Ok(answer)
            }
        }
    }

    /// 대기열 처리. 시간 초과가 나면 남은 요청은 `Cancelled`(design-plan 4절 '큐의 다른 요청은 cancelled').
    #[doc(hidden)] // 시험 전용 — 제품 코드는 안 부른다.
    pub fn run_all(&mut self, qs: &[Query], scope: &Scope) -> Vec<Result<Answer, Error>> {
        let mut dead = false;
        qs.iter()
            .map(|q| {
                if dead {
                    return Ok(Answer::bare(Kind::Cancelled, "앞 요청의 시간 초과로 취소되었습니다"));
                }
                let r = self.run(q, scope);
                dead = matches!(&r, Ok(a) if a.kind == Kind::Timeout);
                r
            })
            .collect()
    }

    /// 캐시 키 = sha256(op, 정규 AST, assume, precision, SymPy 판, + mods·args)(design-plan 4절, 정의서 11절).
    fn key(&self, body: &Map<String, Value>) -> String {
        let mut h = Sha256::new();
        h.update(Value::Object(body.clone()).to_string().as_bytes());
        h.update(self.version.as_deref().unwrap_or("").as_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    fn number(&mut self) -> u64 {
        self.next_no += 1;
        self.next_no
    }

    fn ensure_link(&mut self) -> Result<&mut Link, Error> {
        if self.link.is_none() {
            let mut link = Link::spawn(&self.cfg.python, &self.cfg.script, u64::MAX, false)?;
            self.spawns += 1;
            let no = self.number();
            let ready = link
                .request(&json!({"type": "init", "request_id": no}), "ready", INIT_TIMEOUT, &self.cancel)
                .map_err(|e| match e {
                    Error::Timeout => Error::NotReady("init 시간 초과".into()),
                    other => other,
                })?;
            if !ready["commands"].as_array().is_some_and(|c| c.iter().any(|x| x == "sym")) {
                return Err(Error::NotReady("보조가 sym 명령을 받지 않음".into()));
            }
            self.version = ready["diagnostics"]["sympy"].as_str().map(str::to_string);
            self.link = Some(link);
        }
        self.link.as_mut().ok_or(Error::Closed)
    }

    fn exchange(&mut self, body: &Map<String, Value>, timeout: Duration) -> Result<Value, Error> {
        let no = self.number();
        let cancel = self.cancel.clone();
        let mut req = body.clone();
        req.insert("type".into(), json!("sym"));
        req.insert("id".into(), json!(no));
        req.insert("request_id".into(), json!(no));
        req.insert("timeout_ms".into(), json!(u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX).max(1)));
        let link = self.ensure_link()?;
        let result = link.request(&Value::Object(req), "sym_result", timeout, &cancel);
        if matches!(&result, Err(e) if !matches!(e, Error::Rejected(_))) {
            self.link = None; // request 가 이미 프로세스 트리를 끈 뒤 — 다음 요청이 새로 띄운다
        }
        result
    }
}

fn finish(reply: &Value, dim: Dim) -> Result<Answer, Error> {
    let kind = match reply["kind"].as_str() {
        Some("expr") => Kind::Expr,
        Some("solutions") => Kind::Solutions,
        Some("no_solution") => Kind::NoSolution,
        Some("partial") => Kind::Partial,
        Some("unsupported") => Kind::Unsupported,
        Some("error") => Kind::Error,
        // 파이썬이 `timeout`·`cancelled` 를 직접 말하지는 않는다(Rust 가 프로세스를 끈다).
        other => return Err(Error::Protocol(format!("모르는 kind: {other:?}"))),
    };
    let value = reply.get("expr").filter(|v| !v.is_null()).cloned();
    let mut note = reply["note"].as_str().map(str::to_string);
    let expr = match &value {
        Some(v) => match decode::decode(v) {
            Ok(e) => Some(e),
            Err(why) => {
                note.get_or_insert(why);
                None
            }
        },
        None => None,
    };
    Ok(Answer { kind, value, expr, dim, note, latex: reply["latex"].as_str().map(str::to_string), cached: false })
}

/// 식 인수의 (차원, 수 리터럴이면 그 값). 방향 인수는 `None`.
type ArgDim = Option<(Dim, Option<pad_units::Ratio<i32>>)>;

/// 요청 본문을 만들고 차원을 검사해 결과 차원을 정한다.
fn prepare(q: &Query, sc: &Scope) -> Result<Prepared, String> {
    let (expr, meta) = encode::encode(&q.expr, sc).map(|x| (x.node, x.meta))?;
    let mut args = Vec::new();
    let mut arg_dims = Vec::new();
    for a in &q.args {
        match a {
            Arg::Expr(e) => {
                let x = encode::encode(e, sc)?;
                arg_dims.push(Some((x.meta.dim.clone(), ratio_of(e))));
                args.push(x.node);
            }
            Arg::Dir(d) => {
                arg_dims.push(None);
                args.push(json!(["Dir", d]));
            }
        }
    }
    for v in &q.vars {
        if !encode::is_identifier(v) {
            return Err(format!("변수 이름을 쓸 수 없음: {v}"));
        }
    }
    let dim = result_dim(q, &meta.dim, sc, &arg_dims)?;
    let mut body = Map::new();
    body.insert("op".into(), json!(q.op));
    body.insert("expr".into(), expr);
    body.insert("vars".into(), json!(q.vars));
    if !args.is_empty() {
        body.insert("args".into(), Value::Array(args));
    }
    if !q.mods.is_empty() {
        body.insert("mods".into(), json!(q.mods));
    }
    if !q.assume.is_empty() {
        body.insert("assume".into(), json!(q.assume));
    }
    if let Some(p) = q.precision {
        body.insert("precision".into(), json!(p));
    }
    Ok(Prepared { body, dim })
}

/// 키워드가 차원을 어떻게 바꾸는지(정의서 8절). 모르는 조합은 오류로 막는다 — 틀린 단위를 붙여 돌려주는 것보다 낫다.
/// shortcut: 아래 표의 키워드만 단위 있는 식을 받는다. 나머지(series·coeffs·변환 등)는 무차원일 때만 — 키워드마다 차원 규칙이 정해지면 넓힌다.
fn result_dim(q: &Query, input: &Dim, sc: &Scope, args: &[ArgDim]) -> Result<Dim, String> {
    let var_dim = |v: &String| sc.symbols.get(v).cloned().unwrap_or_default();
    let ops = |m: Result<Dim, pad_units::UnitError>| m.map_err(|e| format!("단위 오류: {e}"));
    match q.op.as_str() {
        "simplify" | "expand" | "factor" | "collect" | "combine" | "parfrac" | "substitute" | "assume" | "rewrite" | "fully"
        | "float" | "rectangular" | "limit" => Ok(input.clone()),
        "solve" | "dsolve" => {
            let first = q.vars.first().map(var_dim).ok_or("풀 변수가 필요합니다")?;
            if q.vars.iter().any(|v| var_dim(v) != first) {
                return Err("차원이 다른 변수를 함께 풀 수 없습니다".into());
            }
            Ok(first)
        }
        "diff" => {
            let v = q.vars.first().ok_or("미분 변수가 필요합니다")?;
            // args[0] = 차수(정수 리터럴)이면 같은 변수를 그만큼, 아니면 vars 에 적힌 변수 각각을 한 번씩.
            let times = match args.first() {
                Some(Some((_, Some(r)))) if *r.denom() == 1 && *r.numer() > 0 => Some(*r.numer()),
                Some(_) => return Err("미분 차수는 양의 정수 리터럴이어야 합니다".into()),
                None => None,
            };
            let mut out = input.clone();
            match times {
                Some(n) => out = ops(out.checked_div(&ops(var_dim(v).checked_pow(exponent(n, 1).map_err(|e| e.to_string())?))?))?,
                None => {
                    for v in &q.vars {
                        out = ops(out.checked_div(&var_dim(v)))?;
                    }
                }
            }
            Ok(out)
        }
        "integrate" => {
            let v = var_dim(q.vars.first().ok_or("적분 변수가 필요합니다")?);
            if args.iter().flatten().any(|(d, _)| *d != v) {
                return Err("적분 구간의 차원이 적분 변수와 다릅니다".into());
            }
            ops(input.checked_mul(&v))
        }
        other => {
            let all_plain = input.is_dimensionless()
                && q.vars.iter().all(|v| var_dim(v).is_dimensionless())
                && args.iter().flatten().all(|(d, _)| d.is_dimensionless());
            if all_plain { Ok(Dim::default()) } else { Err(format!("`{other}` 는 단위가 있는 식을 아직 받지 않습니다")) }
        }
    }
}

/// 결과 s-식 → 패드 AST. 수치로 이어 쓸 수 없는 노드(`Piecewise`·집합 등)는 `Err(이유)`.
pub fn decode_expr(v: &Value) -> Result<Expr, String> {
    decode::decode(v)
}
