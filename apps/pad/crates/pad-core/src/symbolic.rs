//! 기호 평가(design-plan 4절, docs/symbolic-keywords.md 1.1·1.4): `식 -> 키워드, 인수…` 문장을 묶인 기호 엔진(`py-sympy`)에 보내고,
//! 결과 식을 다시 읽어 수치 계산에 이어 쓴다. pad-core 는 보조 프로세스를 모른다 — 엔진 호출은 [`SymbolicEngine`] 경계 하나이고 pad-app 이 채운다.
//!
//! 규칙(정의서 1.1): 첫 키워드가 op, 이어지는 낱말은 수식어 또는 다음 op(연쇄), 낱말이 아닌 식은 인수다.
//! 정의된 이름은 값으로 바꿔 보내고(`a := 2 m` → `2 m`), 키워드가 가리키는 변수와 정의 안 된 이름은 기호로 둔다.
use crate::{Environment, Evaluation, Validity, Value, evaluate_expr, value::error};
use indexmap::IndexMap;
use pad_parse::{BinOp, Expr, Implicit, Name, Piece, Source, Stmt, Target, UnOp};
use pad_sym::{Answer, Arg, Dim, Kind, Query, Scope, TIMEOUT_NOTE};
use pad_units::{Affine, Meta, UnitTable};
use std::collections::BTreeMap;

/// 엔진 응답 하나. `stale` 이면 옆 파일(`.results.json`)에서 온 아직 검증 안 된 값이다.
pub struct SymbolicReply {
    pub answer: Answer,
    pub stale: bool,
}

/// 묶인 기호 엔진의 패드 쪽 경계. 구현은 pad-app(`pad_sym::Service` 를 감쌈), 시험은 가짜 엔진.
pub trait SymbolicEngine: Send + Sync {
    /// 보조를 쓸 수 있으면 Ok. 설치 안 됨 등은 사람이 읽을 안내 문장.
    fn available(&self) -> Result<(), String>;
    /// 요청 한 건. `cancelled` 가 참이 되면 진행 중 요청을 끊는다. 실패는 사람이 읽을 문장.
    fn run(&self, q: &Query, scope: &Scope, cancelled: &dyn Fn() -> bool) -> Result<SymbolicReply, String>;
}

/// 엔진이 묶여 있지 않을 때의 안내(설치본에는 `sympy-runtime/` 이 있다).
pub const NO_ENGINE: &str = "기호 계산 보조(SymPy)가 설치되어 있지 않아 기호 계산을 할 수 없습니다 — 설치 프로그램을 다시 실행해 기호 계산 구성요소를 설치하세요";

/// 키워드(op) 낱말(design-plan 4절 '지원 op' + `explicit`). 연쇄에서 새 단계를 연다.
const OPS: &[&str] = &[
    "simplify", "expand", "factor", "collect", "combine", "parfrac", "confrac", "coeffs", "series", "substitute", "solve", "rewrite", "decomp", "float",
    "rectangular", "laplace", "fourier", "ztrans", "invlaplace", "invfourier", "invztrans", "cauchy", "diff", "integrate", "limit", "dsolve", "isContinuous",
    "discontPoints", "extrema", "getVariables", "explicit",
];

/// 수식어 낱말(정의서 2~7절). 여기에 없는 낱말은 변수 이름이다.
const MODS: &[&str] = &[
    "real", "complex", "fully", "using", "max", "raw", "standard", "assume", "integer", "even", "odd", "ALL", "domain", "eval", "generated", "degree",
    "matrix", "fraction", "local", "global", "Extrema", "Minima", "Maxima", "coeff", "power", "func", "parts", "expr",
];

/// 축 순서(pad-units `Axis`: L M T Θ I N J $)의 SI 기준 단위 이름.
const SI_UNITS: [&str; 8] = ["m", "kg", "s", "K", "A", "mol", "cd", "$"];

