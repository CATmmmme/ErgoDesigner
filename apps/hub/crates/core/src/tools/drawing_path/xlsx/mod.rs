//! 엑셀(.xlsx) 좁은 고쳐 쓰기 — 서식·수식·다른 시트를 그대로 둔 채 칸 값·하이퍼링크·메모·행/열 끼우기만 고친다.
//!
//! 원본(파이썬 판)은 openpyxl 의 `load_workbook` → 고침 → `wb.save` 였다(core/drawing_path.py `process`·`distribute`).
//! Rust 에는 같은 일을 하는 성숙한 크레이트가 없어(umya-spreadsheet 는 베타이고 읽고 쓸 때 서식을 잃으며 끼울 때
//! 수식·병합까지 고친다 — 원본과 달라진다) xlsx 의 zip 안 XML 을 **직접 좁게** 고친다. 고치는 곳은 아래뿐이고 나머지
//! 파일·요소는 한 글자도 바꾸지 않는다.
//!
//! openpyxl 과 같게 둔 동작(docs/tools/drawing_path.md 의 '엑셀 고쳐 쓰기' 절 참고):
//! - 열·행 끼우기는 **칸(값·서식·메모·하이퍼링크)만** 민다 — 열 너비·행 높이·병합·수식 글자·조건부 서식·검증은 그대로(원본이 그랬다).
//! - 공유 수식은 칸마다 풀어 쓴다(`formula::translate`).
//! - 메모는 openpyxl 처럼 메모 부분(comments·VML)을 새로 쓴다(글자만 남고 크기는 기본값).
//! - 수식 칸의 저장된 결과값은 그대로 두되 `fullCalcOnLoad` 를 켜 열 때 다시 계산하게 하고 `calcChain` 은 지운다.
//! - 새 글자 칸은 `inlineStr` 로 쓴다(openpyxl 3.1 이 이 환경에서 쓴 방식과 같다).
//!
//! 원본과 다른 점(더 많이 보존하는 쪽): 서식 외 요소(그림·차트·표·확장 목록 등)를 지우지 않고, 저장은 임시 파일 → 바꿔치기.
//! 지원하지 않는 구조(이름공간 접두어가 붙은 시트 XML 등)는 **고치지 않고 오류**로 돌려준다 — 조용히 망가뜨리지 않는다.

pub mod formula;
pub mod xml;

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Write};
use std::path::Path;

use xml::{escape, local, parse, unescape, Doc, El, XNode};

pub type Res<T> = Result<T, String>;

const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL_HYPERLINK: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
const REL_COMMENTS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
const REL_VML: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/vmlDrawing";
const REL_CALCCHAIN: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/calcChain";
const CT_COMMENTS: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml";
const CT_VML: &str = "application/vnd.openxmlformats-officedocument.vmlDrawing";

// ---------------------------------------------------------------------------
// 칸 값 (파이썬 openpyxl 의 `cell.value` 에 해당)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone)]
pub enum Val {
    Str(String),
    /// (파이썬 `str(값)` 과 같은 글자, 크기 비교용 수)
    Num(String, f64),
    Bool(bool),
    /// `=` 로 시작하는 수식 글자
    Formula(String),
    Err(String),
}

impl PartialEq for Val {
    fn eq(&self, o: &Val) -> bool {
        match (self, o) {
            (Val::Str(a), Val::Str(b)) | (Val::Formula(a), Val::Formula(b)) | (Val::Err(a), Val::Err(b)) => a == b,
            (Val::Num(_, a), Val::Num(_, b)) => a == b,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            // 파이썬은 True == 1
            (Val::Bool(a), Val::Num(_, b)) | (Val::Num(_, b), Val::Bool(a)) => (*a as i32 as f64) == *b,
            _ => false,
        }
    }
}

impl Val {
    /// 파이썬 `str(값)`
    pub fn py_str(&self) -> String {
        match self {
            Val::Str(s) | Val::Formula(s) | Val::Err(s) => s.clone(),
            Val::Num(s, _) => s.clone(),
            Val::Bool(b) => if *b { "True" } else { "False" }.to_string(),
        }
    }

    /// 파이썬 참/거짓(`if cell.value`) — 0·빈 글자·False 는 거짓
    pub fn truthy(&self) -> bool {
        match self {
            Val::Str(s) | Val::Err(s) => !s.is_empty(),
            Val::Formula(s) => !s.is_empty(),
            Val::Num(_, f) => *f != 0.0,
            Val::Bool(b) => *b,
        }
    }
}

/// `if v and header in str(v)` 같은 자리에 쓰는 도우미
pub fn truthy(v: &Option<Val>) -> bool {
    v.as_ref().map(|v| v.truthy()).unwrap_or(false)
}

/// 파이썬 `repr(float)` 과 같은 글자
pub fn py_float_str(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.into();
    }
    if f == 0.0 {
        return if f.is_sign_negative() { "-0.0" } else { "0.0" }.into();
    }
    let e = format!("{:e}", f); // 최단 왕복 표현: 1.2345e-5
    let (mant, exp) = e.split_once('e').unwrap_or((&e, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let neg = mant.starts_with('-');
    let digits: String = mant.chars().filter(|c| c.is_ascii_digit()).collect();
    let sign = if neg { "-" } else { "" };
    if (-4..16).contains(&exp) {
        if exp >= 0 {
            let e = exp as usize;
            if digits.len() <= e + 1 {
                format!("{sign}{}{}.0", digits, "0".repeat(e + 1 - digits.len()))
            } else {
                format!("{sign}{}.{}", &digits[..=e], &digits[e + 1..])
            }
        } else {
            format!("{sign}0.{}{}", "0".repeat((-exp - 1) as usize), digits)
        }
    } else {
        let m = if digits.len() > 1 { format!("{}.{}", &digits[..1], &digits[1..]) } else { digits };
        format!("{sign}{m}e{}{:02}", if exp < 0 { "-" } else { "+" }, exp.abs())
    }
}

// ---------------------------------------------------------------------------
// 칸 좌표
// ---------------------------------------------------------------------------
/// `K12` → (행 12, 열 11)
pub fn parse_coord(s: &str) -> Option<(u32, u32)> {
    let letters: String = s.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits = &s[letters.len()..];
    if letters.is_empty() || digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let col = col_index(&letters)?;
    let row: u32 = digits.parse().ok()?;
    if row == 0 {
        return None;
    }
    Some((row, col))
}

pub fn col_index(letters: &str) -> Option<u32> {
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let mut n = 0u32;
    for c in letters.chars() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        n = n * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
    }
    (1..=16384).contains(&n).then_some(n)
}

