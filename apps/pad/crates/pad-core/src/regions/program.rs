//! program 영역(design-plan 2.1·grammar.md §13) 저장 모양: 알려진 키 `source`(다줄 프로그램 글)·`name`(정의 머리: `y` 또는 `f(x)`) 만 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! `name` 키 `[사용자 2026-11-09]` — 프로그램 값을 어느 이름에 묶을지 문법(§13)이 정하지 않아 둔 자리.
//! 평가(P3-R1, 아래 `evaluate_program`·`call`): `name` 이 `f(x)` 꼴이면 프로그램은 함수(값 = `Function::Builtin("program:f")`, 부르면 `Environment::host_call`), 이름 하나거나 없으면 프로그램을 돌려 값을 낸다.
use super::RawSpec;
use crate::{Environment, Evaluation, Function, Value, evaluate, evaluate_expr, matrix, value::{ArrayItems, error}};
use num_complex::Complex64;
use pad_parse::{Expr, Kind, Name, Rhs, Source, Stmt, Target, deps, parse, program::{PStmt, Program, parse_program}};
use pad_units::UnitTable;
use std::{sync::Arc, time::{Duration, Instant}};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["source", "name"];

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

fn text(spec: &Spec, key: &str) -> Option<String> {
    serde_json::from_str::<String>(spec.get(key)?).ok()
}

/// `name` 이 정의하는 이름(`f(x)` 면 `f`). 읽지 못하면 없음.
pub fn defines(spec: &Spec) -> Vec<String> {
    let Some(head) = text(spec, "name") else { return Vec::new() };
    match parse(&format!("{head} := 0"), Kind::Statement) {
        Ok(parsed) => deps(&parsed, &|_| false).defines.iter().map(Name::to_string).collect(),
        Err(_) => Vec::new(),
    }
}

fn exprs<'a>(stmts: &'a [PStmt], out: &mut Vec<&'a Expr>, locals: &mut Vec<Name>) {
    let rhs = |r: &'a Rhs, out: &mut Vec<&'a Expr>| match r {
        Rhs::Expr(e) => out.push(e),
        Rhs::Range { start, next, end } => out.extend([Some(start), next.as_ref(), Some(end)].into_iter().flatten()),
    };
    for s in stmts {
        match s {
            PStmt::Local { name, index, expr } => {
                locals.push(name.clone());
                out.extend(index);
                out.push(expr);
            }
            PStmt::Eval(e) => out.push(e),
            PStmt::While { cond, body } => {
                out.push(cond);
                exprs(body, out, locals);
            }
            PStmt::Return(e) => out.extend(e),
            PStmt::If { branches, otherwise } => {
                for (c, b) in branches {
                    out.push(c);
                    exprs(b, out, locals);
                }
                exprs(otherwise.as_deref().unwrap_or_default(), out, locals);
            }
            PStmt::For { var, iter, body } => {
                locals.push(var.clone());
                rhs(iter, out);
                exprs(body, out, locals);
            }
            PStmt::Try { body, on_error } => {
                exprs(body, out, locals);
                exprs(on_error, out, locals);
            }
            PStmt::Break | PStmt::Continue => {}
        }
    }
}

