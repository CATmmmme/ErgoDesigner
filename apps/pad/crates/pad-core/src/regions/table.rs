//! 표 영역(design-plan 2.1: `columns[{name, unit}]`, `cells[][]`). 셀은 항상 문자열(값 또는 식 글), 행 길이 = 열 수 `[사용자 2026-11-09]`(표 초안 1.1).
//! 계산 의미: 표 설계 D1~D11, note-0371 권장안 확정. 숫자만 열 단위를 붙이고 식은 같은 차원인지 검사한다.
use crate::{
    Environment, Evaluation, Value, evaluate_expr,
    value::{error, unit_result},
};
use pad_parse::{Deps, Expr, Kind, Name, Rhs, Source, Stmt, Target, UnitExpr, deps, parse};
use pad_units::{UnitTable, from_unit};
use std::sync::Arc;

/// [AI 제안 → 사용자 2026-11-08 note-0371 확정] D11 표 상한.
pub const MAX_ROWS: usize = 1_000;
pub const MAX_COLUMNS: usize = 64;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub unit: Option<String>,
    /// 열 객체 안 모르는 키의 JSON 객체 원문(빈 문자열 = 없음).
    pub extra: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Spec {
    pub columns: Vec<Column>,
    pub cells: Vec<Vec<String>>,
}

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 파일에 쓰는 순서).
pub const KEYS: &[&str] = &["columns", "cells"];