pub fn col_letter(n: u32) -> String {
    formula::num_to_col(n)
}

pub fn coord(row: u32, col: u32) -> String {
    format!("{}{}", col_letter(col), row)
}

// ---------------------------------------------------------------------------
// 하이퍼링크·메모
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hyperlink {
    /// 바깥 대상(경로·주소). 문서 안 이동은 `location`
    pub target: Option<String>,
    pub location: Option<String>,
    pub tooltip: Option<String>,
    pub display: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub text: String,
    pub author: String,
}

#[derive(Debug, Clone)]
struct Rel {
    id: String,
    typ: String,
    target: String,
    external: bool,
}

fn parse_rels(doc: &Doc) -> Vec<Rel> {
    doc.root
        .children("Relationship")
        .map(|r| Rel {
            id: r.attr("Id").unwrap_or_default(),
            typ: r.attr("Type").unwrap_or_default(),
            target: r.attr("Target").unwrap_or_default(),
            external: r.attr("TargetMode").as_deref() == Some("External"),
        })
        .collect()
}

fn write_rels(rels: &[Rel]) -> String {
    let mut root = El::new("Relationships").with_attr("xmlns", NS_PKG_REL);
    for r in rels {
        let mut e = El::new("Relationship");
        e.set_attr("Type", &r.typ);
        e.set_attr("Target", &r.target);
        if r.external {
            e.set_attr("TargetMode", "External");
        }
        e.set_attr("Id", &r.id);
        root.push(e);
    }
    let d = Doc { prolog: "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n".into(), root, epilog: String::new() };
    d.to_string()
}

