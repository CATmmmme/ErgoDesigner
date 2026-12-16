//! 도면 복사(W3) — 규칙·자료. 원본: core/drawing_path.py(옛 MDesign `tools/drawing_path_gui.py` 의 화면 없는 로직), drawing_inventory.py.
//! 화면 쪽 명령은 `crates/hub-plugin/src/tools/drawing_path.rs`, 화면은 `web/js/tools/drawing_path.js`.
//!
//! 1단계 [`process::process`] : 엑셀 도면번호 열을 읽어 검색 폴더에서 파일을 찾고, 경로를 기록하고(하이퍼링크), 엑셀 옆 폴더로 복사한다.
//! 2단계 [`process::distribute`] : 작업 폴더의 파일을 분류명칭별 지정 폴더로 복사한다.
//!
//! 규칙(매칭 단계 완전→이름→정규화→앞부분→부분, 정규화, 머리글 30행 탐색, 빈 행 300개 연속이면 끝, 저장 이름 `_경로추가`·`_분류완료`)은
//! 옛 도구 그대로다. 사용자 조항(2026-09-29) 두 개 — O000=O00 동등, 끝 영문자 1자 빼고 재검색 — 는 옛 단계로 못 찾았을 때만 쓴다.
//! 엑셀 고쳐 쓰기는 [`xlsx`] 모듈(zip 안 XML 을 좁게 고침 — 서식·수식·다른 시트를 그대로 둔다).

pub mod index;
pub mod process;
pub mod ui;
pub mod xlsx;

#[cfg(test)]
mod inventory_tests;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::py::truthy;

use crate::tools::drawing_index::{basename, dirname, is_sep, join, win_path};

// ---------------------------------------------------------------------------
// 화면 콤보 표시문구 <-> 내부값 (옛 도구 그대로)
// ---------------------------------------------------------------------------
pub const DUP_LABELS: [(&str, &str); 3] = [("최초본 1개만 유지", "keep_first"), ("이름(1) 로 둘 다 보관", "rename"), ("나중 파일로 덮어쓰기", "overwrite")];
pub const EXCL_LABELS: [(&str, &str); 2] = [("검색에서 제외 (권장)", "search"), ("복사만 제외 (경로는 표시)", "copy")];
pub const PATH_LABELS: [(&str, &str); 2] = [("파일 전체 경로", "file"), ("폴더 경로", "folder")];

pub const NOT_FOUND_TEXT: &str = "※ 파일 없음";
pub const DEFAULT_HEADER: &str = "도면번호";
pub const DEFAULT_WRITE_COL: &str = "K";
pub const DEFAULT_COPY_DIR: &str = "도면파일";
pub const DEFAULT_CLASS_COL: &str = "I";
/// 분류 배포 창의 기본 콤보("나중 파일로 덮어쓰기")
pub const CLASSIFY_DEFAULT_DUP: &str = "overwrite";
pub const HEADER_SCAN_ROWS: u32 = 30;
pub const BLANK_ROWS_STOP: u32 = 300;
/// 분류 배포 제외 단어 일치 방식(사용자 요청 2026-09-29) — "partial": 분류명칭에 그 단어가 들어 있으면 제외 / "exact": 같으면 제외.
/// 임시 기본값은 부분 일치(원본 그대로 — 사용자 확인 대기).
pub const CLASS_EXCL_MATCH: &str = "partial";

/// 내부값 -> 표시문구(콤보 초기값). 모르는 값이면 첫 문구.
pub fn label_of(labels: &[(&'static str, &'static str)], value: &str) -> &'static str {
    labels.iter().find(|(_, v)| *v == value).map(|(k, _)| *k).unwrap_or(labels[0].0)
}

/// 내부값이면 그대로, 표시문구면 내부값으로, 아니면 기본값.
fn code(labels: &[(&'static str, &'static str)], value: Option<&Value>, default: &str) -> String {
    let s = match value {
        Some(Value::String(s)) => s.as_str(),
        _ => return default.to_string(),
    };
    if labels.iter().any(|(_, v)| *v == s) {
        return s.to_string();
    }
    labels.iter().find(|(k, _)| *k == s).map(|(_, v)| v.to_string()).unwrap_or_else(|| default.to_string())
}

