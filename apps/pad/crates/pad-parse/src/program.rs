//! 프로그램 문법(P3 `program` 영역) — grammar.md §13. 기존 `Stmt` 는 건드리지 않고 별도 진입 `parse_program` 이다.
//!
//! 줄 단위: 줄마다 문장 하나, 블록은 `end` 로 닫는다(들여쓰기는 뜻이 없다). 줄 안 식·조건은 기존 `parse(…, Fragment)` 를 그대로 쓴다.
//! 키워드·`←` 는 [Q-P 사용자 2026-11-09 '전부 권장안', note-0371]. 블록 닫개 `end`·`for … in`·총길이 상한은 [사용자 2026-11-09].
use crate::ast::*;
use crate::{Error, Kind, MAX_DEPTH, Source, parse, print as pr};

/// 프로그램 총길이 상한(유니코드 스칼라 수) [사용자 2026-11-09] — 줄마다는 `MAX_LENGTH` 가 따로 막는다.
pub const MAX_PROGRAM_LENGTH: usize = 65_536;

type Block = Vec<PStmt>;

#[derive(Clone, Debug, PartialEq)]
pub struct Program(pub Block);

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // 문장당 한 번 만드는 AST.
pub enum PStmt {
    /// 지역 정의 `x ← e`·`v[i] ← e`(`index` 비면 이름 하나).
    Local { name: Name, index: Vec<Expr>, expr: Expr },
    /// 식 한 줄(값만 계산, 대입 없음).
    Eval(Expr),
    /// `if c … else if c … otherwise … end`.
    If { branches: Vec<(Expr, Block)>, otherwise: Option<Block> },
    /// `for i in 범위|식 … end` — 범위는 `a..b`·`a, b..c`(§4.2) 꼴을 그대로 받는다.
    For { var: Name, iter: Rhs, body: Block },
    While { cond: Expr, body: Block },
    Break,
    Continue,
    Return(Option<Expr>),
    /// `try … on error … end`.
    Try { body: Block, on_error: Block },
}

#[allow(clippy::large_enum_variant)] // 열린 블록당 한 번 만드는 임시 값.
enum Open {
    If { done: Vec<(Expr, Block)>, cond: Option<Expr> },
    For { var: Name, iter: Rhs },
    While(Expr),
    Try(Option<Block>),
}

struct Frame {
    open: Open,
    cur: Block,
    at: (usize, usize),
}

fn shifted(e: Error, off: usize, f: impl Fn(usize) -> usize) -> Error {
    Error::new(e.msg, (off + f(e.span.0), off + f(e.span.1)))
}

fn trimmed(s: &str, off: usize) -> (&str, usize) {
    let t = s.trim_start();
    (t.trim_end(), off + s.len() - t.len())
}

fn word(s: &str) -> (&str, &str) {
    let n = s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
    s.split_at(n)
}

fn expr(s: &str, off: usize) -> Result<Expr, Error> {
    match parse(s, Kind::Fragment).map_err(|e| shifted(e, off, |p| p))? {
        Source::Fragment(e) => Ok(e),
        Source::Statement(_) => unreachable!("Fragment 파싱은 식만 낸다"),
    }
}

/// 문장 줄의 최상위(괄호·문자열 밖) 첫 `←`·`<-` 위치와 바이트 길이. `a<-b` 처럼 붙여 쓴 `<-` 는 정의, 띄운 `a < -b` 는 비교.
fn find_arrow(line: &str) -> Option<(usize, usize)> {
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    let mut it = line.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if in_str {
            (esc, in_str) = (!esc && c == '\\', esc || c != '"');
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '←' if depth == 0 => return Some((i, c.len_utf8())),
            '<' if depth == 0 && it.peek().is_some_and(|n| n.1 == '-') => return Some((i, 2)),
            _ => {}
        }
    }
    None
}

/// `x ← e` → 기존 정의 파서(`x := e`)에 맡기고 대상·오른쪽을 점검한다.
fn local(line: &str, off: usize, (a, len): (usize, usize)) -> Result<PStmt, Error> {
    let bad = |m: &str| Error::new(m, (off, off + line.len()));
    let masked = format!("{}:={}", &line[..a], &line[a + len..]);
    let map = |p: usize| if p <= a { p } else { p + len - 2 };
    let st = match parse(&masked, Kind::Statement).map_err(|e| shifted(e, off, map))? {
        Source::Statement(s) => s,
        Source::Fragment(_) => unreachable!("Statement 파싱은 문장만 낸다"),
    };
    match st {
        Stmt::Def { target: Target::Name(name), rhs: Rhs::Expr(expr), show: None } => {
            Ok(PStmt::Local { name, index: vec![], expr })
        }
        Stmt::Def { target: Target::Index(name, index), rhs: Rhs::Expr(expr), show: None } => {
            Ok(PStmt::Local { name, index, expr })
        }
        Stmt::Def { target: Target::Func(..), .. } => Err(bad("프로그램 안에서는 함수를 정의할 수 없다(`이름 ← 식` 꼴만)")),
        _ => Err(bad("지역 정의는 `이름 ← 식` 또는 `이름[첨자] ← 식` 꼴")),
    }
}