/// `base`(부품 경로)의 폴더를 기준으로 `target` 을 패키지 안 절대 경로(앞 `/` 없음)로
fn resolve(base: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_string();
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    for seg in target.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn rels_path(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((d, f)) => format!("{d}/_rels/{f}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

// ---------------------------------------------------------------------------
// 칸
// ---------------------------------------------------------------------------
/// 시트의 칸 하나 — `<c>` 요소에서 좌표(`r`)만 뺀 것. 값·수식·서식 번호(`s`)는 요소 안에 그대로 있다.
#[derive(Debug, Clone, Default)]
pub struct Cell {
    el: El,
}

impl Cell {
    fn new() -> Cell {
        Cell { el: El::new("c") }
    }

    pub fn style(&self) -> Option<String> {
        self.el.attr("s")
    }

    pub fn has_style(&self) -> bool {
        self.el.attr("s").is_some_and(|s| s != "0")
    }

    pub fn set_style(&mut self, s: Option<&str>) {
        match s {
            Some(s) => self.el.set_attr("s", s),
            None => self.el.remove_attr("s"),
        }
    }

    fn is_blank(&self) -> bool {
        self.el.kids.iter().all(|k| matches!(k, XNode::Text(t) if t.trim().is_empty()))
    }

    fn clear_value(&mut self) {
        self.el.kids.clear();
        self.el.remove_attr("t");
    }

    fn set_text(&mut self, text: &str) {
        self.el.kids.clear();
        if let Some(f) = text.strip_prefix('=').filter(|f| !f.is_empty()) {
            self.el.remove_attr("t");
            let mut fe = El::new("f");
            fe.set_text(f);
            self.el.push(fe);
            self.el.push(El::new("v"));
            return;
        }
        self.el.set_attr("t", "inlineStr");
        let mut t = El::new("t");
        if text.starts_with(char::is_whitespace) || text.ends_with(char::is_whitespace) || text.contains('\n') {
            t.set_attr("xml:space", "preserve");
        }
        t.set_text(text);
        let mut is = El::new("is");
        is.push(t);
        self.el.push(is);
    }

    fn value(&self, sst: &[String]) -> Option<Val> {
        if let Some(f) = self.el.child("f") {
            let text = f.text();
            // 공유 수식 자식은 풀어 쓴 뒤라 여기 오지 않는다. 빈 `<f/>` 는 값 없음으로 본다.
            if text.is_empty() {
                return None;
            }
            return Some(Val::Formula(format!("={text}")));
        }
        let t = self.el.attr("t").unwrap_or_default();
        if t == "inlineStr" {
            return Some(Val::Str(self.el.child("is").map(rich_text).unwrap_or_default()));
        }
        let v = self.el.child("v")?.text();
        match t.as_str() {
            "s" => sst.get(v.trim().parse::<usize>().ok()?).map(|s| Val::Str(s.clone())),
            "str" => Some(Val::Str(v)),
            "b" => Some(Val::Bool(v.trim() == "1")),
            "e" => Some(Val::Err(v)),
            "d" => Some(Val::Str(v)),
            _ => {
                let s = v.trim();
                if s.is_empty() {
                    return None;
                }
                // openpyxl `_cast_number`: 점·E 가 있으면 float, 아니면 int
                if s.contains(['.', 'E', 'e']) {
                    let f: f64 = s.parse().ok()?;
                    Some(Val::Num(py_float_str(f), f))
                } else {
                    let f: f64 = s.parse().ok()?;
                    let text = s.strip_prefix('+').unwrap_or(s).to_string();
                    Some(Val::Num(text, f))
                }
            }
        }
    }
}

/// `<si>`·`<is>` 의 글자 — 서식 있는 글은 조각을 이어 붙이고 발음 표기(`rPh`)는 뺀다
fn rich_text(si: &El) -> String {
    let mut o = String::new();
    for k in &si.kids {
        if let XNode::El(e) = k {
            if e.is("t") {
                o.push_str(&e.text());
            } else if e.is("r") {
                if let Some(t) = e.child("t") {
                    o.push_str(&t.text());
                }
            }
        }
    }
    o
}

// ---------------------------------------------------------------------------
// 시트
// ---------------------------------------------------------------------------
pub struct Sheet {
    path: String,
    /// 시트 XML 뿌리 — `sheetData`·`hyperlinks` 는 비워 두고 저장할 때 다시 채운다
    doc: Doc,
    sheet_data_pos: usize,
    row_attrs: BTreeMap<u32, Vec<(String, String)>>,
    cells: BTreeMap<(u32, u32), Cell>,
    hyperlinks: BTreeMap<(u32, u32), Hyperlink>,
    comments: BTreeMap<(u32, u32), Comment>,
    comments_loaded_nonempty: bool,
    rels: Vec<Rel>,
    max_col: u32,
    sheet_no: usize,
}

impl Sheet {
    pub fn max_row(&self) -> u32 {
        self.cells.keys().next_back().map(|k| k.0).unwrap_or(1).max(1)
    }

    pub fn max_column(&self) -> u32 {
        self.max_col.max(1)
    }

    fn recompute_max_col(&mut self) {
        self.max_col = self.cells.keys().map(|k| k.1).max().unwrap_or(1);
    }

    /// 읽기 — 칸이 없으면 None(openpyxl 은 칸을 만들지만 쓰이지 않으므로 같다)
    pub fn value(&self, wb: &Xlsx, row: u32, col: u32) -> Option<Val> {
        self.cells.get(&(row, col)).and_then(|c| c.value(&wb.sst))
    }

    pub fn comment(&self, row: u32, col: u32) -> Option<&Comment> {
        self.comments.get(&(row, col))
    }

    pub fn hyperlink(&self, row: u32, col: u32) -> Option<&Hyperlink> {
        self.hyperlinks.get(&(row, col))
    }

    fn cell_mut(&mut self, row: u32, col: u32) -> &mut Cell {
        if col > self.max_col {
            self.max_col = col;
        }
        #[allow(clippy::unwrap_or_default)] // Cell::default 는 요소 이름이 비어 있어 쓸 수 없다
        self.cells.entry((row, col)).or_insert_with(Cell::new)
    }

    /// 글자를 쓴다(None 이면 값을 지운다 — 서식은 둔다). openpyxl `cell.value = …`
    pub fn set_value(&mut self, row: u32, col: u32, v: Option<&str>) {
        match v {
            Some(t) => self.cell_mut(row, col).set_text(t),
            None => {
                if let Some(c) = self.cells.get_mut(&(row, col)) {
                    c.clear_value();
                }
            }
        }
    }

    /// 머리글 칸처럼 `ws.cell(row, col, value=…)` — 이 칸 값이 거짓이 아닐 때만 쓰지는 않는다(호출부가 판단)
    pub fn set_hyperlink(&mut self, row: u32, col: u32, target: Option<&str>) {
        match target {
            Some(t) => {
                // openpyxl: 칸이 비었으면 값도 같이 채운다
                if self.cells.get(&(row, col)).map(|c| c.is_blank()).unwrap_or(true) {
                    self.cell_mut(row, col).set_text(t);
                }
                self.hyperlinks.insert((row, col), Hyperlink { target: Some(t.to_string()), ..Default::default() });
            }
            None => {
                self.hyperlinks.remove(&(row, col));
            }
        }
    }

    pub fn set_comment(&mut self, row: u32, col: u32, c: Option<Comment>) {
        match c {
            Some(c) => {
                self.cell_mut(row, col);
                self.comments.insert((row, col), c);
            }
            None => {
                self.comments.remove(&(row, col));
            }
        }
    }

    /// 칸 서식을 이름 붙은 스타일 "Hyperlink" 로(openpyxl `cell.style = "Hyperlink"` — 칸의 기존 서식은 대체된다)
    pub fn set_style_hyperlink(&mut self, wb: &mut Xlsx, row: u32, col: u32) {
        let id = wb.hyperlink_xf();
        self.cell_mut(row, col).set_style(Some(&id.to_string()));
    }

    /// 열 끼우기 — 칸(값·서식·메모·링크)만 오른쪽으로 민다. 열 너비·병합·수식 글자는 그대로(openpyxl `insert_cols`).
    pub fn insert_cols(&mut self, idx: u32, amount: u32) {
        if amount == 0 {
            return;
        }
        let keys: Vec<(u32, u32)> = self.cells.keys().filter(|k| k.1 >= idx).copied().collect();
        for k in keys.into_iter().rev() {
            self.move_cell(k, (k.0, k.1 + amount));
        }
        self.recompute_max_col();
    }

    /// 행 끼우기 — 칸만 아래로 민다. 행 높이는 그 자리에 남는다(openpyxl `insert_rows`).
    pub fn insert_rows(&mut self, idx: u32, amount: u32) {
        if amount == 0 {
            return;
        }
        let keys: Vec<(u32, u32)> = self.cells.keys().filter(|k| k.0 >= idx).copied().collect();
        for k in keys.into_iter().rev() {
            self.move_cell(k, (k.0 + amount, k.1));
        }
    }

    fn move_cell(&mut self, from: (u32, u32), to: (u32, u32)) {
        if let Some(c) = self.cells.remove(&from) {
            self.cells.insert(to, c);
        }
        if let Some(h) = self.hyperlinks.remove(&from) {
            self.hyperlinks.insert(to, h);
        }
        if let Some(c) = self.comments.remove(&from) {
            self.comments.insert(to, c);
        }
    }

    /// 원 행 → 아래 줄로 값·서식(메모·하이퍼링크는 빼고)·행 높이. 원본 `_copy_row`.
    pub fn copy_row(&mut self, src: u32, dst: u32) {
        for c in 1..=self.max_column() {
            let a = self.cells.get(&(src, c)).cloned();
            match a {
                Some(a) => {
                    let b = self.cell_mut(dst, c);
                    b.el.kids = a.el.kids.clone();
                    match a.el.attr_raw("t") {
                        Some(t) => b.el.set_attr("t", &unescape(t)),
                        None => b.el.remove_attr("t"),
                    }
                    if a.has_style() {
                        b.set_style(a.style().as_deref());
                    }
                }
                None => {
                    if let Some(b) = self.cells.get_mut(&(dst, c)) {
                        b.clear_value();
                    }
                }
            }
        }
        if let Some(ht) = self.row_attrs.get(&src).and_then(|a| a.iter().find(|(k, _)| k == "ht").cloned()) {
            let e = self.row_attrs.entry(dst).or_default();
            e.retain(|(k, _)| k != "ht" && k != "customHeight");
            e.push(ht);
            e.push(("customHeight".to_string(), "1".to_string()));
        }
    }

    /// 읽기 전용 격자 순회(행 우선) — `ws.iter_rows(min_row=1, max_row=…)` 의 값 있는 칸만
    pub fn scan_rows(&self, max_row: u32) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.cells.range((1, 0)..=(max_row, u32::MAX)).map(|(k, _)| *k)
    }
}

// ---------------------------------------------------------------------------
// 통
// ---------------------------------------------------------------------------
pub struct Xlsx {
    parts: Vec<(String, Vec<u8>)>,
    removed: Vec<String>,
    sheets: Vec<(String, String)>, // (이름, 부품 경로)
    sst: Vec<String>,
    styles: Option<Doc>,
    hyperlink_xf: Option<usize>,
    pub sheet_no: usize,
}

impl Xlsx {
    fn part(&self, name: &str) -> Option<&Vec<u8>> {
        self.parts.iter().find(|(n, _)| n == name).map(|(_, d)| d)
    }

    fn put(&mut self, name: &str, data: Vec<u8>) {
        match self.parts.iter_mut().find(|(n, _)| n == name) {
            Some(p) => p.1 = data,
            None => self.parts.push((name.to_string(), data)),
        }
        self.removed.retain(|r| r != name);
    }

    fn drop_part(&mut self, name: &str) {
        self.parts.retain(|(n, _)| n != name);
        self.removed.push(name.to_string());
    }

    fn doc(&self, name: &str) -> Res<Doc> {
        let d = self.part(name).ok_or_else(|| format!("엑셀 안에 {name} 가 없음"))?;
        parse(&String::from_utf8_lossy(d)).map_err(|e| format!("{name}: {e}"))
    }

    /// 파일을 연다(이름·공유 문자열·스타일만 읽는다 — 시트는 `load_sheet` 가 연다).
    pub fn open(path: &Path) -> Res<Xlsx> {
        let bytes = std::fs::read(path).map_err(|e| format!("엑셀을 읽을 수 없음: {e}"))?;
        Self::from_bytes(&bytes)
    }

    pub fn from_bytes(bytes: &[u8]) -> Res<Xlsx> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("엑셀(xlsx) 형식이 아님: {e}"))?;
        let mut parts = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| format!("엑셀 안 파일을 읽을 수 없음: {e}"))?;
            if f.is_dir() {
                continue;
            }
            let mut d = Vec::new();
            f.read_to_end(&mut d).map_err(|e| format!("엑셀 안 파일을 읽을 수 없음: {e}"))?;
            let name = f.name().map_err(|e| format!("엑셀 안 파일 이름을 읽을 수 없음: {e}"))?.into_owned();
            parts.push((name, d));
        }
        let mut wb = Xlsx { parts, removed: vec![], sheets: vec![], sst: vec![], styles: None, hyperlink_xf: None, sheet_no: 0 };
        let book = wb.doc("xl/workbook.xml")?;
        if !book.root.is("workbook") || book.root.name != "workbook" {
            return Err("지원하지 않는 xlsx 구조(workbook 이름공간 접두어)".into());
        }
        let rels = parse_rels(&wb.doc("xl/_rels/workbook.xml.rels")?);
        let sheets = book.root.child("sheets").ok_or("시트 목록이 없음")?;
        for s in sheets.children("sheet") {
            let name = s.attr("name").unwrap_or_default();
            let rid = s.attr("r:id").unwrap_or_default();
            let rel = rels.iter().find(|r| r.id == rid).ok_or_else(|| format!("시트 {name} 의 연결을 찾을 수 없음"))?;
            wb.sheets.push((name, resolve("xl/workbook.xml", &rel.target)));
        }
        if let Some(sst) = wb.part("xl/sharedStrings.xml").cloned() {
            let d = parse(&String::from_utf8_lossy(&sst)).map_err(|e| format!("sharedStrings: {e}"))?;
            wb.sst = d.root.children("si").map(rich_text).collect();
        }
        if wb.part("xl/styles.xml").is_some() {
            wb.styles = Some(wb.doc("xl/styles.xml")?);
        }
        Ok(wb)
    }

    pub fn sheet_names(&self) -> Vec<String> {
        self.sheets.iter().map(|(n, _)| n.clone()).collect()
    }

    /// 시트를 연다. 이름이 있으면 그 시트, 없거나 못 찾으면 첫 시트(원본: `wb[name] if name in sheetnames else worksheets[0]`).
    pub fn load_sheet(&mut self, name: Option<&str>) -> Res<Sheet> {
        let idx = name.and_then(|n| self.sheets.iter().position(|(s, _)| s == n)).unwrap_or(0);
        let (_, path) = self.sheets.get(idx).cloned().ok_or("시트가 없음")?;
        self.sheet_no = idx + 1;
        let doc = self.doc(&path)?;
        if doc.root.name != "worksheet" {
            return Err("지원하지 않는 xlsx 구조(시트 이름공간 접두어 또는 차트 시트)".into());
        }
        let mut root = doc.root;
        let sd_pos = root.kids.iter().position(|k| matches!(k, XNode::El(e) if e.is("sheetData"))).ok_or("sheetData 가 없음")?;
        let sd = match std::mem::replace(&mut root.kids[sd_pos], XNode::Text(String::new())) {
            XNode::El(e) => e,
            _ => unreachable!(),
        };
        let rels = match self.part(&rels_path(&path)) {
            Some(d) => parse_rels(&parse(&String::from_utf8_lossy(d)).map_err(|e| format!("{path} 연결: {e}"))?),
            None => vec![],
        };
        let mut sh = Sheet {
            path: path.clone(),
            doc: Doc { prolog: doc.prolog, root, epilog: doc.epilog },
            sheet_data_pos: sd_pos,
            row_attrs: BTreeMap::new(),
            cells: BTreeMap::new(),
            hyperlinks: BTreeMap::new(),
            comments: BTreeMap::new(),
            comments_loaded_nonempty: false,
            rels,
            max_col: 1,
            sheet_no: idx + 1,
        };
        let mut next_row = 1u32;
        let mut shared: HashMap<String, ((u32, u32), String)> = HashMap::new();
        let mut shared_dep: Vec<((u32, u32), String)> = Vec::new();
        for k in sd.kids {
            let XNode::El(row) = k else { continue };
            if !row.is("row") {
                continue;
            }
            let r = row.attr("r").and_then(|v| v.parse::<u32>().ok()).unwrap_or(next_row);
            next_row = r + 1;
            let attrs: Vec<(String, String)> = row.attrs.iter().filter(|(k, _)| k != "r" && k != "spans").cloned().collect();
            if !attrs.is_empty() {
                sh.row_attrs.insert(r, attrs);
            }
            let mut next_col = 1u32;
            for ck in row.kids {
                let XNode::El(mut c) = ck else { continue };
                if !c.is("c") {
                    continue;
                }
                let (cr, cc) = match c.attr("r").and_then(|v| parse_coord(&v)) {
                    Some(p) => p,
                    None => (r, next_col),
                };
                next_col = cc + 1;
                c.remove_attr("r");
                // 공유 수식 — 주인은 원문을 적어 두고 딸림 칸은 나중에 번역해 푼다
                if let Some(f) = c.child("f") {
                    if f.attr("t").as_deref() == Some("shared") {
                        let si = f.attr("si").unwrap_or_default();
                        let text = f.text();
                        if !text.is_empty() {
                            shared.insert(si.clone(), ((cr, cc), text));
                        } else {
                            shared_dep.push(((cr, cc), si));
                        }
                    }
                }
                sh.cells.insert((cr, cc), Cell { el: c });
            }
        }
        // 공유 수식 풀기 — 주인 칸도 `<f>` 일반 꼴로
        let mut fixes: Vec<((u32, u32), String)> = Vec::new();
        for (pos, si) in &shared_dep {
            if let Some((m, text)) = shared.get(si) {
                let t = formula::translate(text, pos.0 as i64 - m.0 as i64, pos.1 as i64 - m.1 as i64);
                fixes.push((*pos, t));
            }
        }
        for ((r, c), text) in shared.values() {
            fixes.push(((*r, *c), text.clone()));
        }
        for (pos, text) in fixes {
            if let Some(cell) = sh.cells.get_mut(&pos) {
                let mut f = El::new("f");
                f.set_text(&text);
                if let Some(k) = cell.el.kids.iter().position(|k| matches!(k, XNode::El(e) if e.is("f"))) {
                    cell.el.kids[k] = XNode::El(f);
                }
            }
        }
        sh.recompute_max_col();
        // 하이퍼링크
        if let Some(pos) = sh.doc.root.kids.iter().position(|k| matches!(k, XNode::El(e) if e.is("hyperlinks"))) {
            if let XNode::El(h) = sh.doc.root.kids.remove(pos) {
                if pos < sh.sheet_data_pos {
                    sh.sheet_data_pos -= 1;
                }
                for l in h.children("hyperlink") {
                    let rf = l.attr("ref").unwrap_or_default();
                    let target = l.attr("r:id").and_then(|id| sh.rels.iter().find(|r| r.id == id)).map(|r| r.target.clone());
                    let hl = Hyperlink { target, location: l.attr("location"), tooltip: l.attr("tooltip"), display: l.attr("display") };
                    let (a, b) = match rf.split_once(':') {
                        Some((a, b)) => (parse_coord(a), parse_coord(b)),
                        None => (parse_coord(&rf), parse_coord(&rf)),
                    };
                    if let (Some(a), Some(b)) = (a, b) {
                        for r in a.0..=b.0.min(a.0 + 1000) {
                            for c in a.1..=b.1.min(a.1 + 200) {
                                sh.hyperlinks.insert((r, c), hl.clone());
                            }
                        }
                    }
                }
                sh.rels.retain(|r| r.typ != REL_HYPERLINK);
            }
        }
        // 메모
        if let Some(rel) = sh.rels.iter().find(|r| r.typ == REL_COMMENTS).cloned() {
            let cp = resolve(&path, &rel.target);
            let cd = self.doc(&cp)?;
            let authors: Vec<String> = cd.root.child("authors").map(|a| a.children("author").map(|x| x.text()).collect()).unwrap_or_default();
            if let Some(list) = cd.root.child("commentList") {
                for c in list.children("comment") {
                    let Some(pos) = c.attr("ref").and_then(|r| parse_coord(&r)) else { continue };
                    let text = c.child("text").map(rich_text).unwrap_or_default();
                    let author = c.attr("authorId").and_then(|i| i.parse::<usize>().ok()).and_then(|i| authors.get(i).cloned()).unwrap_or_default();
                    sh.comments.insert(pos, Comment { text, author });
                }
            }
            sh.comments_loaded_nonempty = !sh.comments.is_empty();
        }
        Ok(sh)
    }

    /// 이름 붙은 스타일 "Hyperlink" 를 쓰는 `cellXfs` 번호 — 없으면 openpyxl 과 같은 정의로 만든다.
    fn hyperlink_xf(&mut self) -> usize {
        if let Some(i) = self.hyperlink_xf {
            return i;
        }
        let Some(doc) = self.styles.as_mut() else { return 0 };
        let i = ensure_hyperlink_style(&mut doc.root);
        self.hyperlink_xf = Some(i);
        i
    }

    /// 고친 시트를 넣고 파일로 저장한다(임시 파일 → 바꿔치기).
    pub fn save(&mut self, sheet: Sheet, dest: &Path) -> Res<()> {
        let bytes = self.save_bytes(sheet)?;
        let tmp = dest.with_extension(format!("{}.tmp", dest.extension().and_then(|e| e.to_str()).unwrap_or("xlsx")));
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        crate::settings::replace_retry(&tmp, dest, None).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                "PermissionError".to_string()
            } else {
                e.to_string()
            }
        })
    }

    pub fn save_bytes(&mut self, mut sh: Sheet) -> Res<Vec<u8>> {
        self.write_sheet(&mut sh)?;
        // 통합 문서 — 열 때 다시 계산, calcChain 제거
        let mut book = self.doc("xl/workbook.xml")?;
        set_calc_on_load(&mut book.root);
        self.put("xl/workbook.xml", book.to_string().into_bytes());
        if self.part("xl/calcChain.xml").is_some() {
            self.drop_part("xl/calcChain.xml");
            let rp = "xl/_rels/workbook.xml.rels";
            let mut rels = parse_rels(&self.doc(rp)?);
            rels.retain(|r| r.typ != REL_CALCCHAIN);
            self.put(rp, write_rels(&rels).into_bytes());
        }
        if let Some(st) = &self.styles {
            let s = st.to_string();
            self.put("xl/styles.xml", s.into_bytes());
        }
        self.fix_content_types()?;
        let mut out = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut out);
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for (n, d) in &self.parts {
                zw.start_file(n.as_str(), opts).map_err(|e| e.to_string())?;
                zw.write_all(d).map_err(|e| e.to_string())?;
            }
            zw.finish().map_err(|e| e.to_string())?;
        }
        Ok(out.into_inner())
    }

    fn fix_content_types(&mut self) -> Res<()> {
        let mut ct = self.doc("[Content_Types].xml")?;
        let removed = self.removed.clone();
        ct.root.kids.retain(|k| match k {
            XNode::El(e) if e.is("Override") => {
                let p = e.attr("PartName").unwrap_or_default();
                !removed.iter().any(|r| format!("/{r}") == p)
            }
            _ => true,
        });
        let has_override = |root: &El, part: &str| root.children("Override").any(|e| e.attr("PartName").as_deref() == Some(part));
        let names: Vec<String> = self.parts.iter().map(|(n, _)| n.clone()).collect();
        for n in &names {
            let ct_name = if n.ends_with(".vml") {
                None
            } else if n.contains("comment") && n.ends_with(".xml") && n.starts_with("xl/") && !n.contains("_rels") {
                Some(CT_COMMENTS)
            } else {
                None
            };
            if let Some(t) = ct_name {
                let pn = format!("/{n}");
                if !has_override(&ct.root, &pn) {
                    let mut e = El::new("Override");
                    e.set_attr("PartName", &pn);
                    e.set_attr("ContentType", t);
                    ct.root.push(e);
                }
            }
        }
        if names.iter().any(|n| n.ends_with(".vml")) && !ct.root.children("Default").any(|e| e.attr("Extension").as_deref() == Some("vml")) {
            let mut e = El::new("Default");
            e.set_attr("Extension", "vml");
            e.set_attr("ContentType", CT_VML);
            // Default 들은 Override 앞에 둔다
            let pos = ct.root.kids.iter().position(|k| matches!(k, XNode::El(x) if x.is("Override"))).unwrap_or(ct.root.kids.len());
            ct.root.kids.insert(pos, XNode::El(e));
        }
        self.put("[Content_Types].xml", ct.to_string().into_bytes());
        Ok(())
    }

    fn write_sheet(&mut self, sh: &mut Sheet) -> Res<()> {
        // sheetData
        let mut sd = El::new("sheetData");
        let mut rows: Vec<u32> = sh.cells.keys().map(|k| k.0).chain(sh.row_attrs.keys().copied()).collect();
        rows.sort_unstable();
        rows.dedup();
        let (mut min_r, mut max_r, mut min_c, mut max_c) = (u32::MAX, 0u32, u32::MAX, 0u32);
        for r in rows {
            let mut row = El::new("row");
            row.set_attr("r", &r.to_string());
            if let Some(a) = sh.row_attrs.get(&r) {
                row.attrs.extend(a.iter().cloned());
            }
            for ((_, c), cell) in sh.cells.range((r, 0)..=(r, u32::MAX)) {
                if cell.is_blank() && cell.el.attr("s").is_none() && !sh.comments.contains_key(&(r, *c)) {
                    continue;
                }
                let mut ce = cell.el.clone();
                ce.attrs.insert(0, ("r".to_string(), coord(r, *c)));
                row.kids.push(XNode::El(ce));
                min_r = min_r.min(r);
                max_r = max_r.max(r);
                min_c = min_c.min(*c);
                max_c = max_c.max(*c);
            }
            if row.kids.is_empty() && row.attrs.len() <= 1 {
                continue;
            }
            sd.push(row);
        }
        sh.doc.root.kids[sh.sheet_data_pos] = XNode::El(sd);
        // 범위 표시(dimension)
        let dim = if max_r == 0 { "A1".to_string() } else if (min_r, min_c) == (max_r, max_c) { coord(min_r, min_c) } else { format!("{}:{}", coord(min_r, min_c), coord(max_r, max_c)) };
        if let Some(XNode::El(d)) = sh.doc.root.kids.iter_mut().find(|k| matches!(k, XNode::El(e) if e.is("dimension"))) {
            d.set_attr("ref", &dim);
        }

        // 연결 — 하이퍼링크(바깥 대상)·메모
        let mut rels: Vec<Rel> = sh.rels.iter().filter(|r| r.typ != REL_HYPERLINK).cloned().collect();
        let mut next_id = 1usize;
        let mut new_id = |rels: &[Rel], extra: &[String]| {
            loop {
                let id = format!("rId{next_id}");
                next_id += 1;
                if !rels.iter().any(|r| r.id == id) && !extra.contains(&id) {
                    return id;
                }
            }
        };
        let mut hl_el = El::new("hyperlinks");
        let mut hl_rels: Vec<Rel> = Vec::new();
        for ((r, c), h) in &sh.hyperlinks {
            let mut e = El::new("hyperlink");
            e.set_attr("ref", &coord(*r, *c));
            if let Some(t) = &h.target {
                let ids: Vec<String> = hl_rels.iter().map(|x| x.id.clone()).collect();
                let id = new_id(&rels, &ids);
                e.set_attr("r:id", &id);
                hl_rels.push(Rel { id, typ: REL_HYPERLINK.into(), target: t.clone(), external: true });
            }
            if let Some(v) = &h.location {
                e.set_attr("location", v);
            }
            if let Some(v) = &h.tooltip {
                e.set_attr("tooltip", v);
            }
            if let Some(v) = &h.display {
                e.set_attr("display", v);
            }
            hl_el.push(e);
        }
        let has_links = !hl_el.kids.is_empty();
        if has_links {
            hl_el.set_attr("xmlns:r", NS_REL);
            insert_ordered(&mut sh.doc.root, hl_el);
        }
        // 메모
        let cmt_rel = rels.iter().find(|r| r.typ == REL_COMMENTS).cloned();
        let vml_rel = rels.iter().find(|r| r.typ == REL_VML).cloned();
        let n = sh.sheet_no;
        if !sh.comments.is_empty() {
            let cpath = cmt_rel.as_ref().map(|r| resolve(&sh.path, &r.target)).unwrap_or_else(|| format!("xl/comments/comment{n}.xml"));
            let vpath = vml_rel.as_ref().map(|r| resolve(&sh.path, &r.target)).unwrap_or_else(|| format!("xl/drawings/commentsDrawing{n}.vml"));
            self.put(&cpath, comments_xml(&sh.comments).into_bytes());
            self.put(&vpath, vml_xml(&sh.comments, n).into_bytes());
            let mut vml_id = vml_rel.as_ref().map(|r| r.id.clone());
            if cmt_rel.is_none() {
                let ids: Vec<String> = hl_rels.iter().map(|x| x.id.clone()).collect();
                let id = new_id(&rels, &ids);
                rels.push(Rel { id, typ: REL_COMMENTS.into(), target: format!("/{cpath}"), external: false });
            }
            if vml_rel.is_none() {
                let ids: Vec<String> = hl_rels.iter().map(|x| x.id.clone()).collect();
                let id = new_id(&rels, &ids);
                vml_id = Some(id.clone());
                rels.push(Rel { id, typ: REL_VML.into(), target: format!("/{vpath}"), external: false });
            }
            let vid = vml_id.unwrap_or_default();
            // legacyDrawing — 이미 있으면 그 연결을 그대로 쓴다
            let has_ld = sh.doc.root.kids.iter().any(|k| matches!(k, XNode::El(e) if e.is("legacyDrawing")));
            if !has_ld {
                let mut ld = El::new("legacyDrawing");
                ld.set_attr("xmlns:r", NS_REL);
                ld.set_attr("r:id", &vid);
                insert_ordered(&mut sh.doc.root, ld);
            }
        } else if sh.comments_loaded_nonempty {
            // 메모를 모두 지웠다 — 메모 부분과 연결을 걷는다
            for r in [&cmt_rel, &vml_rel].into_iter().flatten() {
                let p = resolve(&sh.path, &r.target);
                self.drop_part(&p);
            }
            let vid = vml_rel.as_ref().map(|r| r.id.clone());
            rels.retain(|r| r.typ != REL_COMMENTS && r.typ != REL_VML);
            sh.doc.root.kids.retain(|k| !matches!(k, XNode::El(e) if e.is("legacyDrawing") && vid.is_some() && e.attr("r:id") == vid));
        }
        rels.extend(hl_rels);
        let rp = rels_path(&sh.path);
        if rels.is_empty() {
            if self.part(&rp).is_some() {
                self.drop_part(&rp);
            }
        } else {
            self.put(&rp, write_rels(&rels).into_bytes());
        }
        let path = sh.path.clone();
        self.put(&path, sh.doc.to_string().into_bytes());
        Ok(())
    }
}

