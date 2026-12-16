//! math50 수식 나무 → 패드 문장 글(docs/mcdx-import.md §3·§4·§5, 요소 이름은 조사 노트 mcdx-structure.md §4~§8).
//! 노트에 없는 요소·모양은 추측하지 않고 `Fail`(Z1 등)로 돌려 글 영역 대체로 보고하게 한다.
use pad_parse::{Expr, Kind, Source};
use pad_units::UnitTable;

use super::safe::{El, Kid};

pub const NS_WS: &str = "http://schemas.mathsoft.com/worksheet50";
pub const NS_ML: &str = "http://schemas.mathsoft.com/math50";

/// 못 옮긴 이유: 손실 코드(§6)와 설명.
pub struct Fail {
    pub code: &'static str,
    pub msg: String,
}

type R<T> = Result<T, Fail>;

fn fail<T>(code: &'static str, msg: impl Into<String>) -> R<T> {
    Err(Fail { code, msg: msg.into() })
}

/// 식 글과 결합 순위(grammar.md §2.1: 값이 클수록 단단히 묶임). 100 = 낱말·호출·인덱스.
type P = (String, u8);

const POW: u8 = 90;
const NEG: u8 = 80;
const MUL: u8 = 70;
const ADD: u8 = 60;
const CMP: u8 = 50;
const NOT: u8 = 45;
const AND: u8 = 40;
const OR: u8 = 30;
const ATOM: u8 = 100;

fn wrap((text, prec): P, min: u8) -> String {
    if prec < min { format!("({text})") } else { text }
}

/// 변환 중 모이는 부가 보고(손실 코드, 설명)와 단위 표.
pub struct Cx<'a> {
    pub units: &'a UnitTable,
    pub notes: Vec<(&'static str, String)>,
    /// `U1` 로 알린 단위 이름 — 같은 이름이 `G1` 로 또 보고되지 않게 한다.
    pub unknown_units: Vec<String>,
    /// 이 영역이 UNIT 라벨로 쓴 단위 이름 — 같은 이름 변수가 있으면 패드가 변수로 읽으므로 `U1` 로 알린다(mod.rs).
    pub unit_labels: Vec<String>,
}

impl Cx<'_> {
    fn note(&mut self, code: &'static str, msg: String) {
        if !self.notes.iter().any(|(c, m)| *c == code && *m == msg) {
            self.notes.push((code, msg));
        }
    }
}

/// 자식 요소가 정확히 하나일 때만 돌려준다 — 나머지를 말없이 버리지 않는다(Z1).
fn only_child(e: &El) -> R<&El> {
    let mut kids = e.els();
    match (kids.next(), kids.next()) {
        (Some(k), None) => Ok(k),
        (None, _) => fail("Z1", format!("{} 의 자식이 없음", e.name)),
        _ => fail("Z1", format!("{} 의 자식이 둘 이상", e.name)),
    }
}

/// `eval` 껍데기를 벗길 때: 첫 자식이 식, 나머지는 `unitOverride` 만 허용한다(그 밖의 자식은 Z1).
/// 단위가 든 override 는 결과 표시 단위일 뿐 값을 바꾸지 않으므로 식은 살리고 V1 로 알린다(실제 Prime 파일에 흔함).
fn eval_inner<'a>(e: &'a El, cx: &mut Cx) -> R<&'a El> {
    let mut kids = e.els();
    let Some(first) = kids.next() else { return fail("Z1", "eval 의 자식이 없음") };
    for extra in kids {
        if extra.name != "unitOverride" {
            return fail("Z1", format!("eval 의 안 쓴 자식 {}", extra.name));
        }
        if extra.els().any(|c| !c.is(NS_ML, "placeholder")) {
            cx.note("V1", "식 안 eval 의 결과 표시 단위(unitOverride)는 옮기지 않음".into());
        }
    }
    Ok(first)
}

