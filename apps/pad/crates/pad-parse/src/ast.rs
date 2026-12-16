//! AST — grammar.md §2·§3·§4·§5·§10.

/// 이름 조각. `sub` 이면 리터럴 첨자(§3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub sub: bool,
    pub text: String,
}

/// 이름 = 조각 배열(§3). `H_2SO_4` = [H, _2SO_4](첨자 안 `_` 는 글자, §12-16), `H_{2}SO_{4}` = [H, _2, SO, _4], `x_1` = `x_{1}` = [x, _1].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Name(pub Vec<Piece>);

impl std::fmt::Display for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&crate::print::name(self))
    }
}

/// 생략 곱 표지 — 정본 서식(`2 x`)에만 쓰고 AST 비교에서는 무시한다(§5 "`2 m` 과 `2*m` 은 같은 AST").
#[derive(Clone, Copy, Debug, Default)]
pub struct Implicit(pub bool);

impl PartialEq for Implicit {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul(Implicit),
    Div,
    /// `×` — 3-벡터 외적 노드 `Cross(a, b)`(§2.1 4행, §12-8).
    Cross,
    Pow,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
    Xor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Pos,
    Not,
}

/// 내장 바인더(§7, §12-14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binder {
    Sum,
    Product,
    Integral,
    Limit,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// 숫자 철자(정본: `.5` → `0.5`, 진법·지수 철자는 보존 §1).
    Num(String),
    /// 허수 `4i`·`2.5j` — (숫자 철자, 접미 글자).
    Imag(String, char),
    /// 문자열 값(escape 해독 뒤).
    Str(String),
    Ident(Name),
    /// 특수 단위 토큰 `%`·`$`·`°`·`°C`·`Δ°C`(§1).
    Special(String),
    Inf,
    /// 사용자가 쓴 괄호(정본 출력에 남긴다 — §9 #37 `not (a < b)`).
    Paren(Box<Expr>),
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    /// 필드 접근 `R.key` — 바탕은 이름 또는 필드 접근, 키는 이름 사용이 아니다(§2.1·§7, X12).
    Field(Box<Expr>, Name),
    /// 배열 인덱스 `v[i]`·`M[i, j]`(§3).
    Index(Box<Expr>, Vec<Expr>),
    Fact(Box<Expr>),
    /// 행렬 리터럴 `[a, b; c, d]`(§4.1) — 행 목록.
    Matrix(Vec<Vec<Expr>>),
    /// `sum(e, i, a, b)` 등 — 둘째 인자는 이름(§7).
    Binder(Binder, Vec<Expr>),
    /// `expr to unit_expr`(§5).
    Conv(Box<Expr>, UnitExpr),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Name(Name),
    Func(Name, Vec<Name>),
    Index(Name, Vec<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)] // 문장당 한 번 만드는 AST — 크기보다 패턴 매칭 단순함.
pub enum Rhs {
    Expr(Expr),
    /// `start[, next]..end`(§4.2) — 정의 오른쪽 전용.
    Range { start: Expr, next: Option<Expr>, end: Expr },
}

/// 문장(§2.2·§10). `show` 는 `"=" [unit_expr]` 꼬리(없음 / `=` 만 / `= 단위`).
#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Def { target: Target, rhs: Rhs, show: Option<Option<UnitExpr>> },
    Global { name: Name, rhs: Rhs, show: Option<Option<UnitExpr>> },
    Eval { expr: Expr, unit: Option<UnitExpr> },
    Symbolic { target: Option<Target>, expr: Expr, keyword: Option<Name>, args: Vec<Expr> },
    UnitDef { name: Name, unit: UnitExpr },
    Clear(Name),
}

/// 단위 식(§5) `uterm { ('*'|'/') uterm }`. 앞자리 괄호와 항 하나짜리 괄호는 풀어 둔다(뜻이 같다).
#[derive(Clone, Debug, PartialEq)]
pub struct UnitExpr {
    pub first: UTerm,
    pub rest: Vec<(UOp, UTerm)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UOp {
    Mul,
    Div,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UTerm {
    Name(UName, Option<UExp>),
    Num(String),
    Group(Box<UnitExpr>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UName {
    Ident(Name),
    Special(String),
}

/// 단위 지수 `uexp = ['-'] number | '(' ['-'] integer '/' integer ')'`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UExp {
    Num { neg: bool, text: String },
    Ratio { neg: bool, num: String, den: String },
}