const SHEET_ORDER: &[&str] = &[
    "sheetPr", "dimension", "sheetViews", "sheetFormatPr", "cols", "sheetData", "sheetCalcPr", "sheetProtection", "protectedRanges",
    "scenarios", "autoFilter", "sortState", "dataConsolidate", "customSheetViews", "mergeCells", "phoneticPr", "conditionalFormatting",
    "dataValidations", "hyperlinks", "printOptions", "pageMargins", "pageSetup", "headerFooter", "rowBreaks", "colBreaks",
    "customProperties", "cellWatches", "ignoredErrors", "smartTags", "drawing", "legacyDrawing", "legacyDrawingHF", "drawingHF",
    "picture", "oleObjects", "controls", "webPublishItems", "tableParts", "extLst",
];

/// 스키마 순서에 맞는 자리에 요소를 끼운다(같은 이름이 이미 있으면 바꾼다)
fn insert_ordered(root: &mut El, e: El) {
    let name = local(&e.name).to_string();
    if let Some(p) = root.kids.iter().position(|k| matches!(k, XNode::El(x) if x.is(&name))) {
        root.kids[p] = XNode::El(e);
        return;
    }
    let rank = SHEET_ORDER.iter().position(|n| *n == name).unwrap_or(SHEET_ORDER.len());
    let pos = root
        .kids
        .iter()
        .rposition(|k| matches!(k, XNode::El(x) if SHEET_ORDER.iter().position(|n| *n == local(&x.name)).map(|r| r <= rank).unwrap_or(false)))
        .map(|p| p + 1)
        .unwrap_or(root.kids.len());
    root.kids.insert(pos, XNode::El(e));
}

