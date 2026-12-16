//! 기호 결과·문장의 화면 조판(W6-9 P4-S7, docs/symbolic-keywords.md 7·8·10절). 표시만 만든다 — 입력 값·저장 글·계산 결과는 읽기만 하고 바꾸지 않는다.
//!
//! - [`result_latex`]: 결과 s-식(정의서 1.4 허용 목록) + 결과 차원 → LaTeX. 단위는 곧은체(`\mathrm`)로 값 뒤에 붙어 이탤릭 변수와 갈린다,
//!   ODE·변환 결과의 `Equal`·`Piecewise`·`Heaviside`·`DiracDelta`·생성 상수(`_zk`·`Ck`)를 읽기 좋게 쓴다. 보조(SymPy) 없이 s-식만으로 돈다.
//! - [`statement_view`]: `식 -> 키워드…` 문장에서 키워드를 화면 LaTeX 에서만 접는다(낭독 이름에는 남김, 정의서 10절).
use pad_parse::{Kind, Name, Source, Stmt, parse, print, to_latex};
use pad_units::Dim;
use serde_json::{Value, json};

/// 결과 s-식 깊이 상한 — pad-parse 의 MAX_DEPTH(64)와 같게. 조판 함수의 틀이 커서 128 은 2 MiB 시험 스레드 스택을 넘는다(실측). 넘으면 Err 라 SymPy 의 latex 로 돌아간다.
const MAX_DEPTH: usize = 64;

/// 우선순위: 합·음수 1, 곱·유리수 2, 거듭제곱 3, 낱개·함수 4. 괄호는 이 수가 모자랄 때만 친다. 등식·논리는 0.
const SUM: u8 = 1;
const PRODUCT: u8 = 2;
const POWER: u8 = 3;
const ATOM: u8 = 4;

type R = Result<(String, u8), String>;

/// 결과 s-식 → LaTeX. 목록 밖 머리는 `Err`(호출자는 SymPy 가 준 `latex` 로 돌아간다).
/// 값이 SI 수이므로 `dim` 이 무차원이 아니면 SI 기준 단위를 곧은체로 붙인다(해 목록은 원소마다, 등식은 우변, 조건부는 식마다).
pub fn result_latex(value: &Value, dim: &Dim) -> Result<String, String> {
    Ok(with_unit(value, unit_latex(dim).as_deref(), 0)?.0)
}

/// SI 기준 단위 글자(BIPM SI 책자 9판 표 2: 기호 m·kg·s·A·K·mol·cd, 5.1 절 단위 기호는 곧은체). 모든 축이 0 이면 None.
/// shortcut: 조립 단위 이름(N·Pa·J)은 쓰지 않고 기준 단위의 곱으로 쓴다 — 이름을 따로 정하면(사용자 값) 표로 넓힌다.
fn unit_latex(dim: &Dim) -> Option<String> {
    const NAMES: [&str; 8] = ["m", "kg", "s", "K", "A", "mol", "cd", "\\$"];
    let parts: Vec<String> = NAMES
        .iter()
        .zip(dim.exponents())
        .filter(|(_, e)| *e.numer() != 0)
        .map(|(n, e)| match (*e.numer(), *e.denom()) {
            (1, 1) => (*n).to_owned(),
            (p, 1) => format!("{n}^{{{p}}}"),
            (p, q) => format!("{n}^{{{p}/{q}}}"),
        })
        .collect();
    (!parts.is_empty()).then(|| format!("\\mathrm{{{}}}", parts.join("\\cdot ")))
}

