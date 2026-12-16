//! 수식 AST → 중립 수식 나무 → OMML(docx)·MathML(HTML) 글. LaTeX·Markdown 은 `pad_parse::to_latex` 를 쓴다(`standard_latex` 로 사용자 매크로만 바꿈).
//! OMML 요소: ECMA-376 Part 1 22.1절(https://webapp.docx4java.org/OnlineDemo/ecma376/SharedML/) — `m:oMathPara`·`m:oMath`·`m:r`/`m:t`·`m:f`(`m:num`·`m:den`)
//! ·`m:sSup`/`m:sSub`/`m:sSubSup`(`m:e`·`m:sub`·`m:sup`)·`m:rad`(`m:radPr/m:degHide`·`m:deg`·`m:e`)·`m:d`(`m:dPr/m:begChr`·`m:endChr`, `m:e`)·`m:m`(`m:mr`·`m:e`).
//! MathML 은 MathML Core 요소만(https://www.w3.org/TR/mathml-core/): `mrow`·`mi`·`mn`·`mo`·`mfrac`·`msub`·`msup`·`msubsup`·`msqrt`·`mroot`·`mtable`·`mtr`·`mtd`. `mfenced` 는 없어 `mo` 괄호.
use super::esc;
use pad_parse::{BinOp, Binder, Expr, Implicit, Kind, Rhs, Source, Stmt, Target, UExp, UName, UOp, UTerm, UnOp, UnitExpr, latex_to_text, parse};

#[derive(Clone, Debug, PartialEq)]
pub enum M {
    Row(Vec<M>),
    /// 이탤릭 이름.
    Ident(String),
    Num(String),
    Op(String),
    /// 세운 글자(함수·단위·글).
    Text(String),
    Frac(Box<M>, Box<M>),
    /// 밑, 아래 첨자, 위 첨자.
    Script(Box<M>, Option<Box<M>>, Option<Box<M>>),
    /// 차수(없으면 제곱근), 속.
    Root(Option<Box<M>>, Box<M>),
    Fence(&'static str, &'static str, Box<M>),
    Matrix(Vec<Vec<M>>),
}

fn b(m: M) -> Box<M> {
    Box::new(m)
}

fn op(s: &str) -> M {
    M::Op(s.into())
}

/// 행 안의 행은 펴고, 하나뿐이면 그 하나.
fn row(parts: Vec<M>) -> M {
    let mut v = Vec::new();
    for m in parts {
        match m {
            M::Row(inner) => v.extend(inner),
            m => v.push(m),
        }
    }
    if v.len() == 1 { v.remove(0) } else { M::Row(v) }
}

pub fn of_source(src: &Source) -> Option<M> {
    match src {
        Source::Fragment(e) => expr(e),
        Source::Statement(s) => stmt(s),
    }
}

/// LaTeX 조각(글 안 수식) → 나무. 부분집합 밖이면 None.
pub fn of_latex(latex: &str) -> Option<M> {
    let text = latex_to_text(latex, Kind::Fragment).ok()?;
    of_source(&parse(&text, Kind::Fragment).ok()?)
}

fn stmt(s: &Stmt) -> Option<M> {
    Some(match s {
        Stmt::Def { target, rhs, show } => row(vec![target_m(target)?, op(":="), rhs_m(rhs)?, show_m(show)]),
        Stmt::Global { name: n, rhs, show } => row(vec![name(n), op("≡"), rhs_m(rhs)?, show_m(show)]),
        Stmt::Eval { expr: e, unit: u } => row(vec![expr(e)?, op("="), u.as_ref().map_or(M::Row(vec![]), unit)]),
        // shortcut: 기호 계산·단위 정의·지우기는 나무로 안 옮긴다(HTML·docx 는 선형 글), 필요하면 여기에 갈래를 더한다.
        Stmt::Symbolic { .. } | Stmt::UnitDef { .. } | Stmt::Clear(_) => return None,
    })
}

fn show_m(s: &Option<Option<UnitExpr>>) -> M {
    match s {
        None => M::Row(vec![]),
        Some(None) => op("="),
        Some(Some(u)) => row(vec![op("="), unit(u)]),
    }
}

fn target_m(t: &Target) -> Option<M> {
    Some(match t {
        Target::Name(n) => name(n),
        Target::Func(f, ps) => row(vec![name(f), M::Fence("(", ")", b(join(ps.iter().map(name).collect())))]),
        Target::Index(v, i) => row(vec![name(v), M::Fence("[", "]", b(list(i)?))]),
    })
}

