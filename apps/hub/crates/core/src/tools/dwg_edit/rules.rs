//! 도면 수정 규칙 파일(사용자 설정 폴더/dwgedit/규칙.yaml) 읽기·쓰기·검사 — 원본 `dwgedit/rules.py`.
//!
//! 모양:
//!   레이어: [{이름, 새_이름, 색, 선_종류}]   — 새_이름·색·선_종류 는 비우면 그 항목은 안 바꿈
//!   글자:   [{찾기, 바꾸기, 일치}]           — 일치 = 완전 | 부분, 영문 대소문자 무시 [사용자 2026-11-17]
//! 검사에 걸리면 [`RuleError`](줄마다 "레이어 2번째 줄: 이유" 를 줄바꿈으로 이은 글).
//!
//! 원본과 다른 점: ① 입력은 `serde_json::Value`(원본은 파이썬 dict — 화면이 JSON 으로 넘김, YAML 은 [`load_rules`] 가 Value 로 바꿈).
//! ② PyYAML 은 YAML 1.1 이라 `yes·no·on·off` 를 참·거짓으로 읽어 "글자여야 합니다" 가 되지만 serde_yaml_ng(1.2)는 글자로 읽는다(더 너그러움).
//! ③ 다른 규칙의 바꾸기가 비었을 때 원본은 `changes` 에서 TypeError 로 죽는데 여기서는 그 규칙을 '다시 걸림' 검사에서 뺀다.
//! ④ [`save_rules`] 는 PyYAML `safe_dump(default_flow_style=None)` 과 같은 모양(줄 목록은 블록, 줄 하나는 `{키: 값}` 흐름)으로 쓰되
//! 80칸 줄바꿈은 하지 않는다(읽는 쪽은 둘 다 읽는다).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};
use sha2::{Digest, Sha256};

use crate::paths;
use crate::settings;

pub const LAYER: &str = "레이어";
pub const TEXT: &str = "글자";
pub const LAYER_KEYS: [&str; 4] = ["이름", "새_이름", "색", "선_종류"];
pub const TEXT_KEYS: [&str; 3] = ["찾기", "바꾸기", "일치"];
pub const MODES: [&str; 2] = ["완전", "부분"];
/// 이름을 바꾸지 않는 레이어(대소문자 무시)
pub const KEEP_NAMES: [&str; 2] = ["0", "defpoints"];
/// AutoCAD 레이어 이름에 못 쓰는 글자
pub const BAD_CHARS: &str = "<>/\\\":;?*|,=`";
/// %%c·%%d·%%p·%%u·%%o·%%% (+ %%nnn) — LISP dwe-split 도 이것
pub const CODE_CHARS: &str = "cdpuoCDPUO%";

#[derive(Debug, Clone, PartialEq)]
pub struct RuleError(pub String);

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RuleError {}

/// 레이어 규칙 한 줄(검사를 마친 것). 비운 칸은 None.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerRule {
    #[serde(rename = "이름")]
    pub name: String,
    #[serde(rename = "새_이름")]
    pub new_name: Option<String>,
    #[serde(rename = "색")]
    pub color: Option<i64>,
    #[serde(rename = "선_종류")]
    pub ltype: Option<String>,
}

/// 글자 규칙 한 줄(검사를 마친 것).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextRule {
    #[serde(rename = "찾기")]
    pub find: String,
    #[serde(rename = "바꾸기")]
    pub rep: String,
    /// "완전" | "부분"
    #[serde(rename = "일치")]
    pub mode: String,
}

impl TextRule {
    pub fn full(&self) -> bool {
        self.mode == MODES[0]
    }
}

/// 검사를 마친 규칙 — 원본 `{"레이어": [...], "글자": [...]}`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Rules {
    #[serde(rename = "레이어")]
    pub layers: Vec<LayerRule>,
    #[serde(rename = "글자")]
    pub texts: Vec<TextRule>,
}

pub fn rules_path() -> std::io::Result<PathBuf> {
    Ok(paths::user_root()?.join("dwgedit").join("규칙.yaml"))
}

// ---------- 파이썬 흉내 ----------

/// 파이썬 `str.strip()`/`isspace` 의 공백.
fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn blank_str(s: &str) -> bool {
    s.chars().all(py_space)
}