fn with_unit(v: &Value, unit: Option<&str>, depth: usize) -> R {
    let Some(u) = unit else { return tex(v, depth) };
    if depth > MAX_DEPTH {
        return Err("결과가 너무 깊습니다".into());
    }
    let (head, args) = parts(v)?;
    match head {
        "List" => list_tex(args, args.iter().map(|a| with_unit(a, unit, depth + 1).map(|x| x.0)).collect::<Result<Vec<_>, _>>()?),
        "FiniteSet" => {
            let items = args.iter().map(|a| with_unit(a, unit, depth + 1).map(|x| x.0)).collect::<Result<Vec<_>, _>>()?;
            Ok((format!("\\left\\{{{}\\right\\}}", items.join(",\\,")), ATOM))
        }
        "Equal" if args.len() == 2 => Ok((format!("{}={}", tex(&args[0], depth + 1)?.0, with_unit(&args[1], unit, depth + 1)?.0), 0)),
        "Piecewise" => {
            let rows = args.iter().map(|c| case_row(c, unit, depth + 1)).collect::<Result<Vec<_>, _>>()?;
            Ok((cases(&rows), ATOM))
        }
        "Decomp" if args.len() == 2 => Ok((format!("{}{}", with_unit(&args[0], unit, depth + 1)?.0, decomp_defs(&args[1], depth + 1)?), 0)),
        _ => {
            let (s, p) = tex(v, depth)?;
            // 합만 묶는다 — 부호 있는 수·곱(`-2 m`)은 그대로 읽힌다.
            Ok((format!("{}\\,{u}", if p < SUM || head == "Add" { format!("\\left({s}\\right)") } else { s }), PRODUCT))
        }
    }
}

/// `[머리, 인수…]` 에서 끝의 꼬리표 객체(`{"dim":…}`)를 뗀 인수.
fn parts(v: &Value) -> Result<(&str, &[Value]), String> {
    let node = v.as_array().filter(|a| a.first().is_some_and(Value::is_string)).ok_or("s-식 노드가 아닙니다")?;
    let mut rest = &node[1..];
    if rest.last().is_some_and(Value::is_object) {
        rest = &rest[..rest.len() - 1];
    }
    Ok((node[0].as_str().unwrap_or_default(), rest))
}

fn text(v: Option<&Value>, what: &str) -> Result<String, String> {
    v.and_then(Value::as_str).map(str::to_owned).ok_or_else(|| format!("{what} 의 문자열 인수가 없음"))
}

