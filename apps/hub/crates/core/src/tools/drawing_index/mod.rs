//! 도면 검색(W4) — 규칙·자료. 원본: core/drawing_index.py(훑기·규칙·링크), drawing_search.py(색인·검색), drawing_inventory.py,
//! auto_index.py, dwg_preview.py, filewatch.py. 화면 쪽 명령은 `crates/hub-plugin/src/tools/drawing_index.rs`, 화면은 `web/js/tools/drawing_index.js`.
//! 화면 없는 규칙·자료(Tauri·창 의존 없음).
//!
//! 경로 글자: 원본은 `ntpath` 로 윈도 경로 글자를 다뤘다(어느 PC 에서도 같게). 이 판은 같은 규칙을 쓰되, 리눅스에서 진짜 폴더로
//! 훑기를 시험할 수 있게 `/` 로 시작하는 경로는 POSIX 규칙으로 정리한다([`win_path`]) — 윈도에서는 그런 경로가 나오지 않으므로 동작은 같다.

pub mod auto_index;
pub mod dwg_preview;
pub mod export;
pub mod inventory;
pub mod search;
pub mod ui;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::paths;
use crate::settings;

pub const SECTION: &str = "drawing_index";
pub const FIXED_XLSX_NAME: &str = "도면위치검색.xlsx";
/// 손작업 파일을 덮기 전에 남기는 사본 이름(날짜시각은 `%Y%m%d_%H%M%S`).
pub const BACKUP_NAME_FMT: &str = "도면위치검색_손작업_{}.xlsx";
/// 이 도구가 만든 통합문서라는 표식 — 옛 도구와 같은 값.
pub const WB_MARKER: &str = "MDESIGN_DRAWING_SEARCH_V1";
pub const DEFAULT_MAX_RESULTS: i64 = 1000;
pub const MAX_RESULTS_LIMIT: i64 = 5000;
/// 엑셀 HYPERLINK 함수의 주소 한도(글자 수). 넘으면 #VALUE! 가 된다.
pub const HYPERLINK_MAX: usize = 255;
pub const ROOT_CHECK_TIMEOUT: f64 = 3.0;
pub const DWG_EXT: &str = ".dwg";

// ════════════════════════════════════════════════════════════════════════
//  경로 글자
// ════════════════════════════════════════════════════════════════════════
pub fn is_sep(c: char) -> bool {
    c == '\\' || c == '/'
}

/// `ntpath.normpath(s.strip())` — 빈 값은 빈 값. `/` 로 시작하는 경로(리눅스 시험용)는 POSIX 규칙.
pub fn win_path(p: &str) -> String {
    let s = p.trim();
    if s.is_empty() {
        return String::new();
    }
    if !cfg!(windows) && s.starts_with('/') && !s.contains('\\') {
        return posix_norm(s);
    }
    paths::win_path(s)
}

fn posix_norm(s: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for c in s.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            x => parts.push(x),
        }
    }
    format!("/{}", parts.join("/"))
}

/// 폴더 경로에 이름을 붙인다 — `os.path.join` 처럼(이미 구분자로 끝나면 그대로).
pub fn join(dir: &str, name: &str) -> String {
    let sep = if cfg!(windows) || dir.contains('\\') { '\\' } else { '/' };
    if dir.is_empty() || dir.ends_with(is_sep) {
        format!("{dir}{name}")
    } else {
        format!("{dir}{sep}{name}")
    }
}

/// `ntpath.split` — (폴더, 이름). 둘 다 구분자(`\` `/`)로 가른다.
pub fn split(p: &str) -> (String, String) {
    let drive_len = if p.len() >= 2 && p.as_bytes()[1] == b':' { 2 } else { 0 };
    let tail = &p[drive_len..];
    let cut = tail.rfind(is_sep).map(|i| i + 1).unwrap_or(0);
    let (head, name) = (&tail[..cut], &tail[cut..]);
    let stripped = head.trim_end_matches(is_sep);
    let head = if stripped.is_empty() { head } else { stripped };
    (format!("{}{}", &p[..drive_len], head), name.to_string())
}

pub fn basename(p: &str) -> String {
    split(p).1
}

pub fn dirname(p: &str) -> String {
    split(p).0
}

/// 루트 목록 정리 — 빈 값 제거·`win_path`·중복(대소문자 무시) 제거, 순서 유지.
pub fn norm_roots<S: AsRef<str>>(values: &[S]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for v in values {
        let p = win_path(v.as_ref());
        let key = p.to_lowercase();
        if !p.is_empty() && seen.insert(key) {
            out.push(p);
        }
    }
    out
}

/// 경로 비교용 열쇠 — `win_path` · 소문자 · 끝 구분자 없음.
pub fn root_key(p: &str) -> String {
    win_path(p).to_lowercase().trim_end_matches('\\').to_string()
}