/// 파이썬 `repr(str)` — 따옴표는 '…'(안에 ' 만 있으면 "…").
pub fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

/// 파이썬 `repr(값)` — 규칙 칸에 들어올 수 있는 JSON 값만.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => py_repr_str(s),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(o) => format!("{{{}}}", o.iter().map(|(k, v)| format!("{}: {}", py_repr_str(k), py_repr(v))).collect::<Vec<_>>().join(", ")),
    }
}

fn is_int(v: &Value) -> bool {
    matches!(v, Value::Number(n) if n.is_i64() || n.is_u64())
}

/// 파이썬 `json.dumps(v, ensure_ascii=False, sort_keys=True)`(기본 구분자 `, `·`: `).
pub fn py_dumps(v: &Value) -> String {
    let mut out = String::new();
    dump(v, &mut out);
    out
}

fn dump_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn dump(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => dump_str(s, out),
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                dump(x, out);
            }
            out.push(']');
        }
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                dump_str(k, out);
                out.push_str(": ");
                dump(&o[*k], out);
            }
            out.push('}');
        }
    }
}

// ---------- 검사 ----------

/// 레이어 이름 비교용 — 글자 찾기와 같은 기준(fold: 영문 A~Z 만 대소문자 무시). LISP 는 dwe-find·dwe-low.
/// AutoCAD 도 영문 밖 글자는 대소문자를 가른다(é·É 레이어가 따로 만들어짐 — 콘솔 확인).
pub fn key(name: &str) -> String {
    fold(name)
}

type Cell = Option<Value>;

fn blank_cell(v: Option<&Value>) -> Cell {
    match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if blank_str(s) => None,
        Some(v) => Some(v.clone()),
    }
}

/// 검사 도중의 한 칸 — 글(이름 따위), 값 그대로(색·일치)
fn as_text(cells: &mut [Cell], idx: &[usize], names: &[&str], at: &str) -> Vec<String> {
    // 글자 칸을 글자로: 정수로 적힌 것(예: 레이어 0)은 글자로 바꾸고, 그 밖의 것은 오류(그 칸은 비운 것으로).
    let mut errs = vec![];
    for (&i, k) in idx.iter().zip(names) {
        let v = cells[i].clone();
        match v {
            Some(ref n) if is_int(n) => cells[i] = Some(Value::String(n.to_string())),
            Some(Value::String(_)) | None => {}
            Some(_) => {
                errs.push(format!("{at}: {}은 글자여야 합니다", k.replace('_', " ")));
                cells[i] = None;
            }
        }
    }
    errs
}

