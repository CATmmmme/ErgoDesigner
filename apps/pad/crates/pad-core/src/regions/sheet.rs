//! sheet 영역(파일 판 1.6, W7-1 C5 저장 모양 · W8-1 SH1 계산 엔진): 알려진 키 `cells`·`names`·`cols`·`rows` 를 JSON 원문으로 `RawSpec` 에 쥐고 나머지 키는 `Region.extra`.
//! 키 이름·모양은 `[AI 제안]` — 화면은 W8-2 가 채운다.
//! - `cells`: 객체 주소(`A1`) → 입력 글. `=` 로 시작하면 패드 문법 식 조각, `'` 로 시작하면 뒤 글자 그대로 글, 그 밖은 숫자·`숫자 단위`면 값, 아니면 글 그대로. 빈 칸은 키를 두지 않는다.
//! - `names`: 객체 이름 → 범위 글(`A1:B3` 또는 `A1`). 시트 안 식과 문서의 다른 영역이 그 이름으로 범위 값(한 칸이면 그 값, 아니면 행렬)을 읽는다.
//! - `cols`·`rows`: 객체 열 글자(`A`)·행 번호 글(`1`) → 표시 크기(유한한 0 이상 수).
//!
//! 계산: 칸 사이 의존으로 위상 순서를 만들어 한 번씩 평가한다(반복 — 긴 사슬에서 스택이 넘치지 않는다). 순환에 든 칸과 그 칸을 읽는 칸은 `cycle`, 오류 칸을 읽은 칸은 그 오류를 이어받는다.
//! 식 안 `A1` 은 이 시트의 칸(문서의 같은 이름 변수보다 우선), `A1:B3` 는 범위. 범위는 파싱 전에 사용자가 문법으로 쓸 수 없는 이름(`MARK` 로 시작)으로 바꾼다 —
//! `MARK` 가 든 식은 그 칸만 `parse_error`. 빈 칸을 읽으면 `empty_cell`.
//! 영역 값은 `Record { cells: Record{주소 → 값}, names: Record{이름 → 값} }` — 칸별 결과는 [`results`] 로 꺼내고, 문서의 이름 읽기는 [`name_value`] 가 한다.
use super::RawSpec;
use crate::{Environment, Evaluation, UserFunction, Validity, Value, evaluate_expr, matrix, value::{Work, error}};
use indexmap::IndexMap;
use pad_parse::{BinOp, Expr, Kind, Name, Piece, Source, UnOp, deps, parse};
use pad_units::UnitTable;
use serde_json::{Map, Value as Json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

pub type Spec = RawSpec;
/// 영역 값 안 Record 의 필드(칸 주소 또는 이름 → 값).
pub type Fields = IndexMap<String, Value>;
type Index = HashMap<(u32, u32), usize>;

pub const KEYS: &[&str] = &["cells", "names", "cols", "rows"];

/// 열 글자 수 상한 3(XFD = 16384 열)·행 1,048,576 — Excel 한도와 같게 `[AI 제안]`(xlsx 가져오기·내보내기와 맞물림).
pub const MAX_COL: u32 = 16_384;
pub const MAX_ROW: u32 = 1_048_576;
/// 칸 수·칸 글 길이 상한 `[AI 제안]` — 손상·악의 파일이 문서를 부풀리지 않게(include 의 저장값 상한과 같은 크기 감각).
pub const MAX_CELLS: usize = 100_000;
pub const MAX_TEXT_BYTES: usize = 4096;

/// 범위의 내부 이름을 여는 글자 `[AI 제안]`(수학용 산세리프 대문자 R, XID 시작 글자라 이름이 된다). 칸 식에 이 글자가 있으면 거절하므로 사용자 글로는 이 이름을 만들 수 없다.
pub const MARK: char = '\u{1D5B1}';

// shortcut: 영역이 더러워지면 시트 전체를 다시 계산한다(칸 단위 재사용 없음) — 큰 시트가 느리면 칸 지문 캐시로 올린다.
pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

/// 이 영역이 정의하는 이름 = `names` 의 키.
pub fn defines(spec: &Spec) -> Vec<String> {
    object(spec, "names").ok().flatten().map(|m| m.keys().cloned().collect()).unwrap_or_default()
}

/// 이 영역이 읽는 이름: 식이 읽는 이름 가운데 칸 주소·범위·시트 이름·단위가 아닌 것(처음 나온 순서·중복 없음, 함수 호출 포함).
pub fn reads(spec: &Spec, is_unit: &dyn Fn(&str) -> bool) -> Vec<String> {
    let names = named_ranges(spec);
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    for text in object(spec, "cells").ok().flatten().iter().flat_map(|m| m.values()).filter_map(Json::as_str) {
        let Some(Ok(expr)) = text.trim().strip_prefix('=').map(formula) else { continue };
        let d = deps(&Source::Fragment(expr), &|n: &Name| is_unit(&n.to_string()));
        for n in d.uses.iter().chain(&d.calls) {
            let text = n.to_string();
            if !inside(n, &names) && seen.insert(text.clone()) {
                out.push(text);
            }
        }
    }
    out
}

/// 열 글자(`A`·`AB`) → 1 부터 세는 열 번호. 대문자 1~3 글자, `MAX_COL` 이하.
pub fn parse_col(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 3 || !text.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let n = text.bytes().fold(0, |n, b| n * 26 + u32::from(b - b'A') + 1);
    (n <= MAX_COL).then_some(n)
}

/// 행 번호 글 → 행 번호(1 이상 `MAX_ROW` 이하, 앞 0 없음).
fn parse_row(text: &str) -> Option<u32> {
    let n: u32 = text.parse().ok()?;
    (!text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit()) && (1..=MAX_ROW).contains(&n)).then_some(n)
}

