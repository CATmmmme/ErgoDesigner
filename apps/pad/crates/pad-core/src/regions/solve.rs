//! solve 영역(design-plan 2.1) 저장 모양: 알려진 키 `source`(결과 식 `find(x, y)`·`sol := minimize(f, x)` 등)·`section`(연결할 solve 구역 id, 없으면 이 영역이 든 구역)만 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! 표기 `[사용자 2026-11-09]`(Q-S ①, note-0371): solve 구역 안 수식의 등호 제약은 불 등호 `==`(grammar.md §2 "Mathcad 의 굵은 등호")·`<`·`<=`·`>`·`>=` 이고 끝 영역의 풀이 함수 호출이 결과다. `section` 키는 `[사용자 2026-11-09]`.
//! 이름 추출은 수식 영역과 같은 계약이다.
//!
//! 평가(P3-R2, [`evaluate_solve`]·[`call`]): 구역 안 수식 글(`lines`, 위에서 아래)과 이 영역의 `source` 를 받아 푼다.
//! - 구역 줄: `이름 := 식` 은 가정값(위 줄·바깥 정의를 읽음), `f(x) := …` 는 구역 안 함수, 관계식(`==` `<` `<=` `>` `>=`, `and` 로 이은 것 포함)은 제약.
//! - 결과 식(머리 `F(a, b) := …` 이면 매개변수화 — 값은 함수 `program:solve:F`, 부르면 [`call`]):
//!   `find(x, …)`·`minerr(x, …)` 는 제약을 만족하는 변수 값(변수가 둘 이상이면 같은 단위일 때 열벡터, 아니면 배열),
//!   `minimize(f, x, …)`·`maximize(f, x, …)` 는 목적함수 `f`(함수 이름이거나 변수가 든 식)를 최소·최대로 하는 변수 값,
//!   `odesolve(t, tf[, 점 수])` 는 구역의 `y′(t) == …`·`y(0) == …`(미분 표기는 이름 뒤 `′`) 연립 상미분방정식의 표 — 필드 `t`·함수 이름마다 열벡터를 가진 레코드. DoPri5 로 못 풀면(`NoConvergence`·`Singular`, 강성) Radau5 로 다시 푼다 [AI 제안 2026-11-20].
//! - 단위 무차원화: 변수는 가정값 크기로, 제약 잔차는 가정값에서의 양변 크기로, 목적함수는 가정값에서의 크기로 나눈 무차원 수를 풀이기에 넘기고 SI 값으로 되돌린다.
//! - 미수렴은 값이 아니라 오류(`no_convergence`)이고 `minerr` 만 수렴 못 해도 `Partial` 값을 돌려준다(design-plan 3.4).
//! - 허용오차·반복 상한은 pad-num `optim::Options::default()`(`[사용자 2026-11-09]` tol 1e-8·ctol 1e-8·200회)를 쓴다 — 문서 TOL·CTOL 로 바꾸는 연결은 아직 없다(note-0374). 다른 값은 [`evaluate_solve_with`].
use super::RawSpec;
use crate::builtin::ode::{Remote, offload, stiff_state_limit};
use crate::document::{RegionBody, Section};
use crate::{Environment, Evaluation, Function, UserFunction, Value, evaluate_expr, value::{ArrayItems, MAX_ELEMENTS, Validity, error, resource_limit, unit_error}};
use indexmap::IndexMap;
use num_complex::Complex64;
use pad_num::{
    Cancel, NumError,
    ode::{self, OdeTol},
    optim::{self, Constraints, Method, Options},
};
use pad_parse::{BinOp, Expr, Kind, Name, Piece, Rhs, Source, Stmt, Target, parse};
use pad_units::{Meta, UnitTable};
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["source", "section"];

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

