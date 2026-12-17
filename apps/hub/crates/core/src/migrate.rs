//! 옛 MDesign 사용자 데이터를 첫 실행 때 한 번 새 설정으로 옮긴다. 원본: drawbom/core/migrate.py (+ ui/app.py 의 이전 알림 — `run_migration_if_needed`·`migration_notice`)
//!
//! 옮기는 것(`paths::legacy_dir()` = `%APPDATA%\MDesign` 기준):
//! - `tools/settings.ini` `[설정]`            -> 설정 `drawing_path` 섹션
//! - `tools/classmap.ini` `[분류폴더]`·`[설정]`  -> 설정 `classify` 섹션
//! - `tools/drawing_index_rules.json`       -> 설정 `drawing_index` 섹션(모든 키, target_roots 포함)
//! - `tools/drawing_search_list.json`       -> `user_path("legacy/")` 로 복사만(내용 해석 없음)
//! - `data/todo/board.json`·`tasks/*.json`   -> 할 일 데이터 자리(`todo::store::default_data_dir()`)로 복사
//! - `tools/todo_local.json` "main" 구획의 page·hide_done -> 설정 `todo` 섹션
//! - 옛 런처 사용자 파일 `%APPDATA%\OfficeLauncher\launcher.json` -> 바로가기 파일(관리 카테고리 제외)
//!
//! 원칙: 원본은 읽기만 한다(고치거나 지우지 않는다). ini 는 키 대소문자를 보존한다. 한 번 시도하면 표식(`migrated_from_mdesign.json`)을 남겨 다시 하지 않는다.
//! 할 일·바로가기는 나중에 더한 단계라 표식 안에 단계 표식(`steps.todo`·`steps.shortcuts`)을 따로 둔다. 설정 저장은 `settings::locked` 안에서 한다.
//! 예외를 던지지 않고 결과를 값으로 돌려준다.
//!
//! **시연판(`portable.json`)에서는 옛 `%APPDATA%` 자료를 옮기지 않는다**([`run_migration_if_needed`] — 원본 0.8.0). 시험이 이를 못 박는다.
//!
//! 옮기지 않은 것(원본과 다른 점): DrawBOM_filer 전용 `migrate_drawing_index`·`needs_drawing_index_migration`(이 판은 DrawBOM 하나다).
//! 첫 이전은 filer 가 남긴 표식(`migrated_drawing_index_from_mdesign.json`)이 있으면 옛 규칙을 다시 덮지 않는 규칙만 그대로 지킨다.

pub mod import;
pub mod location;
pub mod split;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::tools::shortcuts as sc;
use crate::tools::todo::store as todo;
use crate::update_mark::now_iso;
use crate::{appinfo, paths, settings};

pub const MARKER_FILE: &str = "migrated_from_mdesign.json";
/// DrawBOM_filer 의 도면 검색만 이전 표식
pub const DI_MARKER_FILE: &str = "migrated_drawing_index_from_mdesign.json";
pub const LEGACY_COPY_DIR: &str = "legacy";

const SETTINGS_INI: [&str; 2] = ["tools", "settings.ini"];
const CLASSMAP_INI: [&str; 2] = ["tools", "classmap.ini"];
const RULES_JSON: [&str; 2] = ["tools", "drawing_index_rules.json"];
const SEARCH_LIST_JSON: [&str; 2] = ["tools", "drawing_search_list.json"];
const TODO_DIR: [&str; 2] = ["data", "todo"];
const TODO_LOCAL_JSON: [&str; 2] = ["tools", "todo_local.json"];
pub const TODO_STEP: &str = "todo";
pub const SHORTCUTS_STEP: &str = "shortcuts";
const LAUNCHER_NAME: &str = "OfficeLauncher/launcher.json";
/// 설정 `ui` 섹션 — 이전 결과 모달을 한 번 띄웠음
pub const NOTICE_SHOWN_KEY: &str = "migration_notice_shown";

/// 옛 settings.ini `[설정]` 키(대소문자 무시) -> (새 키, 종류). 종류: "str" 그대로, "bool" 옛 도구와 같은 참 판정, "list" " | " 로 나눈 목록.
const DRAWING_PATH_KEYS: [(&str, &str, &str); 19] = [
    ("excel_path", "excel", "str"),
    ("search_dirs", "dirs", "list"),
    ("extensions", "exts", "str"),
    ("header_text", "header_text", "str"),
    ("source_col", "source_col", "str"),
    ("write_col", "write_col", "str"),
    ("status_col", "status_col", "str"),
    ("path_type", "path_type", "str"),
    ("recursive", "recursive", "bool"),
    ("add_hyperlink", "hyperlink", "bool"),
    ("strip_paren", "strip_paren", "bool"),
    ("skip_if_filled", "skip_if_filled", "bool"),
    ("overwrite", "overwrite_excel", "bool"),
    ("copy_files", "do_copy", "bool"),
    ("copy_dir_name", "copy_dir", "str"),
    ("duplicate_action", "dup_action", "str"),
    ("copy_all_matches", "copy_all", "bool"),
    ("exclude_keywords", "excl_kws", "str"),
    ("exclude_mode", "excl_mode", "str"),
];