/// 칸 주소 `A1` → (열, 행).
pub fn parse_addr(addr: &str) -> Option<(u32, u32)> {
    let split = addr.find(|c: char| !c.is_ascii_uppercase())?;
    Some((parse_col(&addr[..split])?, parse_row(&addr[split..])?))
}

fn addr_text((col, row): (u32, u32)) -> String {
    let (mut letters, mut n) = (Vec::new(), col);
    while n > 0 {
        n -= 1;
        letters.push(char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    format!("{}{row}", letters.iter().rev().collect::<String>())
}

fn object(spec: &Spec, key: &str) -> Result<Option<Map<String, Json>>, String> {
    match spec.get(key).map(serde_json::from_str::<Json>) {
        None | Some(Ok(Json::Null)) => Ok(None),
        Some(Ok(Json::Object(m))) => Ok(Some(m)),
        _ => Err(format!("sheet '{key}' 는 객체여야 합니다")),
    }
}

/// 편집 경계의 검사: 키·네 값의 모양(주소·범위 글자·크기). 파일을 열 때는 부르지 않는다 — 더 새 판이 쓴 모양도 그대로 보존해야 한다.
pub fn check(spec: &Spec) -> Result<(), String> {
    spec.check(KEYS)?;
    fn text<'a>(k: &str, v: &'a Json) -> Result<&'a str, String> {
        v.as_str().filter(|s| s.len() <= MAX_TEXT_BYTES).ok_or_else(|| format!("sheet '{k}' 의 값은 {MAX_TEXT_BYTES} 바이트 이하 글이어야 합니다"))
    }
    if let Some(cells) = object(spec, "cells")? {
        if cells.len() > MAX_CELLS {
            return Err(format!("sheet 칸이 {MAX_CELLS}개를 넘습니다"));
        }
        for (addr, v) in &cells {
            parse_addr(addr).ok_or_else(|| format!("sheet 칸 주소 '{addr}' 를 읽을 수 없습니다"))?;
            text("cells", v)?;
        }
    }
    if let Some(names) = object(spec, "names")? {
        for (name, v) in &names {
            let range = text("names", v)?;
            let ok = !name.trim().is_empty() && range.split(':').count() <= 2 && range.split(':').all(|a| parse_addr(a).is_some());
            if !ok {
                return Err(format!("sheet 이름 '{name}' 의 범위 '{range}' 를 읽을 수 없습니다"));
            }
        }
    }
    for (key, valid) in [("cols", parse_col as fn(&str) -> Option<u32>), ("rows", parse_row)] {
        for (index, v) in object(spec, key)?.iter().flatten() {
            let size = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0);
            if valid(index).is_none() || size.is_none() {
                return Err(format!("sheet {key} '{index}' 의 크기가 올바르지 않습니다"));
            }
        }
    }
    Ok(())
}

// ---- 범위 ----

/// 칸 직사각형(열·행 모두 1 부터, 양 끝 포함). 범위 글 `B3:A1` 은 `A1:B3` 와 같다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    c1: u32,
    r1: u32,
    c2: u32,
    r2: u32,
}

impl Rect {
    fn area(self) -> u64 {
        u64::from(self.c2 - self.c1 + 1) * u64::from(self.r2 - self.r1 + 1)
    }

    fn contains(self, (c, r): (u32, u32)) -> bool {
        (self.c1..=self.c2).contains(&c) && (self.r1..=self.r2).contains(&r)
    }
}

/// `A1:B3`·`A1` 글 → 범위. `A1:B3:C4`·모르는 주소는 None.
fn parse_rect(text: &str) -> Option<Rect> {
    let (a, b) = text.split_once(':').unwrap_or((text, text));
    let ((c1, r1), (c2, r2)) = (parse_addr(a)?, parse_addr(b)?);
    Some(Rect { c1: c1.min(c2), r1: r1.min(r2), c2: c1.max(c2), r2: r1.max(r2) })
}

/// 범위의 내부 이름: `MARK` 로 여는 한 조각 이름 `<MARK>A1<MARK>B3`. 사용자가 쓴 식은 `MARK` 를 못 가지므로 사용자 이름과 겹치지 않는다.
fn rect_of_name(n: &Name) -> Option<Rect> {
    let [Piece { sub: false, text }] = n.0.as_slice() else { return None };
    let (a, b) = text.strip_prefix(MARK)?.split_once(MARK)?;
    parse_rect(&format!("{a}:{b}"))
}