fn text_of(c: &Cell) -> Option<&str> {
    match c {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

/// 규칙 Value 검사·정리. 틀리면 [`RuleError`]. 원본 `validate`.
pub fn validate(data: &Value) -> Result<Rules, RuleError> {
    let empty = Map::new();
    let obj = match data {
        Value::Null => &empty,
        Value::Object(o) => o,
        _ => return Err(RuleError("규칙은 '레이어'·'글자' 두 칸으로 적어야 합니다".into())),
    };
    let mut errs: Vec<String> = obj.keys().filter(|k| k.as_str() != LAYER && k.as_str() != TEXT).map(|k| format!("모르는 칸 '{k}' — '레이어'·'글자'만 씁니다")).collect();
    let mut layer_rows: Vec<[Cell; 4]> = vec![];
    let mut text_rows: Vec<[Cell; 3]> = vec![];
    for (sec, keys) in [(LAYER, &LAYER_KEYS[..]), (TEXT, &TEXT_KEYS[..])] {
        // 없거나 null 만 빈 규칙(false·0·{} 는 거부)
        let rows = match obj.get(sec) {
            None | Some(Value::Null) => vec![],
            Some(Value::Array(a)) => a.clone(),
            Some(_) => {
                errs.push(format!("{sec}: 줄 목록이어야 합니다"));
                continue;
            }
        };
        for (n, row) in rows.iter().enumerate() {
            let n = n + 1;
            let Value::Object(o) = row else {
                errs.push(format!("{sec} {n}번째 줄: 항목과 값으로 적어야 합니다"));
                continue;
            };
            errs.extend(o.keys().filter(|k| !keys.contains(&k.as_str())).map(|k| format!("{sec} {n}번째 줄: 모르는 항목 '{k}'")));
            if sec == LAYER {
                layer_rows.push(std::array::from_fn(|i| blank_cell(o.get(LAYER_KEYS[i]))));
            } else {
                text_rows.push(std::array::from_fn(|i| blank_cell(o.get(TEXT_KEYS[i]))));
            }
        }
    }
    errs.extend(check_layers(&mut layer_rows));
    errs.extend(check_texts(&mut text_rows));
    if !errs.is_empty() {
        return Err(RuleError(errs.join("\n")));
    }
    let s = |c: &Cell| text_of(c).map(str::to_string);
    let layers = layer_rows
        .iter()
        .map(|r| LayerRule {
            name: s(&r[0]).unwrap_or_default(),
            new_name: s(&r[1]),
            color: r[2].as_ref().and_then(Value::as_i64),
            ltype: s(&r[3]),
        })
        .collect();
    let texts = text_rows.iter().map(|r| TextRule { find: s(&r[0]).unwrap_or_default(), rep: s(&r[1]).unwrap_or_default(), mode: s(&r[2]).unwrap_or_default() }).collect();
    Ok(Rules { layers, texts })
}

fn check_layers(rows: &mut [[Cell; 4]]) -> Vec<String> {
    let mut errs = vec![];
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut fin: HashMap<(String, &str), (Value, usize)> = HashMap::new();
    for (i, r) in rows.iter_mut().enumerate() {
        let n = i + 1;
        let at = format!("{LAYER} {n}번째 줄");
        errs.extend(as_text(r, &[0, 1, 3], &["이름", "새_이름", "선_종류"], &at));
        if r[1] == r[0] {
            r[1] = None;
        }
        let Some(name) = text_of(&r[0]).map(str::to_string) else {
            errs.push(format!("{at}: 이름이 비었습니다"));
            continue;
        };
        let new = text_of(&r[1]).map(str::to_string);
        for (idx, k) in [(0, "이름"), (1, "새_이름")] {
            if let Some(t) = text_of(&r[idx]) {
                let mut bad: Vec<char> = t.chars().filter(|c| BAD_CHARS.contains(*c)).collect();
                bad.sort();
                bad.dedup();
                if !bad.is_empty() {
                    errs.push(format!("{at}: {k}에 레이어 이름에 못 쓰는 글자 {} 가 있습니다", bad.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" ")));
                }
            }
        }
        if let Some(first) = seen.get(&key(&name)) {
            errs.push(format!("{at}: 이름 '{name}' 이 {first}번째 줄과 겹칩니다(대소문자 무시)"));
        }
        seen.entry(key(&name)).or_insert(n);
        if new.is_some() && KEEP_NAMES.contains(&key(&name).as_str()) {
            errs.push(format!("{at}: 레이어 '{name}' 은 이름을 바꿀 수 없습니다"));
        }
        let c = r[2].clone();
        if let Some(cv) = &c {
            let ok = matches!(cv, Value::Number(x) if (x.is_i64() || x.is_u64()) && x.as_i64().is_some_and(|v| (1..=255).contains(&v)));
            if !ok {
                errs.push(format!("{at}: 색은 1~255 정수여야 합니다(지금 {})", py_repr(cv)));
            }
        }
        if new.is_none() && c.is_none() && r[3].is_none() {
            errs.push(format!("{at}: 새 이름·색·선 종류가 모두 비어 바꿀 것이 없습니다"));
        }
        let target = key(new.as_deref().unwrap_or(&name));
        for (idx, k) in [(2usize, "색"), (3, "선_종류")] {
            let v = match &r[idx] {
                None => None,
                Some(v) if idx == 2 => Some(v.clone()),
                Some(v) => Some(Value::String(key(v.as_str().unwrap_or("")))),
            };
            if let Some(v) = v {
                let e = fin.entry((target.clone(), k)).or_insert((v.clone(), n));
                if e.0 != v {
                    errs.push(format!("{at}: 레이어 '{}' 의 {}가 {}번째 줄과 다릅니다", new.as_deref().unwrap_or(&name), k.replace('_', " "), e.1));
                }
            }
        }
    }
    let mut renamed: HashMap<String, usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if let (Some(a), Some(_)) = (text_of(&r[0]), text_of(&r[1])) {
            renamed.insert(key(a), i + 1);
        }
    }
    for (i, r) in rows.iter().enumerate() {
        let n = i + 1;
        if let Some(new) = text_of(&r[1]) {
            let at = renamed.get(&key(new)).copied().unwrap_or(n);
            if at != n {
                errs.push(format!("{LAYER} {n}번째 줄: 새 이름 '{new}' 이 {at}번째 줄에서 다시 바뀝니다 — 한 번에 바로 마지막 이름으로 적으세요"));
            }
        }
    }
    errs
}