/// 옛 classmap.ini `[설정]` 키(대소문자 무시) -> 새 키
const CLASSIFY_KEYS: [(&str, &str); 4] = [("work_dir", "work_dir"), ("class_col", "class_col"), ("path_col", "path_col"), ("result_col", "result_col")];

const TRUE_WORDS: [&str; 5] = ["1", "true", "y", "yes", "on"];

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Line {
    pub name: String,
    pub detail: String,
}

/// 이전 결과(원본 dict — 같은 키)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MigrateResult {
    pub done: bool,
    pub reason: String,
    pub migrated: Vec<Line>,
    pub skipped: Vec<Line>,
    pub errors: Vec<Line>,
    pub legacy_dir: String,
    pub marker: String,
    /// "full" | "todo" | "shortcuts"
    pub kind: String,
    /// 옮긴 바로가기 수(kind == "shortcuts" 또는 첫 이전에 포함된 것)
    pub shortcuts: i64,
    /// 같은 실행에서 따로 돈 단계 결과(예: 할 일 + 바로가기)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<MigrateResult>,
}

fn new_result() -> MigrateResult {
    MigrateResult { done: false, reason: String::new(), migrated: vec![], skipped: vec![], errors: vec![], legacy_dir: String::new(), marker: String::new(), kind: "full".into(), shortcuts: 0, also: vec![] }
}

impl MigrateResult {
    fn add(&mut self, kind: &str, name: &str, detail: impl Into<String>) {
        let l = Line { name: name.to_string(), detail: detail.into() };
        match kind {
            "migrated" => self.migrated.push(l),
            "skipped" => self.skipped.push(l),
            _ => self.errors.push(l),
        }
    }
}

fn join(base: &Path, parts: &[&str]) -> PathBuf {
    parts.iter().fold(base.to_path_buf(), |p, s| p.join(s))
}

fn name_of(parts: &[&str]) -> String {
    parts.join("/")
}

pub fn marker_path() -> PathBuf {
    paths::user_root().unwrap_or_default().join(MARKER_FILE)
}

pub fn is_migrated() -> bool {
    marker_path().is_file()
}

pub fn di_marker_path() -> PathBuf {
    paths::user_root().unwrap_or_default().join(DI_MARKER_FILE)
}

/// 표식이 없고 옛 폴더가 있으면 참
pub fn needs_migration() -> bool {
    !is_migrated() && paths::legacy_dir().is_dir()
}

/// 표식 내용(객체). 없거나 깨졌으면 None.
pub fn read_marker() -> Option<Map<String, Value>> {
    let b = fs::read(marker_path()).ok()?;
    let body = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b);
    match serde_json::from_slice::<Value>(body).ok()? {
        Value::Object(o) => Some(o),
        _ => None,
    }
}

/// 표식 안에 `steps[step]` 이 남아 있나
pub fn step_done(step: &str) -> bool {
    let Some(d) = read_marker() else { return false };
    match d.get("steps") {
        Some(Value::Object(s)) => s.get(step).is_some_and(truthy),
        _ => false,
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// 옛 할 일 파일 — `data/todo/board.json` 과 `data/todo/tasks/*.json`(있는 것만, 이름순)
pub fn legacy_todo_files(legacy: Option<&Path>) -> Vec<PathBuf> {
    let l = legacy.map(Path::to_path_buf).unwrap_or_else(paths::legacy_dir);
    let base = join(&l, &TODO_DIR);
    let mut out = vec![];
    let b = base.join(todo::BOARD_NAME);
    if b.is_file() {
        out.push(b);
    }
    let t = base.join(todo::TASKS_DIR);
    if t.is_dir() {
        let mut v: Vec<PathBuf> = fs::read_dir(&t).map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json") && p.is_file()).collect()).unwrap_or_default();
        v.sort();
        out.extend(v);
    }
    out
}

/// 표식은 있는데(첫 이전은 끝남) todo 단계 표식이 없고, 옛 할 일 파일이 있으면 참
pub fn needs_todo_migration() -> bool {
    is_migrated() && !step_done(TODO_STEP) && !legacy_todo_files(None).is_empty()
}

/// 바로가기 단계 표식이 없고, 옛 런처 파일이 있고, 새 바로가기 파일이 없으면 참
pub fn needs_shortcuts_migration() -> bool {
    !step_done(SHORTCUTS_STEP) && sc::legacy_launcher_path().is_file() && !sc::data_path().map(|p| p.exists()).unwrap_or(false)
}

// ════════════════════════════════════════════════════════════════════════
//  ini — 파이썬 `configparser.RawConfigParser`(optionxform = str: 키 대소문자 보존)
// ════════════════════════════════════════════════════════════════════════

/// 읽은 ini: 구획 이름 -> (키, 값) 목록(파일 순서)
#[derive(Debug, Default)]
pub struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    pub fn has_section(&self, name: &str) -> bool {
        self.sections.iter().any(|(n, _)| n == name)
    }
    pub fn items(&self, name: &str) -> &[(String, String)] {
        self.sections.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_slice()).unwrap_or(&[])
    }
}