/// 파싱 전 식 글에서 글 상수 밖의 `A1:B3`(양 끝이 칸 주소이고 앞뒤가 이름 글자가 아닌 것)를 내부 이름으로 바꾼다. 깨진 범위(`A1:`)는 그대로 남아 렉서 오류가 된다.
fn rewrite_ranges(text: &str) -> String {
    let cs: Vec<char> = text.chars().collect();
    let (mut out, mut i) = (String::with_capacity(text.len()), 0);
    while i < cs.len() {
        if cs[i] == '"' {
            // 글 상수는 그대로 건너뛴다(`\` 뒤 한 글자는 이스케이프).
            out.push('"');
            i += 1;
            while i < cs.len() {
                let c = cs[i];
                out.push(c);
                i += 1;
                if c == '\\' && i < cs.len() {
                    out.push(cs[i]);
                    i += 1;
                } else if c == '"' {
                    break;
                }
            }
            continue;
        }
        if cs[i].is_ascii_uppercase() && (i == 0 || !is_word(cs[i - 1])) && let Some((len, a, b)) = range_at(&cs[i..]) {
            out.push_str(&format!("{MARK}{a}{MARK}{b}"));
            i += len;
            continue;
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '′')
}

/// `cs` 맨 앞이 `주소:주소` 범위면 (글자 수, 앞 주소, 뒤 주소).
fn range_at(cs: &[char]) -> Option<(usize, String, String)> {
    let addr_end = |from: usize| {
        let letters = cs[from..].iter().take_while(|c| c.is_ascii_uppercase()).count();
        let digits = cs[from + letters..].iter().take_while(|c| c.is_ascii_digit()).count();
        (letters > 0 && digits > 0).then_some(from + letters + digits)
    };
    let first = addr_end(0)?;
    let last = (cs.get(first) == Some(&':')).then(|| addr_end(first + 1)).flatten()?;
    if cs.get(last).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
        return None;
    }
    let (a, b): (String, String) = (cs[..first].iter().collect(), cs[first + 1..last].iter().collect());
    parse_rect(&format!("{a}:{b}"))?;
    Some((last, a, b))
}

fn named_ranges(spec: &Spec) -> HashMap<String, Option<Rect>> {
    let names = object(spec, "names").ok().flatten().unwrap_or_default();
    names.into_iter().map(|(k, v)| (k, v.as_str().and_then(parse_rect))).collect()
}

/// 시트 안에서 풀리는 이름인가(범위·칸 주소·시트 이름) — 문서에서 읽지 않는다.
fn inside(n: &Name, names: &HashMap<String, Option<Rect>>) -> bool {
    rect_of_name(n).is_some() || cell_addr(n).is_some() || names.contains_key(&n.to_string())
}

fn cell_addr(n: &Name) -> Option<(u32, u32)> {
    match n.0.as_slice() {
        [Piece { sub: false, text }] => parse_addr(text),
        _ => None,
    }
}

// ---- 칸 읽기 ----

enum Cell {
    /// 값이 정해진 칸(글·숫자·단위 값, 또는 읽기 오류).
    Value(Value),
    Formula(Expr),
}

/// `=` 뒤 식 글 → 식 조각. 범위를 바꾼 뒤 파싱한다.
fn formula(text: &str) -> Result<Expr, Value> {
    if text.contains(MARK) {
        return Err(error("parse_error", "식에 예약된 글자가 들어 있습니다"));
    }
    match parse(&rewrite_ranges(text), Kind::Fragment) {
        Ok(Source::Fragment(expr)) => Ok(expr),
        Ok(Source::Statement(_)) => Err(error("parse_error", "칸에는 식 조각만 쓸 수 있습니다")),
        Err(e) => Err(error("parse_error", e.to_string())),
    }
}

/// 수(부호 하나)이거나 `수 × 단위 식`(맨 앞 잎이 수, 나머지 이름은 모두 단위, 단위 하나 이상)인가.
fn literal_shape(e: &Expr, units: &UnitTable) -> bool {
    fn walk(e: &Expr, units: &UnitTable, leaves: &mut Vec<bool>) -> bool {
        match e {
            Expr::Num(_) => {
                leaves.push(true);
                true
            }
            Expr::Ident(n) => {
                leaves.push(false);
                units.is_unit(n)
            }
            Expr::Paren(x) | Expr::Unary(UnOp::Neg | UnOp::Pos, x) => walk(x, units, leaves),
            Expr::Binary(BinOp::Mul(_) | BinOp::Div, a, b) => walk(a, units, leaves) && walk(b, units, leaves),
            Expr::Binary(BinOp::Pow, a, b) => walk(a, units, leaves) && super::table::number(b),
            _ => false,
        }
    }
    let mut leaves = Vec::new();
    super::table::number(e) || (walk(e, units, &mut leaves) && leaves.first() == Some(&true) && leaves.contains(&false))
}

/// 칸 글 하나 → 칸. 빈 칸은 None.
fn read_cell(text: &str, units: &UnitTable) -> Option<Cell> {
    if let Some(literal) = text.strip_prefix('\'') {
        return Some(Cell::Value(Value::Str(literal.into())));
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(body) = trimmed.strip_prefix('=') {
        return Some(formula(body).map_or_else(Cell::Value, Cell::Formula));
    }
    Some(Cell::Value(match parse(trimmed, Kind::Fragment) {
        Ok(Source::Fragment(e)) if literal_shape(&e, units) => evaluate_expr(&e, &(), units),
        _ => Value::Str(text.into()),
    }))
}

// ---- 평가 ----

/// 칸·이름 풀기. 시트 안의 이름(범위·칸 주소·시트 이름)을 가로채고 나머지는 둘러싼 환경(문서)에 맡긴다.
struct SheetEnv<'a> {
    base: &'a dyn Environment,
    index: &'a Index,
    values: &'a [Option<Value>],
    names: &'a HashMap<String, Option<Rect>>,
}

