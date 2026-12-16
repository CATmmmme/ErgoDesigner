//! 재귀 하강 파서 — grammar.md §10 EBNF 를 그대로 따른다.
use crate::ast::*;
use crate::lexer::{Kw, Tok, Token, lex};
use crate::{Error, Kind, MAX_DEPTH, MAX_LENGTH, Source};

type R<T> = Result<T, Error>;

pub(crate) fn parse_src(src: &str, kind: Kind, groups: bool) -> R<Source> {
    // LaTeX 중간 텍스트의 간격·묶음은 정본 글자가 아니다. 정본 길이는 아래에서 검사한다.
    let n = src.chars().count();
    if !groups && n > MAX_LENGTH {
        return Err(Error::new(format!("길이 상한 {MAX_LENGTH} 자를 넘음({n} 자)"), (0, src.len())));
    }
    let toks = lex(src, groups)?;
    if toks.is_empty() {
        return Err(Error::new("빈 입력", (0, src.len())));
    }
    let mut p = P { t: &toks, pos: 0, depth: 0, end: src.len() };
    let out = match kind {
        Kind::Statement => Source::Statement(p.statement()?),
        Kind::Fragment => Source::Fragment(p.expr()?),
    };
    if p.pos < toks.len() {
        return p.err("여기서 끝나야 한다");
    }
    // 재귀(`enter`)로 세지 않는 누적형 연산자·거듭제곱 사슬까지 만든 AST 자체의 깊이로 막는다.
    if crate::too_deep(&out) {
        return Err(crate::depth_error((0, src.len())));
    }
    // 정본(공백 추가)도 다시 읽혀야 한다(§9 왕복) — 길이 예산은 정본 기준.
    let m = crate::print(&out).chars().count();
    if m > MAX_LENGTH {
        return Err(Error::new(format!("정본 출력이 길이 상한 {MAX_LENGTH} 자를 넘음({m} 자)"), (0, src.len())));
    }
    Ok(out)
}

struct P<'a> {
    t: &'a [Token],
    pos: usize,
    depth: usize,
    end: usize,
}

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}