// ---------------------------------------------------------------------------
// 파이썬 값 읽기 도우미 — `bool(x)`·`str(x or "")`
// ---------------------------------------------------------------------------
fn get_bool(o: &Value, key: &str, default: bool) -> bool {
    o.get(key).map(truthy).unwrap_or(default)
}

pub(crate) fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        other => other.to_string(),
    }
}

/// `str(x or "")` — 거짓 값은 빈 글자
fn or_empty(o: &Value, key: &str) -> String {
    match o.get(key) {
        Some(v) if truthy(v) => py_str(v),
        _ => String::new(),
    }
}

/// `g(key) or default` 꼴 — 거짓이면 기본값
fn or_default(o: &Value, key: &str, default: &str) -> String {
    let s = or_empty(o, key);
    if s.is_empty() {
        default.to_string()
    } else {
        s
    }
}

// ---------------------------------------------------------------------------
// 대체 문구(1.0.0) — 찾을 문구 A ↔ 대체 B. 원래 도번으로 못 찾으면 규칙을 적용한 후보로 다시 찾는다.
//   항목 {"a", "b", "mode": "both"(양방향 같음)|"a2b"(A→B 한 방향 치환), "ic": 대소문자 무시, "on", "memo"}
//   A 가 숫자로 끝나면 바로 뒤에 숫자가 오는 자리는 바꾸지 않는다(O000 이 O0000 의 앞부분에 걸리지 않게 — 조항 1 경계).
//   바꾼 글자는 찾은 자리의 대소문자를 따른다(모두 소문자 → 소문자, 모두 대문자 → 대문자).
// ---------------------------------------------------------------------------
pub const SUBST_MAX: usize = 100;
pub const TAG_SUBST: &str = "·대체:";
pub const TAG_O_EQUIV: &str = "·대체:O000=O00";
pub const TAG_ALPHA_DROP: &str = "·끝알파벳제외";
pub const NOTE_O_EQUIV: &str = "대체 O000=O00 로 찾음";
pub const NOTE_ALPHA_DROP: &str = "끝 알파벳 제외로 찾음";
/// 경로 칸 메모 머리(이 머리의 메모만 지우고 다시 쓴다)
pub const NOTE_PREFIX: &str = "[도면 복사] ";

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Subst {
    pub a: String,
    pub b: String,
    /// "both" | "a2b"
    pub mode: String,
    pub ic: bool,
    pub on: bool,
    pub memo: String,
}

pub fn default_subst() -> Vec<Subst> {
    vec![Subst { a: "O000".into(), b: "O00".into(), mode: "both".into(), ic: true, on: true, memo: "영문 O 뒤 0 셋 = 0 둘(조항 1, 2026-09-29)".into() }]
}

/// 설정 값 → 대체 문구 목록(틀린 항목은 뺀다). `None`(설정 없음)이면 기본 항목.
pub fn norm_subst(rules: Option<&Value>) -> Vec<Subst> {
    let Some(rules) = rules.filter(|v| !v.is_null()) else { return default_subst() };
    let mut out = Vec::new();
    for r in rules.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        if !r.is_object() {
            continue;
        }
        let (a, b) = (or_empty(r, "a"), or_empty(r, "b"));
        if a.is_empty() || a == b {
            continue;
        }
        let mode = match r.get("mode").and_then(|v| v.as_str()) {
            Some(m @ ("both" | "a2b")) => m.to_string(),
            _ => "both".to_string(),
        };
        out.push(Subst { a, b, mode, ic: get_bool(r, "ic", true), on: get_bool(r, "on", true), memo: or_empty(r, "memo") });
    }
    out.truncate(SUBST_MAX);
    out
}

pub fn subst_tag(a: &str, b: &str, mode: &str) -> String {
    if mode == "both" {
        format!("{TAG_SUBST}{a}={b}")
    } else {
        format!("{TAG_SUBST}{a}→{b}")
    }
}