fn tex(v: &Value, depth: usize) -> R {
    if depth > MAX_DEPTH {
        return Err("결과가 너무 깊습니다".into());
    }
    let (head, a) = parts(v)?;
    let sub = |x: &Value| tex(x, depth + 1);
    let arg = |i: usize| a.get(i).ok_or_else(|| format!("{head} 의 인수가 모자람"));
    let wrap = |x: &Value, min: u8| -> Result<String, String> {
        let (s, p) = tex(x, depth + 1)?;
        Ok(if p < min { format!("\\left({s}\\right)") } else { s })
    };
    let list = |items: &[Value], sep: &str| -> Result<String, String> {
        Ok(items.iter().map(|x| tex(x, depth + 1).map(|y| y.0)).collect::<Result<Vec<_>, _>>()?.join(sep))
    };
    let call = |name: &str| -> R { Ok((format!("{name}\\left({}\\right)", list(a, ",\\,")?), ATOM)) };
    let rel = |op: &str| -> R { Ok((format!("{}{op}{}", sub(arg(0)?)?.0, sub(arg(1)?)?.0), 0)) };
    let joined = |sep: &str| -> R { Ok((a.iter().map(|x| wrap(x, SUM)).collect::<Result<Vec<_>, _>>()?.join(sep), 0)) };
    match head {
        "Num" => {
            let n = text(a.first(), head)?;
            let p = if n.starts_with('-') { SUM } else { ATOM };
            Ok((n, p))
        }
        "Rat" => {
            let (n, d) = (text(a.first(), head)?, text(a.get(1), head)?);
            Ok(match n.strip_prefix('-') {
                Some(m) => (format!("-\\frac{{{m}}}{{{d}}}"), SUM),
                None => (format!("\\frac{{{n}}}{{{d}}}"), PRODUCT),
            })
        }
        "Dec" => Ok((decimal(&text(a.first(), head)?), ATOM)),
        "Sym" => Ok((ident(&text(a.first(), head)?), ATOM)),
        "Fn" => Ok((format!("{}\\left({}\\right)", ident(&text(a.first(), head)?), list(a.get(1..).unwrap_or_default(), ",\\,")?), ATOM)),
        "Const" => Ok((constant(&text(a.first(), head)?)?, ATOM)),
        "Bool" => Ok((format!("\\mathrm{{{}}}", if arg(0)?.as_bool() == Some(true) { "true" } else { "false" }), ATOM)),
        "Dir" => Ok((text(a.first(), head)?.replace("+-", "\\pm "), ATOM)),
        "Add" => {
            // SymPy 의 항 순서는 수가 맨 앞(`-1+x`)이다 — 수는 뒤로 보내 `x-1` 로 읽히게 한다(나머지 순서는 그대로).
            // shortcut: 다항식을 내림차순으로 정렬하지는 않는다 — SymPy 내부 순서를 따르므로 키워드별 표기 규칙이 정해지면 넓힌다 `[AI 제안]`.
            let is_number = |t: &&Value| matches!(parts(t), Ok(("Num" | "Rat" | "Dec", _)));
            let ordered = a.iter().filter(|t| !is_number(t)).chain(a.iter().filter(is_number));
            let mut out = String::new();
            for (i, t) in ordered.enumerate() {
                let (neg, s) = signed(t, depth + 1)?;
                out += &match (i, neg) {
                    (0, false) => s,
                    (_, false) => format!("+{s}"),
                    (_, true) => format!("-{s}"),
                };
            }
            Ok((out, SUM))
        }
        "Mul" => {
            let (neg, s) = signed(v, depth)?;
            Ok(if neg { (format!("-{s}"), SUM) } else { (s, PRODUCT) })
        }
        "Pow" => {
            let (base, ex) = (arg(0)?, arg(1)?);
            if matches!(parts(ex)?, ("Rat", r) if r.len() == 2 && r[0] == "1" && r[1] == "2") {
                return Ok((format!("\\sqrt{{{}}}", sub(base)?.0), ATOM));
            }
            Ok(match negated_exponent(ex)? {
                Some(pos) => (format!("\\frac{{1}}{{{}}}", pow_tex(base, pos.as_ref(), depth + 1)?), PRODUCT),
                None => (pow_tex(base, Some(ex), depth + 1)?, POWER),
            })
        }
        "Equal" => rel("="),
        "NotEqual" => rel("\\ne "),
        "Lt" => rel("<"),
        "Le" => rel("\\le "),
        "Gt" => rel(">"),
        "Ge" => rel("\\ge "),
        "And" => joined("\\land "),
        "Or" => joined("\\lor "),
        "Not" => Ok((format!("\\lnot {}", wrap(arg(0)?, ATOM)?), PRODUCT)),
        "Piecewise" => Ok((cases(&a.iter().map(|c| case_row(c, None, depth + 1)).collect::<Result<Vec<_>, _>>()?), ATOM)),
        "Case" => Ok((case_row(v, None, depth + 1)?, 0)),
        "FiniteSet" => Ok((format!("\\left\\{{{}\\right\\}}", list(a, ",\\,")?), ATOM)),
        "Union" => joined("\\cup "),
        "Interval" => {
            let open = |i: usize| matches!(a.get(i).map(parts), Some(Ok(("Const", c))) if c.first().and_then(Value::as_str) == Some("true"));
            let (l, r) = (if open(2) { "(" } else { "[" }, if open(3) { ")" } else { "]" });
            Ok((format!("\\left{l}{},\\,{}\\right{r}", sub(arg(0)?)?.0, sub(arg(1)?)?.0), ATOM))
        }
        // 해 목록 = 열 벡터(Mathcad 의 solve 결과 모양, decode.rs 와 같음). 적분 범위 등 인수 자리의 목록은 `inline_items`.
        "List" => list_tex(a, a.iter().map(|x| sub(x).map(|y| y.0)).collect::<Result<Vec<_>, _>>()?),
        "Decomp" if a.len() == 2 => Ok((format!("{}{}", sub(&a[0])?.0, decomp_defs(&a[1], depth + 1)?), 0)),
        "Family" => Ok((format!("{},\\ {}\\in\\mathbb{{Z}}", sub(arg(0)?)?.0, ident(&text(a.get(1), head)?)), 0)),
        "CFrac" => {
            let terms = inline_items(arg(0)?, depth + 1)?;
            let period = match a.get(1) {
                Some(p) => format!(",\\,\\overline{{{}}}", inline_items(p, depth + 1)?.join(",\\,")),
                None => String::new(),
            };
            let (first, rest) = terms.split_first().map_or(("", &[][..]), |(f, r)| (f.as_str(), r));
            let tail = if rest.is_empty() { String::new() } else { format!(";\\,{}", rest.join(",\\,")) };
            Ok((format!("\\left[{first}{tail}{period}\\right]"), ATOM))
        }
        "Integral" => {
            let (f, spec) = (sub(arg(0)?)?.0, inline_items(arg(1)?, depth + 1)?);
            match spec.as_slice() {
                [x] => Ok((format!("\\int {f}\\,d{x}"), PRODUCT)),
                [x, lo, hi] => Ok((format!("\\int_{{{lo}}}^{{{hi}}}{f}\\,d{x}"), PRODUCT)),
                _ => Err("Integral 의 범위 모양을 모름".into()),
            }
        }
        "Sum" => {
            let (f, spec) = (wrap(arg(0)?, PRODUCT)?, inline_items(arg(1)?, depth + 1)?);
            match spec.as_slice() {
                [k, lo, hi] => Ok((format!("\\sum_{{{k}={lo}}}^{{{hi}}}{f}"), PRODUCT)),
                _ => Err("Sum 의 범위 모양을 모름".into()),
            }
        }
        "Limit" => {
            let (f, x, to) = (wrap(arg(0)?, PRODUCT)?, sub(arg(1)?)?.0, sub(arg(2)?)?.0);
            let dir = match a.get(3).map(|d| sub(d).map(|x| x.0)) {
                Some(Ok(d)) if d == "+" || d == "-" => format!("^{{{d}}}"),
                _ => String::new(),
            };
            Ok((format!("\\lim_{{{x}\\to {to}{dir}}}{f}"), PRODUCT))
        }
        "RootOf" => call("\\operatorname{RootOf}"),
        "Order" => call("O"),
        "Derivative" => derivative(a, depth),
        "Subs" => {
            let (vars, at) = (inline_items(arg(1)?, depth + 1)?, inline_items(arg(2)?, depth + 1)?);
            let cond: Vec<String> = vars.iter().zip(&at).map(|(x, p)| format!("{x}={p}")).collect();
            Ok((format!("\\left.{}\\right|_{{{}}}", sub(arg(0)?)?.0, cond.join(",\\,")), ATOM))
        }
        "exp" => Ok((format!("e^{{{}}}", sub(arg(0)?)?.0), POWER)),
        "log" => match a {
            [x] => Ok((format!("\\ln\\left({}\\right)", sub(x)?.0), ATOM)),
            [x, base] => Ok((format!("\\log_{{{}}}\\left({}\\right)", sub(base)?.0, sub(x)?.0), ATOM)),
            _ => Err("log 의 인수는 하나 또는 둘입니다".into()),
        },
        "Abs" => Ok((format!("\\left|{}\\right|", sub(arg(0)?)?.0), ATOM)),
        "floor" => Ok((format!("\\left\\lfloor {}\\right\\rfloor", sub(arg(0)?)?.0), ATOM)),
        "ceiling" => Ok((format!("\\left\\lceil {}\\right\\rceil", sub(arg(0)?)?.0), ATOM)),
        "conjugate" => Ok((format!("\\overline{{{}}}", sub(arg(0)?)?.0), ATOM)),
        "factorial" => Ok((format!("{}!", wrap(arg(0)?, ATOM)?), POWER)),
        // 헤비사이드 Φ·디랙 델타 δ — docs/symbolic-keywords.md 7절(Mathcad 기호 함수 표기). SymPy 기본 표기는 θ.
        // SymPy 1.14 는 `Heaviside(x, 1/2)` 로 H(0) 값을 싣는다(실측). 1/2 는 Φ(0)=1/2 기본값이라 쓰지 않고, 다른 값만 둘째 인수로 보인다.
        "Heaviside" if matches!(a, [_, h] if matches!(parts(h), Ok(("Rat", r)) if r.len() == 2 && r[0] == "1" && r[1] == "2")) => {
            Ok((format!("\\Phi\\left({}\\right)", sub(&a[0])?.0), ATOM))
        }
        "Heaviside" => call("\\Phi"),
        "DiracDelta" => call("\\delta"),
        "gamma" => call("\\Gamma"),
        "zeta" => call("\\zeta"),
        "beta" => call("\\mathrm{B}"),
        "LambertW" => call("W"),
        "elliptic_k" => call("K"),
        "elliptic_e" => call("E"),
        "elliptic_pi" => call("\\Pi"),
        "sin" | "cos" | "tan" | "cot" | "sec" | "csc" | "sinh" | "cosh" | "tanh" | "coth" => call(&format!("\\{head}")),
        "asin" | "acos" | "atan" => call(&format!("\\arc{}", &head[1..])),
        "acot" => call("\\operatorname{arccot}"),
        "asinh" => call("\\operatorname{arsinh}"),
        "acosh" => call("\\operatorname{arcosh}"),
        "atanh" => call("\\operatorname{artanh}"),
        "re" => call("\\operatorname{Re}"),
        "im" => call("\\operatorname{Im}"),
        "Max" => call("\\max"),
        "Min" => call("\\min"),
        "sign" | "arg" | "erf" | "erfc" | "atan2" | "fresnels" | "fresnelc" | "Si" | "Ci" | "Ei" | "li" | "hyper" => {
            call(&format!("\\operatorname{{{head}}}"))
        }
        other => Err(format!("조판할 수 없는 노드: {other}")),
    }
}