pub fn is_dwg_name(name: &str) -> bool {
    name.len() > DWG_EXT.len() && name.to_lowercase().ends_with(DWG_EXT)
}

// ════════════════════════════════════════════════════════════════════════
//  규칙 — "제품명(업체명)" 판별 (원본 그대로)
// ════════════════════════════════════════════════════════════════════════
fn is_datey(v: &str) -> bool {
    // _DATEY_RX = ^[\d.\-_ /]+$ — 숫자(유니코드 Nd)·점·하이픈·밑줄·공백·슬래시만
    !v.is_empty() && v.chars().all(|c| c.is_numeric() || matches!(c, '.' | '-' | '_' | ' ' | '/'))
}

/// 괄호 안이 업체명이 아니라 범위 표시인가 — `~` 가 있거나 `-`·`+` 로 시작.
fn is_rangey(vendor: &str) -> bool {
    let v = vendor.trim();
    v.contains('~') || v.starts_with('-') || v.starts_with('+')
}

/// 폴더 이름 하나가 "제품명(업체명)" 꼴인가 → Some((제품명, 업체명)).
/// 원본 `_PRODUCT_RX = ^(?P<name>.+?)\s*\((?P<v>[^()]+)\)\s*$` — 마지막 `(…)` 한 쌍이 이름 끝에 붙은 꼴.
pub fn classify_folder(name: &str) -> Option<(String, String)> {
    let t = name.trim_end();
    let t = t.strip_suffix(')')?;
    let open = t.rfind('(')?;
    let vendor_raw = &t[open + 1..];
    if vendor_raw.is_empty() || vendor_raw.contains(')') {
        return None;
    }
    let before = &t[..open];
    if before.is_empty() {
        return None; // `.+?` 는 한 글자 이상
    }
    let vendor = vendor_raw.trim();
    if is_datey(vendor) || is_rangey(vendor) {
        return None;
    }
    let prod = before.trim();
    if prod.is_empty() {
        return None;
    }
    Some((prod.to_string(), vendor.to_string()))
}

// ════════════════════════════════════════════════════════════════════════
//  규칙 — 편집 가능한 목록 (settings 의 drawing_index 섹션)
// ════════════════════════════════════════════════════════════════════════
#[derive(Debug, Clone, PartialEq)]
pub struct Rules {
    pub exclude_classes: Vec<String>,
    pub exclude_keywords: Vec<String>,
    pub link_to_server: bool,
    pub max_results: i64,
    pub target_root: String,
    pub target_roots: Vec<String>,
}

impl Default for Rules {
    /// 설정 기본값(settings 의 `drawing_index`)과 같다.
    fn default() -> Rules {
        Rules {
            exclude_classes: vec![],
            exclude_keywords: vec!["폐기".to_string()],
            link_to_server: true,
            max_results: DEFAULT_MAX_RESULTS,
            target_root: String::new(),
            target_roots: vec![],
        }
    }
}

pub fn clamp_max_results(v: Option<&Value>) -> i64 {
    let n = match v {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Some(Value::String(s)) => s.trim().parse::<i64>().ok(),
        Some(Value::Bool(b)) => Some(*b as i64),
        _ => None,
    };
    match n {
        Some(n) => n.clamp(1, MAX_RESULTS_LIMIT),
        None => DEFAULT_MAX_RESULTS,
    }
}