fn case_like(src: &str, rep: &str) -> String {
    let letters: Vec<char> = src.chars().filter(|c| c.is_alphabetic()).collect();
    if !letters.is_empty() && letters.iter().all(|c| c.is_lowercase()) {
        return rep.to_lowercase();
    }
    if !letters.is_empty() && letters.iter().all(|c| c.is_uppercase()) {
        return rep.to_uppercase();
    }
    rep.to_string()
}

fn char_eq(x: char, y: char, ic: bool) -> bool {
    x == y || (ic && x.to_lowercase().eq(y.to_lowercase()))
}

/// 파이썬 `re.sub(re.escape(a) + (r"(?!\d)" if a[-1:].isdigit() else ""), lambda m: _case_like(m.group(0), b), text, flags=IGNORECASE if ic)`
fn replace(text: &str, a: &str, b: &str, ic: bool) -> String {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = a.chars().collect();
    let guard = p.last().map(|c| c.is_numeric()).unwrap_or(false);
    let mut out = String::new();
    let mut i = 0;
    while i < t.len() {
        if i + p.len() <= t.len() && p.iter().enumerate().all(|(j, c)| char_eq(t[i + j], *c, ic)) && !(guard && t.get(i + p.len()).map(|c| c.is_numeric()).unwrap_or(false)) {
            let m: String = t[i..i + p.len()].iter().collect();
            out.push_str(&case_like(&m, b));
            i += p.len();
        } else {
            out.push(t[i]);
            i += 1;
        }
    }
    out
}

/// 대체 문구로 바꾼 변형 [(변형, 표시)] — 켠 항목 순서, 양방향이면 A→B 다음 B→A(원문과 다른 것만, 중복 없음).
pub fn subst_variants(text: &str, rules: &[Subst]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(text.to_string());
    for r in rules {
        if !r.on {
            continue;
        }
        let mut pairs = vec![(r.a.as_str(), r.b.as_str())];
        if r.mode == "both" {
            pairs.push((r.b.as_str(), r.a.as_str()));
        }
        let tag = subst_tag(&r.a, &r.b, &r.mode);
        for (a, b) in pairs {
            let v = replace(text, a, b, r.ic);
            if seen.insert(v.clone()) {
                out.push((v, tag.clone()));
            }
        }
    }
    out
}

/// 조항 1 — "O000"->"O00", "O00"->"O000" 로 바꾼 변형(원문과 다른 것만, 순서 유지). 기본 대체 항목과 같다.
#[cfg(test)]
pub fn o_variants(text: &str) -> Vec<String> {
    subst_variants(text, &default_subst()).into_iter().map(|(v, _)| v).collect()
}

/// 조항 2 — 영문자 한 글자로 끝나면 그 한 글자만 뺀 도번, 아니면 None.
pub fn drop_last_alpha(key: &str) -> Option<String> {
    let s = key.trim();
    let last = s.chars().last()?;
    if !last.is_ascii_alphabetic() {
        return None;
    }
    let k: String = s.chars().take(s.chars().count() - 1).collect();
    let k = k.trim().to_string();
    if k.is_empty() {
        None
    } else {
        Some(k)
    }
}

/// 매칭 방식 -> 추가 규칙 표시 문구 목록(없으면 []) — "대체 A=B 로 찾음"·"끝 알파벳 제외로 찾음".
pub fn match_notes(how: &str) -> Vec<String> {
    let mut notes = Vec::new();
    for part in how.split('·').skip(1) {
        if let Some(rest) = part.strip_prefix("대체:") {
            notes.push(format!("대체 {rest} 로 찾음"));
        }
    }
    if how.contains(TAG_ALPHA_DROP) {
        notes.push(NOTE_ALPHA_DROP.to_string());
    }
    notes
}

// ---------------------------------------------------------------------------
// 설정 → cfg (옛 App._cfg / ClassifyWindow._cfg·_load_map 의 보정)
// ---------------------------------------------------------------------------
/// 복사기 전용 제외 단어 — 두 목록과 구판 왕복용 합집합 사본
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Exclusion {
    pub exact: Vec<String>,
    pub contains: Vec<String>,
    pub kws: String,
    pub kws_last_written: String,
}

