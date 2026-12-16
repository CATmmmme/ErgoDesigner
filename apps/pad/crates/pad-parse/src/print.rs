//! 정본 텍스트 출력 — grammar.md §9 머리 '정본 서식': `:= ≡ = -> == + - to` 앞뒤 공백, `* / ^` 붙임,
//! 생략 곱 한 칸, `,` 뒤 한 칸. 괄호는 사용자가 쓴 것(`Paren`)과 우선순위상 꼭 필요한 것만.
use crate::ast::*;

/// 이항 연산자 순위(§2.1 표를 §10 EBNF 층으로): 높을수록 단단히 묶는다.
pub(crate) fn level(op: BinOp) -> u8 {
    match op {
        BinOp::Or | BinOp::Xor => 2,
        BinOp::And => 3,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => 5,
        BinOp::Add | BinOp::Sub => 6,
        BinOp::Mul(_) | BinOp::Div | BinOp::Cross => 7,
        BinOp::Pow => 9,
    }
}

/// 식의 층: 1 conv, 2 or, 3 and, 4 not, 5 cmp, 6 sum, 7 product, 8 unary, 9 power, 10 postfix, 11 primary.
pub(crate) fn prec(e: &Expr) -> u8 {
    match e {
        Expr::Conv(..) => 1,
        Expr::Binary(op, ..) => level(*op),
        Expr::Unary(UnOp::Not, _) => 4,
        Expr::Unary(..) => 8,
        Expr::Call(..) | Expr::Field(..) | Expr::Index(..) | Expr::Fact(_) => 10,
        _ => 11,
    }
}

fn sym(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => " + ",
        BinOp::Sub => " - ",
        BinOp::Mul(_) => "*",
        BinOp::Div => "/",
        BinOp::Cross => " × ",
        BinOp::Pow => "^",
        BinOp::Eq => " == ",
        BinOp::Ne => " != ",
        BinOp::Lt => " < ",
        BinOp::Le => " <= ",
        BinOp::Gt => " > ",
        BinOp::Ge => " >= ",
        BinOp::And => " and ",
        BinOp::Or => " or ",
        BinOp::Xor => " xor ",
    }
}

pub(crate) fn name(n: &Name) -> String {
    // 첨자 뒤에 본문이 이어지는 이름이면 첨자 모두 중괄호, 아니면 모두 없이(§3 "본문이 이어질 때만" + §9 #27 `H_{2}SO_{4}`).
    let braced = n.0.windows(2).any(|w| w[0].sub && !w[1].sub);
    let mut s = String::new();
    for p in &n.0 {
        match (p.sub, braced) {
            (true, true) => s += &format!("_{{{}}}", p.text),
            (true, false) => s += &format!("_{}", p.text),
            _ => s += &p.text,
        }
    }
    s
}

fn string(v: &str) -> String {
    let mut s = String::from('"');
    for c in v.chars() {
        match c {
            '"' => s += "\\\"",
            '\\' => s += "\\\\",
            '\n' => s += "\\n",
            '\t' => s += "\\t",
            c if (c as u32) < 0x20 => s += &format!("\\u{{{:x}}}", c as u32),
            c => s.push(c),
        }
    }
    s.push('"');
    s
}

fn child(e: &Expr, min: u8) -> String {
    let s = expr(e);
    if prec(e) < min { format!("({s})") } else { s }
}

fn list(v: &[Expr]) -> String {
    v.iter().map(expr).collect::<Vec<_>>().join(", ")
}

pub(crate) fn binder_name(b: Binder) -> &'static str {
    match b {
        Binder::Sum => "sum",
        Binder::Product => "product",
        Binder::Integral => "integral",
        Binder::Limit => "limit",
    }
}