/// 원본 `_read_ini`. 오류 문구는 파이썬 예외 이름을 앞에 붙인다(`MissingSectionHeaderError: …`).
pub fn parse_ini(text: &str) -> Result<Ini, String> {
    let mut ini = Ini::default();
    let mut cur: Option<usize> = None;
    // 지금 값을 이어 쓰는 항목과 그 들여쓰기
    let mut last: Option<(usize, usize)> = None; // (항목 번호, 키 줄 들여쓰기)
    let mut pending_blank = 0usize;
    for (ln, raw) in text.split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let t = raw.trim();
        if t.starts_with('#') || t.starts_with(';') {
            continue; // 전체 줄 주석(원본 기본값 comment_prefixes)
        }
        if t.is_empty() {
            if last.is_some() {
                pending_blank += 1; // empty_lines_in_values — 뒤에 들여쓴 줄이 이어지면 값 안의 빈 줄
            }
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if let (Some(si), Some((ei, kind))) = (cur, last) {
            if indent > kind {
                let (_, items) = &mut ini.sections[si];
                let v = &mut items[ei].1;
                for _ in 0..pending_blank {
                    v.push('\n');
                }
                v.push('\n');
                v.push_str(t);
                pending_blank = 0;
                continue;
            }
        }
        pending_blank = 0;
        if t.starts_with('[') && t.contains(']') {
            let name = t[1..t.find(']').unwrap_or(1)].to_string();
            if ini.has_section(&name) {
                return Err(format!("DuplicateSectionError: While reading from '<???>' [line {:2}]: section '{}' already exists", ln + 1, name));
            }
            ini.sections.push((name, vec![]));
            cur = Some(ini.sections.len() - 1);
            last = None;
            continue;
        }
        let Some(si) = cur else { return Err(format!("MissingSectionHeaderError: File contains no section headers. line: {}", ln + 1)) };
        let Some(pos) = t.find(['=', ':']) else { return Err(format!("ParsingError: Source contains parsing errors. [line {:2}]: {:?}", ln + 1, t)) };
        let key = t[..pos].trim_end().to_string();
        let val = t[pos + 1..].trim().to_string();
        if key.is_empty() {
            return Err(format!("ParsingError: Source contains parsing errors. [line {:2}]: {:?}", ln + 1, t));
        }
        let items = &mut ini.sections[si].1;
        if items.iter().any(|(k, _)| *k == key) {
            return Err(format!("DuplicateOptionError: While reading from '<???>' [line {:2}]: option '{}' in section '{}' already exists", ln + 1, key, ini.sections[si].0));
        }
        items.push((key, val));
        last = Some((items.len() - 1, indent));
    }
    Ok(ini)
}

fn read_ini(p: &Path) -> Result<Ini, String> {
    let b = fs::read(p).map_err(|e| format!("{}: {e}", io_name(&e)))?;
    let body = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b);
    let text = std::str::from_utf8(body).map_err(|e| format!("UnicodeDecodeError: {e}"))?;
    parse_ini(text)
}

fn io_name(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::NotFound => "FileNotFoundError",
        std::io::ErrorKind::PermissionDenied => "PermissionError",
        _ => "OSError",
    }
}

/// 옛 도구와 같은 판정: 빈 값이면 기본값, 아니면 1/true/y/yes/on 이 참
fn ini_bool(v: &str, default: bool) -> bool {
    let t = v.trim();
    if t.is_empty() { default } else { TRUE_WORDS.contains(&t.to_lowercase().as_str()) }
}

/// `[설정]` 구획 -> drawing_path 섹션 값. 모르는 키는 `_extra` 에 원래 키로 둔다. (값, 옮긴 키 수)
fn convert_drawing_path(cp: &Ini, base: &Value) -> (Map<String, Value>, usize) {
    let mut out = Map::new();
    let mut extra = Map::new();
    let mut n = 0;
    if !cp.has_section("설정") {
        return (out, 0);
    }
    for (key, raw) in cp.items("설정") {
        let lk = key.to_lowercase();
        let Some((_, new_key, kind)) = DRAWING_PATH_KEYS.iter().find(|(k, _, _)| *k == lk) else {
            extra.insert(key.clone(), json!(raw));
            continue;
        };
        match *kind {
            "bool" => {
                let d = base.get(*new_key).is_some_and(truthy);
                out.insert(new_key.to_string(), json!(ini_bool(raw, d)));
            }
            "list" => {
                out.insert(new_key.to_string(), json!(raw.split('|').map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()));
            }
            _ => {
                out.insert(new_key.to_string(), json!(raw));
            }
        }
        n += 1;
    }
    if !extra.is_empty() {
        out.insert("_extra".into(), Value::Object(extra));
    }
    (out, n)
}