fn rhs_m(r: &Rhs) -> Option<M> {
    Some(match r {
        Rhs::Expr(e) => expr(e)?,
        Rhs::Range { start, next, end } => {
            let mut v = vec![expr(start)?];
            if let Some(n) = next {
                v.extend([op(","), expr(n)?]);
            }
            v.extend([op(".."), expr(end)?]);
            row(v)
        }
    })
}

fn join(parts: Vec<M>) -> M {
    let mut v = Vec::new();
    for (i, m) in parts.into_iter().enumerate() {
        if i > 0 {
            v.push(op(","));
        }
        v.push(m);
    }
    row(v)
}

fn list(v: &[Expr]) -> Option<M> {
    Some(join(v.iter().map(expr).collect::<Option<Vec<_>>>()?))
}

fn name(n: &pad_parse::Name) -> M {
    let mut out: Vec<M> = Vec::new();
    for p in &n.0 {
        if p.sub {
            let base = out.pop().unwrap_or(M::Row(vec![]));
            out.push(M::Script(b(base), Some(b(M::Ident(p.text.clone()))), None));
        } else {
            out.push(M::Ident(p.text.clone()));
        }
    }
    row(out)
}

fn single(n: &pad_parse::Name) -> Option<&str> {
    match n.0.as_slice() {
        [p] if !p.sub => Some(&p.text),
        _ => None,
    }
}

/// 분수 분자·분모, 지수는 구조가 묶어 주므로 사용자 괄호를 벗긴다.
fn strip(e: &Expr) -> Option<M> {
    match e {
        Expr::Paren(x) => expr(x),
        e => expr(e),
    }
}

fn expr(e: &Expr) -> Option<M> {
    Some(match e {
        Expr::Num(t) => M::Num(t.clone()),
        Expr::Imag(t, c) => row(vec![M::Num(t.clone()), M::Ident(c.to_string())]),
        Expr::Str(v) => M::Text(v.clone()),
        Expr::Ident(n) => name(n),
        Expr::Special(s) => M::Text(s.clone()),
        Expr::Inf => M::Text("∞".into()),
        Expr::Paren(x) => M::Fence("(", ")", b(expr(x)?)),
        Expr::Unary(o, x) => row(vec![op(match o { UnOp::Neg => "−", UnOp::Pos => "+", UnOp::Not => "¬" }), expr(x)?]),
        Expr::Binary(BinOp::Pow, a, c) => M::Script(b(expr(a)?), None, Some(b(strip(c)?))),
        Expr::Binary(BinOp::Div, a, c) => M::Frac(b(strip(a)?), b(strip(c)?)),
        Expr::Binary(BinOp::Mul(Implicit(true)), a, c) => row(vec![expr(a)?, expr(c)?]),
        Expr::Binary(o, a, c) => {
            let s = match o {
                BinOp::Add => "+",
                BinOp::Sub => "−",
                BinOp::Mul(_) => "·",
                BinOp::Cross => "×",
                BinOp::Eq => "==",
                BinOp::Ne => "≠",
                BinOp::Lt => "<",
                BinOp::Le => "≤",
                BinOp::Gt => ">",
                BinOp::Ge => "≥",
                BinOp::And => "∧",
                BinOp::Or => "∨",
                BinOp::Xor => "⊻",
                BinOp::Div | BinOp::Pow => return None,
            };
            row(vec![expr(a)?, op(s), expr(c)?])
        }
        Expr::Call(f, a) => {
            if let Expr::Ident(n) = &**f {
                match (single(n), a.as_slice()) {
                    (Some("sqrt"), [x]) => return Some(M::Root(None, b(expr(x)?))),
                    (Some("root"), [x, k]) => return Some(M::Root(Some(b(expr(k)?)), b(expr(x)?))),
                    (Some("abs"), [x]) => return Some(M::Fence("|", "|", b(expr(x)?))),
                    (Some("transpose"), [x]) => return Some(M::Script(b(expr(x)?), None, Some(b(M::Text("T".into()))))),
                    _ => {}
                }
            }
            let head = match &**f {
                Expr::Ident(n) => match single(n) {
                    Some(s) if s.chars().count() > 1 => M::Text(s.into()),
                    _ => name(n),
                },
                f => expr(f)?,
            };
            row(vec![head, M::Fence("(", ")", b(list(a)?))])
        }
        Expr::Field(base, key) => row(vec![expr(base)?, op("."), M::Text(key.to_string())]),
        Expr::Index(v, a) => row(vec![expr(v)?, M::Fence("[", "]", b(list(a)?))]),
        Expr::Fact(x) => row(vec![expr(x)?, op("!")]),
        Expr::Matrix(rows) => {
            let rows = rows.iter().map(|r| r.iter().map(expr).collect::<Option<Vec<_>>>()).collect::<Option<Vec<_>>>()?;
            M::Fence("(", ")", b(M::Matrix(rows)))
        }
        Expr::Binder(k, a) => binder(*k, a)?,
        Expr::Conv(x, u) => row(vec![expr(x)?, M::Text("\u{a0}to\u{a0}".into()), unit(u)]),
    })
}

