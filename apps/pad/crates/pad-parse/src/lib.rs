//! 패드 선형 문법 파서 — crates/pad-parse/grammar.md(§10 EBNF 정본), design-plan.md §1.2·§8.1.
//!
//! 텍스트 → AST → 정본 텍스트, AST → LaTeX, LaTeX 부분집합(§8) → 텍스트.
#![forbid(unsafe_code)]

pub mod ast;
mod deps;
mod latex_in;
mod latex_out;
mod lexer;
mod parser;
mod print;
pub mod program;

pub use ast::*;
pub use deps::{Deps, deps};

/// 안전 파서 상한 — OdysseySolver `orca_solver/struct/readers/apdl/expressions.py` 의
/// MAX_LENGTH·MAX_TOKENS·MAX_DEPTH 그대로(design-plan §10 "pad-parse 의 길이·깊이·토큰 상한 규칙").
pub const MAX_LENGTH: usize = 4096;
pub const MAX_TOKENS: usize = 512;
pub const MAX_DEPTH: usize = 64;
/// LaTeX 쪽 길이 상한 [사용자 2026-11-03] — 패드 한 글자의 가장 긴 LaTeX 꼴 `\textasciicircum{}`(18 자) × MAX_LENGTH.
/// 정본 텍스트 상한은 그대로 MAX_LENGTH, 이 값은 내보낸 LaTeX 가 다시 읽히게 하는 예산이다.
pub(crate) const MAX_LATEX_LENGTH: usize = 18 * MAX_LENGTH;

/// 오류. `span` 은 입력 문자열의 바이트 위치 `[시작, 끝)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub msg: String,
    pub span: (usize, usize),
}

impl Error {
    pub(crate) fn new(msg: impl Into<String>, span: (usize, usize)) -> Self {
        Error { msg: msg.into(), span }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (위치 {}..{})", self.msg, self.span.0, self.span.1)
    }
}

impl std::error::Error for Error {}

/// 확정 문장(§2.2) 또는 편집 중 조각(§9 '조각' = 식 하나).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Statement,
    Fragment,
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // 문장당 한 번 만드는 AST — 크기보다 패턴 매칭 단순함.
pub enum Source {
    Statement(Stmt),
    Fragment(Expr),
}

/// 패드 텍스트 → AST.
pub fn parse(src: &str, kind: Kind) -> Result<Source, Error> {
    parser::parse_src(src, kind, false)
}

/// 이름과 그 바이트 위치 `[시작, 끝)`.
pub type NameAt = (Name, (usize, usize));

/// 식 글에서 값으로 읽히는 이름 토큰과 그 바이트 위치 `[시작, 끝)` — 렉서의 이름 경계 그대로(`x_{A1}` 는 한 이름).
/// 호출 자리(`f (…)`)·필드 이름(`a.b` 의 `a`·`b`)은 뺀다. 시트가 칸 참조를 토큰 경계에서 찾는 데 쓴다. 렉서 오류는 그대로 돌려준다.
pub fn variable_names(src: &str) -> Result<Vec<NameAt>, Error> {
    use lexer::Tok;
    let toks = lexer::lex(src, false)?;
    let tok = |i: Option<usize>| i.and_then(|i| toks.get(i)).map(|t| &t.tok);
    Ok(toks
        .iter()
        .enumerate()
        .filter_map(|(i, t)| match &t.tok {
            Tok::Ident(n) if !matches!(tok(Some(i + 1)), Some(Tok::LParen | Tok::Dot)) && tok(i.checked_sub(1)) != Some(&Tok::Dot) => Some((n.clone(), t.span)),
            _ => None,
        })
        .collect())
}