fn set_calc_on_load(root: &mut El) {
    if let Some(XNode::El(c)) = root.kids.iter_mut().find(|k| matches!(k, XNode::El(e) if e.is("calcPr"))) {
        c.set_attr("fullCalcOnLoad", "1");
        return;
    }
    let order = ["definedNames", "externalReferences", "functionGroups", "sheets"];
    let pos = root
        .kids
        .iter()
        .rposition(|k| matches!(k, XNode::El(x) if order.contains(&local(&x.name))))
        .map(|p| p + 1)
        .unwrap_or(root.kids.len());
    root.kids.insert(pos, XNode::El(El::new("calcPr").with_attr("calcId", "124519").with_attr("fullCalcOnLoad", "1")));
}

// ---------------------------------------------------------------------------
// 스타일 "Hyperlink" — openpyxl `cell.style = "Hyperlink"` 와 같은 결과(글꼴 번호 등)
// ---------------------------------------------------------------------------
const STYLE_ORDER: &[&str] = &["numFmts", "fonts", "fills", "borders", "cellStyleXfs", "cellXfs", "cellStyles", "dxfs", "tableStyles", "colors", "extLst"];

fn style_part<'a>(root: &'a mut El, name: &str) -> &'a mut El {
    if !root.kids.iter().any(|k| matches!(k, XNode::El(e) if e.is(name))) {
        let rank = STYLE_ORDER.iter().position(|n| *n == name).unwrap_or(0);
        let pos = root
            .kids
            .iter()
            .rposition(|k| matches!(k, XNode::El(x) if STYLE_ORDER.iter().position(|n| *n == local(&x.name)).map(|r| r < rank).unwrap_or(false)))
            .map(|p| p + 1)
            .unwrap_or(0);
        root.kids.insert(pos, XNode::El(El::new(name).with_attr("count", "0")));
    }
    for k in root.kids.iter_mut() {
        if let XNode::El(e) = k {
            if e.is(name) {
                return e;
            }
        }
    }
    unreachable!()
}