fn names(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> (Vec<String>, Vec<String>) {
    spec.get("source")
        .and_then(|s| serde_json::from_str::<String>(s).ok())
        .map_or_else(Default::default, |s| super::math::names(&s, is_unit))
}

pub fn defines(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    names(spec, is_unit).0
}

pub fn reads(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    names(spec, is_unit).1
}

/// 구역에 든 수식 영역(계산 켠 것)의 글, 위에서 아래. 자식 구역은 넣지 않는다.
pub fn section_lines(section: &Section) -> Vec<String> {
    section
        .regions
        .iter()
        .filter(|r| r.calc_on)
        .filter_map(|r| if let RegionBody::Math { source } = &r.body { Some(source.clone()) } else { None })
        .collect()
}

/// 매개변수화한 솔브 블록을 가리키는 `Function::Builtin` 이름 앞머리. eval.rs 가 `program:` 으로 시작하는 이름을 `Environment::host_call` 로 보내므로 그 안쪽 이름 공간을 쓴다
/// (프로그램 이름에는 `:` 가 못 들어가 겹치지 않는다). 호출 쪽 환경은 이 앞머리면 [`call`] 로 이어야 한다.
pub const HOST_PREFIX: &str = "program:solve:";

/// 솔브 블록 호출이 겹칠 수 있는 깊이(제약 안에서 매개변수화한 블록을 다시 부르는 경우). 넘으면 `call_depth` 오류 값.
/// `[AI 제안 2026-11-10, "권장대로"]` — 호출마다 풀이기 한 벌과 평가 기계가 Rust 스택에 쌓인다.
pub const MAX_SOLVE_DEPTH: usize = 4;

/// `odesolve` 의 출력 점 수 기본값(`odesolve(t, tf)` 처럼 생략했을 때, 구간을 이 수로 등분한 점 + 처음 점). `[AI 제안 2026-11-10, "권장대로"]` — Mathcad 도움말에 기본값 없음.
pub const DEFAULT_ODE_POINTS: usize = 100;

#[allow(clippy::missing_const_for_thread_local)]
mod slot {
    use std::cell::Cell;
    thread_local!(pub(super) static DEPTH: Cell<usize> = const { Cell::new(0) });
}
use slot::DEPTH;

struct Depth;

impl Depth {
    fn enter() -> Result<Self, Value> {
        DEPTH.with(|d| {
            if d.get() >= MAX_SOLVE_DEPTH {
                return Err(error("call_depth", format!("솔브 블록 호출 깊이 상한 {MAX_SOLVE_DEPTH}을 넘었습니다")));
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

type Res<T> = Result<T, Value>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cmp {
    Eq,
    Le,
    Ge,
}

enum Item {
    Def(Name, Expr),
    Func(Name, Arc<UserFunction>),
    Rel(Cmp, Expr, Expr),
}

struct Compiled {
    name: Option<Name>,
    params: Option<Vec<Name>>,
    func: String,
    args: Vec<Expr>,
    items: Vec<Item>,
}

fn text(spec: &Spec, key: &str) -> Option<String> {
    serde_json::from_str::<String>(spec.get(key)?).ok()
}

fn peel(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(x) => peel(x),
        other => other,
    }
}

/// `and` 로 이은 관계식을 낱개 제약으로 편다. 관계식이 아니면 None.
fn relations(e: &Expr, out: &mut Vec<Item>) -> Option<()> {
    match peel(e) {
        Expr::Binary(BinOp::And, a, b) => {
            relations(a, out)?;
            relations(b, out)
        }
        // 엄밀 부등호와 같이 다룬다(연속 최적화에서 경계 한 점의 차이는 허용오차 안이다).
        Expr::Binary(op @ (BinOp::Eq | BinOp::Le | BinOp::Lt | BinOp::Ge | BinOp::Gt), a, b) => {
            let cmp = match op {
                BinOp::Eq => Cmp::Eq,
                BinOp::Le | BinOp::Lt => Cmp::Le,
                _ => Cmp::Ge,
            };
            out.push(Item::Rel(cmp, (**a).clone(), (**b).clone()));
            Some(())
        }
        _ => None,
    }
}

fn parse_error(msg: impl std::fmt::Display) -> Value {
    error("parse_error", msg.to_string())
}

/// 정의(`:=`)는 문장, 관계식·호출은 조각(문장 문법은 `:=`·`=`·`->` 가 있어야 한다). 둘 다 못 읽으면 `:=` 가 든 글은 문장 오류, 아니면 조각 오류.
fn parse_any(src: &str) -> Result<Source, pad_parse::Error> {
    let stmt = parse(src, Kind::Statement);
    if stmt.is_ok() {
        return stmt;
    }
    parse(src, Kind::Fragment).or(if src.contains(":=") || src.contains('≔') { stmt } else { parse(src, Kind::Fragment) })
}

fn compile(spec: &Spec, lines: &[String]) -> Res<Compiled> {
    let source = text(spec, "source").ok_or_else(|| error("unsupported", "솔브 영역의 결과 식(source)이 없습니다"))?;
    let (target, call) = match parse_any(&source).map_err(parse_error)? {
        Source::Statement(Stmt::Def { target, rhs: Rhs::Expr(e), .. }) => (Some(target), e),
        Source::Fragment(expr) => (None, expr),
        _ => return Err(parse_error("솔브 결과는 `find(x, y)` 또는 `이름 := find(x, y)` 꼴이어야 합니다")),
    };
    let (name, params) = match target {
        None => (None, None),
        Some(Target::Name(n)) => (Some(n), None),
        Some(Target::Func(n, p)) => (Some(n), Some(p)),
        Some(Target::Index(..)) => return Err(parse_error("솔브 결과를 첨자 칸에 대입할 수 없습니다")),
    };
    let not_call = || error("unsupported", "솔브 결과는 find·minerr·minimize·maximize·odesolve 호출이어야 합니다");
    let Expr::Call(head, args) = peel(&call).clone() else { return Err(not_call()) };
    let Expr::Ident(func) = *head else { return Err(not_call()) };
    let mut items = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let at = |m: String| parse_error(format!("솔브 구역 {}번째 수식: {m}", i + 1));
        match parse_any(line).map_err(|e| at(e.to_string()))? {
            Source::Statement(Stmt::Def { target: Target::Name(n), rhs: Rhs::Expr(e), .. }) => items.push(Item::Def(n, e)),
            Source::Statement(Stmt::Def { target: Target::Func(n, params), rhs, .. }) => {
                items.push(Item::Func(n, Arc::new(UserFunction { params, body: rhs })));
            }
            Source::Fragment(expr) if relations(&expr, &mut items).is_some() => {}
            _ => return Err(at("정의(:=) 또는 제약(==, <, <=, >, >=) 이어야 합니다".into())),
        }
    }
    Ok(Compiled { name, params, func: func.to_string(), args, items })
}

/// 구역 안과 바깥을 함께 보는 환경. `trial` 이 맨 위(풀이 중인 변수), 다음 `fixed`(매개변수·가정값·구역 함수), 그다음 바깥 환경.
struct Scope<'a> {
    base: &'a dyn Environment,
    fixed: &'a [(Name, Value)],
    trial: Vec<(Name, Value)>,
}

impl Environment for Scope<'_> {
    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }

    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.base.selector()
    }

    fn lookup(&self, name: &Name) -> Option<Value> {
        let own = self.trial.iter().rev().chain(self.fixed.iter().rev()).find(|(k, _)| k == name);
        own.map(|(_, v)| v.clone()).or_else(|| self.base.lookup(name))
    }

    fn host_call(&self, name: &str, args: &[Value]) -> Option<Value> {
        self.base.host_call(name, args)
    }

    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        self.base.function(name)
    }
}