/// `[분류폴더]` -> class_map(키 대소문자 보존, 값은 원문 그대로, 빈 값 제외), `[설정]` -> work_dir 등. 모르는 `[설정]` 키는 `_extra`.
fn convert_classmap(cp: &Ini) -> (Map<String, Value>, usize) {
    let mut out = Map::new();
    let mut mapping = Map::new();
    if cp.has_section("분류폴더") {
        for (k, v) in cp.items("분류폴더") {
            if !v.trim().is_empty() {
                mapping.insert(k.clone(), json!(v));
            }
        }
    }
    let n = mapping.len();
    out.insert("class_map".into(), Value::Object(mapping));
    if cp.has_section("설정") {
        let mut extra = Map::new();
        for (k, v) in cp.items("설정") {
            match CLASSIFY_KEYS.iter().find(|(o, _)| *o == k.to_lowercase()) {
                Some((_, nk)) => {
                    out.insert(nk.to_string(), json!(v));
                }
                None => {
                    extra.insert(k.clone(), json!(v));
                }
            }
        }
        if !extra.is_empty() {
            out.insert("_extra".into(), Value::Object(extra));
        }
    }
    (out, n)
}

// ════════════════════════════════════════════════════════════════════════
//  단계
// ════════════════════════════════════════════════════════════════════════

/// dst 가 없을 때만 복사(수정 시각 포함). 복사했으면 true.
fn copy_file(src: &Path, dst: &Path) -> std::io::Result<bool> {
    if dst.exists() {
        return Ok(false);
    }
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p)?;
    }
    fs::copy(src, dst)?;
    if let Ok(m) = fs::metadata(src).and_then(|m| m.modified()) {
        if let Ok(f) = fs::OpenOptions::new().write(true).open(dst) {
            let _ = f.set_modified(m);
        }
    }
    Ok(true)
}

fn py_err(e: &dyn std::fmt::Display, kind: &str) -> String {
    format!("{kind}: {e}")
}

/// 옛 `todo_local.json` "main" 구획 -> 설정 todo 섹션 값(있는 키만 — page·hide_done·clock·clock_size). 원본 `todo.local_state(main)` 에서 `k in main` 만 고른 것.
fn todo_local_values(main: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    if main.contains_key("page") {
        let p = main.get("page").and_then(Value::as_str).filter(|p| todo::LOCAL_PAGES.contains(p)).unwrap_or("kanban");
        out.insert("page".into(), json!(p));
    }
    if main.contains_key("hide_done") {
        out.insert("hide_done".into(), json!(main.get("hide_done").and_then(Value::as_bool).unwrap_or(false)));
    }
    if main.contains_key("clock") {
        let c = main.get("clock").and_then(Value::as_str).filter(|c| ["digital", "analog"].contains(c)).unwrap_or("digital");
        out.insert("clock".into(), json!(c));
    }
    if main.contains_key("clock_size") {
        let c = main.get("clock_size").and_then(Value::as_str).filter(|c| ["small", "normal", "large"].contains(c)).unwrap_or("normal");
        out.insert("clock_size".into(), json!(c));
    }
    out
}

fn read_json_file(p: &Path) -> Result<Value, String> {
    let b = fs::read(p).map_err(|e| py_err(&e, io_name(&e)))?;
    let body = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b);
    let t = std::str::from_utf8(body).map_err(|e| py_err(&e, "UnicodeDecodeError"))?;
    serde_json::from_str(t).map_err(|e| py_err(&e, "JSONDecodeError"))
}