/// `math` 영역 하나 → 패드 문장 글. `Ok(None)` = 빈 영역(자리표시자뿐).
pub fn statement(math: &El, cx: &mut Cx) -> R<Option<String>> {
    let mut tops = math.els().filter(|e| e.name != "resultFormat");
    let Some(top) = tops.next() else { return Ok(None) };
    if tops.next().is_some() {
        return fail("Z1", "수식 영역에 최상위 식이 둘 이상");
    }
    if top.is(NS_ML, "placeholder") {
        return Ok(None);
    }
    head(top, cx).map(Some)
}

fn head(top: &El, cx: &mut Cx) -> R<String> {
    if &*top.ns != NS_ML {
        return fail("Z1", format!("수식 밖 요소 {}", top.name));
    }
    match top.name.as_str() {
        "define" => define(top, cx, false),
        "globalDefine" => define(top, cx, true),
        // 평가 `e =` / 정의+평가 `x := e =` / 표시 단위 `e = unit`.
        "eval" => {
            let kids: Vec<&El> = top.els().collect();
            let Some(first) = kids.first() else { return fail("Z1", "eval 의 자식이 없음") };
            if kids.len() > 2 || kids.get(1).is_some_and(|o| o.name != "unitOverride" || o.els().nth(1).is_some()) {
                return fail("Z1", "eval 의 안 쓴 자식");
            }
            let mut out = if first.is(NS_ML, "define") || first.is(NS_ML, "globalDefine") { head(first, cx)? } else { expr(first, cx)?.0 };
            out.push_str(" =");
            if let Some(over) = kids.get(1).and_then(|o| o.els().next()).filter(|u| !u.is(NS_ML, "placeholder")) {
                out.push(' ');
                out.push_str(&unit(over, cx)?);
            }
            Ok(out)
        }
        // 기호 평가 `e ->` (키워드는 command 안, 비어 있으면 없음). 결과 식 symResult 는 버린다(패드가 다시 계산).
        "symEval" => {
            let kids: Vec<&El> = top.els().collect();
            let Some(first) = kids.first() else { return fail("Z1", "symEval 의 자식이 없음") };
            if kids[1..].iter().any(|k| !matches!(k.name.as_str(), "command" | "symResult")) || kids.iter().any(|k| k.name == "command" && k.els().nth(1).is_some()) {
                return fail("Z1", "symEval 의 안 쓴 자식");
            }
            let mut out = if first.is(NS_ML, "define") { head(first, cx)? } else { expr(first, cx)?.0 };
            out.push_str(" ->");
            if let Some(cmd) = kids.iter().find(|k| k.name == "command").and_then(|c| c.els().next()).filter(|c| !c.is(NS_ML, "placeholder")) {
                if cmd.name != "id" {
                    return fail("Z1", format!("기호 평가 키워드 요소 {}", cmd.name));
                }
                out.push(' ');
                out.push_str(&cmd.text());
            }
            Ok(out)
        }
        "program" | "localDefine" => fail("P1", "프로그램·지역 범위 정의 영역"),
        _ => Ok(expr(top, cx)?.0),
    }
}

fn define(d: &El, cx: &mut Cx, global: bool) -> R<String> {
    let kids: Vec<&El> = d.els().collect();
    let [lhs, rhs] = kids.as_slice() else { return fail("Z1", "정의의 자식이 둘이 아님") };
    // 우변을 감싼 eval 은 벗긴다(노트 §13).
    let mut rhs = *rhs;
    while rhs.is(NS_ML, "eval") {
        rhs = eval_inner(rhs, cx)?;
    }
    let rhs = if rhs.is(NS_ML, "range") { range(rhs, cx)? } else { expr(rhs, cx)?.0 };
    if global {
        if !lhs.is(NS_ML, "id") {
            return fail("Z1", "전역 정의 좌변이 이름이 아님");
        }
        return Ok(format!("{} ≡ {rhs}", ident(lhs, cx)?));
    }
    Ok(format!("{} := {rhs}", target(lhs, cx)?))
}