fn count_kids(e: &El) -> usize {
    e.kids.iter().filter(|k| matches!(k, XNode::El(_))).count()
}

fn append_counted(e: &mut El, kid: El) -> usize {
    let idx = count_kids(e);
    e.push(kid);
    let n = count_kids(e);
    e.set_attr("count", &n.to_string());
    idx
}

fn ensure_hyperlink_style(root: &mut El) -> usize {
    // 1) 이미 "Hyperlink" 이름 스타일이 있으면 그 스타일의 글꼴 번호들을 쓴다
    let named_xf = root
        .child("cellStyles")
        .and_then(|cs| cs.children("cellStyle").find(|c| c.attr("name").as_deref() == Some("Hyperlink")).and_then(|c| c.attr("xfId")))
        .and_then(|x| x.parse::<usize>().ok());
    let xf_id = match named_xf {
        Some(x) => x,
        None => {
            // 글꼴 — openpyxl 기본 정의: Calibri 12, 색 theme 10
            let font = {
                let mut f = El::new("font");
                f.push(El::new("name").with_attr("val", "Calibri"));
                f.push(El::new("family").with_attr("val", "2"));
                f.push(El::new("color").with_attr("theme", "10"));
                f.push(El::new("sz").with_attr("val", "12"));
                f.push(El::new("scheme").with_attr("val", "minor"));
                f
            };
            let font_id = append_counted(style_part(root, "fonts"), font);
            let mut sxf = El::new("xf");
            sxf.set_attr("numFmtId", "0");
            sxf.set_attr("fontId", &font_id.to_string());
            sxf.set_attr("fillId", "0");
            sxf.set_attr("borderId", "0");
            let x = append_counted(style_part(root, "cellStyleXfs"), sxf);
            let mut cs = El::new("cellStyle");
            cs.set_attr("name", "Hyperlink");
            cs.set_attr("xfId", &x.to_string());
            cs.set_attr("builtinId", "8");
            append_counted(style_part(root, "cellStyles"), cs);
            x
        }
    };
    // 이름 붙은 스타일의 서식 번호들
    let (nf, fo, fi, bo) = {
        let sxf = style_part(root, "cellStyleXfs").children("xf").nth(xf_id).cloned().unwrap_or_default();
        let g = |k: &str| sxf.attr(k).unwrap_or_else(|| "0".into());
        (g("numFmtId"), g("fontId"), g("fillId"), g("borderId"))
    };
    let xfs = style_part(root, "cellXfs");
    // 같은 서식의 cellXfs 가 이미 있으면 그걸 쓴다
    for (i, x) in xfs.children("xf").enumerate() {
        let g = |k: &str| x.attr(k).unwrap_or_else(|| "0".into());
        if g("numFmtId") == nf && g("fontId") == fo && g("fillId") == fi && g("borderId") == bo && g("xfId") == xf_id.to_string() && x.kids.is_empty() {
            return i;
        }
    }
    let mut xf = El::new("xf");
    xf.set_attr("numFmtId", &nf);
    xf.set_attr("fontId", &fo);
    xf.set_attr("fillId", &fi);
    xf.set_attr("borderId", &bo);
    xf.set_attr("pivotButton", "0");
    xf.set_attr("quotePrefix", "0");
    xf.set_attr("xfId", &xf_id.to_string());
    append_counted(xfs, xf)
}