// ---------- 글자 바꾸기(rulekinds 의 LISP dwe-split·dwe-sub·dwe-apply 와 같은 방식) ----------

/// 영문 대소문자를 무시하고 견주려고 영문만 소문자로(길이 그대로).
pub fn fold(s: &str) -> String {
    s.to_ascii_lowercase()
}

fn codes_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(&format!("%%(?:[{CODE_CHARS}]|[0-9]{{3}})")).expect("CODES"))
}

fn codes_mt_re() -> &'static Regex {
    // 여러 줄 글자는 \P(문단 나눔)도
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(&format!(r"\\P|%%(?:[{CODE_CHARS}]|[0-9]{{3}})")).expect("CODES_MT"))
}

/// (코드인가, 조각)
pub type Piece = (bool, String);

/// 글을 (코드인가, 조각) 목록으로. 코드 조각은 바꾸지 않는다.
pub fn pieces(s: &str, mt: bool) -> Vec<Piece> {
    let re = if mt { codes_mt_re() } else { codes_re() };
    let (mut out, mut i) = (vec![], 0);
    for m in re.find_iter(s) {
        out.push((false, s[i..m.start()].to_string()));
        out.push((true, m.as_str().to_string()));
        i = m.end();
    }
    out.push((false, s[i..].to_string()));
    out
}

/// 여러 줄 글자 원문에 넣을 꼴로(\ { } 가 서식 코드가 되지 않게).
pub fn mtext_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('{', "\\{").replace('}', "\\}")
}

pub fn join(ps: &[Piece], mt: bool) -> String {
    ps.iter().map(|(code, t)| if *code || !mt { t.clone() } else { mtext_escape(t) }).collect()
}

/// 코드 조각 목록 — 견주려고 영문 소문자로(%%C 와 %%c 는 같은 코드).
fn codes_of(ps: &[Piece]) -> Vec<String> {
    ps.iter().filter(|(c, _)| *c).map(|(_, t)| fold(t)).collect()
}

/// old 코드가 new 안에 순서대로 모두 남는가(new 에 더 적은 코드는 상관없음).
fn keeps(old: &[String], new: &[String]) -> bool {
    let mut it = new.iter();
    old.iter().all(|c| it.any(|n| n == c))
}

/// t 안의 find(영문 대소문자 무시)를 모두 rep 로 — 조각 목록으로(rep 에 적은 코드는 코드 조각, 여러 줄 글자는 \P 도).
/// 이미 rep 와 똑같은 곳은 결과가 같아 바뀐 것으로 치지 않는다.
fn sub(t: &str, find: &str, rep: &str, mt: bool) -> Vec<Piece> {
    let (lt, lf) = (fold(t), fold(find));
    let (mut out, mut i) = (vec![], 0usize);
    while let Some(j) = lt[i..].find(&lf).map(|p| p + i) {
        out.push((false, t[i..j].to_string()));
        out.extend(pieces(rep, mt));
        i = j + find.len();
    }
    out.push((false, t[i..].to_string()));
    out
}

/// 붙은 글 조각을 하나로(다음 규칙이 바꿔 넣은 글과 옆 글에 걸쳐 찾게).
fn tidy(ps: Vec<Piece>) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    for (c, t) in ps {
        match out.last_mut() {
            Some(last) if !c && !last.0 => last.1.push_str(&t),
            _ => out.push((c, t)),
        }
    }
    out
}