fn cancelled() -> Value {
    error("cancelled", "계산이 취소되었습니다")
}

/// pad-num 오류 → 오류 값(code 이름은 builtin/convert.rs 와 같다). 미수렴 문장에 흔한 원인을 덧붙인다.
fn num_error(e: &NumError) -> Value {
    match e {
        NumError::Domain(_) => error("domain_error", e.to_string()),
        NumError::Singular(_) => error("singular", e.to_string()),
        NumError::NoConvergence { .. } => error("no_convergence", format!("{e} — 가정값을 바꾸거나 제약이 서로 모순되지 않는지 확인하세요")),
        NumError::Cancelled => cancelled(),
    }
}

/// 실수 스칼라·실수 행렬을 평평한 수열로(SI 값).
fn flat(v: Value) -> Res<Vec<f64>> {
    v.ready()?;
    match v {
        Value::Quantity { v, .. } => Ok(vec![v]),
        Value::Matrix { data, .. } if data.iter().all(|z| z.im == 0.0) => Ok(data.iter().map(|z| z.re).collect()),
        _ => Err(error("type_error", "솔브 블록의 식은 실수 스칼라 또는 실수 행렬이어야 합니다")),
    }
}

fn unit_check<T>(r: Result<T, pad_units::UnitError>) -> Res<T> {
    r.map_err(unit_error)
}

/// 풀이 변수 하나: 가정값의 모양·단위.
struct Var {
    name: Name,
    shape: Option<(usize, usize)>,
    meta: Meta,
    x0: Vec<f64>,
}

impl Var {
    fn read(name: &Name, v: Value) -> Res<Self> {
        v.ready()?;
        let bad = || error("type_error", format!("가정값 '{name}' 은 실수 스칼라 또는 실수 행렬이어야 합니다"));
        let (shape, meta) = match &v {
            Value::Quantity { meta, .. } => (None, meta.clone()),
            Value::Matrix { rows, cols, meta, .. } => (Some((*rows, *cols)), meta.clone()),
            _ => return Err(bad()),
        };
        let x0 = flat(v).map_err(|_| bad())?;
        Ok(Self { name: name.clone(), shape, meta, x0 })
    }

    fn value(&self, x: &[f64], validity: Validity) -> Value {
        match self.shape {
            None => Value::Quantity { v: x[0], meta: self.meta.clone(), validity },
            Some((rows, cols)) => Value::Matrix {
                rows,
                cols,
                data: Arc::new(x.iter().map(|&v| Complex64::new(v, 0.0)).collect()),
                meta: self.meta.clone(),
                validity,
            },
        }
    }
}

/// 제약 하나: 양변 차 식과 성분별 크기(가정값에서의 양변 크기 — 0 이면 1).
struct Rel {
    cmp: Cmp,
    diff: Expr,
    scale: Vec<f64>,
}

struct Run<'a> {
    env: &'a dyn Environment,
    units: &'a UnitTable,
    opt: &'a Options,
    fixed: Vec<(Name, Value)>,
    rels: Vec<(Cmp, Expr, Expr)>,
}

impl Run<'_> {
    fn scope(&self, trial: Vec<(Name, Value)>) -> Scope<'_> {
        Scope { base: self.env, fixed: &self.fixed, trial }
    }

    fn eval(&self, e: &Expr, trial: Vec<(Name, Value)>) -> Value {
        evaluate_expr(e, &self.scope(trial), self.units)
    }
}

/// 변수(가정값)를 무차원 수 `u = x / 크기`로 풀이기에 넘기는 문제 한 벌. 오류는 첫 것만 보관한다(풀이기 콜백은 오류를 못 돌려준다).
struct Problem<'a> {
    run: &'a Run<'a>,
    vars: Vec<Var>,
    /// 원소별 크기: 가정값의 절댓값, 0 이면 1. `[AI 제안 2026-11-10, "권장대로"]`
    sx: Vec<f64>,
    flag: AtomicBool,
    err: RefCell<Option<Value>>,
}

impl<'a> Problem<'a> {
    fn new(run: &'a Run<'a>, names: &[Name]) -> Res<Self> {
        if names.is_empty() {
            return Err(error("arity_error", "풀이 변수가 없습니다"));
        }
        if names.iter().enumerate().any(|(i, n)| names[..i].contains(n)) {
            return Err(error("invalid_function", "풀이 변수 이름이 중복됩니다"));
        }
        let vars = names
            .iter()
            .map(|n| {
                let v = run.scope(Vec::new()).lookup(n);
                Var::read(n, v.ok_or_else(|| error("undefined_name", format!("가정값 '{n}' 이 정의되지 않았습니다 — 솔브 구역에 `{n} := 값` 을 먼저 쓰세요")))?)
            })
            .collect::<Res<Vec<_>>>()?;
        let sx = vars.iter().flat_map(|v| &v.x0).map(|x| if *x == 0.0 { 1.0 } else { x.abs() }).collect();
        Ok(Self { run, vars, sx, flag: AtomicBool::new(false), err: RefCell::new(None) })
    }