/// `for NAME in ITER` 머리. 범위는 정의 파서의 `rhs` 를 빌린다(`x:=ITER`).
fn for_head(rest: &str, off: usize) -> Result<(Name, Rhs), Error> {
    let err = |m: &str| Error::new(m, (off, off + rest.len()));
    let pos = rest
        .match_indices("in")
        .find(|(i, _)| {
            let (b, a) = (&rest[..*i], &rest[i + 2..]);
            b.ends_with(char::is_whitespace) && a.starts_with(char::is_whitespace)
        })
        .map(|(i, _)| i)
        .ok_or_else(|| err("`for 이름 in 범위` 꼴이어야 한다"))?;
    let (var, voff) = trimmed(&rest[..pos], off);
    let Expr::Ident(name) = expr(var, voff)? else { return Err(err("`for` 변수는 이름 하나")) };
    let (iter, ioff) = trimmed(&rest[pos + 2..], off + pos + 2);
    let prefix = "x:=";
    let src = format!("{prefix}{iter}");
    let map = |p: usize| p.saturating_sub(prefix.len());
    match parse(&src, Kind::Statement).map_err(|e| shifted(e, ioff, map))? {
        Source::Statement(Stmt::Def { target: Target::Name(_), rhs, show: None }) => Ok((name, rhs)),
        _ => Err(Error::new("`for … in` 뒤는 범위 또는 식", (ioff, ioff + iter.len()))),
    }
}

