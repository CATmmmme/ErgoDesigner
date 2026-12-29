//! 도면 검색기 — 훑은 제품 폴더 목록(색인)을 저장·불러와 앱 안에서 바로 찾는다. 원본: core/drawing_search.py.
//!
//! 색인 파일 `user_path("data/drawing_search/index.json")` (`SCHEMA` = 2):
//! `{"schema": 2, "source": "scan"|"legacy", "created_at": "YYYY-MM-DD HH:MM:SS", "roots": [...], "rules_stamp": 12자,
//!  "root_results": [{root, ok, reason, rows, scanned, denied, carried}], "elapsed": 초, "stats": {...},
//!  ["copy_inventory": {...},] "row_count": n, "dwg_count": n, "rows": [[제품명, 업체명, 경로, 루트], ...], "dwg_rows": [...],
//!  ["row_times": [초, ...], "dwg_times": [초, ...]]}` — 시각 두 칸은 줄과 나란한 수정 시각(1970년부터 초, 0 = 모름). 없는 옛 색인도 그대로 읽는다(그때는 이름 순).
//! — 파이썬 판과 키 순서까지 같게 쓴다(두 판을 오가도 같은 파일). 옛 도구 캐시(schema 1)도 읽는다.
//!
//! 검색 규칙은 원본 머리말 그대로: 공백·쉼표로 나눈 단어가 **모두**(AND), 대소문자·전각/반각(NFKC)·공백·하이픈·언더바 무시, `/` 는 `\`,
//! 한글 자음만 친 단어는 초성 검색, `%` 는 아무 글자 0개 이상, 접두어 `제품:` `업체:` `경로:`(영문 name: vendor: path:),
//! 순위 제품명 완전 일치 > 앞부분 일치 > 제품명·업체명에 포함 > 경로에만. 같은 순위 안에서는 최근에 고친 것이 위이고, 이름이 같은 것끼리는 붙어 있다.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::OnceLock;
use std::time::Instant;

use chrono::NaiveDateTime;
use serde_json::{json, Map, Value};
use unicode_normalization::UnicodeNormalization;

use super::{inventory, Row4, Rules};
use crate::paths;
use crate::settings;

pub const SCHEMA: i64 = 2;
pub const LEGACY_SCHEMA: i64 = 1;
pub const INDEX_REL: &str = "data/drawing_search/index.json";
pub const LEGACY_REL: &str = "legacy/drawing_search_list.json";
pub const DEFAULT_MAX_VIEW: i64 = 500;
pub const MAX_VIEW_LIMIT: i64 = 5000;
pub const DEFAULT_STALE_DAYS: f64 = 7.0;
pub const RECENT_MAX: usize = 10;
/// `[.DWG 검색]` 체크(설정 drawing_index 섹션, 기본 끔)
pub const DWG_KEY: &str = "dwg_search";
/// 결과 건수 줄 `[상세 패널]` 체크(기본 켬)
pub const PANEL_KEY: &str = "detail_panel";
pub const TIME_FMT: &str = "%Y-%m-%d %H:%M:%S";
pub const DWG_MISSING: &str = "DWG 목록 없음";

pub const RANK_EXACT: u8 = 0;
pub const RANK_PREFIX: u8 = 1;
pub const RANK_NAME: u8 = 2;
pub const RANK_PATH: u8 = 3;

// ════════════════════════════════════════════════════════════════════════
//  정규화 · 초성
// ════════════════════════════════════════════════════════════════════════
/// 한글 호환 자모 초성 19자
pub const CHOSEONG: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];

fn translate(c: char, out: &mut String) {
    match c {
        ' ' | '\t' | '\r' | '\n' | '\u{3000}' | '\u{a0}' | '-' | '_' | '\u{2010}' | '\u{2011}' | '\u{2012}' | '\u{2013}' | '\u{2014}' | '\u{2212}' => {}
        '/' => out.push('\\'),
        // NFKC 는 호환 자모(ㄱ U+3131)를 첫소리 자모(U+1100)로 바꾼다 — 되돌린다.
        c if (0x1100..0x1100 + 19).contains(&(c as u32)) => out.push(CHOSEONG[(c as u32 - 0x1100) as usize]),
        c => out.push(c),
    }
}

/// 비교용 글자 — NFKC(전각→반각) · casefold · 공백/하이픈/언더바 제거 · `/`→`\`.
/// casefold 는 `to_lowercase` + `ß`→`ss`·`ς`→`σ` (파이썬 `str.casefold` 와 한글·영문·숫자에서 같다).
pub fn norm(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.nfkc() {
        for lc in ch.to_lowercase() {
            match lc {
                'ß' => {
                    translate('s', &mut out);
                    translate('s', &mut out);
                }
                'ς' => translate('σ', &mut out),
                c => translate(c, &mut out),
            }
        }
    }
    out
}

/// 정규화한 글자의 한글 음절을 초성(호환 자모)으로 바꾼 글자. 다른 글자는 그대로.
pub fn choseong(normed: &str) -> String {
    normed
        .chars()
        .map(|c| {
            let o = c as u32;
            if (0xAC00..=0xD7A3).contains(&o) {
                CHOSEONG[((o - 0xAC00) / 588) as usize]
            } else {
                c
            }
        })
        .collect()
}

/// 초성으로 찾을 단어인가 — 자음(초성 자모)이 하나 이상 있고 한글 음절이 없다.
pub fn is_choseong_term(normed: &str) -> bool {
    let mut has = false;
    for c in normed.chars() {
        if CHOSEONG.contains(&c) {
            has = true;
        } else if (0xAC00..=0xD7A3).contains(&(c as u32)) {
            return false;
        }
    }
    has
}

/// 루트 아래 부분(루트가 앞부분이 아니면 경로 전체).
pub fn rel_path(path: &str, root: &str) -> String {
    let r = root.trim_end_matches(['\\', '/']);
    let pl = path.to_lowercase();
    let chars: Vec<char> = path.chars().collect();
    let rn = r.chars().count();
    if !r.is_empty() && pl.starts_with(&r.to_lowercase()) && chars.len() > rn && matches!(chars[rn], '\\' | '/') {
        return chars[rn + 1..].iter().collect();
    }
    path.to_string()
}

