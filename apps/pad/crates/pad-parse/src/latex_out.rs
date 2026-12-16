//! AST → LaTeX — grammar.md §8 표의 역방향, "AST 그대로(재묶기 없음)".
use crate::ast::*;
use crate::print::{level, prec};
use crate::Error;

type R = Result<String, Error>;

/// 그리스 문자 명령 ↔ 유니코드(§8 "`\pi` `\omega` … 그리스 전부"). 표에 없는 글자는 유니코드 그대로 낸다.
pub(crate) const GREEK: &[(&str, char)] = &[
    ("alpha", 'α'), ("beta", 'β'), ("gamma", 'γ'), ("delta", 'δ'), ("epsilon", 'ϵ'), ("varepsilon", 'ε'),
    ("zeta", 'ζ'), ("eta", 'η'), ("theta", 'θ'), ("vartheta", 'ϑ'), ("iota", 'ι'), ("kappa", 'κ'),
    ("lambda", 'λ'), ("mu", 'μ'), ("nu", 'ν'), ("xi", 'ξ'), ("pi", 'π'), ("varpi", 'ϖ'), ("rho", 'ρ'),
    ("varrho", 'ϱ'), ("sigma", 'σ'), ("varsigma", 'ς'), ("tau", 'τ'), ("upsilon", 'υ'), ("phi", 'ϕ'),
    ("varphi", 'φ'), ("chi", 'χ'), ("psi", 'ψ'), ("omega", 'ω'), ("Gamma", 'Γ'), ("Delta", 'Δ'),
    ("Theta", 'Θ'), ("Lambda", 'Λ'), ("Xi", 'Ξ'), ("Pi", 'Π'), ("Sigma", 'Σ'), ("Upsilon", 'Υ'),
    ("Phi", 'Φ'), ("Psi", 'Ψ'), ("Omega", 'Ω'),
];

/// LaTeX 함수 명령으로 내보내는 이름(§8 "`\sin` `\cos` `\tan` `\ln` `\log` `\exp` 등").
pub(crate) const OPS: &[&str] = &[
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "coth",
    "ln", "lg", "log", "exp", "det",
];

fn chars(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match GREEK.iter().find(|g| g.1 == c) {
            Some((n, _)) => o += &format!("\\{n} "),
            None => o.push(c),
        }
    }
    o
}

pub(crate) fn name_inner(n: &Name) -> String {
    n.0.iter()
        .map(|p| if p.sub { format!("_{{{}}}", chars(&p.text).replace('_', "\\_")) } else { chars(&p.text) })
        .collect()
}

fn num(t: &str) -> String {
    let radix = ["0x", "0b", "0o"].iter().any(|p| t.starts_with(p));
    if radix || t.contains(['e', 'E']) { format!("\\pnum{{{t}}}") } else { t.to_string() }
}

/// `\text` 안에서 단어 명령으로 쓰는 글자(LaTeX 표준 텍스트 기호).
pub(crate) const TEXT_WORDS: &[(char, &str)] =
    &[('\\', "textbackslash"), ('^', "textasciicircum"), ('~', "textasciitilde")];

/// 문자값 → `\text{…}`(§8 "LaTeX escape → 역순"). 특수 문자는 LaTeX 표준 텍스트 escape, 제어 문자는 오류.
fn text(v: &str) -> R {
    let mut s = String::from("\\text{");
    for c in v.chars() {
        match c {
            '{' | '}' | '%' | '&' | '#' | '$' | '_' => {
                s.push('\\');
                s.push(c);
            }
            c if (c as u32) < 0x20 => return Err(Error::new("문자열의 제어 문자·줄바꿈은 LaTeX 로 낼 수 없다", (0, 0))),
            c => match TEXT_WORDS.iter().find(|t| t.0 == c) {
                Some((_, w)) => s += &format!("\\{w}{{}}"),
                None => s.push(c),
            },
        }
    }
    s.push('}');
    Ok(s)
}

fn single(n: &Name) -> Option<&str> {
    match n.0.as_slice() {
        [p] if !p.sub => Some(&p.text),
        _ => None,
    }
}

pub(crate) struct Out<'a> {
    pub is_unit: &'a dyn Fn(&Name) -> bool,
}