/// 규칙 하나: 완전 일치는 글 전체(코드 포함)가 찾기와 같을 때 통째로, 부분 일치는 코드 사이 조각 안에서만.
/// 바꿔 넣은 글의 코드는 코드 조각이 된다(뒤 규칙이 바꾸지 않음).
/// 돌려주는 값: (새 조각 목록, 코드를 지웠는가 — 완전 일치가 원래 코드를 순서대로 다 남기지 않음).
pub fn step(rule: &TextRule, ps: Vec<Piece>, mt: bool) -> (Vec<Piece>, bool) {
    if rule.full() {
        if fold(&join(&ps, false)) != fold(&rule.find) {
            return (ps, false);
        }
        let new = pieces(&rule.rep, mt);
        let gone = !keeps(&codes_of(&ps), &codes_of(&new));
        return (new, gone);
    }
    let mut out = vec![];
    for (c, t) in ps {
        if c {
            out.push((c, t));
        } else {
            out.extend(sub(&t, &rule.find, &rule.rep, mt));
        }
    }
    (tidy(out), false)
}

fn run(rows: &[TextRule], s: &str, mt: bool) -> (Vec<Piece>, Vec<bool>, bool) {
    let (mut ps, mut per, mut cut) = (pieces(s, mt), vec![], false);
    for r in rows {
        let before = join(&ps, mt);
        let (new, gone) = step(r, ps, mt);
        per.push(join(&new, mt) != before);
        ps = new;
        cut = cut || gone;
    }
    (ps, per, cut)
}

/// 규칙을 위에서부터 차례로 적용. 돌려주는 값: (바뀐 글, 규칙마다 바꿨는가 목록).
pub fn apply(rows: &[TextRule], s: &str, mt: bool) -> (String, Vec<bool>) {
    let (ps, per, _) = run(rows, s, mt);
    (join(&ps, mt), per)
}

/// 글 안의 코드 조각 목록(%% 코드, 여러 줄 글자는 \P 도) — 순서대로.
pub fn codes(s: &str, mt: bool) -> Vec<String> {
    codes_of(&pieces(s, mt))
}

/// apply 와 같되, 바꾼 글의 코드 목록이 기대(바꾸지 않은 코드 + 바꿔 넣은 글에 적은 코드, 영문 대소문자 무시)와
/// 다르거나(바꾼 글과 주변 % 가 합쳐 새 코드가 생김) 완전 일치가 원래 코드를 지우거나 바꿨으면 바꾸지 않는다.
/// 돌려주는 값: (글, 규칙마다 바꿨는가, 코드 때문에 못 바꿨는가).
pub fn replace(rows: &[TextRule], s: &str, mt: bool) -> (String, Vec<bool>, bool) {
    let (ps, per, cut) = run(rows, s, mt);
    let new = join(&ps, mt);
    if new != s && (cut || codes(&new, mt) != codes_of(&ps)) {
        return (s.to_string(), vec![false; rows.len()], true);
    }
    (new, per, false)
}

/// 규칙 하나가 (한 줄 글자로 본) s 를 바꾸는가.
pub fn changes(rule: &TextRule, s: &str) -> bool {
    join(&step(rule, pieces(s, false), false).0, false) != s
}