impl SheetEnv<'_> {
    fn cell(&self, pos: (u32, u32)) -> Value {
        match self.index.get(&pos) {
            None => error("empty_cell", format!("빈 칸입니다: {}", addr_text(pos))),
            Some(&i) => self.values[i].clone().unwrap_or_else(|| error("undefined_name", format!("아직 계산되지 않은 칸입니다: {}", addr_text(pos)))),
        }
    }

    /// 한 칸이면 그 값, 아니면 행 우선 행렬. 칸 수가 상한을 넘으면 값을 만들기 전에 오류, 빈 칸·오류 칸이 있으면 그 오류.
    fn rect(&self, r: Rect) -> Value {
        if r.area() > MAX_CELLS as u64 {
            return error("range_too_large", format!("범위가 {MAX_CELLS}칸을 넘습니다"));
        }
        if r.area() == 1 {
            return self.cell((r.c1, r.r1));
        }
        let items = (r.r1..=r.r2).flat_map(|row| (r.c1..=r.c2).map(move |col| (col, row))).map(|p| self.cell(p)).collect();
        matrix::literal(&Work::new(self), (r.r2 - r.r1 + 1) as usize, (r.c2 - r.c1 + 1) as usize, items)
    }
}

impl Environment for SheetEnv<'_> {
    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }
    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.base.selector()
    }
    fn symbolic(&self) -> Option<&dyn crate::SymbolicEngine> {
        self.base.symbolic()
    }
    fn userfunc(&self) -> Option<&dyn crate::UserFuncEngine> {
        self.base.userfunc()
    }
    fn code_allowed(&self) -> bool {
        self.base.code_allowed()
    }
    fn file(&self, kind: crate::files::FileKind, path: &str) -> Option<Arc<crate::files::LoadedFile>> {
        self.base.file(kind, path)
    }
    fn file_write(&self, kind: crate::files::FileKind, path: &str, data: crate::files::FileValue) -> Result<(), String> {
        self.base.file_write(kind, path, data)
    }
    fn host_call(&self, name: &str, args: &[Value]) -> Option<Value> {
        self.base.host_call(name, args)
    }
    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        self.base.function(name)
    }
    fn lookup(&self, n: &Name) -> Option<Value> {
        if let Some(r) = rect_of_name(n) {
            return Some(self.rect(r));
        }
        if let Some(pos) = cell_addr(n) {
            return Some(self.cell(pos));
        }
        match self.names.get(&n.to_string()) {
            Some(r) => Some(r.map_or_else(|| error("invalid_name", format!("이름 '{n}' 의 범위를 읽을 수 없습니다")), |r| self.rect(r))),
            None => self.base.lookup(n),
        }
    }
}

/// `r` 이 덮는 칸 가운데 있는 칸의 자리(칸 수가 적은 쪽을 훑는다 — 거대한 범위가 메모리·시간을 먹지 않는다).
fn cells_in(r: Rect, index: &Index, out: &mut Vec<usize>) {
    if r.area() > MAX_CELLS as u64 {
        return;
    }
    if r.area() as usize <= index.len() {
        out.extend((r.c1..=r.c2).flat_map(|c| (r.r1..=r.r2).map(move |row| (c, row))).filter_map(|p| index.get(&p)));
    } else {
        out.extend(index.iter().filter(|(p, _)| r.contains(**p)).map(|(_, i)| i));
    }
}

fn cancelled() -> Value {
    error("cancelled", "계산이 취소되었습니다")
}