impl Out<'_> {
    fn name(&self, n: &Name) -> String {
        let s = name_inner(n);
        if (self.is_unit)(n) { format!("\\mathrm{{{s}}}") } else { s }
    }

    /// 우선순위상 텍스트에 괄호가 필요한 자리는 `\left(…\right)`.
    fn child(&self, e: &Expr, min: u8) -> R {
        let s = self.expr(e)?;
        Ok(if prec(e) < min { format!("\\left({s}\\right)") } else { s })
    }

    /// 구조가 묶어 주는 자리(`\frac` 분자·분모, 지수): 텍스트가 어차피 넣을 괄호면 벗긴다.
    fn bare(&self, e: &Expr, min: u8) -> R {
        match e {
            Expr::Paren(x) if prec(x) < min => self.expr(x),
            _ => self.expr(e),
        }
    }

    fn list(&self, v: &[Expr]) -> R {
        Ok(v.iter().map(|e| self.expr(e)).collect::<Result<Vec<_>, _>>()?.join(","))
    }

    fn head(&self, n: &Name) -> String {
        match single(n) {
            Some(s) if OPS.contains(&s) => format!("\\{s} "),
            Some(s) if s.chars().count() > 1 && !(self.is_unit)(n) => format!("\\operatorname{{{}}}", chars(s)),
            _ => self.name(n),
        }
    }

    pub(crate) fn expr(&self, e: &Expr) -> R {
        Ok(match e {
            Expr::Num(t) => num(t),
            Expr::Imag(t, c) => format!("{}{c}", num(t)),
            Expr::Str(v) => text(v)?,
            Expr::Ident(n) => self.name(n),
            Expr::Special(s) if s == "%" || s == "$" => format!("\\{s}"),
            Expr::Special(s) => format!("\\mathrm{{{s}}}"),
            Expr::Inf => "\\infty ".into(),
            Expr::Paren(x) => format!("\\left({}\\right)", self.expr(x)?),
            Expr::Unary(UnOp::Neg, x) => format!("-{}", self.child(x, 8)?),
            Expr::Unary(UnOp::Pos, x) => format!("+{}", self.child(x, 8)?),
            Expr::Unary(UnOp::Not, x) => format!("\\lnot {}", self.child(x, 4)?),
            Expr::Binary(BinOp::Pow, a, b) => format!("{}^{{{}}}", self.child(a, 10)?, self.bare(b, 8)?),
            Expr::Binary(BinOp::Div, a, b) => format!("\\frac{{{}}}{{{}}}", self.bare(a, 7)?, self.bare(b, 8)?),
            Expr::Binary(BinOp::Mul(Implicit(true)), a, b) => format!("{}\\,{}", self.child(a, 7)?, self.child(b, 9)?),
            Expr::Binary(op, a, b) => {
                let s = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul(_) => "\\cdot ",
                    BinOp::Cross => "\\times ",
                    BinOp::Eq => "\\pbeq ",
                    BinOp::Ne => "\\ne ",
                    BinOp::Lt => "<",
                    BinOp::Le => "\\le ",
                    BinOp::Gt => ">",
                    BinOp::Ge => "\\ge ",
                    BinOp::And => "\\land ",
                    BinOp::Or => "\\lor ",
                    _ => "\\veebar ",
                };
                let l = level(*op);
                format!("{}{s}{}", self.child(a, l)?, self.child(b, l + 1)?)
            }
            Expr::Call(f, a) => {
                let special = match (&**f, a.as_slice()) {
                    (Expr::Ident(n), [x]) if single(n) == Some("sqrt") => Some(format!("\\sqrt{{{}}}", self.expr(x)?)),
                    (Expr::Ident(n), [x, k]) if single(n) == Some("root") => {
                        Some(format!("\\sqrt[{}]{{{}}}", self.expr(k)?, self.expr(x)?))
                    }
                    (Expr::Ident(n), [x]) if single(n) == Some("abs") => {
                        Some(format!("\\left\\lvert {}\\right\\rvert ", self.expr(x)?))
                    }
                    (Expr::Ident(n), [x]) if single(n) == Some("transpose") => Some(format!("\\ptr{{{}}}", self.expr(x)?)),
                    _ => None,
                };
                match special {
                    Some(s) => s,
                    None => {
                        let h = match &**f {
                            Expr::Ident(n) => self.head(n),
                            f => self.child(f, 10)?,
                        };
                        format!("{h}\\left({}\\right)", self.list(a)?)
                    }
                }
            }
            Expr::Field(base, key) => format!("{}.\\mathrm{{{}}}", self.child(base, 10)?, name_inner(key)),
            Expr::Index(v, a) => {
                let b = match &**v {
                    Expr::Ident(n) => self.name(n),
                    v => self.child(v, 10)?,
                };
                format!("{b}\\left\\lbrack {}\\right\\rbrack ", self.list(a)?)
            }
            Expr::Fact(x) => format!("{}!", self.child(x, 10)?),
            Expr::Matrix(rows) => {
                let rows = rows
                    .iter()
                    .map(|r| Ok(r.iter().map(|c| self.expr(c)).collect::<Result<Vec<_>, Error>>()?.join("&")))
                    .collect::<Result<Vec<_>, Error>>()?;
                format!("\\begin{{pmatrix}}{}\\end{{pmatrix}}", rows.join("\\\\"))
            }
            Expr::Binder(b, a) => self.binder(*b, a)?,
            Expr::Conv(x, u) => format!("{}\\pto {}", self.child(x, 1)?, self.unit(u)),
        })
    }

    /// 바인더는 전체와 본문을 `{…}` 로 감싸 본문 끝을 분명히 한다(가져오기가 그 묶음을 본문으로 읽는다).
    fn binder(&self, b: Binder, a: &[Expr]) -> R {
        let (Some(Expr::Ident(v)), Some(body)) = (a.get(1), a.first()) else {
            return Err(Error::new("바인더의 둘째 인자는 이름이어야 한다", (0, 0)));
        };
        let v = name_inner(v);
        let body = self.expr(body)?;
        let lo_hi = |cmd: &str| -> R {
            Ok(match a {
                [_, _, lo, hi] => format!("\\{cmd}_{{{v}={}}}^{{{}}}", self.expr(lo)?, self.expr(hi)?),
                _ => format!("\\{cmd}_{{{v}}}"),
            })
        };
        Ok(match b {
            Binder::Sum => format!("{{{}{{{body}}}}}", lo_hi("sum")?),
            Binder::Product => format!("{{{}{{{body}}}}}", lo_hi("prod")?),
            Binder::Integral => {
                let lim = match a {
                    [_, _, lo, hi] => format!("_{{{}}}^{{{}}}", self.expr(lo)?, self.expr(hi)?),
                    _ => String::new(),
                };
                format!("{{\\int{lim}{{{body}}}\\,d{v}}}")
            }
            Binder::Limit => match a {
                [_, _, at] => format!("{{\\lim_{{{v}\\to {}}}{{{body}}}}}", self.expr(at)?),
                _ => return Err(Error::new("limit 인자는 셋", (0, 0))),
            },
        })
    }

    fn unit(&self, u: &UnitExpr) -> String {
        let mut acc = self.uterm(&u.first, false);
        for (op, t) in &u.rest {
            acc = match op {
                UOp::Mul => format!("{acc}\\cdot {}", self.uterm(t, true)),
                UOp::Div => format!("\\frac{{{acc}}}{{{}}}", self.uterm(t, false)),
            };
        }
        acc
    }

    fn uterm(&self, t: &UTerm, mul_pos: bool) -> String {
        match t {
            UTerm::Num(n) => num(n),
            UTerm::Group(g) if mul_pos => format!("\\left({}\\right)", self.unit(g)),
            UTerm::Group(g) => self.unit(g),
            UTerm::Name(n, e) => {
                let mut s = match n {
                    UName::Ident(n) => format!("\\mathrm{{{}}}", name_inner(n)),
                    UName::Special(p) if p == "%" || p == "$" => format!("\\{p}"),
                    UName::Special(p) => format!("\\mathrm{{{p}}}"),
                };
                let sign = |neg: &bool| if *neg { "-" } else { "" };
                match e {
                    Some(UExp::Num { neg, text }) => s += &format!("^{{{}{}}}", sign(neg), num(text)),
                    Some(UExp::Ratio { neg, num, den }) => s += &format!("^{{{}\\frac{{{num}}}{{{den}}}}}", sign(neg)),
                    None => {}
                }
                s
            }
        }
    }

    fn target(&self, t: &Target) -> R {
        Ok(match t {
            Target::Name(n) => self.name(n),
            Target::Func(f, ps) => {
                format!("{}\\left({}\\right)", self.head(f), ps.iter().map(|p| self.name(p)).collect::<Vec<_>>().join(","))
            }
            Target::Index(v, i) => format!("{}\\left\\lbrack {}\\right\\rbrack ", self.name(v), self.list(i)?),
        })
    }

    fn rhs(&self, r: &Rhs) -> R {
        Ok(match r {
            Rhs::Expr(e) => self.expr(e)?,
            Rhs::Range { start, next, end } => {
                let n = match next {
                    Some(n) => format!(",{}", self.child(n, 6)?),
                    None => String::new(),
                };
                format!("{}{n}..{}", self.child(start, 6)?, self.child(end, 6)?)
            }
        })
    }

    fn show(&self, s: &Option<Option<UnitExpr>>) -> String {
        match s {
            None => String::new(),
            Some(None) => "=".into(),
            Some(Some(u)) => format!("={}", self.unit(u)),
        }
    }

    pub(crate) fn stmt(&self, s: &Stmt) -> R {
        Ok(match s {
            Stmt::Def { target, rhs, show } => {
                format!("{}\\mathrel{{\\coloneq}}{}{}", self.target(target)?, self.rhs(rhs)?, self.show(show))
            }
            Stmt::Global { name, rhs, show } => format!("{}\\equiv {}{}", self.name(name), self.rhs(rhs)?, self.show(show)),
            Stmt::Eval { expr, unit } => {
                format!("{}={}", self.expr(expr)?, unit.as_ref().map(|u| self.unit(u)).unwrap_or_default())
            }
            Stmt::Symbolic { target, expr, keyword, args } => {
                let mut s = match target {
                    Some(t) => format!("{}\\mathrel{{\\coloneq}}", self.target(t)?),
                    None => String::new(),
                };
                s += &format!("{}\\to ", self.expr(expr)?);
                if let Some(k) = keyword {
                    s += &name_inner(k);
                    for a in args {
                        s += &format!(",{}", self.expr(a)?);
                    }
                }
                s
            }
            Stmt::UnitDef { name, unit } => {
                format!("\\operatorname{{unit}}\\;\\mathrm{{{}}}\\mathrel{{\\coloneq}}{}", name_inner(name), self.unit(unit))
            }
            Stmt::Clear(n) => format!("\\operatorname{{clear}}\\left({}\\right)", self.name(n)),
        })
    }
}