fn check_texts(rows: &mut [[Cell; 3]]) -> Vec<String> {
    let mut errs = vec![];
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (i, r) in rows.iter_mut().enumerate() {
        let n = i + 1;
        let at = format!("{TEXT} {n}번째 줄");
        errs.extend(as_text(r, &[0, 1], &["찾기", "바꾸기"], &at));
        for (idx, k) in [(0, "찾기"), (1, "바꾸기")] {
            if text_of(&r[idx]).is_some_and(|t| t.contains('\n') || t.contains('\r')) {
                errs.push(format!("{at}: {k}에 줄바꿈은 쓸 수 없습니다"));
            }
        }
        let (find, rep) = (text_of(&r[0]).map(str::to_string), text_of(&r[1]).map(str::to_string));
        match &find {
            None => errs.push(format!("{at}: 찾을 글자가 비었습니다")),
            Some(f) => {
                if let Some(first) = seen.get(&fold(f)) {
                    errs.push(format!("{at}: 찾을 글자 '{f}' 가 {first}번째 줄과 겹칩니다(영문 대소문자 무시)"));
                } else {
                    seen.insert(fold(f), n);
                }
            }
        }
        match &rep {
            None => errs.push(format!("{at}: 바꿀 글자가 비었습니다")),
            Some(p) if Some(p) == find.as_ref() => errs.push(format!("{at}: 찾을 글자와 바꿀 글자가 같습니다")),
            Some(p) => {
                if pieces(p, false).iter().any(|(c, t)| !c && t.contains("%%")) {
                    errs.push(format!("{at}: 바꿀 글자의 특수 기호 코드는 %%c·%%d·%%p·%%u·%%o·%%%·%%숫자 세 자리만 씁니다"));
                }
            }
        }
        let mode_ok = r[2].as_ref().and_then(Value::as_str).is_some_and(|m| MODES.contains(&m));
        if !mode_ok {
            errs.push(format!("{at}: 일치는 '완전' 또는 '부분'이어야 합니다(지금 {})", py_repr(r[2].as_ref().unwrap_or(&Value::Null))));
        }
    }
    let as_rule = |r: &[Cell; 3]| -> Option<TextRule> {
        Some(TextRule { find: text_of(&r[0])?.to_string(), rep: text_of(&r[1])?.to_string(), mode: r[2].as_ref()?.as_str().filter(|m| MODES.contains(m))?.to_string() })
    };
    let ok: Vec<(usize, TextRule)> = rows.iter().enumerate().filter_map(|(i, r)| as_rule(r).map(|x| (i + 1, x))).collect();
    for (i, r) in rows.iter().enumerate() {
        let (find, rep) = (text_of(&r[0]), text_of(&r[1]));
        if let Some(rep) = rep.filter(|p| Some(*p) != find) {
            if let Some((m, _)) = ok.iter().find(|(_, o)| changes(o, rep)) {
                errs.push(format!("{TEXT} {}번째 줄: 바꾼 글자 '{rep}' 가 {m}번째 줄 규칙에 다시 걸립니다", i + 1));
            }
        }
    }
    errs
}

// ---------- 파일 ----------

fn yaml_to_json(v: serde_yaml_ng::Value) -> Value {
    use serde_yaml_ng::Value as Y;
    match v {
        Y::Null => Value::Null,
        Y::Bool(b) => Value::Bool(b),
        Y::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(i.into())
            } else if let Some(u) = n.as_u64() {
                Value::Number(u.into())
            } else {
                n.as_f64().and_then(Number::from_f64).map(Value::Number).unwrap_or(Value::Null)
            }
        }
        Y::String(s) => Value::String(s),
        Y::Sequence(a) => Value::Array(a.into_iter().map(yaml_to_json).collect()),
        Y::Mapping(m) => {
            let mut o = Map::new();
            for (k, v) in m {
                let key = match k {
                    Y::String(s) => s,
                    Y::Null => "None".to_string(),
                    Y::Bool(true) => "True".to_string(),
                    Y::Bool(false) => "False".to_string(),
                    Y::Number(n) => n.to_string(),
                    other => format!("{other:?}"),
                };
                o.insert(key, yaml_to_json(v));
            }
            Value::Object(o)
        }
        Y::Tagged(t) => yaml_to_json(t.value),
    }
}

/// 규칙 파일을 읽어 검사한 값. 파일이 없으면 빈 규칙. 못 읽거나 틀리면 [`RuleError`]. 원본 `load_rules`.
pub fn load_rules(path: Option<&Path>) -> Result<Rules, RuleError> {
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => rules_path().map_err(|e| RuleError(format!("규칙 파일을 읽지 못했습니다: {e}")))?,
    };
    if !path.is_file() {
        return Ok(Rules::default());
    }
    let read = |path: &Path| -> Result<Value, String> {
        let bytes = settings::read_bytes_retry(path, None).map_err(|e| e.to_string())?;
        let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_yaml_ng::from_str::<serde_yaml_ng::Value>(&text).map(yaml_to_json).map_err(|e| e.to_string())
    };
    match read(&path) {
        Ok(data) => validate(&data),
        Err(e) => Err(RuleError(format!("규칙 파일을 읽지 못했습니다({}): {e}", path.display()))),
    }
}