/// 할 일 파일 복사 + 옛 todo_local.json 의 화면·완료 숨김 -> `data["todo"]`. 대상에 이미 있는 파일은 건너뛴다(덮지 않는다). 설정(data)을 바꿨으면 true.
fn todo_step(result: &mut MigrateResult, legacy: &Path, data: &mut Value) -> bool {
    let name = name_of(&TODO_DIR);
    let files = legacy_todo_files(Some(legacy));
    let src_dir = join(legacy, &TODO_DIR);
    if files.is_empty() {
        result.add("skipped", &name, "옛 할 일 없음");
    } else {
        let dst_dir = todo::default_data_dir();
        for f in &files {
            let rel = f.strip_prefix(&src_dir).map(|r| r.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            let fname = format!("{name}/{rel}");
            match copy_file(f, &dst_dir.join(&rel)) {
                Ok(true) => result.add("migrated", &fname, "복사"),
                Ok(false) => result.add("skipped", &fname, "대상에 이미 있음"),
                Err(e) => result.add("errors", &fname, py_err(&e, io_name(&e))),
            }
        }
        if !src_dir.join(todo::BOARD_NAME).is_file() {
            result.add("skipped", &format!("{name}/{}", todo::BOARD_NAME), "파일 없음 — 기본 보드");
        }
    }
    let p = join(legacy, &TODO_LOCAL_JSON);
    let lname = name_of(&TODO_LOCAL_JSON);
    if !p.is_file() {
        result.add("skipped", &lname, "파일 없음");
        return false;
    }
    match read_json_file(&p) {
        Ok(raw) => {
            let Some(main) = raw.get("main").and_then(Value::as_object) else {
                result.add("skipped", &lname, "main 구획 없음");
                return false;
            };
            let vals = todo_local_values(main);
            if vals.is_empty() {
                result.add("skipped", &lname, "옮길 값 없음");
                return false;
            }
            let mut keys: Vec<&String> = vals.keys().collect();
            keys.sort();
            let detail = format!("todo 섹션 {}", keys.iter().map(|k| k.as_str()).collect::<Vec<_>>().join(", "));
            let cur = data.get("todo").cloned().unwrap_or_else(|| json!({}));
            data["todo"] = settings::deep_merge(&cur, &Value::Object(vals));
            result.add("migrated", &lname, detail);
            true
        }
        Err(e) => {
            result.add("errors", &lname, e);
            false
        }
    }
}

/// 옛 런처 버튼 -> 바로가기 파일. 새 파일이 이미 있으면 덮지 않는다. 옮긴 버튼 수.
fn shortcuts_step(result: &mut MigrateResult) -> i64 {
    let src = sc::legacy_launcher_path();
    let dst = sc::data_path();
    if !src.is_file() {
        result.add("skipped", LAUNCHER_NAME, "파일 없음");
        return 0;
    }
    if dst.as_ref().is_ok_and(|d| d.exists()) {
        result.add("skipped", LAUNCHER_NAME, "새 바로가기 파일이 이미 있음");
        return 0;
    }
    let r = (|| -> Result<(Value, Value), String> {
        let (data, info) = sc::import_launcher(Some(&src))?;
        sc::save(&data, None, false).map_err(|e| py_err(&e, io_name(&e)))?;
        Ok((data, info))
    })();
    match r {
        Ok((_d, info)) => {
            let n = |k: &str| info.get(k).and_then(Value::as_i64).unwrap_or(0);
            let mut detail = format!("바로가기 {}개(카테고리 {}개)", n("items"), n("categories"));
            if n("managed_skipped") != 0 {
                detail += &format!(" · 관리 카테고리 {}개 제외", n("managed_skipped"));
            }
            result.add("migrated", LAUNCHER_NAME, detail);
            result.shortcuts = n("items");
            n("items")
        }
        Err(e) => {
            result.add("errors", LAUNCHER_NAME, e);
            0
        }
    }
}

/// 옛 `drawing_index_rules.json` -> `data["drawing_index"]`(모든 키 그대로). 바꿨으면 true.
fn rules_step(result: &mut MigrateResult, legacy: &Path, data: &mut Value) -> bool {
    let p = join(legacy, &RULES_JSON);
    let name = name_of(&RULES_JSON);
    if !p.is_file() {
        result.add("skipped", &name, "파일 없음");
        return false;
    }
    match read_json_file(&p) {
        Ok(Value::Object(raw)) => {
            let mut sec = data.get("drawing_index").and_then(Value::as_object).cloned().unwrap_or_default();
            let n = raw.len();
            for (k, v) in raw {
                sec.insert(k, v); // 모든 키를 그대로(target_roots 목록 포함)
            }
            data["drawing_index"] = Value::Object(sec);
            result.add("migrated", &name, format!("drawing_index 섹션 {n}개 키"));
            true
        }
        Ok(_) => {
            result.add("errors", &name, "ValueError: 최상위가 객체가 아님");
            false
        }
        Err(e) => {
            result.add("errors", &name, e);
            false
        }
    }
}

/// 옛 도면 검색 목록 `drawing_search_list.json` -> `user_path("legacy/")` 로 복사만(없을 때만)
fn search_list_step(result: &mut MigrateResult, legacy: &Path) {
    let p = join(legacy, &SEARCH_LIST_JSON);
    let name = name_of(&SEARCH_LIST_JSON);
    if !p.is_file() {
        result.add("skipped", &name, "파일 없음");
        return;
    }
    let fname = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let dst = paths::user_root().unwrap_or_default().join(LEGACY_COPY_DIR).join(&fname);
    match copy_file(&p, &dst) {
        Ok(true) => result.add("migrated", &name, format!("복사 -> {LEGACY_COPY_DIR}/{fname} ({}바이트)", fs::metadata(&dst).map(|m| m.len()).unwrap_or(0))),
        Ok(false) => result.add("skipped", &name, "대상에 이미 있음"),
        Err(e) => result.add("errors", &name, py_err(&e, io_name(&e))),
    }
}

fn lines_json(v: &[Line]) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn save_settings(result: &mut MigrateResult, data: &Value) {
    if let Err(e) = settings::save(data, None) {
        result.add("errors", "settings.json", format!("저장 실패 {e}"));
    }
}

/// 옛 MDesign 데이터를 새 설정으로 옮긴다(설정 잠금 안에서). 예외를 던지지 않는다. `force` 면 표식이 있어도 다시 한다(복사는 이미 있는 것을 덮지 않는다).
/// 옛 폴더가 없으면 아무것도 안 하고 표식도 남기지 않는다.
pub fn migrate(force: bool) -> MigrateResult {
    match settings::locked(None, None) {
        Ok(_g) => migrate_inner(force),
        Err(e) => lock_failed(e),
    }
}

/// 설정 잠금을 못 잡았을 때(원본은 예외 → `run_migration_if_needed` 가 이 모양의 결과로 바꾼다)
fn lock_failed(e: settings::Error) -> MigrateResult {
    let mut r = new_result();
    r.reason = format!("이전 중 예외 {e}");
    r
}

fn migrate_inner(force: bool) -> MigrateResult {
    let mut result = new_result();
    let legacy = paths::legacy_dir();
    result.legacy_dir = legacy.display().to_string();
    if is_migrated() && !force {
        result.reason = "이미 이전됨".into();
        result.marker = marker_path().display().to_string();
        return result;
    }
    if !legacy.is_dir() {
        result.reason = "옛 폴더 없음".into();
        return result;
    }
    let (mut data, err) = match settings::load_ex(None, false) {
        Ok(x) => x,
        Err(e) => (settings::defaults(), e.to_string()),
    };
    if !err.is_empty() {
        // 새 설정이 깨져 있으면 덮어써서 잃지 않도록 여기서 멈춘다.
        result.add("errors", "settings.json", err);
        result.reason = "새 설정 파일을 읽지 못해 이전하지 않음".into();
        return result;
    }
    let mut changed = false;

    // ---- settings.ini ----
    let p = join(&legacy, &SETTINGS_INI);
    let name = name_of(&SETTINGS_INI);
    if !p.is_file() {
        result.add("skipped", &name, "파일 없음");
    } else {
        match read_ini(&p) {
            Ok(cp) => {
                let base = data.get("drawing_path").cloned().unwrap_or_else(|| json!({}));
                let (vals, n) = convert_drawing_path(&cp, &base);
                if n > 0 || !vals.is_empty() {
                    data["drawing_path"] = settings::deep_merge(&base, &Value::Object(vals));
                    changed = true;
                    result.add("migrated", &name, format!("drawing_path 섹션 {n}개 키"));
                } else {
                    result.add("skipped", &name, "[설정] 섹션 없음");
                }
            }
            Err(e) => result.add("errors", &name, e),
        }
    }

    // ---- classmap.ini ----
    let p = join(&legacy, &CLASSMAP_INI);
    let name = name_of(&CLASSMAP_INI);
    if !p.is_file() {
        result.add("skipped", &name, "파일 없음");
    } else {
        match read_ini(&p) {
            Ok(cp) => {
                let (vals, n) = convert_classmap(&cp);
                let base = data.get("classify").cloned().unwrap_or_else(|| json!({}));
                let mut merged = settings::deep_merge(&base, &Value::Object(vals.clone()));
                // class_map 은 합치지 않고 통째로 옛 값으로(병합하면 빈 옛 값이 남는다).
                merged["class_map"] = vals.get("class_map").cloned().unwrap_or_else(|| json!({}));
                data["classify"] = merged;
                changed = true;
                result.add("migrated", &name, format!("classify 섹션(분류 {n}개)"));
            }
            Err(e) => result.add("errors", &name, e),
        }
    }

    // ---- drawing_index_rules.json ----
    if di_marker_path().is_file() {
        // DrawBOM_filer 가 먼저 옮겼다 — 그 뒤 고친 규칙을 덮지 않는다
        result.add("skipped", &name_of(&RULES_JSON), "DrawBOM_filer 가 이미 옮김 — 지금 규칙 유지");
    } else if rules_step(&mut result, &legacy, &mut data) {
        changed = true;
    }

    // ---- data/todo (할 일) · todo_local.json ----
    if todo_step(&mut result, &legacy, &mut data) {
        changed = true;
    }
    if changed {
        save_settings(&mut result, &data);
    }

    // ---- drawing_search_list.json (복사만) ----
    search_list_step(&mut result, &legacy);
    // ---- 옛 런처 바로가기 ----
    shortcuts_step(&mut result);

    // ---- 표식 ----
    result.done = true;
    let mk = marker_path();
    let now = now_iso();
    let marker = json!({
        "migrated_at": now,
        "legacy_dir": legacy.display().to_string(),
        "migrated": lines_json(&result.migrated),
        "skipped": lines_json(&result.skipped),
        "errors": lines_json(&result.errors),
        "steps": {"todo": now_iso(), "shortcuts": now_iso()},
    });
    match settings::atomic_write_text(&mk, &(settings::dumps(&marker) + "\n")) {
        Ok(()) => result.marker = mk.display().to_string(),
        Err(e) => result.add("errors", MARKER_FILE, format!("표식 저장 실패 {}: {e}", io_name(&e))),
    }
    result
}

fn write_step_marker(result: &mut MigrateResult, mut d: Map<String, Value>, step: &str) {
    let now = now_iso();
    let mut steps = match d.get("steps") {
        Some(Value::Object(s)) => s.clone(),
        _ => Map::new(),
    };
    steps.insert(step.to_string(), json!(now));
    d.insert("steps".into(), Value::Object(steps));
    d.insert(step.to_string(), json!({"migrated_at": now, "migrated": lines_json(&result.migrated), "skipped": lines_json(&result.skipped), "errors": lines_json(&result.errors)}));
    let mk = marker_path();
    match settings::atomic_write_text(&mk, &(settings::dumps(&Value::Object(d)) + "\n")) {
        Ok(()) => result.marker = mk.display().to_string(),
        Err(e) => result.add("errors", MARKER_FILE, format!("표식 저장 실패 {}: {e}", io_name(&e))),
    }
}

/// 할 일만 옮긴다 — 첫 이전을 할 일 이전이 생기기 전에 마친 PC 용([`needs_todo_migration`]). 표식 파일에 `steps.todo` 와 이번 결과(`todo`)를 더한다(나머지는 그대로).
/// 새 설정 파일이 깨져 있으면 아무것도 하지 않는다(표식도 안 남긴다).
pub fn migrate_todo() -> MigrateResult {
    match settings::locked(None, None) {
        Ok(_g) => migrate_todo_inner(),
        Err(e) => lock_failed(e),
    }
}

fn migrate_todo_inner() -> MigrateResult {
    let mut result = new_result();
    result.kind = TODO_STEP.into();
    let legacy = paths::legacy_dir();
    result.legacy_dir = legacy.display().to_string();
    if step_done(TODO_STEP) {
        result.reason = "이미 이전됨".into();
        result.marker = marker_path().display().to_string();
        return result;
    }
    if !legacy.is_dir() {
        result.reason = "옛 폴더 없음".into();
        return result;
    }
    let (mut data, err) = match settings::load_ex(None, false) {
        Ok(x) => x,
        Err(e) => (settings::defaults(), e.to_string()),
    };
    if !err.is_empty() {
        result.add("errors", "settings.json", err);
        result.reason = "새 설정 파일을 읽지 못해 이전하지 않음".into();
        return result;
    }
    if todo_step(&mut result, &legacy, &mut data) {
        save_settings(&mut result, &data);
    }
    result.done = true;
    let d = read_marker().unwrap_or_else(|| {
        let mut m = Map::new();
        m.insert("legacy_dir".into(), json!(legacy.display().to_string()));
        m
    });
    write_step_marker(&mut result, d, TODO_STEP);
    result
}

/// 옛 런처 바로가기만 가져온다([`needs_shortcuts_migration`]). 표식 파일이 있으면 `steps.shortcuts` 와 이번 결과를 더하고, 없으면 표식을 만들지 않는다
/// (표식을 만들면 나중의 첫 이전이 막힌다 — 새 바로가기 파일이 생긴 것이 "한 번만" 표시).
pub fn migrate_shortcuts() -> MigrateResult {
    let mut result = new_result();
    result.kind = SHORTCUTS_STEP.into();
    result.legacy_dir = sc::legacy_launcher_path().parent().map(|p| p.display().to_string()).unwrap_or_default();
    if step_done(SHORTCUTS_STEP) {
        result.reason = "이미 이전됨".into();
        result.marker = marker_path().display().to_string();
        return result;
    }
    shortcuts_step(&mut result);
    result.done = true;
    if let Some(d) = read_marker() {
        write_step_marker(&mut result, d, SHORTCUTS_STEP);
    }
    result
}

// ════════════════════════════════════════════════════════════════════════
//  앱이 시작할 때(원본 ui/app.py `run_migration_if_needed`·`migration_notice`)
// ════════════════════════════════════════════════════════════════════════

/// 첫 실행이면 이전하고 결과를, 아니면 None. **시연판이면 옛 `%APPDATA%` 자료를 옮기지 않는다**(원본 0.8.0). 예외를 던지지 않는다.
/// 첫 이전을 이미 마친 PC 라도 할 일 단계 표식이 없고 옛 할 일이 있으면 할 일만 옮긴다. 그다음 옛 런처 바로가기가 아직 안 왔으면 가져온다 — 앞 단계도 돌았으면 `also` 에 붙인다.
pub fn run_migration_if_needed() -> Option<MigrateResult> {
    if paths::is_portable() {
        return None;
    }
    let mut res = None;
    if needs_migration() {
        res = Some(migrate(false));
    } else if needs_todo_migration() {
        res = Some(migrate_todo());
    }
    if needs_shortcuts_migration() {
        let s = migrate_shortcuts();
        match res.as_mut() {
            None => res = Some(s),
            Some(r) => r.also.push(s),
        }
    }
    res
}

/// 이번 이전에서 옛 런처 바로가기를 몇 개 가져왔나(본 결과 + `also`)
#[cfg(test)]
pub fn shortcuts_imported(result: Option<&MigrateResult>) -> i64 {
    result.map_or(0, |r| r.shortcuts + r.also.iter().map(|a| a.shortcuts).sum::<i64>())
}

/// 이전 결과 문구(종류 "ok"/"warn", 알림 글) — 원본 `format_migration_result`
pub fn format_migration_result(result: &MigrateResult) -> (String, String) {
    let mut lines: Vec<String> = vec![format!("옛 MDesign 설정을 {} 로 옮겼습니다.", appinfo::drawbom().label()), format!("옛 폴더: {}", result.legacy_dir)];
    for (items, label) in [(&result.migrated, "옮김"), (&result.skipped, "건너뜀"), (&result.errors, "오류")] {
        if items.is_empty() {
            continue;
        }
        lines.push(String::new());
        lines.push(format!("{label} {}건", items.len()));
        for it in items.iter().take(12) {
            lines.push(format!("  - {}{}", it.name, if it.detail.is_empty() { String::new() } else { format!(" : {}", it.detail) }));
        }
        if items.len() > 12 {
            lines.push(format!("  … 외 {}건", items.len() - 12));
        }
    }
    if !result.done {
        lines.insert(0, format!("이전하지 않음: {}", result.reason));
    }
    lines.push(String::new());
    lines.push("옛 파일은 고치거나 지우지 않았습니다.".into());
    let kind = if !result.errors.is_empty() || !result.done { "warn" } else { "ok" };
    (kind.into(), lines.join("\n"))
}

/// 이전 결과를 어떻게 알릴지 — 원본 `migration_notice`. `kind`: "modal"(실제로 옮긴 첫 이전에서 한 번만) | "status"(상태줄 한 줄)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Notice {
    pub kind: String,
    /// "ok" | "warn"
    pub level: String,
    pub text: String,
}

