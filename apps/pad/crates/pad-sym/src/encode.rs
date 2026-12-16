//! 패드 AST → s-식 JSON (design-plan 4절, docs/symbolic-keywords.md 1.2·8절).
//!
//! 단위·차원은 여기(Rust)서 책임진다: 항마다 `pad_units::Meta` 로 차원을 검사하고(합의 차원 불일치·초월함수 인자 등은 SymPy 에 가기 전에 오류),
//! 단위는 SI 기준 계수(`Num`/`Rat` 문자열)로 바꿔 보낸다. 변수(`Scope::symbols`)는 `["Sym", 이름, {"dim": …}]` 꼬리표를 달아 보낸다.
//! 수는 JSON 수(f64)가 아니라 문자열 노드로 — 소수 리터럴도 정확한 유리수로 읽는다(`0.5` → `Rat 5/10`, 정의서 1.2-2 `[사용자 2026-11-09]`).
use pad_parse::ast::{BinOp, Expr, UnOp};
use pad_units::{Affine, Dim, Meta, Ratio, UnitTable, exponent};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// 식 한 개의 최대 깊이. pad-parse 의 MAX_DEPTH(64)보다 넉넉히 둔 방어선 [사용자 2026-11-09].
const MAX_DEPTH: usize = 128;
/// 수 철자의 자릿수·지수 상한 — 파이썬 `int(str)` 4300 자리 제한 안쪽 [사용자 2026-11-09].
const MAX_DIGITS: usize = 1000;

/// 이름 해소에 쓰는 환경. `symbols` 가 단위 표보다 먼저다(사용자 변수가 단위 이름을 가림, UnitTable 주석).
pub struct Scope<'a> {
    pub units: &'a UnitTable,
    /// 기호 이름 → 차원. 무차원 변수는 `Dim::default()`. 여기 없는 이름은 단위가 아니면 무차원 자유 기호다.
    pub symbols: BTreeMap<String, Dim>,
}

/// 축 이름 — 파일·IPC 계약 L M T Θ I N J $ 순서(pad-units `Axis`).
const AXES: [&str; 8] = ["L", "M", "T", "Θ", "I", "N", "J", "$"];

/// `{"dim":{"L":1,"T":-2}}` 꼴. 분수 지수는 f64.
pub(crate) fn dim_tag(dim: &Dim) -> Value {
    let mut map = serde_json::Map::new();
    for (name, e) in AXES.iter().zip(dim.exponents()) {
        if *e.numer() != 0 {
            let v = if *e.denom() == 1 { json!(*e.numer()) } else { json!(f64::from(*e.numer()) / f64::from(*e.denom())) };
            map.insert((*name).to_string(), v);
        }
    }
    json!({ "dim": map })
}

pub(crate) fn ratio_of(e: &Expr) -> Option<Ratio<i32>> {
    match e {
        Expr::Paren(x) => ratio_of(x),
        Expr::Unary(UnOp::Neg, x) => ratio_of(x).map(|r| -r),
        Expr::Unary(UnOp::Pos, x) => ratio_of(x),
        Expr::Num(s) => {
            let (n, d) = decimal(s).ok()?;
            exponent(n.parse().ok()?, d.parse().ok()?).ok()
        }
        Expr::Binary(BinOp::Div, a, b) => {
            let (a, b) = (ratio_of(a)?, ratio_of(b)?);
            (*b.numer() != 0).then(|| a / b)
        }
        _ => None,
    }
}

