//! 대입값 보이기(format 1.2): 식의 변수 자리에 그 값을 넣은 줄을 만든다. 계산 값에는 영향이 없다.
//! 값은 SI 로 보관되므로 SI 기본 단위 글로 보인다(`(2 kg)*(3 m/s^2)`). 판단 근거는 사용자 요구(2026-11-09 지시서 craft-items 3항) 뿐이며
//! 공개 표준이 정한 표기는 아니다. 값 자리 글은 이름 조각 하나로 넣어 정본 출력기가 그대로 찍는다.
use crate::{Environment, Value};
use pad_parse::{Expr, Name, Piece, Rhs, Source, Stmt, Target};
use pad_units::UnitTable;

/// 화면·대입값 줄이 함께 쓰는 수 글: 11자리 유효숫자로 둥글리고, 아주 크거나 작으면 지수 꼴.
pub fn number_text(x: f64) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if !x.is_finite() {
        return x.to_string();
    }
    let r = format!("{x:.11e}").parse::<f64>().unwrap_or(x);
    if r.abs() >= 1e15 || r.abs() < 1e-6 { format!("{r:e}") } else { r.to_string() }
}

/// 대입할 값의 글. 스칼라 수량·복소수만 넣는다(벡터·행렬·문자열·함수는 이름 그대로 둔다).
fn value_text(v: &Value, units: &UnitTable) -> Option<String> {
    let (num, meta) = match v {
        Value::Quantity { v, meta, .. } => (number_text(*v), meta),
        Value::Complex { v, meta, .. } => {
            let sign = if v.im < 0.0 { "-" } else { "+" };
            (format!("{}{sign}{}i", number_text(v.re), number_text(v.im.abs())), meta)
        }
        _ => return None,
    };
    let complex = matches!(v, Value::Complex { .. });
    if meta.dim.is_dimensionless() {
        // 음수·복소수는 이웃 연산자와 헷갈리지 않게 괄호로 감싼다.
        Some(if num.starts_with('-') || complex { format!("({num})") } else { num })
    } else {
        // 단위가 붙은 복소수는 계수를 먼저 묶는다 — `(3+4i m)` 은 실수부의 단위가 빠진 식으로 읽힌다.
        let num = if complex { format!("({num})") } else { num };
        Some(format!("({num} {})", units.si_text(&meta.dim)))
    }
}

fn piece_name(text: String) -> Expr {
    Expr::Ident(Name(vec![Piece { sub: false, text }]))
}

fn subst_all(list: &[Expr], env: &dyn Environment, units: &UnitTable, changed: &mut bool) -> Vec<Expr> {
    list.iter().map(|e| subst(e, env, units, changed)).collect()
}

/// 문서 환경에서 값이 있는 이름을 값 글로 바꾼다. 호출 대상·필드 바탕·합/곱의 본문·첨자 이름은 그대로 둔다
/// (shortcut: 합·곱 본문 안의 바깥 변수는 바꾸지 않는다 — 첨자 이름과 가려질 수 있어서, 필요하면 첨자 이름만 빼고 바꾼다).
fn subst(e: &Expr, env: &dyn Environment, units: &UnitTable, changed: &mut bool) -> Expr {
    match e {
        Expr::Ident(n) => match env.lookup(n).as_ref().and_then(|v| value_text(v, units)) {
            Some(text) => {
                *changed = true;
                piece_name(text)
            }
            None => e.clone(),
        },
        Expr::Paren(x) => Expr::Paren(Box::new(subst(x, env, units, changed))),
        Expr::Unary(op, x) => Expr::Unary(*op, Box::new(subst(x, env, units, changed))),
        Expr::Binary(op, a, b) => Expr::Binary(*op, Box::new(subst(a, env, units, changed)), Box::new(subst(b, env, units, changed))),
        Expr::Call(f, args) => Expr::Call(f.clone(), subst_all(args, env, units, changed)),
        Expr::Index(v, idx) => Expr::Index(v.clone(), subst_all(idx, env, units, changed)),
        Expr::Fact(x) => Expr::Fact(Box::new(subst(x, env, units, changed))),
        Expr::Matrix(rows) => Expr::Matrix(rows.iter().map(|r| subst_all(r, env, units, changed)).collect()),
        Expr::Conv(x, u) => Expr::Conv(Box::new(subst(x, env, units, changed)), u.clone()),
        Expr::Binder(kind, args) => {
            let mut out: Vec<Expr> = args.iter().take(2).cloned().collect();
            out.extend(subst_all(args.get(2..).unwrap_or_default(), env, units, changed));
            Expr::Binder(*kind, out)
        }
        _ => e.clone(),
    }
}

/// 함수 정의 `f(x) := …` 의 매개변수는 지역 이름이라 문서 변수와 같아도 값을 찾지 않는다(subst 는 lookup 만 쓴다).
struct Shadow<'a> {
    env: &'a dyn Environment,
    params: &'a [Name],
}

impl Environment for Shadow<'_> {
    fn lookup(&self, name: &Name) -> Option<Value> {
        if self.params.contains(name) { None } else { self.env.lookup(name) }
    }
}

/// 영역 식의 대입값 줄. 바뀐 이름이 하나도 없으면(`a := 2 m` 처럼 대입할 것이 없으면) None.
pub(crate) fn steps_text(source: &Source, env: &dyn Environment, units: &UnitTable) -> Option<String> {
    let (expr, params) = match source {
        Source::Fragment(e) | Source::Statement(Stmt::Eval { expr: e, .. }) | Source::Statement(Stmt::Global { rhs: Rhs::Expr(e), .. }) => (e, &[][..]),
        Source::Statement(Stmt::Def { target, rhs: Rhs::Expr(e), .. }) => (e, if let Target::Func(_, p) = target { p.as_slice() } else { &[] }),
        _ => return None,
    };
    let mut changed = false;
    let out = subst(expr, &Shadow { env, params }, units, &mut changed);
    changed.then(|| pad_parse::print(&Source::Fragment(out)))
}