fn target(lhs: &El, cx: &mut Cx) -> R<String> {
    if &*lhs.ns != NS_ML {
        return fail("Z1", format!("정의 좌변 요소 {}", lhs.name));
    }
    match lhs.name.as_str() {
        "id" => ident(lhs, cx),
        "function" => {
            let kids: Vec<&El> = lhs.els().collect();
            let [name, bound] = kids.as_slice() else { return fail("Z1", "함수 정의 좌변 모양을 모름") };
            if !name.is(NS_ML, "id") || !bound.is(NS_ML, "boundVars") {
                return fail("Z1", "함수 정의 좌변 모양을 모름");
            }
            let params: R<Vec<String>> = bound.els().map(|p| ident(p, cx)).collect();
            Ok(format!("{}({})", ident(name, cx)?, params?.join(", ")))
        }
        "apply" => {
            let kids: Vec<&El> = lhs.els().collect();
            match kids.as_slice() {
                [op, base, idx] if op.is(NS_ML, "indexer") && base.is(NS_ML, "id") => {
                    Ok(format!("{}[{}]", ident(base, cx)?, expr(idx, cx)?.0))
                }
                _ => fail("Z1", "첨자 정의 좌변 모양을 모름(다중 인덱스 등)"),
            }
        }
        other => fail("Z1", format!("정의 좌변 요소 {other}")),
    }
}

/// `a..b` 또는 `a, next..b`(간격 있는 범위는 첫 자식이 `sequence(첫 값, 둘째 값)` — 노트 §5).
fn range(r: &El, cx: &mut Cx) -> R<String> {
    let kids: Vec<&El> = r.els().collect();
    let [start, end] = kids.as_slice() else { return fail("Z1", "범위의 자식이 둘이 아님") };
    cx.note("N1", "범위 변수 끝값 판정이 원본과 다를 수 있음".into());
    let end = expr(end, cx)?.0;
    if start.is(NS_ML, "sequence") {
        let [a, b] = start.els().collect::<Vec<_>>()[..] else { return fail("Z1", "범위 sequence 의 자식이 둘이 아님") };
        return Ok(format!("{}, {}..{end}", expr(a, cx)?.0, expr(b, cx)?.0));
    }
    Ok(format!("{}..{end}", expr(start, cx)?.0))
}

fn expr(e: &El, cx: &mut Cx) -> R<P> {
    if &*e.ns != NS_ML {
        return fail("Z1", format!("수식 밖 요소 {}", e.name));
    }
    match e.name.as_str() {
        "real" => number(e),
        "id" => Ok((ident(e, cx)?, ATOM)),
        "str" => Ok((quote(&e.text()), ATOM)),
        "parens" => Ok((format!("({})", expr(only_child(e)?, cx)?.0), ATOM)),
        "eval" => expr(eval_inner(e, cx)?, cx),
        "apply" => apply(e, cx),
        "matrix" => matrix(e, cx),
        "placeholder" => fail("Z1", "빈 자리표시자"),
        "program" | "localDefine" | "for" | "while" | "if" => fail("P1", "프로그램 요소"),
        other => fail("Z1", format!("요소 {other}")),
    }
}

