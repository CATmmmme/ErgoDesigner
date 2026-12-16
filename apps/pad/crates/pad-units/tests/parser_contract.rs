// 아래 순회는 고정 시험 입력만 다룬다. 제품의 AST 평가기는 pad-core 소유다.
use pad_parse::{Name, UExp, UName, UOp, UTerm, UnitExpr};
use pad_units::{Unit, UnitError, UnitTable, exponent};

fn resolve(table: &UnitTable, expr: &UnitExpr) -> Result<Unit, UnitError> {
    fn term(t: &UnitTable, u: &UTerm) -> Result<Unit, UnitError> {
        match u {
            UTerm::Name(n, power) => {
                let unit = match n {
                    UName::Ident(n) => t.lookup(n)?,
                    UName::Special(s) => t.lookup(s)?,
                };
                let p = match power {
                    None => return Ok(unit.clone()),
                    Some(UExp::Num { neg, text }) if text == "0.5" => {
                        exponent(if *neg { -1 } else { 1 }, 2)?
                    }
                    Some(UExp::Num { neg, text }) => exponent(
                        text.parse::<i32>()
                            .map_err(|_| UnitError::InvalidExponent)?
                            * if *neg { -1 } else { 1 },
                        1,
                    )?,
                    Some(UExp::Ratio { neg, num, den }) => exponent(
                        num.parse::<i32>().map_err(|_| UnitError::InvalidExponent)?
                            * if *neg { -1 } else { 1 },
                        den.parse::<i32>().map_err(|_| UnitError::InvalidExponent)?,
                    )?,
                };
                unit.checked_pow(p)
            }
            UTerm::Group(g) => resolve(t, g),
            UTerm::Num(n) => Unit::linear(
                n,
                n.parse().map_err(|_| UnitError::InvalidFactor)?,
                Default::default(),
            ),
        }
    }
    let mut unit = term(table, &expr.first)?;
    for (op, rhs) in &expr.rest {
        unit = match op {
            UOp::Mul => unit.checked_mul(&term(table, rhs)?)?,
            UOp::Div => unit.checked_div(&term(table, rhs)?)?,
        };
    }
    Ok(unit)
}

#[test]
fn real_name_to_latex_deps_and_piece_boundaries() -> Result<(), Box<dyn std::error::Error>> {
    let mut table = UnitTable::builtin();
    let source = pad_parse::parse("unit N_per_mm2 := N/mm^2", pad_parse::Kind::Statement)?;
    if let pad_parse::Source::Statement(pad_parse::Stmt::UnitDef { name, unit }) = source {
        table.define(&name, resolve(&table, &unit)?)?;
        assert!(table.is_unit(&name));
        assert_eq!(table.lookup(&name)?.factor, 1e6);
    } else {
        return Err("단위 정의 AST가 아님".into());
    }
    let source = pad_parse::parse("x := 2 N_per_mm2", pad_parse::Kind::Statement)?;
    let predicate = |name: &Name| table.is_unit(name);
    assert!(pad_parse::to_latex(&source, &predicate)?.contains("\\mathrm"));
    assert!(pad_parse::deps(&source, &predicate).uses.is_empty());
    table.define("H_{2}SO_{4}", (1.0, Default::default()))?;
    let other = pad_parse::parse("H_2SO_4", pad_parse::Kind::Fragment)?;
    if let pad_parse::Source::Fragment(pad_parse::Expr::Ident(name)) = other {
        assert!(!table.is_unit(&name));
    }
    Ok(())
}

#[test]
fn real_unit_ast_fraction_decimal_and_angular_rate() -> Result<(), Box<dyn std::error::Error>> {
    let t = UnitTable::builtin();
    let mut resolved = Vec::new();
    for text in ["x to MPa*m^0.5 =", "x to MPa*m^(1/2) =", "x to rad/s ="] {
        let source = pad_parse::parse(text, pad_parse::Kind::Statement)?;
        if let pad_parse::Source::Statement(pad_parse::Stmt::Eval {
            expr: pad_parse::Expr::Conv(_, unit),
            ..
        }) = source
        {
            resolved.push(resolve(&t, &unit)?);
        } else {
            return Err("환산 AST가 아님".into());
        }
    }
    assert_eq!(resolved[0].dim, resolved[1].dim);
    assert_eq!(resolved[0].factor, resolved[1].factor);
    assert_eq!(resolved[2].period, pad_units::Period::Angle);
    Ok(())
}