fn str_list(v: &Value) -> Option<Vec<String>> {
    v.as_array().map(|a| {
        a.iter()
            .map(|x| match x {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect()
    })
}

/// 아무 JSON(옛 JSON·설정 섹션)에서 규칙을 만든다. 모르는 값·틀린 형은 기본값. 원본 `rules_from_dict`.
pub fn rules_from_value(raw: &Value) -> Rules {
    let mut r = Rules::default();
    let Some(o) = raw.as_object() else { return r };
    for (k, dst) in [("exclude_classes", &mut r.exclude_classes), ("exclude_keywords", &mut r.exclude_keywords)] {
        if let Some(l) = o.get(k).and_then(str_list) {
            *dst = l;
        }
    }
    if let Some(b) = o.get("link_to_server").and_then(|v| v.as_bool()) {
        r.link_to_server = b;
    }
    if o.contains_key("max_results") {
        r.max_results = clamp_max_results(o.get("max_results"));
    }
    if let Some(s) = o.get("target_root").and_then(|v| v.as_str()) {
        r.target_root = win_path(s);
    }
    // 원본 `_norm_roots` — 문자열만 받는다(숫자 따위는 버림, `str_list` 와 다르다)
    if let Some(a) = o.get("target_roots").and_then(|v| v.as_array()) {
        let l: Vec<&str> = a.iter().filter_map(|x| x.as_str()).collect();
        r.target_roots = norm_roots(&l);
    }
    r
}

/// 규칙을 설정(`drawing_index` 섹션)에서 읽는다. 없거나 깨졌으면 기본값.
pub fn load_rules(path: Option<&Path>) -> Rules {
    rules_from_value(&settings::get_section(SECTION, path))
}

/// 규칙을 설정의 `drawing_index` 섹션에 저장한다(다른 섹션·모르는 키는 그대로).
pub fn save_rules(r: &Rules, path: Option<&Path>) -> Result<(), settings::Error> {
    let payload = json!({
        "exclude_classes": r.exclude_classes,
        "exclude_keywords": r.exclude_keywords,
        "link_to_server": r.link_to_server,
        "max_results": clamp_max_results(Some(&json!(r.max_results))),
        "target_root": win_path(&r.target_root),
        "target_roots": norm_roots(&r.target_roots),
    });
    // 목록 키는 병합이 아니라 통째로 바꾼다(deep_merge 는 목록을 그대로 덮는다)
    settings::update_section(SECTION, &payload, path).map(|_| ())
}

/// 처음 보일 대상 폴더 목록 — `target_roots` 가 있으면 그것, 없으면 `target_root` 하나, 둘 다 없으면 빈 목록.
pub fn default_targets(r: &Rules) -> Vec<String> {
    let roots = norm_roots(&r.target_roots);
    if !roots.is_empty() {
        return roots;
    }
    norm_roots(std::slice::from_ref(&r.target_root))
}

pub fn output_path(desktop: Option<&Path>) -> std::path::PathBuf {
    match desktop {
        Some(d) => d.join(FIXED_XLSX_NAME),
        None => paths::desktop_dir().join(FIXED_XLSX_NAME),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  훑기 — read_dir, 가장 바깥 + 한 단계 (원본 그대로)
// ════════════════════════════════════════════════════════════════════════
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub scanned: u64,
    pub products: u64,
    pub excl_class: u64,
    pub excl_keyword: u64,
    pub denied: u64,
    pub dirs_visited: u64,
    pub dwg_dirs: u64,
    pub dwg: u64,
}

/// (제품명, 업체명, 경로)
pub type Row3 = (String, String, String);
/// (제품명, 업체명, 경로, 루트)
pub type Row4 = [String; 4];

/// 폴더 항목 하나 — 이미 읽은 결과만 쓴다(`DirEntry` 를 한 번만 분류).
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub path: String,
    /// 링크를 따라가지 않는 폴더 판정(`is_dir(follow_symlinks=False)`)
    pub is_dir: bool,
    /// 링크를 따라가는 폴더 판정(`entry.is_dir()` — 폴더 목록 기록에 쓴다)
    pub follow_dir: bool,
    pub is_symlink: bool,
    /// 마지막으로 고친 시각(1970년부터 초). 폴더와 DWG 만 — 다른 파일·모르면 0. 윈도에서는 폴더 목록에 함께 와서 따로 읽지 않는다
    pub mtime: i64,
}

fn epoch_secs(m: &fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `os.scandir` 대응 — 항목마다 폴더인지(링크는 따라가지 않음)·링크인지. 항목 분류 실패는 `Err` 로 센다.
pub fn scandir(path: &str) -> std::io::Result<Vec<Result<Entry, ()>>> {
    let mut out = Vec::new();
    for e in fs::read_dir(path)? {
        let e = match e {
            Ok(e) => e,
            Err(_) => {
                out.push(Err(()));
                continue;
            }
        };
        let name = e.file_name().to_string_lossy().into_owned();
        let full = join(path, &name);
        match e.file_type() {
            Ok(ft) => {
                let follow_dir = if ft.is_symlink() { fs::metadata(&full).map(|m| m.is_dir()).unwrap_or(false) } else { ft.is_dir() };
                let mtime = if ft.is_dir() || is_dwg_name(&name) { e.metadata().map(|m| epoch_secs(&m)).unwrap_or(0) } else { 0 };
                out.push(Ok(Entry { name, path: full, is_dir: ft.is_dir(), follow_dir, is_symlink: ft.is_symlink(), mtime }))
            }
            Err(_) => out.push(Err(())),
        }
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Normal,
    All,
    Dwg,
}

/// 중단 표식 — 파이썬 `threading.Event` 대응
pub type Stop = std::sync::Arc<AtomicBool>;

pub fn is_set(stop: &Option<&AtomicBool>) -> bool {
    stop.map(|s| s.load(Ordering::Relaxed)).unwrap_or(false)
}

/// 제품으로 잡은 폴더의 바로 아래 자식 가운데 제품 꼴(한 단계만).
fn bundle_children(parent: &str, kws: &[String], stats: &mut Stats) -> Vec<Row3> {
    let mut out = Vec::new();
    let Ok(children) = scandir(parent) else {
        stats.denied += 1;
        return out;
    };
    for c in children {
        let Ok(c) = c else {
            stats.denied += 1;
            continue;
        };
        if !c.is_dir {
            continue;
        }
        if kws.iter().any(|kw| c.name.contains(kw.as_str())) {
            stats.excl_keyword += 1;
            continue;
        }
        if let Some((n, v)) = classify_folder(&c.name) {
            out.push((n, v, c.path));
        }
    }
    out
}

pub type ProgressFn<'a> = &'a mut dyn FnMut(u64, u64, &str);
/// 드라이브 → 서버 주소 풀이(없으면 None)
pub type Resolve<'a> = &'a dyn Fn(&str) -> Option<String>;

/// 훑으며 만난 DWG 와 폴더 시각 — 경로는 훑은 그대로의 글자
#[derive(Debug, Clone, Default)]
pub struct DwgFound {
    /// (DWG 경로, 수정 시각)
    pub files: Vec<(String, i64)>,
    /// 폴더 경로 → 폴더 자체의 수정 시각
    pub dirs: std::collections::HashMap<String, i64>,
}

impl DwgFound {
    /// 폴더 → 그 아래(깊이 상관없이) DWG 가운데 가장 최근 수정 시각. 폴더 자체의 시각은 파일을 옮기거나 지워도 바뀌어 '도면을 언제 고쳤나' 를 말해 주지 못한다
    fn newest_below(&self, root: &str) -> std::collections::HashMap<String, i64> {
        let mut direct: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for (p, t) in &self.files {
            let e = direct.entry(split(p).0).or_insert(0);
            *e = (*e).max(*t);
        }
        let stop = root.trim_end_matches(is_sep).len();
        let mut out: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
        for (folder, t) in direct {
            let mut f = folder;
            while f.len() > stop {
                match out.get(&f) {
                    Some(have) if *have >= t => break, // 위쪽은 이미 이 시각 이상이다
                    _ => out.insert(f.clone(), t),
                };
                f = split(&f).0;
            }
        }
        out
    }
}

/// 대상 루트 아래를 훑어 (rows, stats). 원본 `scan_root`.
/// `dwg_files`: Some 이면 DWG 파일 경로·수정 시각과 폴더 시각을 거기에 더하고 제품 폴더 안도 DWG 만 찾으러 끝까지 내려간다.
/// `inventory`: Some 이면 폴더별 목록 기록(복사가 공유 색인으로 재사용)을 더한다.
#[allow(clippy::too_many_arguments)]
pub fn scan_root(
    root: &str,
    exclude_classes: &[String],
    exclude_keywords: &[String],
    stop: Option<&AtomicBool>,
    mut progress: Option<ProgressFn>,
    progress_every: u64,
    mut dwg_files: Option<&mut DwgFound>,
    mut inventory: Option<&mut Vec<inventory::DirRecord>>,
    all_mode: bool,
) -> (Vec<Row3>, Stats) {
    let mut stats = Stats::default();
    let mut rows: Vec<Row3> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let want_dwg = dwg_files.is_some();
    let mut stack: Vec<(String, String, Mode)> = vec![(root.to_string(), String::new(), if all_mode { Mode::All } else { Mode::Normal })];
    let stopped = |s: &Option<&AtomicBool>| is_set(s);
    macro_rules! add {
        ($row:expr) => {{
            let row: Row3 = $row;
            let k = root_key(&row.2);
            if seen.insert(k) {
                rows.push(row);
                stats.products += 1;
            }
        }};
    }
    while let Some((path, top, mode)) = stack.pop() {
        if stopped(&stop) {
            break;
        }
        let before = if inventory.is_some() { inventory::directory_stamp(&path) } else { None };
        let entries = match scandir(&path) {
            Ok(e) => e,
            Err(_) => {
                stats.denied += 1;
                continue;
            }
        };
        if let Some(inv) = inventory.as_deref_mut() {
            if let Some(rec) = inventory::capture(&path, &entries, before) {
                inv.push(rec);
            }
        }
        stats.dirs_visited += 1;
        if mode == Mode::Dwg {
            stats.dwg_dirs += 1;
        }
        let display_top = if !top.is_empty() {
            top.clone()
        } else {
            let b = basename(path.trim_end_matches(is_sep));
            if b.is_empty() {
                path.clone()
            } else {
                b
            }
        };
        for e in entries {
            if stopped(&stop) {
                break;
            }
            let Ok(e) = e else {
                stats.denied += 1;
                continue;
            };
            if !e.is_dir {
                if want_dwg && is_dwg_name(&e.name) {
                    if let Some(d) = dwg_files.as_deref_mut() {
                        d.files.push((e.path.clone(), e.mtime));
                    }
                    stats.dwg += 1;
                }
                continue;
            }
            let name = &e.name;
            if let Some(d) = dwg_files.as_deref_mut() {
                d.dirs.insert(e.path.clone(), e.mtime);
            }
            if mode == Mode::Dwg {
                if exclude_keywords.iter().any(|kw| name.contains(kw.as_str())) || exclude_classes.iter().any(|c| c == name) {
                    continue;
                }
                let t = if top.is_empty() { name.clone() } else { top.clone() };
                stack.push((e.path.clone(), t, Mode::Dwg));
                continue;
            }
            stats.scanned += 1;
            let cur_top = if top.is_empty() { name.clone() } else { top.clone() };
            if exclude_keywords.iter().any(|kw| name.contains(kw.as_str())) {
                stats.excl_keyword += 1;
                continue;
            }
            if exclude_classes.iter().any(|c| c == name) {
                stats.excl_class += 1;
                continue;
            }
            let cls = classify_folder(name);
            if mode == Mode::All {
                match cls {
                    Some((n, v)) => add!((n, v, e.path.clone())),
                    None => add!((name.clone(), String::new(), e.path.clone())),
                }
                stack.push((e.path.clone(), cur_top, Mode::All));
                continue;
            }
            if let Some((n, v)) = cls {
                add!((n, v, e.path.clone()));
                for child in bundle_children(&e.path, exclude_keywords, &mut stats) {
                    add!(child);
                }
                if want_dwg {
                    stack.push((e.path.clone(), cur_top, Mode::Dwg));
                }
                continue;
            }
            stack.push((e.path.clone(), cur_top, Mode::Normal));
        }
        if let Some(p) = progress.as_deref_mut() {
            if progress_every > 0 && stats.dirs_visited % progress_every == 0 {
                p(stats.scanned, stats.products, &display_top);
            }
        }
    }
    if let Some(p) = progress.as_mut() {
        p(stats.scanned, stats.products, "");
    }
    (rows, stats)
}

/// DWG 가 든 폴더의 업체명 — 가장 가까운 위 `제품명(업체명)` 꼴 폴더의 업체(없으면 빈 값).
pub fn dwg_vendor(folder: &str, cache: &mut std::collections::HashMap<String, String>) -> String {
    if let Some(v) = cache.get(folder) {
        return v.clone();
    }
    let mut vendor = String::new();
    let norm = win_path(folder);
    for part in norm.split(is_sep).rev() {
        if part.is_empty() {
            continue;
        }
        if let Some((_n, v)) = classify_folder(part) {
            vendor = v;
            break;
        }
    }
    cache.insert(folder.to_string(), vendor.clone());
    vendor
}

/// DWG 파일 하나 → 색인 줄 (파일 이름, 업체명, 경로, 루트)
pub fn dwg_row(path: &str, root: &str, cache: &mut std::collections::HashMap<String, String>) -> Row4 {
    let (folder, name) = split(path);
    [name, dwg_vendor(&folder, cache), path.to_string(), root.to_string()]
}

// ════════════════════════════════════════════════════════════════════════
//  여러 루트 — 접근 확인 후 차례로 훑어 합친다
// ════════════════════════════════════════════════════════════════════════
fn probe_root(root: &str) -> (bool, String) {
    if root.is_empty() {
        return (false, "빈 경로".into());
    }
    match fs::read_dir(root) {
        Ok(mut it) => {
            let _ = it.next();
            (true, String::new())
        }
        Err(e) => {
            use std::io::ErrorKind::*;
            let why = match e.kind() {
                NotFound => "없음".to_string(),
                PermissionDenied => "접근 거부".to_string(),
                _ => {
                    // 폴더가 아닌 경로는 운영체제마다 오류 종류가 달라 따로 본다
                    if Path::new(root).is_file() {
                        "폴더 아님".to_string()
                    } else {
                        format!("접근 불가({})", e)
                    }
                }
            };
            (false, why)
        }
    }
}

/// 루트에 지금 들어갈 수 있나 — (ok, 사유). 끊긴 네트워크 드라이브가 오래 붙잡지 않게 별도 스레드에서 확인하고
/// `timeout` 초가 지나면 "응답 없음".
pub fn check_root(root: &str, timeout: f64) -> (bool, String) {
    let (tx, rx) = mpsc::channel();
    let r = root.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(probe_root(&r));
    });
    match rx.recv_timeout(Duration::from_secs_f64(timeout)) {
        Ok(v) => v,
        Err(_) => (false, format!("응답 없음({}초)", fmt_g(timeout))),
    }
}

/// 파이썬 `%g`
pub fn fmt_g(f: f64) -> String {
    if f == f.trunc() && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        format!("{f}")
    }
}

#[derive(Debug, Clone, Default)]
pub struct MultiResult {
    pub rows: Vec<Row4>,
    pub dwg: Option<Vec<Row4>>,
    /// `rows` 와 나란한 수정 시각(그 폴더 아래 가장 최근 DWG, 없으면 폴더 자체). DWG 를 모으지 않았으면 모두 0
    pub row_times: Vec<i64>,
    /// `dwg` 와 나란한 파일 수정 시각
    pub dwg_times: Vec<i64>,
    pub stats: Stats,
    pub roots_ok: u64,
    pub roots_skipped: u64,
    pub dup_paths: u64,
    /// 루트마다 {root, ok, reason, rows, scanned, denied[, dwg]}
    pub root_meta: Vec<Value>,
    pub skipped: Vec<(String, String)>,
    pub cancelled: bool,
    pub created_at: String,
    pub elapsed: f64,
    pub inventory: Vec<inventory::DirRecord>,
}

impl MultiResult {
    /// 원본 `meta["root"]` — 훑은 루트를 " | " 로 이은 글자
    #[cfg(test)]
    pub fn root_text(&self) -> String {
        self.root_meta
            .iter()
            .filter(|m| m.get("ok").and_then(|v| v.as_bool()) == Some(true))
            .map(|m| m.get("root").and_then(|v| v.as_str()).unwrap_or("").to_string())
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

/// 지금 시각(지역) — 화면 쪽 명령이 chrono 를 따로 들이지 않게
pub fn now_local() -> chrono::NaiveDateTime {
    chrono::Local::now().naive_local()
}

pub fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 파이썬 `round(x, n)`(은행가 반올림 대신 단순 반올림 — 시간 표시에만 쓴다)
pub fn round_to(x: f64, n: i32) -> f64 {
    let m = 10f64.powi(n);
    (x * m).round() / m
}

/// 색인에 담는 줄 차례 — 폴더는 이름, DWG 는 이름·경로(대소문자 무시). 줄에 딸린 수정 시각이 함께 움직인다
pub fn sort_rows(rows: &mut [(Row4, i64)]) {
    rows.sort_by(|a, b| a.0[0].cmp(&b.0[0]));
}
pub fn sort_dwg(rows: &mut [(Row4, i64)]) {
    rows.sort_by(|a, b| (a.0[0].to_lowercase(), a.0[2].to_lowercase()).cmp(&(b.0[0].to_lowercase(), b.0[2].to_lowercase())));
}

/// 대상 폴더 여러 개를 훑어 하나로 합친다. 원본 `build_index_multi`.
/// `want_dwg`: DWG 파일도 모은다. `want_inventory`: 폴더별 목록 기록도 모은다(복사의 공유 색인).
pub fn build_index_multi(
    roots: &[String],
    rules: &Rules,
    stop: Option<&AtomicBool>,
    mut progress: Option<ProgressFn>,
    check: &dyn Fn(&str) -> (bool, String),
    want_dwg: bool,
    want_inventory: bool,
) -> MultiResult {
    let t0 = Instant::now();
    let root_list = norm_roots(roots);
    let mut res = MultiResult::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut rows: Vec<(Row4, i64)> = Vec::new();
    let mut dwg: Vec<(Row4, i64)> = Vec::new();
    let mut dwg_seen: HashSet<String> = HashSet::new();
    let mut vcache = std::collections::HashMap::new();
    let n_roots = root_list.len();
    for (i, root) in root_list.iter().enumerate() {
        if is_set(&stop) {
            res.cancelled = true;
            break;
        }
        let label = format!("[{}/{}] {}", i + 1, n_roots, root);
        if let Some(p) = progress.as_deref_mut() {
            p(res.stats.scanned, res.stats.products, &format!("확인 중 {label}"));
        }
        let (ok, reason) = check(root);
        if !ok {
            res.skipped.push((root.clone(), reason.clone()));
            let mut m = json!({"root": root, "ok": false, "reason": reason, "rows": 0, "scanned": 0, "denied": 0});
            if want_dwg {
                m["dwg"] = json!(0);
            }
            res.root_meta.push(m);
            res.roots_skipped += 1;
            continue;
        }
        let (base_s, base_p) = (res.stats.scanned, res.stats.products);
        let mut r_dwg = DwgFound::default();
        let mut inv_part: Vec<inventory::DirRecord> = Vec::new();
        let mut sub = |s: u64, p: u64, top: &str| {
            if let Some(pg) = progress.as_deref_mut() {
                let txt = if top.is_empty() { label.clone() } else { format!("{label} — {top}") };
                pg(base_s + s, base_p + p, &txt);
            }
        };
        let (r_rows, r_stats) = scan_root(
            root,
            &rules.exclude_classes,
            &rules.exclude_keywords,
            stop,
            Some(&mut sub),
            40,
            if want_dwg { Some(&mut r_dwg) } else { None },
            if want_inventory { Some(&mut inv_part) } else { None },
            true,
        );
        res.inventory.extend(inv_part);
        res.stats.scanned += r_stats.scanned;
        res.stats.products += r_stats.products;
        res.stats.excl_class += r_stats.excl_class;
        res.stats.excl_keyword += r_stats.excl_keyword;
        res.stats.denied += r_stats.denied;
        res.stats.dirs_visited += r_stats.dirs_visited;
        let mut kept = 0u64;
        let newest = r_dwg.newest_below(root);
        for (name, vendor, path) in r_rows {
            let key = win_path(&path).to_lowercase();
            if !seen.insert(key) {
                res.dup_paths += 1;
                continue;
            }
            let t = newest.get(&path).or_else(|| r_dwg.dirs.get(&path)).copied().unwrap_or(0);
            rows.push(([name, vendor, path, root.clone()], t));
            kept += 1;
        }
        res.roots_ok += 1;
        let mut rm = json!({"root": root, "ok": true, "reason": "", "rows": kept, "scanned": r_stats.scanned, "denied": r_stats.denied});
        if want_dwg {
            res.stats.dwg_dirs += r_stats.dwg_dirs;
            let mut n_dwg = 0u64;
            for (path, t) in r_dwg.files {
                let key = win_path(&path).to_lowercase();
                if !dwg_seen.insert(key) {
                    continue;
                }
                dwg.push((dwg_row(&path, root, &mut vcache), t));
                n_dwg += 1;
            }
            res.stats.dwg += n_dwg;
            rm["dwg"] = json!(n_dwg);
        }
        res.root_meta.push(rm);
        if is_set(&stop) {
            res.cancelled = true;
            break;
        }
    }
    sort_rows(&mut rows);
    (res.rows, res.row_times) = rows.into_iter().unzip();
    if want_dwg {
        sort_dwg(&mut dwg);
        let (d, t) = dwg.into_iter().unzip();
        res.dwg = Some(d);
        res.dwg_times = t;
    }
    let elapsed = t0.elapsed().as_secs_f64();
    res.elapsed = elapsed;
    res.created_at = now_text();
    if let Some(p) = progress.as_mut() {
        p(res.stats.scanned, res.stats.products, "");
    }
    res
}

// ════════════════════════════════════════════════════════════════════════
//  경로 · 링크 — 드라이브→서버 주소 · file:/// 인코딩 (원본 그대로)
// ════════════════════════════════════════════════════════════════════════
/// 연결된 네트워크 드라이브(`"R:"`)의 서버 주소. 연결이 아니거나 못 읽으면 None. 윈도 `WNetGetConnectionW`.
pub fn drive_unc(drive: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "mpr")]
        extern "system" {
            fn WNetGetConnectionW(local: *const u16, remote: *mut u16, len: *mut u32) -> u32;
        }
        let w: Vec<u16> = std::ffi::OsStr::new(drive).encode_wide().chain(Some(0)).collect();
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        // SAFETY: 널 끝 문자열과 길이가 맞는 버퍼를 넘긴다.
        let rc = unsafe { WNetGetConnectionW(w.as_ptr(), buf.as_mut_ptr(), &mut size) };
        // 0 = 성공, 1201 = 연결은 기억하지만 지금 끊김(주소는 채워 준다)
        if rc == 0 || rc == 1201 {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let s = String::from_utf16_lossy(&buf[..end]);
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let _ = drive;
        None
    }
}

/// 드라이브 경로를 서버 주소 경로로. 연결이 아니면 정규화만 한 경로 그대로.
pub fn to_server_path(path: &str, resolve: Option<Resolve>) -> String {
    let p = win_path(path);
    let (drv, rest) = splitdrive(&p);
    let Some(resolve) = resolve else { return p };
    if drv.chars().count() != 2 || !drv.ends_with(':') {
        return p;
    }
    let Some(unc) = resolve(&drv.to_uppercase()).filter(|u| !u.is_empty()) else { return p };
    let base = win_path(&unc);
    let base = base.trim_end_matches('\\');
    let rest = rest.trim_matches('\\');
    if rest.is_empty() {
        base.to_string()
    } else {
        format!("{base}\\{rest}")
    }
}

/// `ntpath.splitdrive` — ("C:", 나머지)
pub fn splitdrive(p: &str) -> (String, String) {
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && (b[0] as char).is_alphabetic() {
        return (p[..2].to_string(), p[2..].to_string());
    }
    (String::new(), p.to_string())
}

/// `file:///` + 경로(역슬래시 그대로) — `%` `#`(기본은 공백도) 퍼센트 인코딩. minimal 은 공백을 그대로 둔 짧은 모양.
pub fn file_url(path: &str, minimal: bool) -> String {
    let mut o = String::from("file:///");
    for ch in win_path(path).chars() {
        match ch {
            '%' => o.push_str("%25"),
            '#' => o.push_str("%23"),
            ' ' if !minimal => o.push_str("%20"),
            c => o.push(c),
        }
    }
    o
}

/// `file_url` 을 되돌린다(검사·확인용)
#[cfg(test)]
pub fn url_to_path(url: &str) -> String {
    let s = if url.len() >= 8 && url[..8].eq_ignore_ascii_case("file:///") { &url[8..] } else { url };
    win_path(&percent_decode(s))
}

#[cfg(test)]
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// ▶ 열기 링크 하나 — (url, 종류). 종류: server · drive · `…_short`(공백 그대로) · parent(윗 폴더로) · too_long.
pub fn link_for(path: &str, resolve: Option<Resolve>) -> (String, String) {
    let disp = win_path(path);
    let mut bases: Vec<(String, &str)> = Vec::new();
    if resolve.is_some() {
        let srv = to_server_path(&disp, resolve);
        if srv != disp {
            bases.push((srv, "server"));
        }
    }
    bases.push((disp.clone(), "drive"));
    for (base, kind) in &bases {
        for minimal in [false, true] {
            let u = file_url(base, minimal);
            if u.chars().count() <= HYPERLINK_MAX {
                return (u, if minimal { format!("{kind}_short") } else { kind.to_string() });
            }
        }
    }
    let parent = dirname(&disp);
    if !parent.is_empty() && parent != disp {
        return (link_for(&parent, resolve).0, "parent".into());
    }
    (file_url(&disp, true), "too_long".into())
}

/// 폴더 열기 대상 — 경로가 있으면 그대로, 없으면 서버 주소 경로, 둘 다 없으면 None. 원본 `open_target`.
pub fn open_target(path: &str, isdir: &dyn Fn(&str) -> bool, resolve: Option<Resolve>) -> Option<String> {
    let p = win_path(path);
    if p.is_empty() {
        return None;
    }
    if isdir(&p) {
        return Some(p);
    }
    let srv = to_server_path(&p, resolve);
    if srv != p && isdir(&srv) {
        return Some(srv);
    }
    None
}

pub fn parent_dir(path: &str) -> String {
    let p = win_path(path);
    let d = dirname(&p);
    if !d.is_empty() && d != p {
        d
    } else {
        p
    }
}

/// 열 폴더 + 탐색기에서 고를 이름(없으면 `None`). 원본 `ui/tabs/drawing_index.py` 의 `explorer.Reveal`(1.44.0).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Reveal {
    pub folder: String,
    pub select: Option<String>,
}