/// 프로그램 텍스트 → AST. 줄마다 문장 하나, 빈 줄은 건너뛴다.
pub fn parse_program(src: &str) -> Result<Program, Error> {
    let n = src.chars().count();
    if n > MAX_PROGRAM_LENGTH {
        return Err(Error::new(format!("프로그램 길이 상한 {MAX_PROGRAM_LENGTH} 자를 넘음({n} 자)"), (0, src.len())));
    }
    let mut root: Block = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut pos = 0;
    for raw in src.split('\n') {
        let start = pos;
        pos += raw.len() + 1;
        let (line, off) = trimmed(raw.strip_suffix('\r').unwrap_or(raw), start);
        if line.is_empty() {
            continue;
        }
        let at = (off, off + line.len());
        let (kw, rest) = word(line);
        let (rest, roff) = trimmed(rest, off + kw.len());
        let in_loop = stack.iter().any(|f| matches!(f.open, Open::For { .. } | Open::While(_)));
        let need = |what: &str| Err(Error::new(format!("`{kw}` 뒤에 {what}가 와야 한다"), at));
        let mut push = |s: PStmt, stack: &mut Vec<Frame>| match stack.last_mut() {
            Some(f) => f.cur.push(s),
            None => root.push(s),
        };
        let open = |o: Open, stack: &mut Vec<Frame>| {
            if stack.len() >= MAX_DEPTH {
                return Err(Error::new(format!("블록 깊이 상한 {MAX_DEPTH} 을 넘음"), at));
            }
            stack.push(Frame { open: o, cur: vec![], at });
            Ok(())
        };
        match kw {
            "if" if rest.is_empty() => return need("조건"),
            "if" => open(Open::If { done: vec![], cond: Some(expr(rest, roff)?) }, &mut stack)?,
            "else" if word(rest).0 == "if" => {
                let (c, coff) = trimmed(&rest[2..], roff + 2);
                if c.is_empty() {
                    return need("조건");
                }
                let c = expr(c, coff)?;
                match stack.last_mut() {
                    Some(Frame { open: Open::If { done, cond: cond @ Some(_) }, cur, .. }) => {
                        done.push((cond.replace(c).expect("Some"), std::mem::take(cur)));
                    }
                    _ => return Err(Error::new("`else if` 앞에 `if` 가 없다(또는 이미 `otherwise`)", at)),
                }
            }
            "else" if rest.is_empty() => return Err(Error::new("마지막 갈래는 `else` 가 아니라 `otherwise`", at)),
            "otherwise" if rest.is_empty() => match stack.last_mut() {
                Some(Frame { open: Open::If { done, cond: cond @ Some(_) }, cur, .. }) => {
                    done.push((cond.take().expect("Some"), std::mem::take(cur)));
                }
                _ => return Err(Error::new("`otherwise` 앞에 `if` 가 없다(또는 이미 `otherwise`)", at)),
            },
            "while" if rest.is_empty() => return need("조건"),
            "while" => open(Open::While(expr(rest, roff)?), &mut stack)?,
            "for" if rest.is_empty() => return need("`이름 in 범위`"),
            "for" => {
                let (var, iter) = for_head(rest, roff)?;
                open(Open::For { var, iter }, &mut stack)?;
            }
            "try" if rest.is_empty() => open(Open::Try(None), &mut stack)?,
            "on" if rest == "error" => match stack.last_mut() {
                Some(Frame { open: Open::Try(body @ None), cur, .. }) => *body = Some(std::mem::take(cur)),
                _ => return Err(Error::new("`on error` 앞에 `try` 가 없다(또는 이미 `on error`)", at)),
            },
            "break" | "continue" if rest.is_empty() => {
                if !in_loop {
                    return Err(Error::new(format!("`{kw}` 는 `for`·`while` 안에서만 쓴다"), at));
                }
                push(if kw == "break" { PStmt::Break } else { PStmt::Continue }, &mut stack);
            }
            "return" => {
                let e = if rest.is_empty() { None } else { Some(expr(rest, roff)?) };
                push(PStmt::Return(e), &mut stack);
            }
            "end" if rest.is_empty() => {
                let Some(Frame { open, cur, at: opened }) = stack.pop() else {
                    return Err(Error::new("짝 없는 `end`", at));
                };
                let s = match open {
                    Open::If { mut done, cond } => match cond {
                        Some(c) => {
                            done.push((c, cur));
                            PStmt::If { branches: done, otherwise: None }
                        }
                        None => PStmt::If { branches: done, otherwise: Some(cur) },
                    },
                    Open::For { var, iter } => PStmt::For { var, iter, body: cur },
                    Open::While(cond) => PStmt::While { cond, body: cur },
                    Open::Try(Some(body)) => PStmt::Try { body, on_error: cur },
                    Open::Try(None) => return Err(Error::new("`try` 에 `on error` 가 없다", opened)),
                };
                push(s, &mut stack);
            }
            // 키워드가 아닌 줄 — `end + 1`·`try ← 3` 처럼 낱말만 같은 경우도 여기로 온다.
            _ => {
                let s = match find_arrow(line) {
                    Some(a) => local(line, off, a)?,
                    None => PStmt::Eval(expr(line, off).map_err(|e| {
                        let hint = if line.contains(":=") || line.contains('≔') { " — 프로그램 안 정의는 `←` (입력 `<-`)" } else { "" };
                        Error::new(format!("{}{hint}", e.msg), e.span)
                    })?),
                };
                push(s, &mut stack);
            }
        }
    }
    if let Some(f) = stack.last() {
        return Err(Error::new("`end` 로 닫히지 않은 블록", f.at));
    }
    if root.is_empty() {
        return Err(Error::new("빈 프로그램", (0, src.len())));
    }
    Ok(Program(root))
}

fn lhs(name: &Name, index: &[Expr]) -> Expr {
    let id = Expr::Ident(name.clone());
    if index.is_empty() { id } else { Expr::Index(Box::new(id), index.to_vec()) }
}

/// 범위/식의 정본 글 — 정의문 `x := …` 의 오른쪽을 빌린다(`rhs` 출력이 print 모듈 안에 숨어 있다).
fn rhs_text(r: &Rhs) -> String {
    let def = Stmt::Def { target: Target::Name(Name(vec![])), rhs: r.clone(), show: None };
    let s = pr::stmt(&def);
    s.split_once(" := ").map_or_else(|| s.clone(), |x| x.1.to_string())
}

fn block_text(b: &[PStmt], d: usize, out: &mut Vec<String>) {
    let pad = "  ".repeat(d);
    for s in b {
        let line = |out: &mut Vec<String>, s: String| out.push(format!("{pad}{s}"));
        match s {
            PStmt::Local { name, index, expr } => line(out, format!("{} ← {}", pr::expr(&lhs(name, index)), pr::expr(expr))),
            PStmt::Eval(e) => line(out, pr::expr(e)),
            PStmt::If { branches, otherwise } => {
                for (i, (c, body)) in branches.iter().enumerate() {
                    line(out, format!("{}{}", if i == 0 { "if " } else { "else if " }, pr::expr(c)));
                    block_text(body, d + 1, out);
                }
                if let Some(body) = otherwise {
                    out.push(format!("{pad}otherwise"));
                    block_text(body, d + 1, out);
                }
                out.push(format!("{pad}end"));
            }
            PStmt::For { var, iter, body } => {
                out.push(format!("{pad}for {} in {}", var, rhs_text(iter)));
                block_text(body, d + 1, out);
                out.push(format!("{pad}end"));
            }
            PStmt::While { cond, body } => {
                out.push(format!("{pad}while {}", pr::expr(cond)));
                block_text(body, d + 1, out);
                out.push(format!("{pad}end"));
            }
            PStmt::Break => line(out, "break".into()),
            PStmt::Continue => line(out, "continue".into()),
            PStmt::Return(None) => line(out, "return".into()),
            PStmt::Return(Some(e)) => line(out, format!("return {}", pr::expr(e))),
            PStmt::Try { body, on_error } => {
                out.push(format!("{pad}try"));
                block_text(body, d + 1, out);
                out.push(format!("{pad}on error"));
                block_text(on_error, d + 1, out);
                out.push(format!("{pad}end"));
            }
        }
    }
}