// ---------------------------------------------------------------------------
// 메모 부분(comments·VML) — openpyxl 이 쓰는 꼴
// ---------------------------------------------------------------------------
fn comments_xml(cm: &BTreeMap<(u32, u32), Comment>) -> String {
    let mut authors: Vec<String> = Vec::new();
    for c in cm.values() {
        if !authors.contains(&c.author) {
            authors.push(c.author.clone());
        }
    }
    let mut o = String::from("<comments xmlns=\"");
    o.push_str(NS_MAIN);
    o.push_str("\"><authors>");
    for a in &authors {
        o.push_str(&format!("<author>{}</author>", escape(a)));
    }
    o.push_str("</authors><commentList>");
    for ((r, c), cm) in cm {
        let id = authors.iter().position(|a| *a == cm.author).unwrap_or(0);
        let sp = if cm.text.starts_with(char::is_whitespace) || cm.text.ends_with(char::is_whitespace) || cm.text.contains('\n') { " xml:space=\"preserve\"" } else { "" };
        o.push_str(&format!("<comment ref=\"{}\" authorId=\"{}\" shapeId=\"0\"><text><t{}>{}</t></text></comment>", coord(*r, *c), id, sp, escape(&cm.text)));
    }
    o.push_str("</commentList></comments>");
    o
}

fn vml_xml(cm: &BTreeMap<(u32, u32), Comment>, sheet_no: usize) -> String {
    let mut o = String::from(
        "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\">\
<o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"",
    );
    o.push_str(&sheet_no.to_string());
    o.push_str(
        "\"/></o:shapelayout><v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\">\
<v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>",
    );
    for (i, ((r, c), _)) in cm.iter().enumerate() {
        let id = 1024 * sheet_no + 1 + i;
        let (row0, col0) = (r - 1, c - 1);
        o.push_str(&format!(
            "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:144px;height:79px;z-index:{z};visibility:hidden\" fillcolor=\"#ffffe1\" o:insetmode=\"auto\">\
<v:fill color2=\"#ffffe1\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"/></v:textbox>\
<x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>{a}, 15, {row0}, 2, {b}, 15, {d}, 16</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{row0}</x:Row><x:Column>{col0}</x:Column></x:ClientData></v:shape>",
            z = i + 1,
            a = col0 + 1,
            b = col0 + 3,
            d = row0 + 4,
        ));
    }
    o.push_str("</xml>");
    o
}

#[cfg(test)]
mod tests;