    fn u0(&self) -> Vec<f64> {
        self.vars.iter().flat_map(|v| &v.x0).zip(&self.sx).map(|(x, s)| x / s).collect()
    }

    fn token(&self) -> Cancel<'_> {
        Cancel::new(&self.flag)
    }

    /// 무차원 `u` → 변수 값들. 유한하지 않으면 None.
    fn trial(&self, u: &[f64], validity: Validity) -> Option<Vec<(Name, Value)>> {
        let x: Vec<f64> = u.iter().zip(&self.sx).map(|(u, s)| u * s).collect();
        if x.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let mut at = 0;
        Some(
            self.vars
                .iter()
                .map(|v| {
                    let n = v.x0.len();
                    at += n;
                    (v.name.clone(), v.value(&x[at - n..at], validity))
                })
                .collect(),
        )
    }

    /// 평가하고 오류 값을 그대로 돌려준다(가정값 점검용).
    fn try_eval(&self, u: &[f64], e: &Expr) -> Res<Vec<f64>> {
        if self.run.env.cancelled() {
            self.flag.store(true, Ordering::Relaxed);
        }
        let trial = self.trial(u, Validity::Complete).ok_or_else(|| error("non_finite", "풀이 변수가 유한하지 않습니다"))?;
        flat(self.run.eval(e, trial))
    }

    /// 풀이 중 평가: 실패하면 첫 오류만 보관하고 None(풀이기는 NaN 으로 받는다).
    fn eval(&self, u: &[f64], e: &Expr) -> Option<Vec<f64>> {
        if u.iter().any(|v| !v.is_finite()) {
            return None;
        }
        match self.try_eval(u, e) {
            Ok(v) => Some(v),
            Err(e) => {
                self.err.borrow_mut().get_or_insert(e);
                None
            }
        }
    }

    /// 풀이기 결과 → 값. 풀이기가 끝내 못 풀었으면 평가 중 처음 난 오류가 먼저다(원인을 가리지 않게).
    fn finish<T>(&self, r: pad_num::Result<T>) -> Res<T> {
        match r {
            Ok(t) => Ok(t),
            Err(NumError::Cancelled) => Err(cancelled()),
            Err(e) => Err(self.err.borrow_mut().take().unwrap_or_else(|| num_error(&e))),
        }
    }

    fn rels(&self) -> Res<Vec<Rel>> {
        let u0 = self.u0();
        self.run
            .rels
            .iter()
            .map(|(cmp, l, r)| {
                let diff = Expr::Binary(BinOp::Sub, Box::new(l.clone()), Box::new(r.clone()));
                let (lv, rv, dv) = (self.try_eval(&u0, l)?, self.try_eval(&u0, r)?, self.try_eval(&u0, &diff)?);
                let mag = |v: &[f64], j: usize| v[j.min(v.len() - 1)].abs();
                let scale = (0..dv.len()).map(|j| mag(&lv, j).max(mag(&rv, j))).map(|s| if s.is_finite() && s > 0.0 { s } else { 1.0 }).collect();
                Ok(Rel { cmp: *cmp, diff, scale })
            })
            .collect()
    }

    /// 제약 한 성분 `d_j / 크기_j`(부호 그대로). 평가에 실패했거나 성분 수가 바뀌었으면 NaN.
    fn comp(&self, rel: &Rel, j: usize, u: &[f64]) -> f64 {
        match self.eval(u, &rel.diff) {
            Some(d) if d.len() == rel.scale.len() => d[j] / rel.scale[j],
            Some(_) => {
                self.err.borrow_mut().get_or_insert_with(|| error("shape_error", "제약 식의 성분 수가 바뀌었습니다"));
                f64::NAN
            }
            None => f64::NAN,
        }
    }

    /// `find`·`minerr` 의 무차원 잔차: 등식은 `d/크기`, 부등식은 어긴 만큼(만족하면 0).
    fn residual(&self, rels: &[Rel], u: &[f64]) -> Vec<f64> {
        let mut out = Vec::new();
        for rel in rels {
            for j in 0..rel.scale.len() {
                let d = self.comp(rel, j, u);
                out.push(match rel.cmp {
                    _ if d.is_nan() => f64::NAN,
                    Cmp::Eq => d,
                    Cmp::Le => d.max(0.0),
                    Cmp::Ge => (-d).max(0.0),
                });
            }
        }
        out
    }

    /// 풀이 결과 값: 변수 하나면 그 값, 여럿이면 같은 단위 스칼라는 열벡터·그 밖은 배열.
    fn pack(&self, u: &[f64], validity: Validity) -> Res<Value> {
        let trial = self.trial(u, validity).ok_or_else(|| error("non_finite", "풀이 결과가 유한하지 않습니다"))?;
        let mut values: Vec<Value> = trial.into_iter().map(|(_, v)| v).collect();
        if values.len() == 1 {
            return Ok(values.remove(0));
        }
        let same = self.vars.iter().all(|v| v.shape.is_none() && v.meta == self.vars[0].meta);
        Ok(if same {
            let data = values.iter().map(|v| if let Value::Quantity { v, .. } = v { Complex64::new(*v, 0.0) } else { Complex64::default() }).collect();
            Value::Matrix { rows: values.len(), cols: 1, data: Arc::new(data), meta: self.vars[0].meta.clone(), validity }
        } else {
            Value::Array { rows: values.len(), cols: 1, items: ArrayItems::from(values) }
        })
    }
}

