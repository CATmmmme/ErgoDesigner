//! 날짜 함수 연결(W4-6 F4): Date Year Month Day Weekday AddMonths. 이름은 Blockpad 날짜 함수(features.md 날짜·시간 연산)를 따르고,
//! Mathcad 도움말에는 일련번호·요일 함수가 없다(pad-num date.rs 머리 주석) — 일련번호 0 = 1899-12-30(note-0371, Excel 체계), 요일은 ISO 8601(월 = 1 … 일 = 7).
//! 날짜는 무차원 일련번호(일수)다. 소수부는 하루 중 시각으로 보고 Year·Month·Day·Weekday 는 정수 부분(내림)만 본다.
use super::{
    arity,
    convert::{num, scalar_value},
};
use crate::{
    Value,
    value::{Work, error},
};
use pad_num::date::{self, Ymd};
use pad_units::Meta;

pub(super) const NAMES: &[&str] = &["Date", "Year", "Month", "Day", "Weekday", "AddMonths"];

fn integer(v: &Value, what: &str) -> Result<i64, Value> {
    let x = v.real_number()?;
    if x.fract() != 0.0 || x.abs() > 1e9 {
        return Err(error("domain_error", format!("{what}은 정수여야 합니다")));
    }
    Ok(x as i64)
}

/// 일련번호 → (정수 일수, 소수부).
fn serial(v: &Value) -> Result<(i64, f64), Value> {
    let x = v.real_number()?;
    if x.abs() > 1e9 {
        return Err(error("domain_error", "일련번호 범위 밖"));
    }
    Ok((x.floor() as i64, x - x.floor()))
}

/// 연·월·일 칸 → `Ymd`(칸 값이 u32·i32 를 넘으면 도메인 오류로 pad-num 이 거르기 전에 막는다).
fn ymd(year: i64, month: i64, day: i64) -> Result<Ymd, Value> {
    match (
        i32::try_from(year),
        u32::try_from(month),
        u32::try_from(day),
    ) {
        (Ok(year), Ok(month), Ok(day)) => Ok(Ymd { year, month, day }),
        _ => Err(error("domain_error", "없는 날짜입니다")),
    }
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    work.check()?;
    let pure = |x: f64| Ok(scalar_value(x, Meta::default()));
    match (name, args) {
        ("Date", [y, m, d]) => {
            let d = ymd(integer(y, "연")?, integer(m, "월")?, integer(d, "일")?)?;
            pure(num(date::to_serial(d))? as f64)
        }
        ("Year" | "Month" | "Day", [s]) => {
            let d = num(date::from_serial(serial(s)?.0))?;
            pure(f64::from(match name {
                "Year" => d.year,
                "Month" => d.month as i32,
                _ => d.day as i32,
            }))
        }
        ("Weekday", [s]) => pure(f64::from(num(date::weekday(serial(s)?.0))?)),
        ("AddMonths", [s, months]) => {
            let (days, frac) = serial(s)?;
            let moved = num(date::add_months(
                num(date::from_serial(days))?,
                integer(months, "개월 수")?,
            ))?;
            pure(num(date::to_serial(moved))? as f64 + frac)
        }
        _ => Err(arity(name)),
    }
}

#[cfg(test)]
mod tests {
    use crate::{Value, evaluate};
    use pad_parse::Kind;
    use pad_units::UnitTable;

    fn run(text: &str) -> Value {
        match pad_parse::parse(text, Kind::Fragment) {
            Ok(source) => evaluate(&source, &(), &UnitTable::builtin()).value,
            Err(e) => Value::Error {
                code: "parse_error".into(),
                msg: format!("{e:?}"),
                origin: None,
            },
        }
    }

    fn num(text: &str) -> f64 {
        let value = run(text);
        assert!(matches!(value, Value::Quantity { .. }), "{text}: {value:?}");
        if let Value::Quantity { v, .. } = value {
            v
        } else {
            f64::NAN
        }
    }

    fn code(text: &str) -> String {
        let value = run(text);
        assert!(value.is_error(), "{text}: 오류 아님 {value:?}");
        if let Value::Error { code, .. } = value {
            code
        } else {
            String::new()
        }
    }

    // golden: Excel 일련번호 체계(1900-03-01 이후 같음) — 2000-01-01 = 36526, 1900-03-01 = 61, 2024-02-29(윤일)는 목요일.
    // https://support.microsoft.com/office/date-function-e36c0c8c-4104-49da-ab83-82328b832349
    #[test]
    fn golden_p_serials_and_iso_weekday() {
        assert_eq!(num("Date(2000, 1, 1)"), 36526.0);
        assert_eq!(num("Date(1900, 3, 1)"), 61.0);
        assert_eq!(num("Date(1899, 12, 30)"), 0.0); // note-0371
        assert_eq!(num("Weekday(Date(2024, 2, 29))"), 4.0); // ISO: 목요일 = 4
        assert_eq!(num("Weekday(Date(2023, 1, 1))"), 7.0); // 일요일 = 7
        assert_eq!(num("Weekday(0)"), 6.0); // 1899-12-30 은 토요일
    }

    #[test]
    fn regression_components_round_trip_and_month_end_clamp() {
        let s = "Date(2024, 2, 29)";
        assert_eq!(
            (
                num(&format!("Year({s})")),
                num(&format!("Month({s})")),
                num(&format!("Day({s})"))
            ),
            (2024.0, 2.0, 29.0)
        );
        // 1월 31일 + 1개월 = 2월 말일(Excel EDATE), 시각 소수부는 보존
        assert_eq!(
            num("AddMonths(Date(2023, 1, 31), 1)"),
            num("Date(2023, 2, 28)")
        );
        assert_eq!(
            num("AddMonths(Date(2023, 1, 31) + 0.5, -2)"),
            num("Date(2022, 11, 30)") + 0.5
        );
        assert_eq!(num("Day(Date(2023, 1, 31) + 0.9)"), 31.0);
    }

    #[test]
    fn edge_invalid_dates_arity_and_units() {
        assert_eq!(code("Date(2023, 2, 30)"), "domain_error");
        assert_eq!(code("Date(2023, 13, 1)"), "domain_error");
        assert_eq!(code("Date(2023.5, 1, 1)"), "domain_error");
        assert_eq!(code("Date(2023, 1)"), "arity_error");
        assert_eq!(code("Year(1e12)"), "domain_error");
        assert_eq!(code("Weekday(2 m)"), "unit_mismatch");
    }
}