fn binder(k: Binder, a: &[Expr]) -> Option<M> {
    let (Some(body), Some(Expr::Ident(v))) = (a.first(), a.get(1)) else { return None };
    let (v, body) = (name(v), expr(body)?);
    let big = |s: &str, lo: Option<M>, hi: Option<M>| M::Script(b(M::Text(s.into())), lo.map(b), hi.map(b));
    Some(match (k, a) {
        (Binder::Sum | Binder::Product, [_, _, lo, hi]) => {
            let s = if k == Binder::Sum { "∑" } else { "∏" };
            row(vec![big(s, Some(row(vec![v, op("="), expr(lo)?])), Some(expr(hi)?)), body])
        }
        (Binder::Sum | Binder::Product, [_, _]) => row(vec![big(if k == Binder::Sum { "∑" } else { "∏" }, Some(v), None), body]),
        (Binder::Integral, [_, _, lo, hi]) => row(vec![big("∫", Some(expr(lo)?), Some(expr(hi)?)), body, M::Text("d".into()), v]),
        (Binder::Integral, [_, _]) => row(vec![M::Text("∫".into()), body, M::Text("d".into()), v]),
        (Binder::Limit, [_, _, at]) => row(vec![big("lim", Some(row(vec![v, op("→"), expr(at)?])), None), body]),
        _ => return None,
    })
}

fn unit(u: &UnitExpr) -> M {
    let mut acc = uterm(&u.first);
    for (o, t) in &u.rest {
        acc = match o {
            UOp::Mul => row(vec![acc, op("·"), uterm(t)]),
            UOp::Div => M::Frac(b(acc), b(uterm(t))),
        };
    }
    acc
}

fn uterm(t: &UTerm) -> M {
    match t {
        UTerm::Num(n) => M::Num(n.clone()),
        UTerm::Group(g) => M::Fence("(", ")", b(unit(g))),
        UTerm::Name(n, e) => {
            let base = M::Text(match n {
                UName::Ident(n) => n.to_string(),
                UName::Special(p) => p.clone(),
            });
            let sign = |neg: &bool| if *neg { "−" } else { "" };
            let sup = match e {
                Some(UExp::Num { neg, text }) => Some(M::Num(format!("{}{text}", sign(neg)))),
                Some(UExp::Ratio { neg, num, den }) => {
                    Some(row(vec![op(sign(neg)), M::Frac(b(M::Num(num.clone())), b(M::Num(den.clone())))]))
                }
                None => None,
            };
            match sup {
                Some(s) => M::Script(b(base), None, Some(b(s))),
                None => base,
            }
        }
    }
}