fn idents(args: &[Expr]) -> Res<Vec<Name>> {
    args.iter()
        .map(|a| match peel(a) {
            Expr::Ident(n) => Ok(n.clone()),
            _ => Err(error("type_error", "풀이 변수는 이름이어야 합니다")),
        })
        .collect()
}

fn empty_block() -> Value {
    error("empty_block", "솔브 구역에 제약(==, <, <=, >, >=)이 없습니다")
}

fn find(run: &Run<'_>, args: &[Expr], keep_partial: bool) -> Res<Value> {
    let p = Problem::new(run, &idents(args)?)?;
    let mut rels = p.rels()?;
    if rels.iter().all(|r| r.scale.is_empty()) {
        return Err(empty_block());
    }
    // minerr 는 최소제곱 해가 가정값에 매이면 안 되므로 식 크기 가중을 하지 않는다(SI 값 그대로의 잔차 제곱합, 같은 단위 식끼리는 그대로 최소제곱).
    if keep_partial {
        rels.iter_mut().for_each(|r| r.scale.fill(1.0));
    }
    let f = |u: &[f64]| p.residual(&rels, u);
    let u0 = p.u0();
    if keep_partial {
        let m = p.finish(optim::minerr(&f, &u0, None, run.opt, p.token()))?;
        p.pack(&m.x, if m.partial { Validity::Partial } else { Validity::Complete })
    } else {
        let s = p.finish(optim::find(&f, &u0, None, run.opt, p.token()))?;
        p.pack(&s.x, Validity::Complete)
    }
}

type Scalar<'a> = Box<dyn Fn(&[f64]) -> f64 + 'a>;
type ScalarRef<'a> = &'a dyn Fn(&[f64]) -> f64;

fn optimum(run: &Run<'_>, args: &[Expr], maximize: bool) -> Res<Value> {
    let [target, vars @ ..] = args else { return Err(error("arity_error", "minimize·maximize 는 목적함수와 변수 이름이 필요합니다")) };
    let names = idents(vars)?;
    let p = Problem::new(run, &names)?;
    // 목적함수가 함수 이름이면 변수들을 넘겨 부른다.
    let objective = match peel(target) {
        Expr::Ident(n) if matches!(run.scope(Vec::new()).lookup(n), Some(Value::Function(_))) => {
            Expr::Call(Box::new(Expr::Ident(n.clone())), names.iter().cloned().map(Expr::Ident).collect())
        }
        other => other.clone(),
    };
    let u0 = p.u0();
    let f0 = p.try_eval(&u0, &objective)?;
    let [f0] = f0[..] else { return Err(error("type_error", "목적함수 값은 실수 스칼라여야 합니다")) };
    // 목적함수 크기로 나눠 gradient 허용오차가 단위에 매이지 않게 한다. `[AI 제안 2026-11-10, "권장대로"]`
    let fscale = if f0.is_finite() && f0 != 0.0 { f0.abs() } else { 1.0 };
    let sign = if maximize { -1.0 } else { 1.0 };
    let f = |u: &[f64]| match p.eval(u, &objective).as_deref() {
        Some([v]) => sign * v / fscale,
        Some(_) => {
            p.err.borrow_mut().get_or_insert_with(|| error("type_error", "목적함수 값은 실수 스칼라여야 합니다"));
            f64::NAN
        }
        None => f64::NAN,
    };
    let rels = p.rels()?;
    let (mut ineq, mut eq): (Vec<Scalar<'_>>, Vec<Scalar<'_>>) = (Vec::new(), Vec::new());
    for rel in &rels {
        for j in 0..rel.scale.len() {
            let p = &p;
            match rel.cmp {
                Cmp::Eq => eq.push(Box::new(move |u| p.comp(rel, j, u))),
                Cmp::Le => ineq.push(Box::new(move |u| p.comp(rel, j, u))),
                Cmp::Ge => ineq.push(Box::new(move |u| -p.comp(rel, j, u))),
            }
        }
    }
    let ineq: Vec<ScalarRef<'_>> = ineq.iter().map(|b| &**b).collect();
    let eq: Vec<ScalarRef<'_>> = eq.iter().map(|b| &**b).collect();
    // 첫 방법이 못 풀면(취소 제외) 대비책으로 한 번 더: L-BFGS → Nelder-Mead, SLSQP → COBYLA.
    let again = |r: pad_num::Result<optim::Minimum>, next: &dyn Fn() -> pad_num::Result<optim::Minimum>| match r {
        Err(NumError::NoConvergence { .. } | NumError::Domain(_) | NumError::Singular(_)) => next(),
        other => other,
    };
    let (opt, tok) = (run.opt, p.token());
    let r = if ineq.is_empty() && eq.is_empty() {
        again(optim::minimize(&f, &u0, Method::Lbfgs, opt, tok), &|| optim::minimize(&f, &u0, Method::NelderMead, opt, tok))
    } else {
        let c = Constraints { bounds: None, ineq: &ineq, eq: &eq };
        again(optim::slsqp(&f, &u0, &c, opt, tok), &|| optim::cobyla(&f, &u0, &c, opt, tok))
    };
    p.pack(&p.finish(r)?.x, Validity::Complete)
}