pub(crate) fn expr(e: &Expr) -> String {
    match e {
        Expr::Num(t) => t.clone(),
        Expr::Imag(t, c) => format!("{t}{c}"),
        Expr::Str(v) => string(v),
        Expr::Ident(n) => name(n),
        Expr::Special(s) => s.clone(),
        Expr::Inf => "∞".into(),
        Expr::Paren(x) => format!("({})", expr(x)),
        Expr::Unary(UnOp::Neg, x) => format!("-{}", child(x, 8)),
        Expr::Unary(UnOp::Pos, x) => format!("+{}", child(x, 8)),
        Expr::Unary(UnOp::Not, x) => format!("not {}", child(x, 4)),
        Expr::Binary(BinOp::Pow, a, b) => format!("{}^{}", child(a, 10), child(b, 8)),
        Expr::Binary(BinOp::Mul(Implicit(true)), a, b) => format!("{} {}", child(a, 7), child(b, 9)),
        Expr::Binary(op, a, b) => {
            let l = level(*op);
            format!("{}{}{}", child(a, l), sym(*op), child(b, l + 1))
        }
        Expr::Call(f, a) => format!("{}({})", child(f, 10), list(a)),
        Expr::Field(base, key) => format!("{}.{}", child(base, 10), name(key)),
        Expr::Index(v, a) => format!("{}[{}]", child(v, 10), list(a)),
        Expr::Fact(x) => format!("{}!", child(x, 10)),
        Expr::Matrix(rows) => {
            format!("[{}]", rows.iter().map(|r| list(r)).collect::<Vec<_>>().join("; "))
        }
        Expr::Binder(b, a) => format!("{}({})", binder_name(*b), list(a)),
        Expr::Conv(x, u) => format!("{} to {}", child(x, 1), unit(u)),
    }
}

pub(crate) fn unit(u: &UnitExpr) -> String {
    let mut s = uterm(&u.first);
    for (op, t) in &u.rest {
        s += if *op == UOp::Mul { "*" } else { "/" };
        s += &uterm(t);
    }
    s
}

fn uterm(t: &UTerm) -> String {
    match t {
        UTerm::Num(n) => n.clone(),
        UTerm::Group(g) => format!("({})", unit(g)),
        UTerm::Name(n, e) => {
            let mut s = match n {
                UName::Ident(n) => name(n),
                UName::Special(s) => s.clone(),
            };
            match e {
                Some(UExp::Num { neg, text }) => s += &format!("^{}{text}", if *neg { "-" } else { "" }),
                Some(UExp::Ratio { neg, num, den }) => {
                    s += &format!("^({}{num}/{den})", if *neg { "-" } else { "" })
                }
                None => {}
            }
            s
        }
    }
}

fn target(t: &Target) -> String {
    match t {
        Target::Name(n) => name(n),
        Target::Func(f, ps) => format!("{}({})", name(f), ps.iter().map(name).collect::<Vec<_>>().join(", ")),
        Target::Index(v, i) => format!("{}[{}]", name(v), list(i)),
    }
}

fn rhs(r: &Rhs) -> String {
    match r {
        Rhs::Expr(e) => expr(e),
        Rhs::Range { start, next, end } => {
            let n = next.as_ref().map(|n| format!(", {}", child(n, 6))).unwrap_or_default();
            format!("{}{n}..{}", child(start, 6), child(end, 6))
        }
    }
}

fn show(s: &Option<Option<UnitExpr>>) -> String {
    match s {
        None => String::new(),
        Some(None) => " =".into(),
        Some(Some(u)) => format!(" = {}", unit(u)),
    }
}

pub(crate) fn stmt(s: &Stmt) -> String {
    match s {
        Stmt::Def { target: t, rhs: r, show: sh } => format!("{} := {}{}", target(t), rhs(r), show(sh)),
        Stmt::Global { name: n, rhs: r, show: sh } => format!("{} ≡ {}{}", name(n), rhs(r), show(sh)),
        Stmt::Eval { expr: e, unit: u } => {
            format!("{} ={}", expr(e), u.as_ref().map(|u| format!(" {}", unit(u))).unwrap_or_default())
        }
        Stmt::Symbolic { target: t, expr: e, keyword, args } => {
            let mut s = t.as_ref().map(|t| format!("{} := ", target(t))).unwrap_or_default();
            s += &format!("{} ->", expr(e));
            if let Some(k) = keyword {
                s += &format!(" {}", name(k));
                for a in args {
                    s += &format!(", {}", expr(a));
                }
            }
            s
        }
        Stmt::UnitDef { name: n, unit: u } => format!("unit {} := {}", name(n), unit(u)),
        Stmt::Clear(n) => format!("clear({})", name(n)),
    }
}