fn run(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Value {
    let (cells, names) = match (object(spec, "cells"), object(spec, "names")) {
        (Ok(c), Ok(n)) => (c.unwrap_or_default(), n.unwrap_or_default()),
        (Err(e), _) | (_, Err(e)) => return error("invalid_sheet", e),
    };
    if cells.len() > MAX_CELLS {
        return error("invalid_sheet", format!("sheet 칸이 {MAX_CELLS}개를 넘습니다"));
    }
    // 칸 사전: 주소 → 칸 자리. 빈 칸은 사전에 없다(읽으면 empty_cell).
    let (mut slots, mut index): (Vec<(String, Cell)>, Index) = (Vec::new(), HashMap::new());
    for (addr, text) in cells {
        let Some(cell) = (match text.as_str() {
            Some(t) => read_cell(t, units),
            None => Some(Cell::Value(error("invalid_cell", "칸 글이 글이 아닙니다"))),
        }) else {
            continue;
        };
        match parse_addr(&addr) {
            Some(pos) => {
                index.insert(pos, slots.len());
                slots.push((addr, cell));
            }
            None => {
                let why = error("invalid_address", format!("칸 주소 '{addr}' 를 읽을 수 없습니다"));
                slots.push((addr, Cell::Value(why)));
            }
        }
    }
    let ranges = named_ranges(spec);
    // 칸 단위 그래프: waiting[i] = 아직 안 끝난 읽는 칸 수, dependents[j] = j 를 읽는 칸.
    let mut waiting = vec![0_usize; slots.len()];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); slots.len()];
    for (i, (_, cell)) in slots.iter().enumerate() {
        if env.cancelled() {
            return cancelled();
        }
        let Cell::Formula(expr) = cell else { continue };
        let d = deps(&Source::Fragment(expr.clone()), &|_| false);
        let mut needs = Vec::new();
        for n in d.uses.iter().chain(&d.calls) {
            if let Some(r) = rect_of_name(n) {
                cells_in(r, &index, &mut needs);
            } else if let Some(pos) = cell_addr(n) {
                needs.extend(index.get(&pos));
            } else if let Some(Some(r)) = ranges.get(&n.to_string()) {
                cells_in(*r, &index, &mut needs);
            }
        }
        needs.sort_unstable();
        needs.dedup();
        waiting[i] = needs.len();
        for j in needs {
            dependents[j].push(i);
        }
    }
    // 위상 순서 평가(반복). 끝내지 못한 칸 = 순환에 든 칸과 그 칸을 읽는 칸.
    let mut values: Vec<Option<Value>> = vec![None; slots.len()];
    let mut ready: Vec<usize> = (0..slots.len()).filter(|&i| waiting[i] == 0).collect();
    while let Some(i) = ready.pop() {
        if env.cancelled() {
            return cancelled();
        }
        values[i] = Some(match &slots[i].1 {
            Cell::Value(v) => v.clone(),
            Cell::Formula(expr) => evaluate_expr(expr, &SheetEnv { base: env, index: &index, values: &values, names: &ranges }, units),
        });
        for &k in &dependents[i] {
            waiting[k] -= 1;
            if waiting[k] == 0 {
                ready.push(k);
            }
        }
    }
    for (value, (addr, _)) in values.iter_mut().zip(&slots) {
        value.get_or_insert_with(|| error("cycle", format!("순환 참조 칸입니다: {addr}")));
    }
    let sheet = SheetEnv { base: env, index: &index, values: &values, names: &ranges };
    let named = names.keys().map(|k| (k.clone(), ranges.get(k).copied().flatten().map_or_else(|| error("invalid_name", format!("이름 '{k}' 의 범위를 읽을 수 없습니다")), |r| sheet.rect(r)))).collect();
    let by_addr = slots.iter().zip(&values).map(|((addr, _), v)| (addr.clone(), v.clone().unwrap_or_else(cancelled))).collect();
    let record = |fields: Fields| Value::Record { fields, validity: Validity::Complete };
    record(IndexMap::from([("cells".to_owned(), record(by_addr)), ("names".to_owned(), record(named))]))
}

/// 시트 영역 평가: 영역 값은 [`results`] 가 꺼내는 Record.
pub fn evaluate(spec: &Spec, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    run(spec, env, units).into()
}

/// 영역 값에서 (칸별 값, 이름별 값). 영역이 오류거나 시트 값이 아니면 None.
pub fn results(value: &Value) -> Option<(&Fields, &Fields)> {
    let Value::Record { fields, .. } = value else { return None };
    match (fields.get("cells"), fields.get("names")) {
        (Some(Value::Record { fields: cells, .. }), Some(Value::Record { fields: names, .. })) => Some((cells, names)),
        _ => None,
    }
}

/// 문서의 다른 영역이 시트가 정의한 이름 `name` 을 읽을 때 받는 값. 영역 값이 오류면 그 오류.
pub fn name_value(value: &Value, name: &str) -> Value {
    match results(value) {
        Some((_, names)) => names.get(name).cloned().unwrap_or_else(|| error("undefined_name", format!("시트가 정의하지 않은 이름: {name}"))),
        None => value.clone(),
    }
}

// ---- 편집(W9-1 SH3): 참조 조정·정렬·채우기·잘라 붙이기 ----
// 화면은 `transform` 을 불러 새 spec 을 받아 `kind` op 하나로 저장한다(되돌리기 한 번). 칸 참조는 모두 상대 참조다(`$` 고정 문법 없음 — 문법 확장은 뒤 갈래).

/// 식 안 참조 하나: 칸 또는 범위.
#[derive(Clone, Copy)]
enum Ref {
    Cell((u32, u32)),
    Span(Rect),
}

type Cells = BTreeMap<(u32, u32), String>;

/// 식 글(`=` 뒤)의 칸·범위 참조를 `f` 로 바꾼다(None = 그대로). 참조는 렉서의 이름 토큰 하나가 통째로 칸 주소이거나 범위일 때만 —
/// 글 상수·`x_{A1}` 같은 이름 조각·호출 자리 `LOG10 (…)`·필드 이름은 참조가 아니다. 렉서가 못 읽는 글(오류 칸)은 그대로 둔다.
fn map_refs(text: &str, f: &mut dyn FnMut(Ref) -> Result<Option<Ref>, String>) -> Result<String, String> {
    if text.contains(MARK) {
        return Ok(text.to_owned());
    }
    // 범위는 칸 읽기와 같은 길로 한 이름 토큰(`MARK` 꼴)이 된 글에서 찾고, 안 바뀐 범위는 마지막에 원래 글(`A1:B3`)로 되돌린다.
    let marked = rewrite_ranges(text);
    let Ok(names) = pad_parse::variable_names(&marked) else { return Ok(text.to_owned()) };
    let (mut out, mut at) = (String::with_capacity(marked.len()), 0);
    for (name, (from, to)) in names {
        let r = match (rect_of_name(&name), cell_addr(&name)) {
            (Some(s), _) => Ref::Span(s),
            (None, Some(p)) => Ref::Cell(p),
            _ => continue,
        };
        let new = match f(r)? {
            None => continue,
            Some(Ref::Cell(p)) => addr_text(p),
            Some(Ref::Span(s)) => format!("{}:{}", addr_text((s.c1, s.r1)), addr_text((s.c2, s.r2))),
        };
        out.push_str(&marked[at..from]);
        out.push_str(&new);
        at = to;
    }
    out.push_str(&marked[at..]);
    // 남은 `MARK` 는 `MARK 앞주소 MARK 뒤주소` 쌍이다: 여는 것은 지우고 닫는 것은 `:` 로.
    let mut closing = false;
    Ok(out
        .chars()
        .filter_map(|c| {
            if c != MARK {
                return Some(c);
            }
            closing = !closing;
            (!closing).then_some(':')
        })
        .collect())
}