impl<'a> P<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.t.get(self.pos).map(|t| &t.tok)
    }
    fn is(&self, k: &Tok) -> bool {
        self.peek() == Some(k)
    }
    fn eat(&mut self, k: &Tok) -> bool {
        let y = self.is(k);
        self.pos += usize::from(y);
        y
    }
    fn at_end(&self) -> bool {
        self.pos >= self.t.len()
    }
    fn err<T>(&self, msg: impl Into<String>) -> R<T> {
        let span = self.t.get(self.pos).map_or((self.end, self.end), |t| t.span);
        Err(Error::new(msg, span))
    }
    fn expect(&mut self, k: &Tok, what: &str) -> R<()> {
        if self.eat(k) { Ok(()) } else { self.err(format!("`{what}` 가 와야 한다")) }
    }
    /// 재귀 깊이(스택 보호). 깊이 상한의 기준은 `too_deep` 의 AST 깊이다.
    fn enter(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH { self.err(format!("깊이 상한 {MAX_DEPTH} 을 넘음")) } else { Ok(()) }
    }
    fn name(&mut self) -> R<Name> {
        match self.peek() {
            Some(Tok::Ident(n)) => {
                self.pos += 1;
                Ok(n.clone())
            }
            _ => self.err("이름이 와야 한다"),
        }
    }

    // statement = definition | global_def | evaluation | symbolic | unit_def | clear
    fn statement(&mut self) -> R<Stmt> {
        match self.peek() {
            Some(Tok::Kw(Kw::Unit)) => {
                self.pos += 1;
                let name = self.name()?;
                self.expect(&Tok::Def, ":=")?;
                let unit = self.unit_expr()?;
                return Ok(Stmt::UnitDef { name, unit });
            }
            Some(Tok::Kw(Kw::Clear)) => {
                self.pos += 1;
                self.expect(&Tok::LParen, "(")?;
                let name = self.name()?;
                self.expect(&Tok::RParen, ")")?;
                return Ok(Stmt::Clear(name));
            }
            _ => {}
        }
        let start = self.pos;
        let e = self.expr()?;
        match self.peek() {
            Some(Tok::Def) => {
                let target = self.target(e, start)?;
                self.pos += 1;
                let rhs = self.rhs()?;
                if self.is(&Tok::Arrow) {
                    let Rhs::Expr(expr) = rhs else { return self.err("범위 정의 뒤에는 `->` 를 쓸 수 없다") };
                    return self.symbolic(Some(target), expr);
                }
                let show = self.show()?;
                Ok(Stmt::Def { target, rhs, show })
            }
            Some(Tok::Global) => {
                let Expr::Ident(name) = e else {
                    return Err(Error::new("`≡` 왼쪽은 이름 하나여야 한다", self.t[start].span));
                };
                self.pos += 1;
                let rhs = self.rhs()?;
                let show = self.show()?;
                Ok(Stmt::Global { name, rhs, show })
            }
            Some(Tok::Eq) => {
                self.pos += 1;
                let unit = if self.at_end() { None } else { Some(self.unit_expr()?) };
                Ok(Stmt::Eval { expr: e, unit })
            }
            Some(Tok::Arrow) => self.symbolic(None, e),
            _ => self.err("문장에는 `:=`·`≡`·`=`·`->` 중 하나가 있어야 한다"),
        }
    }

    // target = ident | ident "(" ident { "," ident } ")" | ident "[" expr [ "," expr ] "]"
    fn target(&self, e: Expr, start: usize) -> R<Target> {
        let bad = || Err(Error::new("정의 왼쪽은 `이름`·`f(x, …)`·`v[i]` 만", self.t[start].span));
        match e {
            Expr::Ident(n) => Ok(Target::Name(n)),
            Expr::Call(f, args) if !args.is_empty() => {
                let Expr::Ident(f) = *f else { return bad() };
                if f.to_string() == "if" { return bad(); }
                let mut ps = Vec::new();
                for a in args {
                    let Expr::Ident(p) = a else { return bad() };
                    ps.push(p);
                }
                Ok(Target::Func(f, ps))
            }
            Expr::Index(b, idx) => match *b {
                Expr::Ident(v) => Ok(Target::Index(v, idx)),
                _ => bad(),
            },
            _ => bad(),
        }
    }

    // rhs = range | expr ;  range = sum [ "," sum ] ".." sum
    fn rhs(&mut self) -> R<Rhs> {
        let (pos, depth) = (self.pos, self.depth);
        if let Ok(start) = self.binary(6)
            && matches!(self.peek(), Some(Tok::Comma | Tok::DotDot))
        {
            let next = if self.eat(&Tok::Comma) { Some(self.binary(6)?) } else { None };
            self.expect(&Tok::DotDot, "..")?;
            let end = self.binary(6)?;
            return Ok(Rhs::Range { start, next, end });
        }
        (self.pos, self.depth) = (pos, depth);
        Ok(Rhs::Expr(self.expr()?))
    }

    fn show(&mut self) -> R<Option<Option<UnitExpr>>> {
        if !self.eat(&Tok::Eq) {
            return Ok(None);
        }
        Ok(Some(if self.at_end() { None } else { Some(self.unit_expr()?) }))
    }

    // symbolic = [ target ":=" ] expr "->" [ keyword { "," expr } ]
    fn symbolic(&mut self, target: Option<Target>, expr: Expr) -> R<Stmt> {
        self.pos += 1;
        let keyword = if self.at_end() { None } else { Some(self.name()?) };
        let mut args = Vec::new();
        while keyword.is_some() && self.eat(&Tok::Comma) {
            args.push(self.expr()?);
        }
        Ok(Stmt::Symbolic { target, expr, keyword, args })
    }

    fn expr(&mut self) -> R<Expr> {
        self.enter()?;
        let e = self.binary(1)?;
        self.depth -= 1;
        Ok(e)
    }

    /// 직전에 먹은 토큰(보이지 않는 묶음 닫기는 건너뜀)이 number·imaginary 인가 — 생략 곱 조건(§10 juxta).
    fn after_number(&self) -> bool {
        self.t[..self.pos]
            .iter()
            .rev()
            .find(|t| t.tok != Tok::GClose)
            .is_some_and(|t| matches!(t.tok, Tok::Num(_) | Tok::Imag(..)))
    }

    /// §10 의 conv(1)·or_expr(2)·and_expr(3)·not_expr(4)·cmp(5)·sum(6)·product(7) 사슬을 우선순위 오르기로 푼다.
    /// 뜻은 같고, 괄호 한 겹마다 쌓이는 재귀 프레임만 줄인다(작은 스택에서 깊이 64 왕복).
    fn binary(&mut self, min: u8) -> R<Expr> {
        let mut e = if min <= 4 && self.eat(&Tok::Kw(Kw::Not)) {
            self.enter()?;
            let x = self.binary(4)?;
            self.depth -= 1;
            Expr::Unary(UnOp::Not, bx(x))
        } else {
            self.unary()?
        };
        // 낮은 단계 연산 뒤에는 그 단계 이하만 온다(예: `to` 뒤 단위 식 다음에 `+` 는 안 됨).
        let mut cap = 7;
        loop {
            let (l, op) = match self.peek() {
                Some(Tok::Kw(Kw::To)) => (1, None),
                Some(Tok::Kw(Kw::Or)) => (2, Some(BinOp::Or)),
                Some(Tok::Kw(Kw::Xor)) => (2, Some(BinOp::Xor)),
                Some(Tok::Kw(Kw::And)) => (3, Some(BinOp::And)),
                Some(Tok::EqEq) => (5, Some(BinOp::Eq)),
                Some(Tok::Ne) => (5, Some(BinOp::Ne)),
                Some(Tok::Lt) => (5, Some(BinOp::Lt)),
                Some(Tok::Le) => (5, Some(BinOp::Le)),
                Some(Tok::Gt) => (5, Some(BinOp::Gt)),
                Some(Tok::Ge) => (5, Some(BinOp::Ge)),
                Some(Tok::Plus) => (6, Some(BinOp::Add)),
                Some(Tok::Minus) => (6, Some(BinOp::Sub)),
                Some(Tok::Star) => (7, Some(BinOp::Mul(Implicit(false)))),
                Some(Tok::Slash) => (7, Some(BinOp::Div)),
                Some(Tok::Cross) => (7, Some(BinOp::Cross)),
                // juxta = power: 토큰을 먹지 않는다.
                Some(Tok::Ident(_) | Tok::Special(_) | Tok::LParen | Tok::GOpen | Tok::Kw(Kw::If)) if self.after_number() => (7, None),
                _ => return Ok(e),
            };
            if l < min || l > cap {
                return Ok(e);
            }
            cap = l;
            e = match (l, op) {
                (1, _) => {
                    self.pos += 1;
                    Expr::Conv(bx(e), self.unit_expr()?)
                }
                (7, None) => Expr::Binary(BinOp::Mul(Implicit(true)), bx(e), bx(self.power()?)),
                (7, Some(op)) => {
                    self.pos += 1;
                    Expr::Binary(op, bx(e), bx(self.unary()?))
                }
                (_, Some(op)) => {
                    self.pos += 1;
                    Expr::Binary(op, bx(e), bx(self.binary(l + 1)?))
                }
                _ => unreachable!(),
            };
        }
    }

    fn unary(&mut self) -> R<Expr> {
        let op = match self.peek() {
            Some(Tok::Minus) => UnOp::Neg,
            Some(Tok::Plus) => UnOp::Pos,
            _ => return self.power(),
        };
        self.pos += 1;
        self.enter()?;
        let e = self.unary()?;
        self.depth -= 1;
        Ok(Expr::Unary(op, bx(e)))
    }

    // power = postfix [ "^" unary ]
    fn power(&mut self) -> R<Expr> {
        let base = self.postfix()?;
        if !self.eat(&Tok::Caret) {
            return Ok(base);
        }
        Ok(Expr::Binary(BinOp::Pow, bx(base), bx(self.unary()?)))
    }

    fn args(&mut self, close: &Tok, what: &str) -> R<Vec<Expr>> {
        let mut v = Vec::new();
        if !self.is(close) {
            v.push(self.expr()?);
            while self.eat(&Tok::Comma) {
                v.push(self.expr()?);
            }
        }
        self.expect(close, what)?;
        Ok(v)
    }

    // postfix = primary { "." ident | "[" expr [ "," expr ] "]" | "(" [ expr { "," expr } ] ")" | "!" }
    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            match self.peek() {
                Some(Tok::Dot) => {
                    if matches!(e, Expr::Num(_)) && self.t.get(self.pos + 1).is_none() {
                        return self.err("소수점 뒤에 숫자가 없다");
                    }
                    if !matches!(e, Expr::Ident(_) | Expr::Field(..)) {
                        return self.err("필드 접근 `.` 왼쪽은 이름 또는 필드 접근이어야 한다");
                    }
                    self.pos += 1;
                    e = Expr::Field(bx(e), self.name()?);
                }
                Some(Tok::LBrack) => {
                    self.pos += 1;
                    let idx = self.args(&Tok::RBrack, "]")?;
                    if !(1..=2).contains(&idx.len()) {
                        return self.err("인덱스는 하나 또는 둘(`v[i]`·`M[i, j]`)");
                    }
                    e = Expr::Index(bx(e), idx);
                }
                // 숫자로 끝나는 구조 분수도 생략 곱 조건을 보존한다(§10 juxta).
                // 글자로 쓴 `(f)(x)` 는 Paren 이므로 호출 그대로다.
                Some(Tok::LParen) if !matches!(e, Expr::Num(_) | Expr::Imag(..))
                    && !(matches!(e, Expr::Binary(BinOp::Div, ..)) && self.after_number()) => {
                    self.pos += 1;
                    e = Expr::Call(bx(e), self.args(&Tok::RParen, ")")?);
                }
                Some(Tok::Bang) => {
                    self.pos += 1;
                    e = Expr::Fact(bx(e));
                }
                _ => return Ok(e),
            }
        }
    }

    // primary = number | imaginary | string | ident | special_unit | "∞" | "(" expr ")" | matrix
    fn primary(&mut self) -> R<Expr> {
        let Some(tok) = self.peek() else { return self.err("피연산자가 와야 한다") };
        let e = match tok {
            Tok::Num(s) => Expr::Num(s.clone()),
            Tok::Imag(s, c) => Expr::Imag(s.clone(), *c),
            Tok::Str(s) => Expr::Str(s.clone()),
            Tok::Ident(n) => Expr::Ident(n.clone()),
            Tok::Kw(Kw::If) if self.t.get(self.pos + 1).is_some_and(|t| t.tok == Tok::LParen) => {
                Expr::Ident(Name(vec![Piece { sub: false, text: "if".into() }]))
            }
            Tok::Special(s) => Expr::Special(s.clone()),
            Tok::Inf => Expr::Inf,
            Tok::LParen => {
                self.pos += 1;
                let e = self.expr()?;
                self.expect(&Tok::RParen, ")")?;
                return Ok(Expr::Paren(bx(e)));
            }
            // 보이지 않는 묶음은 노드가 아니므로 깊이로 세지 않는다 — 스택은 latex_in 의 깊이 보호가 묶는다.
            Tok::GOpen => {
                self.pos += 1;
                let e = self.binary(1)?;
                self.expect(&Tok::GClose, ")")?;
                return Ok(e);
            }
            Tok::LBrack => return self.matrix(),
            Tok::Kw(k @ (Kw::Sum | Kw::Product | Kw::Integral | Kw::Limit)) => return self.binder(*k),
            _ => return self.err("피연산자가 와야 한다"),
        };
        self.pos += 1;
        Ok(e)
    }

    // matrix = "[" row { ";" row } "]" ;  row = expr { "," expr }
    fn matrix(&mut self) -> R<Expr> {
        let open = self.t[self.pos].span;
        self.pos += 1;
        let mut rows = Vec::new();
        loop {
            let mut row = vec![self.expr()?];
            while self.eat(&Tok::Comma) {
                row.push(self.expr()?);
            }
            rows.push(row);
            if !self.eat(&Tok::Semi) {
                break;
            }
        }
        self.expect(&Tok::RBrack, "]")?;
        if rows.iter().any(|r| r.len() != rows[0].len()) {
            return Err(Error::new("행렬의 행 길이가 다르다", open));
        }
        Ok(Expr::Matrix(rows))
    }

    /// 바인더 `sum(e, i[, a, b])`·`product`·`integral(f, x[, a, b])`·`limit(e, x, a)`(§7).
    fn binder(&mut self, k: Kw) -> R<Expr> {
        let at = self.t[self.pos].span;
        self.pos += 1;
        self.expect(&Tok::LParen, "(")?;
        let args = self.args(&Tok::RParen, ")")?;
        let (b, ok) = match k {
            Kw::Sum => (Binder::Sum, matches!(args.len(), 2 | 4)),
            Kw::Product => (Binder::Product, matches!(args.len(), 2 | 4)),
            Kw::Integral => (Binder::Integral, matches!(args.len(), 2 | 4)),
            _ => (Binder::Limit, args.len() == 3),
        };
        if !ok {
            return Err(Error::new("바인더 인자 수가 맞지 않다(sum·product·integral 2 또는 4, limit 3)", at));
        }
        if !matches!(args[1], Expr::Ident(_)) {
            return Err(Error::new("바인더의 둘째 인자는 이름이어야 한다", at));
        }
        Ok(Expr::Binder(b, args))
    }

    // unit_expr = uterm { ( "*" | "·" | "/" ) uterm }
    fn unit_expr(&mut self) -> R<UnitExpr> {
        self.enter()?;
        let u = self.units();
        self.depth -= 1;
        u
    }

    fn units(&mut self) -> R<UnitExpr> {
        let mut terms = Vec::new();
        self.uterm(&mut terms, UOp::Mul)?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => UOp::Mul,
                Some(Tok::Slash) => UOp::Div,
                Some(Tok::Special(_)) if self.after_number() && matches!(terms.last(), Some((_, UTerm::Num(_)))) => {
                    self.uterm(&mut terms, UOp::Mul)?;
                    continue;
                }
                _ => break,
            };
            self.pos += 1;
            self.uterm(&mut terms, op)?;
        }
        let mut it = terms.into_iter();
        let Some((_, first)) = it.next() else { return self.err("빈 단위 식") };
        Ok(UnitExpr { first, rest: it.collect() })
    }

    // uterm = unit_name [ "^" uexp ] | number | "(" unit_expr ")"
    fn uterm(&mut self, out: &mut Vec<(UOp, UTerm)>, op: UOp) -> R<()> {
        let t = match self.peek() {
            Some(t @ (Tok::LParen | Tok::GOpen)) => {
                let close = if *t == Tok::LParen { Tok::RParen } else { Tok::GClose };
                self.pos += 1;
                // 보이지 않는 묶음은 깊이로 세지 않는다(primary 와 같음).
                let g = if close == Tok::GClose { self.units()? } else { self.unit_expr()? };
                self.expect(&close, ")")?;
                // 앞자리 괄호는 왼 결합이라 뜻이 같으므로 펼친다: (a/b)*c = a/b*c.
                if out.is_empty() {
                    out.push((op, g.first));
                    out.extend(g.rest);
                    return Ok(());
                }
                if g.rest.is_empty() { g.first } else { UTerm::Group(Box::new(g)) }
            }
            Some(Tok::Num(s)) => {
                self.pos += 1;
                UTerm::Num(s.clone())
            }
            Some(Tok::Ident(n)) => {
                self.pos += 1;
                UTerm::Name(UName::Ident(n.clone()), self.uexp_opt()?)
            }
            Some(Tok::Special(s)) => {
                self.pos += 1;
                UTerm::Name(UName::Special(s.clone()), self.uexp_opt()?)
            }
            _ => return self.err("단위 식 자리 — 단위 이름·숫자·`(` 가 와야 한다"),
        };
        out.push((op, t));
        Ok(())
    }

    fn uexp_opt(&mut self) -> R<Option<UExp>> {
        if self.eat(&Tok::Caret) { Ok(Some(self.uexp()?)) } else { Ok(None) }
    }

    fn integer(&mut self) -> R<String> {
        match self.peek() {
            Some(Tok::Num(s)) if s.bytes().all(|b| b.is_ascii_digit()) => {
                self.pos += 1;
                Ok(s.clone())
            }
            _ => self.err("정수가 와야 한다"),
        }
    }

    // uexp = [ "-" ] number | "(" [ "-" ] integer "/" integer ")"
    fn uexp(&mut self) -> R<UExp> {
        match self.peek() {
            Some(Tok::Minus | Tok::Num(_)) => {
                let neg = self.eat(&Tok::Minus);
                match self.peek() {
                    Some(Tok::Num(text)) => {
                        self.pos += 1;
                        Ok(UExp::Num { neg, text: text.clone() })
                    }
                    _ => self.err("단위 지수에는 숫자가 와야 한다"),
                }
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                let neg = self.eat(&Tok::Minus);
                let num = self.integer()?;
                self.expect(&Tok::Slash, "/")?;
                let den = self.integer()?;
                self.expect(&Tok::RParen, ")")?;
                Ok(UExp::Ratio { neg, num, den })
            }
            Some(Tok::GOpen) => {
                let e = self.primary()?;
                self.to_uexp(e)
            }
            _ => self.err("단위 지수 자리 — `숫자`·`-숫자`·`(정수/정수)` 만"),
        }
    }

    /// LaTeX 쪽 `^{-\frac{1}{2}}` 같은 묶음을 uexp 모양으로 확인한다.
    fn to_uexp(&self, e: Expr) -> R<UExp> {
        let int = |e: &Expr| match e {
            Expr::Num(s) if s.bytes().all(|b| b.is_ascii_digit()) => Some(s.clone()),
            _ => None,
        };
        let ratio = |neg: bool, a: &Expr, b: &Expr| Some(UExp::Ratio { neg, num: int(a)?, den: int(b)? });
        let r = match &e {
            Expr::Num(t) => Some(UExp::Num { neg: false, text: t.clone() }),
            Expr::Unary(UnOp::Neg, x) => match &**x {
                Expr::Num(t) => Some(UExp::Num { neg: true, text: t.clone() }),
                Expr::Binary(BinOp::Div, a, b) => ratio(true, a, b),
                _ => None,
            },
            Expr::Binary(BinOp::Div, a, b) => match &**a {
                Expr::Unary(UnOp::Neg, n) => ratio(true, n, b),
                _ => ratio(false, a, b),
            },
            _ => None,
        };
        match r {
            Some(u) => Ok(u),
            None => self.err("단위 지수 자리 — `숫자`·`-숫자`·`(정수/정수)` 만"),
        }
    }
}