/// 키워드 칸 -> 단어 목록. `|` 로 구분하고 쉼표도 같은 구분자(`excl_kws` 와 같은 규칙).
pub fn split_kws(text: &str) -> Vec<String> {
    text.replace(',', "|").split('|').map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect()
}

fn words(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => split_kws(s),
        Some(Value::Array(a)) => a.iter().map(|k| py_str(k).trim().to_string()).filter(|k| !k.is_empty()).collect(),
        _ => vec![],
    }
}

/// 복사기 전용 두 목록과 구판 왕복용 합집합 사본. 원본 `exclusion_cfg`.
pub fn exclusion_cfg(section: &Value) -> Exclusion {
    let mut exact = words(section.get("excl_exact"));
    let mut contains = words(section.get("excl_contains").or_else(|| section.get("excl_kws")));
    if let Some(lw) = section.get("excl_kws_last_written") {
        if section.get("excl_kws") != Some(lw) {
            let legacy = words(section.get("excl_kws"));
            let exact_names: HashSet<String> = exact.iter().map(|w| casefold(w)).collect();
            exact = legacy.iter().filter(|w| exact_names.contains(&casefold(w))).cloned().collect();
            contains = legacy.iter().filter(|w| !exact_names.contains(&casefold(w))).cloned().collect();
        }
    }
    let mut seen = HashSet::new();
    let mirror: Vec<String> = exact.iter().chain(contains.iter()).filter(|w| seen.insert((*w).clone())).cloned().collect();
    let mirror = mirror.join("|");
    Exclusion { exact, contains, kws: mirror.clone(), kws_last_written: mirror }
}

fn casefold(s: &str) -> String {
    s.to_lowercase().replace('ß', "ss")
}

/// `process` 가 쓰는 cfg
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessCfg {
    pub excel: String,
    pub sheet: String,
    pub dirs: Vec<String>,
    pub recursive: bool,
    pub exts: String,
    pub header_text: String,
    pub source_col: String,
    pub write_col: String,
    pub status_col: String,
    /// "file" | "folder"
    pub path_type: String,
    pub hyperlink: bool,
    pub strip_paren: bool,
    pub skip_if_filled: bool,
    pub overwrite_excel: bool,
    pub not_found: String,
    pub do_copy: bool,
    pub copy_dir: String,
    /// "keep_first" | "rename" | "overwrite"
    pub dup_action: String,
    pub copy_all: bool,
    pub excl: Exclusion,
    /// "search" | "copy"
    pub excl_mode: String,
    pub subst: Vec<Subst>,
}

/// `drawing_path` 섹션 -> `process` 가 쓰는 cfg. 옛 `App._cfg` 의 보정을 한다.
pub fn process_cfg(section: &Value) -> ProcessCfg {
    let g = |k: &str| section.get(k);
    ProcessCfg {
        excel: or_empty(section, "excel").trim().trim_matches('"').to_string(),
        sheet: or_empty(section, "sheet"),
        dirs: section.get("dirs").and_then(|v| v.as_array()).map(|a| a.iter().filter(|d| truthy(d)).map(py_str).collect()).unwrap_or_default(),
        recursive: get_bool(section, "recursive", true),
        exts: or_empty(section, "exts"),
        header_text: or_default(section, "header_text", DEFAULT_HEADER),
        source_col: or_empty(section, "source_col"),
        write_col: or_default(section, "write_col", DEFAULT_WRITE_COL),
        status_col: or_empty(section, "status_col"),
        path_type: code(&PATH_LABELS, g("path_type"), "file"),
        hyperlink: get_bool(section, "hyperlink", true),
        strip_paren: get_bool(section, "strip_paren", true),
        skip_if_filled: get_bool(section, "skip_if_filled", false),
        overwrite_excel: get_bool(section, "overwrite_excel", false),
        not_found: or_default(section, "not_found", NOT_FOUND_TEXT),
        do_copy: get_bool(section, "do_copy", true),
        copy_dir: or_default(section, "copy_dir", DEFAULT_COPY_DIR),
        dup_action: code(&DUP_LABELS, g("dup_action"), "keep_first"),
        copy_all: get_bool(section, "copy_all", false),
        excl: exclusion_cfg(section),
        excl_mode: code(&EXCL_LABELS, g("excl_mode"), "search"),
        subst: norm_subst(g("subst")),
    }
}

