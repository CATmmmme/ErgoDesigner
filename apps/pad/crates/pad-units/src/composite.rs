use crate::{Affine, Compound, Meta, Unit, UnitError, UnitTable, compound::num_text, from_unit};

fn syntax(msg: &str) -> UnitError {
    UnitError::Syntax(msg.into())
}

fn check_parts(parts: &[Unit]) -> Result<(), UnitError> {
    let Some(first) = parts.first() else {
        return Err(syntax("복합 표기에는 단위가 하나 이상 필요합니다"));
    };
    for (i, p) in parts.iter().enumerate() {
        p.validate()?;
        if p.affine != Affine::None || p.offset != 0.0 {
            return Err(UnitError::AbsoluteTemperature);
        }
        if p.dim != first.dim || p.period != first.period {
            return Err(UnitError::DimensionMismatch);
        }
        if i > 0 && p.factor >= parts[i - 1].factor {
            return Err(syntax("복합 표기의 단위는 큰 것부터 차례로 적어야 합니다"));
        }
    }
    Ok(())
}

/// SI 값을 `parts`(큰 단위부터, 예 ft·in)로 나눈다. 마지막 몫만 소수, 앞은 정수. 음수는 모든 몫에 부호를 붙인다.
pub fn split_composite(si: f64, meta: &Meta, parts: &[Unit]) -> Result<Vec<f64>, UnitError> {
    check_parts(parts)?;
    meta.conversion(&parts[0].meta())?;
    if !si.is_finite() {
        return Err(UnitError::NonFiniteValue);
    }
    let sign = if si < 0.0 { -1.0 } else { 1.0 };
    let mut rest = si.abs();
    let mut out = Vec::with_capacity(parts.len());
    for (i, p) in parts.iter().enumerate() {
        let q = if i + 1 == parts.len() {
            rest / p.factor
        } else {
            // 부동소수 오차(2.9999999999)가 한 칸 모자라게 나누는 것을 막는 상대 허용치.
            let n = (rest / p.factor + 1e-9).floor();
            rest = (rest - n * p.factor).max(0.0);
            n
        };
        out.push(if q == 0.0 { 0.0 } else { sign * q });
    }
    Ok(out)
}

/// `4 ft 3 in` 꼴 글.
pub fn format_composite(values: &[f64], parts: &[Unit]) -> String {
    values
        .iter()
        .zip(parts)
        .map(|(v, u)| format!("{} {}", num_text(*v), u.name))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `4 ft 3 in`·`4ft 3in`·`-1 hr 30 min` 을 읽어 `(SI 값, 메타, 쓴 단위들)`. 숫자-단위 쌍을 공백으로 이으며 단위는 모두 같은
/// 차원이어야 한다. 값은 쌍마다 [`from_unit`]으로 SI 로 바꿔 더한다.
pub fn parse_composite(text: &str, table: &UnitTable) -> Result<(f64, Meta, Vec<Unit>), UnitError> {
    let mut words = text.split_whitespace().peekable();
    let (mut total, mut meta, mut units) = (0.0, None::<Meta>, vec![]);
    while let Some(word) = words.next() {
        let end = word
            .char_indices()
            .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && matches!(c, '+' | '-')) || exp_mark(word, i, c)))
            .map_or(word.len(), |(i, _)| i);
        let (num, unit_text) = word.split_at(end);
        let value: f64 = num.parse().map_err(|_| syntax("복합 표기는 숫자로 시작해야 합니다"))?;
        let unit_text = if unit_text.is_empty() {
            words.next().ok_or_else(|| syntax("숫자 뒤에 단위가 없습니다"))?
        } else {
            unit_text
        };
        let unit = Compound::parse(unit_text)?.resolve(table)?;
        let (si, m) = from_unit(value, &unit)?;
        match &meta {
            None => meta = Some(m),
            Some(first) => {
                first.conversion(&m)?;
                if unit.affine != Affine::None {
                    return Err(UnitError::AbsoluteTemperature);
                }
            }
        }
        total += si;
        units.push(unit);
    }
    let meta = meta.ok_or_else(|| syntax("비어 있습니다"))?;
    if units.len() > 1 {
        check_parts(&units)?;
    }
    Ok((total, meta, units))
}

// 지수 표기 1e3 의 e 와 그 뒤 부호(`3eV` 의 e 는 숫자가 아니라 단위의 시작이므로 뒤가 숫자일 때만).
fn exp_mark(word: &str, i: usize, c: char) -> bool {
    let next = word[i + c.len_utf8()..].chars().next();
    match c {
        'e' | 'E' => i > 0 && next.is_some_and(|n| n.is_ascii_digit() || matches!(n, '+' | '-')),
        '+' | '-' => i > 0 && word[..i].ends_with(['e', 'E']),
        _ => false,
    }
}