/// 십진 철자 → (분자, 분모) 문자열(약분 안 함, SymPy 가 약분). `12`, `.5`, `1.5e-3` 만. 진법 철자는 거부.
pub(crate) fn decimal(text: &str) -> Result<(String, String), String> {
    let (mant, exp) = match text.find(['e', 'E']) {
        Some(i) => (&text[..i], text[i + 1..].parse::<i64>().map_err(|_| format!("수 철자를 읽을 수 없음: {text}"))?),
        None => (text, 0),
    };
    let (ip, fp) = mant.split_once('.').unwrap_or((mant, ""));
    let ok = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if !ok(ip) || !ok(fp) || (ip.is_empty() && fp.is_empty()) {
        return Err(format!("지원하지 않는 수 철자: {text}"));
    }
    let digits = format!("{ip}{fp}");
    let digits = digits.trim_start_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    let scale = exp - fp.len() as i64;
    if scale.unsigned_abs() as usize > MAX_DIGITS || digits.len() > MAX_DIGITS {
        return Err("수가 너무 큽니다".into());
    }
    let zeros = "0".repeat(scale.unsigned_abs() as usize);
    Ok(if scale >= 0 { (format!("{digits}{zeros}"), "1".into()) } else { (digits.into(), format!("1{zeros}")) })
}

fn number(text: &str) -> Result<Value, String> {
    let (n, d) = decimal(text)?;
    Ok(if d == "1" { json!(["Num", n]) } else { json!(["Rat", n, d]) })
}

/// f64 단위 배율 → 정확한 수 노드. `{:e}` 의 최단 표현으로 읽어 `0.0254` 가 `254/10000` 이 되게 한다.
fn factor(f: f64) -> Result<Value, String> {
    number(&format!("{f:e}"))
}

pub(crate) fn neg(v: Value) -> Value {
    json!(["Mul", ["Num", "-1"], v])
}

pub(crate) fn is_identifier(s: &str) -> bool {
    let mut it = s.chars();
    it.next().is_some_and(|c| c.is_alphabetic() || c == '_') && it.all(|c| c.is_alphanumeric() || c == '_')
}

/// 인수가 모두 무차원인 함수 → s-식 머리. 정의서 7절/`HEADS` 와 같은 이름.
fn dimensionless_fn(name: &str) -> Option<&'static str> {
    Some(match name {
        "sin" => "sin", "cos" => "cos", "tan" => "tan", "cot" => "cot", "sec" => "sec", "csc" => "csc",
        "asin" => "asin", "acos" => "acos", "atan" => "atan", "acot" => "acot",
        "sinh" => "sinh", "cosh" => "cosh", "tanh" => "tanh", "coth" => "coth",
        "asinh" => "asinh", "acosh" => "acosh", "atanh" => "atanh",
        "exp" => "exp", "ln" => "log", "erf" => "erf", "erfc" => "erfc", "gamma" => "gamma",
        _ => return None,
    })
}

pub(crate) struct Encoded {
    pub node: Value,
    pub meta: Meta,
}

pub(crate) fn encode(e: &Expr, scope: &Scope) -> Result<Encoded, String> {
    enc(e, scope, 0).map(|(node, meta)| Encoded { node, meta })
}

fn unit_err(e: pad_units::UnitError) -> String {
    format!("단위 오류: {e}")
}