/// 식 안의 부분식을 바꾼다(`hook` 이 Some 을 주면 그것으로, 아니면 자식으로 내려간다).
fn rewrite(e: &Expr, hook: &dyn Fn(&Expr) -> Option<Expr>) -> Expr {
    if let Some(n) = hook(e) {
        return n;
    }
    let r = |x: &Expr| rewrite(x, hook);
    let rb = |x: &Expr| Box::new(rewrite(x, hook));
    match e {
        Expr::Paren(x) => Expr::Paren(rb(x)),
        Expr::Unary(o, x) => Expr::Unary(*o, rb(x)),
        Expr::Binary(o, a, b) => Expr::Binary(*o, rb(a), rb(b)),
        Expr::Call(f, a) => Expr::Call(rb(f), a.iter().map(r).collect()),
        Expr::Field(x, n) => Expr::Field(rb(x), n.clone()),
        Expr::Index(x, a) => Expr::Index(rb(x), a.iter().map(r).collect()),
        Expr::Fact(x) => Expr::Fact(rb(x)),
        Expr::Matrix(rows) => Expr::Matrix(rows.iter().map(|row| row.iter().map(r).collect()).collect()),
        Expr::Binder(b, a) => Expr::Binder(*b, a.iter().map(r).collect()),
        Expr::Conv(x, u) => Expr::Conv(rb(x), u.clone()),
        other => other.clone(),
    }
}

/// 이름 끝의 `′` 개수 = 미분 차수. (밑 이름, 차수)
fn split_primes(name: &str) -> (&str, usize) {
    let base = name.trim_end_matches('′');
    (base, name[base.len()..].chars().count())
}

/// ODE 우변 안에서 `y′(t)` 호출 대신 읽을 이름(식별자에 `:` 가 없어 사용자 이름과 겹치지 않는다).
fn state_name(base: &str, order: usize) -> Name {
    Name(vec![Piece { sub: false, text: format!("ode:{base}:{order}") }])
}

struct OdeFn {
    base: String,
    order: usize,
    rhs: Expr,
    /// 처음 값(0..차수-1 계) — 값·단위.
    start: Vec<Option<(f64, Meta)>>,
}

/// `y′(t)` 의 단위 차원: y 차원 / t 차원^차수.
fn derivative_dim(y: &Meta, t: &Meta, order: usize) -> Res<pad_units::Dim> {
    let tk = unit_check(t.dim.checked_pow(pad_units::Ratio::from_integer(order as i32)))?;
    unit_check(y.dim.checked_div(&tk))
}