impl Spec {
    /// 모든 행의 길이가 열 수와 같은가.
    pub fn check(&self) -> Result<(), String> {
        if self.cells.len() > MAX_ROWS || self.columns.len() > MAX_COLUMNS {
            return Err("표는 1,000행 × 64열까지입니다".into());
        }
        for (r, row) in self.cells.iter().enumerate() {
            if let Some(c) = row
                .iter()
                .position(|s| s.chars().count() > pad_parse::MAX_LENGTH)
            {
                return Err(format!("cells[{r}][{c}] 의 글자 수가 4,096자를 넘습니다"));
            }
        }
        match self
            .cells
            .iter()
            .enumerate()
            .find(|(_, row)| row.len() != self.columns.len())
        {
            Some((i, row)) => Err(format!(
                "cells[{i}] 의 길이 {} 가 열 수 {} 와 다릅니다",
                row.len(),
                self.columns.len()
            )),
            None => Ok(()),
        }
    }
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(spec: &Spec) -> Vec<String> {
    spec.columns
        .iter()
        .filter_map(|c| name(&c.name).map(|n| n.to_string()))
        .collect()
}

pub fn reads(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for c in 0..spec.columns.len() {
        let d = Job::new("", spec, c).dependencies(&|n: &Name| is_unit(&n.to_string()));
        for n in d.uses.iter().chain(&d.calls) {
            let s = n.to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    out
}

fn name(text: &str) -> Option<Name> {
    match parse(text, Kind::Fragment).ok()? {
        Source::Fragment(Expr::Ident(n)) => Some(n),
        _ => None,
    }
}

pub(crate) fn unit_expr(text: &str) -> Result<Option<UnitExpr>, Value> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    match parse(&format!("0 = {text}"), Kind::Statement) {
        Ok(Source::Statement(Stmt::Eval { unit: Some(u), .. })) => Ok(Some(u)),
        _ => Err(error("invalid_unit", "열 단위 식이 올바르지 않습니다")),
    }
}

/// 열 하나의 해소·평가 입력. 셀마다 파싱하므로 표 전체에 식 하나의 토큰 상한을 적용하지 않는다.
#[derive(Clone, Debug)]
pub struct Job {
    pub region: String,
    pub column: usize,
    pub source: Source,
    pub signature: String,
    cells: Vec<Result<Cell, Value>>,
    unit: Result<Option<UnitExpr>, Value>,
    header_error: Option<Value>,
}

#[derive(Clone, Debug)]
enum Cell {
    Number(Expr),
    Text(Expr),
    Formula(Expr),
}

/// 숫자 리터럴(부호 하나 허용)인가 — 표 셀과 `lib` 칸이 같은 기준을 쓴다.
pub(crate) fn number(e: &Expr) -> bool {
    matches!(e, Expr::Num(_))
        || matches!(e, Expr::Unary(pad_parse::UnOp::Neg | pad_parse::UnOp::Pos, a) if matches!(**a, Expr::Num(_)))
}

fn cell(text: &str) -> Result<Cell, Value> {
    let text = text.trim();
    if text.is_empty() {
        return Err(error("empty_cell", "빈 셀입니다"));
    }
    let (formula, input) = text.strip_prefix('=').map_or((false, text), |s| (true, s));
    let Source::Fragment(expr) =
        parse(input, Kind::Fragment).map_err(|e| error("parse_error", e.to_string()))?
    else {
        return Err(error("parse_error", "셀에는 식 조각만 쓸 수 있습니다"));
    };
    if formula {
        return Ok(Cell::Formula(expr));
    }
    if number(&expr) {
        Ok(Cell::Number(expr))
    } else if matches!(expr, Expr::Str(_)) {
        Ok(Cell::Text(expr))
    } else {
        Err(error("invalid_cell", "숫자·따옴표 글·=식만 쓸 수 있습니다"))
    }
}

impl Job {
    pub fn new(region: &str, spec: &Spec, column: usize) -> Self {
        let header = spec.columns.get(column);
        let defined = header.and_then(|h| name(&h.name));
        let duplicate = defined.as_ref().is_some_and(|n| {
            spec.columns
                .iter()
                .filter(|h| name(&h.name).as_ref() == Some(n))
                .count()
                > 1
        });
        let header_error = spec
            .check()
            .err()
            .map(|s| error("invalid_table", s))
            .or_else(|| {
                (defined.is_none()).then(|| error("invalid_name", "열 이름이 올바르지 않습니다"))
            })
            .or_else(|| duplicate.then(|| error("duplicate_name", "표 안 열 이름이 중복됩니다")));
        let cells: Vec<_> = spec
            .cells
            .iter()
            .map(|r| {
                r.get(column)
                    .ok_or_else(|| error("invalid_table", "열 범위를 벗어났습니다"))
                    .and_then(|s| cell(s))
            })
            .collect();
        let unit = unit_expr(header.and_then(|h| h.unit.as_deref()).unwrap_or(""));
        // source 는 그래프의 이름·자유변수 추출용이다. 값은 evaluate_column 이 만든다.
        let mut expressions: Vec<Vec<Expr>> = cells
            .iter()
            .filter_map(|c| match c {
                Ok(Cell::Number(e) | Cell::Text(e) | Cell::Formula(e)) => Some(vec![e.clone()]),
                Err(_) => None,
            })
            .collect();
        if let Ok(Some(u)) = &unit {
            expressions.push(vec![Expr::Conv(Box::new(Expr::Num("0".into())), u.clone())]);
        }
        let expr = Expr::Matrix(expressions);
        let source = match defined {
            Some(n) => Source::Statement(Stmt::Def {
                target: Target::Name(n),
                rhs: Rhs::Expr(expr),
                show: None,
            }),
            None => Source::Fragment(expr),
        };
        Self {
            region: region.into(),
            column,
            source,
            // 머리 오류(표 전체 검사·중복 이름)도 열 결과를 바꾸므로 지문에 든다.
            signature: format!(
                "{:?}:{:?}:{:?}",
                header,
                spec.cells.iter().map(|r| r.get(column)).collect::<Vec<_>>(),
                header_error
            ),
            cells,
            unit,
            header_error,
        }
    }

    pub fn dependencies(&self, is_unit: &dyn Fn(&Name) -> bool) -> Deps {
        let mut d = Deps::default();
        if let Source::Statement(Stmt::Def {
            target: Target::Name(n),
            ..
        }) = &self.source
        {
            d.defines.push(n.clone());
        }
        let mut append = |source: Source| {
            let part = deps(&source, is_unit);
            for (out, names) in [(&mut d.uses, part.uses), (&mut d.calls, part.calls)] {
                for n in names {
                    if !out.contains(&n) {
                        out.push(n);
                    }
                }
            }
        };
        for cell in self.cells.iter().flatten() {
            let (Cell::Number(e) | Cell::Text(e) | Cell::Formula(e)) = cell;
            append(Source::Fragment(e.clone()));
        }
        let row = name("ROW");
        if d.uses.iter().any(|n| Some(n) == row.as_ref()) {
            d.uses.retain(|n| Some(n) != row.as_ref());
            if let Some(origin) = name("ORIGIN")
                && !d.uses.contains(&origin)
            {
                d.uses.push(origin);
            }
        }
        // 머리 단위는 셀의 지역 ROW 를 받지 않는다.
        if let Ok(Some(unit)) = &self.unit {
            let part = deps(
                &Source::Statement(Stmt::Eval {
                    expr: Expr::Num("0".into()),
                    unit: Some(unit.clone()),
                }),
                is_unit,
            );
            for n in part.uses {
                if !d.uses.contains(&n) {
                    d.uses.push(n);
                }
            }
        }
        d
    }
}

/// 열 노드가 정의하는 가짜 이름: 표 영역이 모든 열 노드 뒤에서 결과를 모으게 하는 그래프 변이다(`block:` 와 같은 길, `:` 때문에 사용자 이름과 겹치지 않는다).
pub(crate) fn node_name(region: &str, column: usize) -> Name {
    Name(vec![pad_parse::Piece { sub: false, text: format!("table:{region}:{column}") }])
}

/// 열 노드의 평가: 열 값(`evaluate_column`)에 칸별 결과를 `cells` 로 붙인다.
pub fn evaluate_table_column(job: &Job, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    let (column, cells) = evaluate_column(job, env, units);
    Evaluation { cells: Some(cells.into()), ..column }
}

/// 표 영역의 결과: 열 노드 결과를 열 순서로 모은다. 글은 `열 n개 · 오류 m개`(m = 오류가 있는 열 수).
/// 칸별 결과가 없는 열(순환·이름 겹침 진단이 정한 오류)은 그 오류를 `rows` 칸 모두에 둔다.
pub fn evaluate_table(columns: Vec<Evaluation>, rows: usize) -> Evaluation {
    let bad = columns.iter().filter(|c| c.value.is_error()).count();
    let columns: Vec<Evaluation> = columns
        .into_iter()
        .map(|c| match c.cells {
            Some(_) => c,
            None => Evaluation { cells: Some(vec![Evaluation::from(c.value.clone()); rows].into()), ..c },
        })
        .collect();
    let text = format!("열 {}개 · 오류 {bad}개", columns.len());
    Evaluation { cells: Some(columns.into()), ..Value::Str(text.into()).into() }
}

/// 파일·편집 경계에서 공유하는 표 구조 검사.
pub fn check_table(spec: &Spec) -> Result<(), String> {
    spec.check()
}

struct RowEnv<'a> {
    base: &'a dyn Environment,
    row: usize,
}
impl Environment for RowEnv<'_> {
    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }
    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.base.selector()
    }
    fn lookup(&self, n: &Name) -> Option<Value> {
        // 칸마다 불리므로 이름을 파싱하지 않고 조각으로 비교한다.
        if matches!(n.0.as_slice(), [p] if !p.sub && p.text == "ROW") {
            let origin = self
                .base
                .lookup(&pad_parse::Name(vec![pad_parse::Piece { sub: false, text: "ORIGIN".into() }]))
                .unwrap_or_else(|| Value::number(0.0));
            return Some(match origin.real_number() {
                Ok(v) => Value::number(v + self.row as f64),
                Err(e) => e,
            });
        }
        self.base.lookup(n)
    }
    fn function(&self, n: &Name) -> Option<Arc<crate::UserFunction>> {
        self.base.function(n)
    }
}