/// `List` 인수 → 글자 목록(적분 범위 `(x, a, b)`·`Subs` 의 변수·값 목록처럼 괄호 없이 쓸 곳). 목록이 아니면 하나짜리.
fn inline_items(v: &Value, depth: usize) -> Result<Vec<String>, String> {
    match parts(v)? {
        ("List", items) => items.iter().map(|x| tex(x, depth).map(|y| y.0)).collect(),
        _ => tex(v, depth).map(|x| vec![x.0]),
    }
}

/// 해 목록 한 줄씩. 등식뿐인 목록(ODE 풀이 `[y(x)=…]`)은 괄호 없이 — 하나면 그 등식, 여럿이면 줄 쌓기. 그 밖은 열 벡터.
fn list_tex(nodes: &[Value], rows: Vec<String>) -> R {
    let equations = !nodes.is_empty() && nodes.iter().all(|n| matches!(parts(n), Ok(("Equal", _))));
    Ok(match (equations, rows.len()) {
        (true, 1) => (rows.concat(), 0),
        (true, _) => (format!("\\begin{{matrix}}{}\\end{{matrix}}", rows.join("\\\\")), ATOM),
        _ => (format!("\\begin{{bmatrix}}{}\\end{{bmatrix}}", rows.join("\\\\")), ATOM),
    })
}