/// 프로그램 안 식이 읽는 바깥 이름(처음 나온 순서). 프로그램 안 `←` 대상·`for` 변수·정의 머리의 매개변수는 지역이라 뺀다.
// shortcut: 지역을 줄 순서 없이 통째로 뺀다(지역 정의 앞에서 읽은 같은 이름의 바깥 값은 놓침), 정확한 범위 규칙은 R1 평가가 정한다.
pub fn reads(spec: &Spec) -> Vec<String> {
    let Some(Ok(program)) = text(spec, "source").map(|s| parse_program(&s)) else { return Vec::new() };
    let (mut found, mut locals) = (Vec::new(), Vec::new());
    exprs(&program.0, &mut found, &mut locals);
    let head = text(spec, "name").and_then(|h| parse(&h, Kind::Fragment).ok());
    if let Some(Source::Fragment(Expr::Call(_, args))) = &head {
        locals.extend(args.iter().filter_map(|a| if let Expr::Ident(n) = a { Some(n.clone()) } else { None }));
    }
    let units = pad_units::UnitTable::builtin();
    let mut out = Vec::new();
    for e in found {
        let d = deps(&Source::Fragment(e.clone()), &|n: &Name| units.is_unit(&n.to_string()));
        for n in d.uses.iter().chain(&d.calls).filter(|n| !locals.contains(n)) {
            if !out.contains(&n.to_string()) {
                out.push(n.to_string());
            }
        }
    }
    out
}

/// 프로그램 함수를 가리키는 `Function::Builtin` 이름 앞머리. 식별자에 `:` 가 없어 내장 함수와 겹치지 않는다.
pub const HOST_PREFIX: &str = "program:";

/// 프로그램 함수 호출이 겹칠 수 있는 깊이. 넘으면 오류 값(`call_depth`). `[AI 제안 2026-11-10, 사용자 "권장대로"]` — 호출 하나가 Rust 스택을 쓴다(디버그 빌드 실측 호출당 약 60~80 KB → 64 MiB 평가 스레드에서 약 40 MB 안쪽).
pub const MAX_PROGRAM_DEPTH: usize = 500;

/// 취소 확인 간격. design-plan 3.5 "패드 자체 루프는 약 1 ms 마다"(기존 `Environment::cancelled` 토큰).
const CANCEL_EVERY: Duration = Duration::from_millis(1);

// 초기값이 이미 const 인데도 clippy 1.99 가 경고해 모듈째 끈다(오탐).
#[allow(clippy::missing_const_for_thread_local)]
mod slot {
    use std::cell::Cell;
    thread_local!(pub(super) static DEPTH: Cell<usize> = const { Cell::new(0) });
}
use slot::DEPTH;

/// 호출 깊이 하나를 쥔다(패닉으로 풀려도 줄어든다).
struct Depth;

impl Depth {
    fn enter() -> Result<Self, Value> {
        DEPTH.with(|d| {
            if d.get() >= MAX_PROGRAM_DEPTH {
                return Err(error("call_depth", format!("프로그램 호출 깊이 상한 {MAX_PROGRAM_DEPTH}을 넘었습니다")));
            }
            d.set(d.get() + 1);
            Ok(Self)
        })
    }
}

impl Drop for Depth {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}

struct Compiled {
    program: Program,
    name: Option<Name>,
    /// 있으면 프로그램은 함수.
    params: Option<Vec<Name>>,
}

fn compile(spec: &Spec) -> Result<Compiled, Value> {
    let source = text(spec, "source").ok_or_else(|| error("unsupported", "프로그램 글(source)이 없습니다"))?;
    let program = parse_program(&source).map_err(|e| error("parse_error", e.to_string()))?;
    let head = text(spec, "name").filter(|h| !h.trim().is_empty());
    let (name, params) = match head.as_deref().map(|h| parse(&format!("{h} := 0"), Kind::Statement)) {
        None => (None, None),
        Some(Ok(Source::Statement(Stmt::Def { target: Target::Name(n), .. }))) => (Some(n), None),
        Some(Ok(Source::Statement(Stmt::Def { target: Target::Func(n, p), .. }))) => (Some(n), Some(p)),
        Some(_) => return Err(error("parse_error", format!("프로그램 이름 \"{}\" 을 읽을 수 없습니다", head.unwrap_or_default()))),
    };
    Ok(Compiled { program, name, params })
}

struct Shared<'a> {
    c: &'a Compiled,
    base: &'a dyn Environment,
    units: &'a UnitTable,
}