// 빈 Name 은 사용자 문법으로 만들 수 없다. 계산한 값을 재평가 없이 기존 표시 환산기에 건넨다.
struct CellValue<'a> {
    value: &'a Value,
    base: &'a dyn Environment,
}
impl Environment for CellValue<'_> {
    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }
    fn lookup(&self, n: &Name) -> Option<Value> {
        if n.0.is_empty() {
            Some(self.value.clone())
        } else {
            self.base.lookup(n)
        }
    }
}

/// 열 값과 모든 셀 결과. 오류 하나면 열 전체도 그 오류(리터럴과 동일)지만 다른 셀 결과는 보존한다.
pub fn evaluate_column(
    job: &Job,
    env: &dyn Environment,
    units: &UnitTable,
) -> (Evaluation, Vec<Evaluation>) {
    let cells: Vec<Evaluation> = job
        .cells
        .iter()
        .enumerate()
        .map(|(row, c)| {
            let result = (|| {
                if env.cancelled() {
                    return Err(error("cancelled", "계산이 취소되었습니다"));
                }
                let local = RowEnv { base: env, row };
                let c = c.as_ref().map_err(Clone::clone)?;
                let expr = match c {
                    Cell::Number(e) | Cell::Text(e) | Cell::Formula(e) => e,
                };
                let value = evaluate_expr(expr, &local, units);
                if value.is_error() {
                    return Err(value);
                }
                if matches!(c, Cell::Text(_)) {
                    return Ok(value.into());
                }
                let unit = job
                    .unit
                    .as_ref()
                    .map_err(Clone::clone)?
                    .as_ref()
                    .map(|u| crate::resolve_unit(u, env, units))
                    .transpose()?;
                let mut out: Evaluation = value.into();
                if let Some(unit) = unit {
                    if matches!(c, Cell::Number(_)) {
                        let (si, meta) = unit_result(from_unit(out.value.real_number()?, &unit))?;
                        out.value = Value::Quantity {
                            v: si,
                            meta,
                            validity: out.value.validity(),
                        };
                    }
                    let cached = CellValue {
                        value: &out.value,
                        base: env,
                    };
                    if let Ok(Some(u)) = &job.unit {
                        out = crate::evaluate(
                            &Source::Statement(Stmt::Eval {
                                expr: Expr::Ident(Name(Vec::new())),
                                unit: Some(u.clone()),
                            }),
                            &cached,
                            units,
                        );
                    }
                }
                Ok(out)
            })();
            result.unwrap_or_else(Evaluation::from)
        })
        .collect();
    let value = job.header_error.clone().unwrap_or_else(|| {
        crate::matrix::literal(
            &crate::value::Work::new(env),
            cells.len(),
            1,
            cells.iter().map(|c| c.value.clone()).collect(),
        )
    });
    (value.into(), cells)
}