/// 칸 글이 식(`=` 로 시작)이면 그 안의 참조를 `f` 로 바꾼다. 식이 아니면 그대로.
fn rewrite_formula(text: &str, f: &mut dyn FnMut(Ref) -> Result<Option<Ref>, String>) -> Result<String, String> {
    let body = text.trim_start();
    let Some(expr) = body.strip_prefix('=') else { return Ok(text.to_owned()) };
    Ok(format!("{}={}", &text[..text.len() - body.len()], map_refs(expr, f)?))
}

fn shift_pos((c, r): (u32, u32), dc: i64, dr: i64) -> Result<(u32, u32), String> {
    let at = |n: u32, d: i64, max: u32| u32::try_from(i64::from(n) + d).ok().filter(|x| (1..=max).contains(x));
    match (at(c, dc, MAX_COL), at(r, dr, MAX_ROW)) {
        (Some(c), Some(r)) => Ok((c, r)),
        _ => Err(format!("참조 {} 가 시트 밖으로 나갑니다", addr_text((c, r)))),
    }
}

fn shift_ref(r: Ref, dc: i64, dr: i64) -> Result<Ref, String> {
    Ok(match r {
        Ref::Cell(p) => Ref::Cell(shift_pos(p, dc, dr)?),
        Ref::Span(s) => {
            let ((c1, r1), (c2, r2)) = (shift_pos((s.c1, s.r1), dc, dr)?, shift_pos((s.c2, s.r2), dc, dr)?);
            Ref::Span(Rect { c1, r1, c2, r2 })
        }
    })
}

/// 식 칸을 (`dc`, `dr`) 칸 옮겨 붙일 때의 식 글: 모든 칸·범위 참조가 같이 옮겨 간다. 식이 아닌 글은 그대로, 시트 밖으로 나가면 오류.
pub fn shift_formula(text: &str, dc: i64, dr: i64) -> Result<String, String> {
    rewrite_formula(text, &mut |r| shift_ref(r, dc, dr).map(Some))
}

/// `src` 안을 가리키는 참조만 (`dc`, `dr`) 옮긴다(범위는 양 끝이 모두 `src` 안일 때만) — 정렬·잘라 붙이기가 쓴다.
fn follow(r: Ref, src: Rect, dc: i64, dr: i64) -> Result<Option<Ref>, String> {
    let inside = match r {
        Ref::Cell(p) => src.contains(p),
        Ref::Span(s) => src.contains((s.c1, s.r1)) && src.contains((s.c2, s.r2)),
    };
    if inside { shift_ref(r, dc, dr).map(Some) } else { Ok(None) }
}

fn read_cells(spec: &Json) -> Result<Cells, String> {
    let Some(cells) = spec.get("cells").filter(|c| !c.is_null()) else { return Ok(Cells::new()) };
    let cells = cells.as_object().ok_or("sheet 'cells' 는 객체여야 합니다")?;
    cells
        .iter()
        .map(|(a, v)| Ok((parse_addr(a).ok_or_else(|| format!("sheet 칸 주소 '{a}' 를 읽을 수 없습니다"))?, v.as_str().ok_or("칸 글이 글이 아닙니다")?.to_owned())))
        .collect()
}

/// 범위 글(`A1:B3`·`A1`) → 범위. 칸 수가 `MAX_CELLS` 를 넘으면 오류(정렬·채우기가 거대한 범위를 훑지 않게).
fn arg_rect(args: &Json, key: &str) -> Result<Rect, String> {
    let r = args.get(key).and_then(Json::as_str).and_then(parse_rect).ok_or_else(|| format!("'{key}' 범위를 읽을 수 없습니다"))?;
    if r.area() > MAX_CELLS as u64 {
        return Err(format!("범위가 {MAX_CELLS}칸을 넘습니다"));
    }
    Ok(r)
}

/// 정렬 키: 수(앞의 수 부분) → 글 → 빈 칸 순. 빈 칸은 내림차순에서도 맨 뒤.
fn sort_key(text: &str) -> (u8, f64, String) {
    let t = text.trim();
    let number = t.split_whitespace().next().and_then(|w| w.parse::<f64>().ok()).filter(|x| x.is_finite());
    match (t.is_empty(), number) {
        (true, _) => (2, 0.0, String::new()),
        (_, Some(x)) => (0, x, String::new()),
        _ => (1, 0.0, t.to_lowercase()),
    }
}