fn notice(kind: &str, level: &str, text: String) -> Option<Notice> {
    Some(Notice { kind: kind.into(), level: level.into(), text })
}

fn single_notice(result: &MigrateResult, ui_sec: Option<&Value>) -> Option<Notice> {
    let (moved, errs) = (&result.migrated, &result.errors);
    if moved.is_empty() {
        if let Some(e) = errs.first() {
            let d = if e.detail.is_empty() { &e.name } else { &e.detail };
            return notice("status", "warn", format!("옛 MDesign 데이터 이전 오류 {}건 — {}", errs.len(), d));
        }
        return None;
    }
    let tail = if errs.is_empty() { String::new() } else { format!(" · 오류 {}건", errs.len()) };
    let level = if errs.is_empty() { "ok" } else { "warn" };
    match result.kind.as_str() {
        "todo" => {
            let n = moved.iter().filter(|m| m.name.starts_with("data/todo/tasks/")).count();
            return notice("status", level, format!("옛 MDesign 할 일 {n}건을 [할 일 관리] 로 옮겼습니다{tail}"));
        }
        "shortcuts" => return notice("status", level, format!("옛 런처 바로가기 {}개를 가져왔습니다{tail}", result.shortcuts)),
        _ => {}
    }
    if ui_sec.and_then(|u| u.get(NOTICE_SHOWN_KEY)).is_some_and(truthy) {
        return notice("status", level, format!("옛 MDesign 데이터 {}건을 옮겼습니다{tail}", moved.len()));
    }
    let (k, text) = format_migration_result(result);
    notice("modal", &k, text)
}