/// 식 하나를 평가하는 환경: 지역 → (함수면) 자기 이름 → 바깥 환경. 호출자의 지역은 새지 않는다.
struct ProgEnv<'a> {
    s: &'a Shared<'a>,
    locals: &'a [(Name, Value)],
}

impl Environment for ProgEnv<'_> {
    fn cancelled(&self) -> bool {
        self.s.base.cancelled()
    }

    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.s.base.selector()
    }

    fn lookup(&self, name: &Name) -> Option<Value> {
        let own = || {
            let c = self.s.c;
            (c.params.is_some() && c.name.as_ref() == Some(name)).then(|| Value::Function(Function::Builtin(format!("{HOST_PREFIX}{name}"))))
        };
        self.locals.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.clone()).or_else(own).or_else(|| self.s.base.lookup(name))
    }

    fn host_call(&self, name: &str, args: &[Value]) -> Option<Value> {
        match &self.s.c.name {
            Some(own) if self.s.c.params.is_some() && name.strip_prefix(HOST_PREFIX) == Some(own.to_string().as_str()) => Some(run_call(self.s, args)),
            _ => self.s.base.host_call(name, args),
        }
    }

    fn function(&self, name: &Name) -> Option<Arc<crate::UserFunction>> {
        self.s.base.function(name)
    }
}

enum Flow {
    Next,
    Break,
    Continue,
    Return(Option<Value>),
}

type Res<T> = Result<T, Value>;

fn cancelled() -> Value {
    error("cancelled", "계산이 취소되었습니다")
}

struct Run<'a> {
    s: &'a Shared<'a>,
    locals: Vec<(Name, Value)>,
    /// 마지막으로 평가한 식·지역 정의의 값(`return` 없이 끝난 프로그램의 값).
    last: Option<Value>,
    since: Instant,
}