struct Segment {
    op: String,
    vars: Vec<String>,
    mods: Vec<String>,
    args: Vec<Expr>,
}

fn word(e: &Expr) -> Option<String> {
    match e {
        Expr::Ident(n) => Some(n.to_string()),
        _ => None,
    }
}

fn segments(keyword: &Option<Name>, args: &[Expr]) -> Vec<Segment> {
    let new = |op: String| Segment { op, vars: vec![], mods: vec![], args: vec![] };
    let mut out = vec![new(keyword.as_ref().map_or_else(|| "simplify".to_owned(), ToString::to_string))];
    for a in args {
        let w = word(a);
        let rewrite = out.last().is_some_and(|s| s.op == "rewrite"); // rewrite 뒤 낱말은 모두 대상 함수 이름
        match w {
            Some(w) if !rewrite && OPS.contains(&w.as_str()) => out.push(new(w)),
            Some(w) => {
                if let Some(cur) = out.last_mut() {
                    if rewrite || MODS.contains(&w.as_str()) { cur.mods.push(w) } else { cur.vars.push(w) }
                }
            }
            None => {
                if let Some(cur) = out.last_mut() {
                    cur.args.push(a.clone());
                }
            }
        }
    }
    out
}

type Mapper<'a> = &'a mut dyn FnMut(&Name) -> Result<Option<Expr>, Value>;

/// 식 안의 이름(함수 머리 제외)을 `f` 가 정한 식으로 바꾼다. shortcut: 합·적분 등 바인더·행렬·인덱스 안은 건드리지 않는다(기호 인코더가 아직 받지 않음).
fn map_idents(e: &Expr, f: Mapper) -> Result<Expr, Value> {
    Ok(match e {
        Expr::Ident(n) => f(n)?.unwrap_or_else(|| e.clone()),
        Expr::Paren(x) => Expr::Paren(Box::new(map_idents(x, f)?)),
        Expr::Unary(op, x) => Expr::Unary(*op, Box::new(map_idents(x, f)?)),
        Expr::Fact(x) => Expr::Fact(Box::new(map_idents(x, f)?)),
        Expr::Binary(op, a, b) => {
            let a = map_idents(a, f)?;
            Expr::Binary(*op, Box::new(a), Box::new(map_idents(b, f)?))
        }
        Expr::Call(h, args) => {
            let head = if matches!(**h, Expr::Ident(_)) { (**h).clone() } else { map_idents(h, f)? };
            let mut mapped = Vec::with_capacity(args.len());
            for a in args {
                mapped.push(map_idents(a, f)?);
            }
            Expr::Call(Box::new(head), mapped)
        }
        other => other.clone(),
    })
}

fn plain_name(text: &str) -> Name {
    Name(vec![Piece { sub: false, text: text.to_owned() }])
}

fn int_expr(n: i32) -> Expr {
    let e = Expr::Num(n.unsigned_abs().to_string());
    if n < 0 { Expr::Unary(UnOp::Neg, Box::new(e)) } else { e }
}

/// 정의된 수치 값 → 같은 값의 식(SI 값 × SI 기준 단위). 기호 인코더가 단위를 차원·배율로 풀어 보낸다.
fn value_expr(name: &Name, v: &Value) -> Result<Expr, Value> {
    let Value::Quantity { v, meta, validity: Validity::Complete } = v else {
        return Err(error("type_error", format!("기호 계산에 쓸 수 없는 값: {name} (실수 스칼라만 값으로 넣습니다)")));
    };
    if meta.affine != Affine::None {
        return Err(error("type_error", format!("기호 계산에 온도 눈금 값은 쓸 수 없습니다: {name}")));
    }
    let mut e = Expr::Num(format!("{:e}", v.abs()));
    for (unit, ex) in SI_UNITS.iter().zip(meta.dim.exponents()) {
        if *ex.numer() == 0 {
            continue;
        }
        if *ex.denom() != 1 {
            return Err(error("type_error", format!("기호 계산에 분수 차원 값은 쓸 수 없습니다: {name}")));
        }
        let base = if *unit == "$" { Expr::Special("$".into()) } else { Expr::Ident(plain_name(unit)) };
        let u = if *ex.numer() == 1 { base } else { Expr::Binary(BinOp::Pow, Box::new(base), Box::new(int_expr(*ex.numer()))) };
        e = Expr::Binary(BinOp::Mul(Implicit(false)), Box::new(e), Box::new(u));
    }
    Ok(if *v < 0.0 { Expr::Unary(UnOp::Neg, Box::new(Expr::Paren(Box::new(e)))) } else { e })
}