/// 분류 배포의 날짜 폴더 기본값(옛 도구: 오늘 `%m%d`)
pub fn default_date_dir() -> String {
    chrono::Local::now().format("%m%d").to_string()
}

/// `distribute` 가 쓰는 cfg
#[derive(Debug, Clone, PartialEq)]
pub struct DistributeCfg {
    pub excel: String,
    pub work_dir: String,
    pub source_col: String,
    pub class_col: String,
    pub path_col: String,
    pub result_col: String,
    pub header_text: String,
    pub strip_paren: bool,
    pub dup_action: String,
    pub overwrite_excel: bool,
    pub date_dir: String,
    pub work_recursive: bool,
    pub class_excl_kws: String,
}

/// `drawing_path`·`classify` 섹션 -> `distribute` 가 쓰는 cfg. 옛 `ClassifyWindow._load_map`·`_cfg` 의 보정:
/// 작업 폴더가 비면 `엑셀 폴더/copy_dir`, 경로 열이 비면 `write_col`(없으면 K), 도면번호 열이 비면 E, 분류 열이 비면 I,
/// 날짜 폴더 기본은 오늘 `%m%d`, 중복 처리 기본은 `overwrite`. `header_text`·`strip_paren`·`overwrite_excel` 은 1단계 설정을 따른다.
pub fn distribute_cfg(drawing_path: &Value, classify: &Value, date_dir: Option<&str>, dup_action: Option<&str>, excel: Option<&str>) -> DistributeCfg {
    let dp = process_cfg(drawing_path);
    let ex = excel.map(|s| s.to_string()).unwrap_or_else(|| dp.excel.clone()).trim().trim_matches('"').to_string();
    let mut work = win_path(or_empty(classify, "work_dir").trim().trim_matches('"'));
    if work.is_empty() {
        work = if ex.is_empty() { String::new() } else { join(&dirname(&ex), &dp.copy_dir) };
    }
    let path_col = {
        let c = or_empty(classify, "path_col");
        if !c.is_empty() {
            c
        } else if !dp.write_col.is_empty() {
            dp.write_col.clone()
        } else {
            DEFAULT_WRITE_COL.to_string()
        }
    };
    DistributeCfg {
        excel: ex,
        work_dir: work,
        source_col: if dp.source_col.is_empty() { "E".into() } else { dp.source_col.clone() },
        class_col: or_default(classify, "class_col", DEFAULT_CLASS_COL),
        path_col,
        result_col: or_empty(classify, "result_col"),
        header_text: dp.header_text.clone(),
        strip_paren: dp.strip_paren,
        dup_action: code(&DUP_LABELS, dup_action.map(|s| Value::String(s.into())).as_ref(), CLASSIFY_DEFAULT_DUP),
        overwrite_excel: dp.overwrite_excel,
        date_dir: date_dir.map(|s| s.to_string()).unwrap_or_else(default_date_dir),
        work_recursive: false,
        class_excl_kws: or_empty(classify, "class_excl_kws"),
    }
}

/// `classify["class_map"]` -> 분류명칭->폴더(빈 값 제외, 경로는 `win_path` 정규화). 키 순서를 지킨다.
pub fn class_map_of(classify: &Value) -> Vec<(String, String)> {
    let Some(m) = classify.get("class_map").and_then(|v| v.as_object()) else { return vec![] };
    m.iter().filter(|(_, v)| truthy(v) && !py_str(v).trim().is_empty()).map(|(k, v)| (k.clone(), win_path(&py_str(v)))).collect()
}