// ════════════════════════════════════════════════════════════════════════
//  색인
// ════════════════════════════════════════════════════════════════════════
pub fn index_path() -> std::io::Result<PathBuf> {
    paths::user_path(INDEX_REL)
}

pub fn legacy_path() -> std::io::Result<PathBuf> {
    Ok(paths::user_root()?.join(LEGACY_REL))
}

/// 훑기 규칙(정확히 일치·단어 포함)의 해시 12자 — 순서는 무시. 원본은 SHA-1 이다(파이썬 판 색인과 같은 값이어야 한다).
pub fn rules_stamp(r: &Rules) -> String {
    let mut a = r.exclude_classes.clone();
    let mut b = r.exclude_keywords.clone();
    a.sort();
    b.sort();
    let raw = serde_json::to_string(&json!([a, b])).unwrap_or_default();
    sha1_hex(raw.as_bytes())[..12].to_string()
}

/// SHA-1(RFC 3174) — 색인 규칙 도장이 파이썬 `hashlib.sha1` 과 같아야 해서 직접 짠다(sha2 크레이트에 SHA-1 이 없다).
pub fn sha1_hex(data: &[u8]) -> String {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, b) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

fn roots_key(roots: &[String]) -> Vec<String> {
    let mut k: Vec<String> = super::norm_roots(roots).into_iter().map(|p| p.to_lowercase()).collect();
    k.sort();
    k
}

pub fn row4(r: &[String]) -> Row4 {
    let g = |i: usize| r.get(i).cloned().unwrap_or_default();
    [g(0), g(1), g(2), g(3)]
}

fn str_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null | Value::Bool(false) => String::new(),
        Value::Number(n) if n.as_f64() == Some(0.0) => String::new(),
        Value::Number(n) => n.to_string(),
        Value::Bool(true) => "True".into(),
        other => other.to_string(),
    }
}

/// 색인 — 행과 메타, 그리고 검색용으로 미리 정규화한 글자.
pub struct Index {
    pub rows: Vec<Row4>,
    pub meta: Map<String, Value>,
    /// None = DWG 목록이 없는 옛 색인
    pub dwg_rows: Option<Vec<Row4>>,
    pub n_name: Vec<String>,
    pub c_name: Vec<String>,
    pub n_vendor: Vec<String>,
    pub c_vendor: Vec<String>,
    pub n_rel: Vec<String>,
    pub n_path: Vec<String>,
    /// `rows` 와 나란한 수정 시각(초, 0 = 모름). 시각이 없는 옛 색인이면 비어 있다
    pub times: Vec<i64>,
    dwg_times: Vec<i64>,
    /// 줄마다 '같은 도면' 묶음 번호 — DWG 는 파일 이름, 폴더는 제품명+업체. 업체가 없는 폴더(`도면`·`PDF` 같은 하위 폴더)는 이름이 같아도 판이 아니므로 None
    family: Vec<Option<u32>>,
    dwg_index: OnceLock<Box<Index>>,
}

impl Index {
    pub fn new(rows: Vec<Row4>, meta: Map<String, Value>, dwg_rows: Option<Vec<Row4>>) -> Index {
        let mut meta = meta;
        meta.shift_remove("dwg_rows");
        meta.entry("schema").or_insert_with(|| json!(SCHEMA));
        meta.insert("row_count".into(), json!(rows.len()));
        match &dwg_rows {
            Some(d) => {
                meta.insert("dwg_count".into(), json!(d.len()));
            }
            None => {
                meta.shift_remove("dwg_count");
            }
        }
        let mut ix = Index { rows, meta, dwg_rows, n_name: vec![], c_name: vec![], n_vendor: vec![], c_vendor: vec![], n_rel: vec![], n_path: vec![], times: vec![], dwg_times: vec![], family: vec![], dwg_index: OnceLock::new() };
        ix.prepare();
        ix
    }

    /// 수정 시각을 붙인다 — 줄 수와 다르면(깨진 줄을 버렸거나 다른 프로그램이 줄만 바꿔 씀) 엉뚱한 시각을 붙이느니 버린다
    pub fn with_times(mut self, times: Vec<i64>, dwg_times: Vec<i64>) -> Index {
        self.times = if times.len() == self.rows.len() { times } else { vec![] };
        self.dwg_times = if self.dwg_rows.as_ref().is_some_and(|d| d.len() == dwg_times.len()) { dwg_times } else { vec![] };
        let dwg = self.meta.get("kind").and_then(|v| v.as_str()) == Some("dwg");
        let mut ids: std::collections::HashMap<String, u32> = std::collections::HashMap::new();
        self.family = if self.times.is_empty() {
            vec![]
        } else {
            self.rows
                .iter()
                .map(|[name, vendor, ..]| {
                    if !dwg && vendor.is_empty() {
                        return None;
                    }
                    let key = if dwg { name.to_lowercase() } else { format!("{}\u{1}{}", name.to_lowercase(), vendor.to_lowercase()) };
                    let next = ids.len() as u32;
                    Some(*ids.entry(key).or_insert(next))
                })
                .collect()
        };
        self
    }

    /// 수정 시각이 든 색인인가(없으면 최신순이 안 된다 — 한 번 다시 훑어야 한다)
    pub fn has_times(&self) -> bool {
        self.is_empty() || !self.times.is_empty()
    }

    pub fn time(&self, i: usize) -> i64 {
        self.times.get(i).copied().unwrap_or(0)
    }