fn odesolve(run: &Run<'_>, args: &[Expr]) -> Res<Value> {
    let (t_arg, tf_arg, rest) = match args {
        [t, tf, rest @ ..] if rest.len() <= 1 => (t, tf, rest),
        _ => return Err(error("arity_error", "odesolve(t, 끝값[, 점 수]) 형식이어야 합니다")),
    };
    let Expr::Ident(tname) = peel(t_arg) else { return Err(error("type_error", "odesolve 의 첫 인수는 독립 변수 이름이어야 합니다")) };
    let real = |e: &Expr| -> Res<(f64, Meta)> { run.eval(e, Vec::new()).real() };
    let (tf, tmeta) = real(tf_arg)?;
    let points = match rest {
        [n] => {
            let n = run.eval(n, Vec::new()).real_number()?;
            if n.fract() != 0.0 || !(1.0..=1e6).contains(&n) {
                return Err(error("domain_error", "odesolve 점 수는 1 이상의 정수여야 합니다"));
            }
            n as usize
        }
        _ => DEFAULT_ODE_POINTS,
    };
    if run.rels.is_empty() {
        return Err(empty_block());
    }
    // 분류: `y′…(t) == 우변` 은 방정식, 그 밖의 `y′…(a) == 값` 은 처음 조건.
    let mut odes: Vec<OdeFn> = Vec::new();
    let mut conds: Vec<(String, usize, &Expr, &Expr)> = Vec::new();
    let t_ident = Expr::Ident(tname.clone());
    for (cmp, l, r) in &run.rels {
        let bad = || error("type_error", "odesolve 구역의 식은 `y′(t) == …` 또는 `y(0) == …` 꼴의 등식이어야 합니다");
        if *cmp != Cmp::Eq {
            return Err(bad());
        }
        let Expr::Call(head, a) = peel(l) else { return Err(bad()) };
        let (Expr::Ident(f), [arg]) = (&**head, &a[..]) else { return Err(bad()) };
        let fname = f.to_string();
        let (base, order) = split_primes(&fname);
        if order >= 1 && peel(arg) == &t_ident {
            if odes.iter().any(|o| o.base == base) {
                return Err(error("domain_error", format!("'{base}' 의 방정식이 둘 이상입니다")));
            }
            odes.push(OdeFn { base: base.to_owned(), order, rhs: r.clone(), start: vec![None; order] });
        } else {
            conds.push((base.to_owned(), order, arg, r));
        }
    }
    if odes.is_empty() {
        return Err(error("empty_block", "미분방정식(`y′(t) == …`)이 없습니다"));
    }
    // 처음 조건: 모두 같은 시작점, 단위는 y 단위 / t 단위^차수.
    let mut t0: Option<f64> = None;
    for (base, order, at, value) in conds {
        let o = odes.iter_mut().find(|o| o.base == base).ok_or_else(|| error("domain_error", format!("'{base}' 의 방정식이 없는데 처음 조건이 있습니다")))?;
        let max = o.order;
        let slot = o.start.get_mut(order).ok_or_else(|| error("domain_error", format!("'{base}' 의 처음 조건 차수 {order} 가 방정식 차수 {max} 이상입니다")))?;
        if slot.is_some() {
            return Err(error("domain_error", format!("'{base}' 의 {order}계 처음 조건이 둘 이상입니다")));
        }
        let (x0, m0) = real(at)?;
        // 무차원 0 은 어떤 시간 단위의 0 으로도 읽는다(`y(0) == 1`).
        if m0.dim != tmeta.dim && !(x0 == 0.0 && m0.dim.is_dimensionless()) {
            return Err(error("unit_mismatch", "처음 조건의 독립 변수 단위가 끝값과 다릅니다"));
        }
        if t0.is_some_and(|t| t != x0) {
            return Err(error("domain_error", "처음 조건의 시작점이 서로 다릅니다"));
        }
        t0 = Some(x0);
        *slot = Some(real(value)?);
    }
    let t0 = t0.ok_or_else(|| error("domain_error", "처음 조건이 없습니다"))?;
    // 상태 = 함수마다 0..차수-1 계 도함수. 단위 `ymeta[함수][계]`.
    let mut ymeta: Vec<Vec<Meta>> = Vec::new();
    let mut y0 = Vec::new();
    for o in &odes {
        let mut metas: Vec<Meta> = Vec::new();
        for (k, s) in o.start.iter().enumerate() {
            let Some((v, m)) = s else { return Err(error("domain_error", format!("'{}' 의 {k}계 처음 조건이 없습니다", o.base))) };
            match metas.first() {
                None => metas.push(m.clone()),
                Some(m0) => {
                    if m.dim != derivative_dim(m0, &tmeta, k)? {
                        return Err(error("unit_mismatch", format!("'{}' 의 {k}계 처음 조건 단위가 맞지 않습니다", o.base)));
                    }
                    metas.push(m.clone());
                }
            }
            y0.push(*v);
        }
        ymeta.push(metas);
    }
    // 우변 속 `y′(t)` 호출을 상태 이름으로 바꾼다.
    let hook = |e: &Expr| match e {
        Expr::Call(h, a) => match (&**h, &a[..]) {
            (Expr::Ident(f), [arg]) if peel(arg) == &t_ident => {
                let fname = f.to_string();
                let (base, order) = split_primes(&fname);
                odes.iter().any(|o| o.base == base && order < o.order).then(|| Expr::Ident(state_name(base, order)))
            }
            _ => None,
        },
        _ => None,
    };
    let rhs: Vec<Expr> = odes.iter().map(|o| rewrite(&o.rhs, &hook)).collect();
    // 표를 할당하기 전에 크기를 본다 — 식 함수 `rkadapt`·`Radau` 와 같은 기준(builtin/ode.rs `table`, pad-num 이 (점 수+1)×(성분+1) 행렬을 먼저 만든다).
    if (points + 1).saturating_mul(y0.len() + 1) > MAX_ELEMENTS {
        return Err(resource_limit());
    }
    let err = RefCell::new(None::<Value>);
    let flag = AtomicBool::new(false);
    let slope = |t: f64, y: &[f64]| -> pad_num::Result<Vec<f64>> {
        if run.env.cancelled() {
            flag.store(true, Ordering::Relaxed);
        }
        let go = || -> Res<Vec<f64>> {
            let mut trial = vec![(tname.clone(), Value::Quantity { v: t, meta: tmeta.clone(), validity: Validity::Complete })];
            let mut at = 0;
            for (o, metas) in odes.iter().zip(&ymeta) {
                for (k, m) in metas.iter().enumerate() {
                    trial.push((state_name(&o.base, k), Value::Quantity { v: y[at + k], meta: m.clone(), validity: Validity::Complete }));
                }
                at += o.order;
            }
            let mut out = Vec::with_capacity(y.len());
            let mut at = 0;
            for ((o, metas), e) in odes.iter().zip(&ymeta).zip(&rhs) {
                out.extend_from_slice(&y[at + 1..at + o.order]);
                let (v, m) = run.eval(e, trial.clone()).real()?;
                if m.dim != derivative_dim(&metas[0], &tmeta, o.order)? {
                    return Err(error("unit_mismatch", format!("'{}' 의 방정식 우변 단위가 {}계 도함수 단위와 다릅니다", o.base, o.order)));
                }
                out.push(v);
                at += o.order;
            }
            Ok(out)
        };
        go().map_err(|e| {
            err.borrow_mut().get_or_insert(e);
            NumError::Domain("방정식 우변 오류".into())
        })
    };
    let (tol, cancel) = (OdeTol::default(), Cancel::new(&flag));
    let mut result = ode::rkadapt(&y0, t0, tf, points, &slope, tol, cancel);
    // 강성이면 DoPri5 가 스텝이 줄다 `NoConvergence`·`Singular` 로 끝난다 — 우변 오류가 아닐 때만 Radau5 로 다시 푼다.
    // Radau5 는 우변이 `Sync` 여야 하므로 풀이기를 스레드에 띄우고 우변 평가는 이 스레드가 맡는다(식 함수 `Radau` 와 같은 길).
    // shortcut: DoPri5 가 오류로 끝날 때만 넘어간다 — 오류 없이 오래 걸려 끝나는 약한 강성은 DoPri5 값 그대로이고, 넘어가기 전에 DoPri5 가 구간당 10만 걸음 또는 강성 감지까지 먼저 돈다. 느린 성공이 문제 되면 걸음 수·시간 기준으로 앞당긴다 [AI 제안 2026-11-20].
    let mut dopri_failure = None;
    if matches!(result, Err(NumError::Singular(_) | NumError::NoConvergence { .. })) && err.borrow().is_none() {
        dopri_failure = result.as_ref().err().map(ToString::to_string);
        stiff_state_limit(y0.len())?;
        result = offload(
            |remote: &Remote<(f64, Vec<f64>)>| ode::radau(&y0, t0, tf, points, &|t, y: &[f64]| remote.ask((t, y.to_vec())), tol, cancel),
            |(t, y)| slope(t, &y),
        )?;
    }
    let table = match result {
        Ok(t) => t,
        Err(NumError::Cancelled) => return Err(cancelled()),
        Err(e) => {
            if let Some(v) = err.borrow_mut().take() {
                return Err(v);
            }
            // 둘 다 못 풀었으면 DoPri5 원인(멈춘 자리는 Singular 일 때만 글에 있다)과 Radau5 원인을 함께 보인다(find 용 안내 문구는 붙이지 않음). 코드는 Radau5 쪽 오류의 것.
            let Some(dopri) = dopri_failure else { return Err(num_error(&e)) };
            let Value::Error { code, .. } = num_error(&e) else { unreachable!("num_error 는 오류 값을 낸다") };
            return Err(error(&code, format!("미분방정식을 풀지 못했습니다 — DoPri5: {dopri} / Radau5: {e}")));
        }
    };
    let column = |c: usize, meta: &Meta| Value::Matrix {
        rows: table.nrows(),
        cols: 1,
        data: Arc::new((0..table.nrows()).map(|r| Complex64::new(table[(r, c)], 0.0)).collect()),
        meta: meta.clone(),
        validity: Validity::Complete,
    };
    let mut fields = IndexMap::new();
    fields.insert(tname.to_string(), column(0, &tmeta));
    let mut at = 1;
    for (o, metas) in odes.iter().zip(&ymeta) {
        fields.insert(o.base.clone(), column(at, &metas[0]));
        at += o.order;
    }
    Ok(Value::Record { fields, validity: Validity::Complete })
}