fn dim_text(dim: &Dim) -> String {
    const AXES: [&str; 8] = ["L", "M", "T", "Θ", "I", "N", "J", "$"];
    AXES.iter()
        .zip(dim.exponents())
        .filter(|(_, e)| *e.numer() != 0)
        .map(|(a, e)| if *e.numer() == 1 && *e.denom() == 1 { (*a).to_owned() } else { format!("{a}^{e}") })
        .collect::<Vec<_>>()
        .join(" ")
}

/// 수치로 읽힌 값에 결과 차원과 유효성을 붙인다(기호 엔진의 수는 SI 값이다).
fn with_dim(v: Value, dim: &Dim, validity: Validity) -> Value {
    let meta = Meta::linear(dim.clone());
    match v {
        Value::Quantity { v, .. } => Value::Quantity { v, meta, validity },
        Value::Complex { v, .. } => Value::Complex { v, meta, validity },
        Value::Matrix { rows, cols, data, .. } => Value::Matrix { rows, cols, data, meta, validity },
        other => other,
    }
}

/// 수치로 못 잇는 결과(자유 기호가 남은 식 등): 글·LaTeX 를 담은 레코드. 화면은 `symbolic` 필드로 알아본다.
fn symbolic_record(e: Option<&Expr>, a: &Answer, validity: Validity) -> Value {
    let text = e.map(|e| pad_parse::print(&Source::Fragment(e.clone()))).or_else(|| a.latex.clone()).unwrap_or_default();
    let mut fields: IndexMap<String, Value> = IndexMap::new();
    fields.insert("symbolic".into(), Value::Bool(true));
    fields.insert("text".into(), Value::Str(text.into()));
    // s7: 조판 실패 시 기존 SymPy latex 로 되돌아간다.
    let latex = a.value.as_ref().and_then(|v| pad_sym::result_latex(v, &a.dim).ok()).or_else(|| a.latex.clone()).unwrap_or_default();
    fields.insert("latex".into(), Value::Str(latex.into()));
    if !a.dim.is_dimensionless() {
        fields.insert("dim".into(), Value::Str(dim_text(&a.dim).into()));
    }
    if let Some(n) = &a.note {
        fields.insert("note".into(), Value::Str(n.clone().into()));
    }
    Value::Record { fields, validity }
}

fn to_value(a: &Answer, stale: bool, env: &dyn Environment, units: &UnitTable) -> Value {
    let validity = match (stale, a.kind) {
        (true, _) => Validity::Stale,
        (_, Kind::Partial) => Validity::Partial,
        _ => Validity::Complete,
    };
    let note = |default: &str| a.note.clone().unwrap_or_else(|| default.to_owned());
    match a.kind {
        Kind::Timeout => error("timeout", TIMEOUT_NOTE),
        Kind::Cancelled => error("cancelled", "계산이 취소되었습니다"),
        Kind::Error => error("symbolic_error", note("기호 계산 입력 오류")),
        Kind::Unsupported => error("unsupported", note("이 판의 기호 계산이 풀지 못하는 식입니다")),
        Kind::NoSolution => error("no_solution", "해가 없습니다"),
        Kind::Expr | Kind::Solutions | Kind::Partial => match &a.expr {
            Some(e) => match evaluate_expr(e, env, units) {
                Value::Error { .. } => symbolic_record(Some(e), a, validity),
                v @ (Value::Quantity { .. } | Value::Complex { .. } | Value::Matrix { .. }) => with_dim(v, &a.dim, validity),
                // 유효성을 실을 수 없는 값(Bool·문자열·범위 등)은 검증 전(stale)·부분 표지가 사라지지 않게 레코드로 감싼다.
                v if validity == Validity::Complete => v,
                _ => symbolic_record(Some(e), a, validity),
            },
            None => symbolic_record(None, a, validity),
        },
    }
}