fn sort_rows(rect: Rect, cells: &Cells, args: &Json) -> Result<Cells, String> {
    let key_col = args.get("key").and_then(Json::as_str).and_then(parse_col).filter(|c| (rect.c1..=rect.c2).contains(c)).ok_or("정렬 기준 열이 범위 안에 없습니다")?;
    let desc = args.get("desc").and_then(Json::as_bool).unwrap_or(false);
    let n = (rect.r2 - rect.r1 + 1) as usize;
    // 키 글: 화면이 보이는 값(`keys`)을 주면 그것으로, 없으면 칸 입력 글로 비교한다.
    let keys: Vec<String> = match args.get("keys") {
        Some(Json::Array(a)) if a.len() == n => a.iter().map(|k| k.as_str().unwrap_or("").to_owned()).collect(),
        Some(Json::Null) | None => (rect.r1..=rect.r2).map(|r| cells.get(&(key_col, r)).cloned().unwrap_or_default()).collect(),
        _ => return Err("정렬 키 수가 범위의 행 수와 다릅니다".into()),
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let (ka, kb) = (sort_key(&keys[a]), sort_key(&keys[b]));
        let cmp = ka.0.cmp(&kb.0).then_with(|| ka.1.total_cmp(&kb.1)).then_with(|| ka.2.cmp(&kb.2));
        if desc && ka.0 < 2 && kb.0 < 2 { cmp.reverse() } else { cmp }
    });
    let mut out: Cells = cells.iter().filter(|(p, _)| !rect.contains(**p)).map(|(p, t)| (*p, t.clone())).collect();
    for (new, &old) in order.iter().enumerate() {
        let delta = i64::try_from(new).map_err(|e| e.to_string())? - i64::try_from(old).map_err(|e| e.to_string())?;
        for c in rect.c1..=rect.c2 {
            if let Some(text) = cells.get(&(c, rect.r1 + old as u32)) {
                let text = rewrite_formula(text, &mut |r| follow(r, rect, 0, delta))?;
                out.insert((c, rect.r1 + new as u32), text);
            }
        }
    }
    Ok(out)
}

fn fill(rect: Rect, cells: &Cells, down: bool) -> Result<Cells, String> {
    let span = if down { rect.r2 - rect.r1 } else { rect.c2 - rect.c1 };
    if span == 0 {
        return Err("채울 칸이 없습니다 — 첫 행(열) 아래(오른쪽)까지 범위를 고르세요".into());
    }
    let mut out = cells.clone();
    for k in 1..=span {
        let k = i64::from(k);
        let (dc, dr) = if down { (0, k) } else { (k, 0) };
        for line in if down { rect.c1..=rect.c2 } else { rect.r1..=rect.r2 } {
            let (from, to) = if down { ((line, rect.r1), (line, rect.r1 + k as u32)) } else { ((rect.c1, line), (rect.c1 + k as u32, line)) };
            match cells.get(&from) {
                Some(text) => out.insert(to, shift_formula(text, dc, dr)?),
                None => out.remove(&to),
            };
        }
    }
    Ok(out)
}

/// 잘라 붙이기: `rect` 의 칸을 왼쪽 위가 `to` 가 되게 옮기고(옮긴 자리의 옛 칸은 비운다), 시트의 모든 식이 옮긴 칸을 가리키던 참조를 따라가게 한다.
/// 옮긴 곳에 있던 칸은 덮어쓰며 그 칸을 가리키던 참조는 손대지 않는다(엑셀은 `#REF!`) `[AI 제안]`.
fn cut_paste(rect: Rect, cells: &Cells, to: (u32, u32), names: Option<&Map<String, Json>>) -> Result<(Cells, Option<Map<String, Json>>), String> {
    let (dc, dr) = (i64::from(to.0) - i64::from(rect.c1), i64::from(to.1) - i64::from(rect.r1));
    let end = shift_pos((rect.c2, rect.r2), dc, dr).map_err(|_| "붙여넣을 곳이 시트 밖으로 나갑니다".to_owned())?;
    let dest = Rect { c1: to.0, r1: to.1, c2: end.0, r2: end.1 };
    let mut moved = Cells::new();
    let mut out = Cells::new();
    for (&p, text) in cells {
        if rect.contains(p) {
            moved.insert(shift_pos(p, dc, dr)?, text.clone());
        } else if !dest.contains(p) {
            out.insert(p, text.clone());
        }
    }
    out.extend(moved);
    for text in out.values_mut() {
        *text = rewrite_formula(text, &mut |r| follow(r, rect, dc, dr))?;
    }
    let names = names
        .map(|m| {
            m.iter()
                .map(|(k, v)| {
                    let Some(range) = v.as_str().and_then(parse_rect) else { return Ok((k.clone(), v.clone())) };
                    let text = v.as_str().unwrap_or_default();
                    let ref0 = if text.contains(':') { Ref::Span(range) } else { Ref::Cell((range.c1, range.r1)) };
                    let new = match follow(ref0, rect, dc, dr)? {
                        Some(Ref::Cell(p)) => addr_text(p),
                        Some(Ref::Span(s)) => format!("{}:{}", addr_text((s.c1, s.r1)), addr_text((s.c2, s.r2))),
                        None => text.to_owned(),
                    };
                    Ok((k.clone(), Json::String(new)))
                })
                .collect::<Result<Map<_, _>, String>>()
        })
        .transpose()?;
    Ok((out, names))
}

