use crate::{
    Environment, Value,
    ops::rational,
    value::{error, unit_result},
};
use pad_parse::{Name, UExp, UName, UOp, UTerm, UnitExpr};
use pad_units::{Unit, UnitTable, exponent};

/// 단위 식도 사용자 정의를 먼저 조회한다. 사용자 값이 수치 단위로 쓸 수 없으면 오류다.
pub fn resolve_unit(
    expr: &UnitExpr,
    env: &dyn Environment,
    units: &UnitTable,
) -> Result<Unit, Value> {
    resolve_with(expr, units, &|n| {
        env.lookup(n).or_else(|| {
            env.function(n)
                .map(|f| Value::Function(crate::Function::User(f)))
        })
    })
}

pub(crate) fn resolve_with(
    expr: &UnitExpr,
    units: &UnitTable,
    lookup: &dyn Fn(&Name) -> Option<Value>,
) -> Result<Unit, Value> {
    validate(expr, 1)?;
    resolve_inner(expr, units, lookup)
}

pub(crate) fn validate(expr: &UnitExpr, initial_depth: usize) -> Result<(), Value> {
    let mut stack = vec![(expr, initial_depth)];
    while let Some((u, depth)) = stack.pop() {
        if depth + u.rest.len() > pad_parse::MAX_DEPTH {
            return Err(error("depth_limit", "단위 식의 AST 깊이 상한을 넘었습니다"));
        }
        for (j, t) in std::iter::once(&u.first)
            .chain(u.rest.iter().map(|(_, t)| t))
            .enumerate()
        {
            if let UTerm::Group(g) = t {
                stack.push((g, depth + u.rest.len() - j.max(1) + 2));
            }
        }
    }
    Ok(())
}

pub(crate) fn text(expr: &UnitExpr) -> String {
    fn term(t: &UTerm) -> String {
        match t {
            UTerm::Group(g) => format!("({})", text(g)),
            UTerm::Num(n) => n.clone(),
            UTerm::Name(n, p) => {
                let mut s = match n {
                    UName::Ident(n) => n.to_string(),
                    UName::Special(s) => s.clone(),
                };
                match p {
                    None => {}
                    Some(UExp::Num { neg, text }) => {
                        s.push_str(&format!("^{}{text}", if *neg { "-" } else { "" }))
                    }
                    Some(UExp::Ratio { neg, num, den }) => {
                        s.push_str(&format!("^({}{num}/{den})", if *neg { "-" } else { "" }))
                    }
                }
                s
            }
        }
    }
    let mut s = term(&expr.first);
    for (op, t) in &expr.rest {
        s.push(if *op == UOp::Mul { '*' } else { '/' });
        s.push_str(&term(t));
    }
    s
}

fn resolve_inner(
    expr: &UnitExpr,
    units: &UnitTable,
    lookup: &dyn Fn(&Name) -> Option<Value>,
) -> Result<Unit, Value> {
    fn term(
        t: &UTerm,
        units: &UnitTable,
        lookup: &dyn Fn(&Name) -> Option<Value>,
    ) -> Result<Unit, Value> {
        match t {
            UTerm::Group(g) => resolve_inner(g, units, lookup),
            UTerm::Num(n) => {
                unit_result(Unit::linear(n, crate::eval::number(n)?, Default::default()))
            }
            UTerm::Name(name, power) => {
                let unit = match name {
                    UName::Special(s) => unit_result(units.lookup(s))?.clone(),
                    UName::Ident(n) => match lookup(n) {
                        Some(v) => {
                            let (factor, meta) = v.real()?;
                            if meta.affine != pad_units::Affine::None {
                                return Err(error(
                                    "temperature_error",
                                    "절대 온도나 온도 차이를 단위 배율로 쓸 수 없습니다",
                                ));
                            }
                            let mut u = unit_result(Unit::linear(n.to_string(), factor, meta.dim))?;
                            u.period = meta.period;
                            u
                        }
                        None => unit_result(units.lookup(n))?.clone(),
                    },
                };
                let power = match power {
                    None => return Ok(unit),
                    Some(UExp::Num { neg, text }) => {
                        rational(crate::eval::number(text)? * if *neg { -1.0 } else { 1.0 })?
                    }
                    Some(UExp::Ratio { neg, num, den }) => {
                        let num = num
                            .parse::<i32>()
                            .map_err(|_| error("invalid_exponent", "분자가 i32 범위를 넘습니다"))?;
                        let num = if *neg {
                            num.checked_neg().ok_or_else(|| {
                                error("invalid_exponent", "지수 부호 범위를 넘습니다")
                            })?
                        } else {
                            num
                        };
                        let den = den
                            .parse::<i32>()
                            .map_err(|_| error("invalid_exponent", "분모가 i32 범위를 넘습니다"))?;
                        unit_result(exponent(num, den))?
                    }
                };
                unit_result(unit.checked_pow(power))
            }
        }
    }
    let mut out = term(&expr.first, units, lookup)?;
    for (op, t) in &expr.rest {
        let rhs = term(t, units, lookup)?;
        out = unit_result(match op {
            UOp::Mul => out.checked_mul(&rhs),
            UOp::Div => out.checked_div(&rhs),
        })?;
    }
    Ok(out)
}