/// 표 세부 편집. 적용은 복사본에서 검사 후 교체하므로 실패하면 원본은 그대로다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    SetCells {
        row: usize,
        col: usize,
        block: Vec<Vec<String>>,
        resize: Option<(usize, usize)>,
    },
    SetColumn {
        col: usize,
        column: Column,
    },
    InsertRows {
        at: usize,
        rows: Vec<Vec<String>>,
    },
    DeleteRows {
        at: usize,
        count: usize,
    },
    InsertColumns {
        at: usize,
        columns: Vec<Column>,
        cells: Vec<Vec<String>>,
    },
    DeleteColumns {
        at: usize,
        count: usize,
    },
    /// 크기 축소로 잃는 셀·모르는 열 키도 정확히 복구한다.
    Restore(Spec),
}

impl Op {
    pub fn apply(&self, spec: &mut Spec) -> Result<Self, String> {
        spec.check()?;
        let mut next = spec.clone();
        let range = |at: usize, count: usize, len: usize| {
            at.checked_add(count)
                .filter(|&end| at <= len && end <= len)
                .ok_or_else(|| "행·열 범위를 벗어났습니다".to_string())
        };
        match self {
            Self::SetCells {
                row,
                col,
                block,
                resize,
            } => {
                let width = block.first().map_or(0, Vec::len);
                if block.iter().any(|r| r.len() != width) {
                    return Err("붙여넣기 블록이 직사각형이 아닙니다".into());
                }
                let (rows, cols) = resize.unwrap_or((next.cells.len(), next.columns.len()));
                if rows > MAX_ROWS || cols > MAX_COLUMNS {
                    return Err("표 상한을 넘었습니다".into());
                }
                range(*row, block.len(), rows)?;
                range(*col, width, cols)?;
                next.columns.resize(cols, Column::default());
                next.cells.resize(rows, vec![String::new(); cols]);
                for r in &mut next.cells {
                    r.resize(cols, String::new());
                }
                for (r, values) in block.iter().enumerate() {
                    next.cells[row + r][*col..col + width].clone_from_slice(values);
                }
            }
            Self::SetColumn { col, column } => {
                range(*col, 1, next.columns.len())?;
                next.columns[*col] = column.clone();
            }
            Self::InsertRows { at, rows } => {
                range(*at, 0, next.cells.len())?;
                if rows.len() > MAX_ROWS - next.cells.len() {
                    return Err("행 상한을 넘었습니다".into());
                }
                next.cells.splice(*at..*at, rows.clone());
            }
            Self::DeleteRows { at, count } => {
                let end = range(*at, *count, next.cells.len())?;
                next.cells.drain(*at..end);
            }
            Self::InsertColumns { at, columns, cells } => {
                range(*at, 0, next.columns.len())?;
                if columns.len() > MAX_COLUMNS - next.columns.len() {
                    return Err("열 상한을 넘었습니다".into());
                }
                if cells.len() != columns.len() || cells.iter().any(|c| c.len() != next.cells.len())
                {
                    return Err("삽입 열 셀의 크기가 다릅니다".into());
                }
                next.columns.splice(*at..*at, columns.clone());
                for (r, row) in next.cells.iter_mut().enumerate() {
                    row.splice(*at..*at, cells.iter().map(|c| c[r].clone()));
                }
            }
            Self::DeleteColumns { at, count } => {
                let end = range(*at, *count, next.columns.len())?;
                next.columns.drain(*at..end);
                for row in &mut next.cells {
                    row.drain(*at..end);
                }
            }
            Self::Restore(old) => next = old.clone(),
        }
        next.check()?;
        Ok(Self::Restore(std::mem::replace(spec, next)))
    }