/// `Case` 하나(식 + 조건). 조건이 `Const true` 이면 '그 밖'.
fn case_row(c: &Value, unit: Option<&str>, depth: usize) -> Result<String, String> {
    let ("Case", p) = parts(c)? else { return Err("Piecewise 의 인수는 Case 여야 합니다".into()) };
    let [e, cond] = p else { return Err("Case 는 [식, 조건] 입니다".into()) };
    let value = with_unit(e, unit, depth + 1)?.0;
    let otherwise = matches!(parts(cond)?, ("Const", k) if k.first().and_then(Value::as_str) == Some("true"));
    Ok(if otherwise { format!("{value}&\\text{{otherwise}}") } else { format!("{value}&\\text{{if }}{}", tex(cond, depth + 1)?.0) })
}

fn cases(rows: &[String]) -> String {
    format!("\\begin{{cases}}{}\\end{{cases}}", rows.join("\\\\"))
}

/// `Decomp` 의 정의 목록: `,\quad _z1 = …`.
fn decomp_defs(defs: &Value, depth: usize) -> Result<String, String> {
    let mut out = String::new();
    for d in defs.as_array().ok_or("Decomp 의 정의 목록이 없음")? {
        let ("Def", p) = parts(d)? else { return Err("Decomp 의 정의는 Def 여야 합니다".into()) };
        let [name, value] = p else { return Err("Def 는 [이름, 식] 입니다".into()) };
        out += &format!(",\\quad {}={}", ident(&text(Some(name), "Def")?), tex(value, depth + 1)?.0);
    }
    Ok(out)
}

/// `[Derivative, 식, 변수, (횟수,) 변수, …]`(sym_ast.to_sexpr) → `d^n/dx^n 식`.
fn derivative(a: &[Value], depth: usize) -> R {
    let (f, tail) = a.split_first().ok_or("Derivative 의 인수가 없음")?;
    let mut vars: Vec<(String, u32)> = Vec::new();
    for t in tail {
        match parts(t)? {
            ("Num", n) => {
                let k: u32 = n.first().and_then(Value::as_str).and_then(|s| s.parse().ok()).filter(|k| *k >= 1).ok_or("Derivative 횟수를 읽을 수 없음")?;
                vars.last_mut().ok_or("Derivative 횟수 앞에 변수가 없음")?.1 = k;
            }
            _ => vars.push((tex(t, depth + 1)?.0, 1)),
        }
    }
    let total: u32 = vars.iter().map(|v| v.1).sum();
    let den = vars.iter().map(|(x, k)| if *k == 1 { format!("d{x}") } else { format!("d{x}^{{{k}}}") }).collect::<Vec<_>>().join("\\,");
    let order = if total == 1 { String::new() } else { format!("^{{{total}}}") };
    let (body, p) = tex(f, depth + 1)?;
    let body = if p < PRODUCT { format!("\\left({body}\\right)") } else { body };
    Ok((format!("\\frac{{d{order}}}{{{den}}}{body}"), PRODUCT))
}