/// AST 깊이(뿌리→잎 가장 긴 경로의 식·단위 식 노드 수, 잎 포함)가 `MAX_DEPTH` 를 넘는가.
/// 누적형 연산자(`a+b+…`·`x!!…`)도 여기서 센다. 손으로 만든 공개 AST 도 받으므로 재귀 없이 센다.
pub(crate) fn too_deep(src: &Source) -> bool {
    enum N<'a> {
        E(&'a Expr),
        U(&'a UnitExpr),
    }
    let mut st: Vec<(N, usize)> = Vec::new();
    let mut root = |n| st.push((n, 1));
    match src {
        Source::Fragment(e) => root(N::E(e)),
        Source::Statement(s) => {
            let (t, rhs, show, more): (Option<&Target>, Option<&Rhs>, Option<&UnitExpr>, Vec<&Expr>) = match s {
                Stmt::Def { target, rhs, show } => (Some(target), Some(rhs), show.as_ref().and_then(|u| u.as_ref()), vec![]),
                Stmt::Global { rhs, show, .. } => (None, Some(rhs), show.as_ref().and_then(|u| u.as_ref()), vec![]),
                Stmt::Eval { expr, unit } => (None, None, unit.as_ref(), vec![expr]),
                Stmt::Symbolic { target, expr, args, .. } => {
                    (target.as_ref(), None, None, std::iter::once(expr).chain(args).collect())
                }
                Stmt::UnitDef { unit, .. } => (None, None, Some(unit), vec![]),
                Stmt::Clear(_) => (None, None, None, vec![]),
            };
            if let Some(Target::Index(_, i)) = t {
                i.iter().for_each(|e| root(N::E(e)));
            }
            match rhs {
                Some(Rhs::Expr(e)) => root(N::E(e)),
                Some(Rhs::Range { start, next, end }) => {
                    [Some(start), next.as_ref(), Some(end)].into_iter().flatten().for_each(|e| root(N::E(e)))
                }
                None => {}
            }
            show.into_iter().for_each(|u| root(N::U(u)));
            more.into_iter().for_each(|e| root(N::E(e)));
        }
    }
    while let Some((n, d)) = st.pop() {
        if d > MAX_DEPTH {
            return true;
        }
        let d = d + 1;
        match n {
            N::U(u) => {
                // 단위 사슬 `m/s/kg` 도 식 `a/b/c` 처럼 왼쪽 결합 — 첫 항이 d−1+k 로 가장 깊고 j 번째 뒤 항은 d+k−j, 묶음은 그 한 단계 아래.
                let k = u.rest.len();
                if d - 1 + k > MAX_DEPTH {
                    return true;
                }
                for (j, t) in std::iter::once(&u.first).chain(u.rest.iter().map(|r| &r.1)).enumerate() {
                    if let UTerm::Group(g) = t {
                        st.push((N::U(g), d + k - j.max(1) + 1));
                    }
                }
            }
            N::E(e) => match e {
                Expr::Paren(x) | Expr::Unary(_, x) | Expr::Fact(x) | Expr::Field(x, _) => st.push((N::E(x), d)),
                Expr::Binary(_, a, b) => st.extend([(N::E(a), d), (N::E(b), d)]),
                Expr::Call(f, a) | Expr::Index(f, a) => {
                    st.push((N::E(f), d));
                    st.extend(a.iter().map(|x| (N::E(x), d)));
                }
                Expr::Matrix(rows) => st.extend(rows.iter().flatten().map(|x| (N::E(x), d))),
                Expr::Binder(_, a) => st.extend(a.iter().map(|x| (N::E(x), d))),
                Expr::Conv(x, u) => st.extend([(N::E(x), d), (N::U(u), d)]),
                Expr::Num(_) | Expr::Imag(..) | Expr::Str(_) | Expr::Ident(_) | Expr::Special(_) | Expr::Inf => {}
            },
        }
    }
    false
}

pub(crate) fn depth_error(span: (usize, usize)) -> Error {
    Error::new(format!("깊이 상한 {MAX_DEPTH} 을 넘음"), span)
}

/// AST → 정본 패드 텍스트(§9 머리 '정본 서식'). `parse` 가 낸 AST 는 늘 깊이 상한 안이다.
/// 손으로 만든 AST 가 상한을 넘으면 스택 넘침 대신 panic 한다.
pub fn print(src: &Source) -> String {
    assert!(!too_deep(src), "print: AST 깊이 상한 {MAX_DEPTH} 을 넘음");
    match src {
        Source::Statement(s) => print::stmt(s),
        Source::Fragment(e) => print::expr(e),
    }
}

/// AST → LaTeX(§8, AST 그대로). `is_unit` 은 이름이 단위 표로 해소되는지(→ `\mathrm`) — 해소는 pad-core 몫.
pub fn to_latex(src: &Source, is_unit: &dyn Fn(&Name) -> bool) -> Result<String, Error> {
    if too_deep(src) {
        return Err(depth_error((0, 0)));
    }
    let out = latex_out::Out { is_unit };
    let tex = match src {
        Source::Statement(s) => out.stmt(s),
        Source::Fragment(e) => out.expr(e),
    }?;
    // 가져오기(latex_to_text)가 받는 길이 안이어야 왕복된다.
    let n = tex.chars().count();
    if n > MAX_LATEX_LENGTH {
        return Err(Error::new(format!("LaTeX 출력이 길이 상한 {MAX_LATEX_LENGTH} 자를 넘음({n} 자)"), (0, 0)));
    }
    Ok(tex)
}

/// LaTeX 부분집합(§8 목록) → 정본 패드 텍스트. 목록 밖은 위치와 함께 오류.
pub fn latex_to_text(latex: &str, kind: Kind) -> Result<String, Error> {
    latex_in::latex_to_text(latex, kind)
}