    /// C1 의 기존 KindOp·저널만으로도 한 번 undo 가 되는 문서 op 로 만든다.
    pub fn edit(&self, region: &str, spec: &Spec) -> Result<crate::EditOp, String> {
        let mut next = spec.clone();
        self.apply(&mut next)?;
        Ok(crate::EditOp::Kind {
            region: region.into(),
            op: crate::KindOp::Table(crate::SetSpec(next)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn spec(names: &[&str], rows: &[&[&str]]) -> Spec {
        Spec {
            columns: names
                .iter()
                .map(|n| Column {
                    name: (*n).into(),
                    ..Default::default()
                })
                .collect(),
            cells: rows
                .iter()
                .map(|r| r.iter().map(|s| (*s).into()).collect())
                .collect(),
        }
    }
    fn code(v: &Value) -> &str {
        match v {
            Value::Error { code, .. } => code,
            _ => "",
        }
    }
    fn eval(s: &Spec, c: usize) -> (Evaluation, Vec<Evaluation>) {
        evaluate_column(&Job::new("t", s, c), &(), &UnitTable::builtin())
    }

    #[test]
    fn regression_golden_unit_column_equals_manual_vector() -> TestResult {
        let mut s = spec(&["L"], &[&["100"], &["=0.12 m"], &["-2.5e1"]]);
        s.columns[0].unit = Some("mm".into());
        let (column, cells) = eval(&s, 0);
        let manual = crate::evaluate(
            &parse("L := [100 mm; 0.12 m; -25 mm]", Kind::Statement)?,
            &(),
            &UnitTable::builtin(),
        );
        assert_eq!(column.value, manual.value);
        assert_eq!(
            cells[1].display.as_ref().map(|d| &d.numeric),
            Some(&Value::number(120.0))
        );
        Ok(())
    }

    #[test]
    fn edge_four_cell_kinds_and_formula_restrictions() {
        let s = spec(&["x"], &[&["\"한글\""], &["=2+3"]]);
        assert!(matches!(
            eval(&s, 0).0.value,
            Value::Array {
                rows: 2,
                cols: 1,
                ..
            }
        ));
        for (text, expected) in [
            ("", "empty_cell"),
            ("   ", "empty_cell"),
            ("a+1", "invalid_cell"),
            ("=a:=3", "parse_error"),
            ("=1..3", "parse_error"),
            ("=2 =", "parse_error"),
        ] {
            assert_eq!(
                code(&eval(&spec(&["x"], &[&[text]]), 0).0.value),
                expected,
                "{text}"
            );
        }
    }

    #[test]
    fn regression_and_edge_cell_errors_keep_other_cells() {
        let mut s = spec(&["L"], &[&["=2 s"], &["1"], &[""]]);
        s.columns[0].unit = Some("mm".into());
        let (col, cells) = eval(&s, 0);
        assert_eq!(code(&col.value), "unit_mismatch");
        assert!(!cells[1].value.is_error());
        assert_eq!(code(&cells[2].value), "empty_cell");
        s.columns[0].unit = Some("noSuchUnit".into());
        assert!(eval(&s, 0).0.value.is_error());
    }

    struct Inputs;
    impl Environment for Inputs {
        fn lookup(&self, n: &Name) -> Option<Value> {
            match n.to_string().as_str() {
                "ORIGIN" => Some(Value::number(1.0)),
                "ROW" => Some(Value::number(999.0)),
                _ => None,
            }
        }
    }
    #[test]
    fn regression_row_is_local_and_depends_on_origin() {
        let s = spec(&["n"], &[&["=ROW"], &["=ROW"]]);
        let job = Job::new("t", &s, 0);
        let (_, cells) = evaluate_column(&job, &Inputs, &UnitTable::builtin());
        assert_eq!(cells[0].value, Value::number(1.0));
        assert_eq!(cells[1].value, Value::number(2.0));
        assert_eq!(reads(&s, &|_| false), ["ORIGIN"]);
        assert!(
            !job.dependencies(&|_| false)
                .uses
                .iter()
                .any(|n| n.to_string() == "ROW")
        );
    }

    #[test]
    fn edge_invalid_and_duplicate_headers_are_errors() {
        for n in ["", "x+y", "x := 2"] {
            let s = spec(&[n], &[&["1"]]);
            assert_eq!(code(&eval(&s, 0).0.value), "invalid_name");
            assert!(
                Job::new("t", &s, 0)
                    .dependencies(&|_| false)
                    .defines
                    .is_empty()
            );
        }
        let s = spec(&["x_1", "x_{1}"], &[&["1", "2"]]);
        assert_eq!(code(&eval(&s, 0).0.value), "duplicate_name");
    }

    #[test]
    fn edge_limits_and_cell_length_are_inclusive() {
        let mut s = Spec {
            columns: vec![Column::default(); MAX_COLUMNS],
            cells: vec![vec!["0".into(); MAX_COLUMNS]; MAX_ROWS],
        };
        assert!(check_table(&s).is_ok());
        s.cells.push(vec!["0".into(); MAX_COLUMNS]);
        assert!(check_table(&s).is_err());
        s.cells.pop();
        s.columns.push(Column::default());
        assert!(check_table(&s).is_err());
        s.columns.pop();
        s.cells[0][0] = "가".repeat(pad_parse::MAX_LENGTH);
        assert!(check_table(&s).is_ok());
        s.cells[0][0].push('가');
        assert!(check_table(&s).is_err());
    }

    #[test]
    fn regression_large_column_does_not_share_parser_token_limit() {
        let s = Spec {
            columns: vec![Column {
                name: "L".into(),
                ..Default::default()
            }],
            cells: vec![vec!["1".into()]; MAX_ROWS],
        };
        let job = Job::new("t", &s, 0);
        assert_eq!(job.dependencies(&|_| false).defines.len(), 1);
        assert!(matches!(
            evaluate_column(&job, &(), &UnitTable::builtin()).0.value,
            Value::Matrix {
                rows: MAX_ROWS,
                cols: 1,
                ..
            }
        ));
    }

    #[test]
    fn regression_each_edit_and_inverse_restore_exact_spec() -> TestResult {
        let mut base = spec(&["x", "y"], &[&["1", "2"], &["3", "4"]]);
        base.columns[0].extra = "{\"fmt\":\"0.00\"}".into();
        let ops = [
            Op::SetCells {
                row: 0,
                col: 1,
                block: vec![vec!["7".into(), "8".into()]],
                resize: Some((3, 3)),
            },
            Op::SetCells {
                row: 0,
                col: 0,
                block: vec![vec!["9".into()]],
                resize: Some((1, 1)),
            },
            Op::SetColumn {
                col: 0,
                column: Column {
                    name: "q".into(),
                    unit: Some("m".into()),
                    ..Default::default()
                },
            },
            Op::InsertRows {
                at: 1,
                rows: vec![vec!["5".into(), "6".into()]],
            },
            Op::DeleteRows { at: 0, count: 2 },
            Op::InsertColumns {
                at: 1,
                columns: vec![Column::default()],
                cells: vec![vec!["5".into(), "6".into()]],
            },
            Op::DeleteColumns { at: 0, count: 2 },
        ];
        for op in ops {
            let mut s = base.clone();
            let inverse = op.apply(&mut s)?;
            inverse.apply(&mut s)?;
            assert_eq!(s, base, "{op:?}");
        }
        Ok(())
    }

    #[test]
    fn edge_bad_edits_are_atomic_including_overflow() {
        let base = spec(&["x"], &[&["1"]]);
        for op in [
            Op::SetCells {
                row: usize::MAX,
                col: 0,
                block: vec![vec!["2".into()]],
                resize: None,
            },
            Op::SetCells {
                row: 0,
                col: 0,
                block: vec![vec!["2".into()], vec![]],
                resize: Some((2, 1)),
            },
            Op::InsertRows {
                at: 0,
                rows: vec![vec![]],
            },
            Op::DeleteRows {
                at: 0,
                count: usize::MAX,
            },
            Op::InsertColumns {
                at: 0,
                columns: vec![Column::default()],
                cells: vec![vec![]],
            },
            Op::DeleteColumns { at: 1, count: 1 },
            Op::SetColumn {
                col: 1,
                column: Column::default(),
            },
        ] {
            let mut s = base.clone();
            assert!(op.apply(&mut s).is_err());
            assert_eq!(s, base);
        }
    }

    #[test]
    fn edge_cancelled_column_has_cancelled_cells() {
        struct Cancel;
        impl Environment for Cancel {
            fn cancelled(&self) -> bool {
                true
            }
            fn lookup(&self, _: &Name) -> Option<Value> {
                None
            }
        }
        let s = spec(&["x"], &[&["1"]]);
        let (col, cells) = evaluate_column(&Job::new("t", &s, 0), &Cancel, &UnitTable::builtin());
        assert_eq!(code(&col.value), "cancelled");
        assert_eq!(code(&cells[0].value), "cancelled");
    }
}