/// (음수 여부, 부호를 뗀 글). `Add` 의 항·`Mul` 이 쓴다.
fn signed(v: &Value, depth: usize) -> Result<(bool, String), String> {
    if depth > MAX_DEPTH {
        return Err("결과가 너무 깊습니다".into());
    }
    let (head, a) = parts(v)?;
    match head {
        "Num" => {
            let n = text(a.first(), head)?;
            Ok(match n.strip_prefix('-') {
                Some(m) => (true, m.to_owned()),
                None => (false, n),
            })
        }
        "Rat" => {
            let (n, d) = (text(a.first(), head)?, text(a.get(1), head)?);
            Ok(match n.strip_prefix('-') {
                Some(m) => (true, format!("\\frac{{{m}}}{{{d}}}")),
                None => (false, format!("\\frac{{{n}}}{{{d}}}")),
            })
        }
        "Mul" => mul(a, depth),
        _ => {
            let (s, p) = tex(v, depth + 1)?;
            Ok((false, if p < SUM { format!("\\left({s}\\right)") } else { s }))
        }
    }
}

/// 곱 → 분자·분모로 나눈 `\frac`(음의 지수·유리수 계수는 분모로). 계수 ±1 은 생략, 수가 뒤에 오면 `\cdot`.
fn mul(factors: &[Value], depth: usize) -> Result<(bool, String), String> {
    let mut neg = false;
    let mut num: Vec<(String, bool)> = Vec::new();
    let mut den: Vec<String> = Vec::new();
    for f in factors {
        let (head, a) = parts(f)?;
        match head {
            "Num" | "Dec" => {
                let (n, s) = signed(f, depth + 1)?;
                neg ^= n;
                if !(head == "Num" && s == "1") {
                    num.push((s, true));
                }
            }
            "Rat" => {
                let (n, d) = (text(a.first(), head)?, text(a.get(1), head)?);
                let m = match n.strip_prefix('-') {
                    Some(m) => {
                        neg = !neg;
                        m.to_owned()
                    }
                    None => n,
                };
                if m != "1" {
                    num.push((m, true));
                }
                den.push(d);
            }
            _ => {
                let low = match (head, a) {
                    ("Pow", [base, ex]) => negated_exponent(ex)?.map(|pos| (base, pos)),
                    _ => None,
                };
                match low {
                    Some((base, pos)) => den.push(pow_tex(base, pos.as_ref(), depth + 1)?),
                    None => {
                        let (s, p) = tex(f, depth + 1)?;
                        num.push((if p < PRODUCT { format!("\\left({s}\\right)") } else { s }, false));
                    }
                }
            }
        }
    }
    let mut top = String::new();
    for (i, (s, is_number)) in num.iter().enumerate() {
        // 수가 뒤에 오면 `\cdot`, 아니면 빈 칸 하나 — `\pi` 뒤 `i` 가 `\pii` 로 붙지 않게.
        if i > 0 {
            top += if *is_number { "\\cdot " } else { " " };
        }
        top += s;
    }
    if top.is_empty() {
        top = "1".into();
    }
    Ok((neg, if den.is_empty() { top } else { format!("\\frac{{{top}}}{{{}}}", den.join("\\cdot ")) }))
}

/// 지수가 음수 정수·음수 유리수이면 `Some(절댓값 지수)`(절댓값이 1 이면 `Some(None)` = 지수 생략). 아니면 `None`.
fn negated_exponent(ex: &Value) -> Result<Option<Option<Value>>, String> {
    let negative = |s: Option<&Value>| s.and_then(Value::as_str).and_then(|s| s.strip_prefix('-').map(str::to_owned));
    Ok(match parts(ex)? {
        ("Num", n) => negative(n.first()).map(|m| (m != "1").then(|| json!(["Num", m]))),
        ("Rat", r) => negative(r.first()).map(|m| Some(json!(["Rat", m, r.get(1).cloned().unwrap_or_default()]))),
        _ => None,
    })
}