/// 화면의 편집 명령 한 번(`doc_kind("sheet", "transform", args)`): `args = {spec, action, range, …}` → `{spec}` 새 시트 본문.
/// 문서는 읽지 않고 받은 spec 만 바꾼다(화면의 spec 이 정본 — 입력 중 대기열이 비워진 뒤 부른다).
/// - `sort`: `range` 의 행을 `key`(열 글자)의 값으로 정렬(`desc`, 화면이 보이는 값 `keys[]` 를 줄 수 있다). 옮긴 식 칸은 범위 안을 가리키는 참조만 옮긴 만큼 조정, 범위 밖은 그대로.
/// - `fill_down`·`fill_right`: `range` 의 첫 행(열)을 나머지로 채운다, 식은 상대 참조 조정.
/// - `move`: `range` 를 `to` 주소로 잘라 붙이기.
pub fn transform(args: &Json) -> Result<Json, String> {
    let spec = args.get("spec").and_then(Json::as_object).ok_or("args.spec 이 객체가 아닙니다")?;
    let spec_json = Json::Object(spec.clone());
    let cells = read_cells(&spec_json)?;
    let rect = arg_rect(args, "range")?;
    let mut names = spec.get("names").filter(|n| !n.is_null()).map(|n| n.as_object().cloned().ok_or("sheet 'names' 는 객체여야 합니다")).transpose()?;
    let next = match args.get("action").and_then(Json::as_str) {
        Some("sort") => sort_rows(rect, &cells, args)?,
        Some("fill_down") => fill(rect, &cells, true)?,
        Some("fill_right") => fill(rect, &cells, false)?,
        Some("move") => {
            let to = args.get("to").and_then(Json::as_str).and_then(parse_addr).ok_or("'to' 주소를 읽을 수 없습니다")?;
            let (cells, moved_names) = cut_paste(rect, &cells, to, names.as_ref())?;
            names = moved_names;
            cells
        }
        other => return Err(format!("모르는 시트 편집 '{}'", other.unwrap_or(""))),
    };
    let mut out = spec.clone();
    out.insert("cells".into(), Json::Object(next.iter().map(|(p, t)| (addr_text(*p), Json::String(t.clone()))).collect()));
    if let Some(n) = names {
        out.insert("names".into(), Json::Object(n));
    }
    let raw = Spec { fields: out.iter().map(|(k, v)| (k.clone(), v.to_string())).collect() };
    check(&raw)?;
    Ok(serde_json::json!({ "spec": out }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(fields: &[(&str, &str)]) -> Spec {
        Spec { fields: fields.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect() }
    }

    #[test]
    fn regression_addresses_and_ranges() {
        assert_eq!(parse_addr("A1"), Some((1, 1)));
        assert_eq!(parse_addr("AB12"), Some((28, 12)));
        assert_eq!(parse_addr("XFD1048576"), Some((16_384, 1_048_576)));
        let ok = spec(&[("cells", r#"{"A1":"=B1*2","B1":"3 m"}"#), ("names", r#"{"L":"A1:B3","k":"B1"}"#), ("cols", r#"{"A":80}"#), ("rows", r#"{"1":24.5}"#)]);
        assert_eq!(check(&ok), Ok(()));
        assert_eq!(check(&Spec::default()), Ok(()));
    }

    #[test]
    fn edge_bad_shapes_are_rejected() {
        for a in ["", "A", "1", "A0", "A01", "a1", "XFE1", "ABCD1", "A1048577", "A1B", "$A$1", "A-1"] {
            assert_eq!(parse_addr(a), None, "{a}");
        }
        for bad in [
            ("cells", r#"[]"#), ("cells", r#"{"A0":"x"}"#), ("cells", r#"{"A1":5}"#), ("names", r#"{"L":"A1:B3:C4"}"#), ("names", r#"{"":"A1"}"#), ("names", r#"{"L":"x"}"#),
            ("cols", r#"{"1":80}"#), ("cols", r#"{"A":-1}"#), ("rows", r#"{"A":24}"#), ("rows", r#"{"1":"w"}"#), ("zz", "1"),
        ] {
            assert!(check(&spec(&[bad])).is_err(), "{bad:?}");
        }
        let long = format!(r#"{{"A1":"{}"}}"#, "x".repeat(MAX_TEXT_BYTES + 1));
        assert!(check(&spec(&[("cells", &long)])).is_err());
    }

    #[test]
    fn edge_range_rewrite_skips_strings_and_names() {
        let r = |a: &str, b: &str| format!("{MARK}{a}{MARK}{b}");
        assert_eq!(rewrite_ranges("A1:B3"), r("A1", "B3"));
        assert_eq!(rewrite_ranges("f(A1:B3, \"A1:B2\")"), format!("f({}, \"A1:B2\")", r("A1", "B3")));
        assert_eq!(rewrite_ranges(r#""a\"A1:B2""#), r#""a\"A1:B2""#);
        for same in ["A1:", "xA1:B2", "A1:B2x", "AAAA1:B2", "A1:b2", "A1_2:B2"] {
            assert_eq!(rewrite_ranges(same), same, "{same}");
        }
    }
}