    fn prepare(&mut self) {
        let mut vcache: std::collections::HashMap<String, (String, String)> = std::collections::HashMap::new();
        for [name, vendor, path, root] in &self.rows {
            let nn = norm(name);
            self.c_name.push(choseong(&nn));
            self.n_name.push(nn);
            let (nv, cv) = vcache
                .entry(vendor.clone())
                .or_insert_with(|| {
                    let nv = norm(vendor);
                    let cv = choseong(&nv);
                    (nv, cv)
                })
                .clone();
            self.n_vendor.push(nv);
            self.c_vendor.push(cv);
            self.n_path.push(norm(path));
            self.n_rel.push(norm(&rel_path(path, root)));
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// DWG 목록이 든 색인인가(1.15.0 이후 경로색인)
    pub fn has_dwg(&self) -> bool {
        self.dwg_rows.is_some()
    }

    /// DWG 줄만 든 색인(검색용) — 처음 부를 때 만든다. 옛 색인이면 빈 색인.
    pub fn dwg(&self) -> &Index {
        self.dwg_index.get_or_init(|| {
            let mut m = Map::new();
            m.insert("kind".into(), json!("dwg"));
            m.insert("created_at".into(), json!(self.created_at()));
            m.insert("source".into(), json!(self.source()));
            Box::new(Index::new(self.dwg_rows.clone().unwrap_or_default(), m, None).with_times(self.dwg_times.clone(), vec![]))
        })
    }

    pub fn created_at(&self) -> String {
        self.meta.get("created_at").map(str_of).unwrap_or_default()
    }

    pub fn source(&self) -> String {
        let s = self.meta.get("source").map(str_of).unwrap_or_default();
        if s.is_empty() {
            "scan".into()
        } else {
            s
        }
    }

    /// 파일에 쓰는 JSON — 파이썬 판과 같은 키 순서
    pub fn to_json(&self) -> Value {
        let mut out = Map::new();
        for (k, v) in &self.meta {
            if k != "rows" {
                out.insert(k.clone(), v.clone());
            }
        }
        out.insert("schema".into(), json!(SCHEMA));
        out.insert("row_count".into(), json!(self.rows.len()));
        out.insert("rows".into(), Value::Array(self.rows.iter().map(|r| json!(r)).collect()));
        if let Some(d) = &self.dwg_rows {
            out.insert("dwg_count".into(), json!(d.len()));
            out.insert("dwg_rows".into(), Value::Array(d.iter().map(|r| json!(r)).collect()));
        } else {
            out.shift_remove("dwg_count");
        }
        for (k, t) in [("row_times", &self.times), ("dwg_times", &self.dwg_times)] {
            if !t.is_empty() {
                out.insert(k.into(), json!(t));
            }
        }
        Value::Object(out)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn make_index(
    rows: Vec<Row4>,
    roots: &[String],
    rules: &Rules,
    copy_inventory: Option<Value>,
    root_results: Vec<Value>,
    elapsed: f64,
    stats: Value,
    source: &str,
    created_at: Option<String>,
    dwg_rows: Option<Vec<Row4>>,
) -> Index {
    let mut m = Map::new();
    m.insert("schema".into(), json!(SCHEMA));
    m.insert("source".into(), json!(source));
    m.insert("created_at".into(), json!(created_at.unwrap_or_else(super::now_text)));
    m.insert("roots".into(), json!(super::norm_roots(roots)));
    m.insert("rules_stamp".into(), json!(rules_stamp(rules)));
    m.insert("root_results".into(), Value::Array(root_results));
    m.insert("elapsed".into(), json!(super::round_to(elapsed, 2)));
    m.insert("stats".into(), stats);
    if let Some(inv) = copy_inventory {
        m.insert(inventory::KEY.into(), inv);
    }
    Index::new(rows, m, dwg_rows)
}

/// 원자적으로 저장(같은 폴더 임시파일 → 바꿔 끼우기). 색인은 통째 한 벌이라 DrawBOM·DrawBOM_filer 가 거의 같은 때 저장하면 나중 것이 남는다.
pub fn save_index(index: &Index, path: Option<&Path>) -> std::io::Result<PathBuf> {
    let p = match path {
        Some(p) => p.to_path_buf(),
        None => index_path()?,
    };
    let text = serde_json::to_string(&index.to_json()).map_err(std::io::Error::other)?;
    settings::atomic_write_text(&p, &(text + "\n"))?;
    Ok(p)
}

fn looks_path(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with("\\\\") || (b.len() > 2 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
}

/// 경로의 루트 — `roots` 가운데 앞부분이 맞는 가장 긴 것(없으면 빈 값).
fn match_root(path: &str, roots: &[String]) -> String {
    let lp = path.to_lowercase();
    let mut best = String::new();
    for r in roots {
        let rr = paths::win_path(r.trim()).trim_end_matches('\\').to_string();
        if !rr.is_empty() && lp.starts_with(&format!("{}\\", rr.to_lowercase())) && rr.chars().count() > best.chars().count() {
            best = rr;
        }
    }
    best
}

fn nt_basename(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

/// schema 1(옛 도구 캐시) → Index. 칸 뜻을 행마다 확인한다. 검증 수는 `meta["legacy_check"]` 에 남는다.
pub fn index_from_legacy(raw: &Value) -> Index {
    let rows_in = raw.get("rows").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut roots: Vec<String> = raw.get("roots").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
    if roots.is_empty() {
        if let Some(r) = raw.get("root").and_then(|v| v.as_str()) {
            roots = r.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        }
    }
    let roots = super::norm_roots(&roots);
    let mut rows: Vec<Row4> = Vec::new();
    let (mut n_rows, mut name_match, mut root_match, mut server_col, mut bad) = (0u64, 0u64, 0u64, 0u64, 0u64);
    for r in rows_in {
        let Some(cells) = r.as_array().filter(|a| !a.is_empty()) else {
            bad += 1;
            continue;
        };
        let cells: Vec<String> = cells.iter().map(str_of).collect();
        let name = cells[0].clone();
        let path = cells.iter().skip(1).take(2).find(|c| looks_path(c)).map(|c| super::win_path(c)).unwrap_or_default();
        if path.is_empty() {
            bad += 1;
            continue;
        }
        let mut vendor = String::new();
        if let Some((pname, pvendor)) = super::classify_folder(&nt_basename(&path)) {
            if pname == name {
                vendor = pvendor;
                name_match += 1;
            }
        }
        let root = match_root(&path, &roots);
        if !root.is_empty() {
            root_match += 1;
        }
        if cells.len() > 2 && cells[2].starts_with("\\\\") && nt_basename(&cells[2]) == nt_basename(&path) {
            server_col += 1;
        }
        rows.push([name, vendor, path, root]);
        n_rows += 1;
    }
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    let mut meta = Map::new();
    meta.insert("schema".into(), json!(SCHEMA));
    meta.insert("source".into(), json!("legacy"));
    meta.insert("created_at".into(), json!(raw.get("created_at").map(str_of).unwrap_or_default()));
    meta.insert("roots".into(), json!(roots));
    meta.insert("rules_stamp".into(), json!(""));
    meta.insert("legacy_rules_stamp".into(), json!(raw.get("rules_stamp").map(str_of).unwrap_or_default()));
    meta.insert(
        "root_results".into(),
        Value::Array(roots.iter().map(|rt| json!({"root": rt, "ok": true, "reason": "", "carried": 0, "rows": rows.iter().filter(|x| &x[3] == rt).count(), "scanned": 0, "denied": 0})).collect()),
    );
    meta.insert("elapsed".into(), json!(0.0));
    meta.insert("stats".into(), json!({}));
    meta.insert("legacy_check".into(), json!({"rows": n_rows, "name_match": name_match, "root_match": root_match, "server_col": server_col, "bad": bad}));
    Index::new(rows, meta, None)
}

/// JSON → Index (schema 2 또는 1). 모양이 틀리면 Err.
pub fn index_from_json(raw: &Value) -> Result<Index, String> {
    let rows_in = raw.get("rows").and_then(|v| v.as_array());
    let (Some(o), Some(rows_in)) = (raw.as_object(), rows_in) else { return Err("색인 형식이 아닙니다".into()) };
    let schema = raw.get("schema").and_then(|v| v.as_i64());
    if schema == Some(LEGACY_SCHEMA) {
        return Ok(index_from_legacy(raw));
    }
    if schema != Some(SCHEMA) {
        return Err(format!("모르는 색인 형식(schema {})", raw.get("schema").map(|v| v.to_string()).unwrap_or("None".into())));
    }
    let to_rows = |a: &Vec<Value>| -> Vec<Row4> {
        a.iter()
            .filter_map(|r| r.as_array().filter(|x| x.len() >= 3))
            .map(|r| {
                let v: Vec<String> = r.iter().take(4).map(str_of).collect();
                row4(&v)
            })
            .collect()
    };
    let rows = to_rows(rows_in);
    let mut meta = Map::new();
    for (k, v) in o {
        if !["rows", "dwg_rows", "row_times", "dwg_times"].contains(&k.as_str()) {
            meta.insert(k.clone(), v.clone());
        }
    }
    let dwg = raw.get("dwg_rows").and_then(|v| v.as_array()).map(to_rows);
    let times = |k: &str| -> Vec<i64> { raw.get(k).and_then(|v| v.as_array()).map(|a| a.iter().map(|t| t.as_i64().unwrap_or(0)).collect()).unwrap_or_default() };
    Ok(Index::new(rows, meta, dwg).with_times(times("row_times"), times("dwg_times")))
}

/// 파일 하나를 읽는다(schema 2·1). 없거나 깨졌으면 Err. 다른 창이 바꿔 끼우는 순간에는 잠깐 다시 읽는다.
pub fn load_index(path: &Path) -> Result<Index, String> {
    let b = settings::read_bytes_retry(path, None).map_err(|e| format!("{e}"))?;
    let v: Value = serde_json::from_slice(&b).map_err(|e| format!("{e}"))?;
    index_from_json(&v)
}

/// 쓸 색인 — (Index 또는 None, 안내). 새 색인 → 옛 도구 목록 순서로 찾는다.
pub fn load_current(index_file: Option<&Path>, legacy_file: Option<&Path>) -> (Option<Index>, String) {
    let p = match index_file {
        Some(p) => Some(p.to_path_buf()),
        None => index_path().ok(),
    };
    let mut note = String::new();
    if let Some(p) = p.filter(|p| p.is_file()) {
        match load_index(&p) {
            Ok(i) => return (Some(i), String::new()),
            Err(e) => note = format!("색인 파일을 읽지 못했습니다({e})"),
        }
    }
    let lp = match legacy_file {
        Some(p) => Some(p.to_path_buf()),
        None => legacy_path().ok(),
    };
    if let Some(lp) = lp.filter(|p| p.is_file()) {
        match load_index(&lp) {
            Ok(i) => return (Some(i), note),
            Err(e) => {
                let add = format!("옛 목록을 읽지 못했습니다({e})");
                note = if note.is_empty() { add } else { format!("{note} / {add}") };
            }
        }
    }
    (None, note)
}

// ════════════════════════════════════════════════════════════════════════
//  검색
// ════════════════════════════════════════════════════════════════════════
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Field {
    Any,
    Name,
    Vendor,
    Path,
}

fn field_prefix(head: &str) -> Option<Field> {
    match head.to_lowercase().as_str() {
        "제품" | "제품명" | "name" | "n" => Some(Field::Name),
        "업체" | "업체명" | "vendor" | "v" => Some(Field::Vendor),
        "경로" | "path" | "p" => Some(Field::Path),
        _ => None,
    }
}

/// 공백·쉼표로 나눈 검색창 글자 → [(필드, 정규화한 단어, 초성?)]
pub fn parse_query(text: &str) -> Vec<(Field, String, bool)> {
    let mut out = Vec::new();
    for tok in text.replace(',', " ").split_whitespace() {
        let mut field = Field::Any;
        let mut tok = tok;
        if let Some((head, rest)) = tok.split_once(':') {
            if let Some(f) = field_prefix(head.trim()) {
                field = f;
                tok = rest;
            }
        }
        let t = norm(tok);
        if t.is_empty() {
            continue;
        }
        let cho = field != Field::Path && is_choseong_term(&t);
        out.push((field, t, cho));
    }
    out
}

pub const WILDCARD: char = '%';

/// `%` 가 든 단어 — 조각을 왼쪽부터 차례로 찾는다(정규식 되짚기 없음 → 길이에 비례).
pub struct Wild {
    parts: Vec<String>,
}

impl Wild {
    pub fn new(term: &str) -> Wild {
        Wild { parts: term.split(WILDCARD).map(String::from).collect() }
    }

    /// 가운데 조각을 `pos` 부터 `end` 안에서 차례로(가장 왼쪽에) 찾은 뒤 자리. 없으면 None.
    fn mid(&self, s: &str, mut pos: usize, end: usize) -> Option<usize> {
        let n = self.parts.len();
        for part in &self.parts[1..n - 1] {
            let k = s.get(pos..end)?.find(part.as_str())? + pos;
            pos = k + part.len();
        }
        Some(pos)
    }

    fn tail(&self, s: &str, pos: usize) -> bool {
        match self.mid(s, pos, s.len()) {
            Some(p) => s.get(p..).map(|t| t.contains(self.parts[self.parts.len() - 1].as_str())).unwrap_or(false),
            None => false,
        }
    }

    /// 어딘가에 들어 있나(옛 `in`)
    pub fn search(&self, s: &str) -> bool {
        match s.find(self.parts[0].as_str()) {
            Some(k) => self.tail(s, k + self.parts[0].len()),
            None => false,
        }
    }

    /// 앞부분이 맞나(옛 `startswith`)
    pub fn matches(&self, s: &str) -> bool {
        s.starts_with(self.parts[0].as_str()) && self.tail(s, self.parts[0].len())
    }

    /// 전체가 맞나(옛 `==`)
    pub fn fullmatch(&self, s: &str) -> bool {
        let (first, last) = (&self.parts[0], &self.parts[self.parts.len() - 1]);
        if s.len() < first.len() + last.len() || !s.starts_with(first.as_str()) || !s.ends_with(last.as_str()) {
            return false;
        }
        self.mid(s, first.len(), s.len() - last.len()).is_some()
    }
}

pub fn wild_pattern(term: &str) -> Option<Wild> {
    if term.contains(WILDCARD) {
        Some(Wild::new(term))
    } else {
        None
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchResult {
    pub hits: Vec<usize>,
    pub ranks: Vec<u8>,
    /// 과거본인가 — 찾은 것 가운데 이름이 같은 더 최근 수정본이 있다
    pub old: Vec<bool>,
    pub total: usize,
    pub empty: bool,
    pub elapsed_ms: f64,
    pub limit: usize,
}

impl SearchResult {
    pub fn truncated(&self) -> bool {
        self.total > self.hits.len()
    }
}

pub fn clamp_view(v: Option<&Value>) -> i64 {
    let n = match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Bool(b)) => Some(*b as i64),
        _ => None,
    };
    n.map(|n| n.clamp(1, MAX_VIEW_LIMIT)).unwrap_or(DEFAULT_MAX_VIEW)
}

fn test(t: &str, w: &Option<Wild>, s: &str) -> bool {
    match w {
        Some(w) => w.search(s),
        None => s.contains(t),
    }
}

/// 수정 시각이 이만큼(초) 안으로 같으면 같은 판(사본) — 저장 장치마다 시각을 2초 단위로 자르기도 한다
const SAME_TIME: i64 = 2;

/// 찾은 줄을 순위 → 최신순으로 놓는다. 이름이 같은 것끼리(`family`)는 가장 최근 것의 자리에 붙여 최신 → 과거로 늘어놓고, 묶음마다의 가장 최근 시각을 돌려준다.
/// 시각이 없는 색인이면 (순위, 색인 차례) 그대로.
fn newest_first(index: &Index, matched: &mut [(u8, usize)]) -> std::collections::HashMap<u32, i64> {
    let mut newest: std::collections::HashMap<u32, i64> = std::collections::HashMap::new();
    if index.times.is_empty() {
        matched.sort();
        return newest;
    }
    for &(_, i) in matched.iter() {
        if let Some(f) = index.family[i] {
            let e = newest.entry(f).or_insert(0);
            *e = (*e).max(index.times[i]);
        }
    }
    matched.sort_by_cached_key(|&(rank, i)| {
        let t = index.times[i];
        let head = index.family[i].map(|f| newest[&f]).unwrap_or(t);
        (rank, std::cmp::Reverse(head), index.family[i], std::cmp::Reverse(t), i)
    });
    newest
}

fn is_old(index: &Index, newest: &std::collections::HashMap<u32, i64>, i: usize) -> bool {
    let t = index.time(i);
    t > 0 && index.family.get(i).copied().flatten().and_then(|f| newest.get(&f)).is_some_and(|n| n - t > SAME_TIME)
}

/// 색인에서 찾는다. 검색어·경로 포함어가 둘 다 비면 `empty`(결과 없음). 원본 `search`.
pub fn search(index: Option<&Index>, query: &str, path_query: &str, limit: i64) -> SearchResult {
    let t0 = Instant::now();
    let limit = clamp_view(Some(&json!(limit))) as usize;
    let terms: Vec<(Field, String, bool, Option<Wild>)> = parse_query(query).into_iter().map(|(f, t, c)| {
        let w = wild_pattern(&t);
        (f, t, c, w)
    }).collect();
    let pterms: Vec<(String, Option<Wild>)> = path_query.split_whitespace().map(norm).filter(|t| !t.is_empty()).map(|t| {
        let w = wild_pattern(&t);
        (t, w)
    }).collect();
    let ms = |t0: Instant| t0.elapsed().as_secs_f64() * 1000.0;
    let Some(index) = index.filter(|_| !terms.is_empty() || !pterms.is_empty()) else {
        return SearchResult { empty: terms.is_empty() && pterms.is_empty(), limit, elapsed_ms: ms(t0), ..Default::default() };
    };
    let name_terms: Vec<(&str, bool)> = terms.iter().filter(|(f, ..)| matches!(f, Field::Any | Field::Name)).map(|(_, t, c, _)| (t.as_str(), *c)).collect();
    let q_plain: String = name_terms.iter().filter(|(_, c)| !c).map(|(t, _)| *t).collect();
    let q_cho: String = name_terms.iter().filter(|(_, c)| *c).map(|(t, _)| *t).collect();
    let w_plain = wild_pattern(&q_plain);
    let w_cho = wild_pattern(&q_cho);
    let first = name_terms.first().copied();
    let w_first = first.and_then(|f| wild_pattern(f.0));
    let mut matched: Vec<(u8, usize)> = Vec::new();
    for i in 0..index.n_name.len() {
        let np = &index.n_path[i];
        if !pterms.iter().all(|(t, w)| test(t, w, np)) {
            continue;
        }
        let mut path_only = false;
        let mut ok = true;
        for (field, t, cho, w) in &terms {
            if *field == Field::Any {
                let (a, b) = if *cho { (&index.c_name[i], &index.c_vendor[i]) } else { (&index.n_name[i], &index.n_vendor[i]) };
                if test(t, w, a) || test(t, w, b) {
                    continue;
                }
                if test(t, w, &index.n_rel[i]) {
                    path_only = true;
                    continue;
                }
                ok = false;
                break;
            }
            let s = match field {
                Field::Name => {
                    if *cho {
                        &index.c_name[i]
                    } else {
                        &index.n_name[i]
                    }
                }
                Field::Vendor => {
                    if *cho {
                        &index.c_vendor[i]
                    } else {
                        &index.n_vendor[i]
                    }
                }
                _ => np,
            };
            if test(t, w, s) {
                continue;
            }
            ok = false;
            break;
        }
        if !ok {
            continue;
        }
        let rank = if path_only {
            RANK_PATH
        } else if first.is_none() {
            RANK_NAME
        } else {
            let nn = &index.n_name[i];
            let exact_plain = q_cho.is_empty() && match &w_plain {
                Some(w) => w.fullmatch(nn),
                None => *nn == q_plain,
            };
            let exact_cho = q_plain.is_empty() && match &w_cho {
                Some(w) => w.fullmatch(&index.c_name[i]),
                None => index.c_name[i] == q_cho,
            };
            if exact_plain || exact_cho {
                RANK_EXACT
            } else {
                let f = first.unwrap();
                let target = if f.1 { &index.c_name[i] } else { nn };
                let pre = match &w_first {
                    Some(w) => w.matches(target),
                    None => target.starts_with(f.0),
                };
                if pre {
                    RANK_PREFIX
                } else {
                    RANK_NAME
                }
            }
        };
        matched.push((rank, i));
    }
    let newest = newest_first(index, &mut matched);
    let shown = &matched[..matched.len().min(limit)];
    let old = shown.iter().map(|&(_, i)| is_old(index, &newest, i)).collect();
    SearchResult { hits: shown.iter().map(|x| x.1).collect(), ranks: shown.iter().map(|x| x.0).collect(), old, total: matched.len(), empty: false, elapsed_ms: ms(t0), limit }
}

/// 여러 품번 붙여넣기 한 번에 찾는 품번 수 — 원본 `BATCH_MAX` [사용자 2026-12-04]. (DrawBOM 1.45.0 `9b0f8c2`)
pub const BATCH_MAX: usize = 500;
/// `search_many` 줄 순위 — 찾았지만 표 상한으로 줄이 모두 빠진 품번(원본 `CAPPED = -1`)
pub const CAPPED: i8 = -1;

/// 붙여 넣은 여러 줄 → (품번 목록, 넘쳐서 뺀 수). 줄마다 첫 칸(탭 앞 — 엑셀 여러 열 복사)만, 앞뒤 공백을 떼고 빈 칸은 빼고,
/// 대소문자만 다른 품번은 하나로(먼저 나온 표기) [사용자 2026-12-04]. 순서는 첫 줄 순서. 원본 `paste_terms`.
pub fn paste_terms(text: &str, limit: usize) -> (Vec<String>, usize) {
    let mut seen = std::collections::HashSet::new();
    let mut terms: Vec<String> = Vec::new();
    for line in text.split(['\r', '\n']) {
        let t = line.split('\t').next().unwrap_or("").trim();
        if !t.is_empty() && seen.insert(t.to_lowercase()) {
            terms.push(t.to_string());
        }
    }
    let over = terms.len().saturating_sub(limit);
    terms.truncate(limit);
    (terms, over)
}

/// `search_many` 줄 — (품번 번호, 색인 행 번호, 순위). 못 찾은 품번은 (g, None, None), 상한으로 줄이 모두 빠진 품번은 (g, None, Some(CAPPED)).
pub type ManyRow = (usize, Option<usize>, Option<i8>);

/// 품번마다 `search` → (줄, 품번별 결과). 줄은 품번 순, 못 찾은 품번은 한 줄. 찾은 줄은 모두 합쳐 `cap`(기본 `MAX_VIEW_LIMIT`) 개까지,
/// 못 찾은 줄은 늘 남기고 상한으로 줄이 모두 빠진 찾은 품번도 한 줄 [사용자 2026-12-04]. 원본 `search_many`.
/// `step(n, 전체)` 는 품번마다 찾기 전에 부른다(진행 표시·취소) — `false` 를 돌려주면 멈추고 None(원본은 예외로 멈춤).
pub fn search_many(index: Option<&Index>, terms: &[String], path_query: &str, limit: i64, cap: Option<usize>, mut step: Option<&mut dyn FnMut(usize, usize) -> bool>) -> Option<(Vec<ManyRow>, Vec<SearchResult>)> {
    let mut room = cap.unwrap_or(MAX_VIEW_LIMIT as usize);
    let (mut results, mut rows) = (Vec::new(), Vec::new());
    for (g, t) in terms.iter().enumerate() {
        if let Some(f) = step.as_mut() {
            if !f(g, terms.len()) {
                return None;
            }
        }
        let r = search(index, t, path_query, limit);
        let hits: Vec<(usize, u8)> = r.hits.iter().copied().zip(r.ranks.iter().copied()).take(room).collect();
        room -= hits.len();
        if hits.is_empty() {
            rows.push((g, None, if r.hits.is_empty() { None } else { Some(CAPPED) }));
        } else {
            rows.extend(hits.into_iter().map(|(i, k)| (g, Some(i), Some(k as i8))));
        }
        results.push(r);
    }
    Some((rows, results))
}

/// 자연 정렬 키의 한 조각 — 글자 덩어리와 숫자 덩어리가 번갈아 온다(원본 `re.split(r"(\d+)")` 꼴). 숫자는 (자릿수, 글자)로 견줘 크기순
/// (앞의 0 은 뗀다 — 파이썬 `int` 와 같다).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nat {
    Text(String),
    Num(usize, String),
}

/// 자연 정렬 키 — 숫자 덩어리는 크기로(A2 < A10), 대소문자 무시. 원본 `natural_key`.
/// shortcut: 숫자는 ASCII 0-9 만 센다(원본 `\d` 는 다른 문자권의 숫자도 셈), 실제 품번에 안 쓰이면 올릴 일 없음.
pub fn natural_key(text: &str) -> Vec<Nat> {
    let low = text.to_lowercase();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut digits = String::new();
    let flush_num = |digits: &mut String, out: &mut Vec<Nat>| {
        let d = digits.trim_start_matches('0').to_string();
        out.push(Nat::Num(d.len(), d));
        digits.clear();
    };
    for c in low.chars() {
        if c.is_ascii_digit() {
            if digits.is_empty() {
                out.push(Nat::Text(std::mem::take(&mut buf)));
            }
            digits.push(c);
        } else {
            if !digits.is_empty() {
                flush_num(&mut digits, &mut out);
            }
            buf.push(c);
        }
    }
    if !digits.is_empty() {
        flush_num(&mut digits, &mut out);
        out.push(Nat::Text(String::new()));
    } else {
        out.push(Nat::Text(buf));
    }
    out
}

/// 표 줄 순서(원래 줄 번호) — 한 열의 값을 자연 정렬, 같으면 원래 순서(내림차순도 같은 값끼리는 원래 순서). `groups`(줄마다 묶음 번호)를
/// 주면 묶음 순서는 두고 묶음 안에서만. 원본 `sort_order`.
pub fn sort_order<S: AsRef<str>>(values: &[S], desc: bool, groups: Option<&[usize]>) -> Vec<usize> {
    let keys: Vec<Vec<Nat>> = values.iter().map(|v| natural_key(v.as_ref())).collect();
    let mut order: Vec<usize> = (0..values.len()).collect();
    if desc {
        order.sort_by(|&a, &b| keys[b].cmp(&keys[a]));
    } else {
        order.sort_by(|&a, &b| keys[a].cmp(&keys[b]));
    }
    if let Some(g) = groups {
        order.sort_by_key(|&i| g.get(i).copied().unwrap_or(0));
    }
    order
}

// ════════════════════════════════════════════════════════════════════════
//  오래됨
// ════════════════════════════════════════════════════════════════════════
pub fn parse_time(s: &str) -> Option<NaiveDateTime> {
    let t: String = s.trim().chars().take(19).collect();
    NaiveDateTime::parse_from_str(&t, TIME_FMT).ok()
}

#[derive(Debug, Clone, Default)]
pub struct Stale {
    pub stale: bool,
    pub reasons: Vec<String>,
    pub age_days: Option<f64>,
}

/// 다시 훑기를 권할지. `need_dwg`(`[.DWG 검색]` 켬): 색인에 DWG 목록이 없으면 "DWG 목록 없음" 을 더한다.
pub fn staleness(index: &Index, rules: Option<&Rules>, roots: Option<&[String]>, now: NaiveDateTime, stale_days: f64, need_dwg: bool) -> Stale {
    let mut reasons = Vec::new();
    if index.source() == "legacy" {
        reasons.push("옛 도구 목록".to_string());
    }
    let created = parse_time(&index.created_at());
    let mut age = None;
    match created {
        Some(c) => {
            let a = (now - c).num_milliseconds() as f64 / 1000.0 / 86400.0;
            age = Some(a);
            if stale_days != 0.0 && a > stale_days {
                reasons.push(format!("{}일 지남", a as i64));
            }
        }
        None => reasons.push("만든 시각 모름".to_string()),
    }
    if let Some(r) = roots {
        let have: Vec<String> = index.meta.get("roots").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        if roots_key(r) != roots_key(&have) {
            reasons.push("대상 폴더가 바뀜".to_string());
        }
    }
    if let Some(r) = rules {
        if index.source() != "legacy" && rules_stamp(r) != index.meta.get("rules_stamp").map(str_of).unwrap_or_default() {
            reasons.push("규칙이 바뀜".to_string());
        }
    }
    let skipped = index.meta.get("root_results").and_then(|v| v.as_array()).map(|a| a.iter().filter(|m| !m.get("ok").map(|v| v.as_bool() == Some(true) || (!v.is_null() && v.as_bool().is_none())).unwrap_or(false)).count()).unwrap_or(0);
    if skipped > 0 {
        reasons.push(format!("건너뛴 대상 폴더 {skipped}개"));
    }
    if need_dwg && !index.has_dwg() {
        reasons.push(DWG_MISSING.to_string());
    }
    Stale { stale: !reasons.is_empty(), reasons, age_days: age }
}

pub fn age_text(age_days: Option<f64>) -> String {
    match age_days {
        None => String::new(),
        Some(a) if a < 1.0 / 24.0 => "방금".into(),
        Some(a) if a < 1.0 => format!("{}시간 전", (a * 24.0) as i64),
        Some(a) => format!("{}일 전", a as i64),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  훑기 → 색인 저장
// ════════════════════════════════════════════════════════════════════════
pub struct ScanOutcome {
    pub index: Option<Index>,
    pub stats: super::Stats,
    pub elapsed: f64,
    pub cancelled: bool,
    pub skipped: Vec<(String, String)>,
    pub carried: usize,
    pub path: Option<PathBuf>,
}

/// 대상 폴더들을 훑어 색인을 만들고 저장한다. 건너뛴 루트는 이전 색인(`prev`)에 그 루트의 행이 있으면 그대로 옮겨 둔다(`carried`).
/// 취소면 저장하지 않는다. 훑을 수 있는 루트가 없으면 Err.
#[allow(clippy::too_many_arguments)]
pub fn scan(
    roots: &[String],
    rules: &Rules,
    prev: Option<&Index>,
    stop: Option<&AtomicBool>,
    progress: Option<super::ProgressFn>,
    check: &dyn Fn(&str) -> (bool, String),
    save: bool,
    index_file: Option<&Path>,
) -> Result<ScanOutcome, String> {
    let m = super::build_index_multi(roots, rules, stop, progress, check, true, true);
    let stats_json = |s: &super::Stats, m: &super::MultiResult| {
        json!({"scanned": s.scanned, "products": s.products, "excl_class": s.excl_class, "excl_keyword": s.excl_keyword, "denied": s.denied, "dirs_visited": s.dirs_visited,
               "roots_ok": m.roots_ok, "roots_skipped": m.roots_skipped, "dup_paths": m.dup_paths, "dwg": s.dwg, "dwg_dirs": s.dwg_dirs})
    };
    let cancelled = m.cancelled || stop.map(|s| s.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(false);
    let mut out = ScanOutcome { index: None, stats: m.stats.clone(), elapsed: m.elapsed, cancelled, skipped: m.skipped.clone(), carried: 0, path: None };
    if cancelled {
        return Ok(out);
    }
    if m.roots_ok == 0 {
        if m.root_meta.is_empty() {
            return Err("대상 폴더를 고르세요.".into());
        }
        return Err(format!("훑을 수 있는 대상 폴더가 없습니다 — {}", m.skipped.iter().map(|(r, w)| format!("{r}({w})")).collect::<Vec<_>>().join("; ")));
    }
    // 줄과 수정 시각을 짝지어 다룬다(옮겨 담고 다시 늘어놓아도 어긋나지 않게)
    let mut rows: Vec<(Row4, i64)> = m.rows.iter().cloned().zip(m.row_times.iter().copied()).collect();
    let mut dwg: Vec<(Row4, i64)> = m.dwg.iter().flatten().cloned().zip(m.dwg_times.iter().copied()).collect();
    let mut seen: std::collections::HashSet<String> = rows.iter().map(|(r, _)| super::win_path(&r[2]).to_lowercase()).collect();
    let mut dwg_seen: std::collections::HashSet<String> = dwg.iter().map(|(r, _)| super::win_path(&r[2]).to_lowercase()).collect();
    let mut dwg_carried = 0;
    let mut results: Vec<Value> = Vec::new();
    for rm in &m.root_meta {
        let mut rm = rm.clone();
        rm["carried"] = json!(0);
        let ok = rm.get("ok").and_then(|v| v.as_bool()) == Some(true);
        if !ok {
            if let Some(prev) = prev {
                let key = rm.get("root").and_then(|v| v.as_str()).unwrap_or("").to_lowercase();
                let mut c = 0;
                for (i, r) in prev.rows.iter().enumerate() {
                    if r[3].to_lowercase() == key && !seen.contains(&r[2].to_lowercase()) {
                        rows.push((r.clone(), prev.time(i)));
                        seen.insert(r[2].to_lowercase());
                        c += 1;
                    }
                }
                rm["carried"] = json!(c);
                out.carried += c;
                for (i, r) in prev.dwg_rows.iter().flatten().enumerate() {
                    if r[3].to_lowercase() == key && !dwg_seen.contains(&r[2].to_lowercase()) {
                        dwg.push((r.clone(), prev.dwg_times.get(i).copied().unwrap_or(0)));
                        dwg_seen.insert(r[2].to_lowercase());
                        dwg_carried += 1;
                    }
                }
            }
        }
        results.push(rm);
    }
    if out.carried > 0 {
        super::sort_rows(&mut rows);
    }
    if dwg_carried > 0 {
        super::sort_dwg(&mut dwg);
    }
    let (rows, row_times): (Vec<Row4>, Vec<i64>) = rows.into_iter().unzip();
    let (dwg, dwg_times): (Vec<Row4>, Vec<i64>) = dwg.into_iter().unzip();
    let inv = json!({"version": inventory::VERSION, "directories": m.inventory.iter().map(|d| d.to_json()).collect::<Vec<_>>()});
    let idx = make_index(rows, roots, rules, Some(inv), results, m.elapsed, stats_json(&m.stats, &m), "scan", Some(m.created_at.clone()), Some(dwg)).with_times(row_times, dwg_times);
    if save {
        out.path = Some(save_index(&idx, index_file).map_err(|e| format!("색인을 저장하지 못했습니다: {e}"))?);
    }
    out.index = Some(idx);
    Ok(out)
}

// ════════════════════════════════════════════════════════════════════════
//  검색 설정 (설정 drawing_index 섹션)
// ════════════════════════════════════════════════════════════════════════
#[derive(Debug, Clone, PartialEq)]
pub struct SearchSettings {
    pub max_results_view: i64,
    pub stale_days: f64,
    pub recent_queries: Vec<String>,
}

pub fn search_settings_from(sec: &Value) -> SearchSettings {
    let stale = match sec.get("stale_days") {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(DEFAULT_STALE_DAYS),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(DEFAULT_STALE_DAYS),
        Some(Value::Bool(b)) => *b as i64 as f64,
        None => DEFAULT_STALE_DAYS,
        _ => DEFAULT_STALE_DAYS,
    };
    let rq = sec
        .get("recent_queries")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| !s.trim().is_empty()).map(String::from).take(RECENT_MAX).collect())
        .unwrap_or_default();
    SearchSettings { max_results_view: clamp_view(sec.get("max_results_view").or(Some(&json!(DEFAULT_MAX_VIEW)))), stale_days: stale.max(0.0), recent_queries: rq }
}

pub fn load_search_settings(path: Option<&Path>) -> SearchSettings {
    search_settings_from(&settings::get_section(super::SECTION, path))
}

/// 주어진 키만 저장(값은 보정). 목록 키는 통째로 바뀐다.
pub fn save_search_settings(values: &Value, path: Option<&Path>) -> Result<(), settings::Error> {
    let v = search_settings_from(values);
    let mut payload = Map::new();
    if values.get("max_results_view").is_some() {
        payload.insert("max_results_view".into(), json!(v.max_results_view));
    }
    if values.get("stale_days").is_some() {
        payload.insert("stale_days".into(), json!(v.stale_days));
    }
    if values.get("recent_queries").is_some() {
        payload.insert("recent_queries".into(), json!(v.recent_queries));
    }
    if payload.is_empty() {
        return Ok(());
    }
    settings::update_section(super::SECTION, &Value::Object(payload), path).map(|_| ())
}

pub fn load_dwg_search(path: Option<&Path>) -> bool {
    super::load_flag(DWG_KEY, false, path)
}

#[cfg(test)]
pub fn save_dwg_search(on: bool, path: Option<&Path>) -> Result<(), settings::Error> {
    super::save_flag(DWG_KEY, on, path)
}

/// 최근 검색어 — 맨 앞에 넣고 같은 말(대소문자 무시)은 뺀다.
pub fn add_recent(recent: &[String], query: &str, limit: usize) -> Vec<String> {
    let q = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let out: Vec<String> = recent.iter().filter(|x| !x.trim().is_empty()).cloned().collect();
    if q.is_empty() {
        return out.into_iter().take(limit).collect();
    }
    let ql = q.to_lowercase();
    let mut r = vec![q];
    r.extend(out.into_iter().filter(|x| x.to_lowercase() != ql));
    r.truncate(limit);
    r
}