fn enc(e: &Expr, sc: &Scope, depth: usize) -> Result<(Value, Meta), String> {
    if depth > MAX_DEPTH {
        return Err("식이 너무 깊습니다".into());
    }
    let sub = |x: &Expr| enc(x, sc, depth + 1);
    let plain = Meta::default();
    match e {
        Expr::Num(s) => Ok((number(s)?, plain)),
        Expr::Imag(s, _) => Ok((json!(["Mul", number(s)?, ["Const", "I"]]), plain)),
        Expr::Inf => Ok((json!(["Const", "oo"]), plain)),
        Expr::Paren(x) => sub(x),
        Expr::Str(_) => Err("문자열은 기호 계산에 쓸 수 없습니다".into()),
        Expr::Special(s) => match sc.units.lookup(s.as_str()) {
            Ok(u) => unit_node(u),
            Err(_) if s == "%" => Ok((json!(["Rat", "1", "100"]), plain)),
            Err(_) if s == "°" => Ok((json!(["Mul", ["Const", "pi"], ["Rat", "1", "180"]]), plain)),
            Err(_) => Err(format!("기호 계산에서 지원하지 않는 단위 표지: {s}")),
        },
        Expr::Ident(name) => {
            let text = name.to_string();
            if let Some(dim) = sc.symbols.get(&text) {
                return Ok((sym(&text, dim)?, Meta::linear(dim.clone())));
            }
            match text.as_str() {
                "π" => return Ok((json!(["Const", "pi"]), plain)),
                "e" if !sc.units.is_unit("e") => return Ok((json!(["Const", "E"]), plain)),
                _ => {}
            }
            match sc.units.lookup(&text) {
                Ok(u) => unit_node(u),
                Err(_) => Ok((sym(&text, &Dim::default())?, plain)),
            }
        }
        Expr::Unary(UnOp::Neg, x) => sub(x).map(|(n, m)| (neg(n), m)),
        Expr::Unary(UnOp::Pos, x) => sub(x),
        Expr::Unary(UnOp::Not, x) => sub(x).map(|(n, _)| (json!(["Not", n]), plain)),
        Expr::Binary(op, a, b) => {
            // 지수는 차원 규칙이 달라 먼저 처리한다.
            if *op == BinOp::Pow {
                return pow(a, b, sc, depth);
            }
            let (an, am) = sub(a)?;
            let (bn, bm) = sub(b)?;
            let cmp = |head: &str| am.compare(&bm).map(|()| (json!([head, an, bn]), plain.clone())).map_err(unit_err);
            match op {
                BinOp::Add => am.add(&bm).map(|m| (json!(["Add", an, bn]), m)).map_err(unit_err),
                BinOp::Sub => am.sub(&bm).map(|m| (json!(["Add", an, neg(bn)]), m)).map_err(unit_err),
                BinOp::Mul(_) => am.mul(&bm).map(|m| (json!(["Mul", an, bn]), m)).map_err(unit_err),
                BinOp::Div => am.div(&bm).map(|m| (json!(["Mul", an, ["Pow", bn, -1]]), m)).map_err(unit_err),
                BinOp::Eq => cmp("Equal"),
                BinOp::Ne => cmp("NotEqual"),
                BinOp::Lt => cmp("Lt"),
                BinOp::Le => cmp("Le"),
                BinOp::Gt => cmp("Gt"),
                BinOp::Ge => cmp("Ge"),
                BinOp::And => Ok((json!(["And", an, bn]), plain)),
                BinOp::Or => Ok((json!(["Or", an, bn]), plain)),
                BinOp::Cross | BinOp::Xor | BinOp::Pow => Err("이 연산자는 기호 계산에서 아직 지원하지 않습니다".into()),
            }
        }
        Expr::Fact(x) => {
            let (n, m) = sub(x)?;
            need_dimensionless(&m, "!")?;
            Ok((json!(["factorial", n]), plain))
        }
        Expr::Call(f, args) => {
            let mut head = &**f;
            while let Expr::Paren(inner) = head {
                head = inner;
            }
            match head {
                Expr::Ident(name) if !matches!(**f, Expr::Paren(_)) => call(&name.to_string(), args, sc, depth),
                // `(3 m)(4 m)` — 함수가 아닌 앞쪽은 곱이다(괄호 묶음 뒤의 괄호).
                _ => {
                    let (mut node, mut meta) = sub(f)?;
                    for a in args {
                        let (n, m) = sub(a)?;
                        meta = meta.mul(&m).map_err(unit_err)?;
                        node = json!(["Mul", node, n]);
                    }
                    Ok((node, meta))
                }
            }
        }
        _ => Err("이 식 종류는 기호 계산에서 아직 지원하지 않습니다".into()),
    }
}

fn sym(name: &str, dim: &Dim) -> Result<Value, String> {
    if !is_identifier(name) {
        return Err(format!("기호 이름으로 쓸 수 없음: {name}"));
    }
    Ok(if dim.is_dimensionless() { json!(["Sym", name]) } else { json!(["Sym", name, dim_tag(dim)]) })
}