/// YAML 글자 값(PyYAML 가 같은 글로 되읽도록 보수적으로 — 영문·한글 글자로 시작하는 단순한 글만 따옴표 없이).
fn yaml_scalar(s: &str) -> String {
    let plain_ok = s.chars().next().is_some_and(char::is_alphabetic)
        && s.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.'))
        && !s.ends_with(' ')
        && !s.contains("  ")
        && !matches!(s.to_ascii_lowercase().as_str(), "yes" | "no" | "true" | "false" | "on" | "off" | "null" | "y" | "n");
    if plain_ok {
        return s.to_string();
    }
    if s.chars().any(|c| (c as u32) < 0x20 || c as u32 == 0x7f || c == '\u{85}' || c == '\u{2028}' || c == '\u{2029}') {
        let mut o = String::from("\"");
        for c in s.chars() {
            match c {
                '"' => o.push_str("\\\""),
                '\\' => o.push_str("\\\\"),
                '\n' => o.push_str("\\n"),
                '\r' => o.push_str("\\r"),
                '\t' => o.push_str("\\t"),
                c if (c as u32) < 0x20 || c as u32 == 0x7f => o.push_str(&format!("\\x{:02x}", c as u32)),
                c if matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}') => o.push_str(&format!("\\u{:04x}", c as u32)),
                c => o.push(c),
            }
        }
        o.push('"');
        return o;
    }
    format!("'{}'", s.replace('\'', "''"))
}

/// 저장할 YAML 글 — `yaml.safe_dump(rows, allow_unicode=True, sort_keys=False, default_flow_style=None)` 과 같은 모양.
pub fn dump_rules(rules: &Rules) -> String {
    let mut out = String::new();
    out.push_str(LAYER);
    if rules.layers.is_empty() {
        out.push_str(": []\n");
    } else {
        out.push_str(":\n");
        for r in &rules.layers {
            let mut cells = vec![format!("{}: {}", LAYER_KEYS[0], yaml_scalar(&r.name))];
            if let Some(n) = &r.new_name {
                cells.push(format!("{}: {}", LAYER_KEYS[1], yaml_scalar(n)));
            }
            if let Some(c) = r.color {
                cells.push(format!("{}: {c}", LAYER_KEYS[2]));
            }
            if let Some(l) = &r.ltype {
                cells.push(format!("{}: {}", LAYER_KEYS[3], yaml_scalar(l)));
            }
            out.push_str(&format!("- {{{}}}\n", cells.join(", ")));
        }
    }
    out.push_str(TEXT);
    if rules.texts.is_empty() {
        out.push_str(": []\n");
    } else {
        out.push_str(":\n");
        for r in &rules.texts {
            out.push_str(&format!("- {{{}: {}, {}: {}, {}: {}}}\n", TEXT_KEYS[0], yaml_scalar(&r.find), TEXT_KEYS[1], yaml_scalar(&r.rep), TEXT_KEYS[2], yaml_scalar(&r.mode)));
        }
    }
    out
}

/// 검사한 뒤 저장(틀리면 [`RuleError`] — 저장하지 않음). 돌려주는 값: 저장한 파일 경로. 원본 `save_rules`.
pub fn save_rules(data: &Value, path: Option<&Path>) -> Result<PathBuf, RuleError> {
    let rules = validate(data)?;
    let path = match path {
        Some(p) => p.to_path_buf(),
        None => rules_path().map_err(|e| RuleError(e.to_string()))?,
    };
    settings::atomic_write_text(&path, &dump_rules(&rules)).map_err(|e| RuleError(e.to_string()))?;
    Ok(path)
}

fn fingerprint_of(rows: Vec<Value>) -> String {
    let digest = Sha256::digest(py_dumps(&Value::Array(rows)).as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect::<String>()[..16].to_string()
}

/// 레이어 규칙 줄 목록의 지문(내용 해시) — 상태 파일에 적어 다른 규칙으로 이어 하지 않게. 원본 `fingerprint`.
pub fn fingerprint_layers(rows: &[LayerRule]) -> String {
    fingerprint_of(rows.iter().map(|r| serde_json::to_value(r).unwrap_or(Value::Null)).collect())
}

/// 글자 규칙 줄 목록의 지문.
pub fn fingerprint_texts(rows: &[TextRule]) -> String {
    fingerprint_of(rows.iter().map(|r| serde_json::to_value(r).unwrap_or(Value::Null)).collect())
}