/// 이전 결과 알림 — `also` 가 있으면 그 상태줄 문구를 " · " 로 잇는다(본 결과가 모달이면 모달은 그대로 두고 덧붙이지 않는다).
pub fn migration_notice(result: Option<&MigrateResult>, ui_sec: Option<&Value>) -> Option<Notice> {
    let result = result?;
    let base = single_notice(result, ui_sec);
    let extra: Vec<Notice> = result.also.iter().filter_map(|r| single_notice(r, ui_sec)).collect();
    if extra.is_empty() {
        return base;
    }
    if base.as_ref().is_some_and(|b| b.kind == "modal") {
        return base;
    }
    let parts: Vec<Notice> = base.into_iter().chain(extra).collect();
    let level = if parts.iter().any(|n| n.level == "warn") { "warn" } else { "ok" };
    notice("status", level, parts.iter().map(|n| n.text.as_str()).collect::<Vec<_>>().join(" · "))
}

/// [`migration_notice`] 를 정하고, 모달이면 설정 ui 섹션에 "띄웠음" 표시를 남긴다(다음 실행부터는 모달을 띄우지 않는다). 설정 파일이 깨져 있으면 덮어쓰지 않는다.
pub fn take_migration_notice(result: Option<&MigrateResult>, data: &Value, settings_err: &str, section: &str) -> Option<Notice> {
    let ui = data.get(section).filter(|v| v.is_object());
    let n = migration_notice(result, ui);
    if n.as_ref().is_some_and(|n| n.kind == "modal") && settings_err.is_empty() {
        let _ = settings::update_section(section, &json!({ NOTICE_SHOWN_KEY: true }), None);
    }
    n
}