/// 선형 단위만(오프셋이 있는 °C·°F 등은 기호 식에서 못 쓴다). SI 배율을 수로 넣는다.
fn unit_node(u: &pad_units::Unit) -> Result<(Value, Meta), String> {
    if u.offset != 0.0 || u.affine != Affine::None {
        return Err(format!("기호 계산에서 지원하지 않는 단위(온도 오프셋): {}", u.name));
    }
    Ok((factor(u.factor)?, u.meta()))
}

fn need_dimensionless(m: &Meta, what: &str) -> Result<(), String> {
    if m.dim.is_dimensionless() { Ok(()) } else { Err(format!("{what} 의 인자는 무차원이어야 합니다")) }
}

fn pow(a: &Expr, b: &Expr, sc: &Scope, depth: usize) -> Result<(Value, Meta), String> {
    let (an, am) = enc(a, sc, depth + 1)?;
    let (bn, bm) = enc(b, sc, depth + 1)?;
    need_dimensionless(&bm, "지수")?;
    let meta = if am.dim.is_dimensionless() {
        am
    } else {
        let r = ratio_of(b).ok_or("단위가 있는 값의 지수는 수 리터럴이어야 합니다")?;
        am.pow(r).map_err(unit_err)?
    };
    Ok((json!(["Pow", an, bn]), meta))
}

fn call(name: &str, args: &[Expr], sc: &Scope, depth: usize) -> Result<(Value, Meta), String> {
    let sub = |x: &Expr| enc(x, sc, depth + 1);
    let plain = Meta::default();
    if let Some(dim) = sc.symbols.get(name) {
        // 선언된 미지 함수 y(x) — 결과 차원은 선언대로, 인수는 무엇이든 받는다(ODE).
        if args.is_empty() || !is_identifier(name) {
            return Err(format!("함수 {name} 의 인수가 필요합니다"));
        }
        let mut out = vec![json!("Fn"), json!(name)];
        for a in args {
            out.push(sub(a)?.0);
        }
        return Ok((Value::Array(out), Meta::linear(dim.clone())));
    }
    let one = || -> Result<(Value, Meta), String> {
        match args {
            [x] => sub(x),
            _ => Err(format!("{name} 의 인수는 하나입니다")),
        }
    };
    if let Some(head) = dimensionless_fn(name) {
        let (n, m) = one()?;
        need_dimensionless(&m, name)?;
        return Ok((json!([head, n]), plain));
    }
    match name {
        "sqrt" => {
            let (n, m) = one()?;
            let half = exponent(1, 2).map_err(unit_err)?;
            Ok((json!(["Pow", n, ["Rat", "1", "2"]]), m.pow(half).map_err(unit_err)?))
        }
        "abs" => one().map(|(n, m)| (json!(["Abs", n]), m)),
        "log" => match args {
            [x] => {
                let (n, m) = sub(x)?;
                need_dimensionless(&m, "log")?;
                Ok((json!(["log", n, ["Num", "10"]]), plain))
            }
            [x, b] => {
                let ((n, m), (bn, bm)) = (sub(x)?, sub(b)?);
                need_dimensionless(&m, "log")?;
                need_dimensionless(&bm, "log 밑")?;
                Ok((json!(["log", n, bn]), plain))
            }
            _ => Err("log 의 인수는 하나 또는 둘입니다".into()),
        },
        "min" | "max" => {
            let head = if name == "min" { "Min" } else { "Max" };
            let mut nodes = vec![json!(head)];
            let mut meta: Option<Meta> = None;
            for a in args {
                let (n, m) = sub(a)?;
                meta = Some(match meta {
                    Some(prev) => prev.add(&m).map_err(unit_err)?,
                    None => m,
                });
                nodes.push(n);
            }
            Ok((Value::Array(nodes), meta.ok_or("인수가 필요합니다")?))
        }
        _ => Err(format!("기호 계산에서 모르는 함수: {name}")),
    }
}