// ---------------------------------------------------------------------------
// 핵심 로직 (옛 도구 그대로)
// ---------------------------------------------------------------------------
/// 파이썬 `normalize` — 소문자 + 글자·숫자만
pub fn normalize(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn is_open(c: char) -> bool {
    c == '(' || c == '（'
}

fn is_close(c: char) -> bool {
    c == ')' || c == '）'
}

/// `[\(（][^\(（\)）]*[\)）]` 를 더 안 나올 때까지 지우고 공백을 하나로 모은다.
pub fn strip_paren(text: &str) -> String {
    let mut s: Vec<char> = text.chars().collect();
    loop {
        let mut out: Vec<char> = Vec::with_capacity(s.len());
        let mut i = 0;
        let mut changed = false;
        while i < s.len() {
            if is_open(s[i]) {
                let mut j = i + 1;
                while j < s.len() && !is_open(s[j]) && !is_close(s[j]) {
                    j += 1;
                }
                if j < s.len() && is_close(s[j]) {
                    i = j + 1;
                    changed = true;
                    continue;
                }
            }
            out.push(s[i]);
            i += 1;
        }
        s = out;
        if !changed {
            break;
        }
    }
    s.into_iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 폴더 이름이 제외 단어(정확히 일치 `exact`·포함 `kws`)에 걸리나. 대소문자 무시.
pub fn name_excluded(folder_name: &str, kws: &[String], exact: &[String]) -> bool {
    let low = folder_name.to_lowercase();
    exact.iter().any(|k| !k.is_empty() && k.to_lowercase() == low) || kws.iter().any(|k| !k.is_empty() && low.contains(&k.to_lowercase()))
}

fn norm_case(p: &str) -> String {
    if cfg!(windows) || p.contains('\\') || p.as_bytes().get(1) == Some(&b':') {
        p.replace('/', "\\").to_lowercase()
    } else {
        p.to_string()
    }
}

/// (드라이브 소문자, 구성 요소들) — `win_path` 정규화 뒤 구분자로 나눈다.
fn components(p: &str) -> (String, Vec<String>) {
    let n = win_path(p);
    let (drv, rest) = crate::tools::drawing_index::splitdrive(&n);
    (norm_case(&drv), rest.split(is_sep).filter(|c| !c.is_empty()).map(String::from).collect())
}

/// `os.path.relpath(path, start)` 의 구성 요소(윈도에서 드라이브가 다르면 None)
fn relpath_parts(path: &str, start: &str) -> Option<Vec<String>> {
    let (d1, p1) = components(path);
    let (d2, p2) = components(start);
    if d1 != d2 {
        return None;
    }
    let same = p1.iter().zip(p2.iter()).take_while(|(a, b)| norm_case(a) == norm_case(b)).count();
    let mut out: Vec<String> = vec!["..".to_string(); p2.len() - same];
    out.extend(p1[same..].iter().cloned());
    Some(out)
}

/// `cur_dir` 가 `root_dir` 아래 제외 이름 폴더 안인가.
pub fn path_excluded(cur_dir: &str, root_dir: &str, kws: &[String], exact: &[String]) -> bool {
    match relpath_parts(cur_dir, root_dir) {
        None => false,
        Some(parts) => !parts.is_empty() && parts.iter().any(|s| name_excluded(s, kws, exact)),
    }
}

/// 분류명칭이 제외 단어에 걸리면 그 단어, 아니면 None. `how` 기본은 [`CLASS_EXCL_MATCH`].
pub fn class_excluded(name: &str, kws: &[String], how: Option<&str>) -> Option<String> {
    let n = name.trim();
    let how = how.unwrap_or(CLASS_EXCL_MATCH);
    kws.iter().map(|k| k.trim()).filter(|k| !k.is_empty()).find(|k| if how == "exact" { n == *k } else { n.contains(*k) }).map(String::from)
}

pub fn class_excl_text(word: &str) -> String {
    format!("제외(분류명칭: {word})")
}

/// `os.path.splitext` — 앞쪽 점은 확장자가 아니다.
pub fn splitext(name: &str) -> (String, String) {
    let lead = name.chars().take_while(|c| *c == '.').count();
    let body: &str = &name[lead..];
    match body.rfind('.') {
        Some(i) => (format!("{}{}", &name[..lead], &body[..i]), body[i..].to_string()),
        None => (name.to_string(), String::new()),
    }
}

// ---------------------------------------------------------------------------
// 복사 (옛 도구 그대로)
// ---------------------------------------------------------------------------
/// 크기·초 단위 수정 시각이 같고 내용도 같은가. 메타데이터는 빠른 거름망일 뿐이다.
pub fn same_file(src: &Path, dst: &Path) -> bool {
    let (Ok(s), Ok(d)) = (fs::metadata(src), fs::metadata(dst)) else { return false };
    let secs = |m: &fs::Metadata| m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    if s.len() != d.len() || secs(&s) != secs(&d) {
        return false;
    }
    let (Ok(mut a), Ok(mut b)) = (fs::File::open(src), fs::File::open(dst)) else { return false };
    let (mut la, mut lb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let na = read_full(&mut a, &mut la);
        let nb = read_full(&mut b, &mut lb);
        let (Ok(na), Ok(nb)) = (na, nb) else { return false };
        if na != nb || la[..na] != lb[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

fn read_full(f: &mut fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    use std::io::Read;
    let mut n = 0;
    while n < buf.len() {
        let k = f.read(&mut buf[n..])?;
        if k == 0 {
            break;
        }
        n += k;
    }
    Ok(n)
}

pub fn unique_path(dest_dir: &str, fname: &str) -> String {
    let (base, ext) = splitext(fname);
    let mut cand = join(dest_dir, fname);
    let mut i = 1;
    while Path::new(&cand).exists() {
        cand = join(dest_dir, &format!("{base}({i}){ext}"));
        i += 1;
    }
    cand
}

/// 파이썬 `e.strerror` 에 가까운 글자 — `(os error N)` 꼬리를 뗀다.
fn strerror(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

/// `shutil.copy2` — 내용과 수정·접근 시각을 복사한다.
fn copy2(src: &str, dst: &str) -> std::io::Result<()> {
    fs::copy(src, dst)?;
    let md = fs::metadata(src)?;
    let mut times = fs::FileTimes::new();
    if let Ok(m) = md.modified() {
        times = times.set_modified(m);
    }
    if let Ok(a) = md.accessed() {
        times = times.set_accessed(a);
    }
    fs::OpenOptions::new().write(true).open(dst)?.set_times(times)
}

/// (결과 문구, 성공 여부).
pub fn copy_one(src: &str, dest_dir: &str, action: &str) -> (String, bool) {
    let fname = basename(src);
    let dest = join(dest_dir, &fname);
    let r: std::io::Result<(String, bool)> = (|| {
        if Path::new(&dest).exists() {
            if same_file(Path::new(src), Path::new(&dest)) {
                return Ok(("이미 있음".to_string(), true));
            }
            if action == "overwrite" {
                copy2(src, &dest)?;
                return Ok(("덮어씀".to_string(), true));
            }
            if action == "rename" {
                let d = unique_path(dest_dir, &fname);
                copy2(src, &d)?;
                return Ok((format!("복사완료 → {}", basename(&d)), true));
            }
            return Ok(("동명이 파일 - 최초본 유지".to_string(), true));
        }
        copy2(src, &dest)?;
        Ok(("복사완료".to_string(), true))
    })();
    match r {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => ("복사실패(권한)".to_string(), false),
        Err(e) => (format!("복사실패({})", strerror(&e)), false),
    }
}

/// 복사 결과 코드
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CopyCode {
    Ok,
    Skip,
    Fail,
    Excluded,
}

/// (결과 문구, 코드, 받아 둔 원본 목록). 받아 둔 원본 = 이번에 복사했거나 이미 받아 둔(이미 있음·동명이 최초본 유지) 파일의 원본(1.9.0 — 경로 열에는 이것만).
/// 제외 폴더·중복으로 건너뛴 후보·복사 실패는 빠진다. 중복 중 1건만 복사하면 그 파일의 검색 폴더를 문구 끝에 적는다.
pub fn copy_each(paths: &[String], dest_dir: &str, cfg: &ProcessCfg, excluded: &HashSet<String>) -> (String, CopyCode, Vec<String>) {
    let usable: Vec<&String> = paths.iter().filter(|p| !excluded.contains(*p)).collect();
    let dropped = paths.len() - usable.len();
    if usable.is_empty() {
        return (format!("제외폴더 - 복사안함 ({dropped}건)"), CopyCode::Excluded, vec![]);
    }
    let targets: &[&String] = if cfg.copy_all { &usable } else { &usable[..1] };
    let mut results: Vec<String> = Vec::new();
    let mut code = CopyCode::Ok;
    let mut got = Vec::new();
    for p in targets {
        let (msg, ok) = copy_one(p, dest_dir, &cfg.dup_action);
        results.push(msg.clone());
        if !ok {
            code = CopyCode::Fail;
            continue;
        }
        got.push((*p).clone());
        if code == CopyCode::Ok && (msg == "이미 있음" || msg == "동명이 파일 - 최초본 유지") {
            code = CopyCode::Skip;
        }
    }
    if dropped > 0 {
        results.push(format!("(제외폴더 {dropped}건 뺌)"));
    }
    if usable.len() > targets.len() {
        let root = search_root(targets[0], &cfg.dirs, false, true);
        results.push(match root {
            Some(r) => format!("(중복 {}건 중 1건만 복사 — {r})", usable.len()),
            None => format!("(중복 {}건 중 1건만 복사)", usable.len()),
        });
    }
    (results.join(" / "), code, got)
}

#[cfg(test)]
pub fn copy_matched(paths: &[String], dest_dir: &str, cfg: &ProcessCfg, excluded: &HashSet<String>) -> (String, CopyCode) {
    let (msg, code, _) = copy_each(paths, dest_dir, cfg, excluded);
    (msg, code)
}

// ---------------------------------------------------------------------------
// 경로 단계 열(1.9.0, 사용자 요청 2026-10-07) — 경로 열 바로 오른쪽 "경로1"·"경로2"…
// 검색 폴더(그 파일을 찾은 검색 루트)를 뺀 아래 폴더 이름만 한 칸씩(파일 이름은 넣지 않음).
// ---------------------------------------------------------------------------
pub const STEP_HEADER: &str = "경로";

pub fn step_header(j: u32) -> String {
    format!("{STEP_HEADER}{j}")
}

/// 경로가 속한 검색 폴더 — 목록 화면과 같은 표기(normpath), 없으면 None. 여럿 걸리면 가장 긴(안쪽) 것(경로 단계 열),
/// `first` 면 목록 순서상 처음 것(= 색인이 먼저 담아 복사에 우선한 폴더).
pub fn search_root(path: &str, roots: &[String], is_folder: bool, first: bool) -> Option<String> {
    let folder = norm_case(&win_path(&if is_folder { path.to_string() } else { dirname(path) }));
    let mut best: Option<String> = None;
    for r in roots {
        let rn = win_path(r);
        let rc = norm_case(&rn);
        let sep = if cfg!(windows) || rc.contains('\\') { '\\' } else { '/' };
        let ok = folder == rc || folder.starts_with(&format!("{}{sep}", rc.trim_end_matches(is_sep)));
        if ok && best.as_ref().map(|b| rn.chars().count() > b.chars().count()).unwrap_or(true) {
            if first {
                return Some(rn);
            }
            best = Some(rn);
        }
    }
    best
}

/// 경로 -> 검색 폴더 아래 폴더 이름 목록. `is_folder` 면 path 자체가 폴더. 없으면 [].
pub fn path_steps(path: &str, roots: &[String], is_folder: bool) -> Vec<String> {
    let Some(best) = search_root(path, roots, is_folder, false) else { return vec![] };
    let folder = win_path(&if is_folder { path.to_string() } else { dirname(path) });
    relpath_parts(&folder, &best).unwrap_or_default()
}