/// `to_latex` 가 내는 사용자 매크로를 표준 명령으로 바꾼다([AI 제안] 대응, 값 출처 crates/pad-parse/grammar.md §8):
/// `\pnum{x}`→`\mathrm{x}`(철자 보존 숫자) · `\pbeq`→`\mathrel{==}` · `\pto`→`\mathrel{\mathrm{to}}` · `\ptr{M}`→`{M}^{\mathsf{T}}` · `\coloneq`→`:=`(mathtools 없이).
pub fn standard_latex(tex: &str) -> String {
    let cs: Vec<char> = tex.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while let Some(&c) = cs.get(i) {
        if c != '\\' {
            out.push(c);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while cs.get(j).is_some_and(char::is_ascii_alphabetic) {
            j += 1;
        }
        if j == i + 1 {
            // 제어 기호(`\\` `\{` …)는 그대로 두 글자.
            out.extend(cs.get(i..=j).unwrap_or(&cs[i..]));
            i = j + 1;
            continue;
        }
        let word: String = cs[i + 1..j].iter().collect();
        let skip_space = usize::from(cs.get(j) == Some(&' '));
        match word.as_str() {
            "pnum" => out.push_str("\\mathrm"),
            "pbeq" => out.push_str("\\mathrel{==}"),
            "pto" => out.push_str("\\mathrel{\\mathrm{to}}"),
            "coloneq" => out.push_str(":="),
            "ptr" if cs.get(j) == Some(&'{') => {
                let (mut depth, mut k) = (0_usize, j);
                while let Some(&ch) = cs.get(k) {
                    match ch {
                        '\\' => k += 1,
                        '{' => depth += 1,
                        '}' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    k += 1;
                }
                let inner: String = cs.get(j + 1..k).unwrap_or_default().iter().collect();
                out.push_str(&format!("{{{}}}^{{\\mathsf{{T}}}}", standard_latex(&inner)));
                i = k + 1;
                continue;
            }
            _ => {
                out.push('\\');
                out.push_str(&word);
                i = j;
                continue;
            }
        }
        i = j + skip_space;
    }
    out
}

fn ml(m: &M) -> String {
    let wrap = |t: &str, x: &M| format!("<{t}>{}</{t}>", ml(x));
    match m {
        M::Row(v) => format!("<mrow>{}</mrow>", v.iter().map(ml).collect::<String>()),
        M::Ident(s) => format!("<mi>{}</mi>", esc(s)),
        M::Num(s) => format!("<mn>{}</mn>", esc(s)),
        M::Op(s) => format!("<mo>{}</mo>", esc(s)),
        M::Text(s) => format!("<mi mathvariant=\"normal\">{}</mi>", esc(s)),
        M::Frac(a, c) => format!("<mfrac>{}{}</mfrac>", ml(a), ml(c)),
        M::Script(base, None, None) => ml(base),
        M::Script(base, Some(s), None) => format!("<msub>{}{}</msub>", ml(base), ml(s)),
        M::Script(base, None, Some(p)) => format!("<msup>{}{}</msup>", ml(base), ml(p)),
        M::Script(base, Some(s), Some(p)) => format!("<msubsup>{}{}{}</msubsup>", ml(base), ml(s), ml(p)),
        M::Root(None, x) => wrap("msqrt", x),
        M::Root(Some(k), x) => format!("<mroot>{}{}</mroot>", ml(x), ml(k)),
        M::Fence(o, c, x) => format!("<mrow><mo>{}</mo>{}<mo>{}</mo></mrow>", esc(o), ml(x), esc(c)),
        M::Matrix(rows) => {
            let rows: String = rows.iter().map(|r| format!("<mtr>{}</mtr>", r.iter().map(|c| wrap("mtd", c)).collect::<String>())).collect();
            format!("<mtable>{rows}</mtable>")
        }
    }
}

/// `<math>` 한 개(MathML Core). `display` 면 `display="block"`.
pub fn mathml(m: &M, display: bool) -> String {
    format!("<math{}>{}</math>", if display { " display=\"block\"" } else { "" }, ml(m))
}

fn run(text: &str, plain: bool) -> String {
    let pr = if plain { "<m:rPr><m:sty m:val=\"p\"/></m:rPr>" } else { "" };
    format!("<m:r>{pr}<m:t xml:space=\"preserve\">{}</m:t></m:r>", esc(text))
}

fn seq(m: &M) -> String {
    let e = |t: &str, x: &M| format!("<m:{t}>{}</m:{t}>", seq(x));
    match m {
        M::Row(v) => v.iter().map(seq).collect(),
        M::Ident(s) | M::Num(s) | M::Op(s) => run(s, false),
        M::Text(s) => run(s, true),
        M::Frac(a, c) => format!("<m:f>{}{}</m:f>", e("num", a), e("den", c)),
        M::Script(base, None, None) => seq(base),
        M::Script(base, Some(s), None) => format!("<m:sSub>{}{}</m:sSub>", e("e", base), e("sub", s)),
        M::Script(base, None, Some(p)) => format!("<m:sSup>{}{}</m:sSup>", e("e", base), e("sup", p)),
        M::Script(base, Some(s), Some(p)) => format!("<m:sSubSup>{}{}{}</m:sSubSup>", e("e", base), e("sub", s), e("sup", p)),
        M::Root(None, x) => format!("<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>{}</m:rad>", e("e", x)),
        M::Root(Some(k), x) => format!("<m:rad>{}{}</m:rad>", e("deg", k), e("e", x)),
        M::Fence(o, c, x) => format!(
            "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr>{}</m:d>",
            esc(o),
            esc(c),
            e("e", x)
        ),
        M::Matrix(rows) => {
            let rows: String = rows.iter().map(|r| format!("<m:mr>{}</m:mr>", r.iter().map(|c| e("e", c)).collect::<String>())).collect();
            format!("<m:m>{rows}</m:m>")
        }
    }
}

/// `<m:oMath>` 한 개. `display` 면 `<m:oMathPara>` 로 감싼다(`w:p` 안에 둔다).
pub fn omml(m: &M, display: bool) -> String {
    let math = format!("<m:oMath>{}</m:oMath>", seq(m));
    if display { format!("<m:oMathPara>{math}</m:oMathPara>") } else { math }
}