/// 열 경로 — `parent`([폴더 열기]·[상위 폴더 열기])면 든 폴더 + 그 안에서 고를 이름, 아니면 경로 그대로(원본 `_open_path`).
pub fn reveal_of(path: &str, parent: bool) -> Reveal {
    if !parent {
        return Reveal { folder: path.to_string(), select: None };
    }
    Reveal { folder: parent_dir(path), select: Some(basename(&win_path(path.trim()))).filter(|n| !n.is_empty()) }
}

/// 고른 줄들이 열 곳 — 같은 곳(대소문자·구분자 무시)은 한 번만. 원본 `open_selected` 의
/// `list({normcase(normpath(x)): x for x in reversed(paths)}.values())[::-1]`: 값은 **처음** 나온 것(그 줄의 고를 이름을 지닌다),
/// 순서는 **마지막**으로 나온 자리 차례다.
pub fn open_plan<S: AsRef<str>>(paths: &[S], parent: bool) -> Vec<Reveal> {
    let mut slots: Vec<(String, Reveal)> = Vec::new(); // 역순으로 훑어 처음 나온 키 자리를 지닌다
    for p in paths.iter().rev() {
        let r = reveal_of(p.as_ref(), parent);
        let key = win_path(&r.folder).to_lowercase();
        match slots.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = r, // 앞 줄이 값을 덮어쓴다(자리는 그대로)
            None => slots.push((key, r)),
        }
    }
    slots.into_iter().rev().map(|(_, r)| r).collect()
}

/// 파일 서명 (수정 시각 ns, 크기) — 다른 프로그램이 바꿨는지 볼 때. 없으면 None.
pub fn file_sig(path: &Path) -> Option<(u128, u64)> {
    let m = fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some((t, m.len()))
}

/// 설정 `drawing_index` 섹션에서 켬/끔 하나 — 참·거짓이 아닌 값은 default.
pub fn load_flag(key: &str, default: bool, path: Option<&Path>) -> bool {
    settings::get_section(SECTION, path).get(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

pub fn save_flag(key: &str, on: bool, path: Option<&Path>) -> Result<(), settings::Error> {
    settings::update_section(SECTION, &json!({ key: on }), path).map(|_| ())
}