/// AST → 정본 프로그램 텍스트(들여쓰기 2칸, `←`, 끝 개행 없음). `parse_program` 이 낸 AST 는 블록 깊이가 늘 상한 안이다.
#[doc(hidden)] // 시험 전용 — 제품 코드는 안 부른다.
pub fn print_program(p: &Program) -> String {
    let mut out = Vec::new();
    block_text(&p.0, 0, &mut out);
    out.join("\n")
}

/// LaTeX 에서 범위 오른쪽만 — 정의문 LaTeX 의 `\mathrel{\coloneq}` 뒤를 빌린다(`rhs` 가 latex_out 안에 숨어 있다).
fn rhs_latex(o: &crate::latex_out::Out, r: &Rhs) -> Result<String, Error> {
    let x = Name(vec![Piece { sub: false, text: "x".into() }]);
    let s = o.stmt(&Stmt::Def { target: Target::Name(x), rhs: r.clone(), show: None })?;
    Ok(s.split_once("\\coloneq}").map_or_else(|| s.clone(), |x| x.1.to_string()))
}

fn block_latex(o: &crate::latex_out::Out, b: &[PStmt], d: usize, out: &mut Vec<String>) -> Result<(), Error> {
    let pad = "\\quad ".repeat(d);
    let kw = |k: &str| format!("\\mathbf{{{k}}}");
    for s in b {
        match s {
            PStmt::Local { name, index, expr } => {
                out.push(format!("{pad}{}\\leftarrow {}", o.expr(&lhs(name, index))?, o.expr(expr)?));
            }
            PStmt::Eval(e) => out.push(format!("{pad}{}", o.expr(e)?)),
            PStmt::If { branches, otherwise } => {
                for (i, (c, body)) in branches.iter().enumerate() {
                    let k = if i == 0 { kw("if") } else { kw("else\\ if") };
                    out.push(format!("{pad}{k}\\ {}", o.expr(c)?));
                    block_latex(o, body, d + 1, out)?;
                }
                if let Some(body) = otherwise {
                    out.push(format!("{pad}{}", kw("otherwise")));
                    block_latex(o, body, d + 1, out)?;
                }
            }
            PStmt::For { var, iter, body } => {
                let v = o.expr(&Expr::Ident(var.clone()))?;
                out.push(format!("{pad}{}\\ {v}\\ {}\\ {}", kw("for"), kw("in"), rhs_latex(o, iter)?));
                block_latex(o, body, d + 1, out)?;
            }
            PStmt::While { cond, body } => {
                out.push(format!("{pad}{}\\ {}", kw("while"), o.expr(cond)?));
                block_latex(o, body, d + 1, out)?;
            }
            PStmt::Break => out.push(format!("{pad}{}", kw("break"))),
            PStmt::Continue => out.push(format!("{pad}{}", kw("continue"))),
            PStmt::Return(None) => out.push(format!("{pad}{}", kw("return"))),
            PStmt::Return(Some(e)) => out.push(format!("{pad}{}\\ {}", kw("return"), o.expr(e)?)),
            PStmt::Try { body, on_error } => {
                out.push(format!("{pad}{}", kw("try")));
                block_latex(o, body, d + 1, out)?;
                out.push(format!("{pad}{}", kw("on\\ error")));
                block_latex(o, on_error, d + 1, out)?;
            }
        }
    }
    Ok(())
}

/// AST → LaTeX(정적 조판, 읽기용 — 되읽기 없음). 줄마다 `array` 한 행, 블록은 `\quad` 들여쓰기이고 `end` 는 쓰지 않는다.
#[doc(hidden)] // 시험 전용 — 제품 코드는 안 부른다.
pub fn program_to_latex(p: &Program, is_unit: &dyn Fn(&Name) -> bool) -> Result<String, Error> {
    let o = crate::latex_out::Out { is_unit };
    let mut rows = Vec::new();
    block_latex(&o, &p.0, 0, &mut rows)?;
    Ok(format!("\\begin{{array}}{{l}}\n{}\n\\end{{array}}", rows.join(" \\\\\n")))
}
