//! 의존 추출 — grammar.md §7 "같은 추출 계약".

use crate::{Expr, MAX_DEPTH, Name, Rhs, Source, Stmt, Target, UName, UTerm, UnitExpr};

/// 문장·조각 하나의 의존(§7). 각 목록은 처음 나온 순서, 중복 없음.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deps {
    pub defines: Vec<Name>,
    pub uses: Vec<Name>,
    pub calls: Vec<Name>,
    pub locals: Vec<Name>,
    pub clears: Vec<Name>,
}

/// AST → 의존(§7). `is_unit` 은 범위에 사용자 정의가 없는 내장 단위 이름인가 — 참이면 `uses` 에서 뺀다.
/// 손으로 만든 AST 가 깊이 상한을 넘으면 `print` 처럼 panic 한다.
pub fn deps(src: &Source, is_unit: &dyn Fn(&Name) -> bool) -> Deps {
    assert!(!crate::too_deep(src), "deps: AST 깊이 상한 {MAX_DEPTH} 을 넘음");
    let mut w = Walk { out: Deps::default(), scope: Vec::new(), is_unit };
    match src {
        Source::Statement(s) => w.stmt(s),
        Source::Fragment(e) => w.expr(e),
    }
    w.out
}

fn add(v: &mut Vec<Name>, n: &Name) {
    if !v.contains(n) {
        v.push(n.clone());
    }
}

struct Walk<'a> {
    out: Deps,
    /// 지금 가려진 지역 이름(바인더 변수·함수 매개변수) — 중첩은 스택.
    scope: Vec<Name>,
    is_unit: &'a dyn Fn(&Name) -> bool,
}

impl Walk<'_> {
    fn name(&mut self, n: &Name) {
        if !self.scope.contains(n) && !(self.is_unit)(n) {
            add(&mut self.out.uses, n);
        }
    }

    /// 왼쪽을 defines 로, 함수 매개변수는 locals 로 넣고 가린다. 돌려준 길이로 가림을 걷는다.
    fn target(&mut self, t: &Target) -> usize {
        let n = self.scope.len();
        match t {
            Target::Name(x) => add(&mut self.out.defines, x),
            Target::Func(f, ps) => {
                add(&mut self.out.defines, f);
                for p in ps {
                    add(&mut self.out.locals, p);
                    self.scope.push(p.clone());
                }
            }
            Target::Index(x, i) => {
                add(&mut self.out.defines, x);
                for e in i {
                    self.expr(e);
                }
            }
        }
        n
    }

    fn stmt(&mut self, s: &Stmt) {
        match s {
            Stmt::Def { target, rhs, show } => {
                let n = self.target(target);
                self.rhs(rhs);
                self.scope.truncate(n);
                self.show(show);
            }
            Stmt::Global { name, rhs, show } => {
                add(&mut self.out.defines, name);
                self.rhs(rhs);
                self.show(show);
            }
            Stmt::Eval { expr, unit } => {
                self.expr(expr);
                if let Some(u) = unit {
                    self.unit(u);
                }
            }
            Stmt::Symbolic { target, expr, args, .. } => {
                let n = target.as_ref().map_or(self.scope.len(), |t| self.target(t));
                self.expr(expr);
                for a in args {
                    self.expr(a);
                }
                self.scope.truncate(n);
            }
            Stmt::UnitDef { name, unit } => {
                add(&mut self.out.defines, name);
                self.unit(unit);
            }
            Stmt::Clear(n) => add(&mut self.out.clears, n),
        }
    }

    fn rhs(&mut self, r: &Rhs) {
        match r {
            Rhs::Expr(e) => self.expr(e),
            Rhs::Range { start, next, end } => {
                for e in [Some(start), next.as_ref(), Some(end)].into_iter().flatten() {
                    self.expr(e);
                }
            }
        }
    }

    fn show(&mut self, show: &Option<Option<UnitExpr>>) {
        if let Some(Some(u)) = show {
            self.unit(u);
        }
    }

    fn unit(&mut self, u: &UnitExpr) {
        for t in std::iter::once(&u.first).chain(u.rest.iter().map(|r| &r.1)) {
            match t {
                UTerm::Name(UName::Ident(n), _) => self.name(n),
                UTerm::Group(g) => self.unit(g),
                UTerm::Name(UName::Special(_), _) | UTerm::Num(_) => {}
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Ident(n) => self.name(n),
            Expr::Paren(x) | Expr::Unary(_, x) | Expr::Fact(x) | Expr::Field(x, _) => self.expr(x),
            Expr::Binary(_, a, b) => {
                self.expr(a);
                self.expr(b);
            }
            Expr::Call(f, a) => {
                // 괄호는 호출 대상 이름을 바꾸지 않는다(`(f)(x)`).
                let mut f = &**f;
                while let Expr::Paren(x) = f {
                    f = x;
                }
                match f {
                    // 매개변수로 받은 함수(`g(f, x) := f(x)`)는 바깥 `f` 정의에 묶지 않는다.
                    Expr::Ident(n) if !self.scope.contains(n) => add(&mut self.out.calls, n),
                    f => self.expr(f),
                }
                for x in a {
                    self.expr(x);
                }
            }
            Expr::Index(v, a) => {
                self.expr(v);
                for x in a {
                    self.expr(x);
                }
            }
            Expr::Matrix(rows) => {
                for x in rows.iter().flatten() {
                    self.expr(x);
                }
            }
            // 둘째 인자는 본문 안에서만 지역, 경계는 바깥 범위(§7·§12-14).
            Expr::Binder(_, a) => match a.as_slice() {
                [body, Expr::Ident(v), bounds @ ..] => {
                    add(&mut self.out.locals, v);
                    self.scope.push(v.clone());
                    self.expr(body);
                    self.scope.pop();
                    for x in bounds {
                        self.expr(x);
                    }
                }
                _ => {
                    for x in a {
                        self.expr(x);
                    }
                }
            },
            Expr::Conv(x, u) => {
                self.expr(x);
                self.unit(u);
            }
            Expr::Num(_) | Expr::Imag(..) | Expr::Str(_) | Expr::Special(_) | Expr::Inf => {}
        }
    }
}