/// `Stmt::Symbolic` 한 문장의 평가(eval.rs 가 부른다).
pub(crate) fn evaluate(stmt: &Stmt, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    let Stmt::Symbolic { target, expr, keyword, args } = stmt else {
        return error("unsupported", "기호 문장이 아닙니다").into();
    };
    if !matches!(target, None | Some(Target::Name(_))) {
        return error("unsupported", "기호 평가의 대입 대상은 이름만 쓸 수 있습니다").into();
    }
    let Some(engine) = env.symbolic() else { return error("unsupported", NO_ENGINE).into() };
    if let Err(why) = engine.available() {
        return error("unsupported", why).into();
    }
    run_segments(engine, &segments(keyword, args), expr, env, units).into()
}

fn run_segments(engine: &dyn SymbolicEngine, segs: &[Segment], expr: &Expr, env: &dyn Environment, units: &UnitTable) -> Value {
    let mut symbols: BTreeMap<String, Dim> = BTreeMap::new();
    let kept: Vec<&String> = segs.iter().flat_map(|s| &s.vars).collect();
    let mut sub = |e: &Expr| -> Result<Expr, Value> {
        map_idents(e, &mut |n: &Name| {
            let Some(v) = env.lookup(n) else { return Ok(None) };
            if v.is_error() {
                return Err(v);
            }
            if kept.iter().any(|k| **k == n.to_string()) {
                if let Value::Quantity { meta, .. } = &v {
                    symbols.insert(n.to_string(), meta.dim.clone());
                }
                return Ok(None);
            }
            value_expr(n, &v).map(Some)
        })
    };
    let mut current = match sub(expr) {
        Ok(e) => e,
        Err(v) => return v,
    };
    let mut queries = Vec::new();
    for s in segs {
        let mut q = Query::new(&s.op, Expr::Inf);
        q.vars = s.vars.clone();
        q.mods = s.mods.clone();
        for a in &s.args {
            match sub(a) {
                Ok(e) => q.args.push(Arg::Expr(e)),
                Err(v) => return v,
            }
        }
        queries.push(q);
    }
    let scope = Scope { units, symbols };
    let mut stale = false;
    let mut last: Option<Answer> = None;
    for (i, mut q) in queries.into_iter().enumerate() {
        if i > 0 {
            // shortcut: 앞 키워드 결과가 무차원 식일 때만 이어 쓴다 — 단위 있는 중간 결과는 식으로 되돌릴 방법이 아직 없다.
            match last.take() {
                Some(a) if a.kind == Kind::Expr && a.dim.is_dimensionless() && a.expr.is_some() => current = a.expr.unwrap_or(Expr::Inf),
                Some(a) if a.kind != Kind::Expr => return to_value(&a, stale, env, units),
                _ => return error("unsupported", "단위가 있거나 식이 아닌 결과에는 키워드를 이어 쓸 수 없습니다"),
            }
        }
        q.expr = current.clone();
        match engine.run(&q, &scope, &|| env.cancelled()) {
            Ok(reply) => {
                stale |= reply.stale;
                last = Some(reply.answer);
            }
            Err(why) => return error("symbolic_failed", why),
        }
    }
    match last {
        Some(a) => to_value(&a, stale, env, units),
        None => error("unsupported", "계산할 키워드가 없습니다"),
    }
}
