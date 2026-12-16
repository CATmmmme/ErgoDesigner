//! 로컬 라이브러리 표 조회(W7-9 P5-LB1): `lib(표, 행, 열)` → 그 칸의 값, `lib(표, 행)` → 그 행의 레코드(열 이름 → 값) `[AI 제안]`(이름).
//! 파일 함수와 같은 통로다 — 표 이름은 이 식 영역에 직접 적은 글 상수여야 하고, 호스트가 `<라이브러리 폴더>/<표>.csv` 를 `csvio::table_of` 로 해독해 넣은 내용(`FileValue::Table`)으로 값을 만든다.
//! 표 형식: 1열이 행 이름(글), 1행이 열 이름, 2행이 모두 글이면 단위 줄. 행·열 이름은 앞뒤 공백을 뗀 정확한 일치.
//! 칸은 숫자 리터럴이면 수(단위 줄이 있으면 그 단위를 붙인 값), 아니면 글. 신뢰하지 않은 문서는 `unsupported`.
//! 오류: `lib_missing`(표·행·열·칸 없음), `lib_ambiguous`(같은 행 이름·열 이름이 둘 이상), 읽기 안 됨은 파일 함수와 같은 `file_unread`.
use super::{arity, convert::scalar_value, fileio::{BLOCKED, loaded_file}};
use crate::{
    Value, Validity, evaluate_expr,
    files::{FileKind, FileValue},
    regions::table::{self, Spec},
    resolve_unit,
    value::{Work, error, unit_result},
};
use indexmap::IndexMap;
use pad_parse::{Kind, Source, parse};
use pad_units::{Meta, from_unit};

pub(super) const NAMES: &[&str] = &["lib"];

fn text_arg<'v>(v: &'v Value, what: &str) -> Result<&'v str, Value> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(error("type_error", format!("{what} 은(는) 글이어야 합니다"))),
    }
}

/// 열 번호 `c` 의 칸 `text` → 값. 숫자 리터럴이면 수(열 단위가 있으면 그 단위 값), 아니면 글. 빈 칸은 호출한 쪽이 먼저 걸러 낸다.
fn cell_value(work: &Work<'_>, spec: &Spec, c: usize, text: &str) -> Result<Value, Value> {
    let text = text.trim();
    let literal = match parse(text, Kind::Fragment) {
        Ok(Source::Fragment(e)) if table::number(&e) => e,
        _ => return Ok(Value::Str(text.into())),
    };
    let Some(units) = work.units() else { return Err(error("unsupported", "단위 표가 없는 환경에서는 표 칸을 읽지 않습니다")) };
    let x = evaluate_expr(&literal, work.env(), units);
    let x = if x.is_error() { return Err(x) } else { x.real_number()? };
    match table::unit_expr(spec.columns[c].unit.as_deref().unwrap_or(""))? {
        None => Ok(scalar_value(x, Meta::default())),
        Some(u) => {
            let (si, meta) = unit_result(from_unit(x, &resolve_unit(&u, work.env(), units)?))?;
            Ok(scalar_value(si, meta))
        }
    }
}

/// 열 이름이 `wanted`(앞뒤 공백 뗀 정확한 일치)인 열 번호들.
fn named<'s>(spec: &'s Spec, wanted: &'s str) -> impl Iterator<Item = usize> + 's {
    spec.columns.iter().enumerate().filter(move |(_, h)| h.name.trim() == wanted).map(|(c, _)| c)
}

fn missing(what: &str, name: &str, table: &str) -> Value {
    error("lib_missing", format!("표 '{table}' 에 {what} '{name}' 이(가) 없습니다"))
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _: &Value) -> Result<Value, Value> {
    if !work.env().code_allowed() {
        return Err(error("unsupported", BLOCKED));
    }
    work.check()?;
    let (t, row, col) = match args {
        [t, r] => (t, r, None),
        [t, r, c] => (t, r, Some(c)),
        _ => return Err(arity(name)),
    };
    let tname = text_arg(t, "표 이름")?;
    let (row, col) = (text_arg(row, "행 이름")?.trim(), col.map(|c| text_arg(c, "열 이름").map(str::trim)).transpose()?);
    let file = loaded_file(work, FileKind::Table, tname)?;
    let spec = match &file.value {
        Ok(FileValue::Table(spec)) => spec,
        Ok(_) => return Err(error("file_error", "표 해독 결과가 표가 아닙니다")),
        Err(e) => return Err(error("lib_missing", format!("표 '{tname}' 을(를) 읽을 수 없습니다: {e}"))),
    };
    let mut rows = spec.cells.iter().filter(|r| r.first().is_some_and(|n| n.trim() == row));
    let Some(cells) = rows.next() else { return Err(missing("행", row, tname)) };
    if rows.next().is_some() {
        return Err(error("lib_ambiguous", format!("표 '{tname}' 에 행 이름 '{row}' 이(가) 둘 이상입니다")));
    }
    match col {
        Some(col) => {
            let mut found = named(spec, col);
            let Some(c) = found.next() else { return Err(missing("열", col, tname)) };
            if found.next().is_some() {
                return Err(error("lib_ambiguous", format!("표 '{tname}' 에 열 이름 '{col}' 이(가) 둘 이상입니다")));
            }
            let text = cells.get(c).map_or("", |s| s.trim());
            if text.is_empty() {
                return Err(error("lib_missing", format!("표 '{tname}' 의 행 '{row}' 열 '{col}' 칸이 비어 있습니다")));
            }
            cell_value(work, spec, c, text)
        }
        // 이름이 없는 열과 빈 칸은 레코드에 싣지 않는다(이름으로 부를 수 없거나 값이 없다). 열 이름이 겹치면 어느 열인지 알 수 없어 오류.
        None => {
            let mut fields = IndexMap::new();
            for (c, h) in spec.columns.iter().enumerate() {
                work.tick()?;
                let (key, text) = (h.name.trim(), cells.get(c).map_or("", |s| s.trim()));
                if key.is_empty() || text.is_empty() {
                    continue;
                }
                if named(spec, key).nth(1).is_some() {
                    return Err(error("lib_ambiguous", format!("표 '{tname}' 에 열 이름 '{key}' 이(가) 둘 이상입니다")));
                }
                fields.insert(key.to_owned(), cell_value(work, spec, c, text)?);
            }
            Ok(Value::Record { fields, validity: Validity::Complete })
        }
    }
}