impl Run<'_> {
    fn eval(&self, e: &Expr) -> Res<Value> {
        let v = evaluate_expr(e, &ProgEnv { s: self.s, locals: &self.locals }, self.s.units);
        if v.is_error() { Err(v) } else { Ok(v) }
    }

    fn truth(&self, e: &Expr) -> Res<bool> {
        self.eval(e)?.truth()
    }

    /// 1 ms 가 지났을 때만 취소 토큰을 본다.
    fn tick(&mut self) -> Res<()> {
        if self.since.elapsed() >= CANCEL_EVERY {
            self.since = Instant::now();
            if self.s.base.cancelled() {
                return Err(cancelled());
            }
        }
        Ok(())
    }

    fn set(&mut self, name: &Name, value: Value) {
        match self.locals.iter_mut().find(|(k, _)| k == name) {
            Some(slot) => slot.1 = value,
            None => self.locals.push((name.clone(), value)),
        }
    }

    /// `v[i] ← x`·`M[i, j] ← x`. 지역에 없으면 바깥 값의 사본을 지역으로 만든다. 범위 밖 첨자는 오류(자동 늘리기 없음).
    // shortcut: 원소 대입은 기존 칸만 바꾼다(Mathcad 처럼 늘리지 않음), 늘리기가 필요하면 R1 다듬기에서.
    fn set_item(&mut self, name: &Name, index: &[Expr], value: Value) -> Res<()> {
        let idx = index.iter().map(|e| self.eval(e)).collect::<Res<Vec<_>>>()?;
        let origin = match parse("ORIGIN", Kind::Fragment) {
            Ok(Source::Fragment(e)) => self.eval(&e)?.real_number()?,
            _ => 0.0,
        };
        let pos = self.locals.iter().position(|(k, _)| k == name);
        let mut target = match pos {
            Some(p) => std::mem::replace(&mut self.locals[p].1, Value::Bool(false)),
            None => ProgEnv { s: self.s, locals: &self.locals }
                .lookup(name)
                .ok_or_else(|| error("undefined_name", format!("첨자 대입 대상 '{name}' 이 정의되지 않았습니다")))?,
        };
        let done = put(&mut target, &idx, origin, value);
        match pos {
            Some(p) => self.locals[p].1 = target,
            None if done.is_ok() => self.locals.push((name.clone(), target)),
            None => {}
        }
        done
    }

    fn block(&mut self, stmts: &[PStmt]) -> Res<Flow> {
        for st in stmts {
            match self.stmt(st)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn stmt(&mut self, st: &PStmt) -> Res<Flow> {
        self.tick()?;
        match st {
            PStmt::Local { name, index, expr } => {
                let v = self.eval(expr)?;
                if index.is_empty() {
                    self.set(name, v.clone());
                } else {
                    self.set_item(name, index, v.clone())?;
                }
                self.last = Some(v);
            }
            PStmt::Eval(e) => self.last = Some(self.eval(e)?),
            PStmt::If { branches, otherwise } => {
                for (cond, body) in branches {
                    if self.truth(cond)? {
                        return self.block(body);
                    }
                }
                if let Some(body) = otherwise {
                    return self.block(body);
                }
            }
            PStmt::While { cond, body } => loop {
                self.tick()?;
                if !self.truth(cond)? {
                    break;
                }
                match self.block(body)? {
                    Flow::Break => break,
                    ret @ Flow::Return(_) => return Ok(ret),
                    Flow::Next | Flow::Continue => {}
                }
            },
            PStmt::For { var, iter, body } => {
                let source = Source::Statement(Stmt::Def { target: Target::Name(var.clone()), rhs: iter.clone(), show: None });
                let seq = evaluate(&source, &ProgEnv { s: self.s, locals: &self.locals }, self.s.units).value;
                if seq.is_error() {
                    return Err(seq);
                }
                for k in 0u64.. {
                    self.tick()?;
                    let Some(item) = item_at(&seq, k)? else { break };
                    self.set(var, item);
                    match self.block(body)? {
                        Flow::Break => break,
                        ret @ Flow::Return(_) => return Ok(ret),
                        Flow::Next | Flow::Continue => {}
                    }
                }
            }
            // 취소는 잡히지 않는다. 본문에서 이미 바뀐 지역은 되돌리지 않는다.
            PStmt::Try { body, on_error } => match self.block(body) {
                Err(e) if !matches!(&e, Value::Error { code, .. } if code == "cancelled") => return self.block(on_error),
                done => return done,
            },
            PStmt::Break => return Ok(Flow::Break),
            PStmt::Continue => return Ok(Flow::Continue),
            PStmt::Return(e) => return Ok(Flow::Return(e.as_ref().map(|e| self.eval(e)).transpose()?)),
        }
        Ok(Flow::Next)
    }
}

/// `for` 가 도는 차례 `k` 번째 원소. 범위는 숫자, 벡터·행렬은 원소(행 우선), 배열은 항목. 끝이면 None.
fn item_at(seq: &Value, k: u64) -> Res<Option<Value>> {
    Ok(match seq {
        Value::Range(r) => r.at(k)?.map(Value::number),
        Value::Matrix { data, meta, .. } => data.get(k as usize).map(|z| crate::value::numeric(*z, meta.clone())),
        Value::Array { items, .. } => items.get(k as usize).cloned(),
        _ => return Err(error("type_error", "`for` 반복 대상은 범위·벡터·행렬·배열이어야 합니다")),
    })
}

fn put(target: &mut Value, idx: &[Value], origin: f64, value: Value) -> Res<()> {
    value.ready()?;
    let (rows, cols, len) = match &*target {
        Value::Matrix { rows, cols, data, .. } => (*rows, *cols, data.len()),
        Value::Array { rows, cols, items } => (*rows, *cols, items.len()),
        _ => return Err(error("type_error", "행렬 또는 배열에만 첨자를 쓸 수 있습니다")),
    };
    if rows.checked_mul(cols) != Some(len) {
        return Err(error("shape_error", "배열 크기와 원소 수가 다릅니다"));
    }
    let at = match idx {
        [i] if rows == 1 || cols == 1 => matrix::integer_index(i, origin, rows.max(cols))?,
        [r, c] => matrix::integer_index(r, origin, rows)? * cols + matrix::integer_index(c, origin, cols)?,
        _ => return Err(error("index_error", "벡터 첨자는 하나, 행렬 첨자는 둘이어야 합니다")),
    };
    match target {
        Value::Matrix { data, meta, .. } => {
            let (z, m) = match value {
                Value::Quantity { v, meta, .. } => (Complex64::new(v, 0.0), meta),
                Value::Complex { v, meta, .. } => (v, meta),
                _ => return Err(error("type_error", "행렬 원소는 수치여야 합니다")),
            };
            if &m != meta {
                return Err(error("unit_mismatch", "행렬 원소의 단위가 행렬과 다릅니다"));
            }
            if let Some(slot) = Arc::make_mut(data).get_mut(at) {
                *slot = z;
            }
        }
        Value::Array { items, .. } => {
            let mut all = items.to_vec();
            if let Some(slot) = all.get_mut(at) {
                *slot = value;
            }
            *items = ArrayItems::from(all);
        }
        _ => {}
    }
    Ok(())
}

fn run_body(s: &Shared<'_>, locals: Vec<(Name, Value)>) -> Value {
    let _depth = match Depth::enter() {
        Ok(d) => d,
        Err(e) => return e,
    };
    if s.base.cancelled() {
        return cancelled();
    }
    let mut run = Run { s, locals, last: None, since: Instant::now() };
    match run.block(&s.c.program.0) {
        Ok(Flow::Return(Some(v))) => v,
        Ok(_) => run.last.unwrap_or_else(|| error("empty_program", "프로그램이 값을 내지 않았습니다")),
        Err(e) => e,
    }
}

fn run_call(s: &Shared<'_>, args: &[Value]) -> Value {
    let Some(params) = &s.c.params else { return error("type_error", "이 프로그램은 함수가 아닙니다") };
    if let Some(e) = args.iter().find(|v| v.is_error()) {
        return e.clone();
    }
    if args.len() != params.len() {
        return error("arity_error", "프로그램 함수의 인자 수가 다릅니다");
    }
    if params.iter().enumerate().any(|(i, p)| params[..i].contains(p)) {
        return error("invalid_function", "함수 매개변수 이름이 중복됩니다");
    }
    run_body(s, params.iter().cloned().zip(args.iter().cloned()).collect())
}

/// 프로그램 영역을 평가한다. 머리 `f(x)` 는 함수 값(`Function::Builtin("program:f")`)을, 그 밖에는 프로그램을 돌린 값을 낸다 —
/// `return` 값, 없으면 마지막으로 평가한 식·지역 정의의 값. 줄의 오류 값은 `try` 가 없으면 프로그램의 값이 된다.
/// 함수 값을 다른 영역에서 부르려면 그 영역 환경의 `Environment::host_call` 이 [`call`] 로 이어야 한다.
pub fn evaluate_program(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    let c = match compile(spec) {
        Ok(c) => c,
        Err(e) => return e.into(),
    };
    match (&c.name, &c.params) {
        (Some(name), Some(_)) => Value::Function(Function::Builtin(format!("{HOST_PREFIX}{name}"))).into(),
        _ => run_body(&Shared { c: &c, base: env, units }, Vec::new()).into(),
    }
}

/// 머리가 `f(x)` 꼴인 프로그램을 인수 값으로 부른다(다른 영역의 호출 연결용, 부를 때마다 글을 다시 읽는다).
pub fn call(spec: &Spec, args: &[Value], env: &dyn Environment, units: &UnitTable) -> Value {
    match compile(spec) {
        Ok(c) => run_call(&Shared { c: &c, base: env, units }, args),
        Err(e) => e,
    }
}