/// 숫자 철자(grammar.md §1): `digits ['.' digits] [exp]` 또는 `'.' digits [exp]`.
fn valid_number(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |from: usize| b[from..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = digits(0);
    let int = i;
    if b.get(i) == Some(&b'.') {
        let frac = digits(i + 1);
        if frac == 0 {
            return false;
        }
        i += 1 + frac;
    } else if int == 0 {
        return false;
    }
    if matches!(b.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(b.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        let exp = digits(i);
        if exp == 0 {
            return false;
        }
        i += exp;
    }
    i == b.len()
}

fn number(e: &El) -> R<P> {
    let text = e.text();
    let text = text.trim();
    let (neg, body) = text.strip_prefix('-').map_or((false, text), |b| (true, b));
    if !valid_number(body) {
        return fail("Z1", "수 철자를 읽을 수 없음");
    }
    Ok((text.to_owned(), if neg { NEG } else { ATOM }))
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// 글자 첨자 이름: `id` 안 혼합 내용(`λ<Subscript>0</Subscript>`)을 `λ_0` 로 잇는다(노트 §4 — 첨자 없이 쓴 `a1` 은 그냥 `a1`).
fn collect_pieces(e: &El, sub: bool, out: &mut Vec<(String, bool)>) {
    for k in &e.kids {
        match k {
            Kid::Text(t) => match out.last_mut() {
                Some((last, s)) if *s == sub => last.push_str(t),
                _ => out.push((t.clone(), sub)),
            },
            Kid::El(c) => collect_pieces(c, sub || (c.name == "Subscript" && c.ns.starts_with("clr-namespace:Ptc.Wpf")), out),
        }
    }
}

fn ident(e: &El, cx: &mut Cx) -> R<String> {
    if !e.is(NS_ML, "id") {
        return fail("Z1", format!("이름 자리에 요소 {}", e.name));
    }
    let mut pieces = Vec::new();
    collect_pieces(e, false, &mut pieces);
    let mut name = String::new();
    for (i, (text, sub)) in pieces.iter().enumerate() {
        match (sub, i + 1 == pieces.len()) {
            (false, _) => name.push_str(text),
            (true, true) => name.push_str(&format!("_{text}")),
            (true, false) => name.push_str(&format!("_{{{text}}}")),
        }
    }
    let label = e.attr("labels").unwrap_or("");
    if name.is_empty() || name.chars().any(|c| c.is_whitespace() || c == '.') || !is_single_name(&name, label == "UNIT") {
        return fail("Z1", "패드 이름 규칙에 맞지 않는 이름");
    }
    match label {
        // 상수는 π·e·∞ 만 옮긴다 — 나머지(예: Mathcad 의 g 는 중력가속도)는 패드에서 다른 뜻(g = 그램)이 되므로 옮기지 않는다.
        "CONSTANT" if !matches!(name.as_str(), "π" | "e" | "∞") => fail("Z1", "패드에 없는 Mathcad 상수"),
        "KEYWORD" => fail("Z1", "솔브 블록 밖 키워드"),
        "UNIT" => {
            check_unit(&name, cx);
            if !cx.unit_labels.contains(&name) {
                cx.unit_labels.push(name.clone());
            }
            Ok(name)
        }
        _ => Ok(name),
    }
}

/// 만든 이름 글자가 패드에서 이름 하나(`Ident`, `∞`, 단위 라벨이면 `%`·`°C` 같은 특수 단위 토큰)로만 읽히는가 — 식 문법이 든 이름(`f(1)`)을 식으로 끼워 넣지 않는다.
fn is_single_name(name: &str, unit: bool) -> bool {
    match pad_parse::parse(name, Kind::Fragment) {
        Ok(Source::Fragment(Expr::Ident(_))) => true,
        Ok(Source::Fragment(Expr::Inf)) => name == "∞",
        Ok(Source::Fragment(Expr::Special(_))) => unit,
        _ => false,
    }
}

fn check_unit(name: &str, cx: &mut Cx) {
    if cx.units.lookup(name).is_err() {
        cx.note("U1", format!("단위 이름이 패드 단위 표에 없음: {name}"));
        cx.unknown_units.push(name.to_owned());
    }
}

/// 단위 식(grammar.md §5 `unit_expr`): 이름·수·`*`·`/`·`^`(수 지수)·괄호만.
fn unit(e: &El, cx: &mut Cx) -> R<String> {
    if &*e.ns != NS_ML {
        return fail("Z1", format!("단위 식 밖 요소 {}", e.name));
    }
    match e.name.as_str() {
        "id" => ident(e, cx),
        "real" => Ok(number(e)?.0),
        "parens" => Ok(format!("({})", unit(only_child(e)?, cx)?)),
        "apply" => {
            let kids: Vec<&El> = e.els().collect();
            let Some((op, args)) = kids.split_first() else { return fail("Z1", "빈 apply") };
            let muldiv = |a: &El| a.is(NS_ML, "apply") && a.els().next().is_some_and(|o| o.is(NS_ML, "mult") || o.is(NS_ML, "div"));
            match (op.name.as_str(), args) {
                ("mult", [_, _, ..]) | ("div", [_, _]) => {
                    let sep = if op.name == "mult" { "*" } else { "/" };
                    let mut out = String::new();
                    for (i, a) in args.iter().enumerate() {
                        let t = unit(a, cx)?;
                        if i > 0 {
                            out.push_str(sep);
                        }
                        out.push_str(&if i > 0 && muldiv(a) { format!("({t})") } else { t });
                    }
                    Ok(out)
                }
                ("pow", [base, exp]) => {
                    let b = unit(base, cx)?;
                    let b = if muldiv(base) { format!("({b})") } else { b };
                    Ok(format!("{b}^{}", unit_exponent(exp)?))
                }
                _ => fail("Z1", format!("단위 식 연산자 {}", op.name)),
            }
        }
        other => fail("Z1", format!("단위 식 요소 {other}")),
    }
}

/// 단위 지수 `['-'] number | '(' ['-'] integer '/' integer ')'`.
fn unit_exponent(e: &El) -> R<String> {
    if e.is(NS_ML, "real") {
        return Ok(number(e)?.0);
    }
    let kids: Vec<&El> = e.els().collect();
    match (e.name.as_str(), kids.as_slice()) {
        ("apply", [op, x]) if op.is(NS_ML, "neg") && x.is(NS_ML, "real") => Ok(format!("-{}", number(x)?.0)),
        ("apply", [op, a, b]) if op.is(NS_ML, "div") && a.is(NS_ML, "real") && b.is(NS_ML, "real") => Ok(format!("({}/{})", number(a)?.0, number(b)?.0)),
        _ => fail("Z1", "단위 지수 모양을 모름"),
    }
}

fn left_assoc(args: &[&El], sep: &str, prec: u8, cx: &mut Cx) -> R<P> {
    let mut out = String::new();
    for (i, a) in args.iter().enumerate() {
        let t = wrap(expr(a, cx)?, if i == 0 { prec } else { prec + 1 });
        if i > 0 {
            out.push_str(sep);
        }
        out.push_str(&t);
    }
    Ok((out, prec))
}

fn apply(e: &El, cx: &mut Cx) -> R<P> {
    let kids: Vec<&El> = e.els().collect();
    let Some((head, args)) = kids.split_first() else { return fail("Z1", "빈 apply") };
    if head.is(NS_ML, "id") {
        let name = ident(head, cx)?;
        let list: Vec<&El> = match args {
            [seq] if seq.is(NS_ML, "sequence") => seq.els().collect(),
            _ => args.to_vec(),
        };
        let parts: R<Vec<String>> = list.iter().map(|a| expr(a, cx).map(|p| p.0)).collect();
        return Ok((format!("{name}({})", parts?.join(", ")), ATOM));
    }
    if &*head.ns != NS_ML {
        return fail("Z1", format!("연산자 요소 {}", head.name));
    }
    let op = head.name.as_str();
    let n = args.len();
    let arity = |ok: bool| if ok { Ok(()) } else { fail("Z1", format!("{op} 의 피연산자 수 {n}")) };
    match op {
        "plus" => {
            arity(n >= 2)?;
            left_assoc(args, " + ", ADD, cx)
        }
        "minus" => {
            arity(n == 2)?;
            left_assoc(args, " - ", ADD, cx)
        }
        "mult" => {
            arity(n >= 2)?;
            left_assoc(args, "*", MUL, cx)
        }
        "div" => {
            arity(n == 2)?;
            left_assoc(args, "/", MUL, cx)
        }
        "pow" => {
            arity(n == 2)?;
            let base = wrap(expr(args[0], cx)?, POW + 1);
            let exp = wrap(expr(args[1], cx)?, POW);
            Ok((format!("{base}^{exp}"), POW))
        }
        "neg" => {
            arity(n == 1)?;
            Ok((format!("-{}", wrap(expr(args[0], cx)?, NEG + 1)), NEG))
        }
        "equal" | "notEqual" | "lessThan" | "greaterThan" | "lessOrEqual" | "greaterOrEqual" => {
            arity(n == 2)?;
            let sym = match op {
                "equal" => "==",
                "notEqual" => "!=",
                "lessThan" => "<",
                "greaterThan" => ">",
                "lessOrEqual" => "<=",
                _ => ">=",
            };
            left_assoc(args, &format!(" {sym} "), CMP, cx)
        }
        "and" => {
            arity(n >= 2)?;
            left_assoc(args, " and ", AND, cx)
        }
        "or" | "xor" => {
            arity(n >= 2)?;
            left_assoc(args, &format!(" {op} "), OR, cx)
        }
        "not" => {
            arity(n == 1)?;
            Ok((format!("not {}", wrap(expr(args[0], cx)?, NOT)), NOT))
        }
        "absval" => {
            arity(n == 1)?;
            Ok((format!("abs({})", expr(args[0], cx)?.0), ATOM))
        }
        "factorial" => {
            arity(n == 1)?;
            Ok((format!("{}!", wrap(expr(args[0], cx)?, ATOM)), ATOM))
        }
        // 인덱스: 자식 둘(이름, 첨자)만 본 모양이다. 다중 인덱스 `M[i,j]` 는 노트가 못 봤으므로 Z1.
        "indexer" => {
            arity(n == 2)?;
            Ok((format!("{}[{}]", wrap(expr(args[0], cx)?, ATOM), expr(args[1], cx)?.0), ATOM))
        }
        // 값 + 단위(노트 §6): 값이 수 철자이고 단위 글이 이름으로 시작하면 `3 kN`, 아니면 `값*단위`.
        "scale" => {
            arity(n == 2)?;
            let value = expr(args[0], cx)?;
            let u = unit(args[1], cx)?;
            let plain_number = value.1 == ATOM && value.0.starts_with(|c: char| c.is_ascii_digit() || c == '.');
            if plain_number && u.starts_with(|c: char| c.is_alphabetic() || matches!(c, '°' | '%' | '$' | 'Δ')) {
                return Ok((format!("{} {u}", value.0), MUL));
            }
            let u = if u.contains(['*', '/']) { format!("({u})") } else { u };
            Ok((format!("{}*{u}", wrap(value, MUL)), MUL))
        }
        // 한 피연산자 `√x` 만 안다. 둘 이상(ⁿ√)은 노트가 순서를 못 봤다.
        "nthRoot" => {
            arity(n == 1)?;
            Ok((format!("sqrt({})", expr(args[0], cx)?.0), ATOM))
        }
        other => fail("Z1", format!("연산자 {other}")),
    }
}

/// `matrix` 는 `apply` 가 아니라 독립 요소다(노트 §7). 자식 순서(행 우선/열 우선)는 노트가 못 봤다 — 벡터와 대칭 배열이 아니면 Z1 로 알린다.
fn matrix(e: &El, cx: &mut Cx) -> R<P> {
    let dim = |k: &str| e.attr(k).and_then(|v| v.parse::<usize>().ok());
    let (Some(rows), Some(cols)) = (dim("rows"), dim("cols")) else { return fail("Z1", "행렬 크기를 읽을 수 없음") };
    let kids: Vec<&El> = e.els().collect();
    if rows == 0 || cols == 0 || rows.checked_mul(cols) != Some(kids.len()) {
        return fail("Z1", "행렬 크기와 원소 수가 다름");
    }
    let items: R<Vec<String>> = kids.iter().map(|k| expr(k, cx).map(|p| p.0)).collect();
    let items = items?;
    let at = |r: usize, c: usize| &items[r * cols + c];
    if rows > 1 && cols > 1 && !(rows == cols && (0..rows).all(|r| (0..cols).all(|c| at(r, c) == at(c, r)))) {
        cx.note("Z1", "행렬 자식 순서 확인 필요(행 우선으로 가정)".into());
    }
    let body: Vec<String> = (0..rows).map(|r| (0..cols).map(|c| at(r, c).as_str()).collect::<Vec<_>>().join(", ")).collect();
    Ok((format!("[{}]", body.join("; ")), ATOM))
}
