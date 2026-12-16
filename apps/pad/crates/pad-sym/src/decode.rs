//! 결과 s-식 JSON → 패드 AST (정의서 9절: 기호 결과는 Rust 가 다시 파싱해 수치 계산에 이어 쓴다).
//!
//! 수치로 이어 쓸 수 있는 노드만 읽는다. `Piecewise`·집합·미평가 `Integral` 등은 `Err` — 호출자는 s-식 원본을 그대로 들고 있다.
//! 꼬리표(`{"dim":…}`)는 버린다 — 결과 차원은 `lib.rs` 의 `result_dim` 이 따로 정한다.
use pad_parse::ast::{BinOp, Expr, Implicit, Name, Piece, UnOp};
use pad_parse::{Kind, Source};
use serde_json::Value;

const MAX_DEPTH: usize = 128;

fn name_of(text: &str) -> Name {
    // 패드 철자(`x_1`, 그리스 문자)는 파서에 맡기고, 못 읽는 이름(`_z1` 등)은 통짜 조각으로 둔다.
    if let Ok(Source::Fragment(Expr::Ident(n))) = pad_parse::parse(text, Kind::Fragment)
        && n.to_string() == text
    {
        return n;
    }
    Name(vec![Piece { sub: false, text: text.to_string() }])
}

fn ident(text: &str) -> Expr {
    Expr::Ident(name_of(text))
}

fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    Expr::Binary(op, Box::new(a), Box::new(b))
}

fn call(name: &str, args: Vec<Expr>) -> Expr {
    Expr::Call(Box::new(ident(name)), args)
}

fn neg(e: Expr) -> Expr {
    Expr::Unary(UnOp::Neg, Box::new(e))
}

/// 부호 있는 정수 문자열 → AST.
fn int(text: &str) -> Result<Expr, String> {
    match text.strip_prefix('-') {
        Some(rest) if !rest.is_empty() => Ok(neg(Expr::Num(rest.to_string()))),
        _ if !text.is_empty() => Ok(Expr::Num(text.to_string())),
        _ => Err("빈 수 문자열".into()),
    }
}

pub(crate) fn decode(v: &Value) -> Result<Expr, String> {
    dec(v, 0)
}

fn dec(v: &Value, depth: usize) -> Result<Expr, String> {
    if depth > MAX_DEPTH {
        return Err("결과가 너무 깊습니다".into());
    }
    let node = v.as_array().filter(|a| a.first().is_some_and(Value::is_string)).ok_or("s-식 노드가 아닙니다")?;
    let head = node[0].as_str().unwrap_or_default();
    // 끝의 꼬리표 객체는 버린다.
    let mut rest = &node[1..];
    if rest.last().is_some_and(Value::is_object) {
        rest = &rest[..rest.len() - 1];
    }
    let text = |i: usize| rest.get(i).and_then(Value::as_str).ok_or_else(|| format!("{head} 노드의 문자열 인수가 없음"));
    let args = || rest.iter().map(|a| dec(a, depth + 1)).collect::<Result<Vec<_>, _>>();
    let fold = |op: BinOp| -> Result<Expr, String> {
        let mut it = args()?.into_iter();
        let first = it.next().ok_or_else(|| format!("{head} 의 인수가 없음"))?;
        Ok(it.fold(first, |acc, x| bin(op, acc, x)))
    };
    let two = |op: BinOp| -> Result<Expr, String> {
        match args()?.as_mut_slice() {
            [a, b] => Ok(bin(op, std::mem::replace(a, Expr::Inf), std::mem::replace(b, Expr::Inf))),
            _ => Err(format!("{head} 의 인수는 둘입니다")),
        }
    };
    match head {
        "Num" => int(text(0)?),
        "Rat" => {
            let (n, d) = (int(text(0)?)?, text(1)?);
            let (n, negative) = match n {
                Expr::Unary(UnOp::Neg, x) => (*x, true),
                x => (x, false),
            };
            let q = bin(BinOp::Div, n, Expr::Num(d.to_string()));
            Ok(if negative { neg(q) } else { q })
        }
        "Dec" => int(text(0)?),
        "Sym" => Ok(ident(text(0)?)),
        "Const" => match text(0)? {
            "pi" => Ok(ident("π")),
            "E" => Ok(ident("e")),
            "I" => Ok(Expr::Imag("1".into(), 'i')),
            "oo" => Ok(Expr::Inf),
            "-oo" => Ok(neg(Expr::Inf)),
            other => Err(format!("수치로 읽을 수 없는 상수: {other}")),
        },
        "Add" => fold(BinOp::Add),
        "Mul" => fold(BinOp::Mul(Implicit(false))),
        "Pow" => two(BinOp::Pow),
        "Equal" => two(BinOp::Eq),
        "NotEqual" => two(BinOp::Ne),
        "Lt" => two(BinOp::Lt),
        "Le" => two(BinOp::Le),
        "Gt" => two(BinOp::Gt),
        "Ge" => two(BinOp::Ge),
        "And" => fold(BinOp::And),
        "Or" => fold(BinOp::Or),
        "Not" => Ok(Expr::Unary(UnOp::Not, Box::new(args()?.pop().ok_or("Not 의 인수가 없음")?))),
        "log" => match args()?.as_mut_slice() {
            [x] => Ok(call("ln", vec![std::mem::replace(x, Expr::Inf)])),
            _ => Ok(call("log", args()?)),
        },
        "Abs" => Ok(call("abs", args()?)),
        "Max" => Ok(call("max", args()?)),
        "Min" => Ok(call("min", args()?)),
        "factorial" => Ok(Expr::Fact(Box::new(args()?.pop().ok_or("factorial 의 인수가 없음")?))),
        "Fn" => {
            let name = text(0)?;
            let a = rest[1..].iter().map(|a| dec(a, depth + 1)).collect::<Result<Vec<_>, _>>()?;
            Ok(call(name, a))
        }
        // 해 목록 → 열 벡터(Mathcad 의 solve 결과 모양).
        "List" => Ok(Expr::Matrix(args()?.into_iter().map(|x| vec![x]).collect())),
        // 패드 내장 이름과 SymPy 이름이 같은 함수들.
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "asin" | "acos" | "atan" | "acot" | "sinh" | "cosh" | "tanh" | "coth"
        | "asinh" | "acosh" | "atanh" | "exp" | "erf" | "erfc" | "gamma" | "sign" | "floor" | "re" | "im" | "atan2" => {
            Ok(call(head, args()?))
        }
        other => Err(format!("수치로 다시 읽을 수 없는 노드: {other}")),
    }
}