fn run_with(c: &Compiled, bound: Vec<(Name, Value)>, env: &dyn Environment, units: &UnitTable, opt: &Options) -> Res<Value> {
    let _depth = Depth::enter()?;
    if env.cancelled() {
        return Err(cancelled());
    }
    let mut run = Run { env, units, opt, fixed: bound, rels: Vec::new() };
    for item in &c.items {
        match item {
            Item::Def(n, e) => {
                let v = run.eval(e, Vec::new());
                if v.is_error() {
                    return Err(v);
                }
                run.fixed.push((n.clone(), v));
            }
            Item::Func(n, f) => run.fixed.push((n.clone(), Value::Function(Function::User(f.clone())))),
            Item::Rel(cmp, l, r) => run.rels.push((*cmp, l.clone(), r.clone())),
        }
    }
    match c.func.as_str() {
        "find" => find(&run, &c.args, false),
        "minerr" => find(&run, &c.args, true),
        "minimize" => optimum(&run, &c.args, false),
        "maximize" => optimum(&run, &c.args, true),
        "odesolve" => odesolve(&run, &c.args),
        other => Err(error("unsupported", format!("솔브 결과 함수 '{other}' 를 모릅니다 — find·minerr·minimize·maximize·odesolve"))),
    }
}

/// 솔브 영역을 평가한다. `lines` 는 연결된 솔브 구역의 수식 글(위에서 아래, [`section_lines`]). 허용오차는 pad-num 기본값.
/// 머리가 `F(a, b) := …` 이면 값은 함수(`Function::Builtin("program:solve:F")`)이고 부르는 쪽 환경이 [`call`] 로 이어야 한다.
/// 줄·결과 식의 오류와 미수렴은 오류 값, `minerr` 가 수렴 못 했으면 `Validity::Partial` 값.
pub fn evaluate_solve(spec: &Spec, lines: &[String], env: &dyn Environment, units: &UnitTable) -> Evaluation {
    evaluate_solve_with(spec, lines, env, units, &Options::default())
}

/// [`evaluate_solve`] 에 허용오차·반복 상한을 직접 준다.
pub fn evaluate_solve_with(spec: &Spec, lines: &[String], env: &dyn Environment, units: &UnitTable, opt: &Options) -> Evaluation {
    let c = match compile(spec, lines) {
        Ok(c) => c,
        Err(e) => return e.into(),
    };
    match (&c.name, &c.params) {
        (Some(name), Some(_)) => Value::Function(Function::Builtin(format!("{HOST_PREFIX}{name}"))).into(),
        _ => run_with(&c, Vec::new(), env, units, opt).unwrap_or_else(|e| e).into(),
    }
}

/// 머리가 `F(a, b) := …` 꼴인 솔브 영역을 인수 값으로 부른다(다른 영역의 호출 연결용, 부를 때마다 글을 다시 읽는다).
pub fn call(spec: &Spec, lines: &[String], args: &[Value], env: &dyn Environment, units: &UnitTable) -> Value {
    let c = match compile(spec, lines) {
        Ok(c) => c,
        Err(e) => return e,
    };
    let Some(params) = &c.params else { return error("type_error", "이 솔브 영역은 함수가 아닙니다") };
    if let Some(e) = args.iter().find(|v| v.is_error()) {
        return e.clone();
    }
    if args.len() != params.len() {
        return error("arity_error", "솔브 함수의 인자 수가 다릅니다");
    }
    if params.iter().enumerate().any(|(i, p)| params[..i].contains(p)) {
        return error("invalid_function", "함수 매개변수 이름이 중복됩니다");
    }
    run_with(&c, params.iter().cloned().zip(args.iter().cloned()).collect(), env, units, &Options::default()).unwrap_or_else(|e| e)
}