/// `base^ex`(ex 가 None 이면 밑 그대로). 밑이 낱개가 아니면 괄호.
fn pow_tex(base: &Value, ex: Option<&Value>, depth: usize) -> Result<String, String> {
    let (b, p) = tex(base, depth)?;
    let Some(ex) = ex else { return Ok(b) };
    let b = if p < ATOM { format!("\\left({b}\\right)") } else { b };
    Ok(format!("{b}^{{{}}}", tex(ex, depth)?.0))
}

fn constant(name: &str) -> Result<String, String> {
    Ok(match name {
        "pi" => "\\pi",
        "E" => "e",
        "I" => "i",
        "oo" => "\\infty",
        "-oo" => "-\\infty",
        "zoo" => "\\tilde{\\infty}",
        "nan" => "\\mathrm{NaN}",
        "true" => "\\mathrm{true}",
        "false" => "\\mathrm{false}",
        "EmptySet" => "\\varnothing",
        "Reals" => "\\mathbb{R}",
        other => return Err(format!("모르는 상수: {other}")),
    }
    .to_owned())
}

/// `1.5e-3` → `1.5\times 10^{-3}`.
fn decimal(t: &str) -> String {
    match t.split_once(['e', 'E']) {
        Some((m, e)) => format!("{m}\\times 10^{{{}}}", e.trim_start_matches('+')),
        None => t.to_owned(),
    }
}

/// 기호 이름 → LaTeX. 생성 상수(`_z1` 풀이 생성 변수·`_n1` 정수 매개·`C1` ODE 임의 상수)는 첨자로, 나머지는 패드 문법 이름과 같은 조판(`to_latex`).
fn ident(name: &str) -> String {
    let numbered = |prefix: &str| name.strip_prefix(prefix).filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()));
    if let Some(k) = numbered("_z") {
        return format!("{{\\_z}}_{{{k}}}");
    }
    if let Some(k) = numbered("_n") {
        return format!("{{\\_n}}_{{{k}}}");
    }
    if let Some(k) = numbered("C") {
        return format!("C_{{{k}}}");
    }
    match parse(name, Kind::Fragment) {
        Ok(src @ Source::Fragment(pad_parse::Expr::Ident(_))) => to_latex(&src, &|_| false).unwrap_or_else(|_| plain(name)),
        _ => plain(name),
    }
}

fn plain(name: &str) -> String {
    format!("\\mathrm{{{}}}", name.replace('_', "\\_"))
}

/// 문장 화면: 평소 보일 `latex`(숨김이 켜졌으면 키워드를 접은 것)와 낭독 이름 `label`(키워드 포함 정본 글).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatementView {
    pub latex: String,
    pub label: String,
}

/// `식 -> 키워드, 인수…` 의 키워드·수식어를 화면에서만 접는다(`hide_keywords`, 정의서 10절 `[사용자 2026-11-09]`).
/// 화살표는 작게 그린다. 낭독 이름(`label`)에는 키워드가 남고 원문 `source` 는 읽기만 한다. 키워드 없는 문장·숨김이 꺼진 영역은 접지 않는다.
/// 편집 중 보임은 호출자(화면)가 `latex` 대신 원문 LaTeX 를 쓰는 것으로 한다.
pub fn statement_view(source: &str, hide_keywords: bool, is_unit: &dyn Fn(&Name) -> bool) -> Result<StatementView, String> {
    let parsed = parse(source, Kind::Statement).map_err(|e| e.to_string())?;
    let label = print(&parsed);
    let latex = match &parsed {
        Source::Statement(Stmt::Symbolic { target, expr, keyword: Some(_), .. }) if hide_keywords => {
            let bare = Source::Statement(Stmt::Symbolic { target: target.clone(), expr: expr.clone(), keyword: None, args: vec![] });
            let s = to_latex(&bare, is_unit).map_err(|e| e.to_string())?;
            format!("{}{{\\scriptstyle\\to}}", s.strip_suffix("\\to ").unwrap_or(&s))
        }
        other => to_latex(other, is_unit).map_err(|e| e.to_string())?,
    };
    Ok(StatementView { latex, label })
}
