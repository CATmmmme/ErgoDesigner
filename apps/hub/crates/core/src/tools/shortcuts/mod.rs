//! 바로가기(옛 MDesign 런처의 버튼 페이지) — 데이터·실행·편집 규칙. **화면 없음.** 원본: drawbom/core/shortcuts.py (+ core/winicon.py·core/pngio.py)
//!
//! 파일: `user_path("data/shortcuts.json")` — 옛 런처 `launcher.json` 과 같은 모양:
//!
//! ```json
//! {"version": 1, "columns": "자동", "size": "보통",
//!  "categories": [{"name": "분류", "items": [
//!      {"name": "이름", "kind": "folder", "target": "경로", "args": "", "workdir": "", "badge": "",
//!       "note": "메모(있을 때만)"}]}]}
//! ```
//!
//! 옛 런처에서 그대로 옮긴 규칙(launcher.py 기준):
//!
//! - 읽기([`normalize`]): 최상위가 객체이고 `categories` 가 있어야 한다. size 는 작게/보통/크게 밖이면 보통, 이름 60자·카테고리 이름 40자·
//!   표시 문자(badge) 2자로 자른다, 모르는 kind 는 folder, 빈 이름은 "이름없음", 카테고리가 하나도 없으면 기본 카테고리 3개. 깨진 파일은
//!   기본값(여기서는 + 경고 문구).
//! - 실행([`launch::launch`]): url 은 `scheme://` 가 없으면 https:// 를 붙여 브라우저, cmd 는 대상+인수를 셸로(작업 폴더가 없으면 첫 낱말
//!   파일의 폴더), folder/file 은 경로가 없으면 오류, folder 는 파일이면 그 상위 폴더를 탐색기로, file 은 인수가 있거나 실행 파일(.exe 등)이면
//!   직접 띄우고(작업 폴더 = 지정 또는 그 파일 폴더) 아니면 연결 프로그램으로. 없는 작업 폴더는 조용히 무시.
//! - 끌어놓기([`add_paths`]·[`guess_kind`]): 이름 = 파일 이름, 폴더면 folder, 아니면 file.
//! - 관리 카테고리(`managed`)는 DrawBOM 에 해당 없어 읽을 때·저장할 때 뺀다.
//!
//! 키 순서·모르는 키는 파이썬 `dict` 처럼 지킨다(그래서 값은 `serde_json::Value`/`Map` — `preserve_order`). `pop` 은 `shift_remove`.
//!
//! 파이썬 판과 다른 점은 docs/tools/shortcuts.md. 줄 번호는 파이썬 원본(0.7.x~1.18.x 합친 판) 기준.

pub mod icons;
pub mod launch;
pub mod ops;
pub mod pathfn;
pub mod png;
pub mod status;
#[cfg(windows)]
mod winicon;

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::labeltags;
use crate::paths;
use crate::py::{py_repr, truthy};
use crate::settings;

use pathfn::Flavor;

pub type Obj = Map<String, Value>;

// ════════════════════════════════════════════════════════════════════════
//  상수 (원본 shortcuts.py 46~111줄)
// ════════════════════════════════════════════════════════════════════════
pub const DATA_REL: &str = "data/shortcuts.json";
/// 시험용 — 옛 런처 사용자 폴더(OfficeLauncher) 자리 교체.
pub const ENV_LAUNCHER_DIR: &str = "ERGOHUB_LAUNCHER_DIR";
pub const LAUNCHER_DIR_NAME: &str = "OfficeLauncher";
pub const LAUNCHER_FILE: &str = "launcher.json";

/// `(키, 화면 이름)` — 원본 `KINDS`.
pub const KINDS: [(&str, &str); 4] = [("folder", "폴더 열기"), ("file", "프로그램 / 파일"), ("url", "웹주소"), ("cmd", "명령어 / 배치")];
pub const KIND_SHORT: [(&str, &str); 4] = [("folder", "폴더"), ("file", "파일"), ("url", "웹"), ("cmd", "명령")];

/// 옛 런처 SIZES — `(키, (w, h, 글자크기pt, 아이콘px))`. 화면은 이 비율을 본문 글자 크기에 맞춰 키운다.
/// `(폭, 높이, 글자 크기 pt, 아이콘 px)`.
pub type SizeSpec = (i64, i64, i64, i64);
pub const SIZES: [(&str, SizeSpec); 3] = [("작게", (132, 74, 9, 15)), ("보통", (164, 92, 10, 19)), ("크게", (206, 112, 11, 24))];
pub const SIZE_ORDER: [&str; 3] = ["작게", "보통", "크게"];
pub const COLUMN_CHOICES: [&str; 9] = ["자동", "1", "2", "3", "4", "5", "6", "7", "8"];
pub const NEW_CAT_NAME: &str = "분류 1";
pub const ITEM_KEYS: [&str; 6] = ["name", "kind", "target", "args", "workdir", "badge"];
pub const NAME_MAX: usize = 60;
pub const CAT_MAX: usize = 40;
pub const BADGE_MAX: usize = 2;
pub const ICONS_REL: &str = "shortcuts/icons";
pub const ICON_KINDS: [&str; 3] = ["default", "file", "badge"];
/// 보기(0.6.0) — 버튼(지금)·아이콘만·아이콘+이름·한 줄 목록. 인스턴스마다(카테고리별 덮어쓰기 가능).
pub const VIEWS: [&str; 4] = ["buttons", "icons", "icon_names", "list"];
pub const VIEW_LABEL: [(&str, &str); 4] = [("buttons", "버튼"), ("icons", "아이콘만"), ("icon_names", "아이콘+이름"), ("list", "목록")];
/// 옛 런처 화면 상태 — 가져오지 않는다.
pub const IMPORT_DROP_KEYS: [&str; 2] = ["todo_panel", "tab_split"];
pub const EXECUTABLE_EXT: [&str; 6] = [".exe", ".com", ".bat", ".cmd", ".msi", ".ps1"];
/// cmd.exe 가 PATH 없이 스스로 처리하는 명령(옛 `CMD_BUILTINS`).
pub const CMD_BUILTINS: [&str; 42] = [
    "assoc", "break", "call", "cd", "chdir", "cls", "color", "copy", "date", "del", "dir", "echo", "endlocal", "erase", "for", "ftype", "goto", "if", "md",
    "mkdir", "mklink", "move", "path", "pause", "popd", "prompt", "pushd", "rd", "rem", "ren", "rename", "rmdir", "set", "setlocal", "shift", "start",
    "time", "title", "type", "ver", "verify", "vol",
];

pub fn kind_name(kind: &str) -> Option<&'static str> {
    KINDS.iter().find(|(k, _)| *k == kind).map(|(_, n)| *n)
}

pub fn size_of(key: &str) -> Option<SizeSpec> {
    SIZES.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

pub fn view_label(view: &str) -> Option<&'static str> {
    VIEW_LABEL.iter().find(|(k, _)| *k == view).map(|(_, n)| *n)
}

/// 화면이 알아야 하는 상수 한 묶음(`shortcuts_load` 가 같이 돌려준다 — 화면이 값을 따로 베끼지 않게).
pub fn consts() -> Value {
    json!({
        "kinds": KINDS.iter().map(|(k, n)| json!({"key": k, "name": n, "short": KIND_SHORT.iter().find(|(x, _)| x == k).map(|(_, s)| *s)})).collect::<Vec<_>>(),
        "sizes": SIZE_ORDER,
        "columns": COLUMN_CHOICES,
        "views": VIEWS.iter().map(|v| json!({"key": v, "label": view_label(v)})).collect::<Vec<_>>(),
        "name_max": NAME_MAX, "cat_max": CAT_MAX, "badge_max": BADGE_MAX,
        "new_cat_name": NEW_CAT_NAME,
    })
}

// ════════════════════════════════════════════════════════════════════════
//  파이썬 값 규칙 도우미
// ════════════════════════════════════════════════════════════════════════
/// 파이썬 `str(v)`.
pub(crate) fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// `str(d.get(key, ""))` — 없으면 빈 글, 값이 null 이면 "None".
fn get_str(o: &Obj, key: &str) -> String {
    o.get(key).map(py_str).unwrap_or_default()
}

/// `str(d.get(key) or "")`.
fn get_str_or_empty(o: &Obj, key: &str) -> String {
    match o.get(key) {
        Some(v) if truthy(v) => py_str(v),
        _ => String::new(),
    }
}

/// 파이썬 `int(v)` — 되면 `Some`, `TypeError`·`ValueError` 면 `None`.
fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(*b as i64),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::String(s) => s.trim().replace('_', "").parse::<i64>().ok(),
        _ => None,
    }
}

/// `s[:n]` — 글자(코드 포인트) 단위로 자른다.
pub(crate) fn clip_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// `^s[0-9a-f]{8}$`(파이썬 `$` 는 끝의 줄바꿈 하나 앞에서도 맞는다 — 원본이 그 상태로 쓴다).
fn is_id(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    s.len() == 9 && s.starts_with('s') && s[1..].bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `^#[0-9a-fA-F]{6}$`(같은 `$` 규칙).
pub(crate) fn is_hex(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// `^[A-Za-z0-9_\-.]{1,80}\.png$`(같은 `$` 규칙).
fn is_copy_name(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    match s.strip_suffix(".png") {
        Some(stem) => (1..=80).contains(&stem.chars().count()) && stem.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')),
        None => false,
    }
}

// ════════════════════════════════════════════════════════════════════════
//  자리
// ════════════════════════════════════════════════════════════════════════
pub fn data_path() -> io::Result<PathBuf> {
    paths::user_path(DATA_REL)
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

/// 옛 런처 사용자 파일 `%APPDATA%\OfficeLauncher\launcher.json`(`ERGOHUB_LAUNCHER_DIR` 로 교체). 만들지 않는다.
///
/// 시험·점검 자리(`ERGOHUB_USER_DIR` 또는 `ERGOHUB_LEGACY_DIR` 가 있음)에서 `ERGOHUB_LAUNCHER_DIR` 가 없으면 실물 옛 런처를 보지 않는다
/// (그 자리 안의 없는 경로) — 시험·캡처가 이 PC 의 실제 버튼을 읽지 않게. 원본 `legacy_launcher_path`(121줄).
pub fn legacy_launcher_path() -> PathBuf {
    if let Some(env) = env_nonempty(ENV_LAUNCHER_DIR) {
        return PathBuf::from(env).join(LAUNCHER_FILE);
    }
    if let Some(root) = paths::env_user_dir().or_else(|| env_nonempty(paths::ENV_LEGACY_DIR)) {
        return PathBuf::from(root).join(format!("_{LAUNCHER_DIR_NAME}_없음")).join(LAUNCHER_FILE);
    }
    let root = match env_nonempty("APPDATA") {
        Some(base) => PathBuf::from(base),
        None => std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")).unwrap_or_else(|| PathBuf::from(".config")),
    };
    root.join(LAUNCHER_DIR_NAME).join(LAUNCHER_FILE)
}

// ════════════════════════════════════════════════════════════════════════
//  모양 다듬기·읽기·저장
// ════════════════════════════════════════════════════════════════════════
pub fn default_data() -> Value {
    json!({
        "version": 1,
        "columns": "자동",
        "size": "보통",
        "categories": [
            {"name": "자주 쓰는 폴더", "items": []},
            {"name": "프로그램", "items": []},
            {"name": "사내 시스템", "items": []},
        ],
    })
}

/// 항목 하나를 옛 런처 규칙으로 다듬는다(모르는 키는 버린다 — note 만 더 둔다). 키 순서: name·kind·target·args·workdir·badge·[note]·[id]·[label]·[icon].
pub fn normalize_item(it: &Obj) -> Obj {
    let mut out = Obj::new();
    let name = clip_chars(&get_str(it, "name"), NAME_MAX);
    out.insert("name".into(), Value::String(if name.is_empty() { "이름없음".into() } else { name }));
    let kind = match it.get("kind") {
        Some(Value::String(k)) if kind_name(k).is_some() => k.clone(),
        _ => "folder".into(),
    };
    out.insert("kind".into(), Value::String(kind));
    out.insert("target".into(), Value::String(get_str(it, "target")));
    out.insert("args".into(), Value::String(get_str(it, "args")));
    out.insert("workdir".into(), Value::String(get_str(it, "workdir")));
    out.insert("badge".into(), Value::String(clip_chars(&get_str(it, "badge"), BADGE_MAX)));
    if let Some(note) = it.get("note").filter(|n| truthy(n)) {
        out.insert("note".into(), Value::String(py_str(note)));
    }
    if let Some(Value::String(id)) = it.get("id") {
        if is_id(id) {
            out.insert("id".into(), Value::String(id.clone()));
        }
    }
    if let Some(Value::String(l)) = it.get("label") {
        if labeltags::is_label(l) {
            out.insert("label".into(), Value::String(l.clone()));
        }
    }
    if let Some(icon) = normalize_icon(it.get("icon")) {
        out.insert("icon".into(), icon);
    }
    out
}

/// 아이콘 값 다듬기 — 기본(없음)이면 `None`.
pub fn normalize_icon(v: Option<&Value>) -> Option<Value> {
    let v = v?.as_object()?;
    match v.get("kind").and_then(Value::as_str) {
        Some("file") => {
            let path = get_str_or_empty(v, "path");
            let copy = get_str_or_empty(v, "copy");
            if path.is_empty() && copy.is_empty() {
                return None;
            }
            let idx = v.get("index").filter(|i| truthy(i)).and_then(py_int).unwrap_or(0);
            let mut out = Obj::new();
            out.insert("kind".into(), json!("file"));
            out.insert("path".into(), Value::String(path));
            out.insert("index".into(), json!(idx));
            if !copy.is_empty() && is_copy_name(&copy) {
                out.insert("copy".into(), Value::String(copy));
            }
            Some(Value::Object(out))
        }
        Some("badge") => {
            let text = clip_chars(get_str_or_empty(v, "text").trim(), BADGE_MAX);
            if text.is_empty() {
                return None;
            }
            let col = match v.get("color") {
                Some(Value::String(c)) if labeltags::is_label(c) || is_hex(c) => c.clone(),
                _ => "blue".into(),
            };
            Some(json!({"kind": "badge", "text": text, "color": col}))
        }
        _ => None,
    }
}

/// 새 항목 id(`s` + 16진 8자리, `taken` 과 안 겹치게). `rng` 는 0..2^32 값 — 시험에서 고정할 수 있다.
pub fn new_item_id_with(taken: &HashSet<String>, rng: &mut dyn FnMut() -> u32) -> String {
    loop {
        let i = format!("s{:08x}", rng());
        if !taken.contains(&i) {
            return i;
        }
    }
}

pub fn new_item_id(taken: &HashSet<String>) -> String {
    new_item_id_with(taken, &mut png::random_u32)
}

/// 데이터에 든 항목 id 전부.
pub fn all_ids(data: &Value) -> HashSet<String> {
    let mut out = HashSet::new();
    for c in data.get("categories").and_then(Value::as_array).into_iter().flatten() {
        for it in c.get("items").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = it.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                out.insert(id.to_string());
            }
        }
    }
    out
}

/// id 가 없거나 겹치는 항목에 새 id 를 붙인다(제자리). 붙인 수 — 0 이 아니면 저장해 두어야 한다.
pub fn ensure_ids(data: &mut Value) -> usize {
    ensure_ids_with(data, &mut |_, taken| new_item_id(taken))
}

/// [`ensure_ids`] 의 새 id 를 `make(항목, 이미 쓴 id)` 로 정한다.
pub fn ensure_ids_with(data: &mut Value, make: &mut dyn FnMut(&Value, &HashSet<String>) -> String) -> usize {
    let mut seen: HashSet<String> = HashSet::new();
    let mut n = 0;
    let shape: Vec<usize> = cats_of(data).iter().map(|c| c.get("items").and_then(Value::as_array).map_or(0, Vec::len)).collect();
    for (ci, len) in shape.into_iter().enumerate() {
        for ii in 0..len {
            let cur = cats_of(data)[ci]["items"][ii].get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
            let need = match &cur {
                None => true,
                Some(id) => seen.contains(id),
            };
            if need {
                let taken: HashSet<String> = seen.union(&all_ids(data)).cloned().collect();
                let id = make(&cats_of(data)[ci]["items"][ii], &taken);
                if let Some(o) = cats_of_mut(data)[ci]["items"][ii].as_object_mut() {
                    o.insert("id".into(), Value::String(id));
                }
                n += 1;
            }
            if let Some(id) = cats_of(data)[ci]["items"][ii].get("id").and_then(Value::as_str) {
                seen.insert(id.to_string());
            }
        }
    }
    n
}

pub fn icons_dir() -> io::Result<PathBuf> {
    Ok(paths::user_path(format!("{ICONS_REL}/x"))?.parent().map(Path::to_path_buf).unwrap_or_default())
}

/// 파일 아이콘의 PNG 사본 자리(없거나 이름이 틀리면 `None`).
pub fn icon_copy_path(icon: &Value) -> Option<PathBuf> {
    let copy = icon.as_object()?.get("copy").filter(|c| truthy(c))?;
    let name = py_str(copy);
    if !is_copy_name(&name) {
        return None;
    }
    icons_dir().ok().map(|d| d.join(name))
}

/// 보일 글자 배지 — 새 `icon` 배지 또는 옛 `badge` 필드(색 없음 → 강조 글자색).
#[cfg(test)]
pub fn badge_of(item: &Value) -> Option<Value> {
    if let Some(ic) = item.get("icon").and_then(Value::as_object) {
        match ic.get("kind").and_then(Value::as_str) {
            Some("badge") => return Some(Value::Object(ic.clone())),
            Some("file") => return None,
            _ => {}
        }
    }
    let b = item.get("badge").filter(|b| truthy(b)).map(py_str).unwrap_or_default();
    let b = b.trim();
    if b.is_empty() {
        None
    } else {
        Some(json!({"kind": "badge", "text": clip_chars(b, BADGE_MAX), "color": null}))
    }
}

/// "자동" 또는 "1"~"8"(옛 런처는 콤보 글자 그대로 저장).
pub fn normalize_columns(v: Option<&Value>) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => py_str(v).trim().to_string(),
    };
    if COLUMN_CHOICES.contains(&s.as_str()) {
        s
    } else {
        "자동".into()
    }
}

/// 옛 `_load_cfg_file` 규칙. 형식 오류면 `Err("형식 오류")`. 모르는 최상위 키는 그대로 둔다.
pub fn normalize(raw: &Value, drop_managed: bool) -> Result<Value, String> {
    let Some(raw_o) = raw.as_object().filter(|o| o.contains_key("categories")) else { return Err("형식 오류".into()) };
    let mut c = raw_o.clone();
    c.entry("version").or_insert(json!(1));
    let cols = normalize_columns(c.get("columns").or(Some(&json!("자동"))));
    c.insert("columns".into(), Value::String(cols));
    if !c.get("size").and_then(Value::as_str).is_some_and(|s| size_of(s).is_some()) {
        c.insert("size".into(), json!("보통"));
    }
    let mut cats: Vec<Value> = Vec::new();
    for cat in c.get("categories").and_then(Value::as_array).into_iter().flatten() {
        let Some(cat) = cat.as_object() else { continue };
        if drop_managed && cat.get("managed").is_some_and(truthy) {
            continue;
        }
        let items: Vec<Value> =
            cat.get("items").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).map(|it| Value::Object(normalize_item(it))).collect();
        let name = clip_chars(&cat.get("name").map(py_str).unwrap_or_else(|| "분류".into()), CAT_MAX);
        cats.push(json!({"name": name, "items": items}));
    }
    let cats = if cats.is_empty() { default_data()["categories"].as_array().cloned().unwrap_or_default() } else { cats };
    c.insert("categories".into(), Value::Array(cats));
    Ok(Value::Object(c))
}

/// `(데이터, 경고문구)`. 파일이 없으면 기본값·경고 없음, 깨졌으면 기본값 + 경고. `migrate` 면 id 가 없는 항목에 id 를 붙여 바로 저장한다
/// (0.6.0 — 항목 id 는 저장 형식). 원본 `load`(291줄).
pub fn load(path: Option<&Path>, migrate: bool) -> (Value, String) {
    let p = match path {
        Some(p) => p.to_path_buf(),
        None => match data_path() {
            Ok(p) => p,
            Err(e) => return (default_data(), format!("바로가기 자리를 정하지 못해 기본값으로 보입니다({e}).")),
        },
    };
    if !p.is_file() {
        return (default_data(), String::new());
    }
    let broken = |kind: &str, msg: &str| {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        (default_data(), format!("바로가기 파일을 읽지 못해 기본값으로 보입니다({kind}: {msg}). 저장하면 깨진 파일은 {name}.broken 로 남깁니다."))
    };
    let bytes = match fs::read(&p) {
        Ok(b) => b,
        Err(e) => return broken(io_name(&e), &e.to_string()),
    };
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => return broken("UnicodeDecodeError", &e.to_string()),
    };
    let raw: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => return broken("JSONDecodeError", &e.to_string()),
    };
    let mut data = match normalize(&raw, true) {
        Ok(d) => d,
        Err(e) => return broken("ValueError", &e),
    };
    if migrate && ensure_ids(&mut data) > 0 {
        let _ = save(&data, Some(&p), false); // OSError 는 무시(원본)
    }
    (data, String::new())
}

/// 파이썬 예외 이름(화면 문구용).
pub(crate) fn io_name(e: &io::Error) -> &'static str {
    match e.kind() {
        io::ErrorKind::NotFound => "FileNotFoundError",
        io::ErrorKind::PermissionDenied => "PermissionError",
        io::ErrorKind::AlreadyExists => "FileExistsError",
        _ => "OSError",
    }
}

/// 저장할 글 — `json.dumps(ensure_ascii=False, indent=2) + "\n"`, 관리 카테고리는 뺀다.
pub fn to_json(data: &Value) -> String {
    let mut out = data.clone();
    if let Some(cats) = out.get_mut("categories").and_then(Value::as_array_mut) {
        cats.retain(|c| !c.get("managed").is_some_and(truthy));
    }
    format!("{}\n", settings::dumps(&out))
}

/// 원자적으로 저장. `keep_broken` 이면 지금 파일을 `<이름>.broken` 으로 먼저 복사해 둔다(깨진 파일을 덮어 잃지 않게). 실패하면 오류.
pub fn save(data: &Value, path: Option<&Path>, keep_broken: bool) -> io::Result<PathBuf> {
    let p = match path {
        Some(p) => p.to_path_buf(),
        None => data_path()?,
    };
    if keep_broken && p.is_file() {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        fs::copy(&p, p.with_file_name(format!("{name}.broken")))?;
    }
    settings::atomic_write_text(&p, &to_json(data))?;
    Ok(p)
}

pub fn count_items(data: &Value) -> usize {
    cats_of(data).iter().map(|c| c.get("items").and_then(Value::as_array).map_or(0, Vec::len)).sum()
}

/// 옛 런처 파일을 읽어 `(새 데이터, 정보)`. 관리 카테고리는 빼고, 옛 화면 상태(`IMPORT_DROP_KEYS`)는 가져오지 않는다. 원본은 읽기만.
/// 정보: `{"categories", "items", "managed_skipped"}`. 읽지 못하면 `Err(예외 이름: 글)`.
pub fn import_launcher(path: Option<&Path>) -> Result<(Value, Value), String> {
    let p = path.map(Path::to_path_buf).unwrap_or_else(legacy_launcher_path);
    let bytes = fs::read(&p).map_err(|e| format!("{}: {e}", io_name(&e)))?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| format!("UnicodeDecodeError: {e}"))?;
    let raw: Value = serde_json::from_str(text).map_err(|e| format!("JSONDecodeError: {e}"))?;
    let Some(raw_cats) = raw.get("categories").and_then(Value::as_array) else { return Err("ValueError: 형식 오류".into()) };
    let skipped = raw_cats.iter().filter(|c| c.as_object().is_some_and(|c| c.get("managed").is_some_and(truthy))).count();
    let mut data = normalize(&raw, true).map_err(|e| format!("ValueError: {e}"))?;
    if let Some(o) = data.as_object_mut() {
        for k in IMPORT_DROP_KEYS {
            o.shift_remove(k);
        }
    }
    let user_cats = raw_cats.iter().filter(|c| c.as_object().is_some_and(|c| !c.get("managed").is_some_and(truthy))).count();
    if user_cats == 0 {
        // 사용자 카테고리가 없었으면 기본 3개 — 옮긴 버튼 0
        data["categories"] = default_data()["categories"].clone();
    }
    let info = json!({
        "categories": if user_cats > 0 { cats_of(&data).len() } else { 0 },
        "items": count_items(&data),
        "managed_skipped": skipped,
    });
    Ok((data, info))
}

// ════════════════════════════════════════════════════════════════════════
//  항목·카테고리 조작 (data 를 제자리에서 바꾼다 — 원본 353~560줄)
// ════════════════════════════════════════════════════════════════════════
fn cats_of(data: &Value) -> &[Value] {
    data.get("categories").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// 원본 `_cats` — `categories` 가 없으면 빈 목록을 만든다.
fn cats_of_mut(data: &mut Value) -> &mut Vec<Value> {
    if !data.is_object() {
        *data = Value::Object(Obj::new());
    }
    let e = data.as_object_mut().expect("방금 객체로 만들었다").entry("categories").or_insert_with(|| Value::Array(Vec::new()));
    if !e.is_array() {
        *e = Value::Array(Vec::new());
    }
    e.as_array_mut().expect("방금 목록으로 만들었다")
}

fn items_of_mut(cat: &mut Value) -> &mut Vec<Value> {
    if !cat.is_object() {
        *cat = json!({"name": NEW_CAT_NAME, "items": []});
    }
    let e = cat.as_object_mut().expect("객체").entry("items").or_insert_with(|| Value::Array(Vec::new()));
    if !e.is_array() {
        *e = Value::Array(Vec::new());
    }
    e.as_array_mut().expect("목록")
}

/// 항목 `(ci, ii)` — 없으면 `None`.
pub fn item_at(data: &Value, ci: usize, ii: usize) -> Option<&Value> {
    cats_of(data).get(ci)?.get("items")?.as_array()?.get(ii)
}

/// 넣을 카테고리 번호 — `ci` 가 있으면 그것, 없으면 첫 카테고리, 하나도 없으면 "분류 1" 을 만든다.
pub fn ensure_category(data: &mut Value, ci: Option<usize>) -> usize {
    let cats = cats_of_mut(data);
    if cats.is_empty() {
        cats.push(json!({"name": NEW_CAT_NAME, "items": []}));
        return 0;
    }
    match ci {
        Some(c) if c < cats.len() => c,
        _ => 0,
    }
}

/// 항목을 더한다 — `index` 가 없거나 범위 밖이면 끝에. `(카테고리, 위치)`. id 가 없거나 겹치면 새로 붙인다.
pub fn add_item(data: &mut Value, ci: Option<usize>, item: &Obj, index: Option<usize>) -> (usize, usize) {
    let ci = ensure_category(data, ci);
    let mut it = normalize_item(item);
    let ids = all_ids(data);
    if it.get("id").and_then(Value::as_str).is_none_or(|id| ids.contains(id)) {
        it.insert("id".into(), Value::String(new_item_id(&ids)));
    }
    let items = items_of_mut(&mut cats_of_mut(data)[ci]);
    match index {
        Some(i) if i <= items.len() => {
            items.insert(i, Value::Object(it));
            (ci, i)
        }
        _ => {
            items.push(Value::Object(it));
            (ci, items.len() - 1)
        }
    }
}

/// 항목 바꾸기(옛 edit_item): 같은 카테고리면 제자리, 다른 카테고리면 그 끝으로. 번호가 틀리면 `None`.
/// 편집 창이 주지 않은 새 키(`label`·`icon`)는 원래 값을 유지하고(키가 *없을* 때만 — null 이면 지운 것), `id` 는 늘 그대로.
pub fn update_item(data: &mut Value, ci: usize, ii: usize, item: &Obj, to_ci: Option<usize>) -> Option<(usize, usize)> {
    let old = item_at(data, ci, ii)?.as_object()?.clone();
    let mut new = normalize_item(item);
    if let Some(id) = old.get("id").filter(|i| truthy(i)) {
        new.insert("id".into(), id.clone()); // 고쳐도 id 는 그대로(저장 형식)
    }
    for k in ["label", "icon"] {
        if !item.contains_key(k) {
            if let Some(v) = old.get(k) {
                new.insert(k.into(), v.clone());
            }
        }
    }
    let n_cats = cats_of(data).len();
    let to_ci = match to_ci {
        Some(t) if t < n_cats => t,
        _ => ci,
    };
    let cats = cats_of_mut(data);
    items_of_mut(&mut cats[ci]).remove(ii);
    if to_ci == ci {
        items_of_mut(&mut cats[ci]).insert(ii, Value::Object(new));
        return Some((ci, ii));
    }
    let dest = items_of_mut(&mut cats[to_ci]);
    dest.push(Value::Object(new));
    Some((to_ci, dest.len() - 1))
}

pub fn delete_item(data: &mut Value, ci: usize, ii: usize) -> Option<Value> {
    item_at(data, ci, ii)?;
    Some(items_of_mut(&mut cats_of_mut(data)[ci]).remove(ii))
}

/// 바로 뒤에 "<이름> 사본"(옛 dup_item). 새 번호.
pub fn duplicate_item(data: &mut Value, ci: usize, ii: usize) -> Option<usize> {
    let mut it = item_at(data, ci, ii)?.clone();
    let name = format!("{} 사본", it.get("name").map(py_str).unwrap_or_default());
    it["name"] = Value::String(clip_chars(&name, NAME_MAX));
    it.as_object_mut()?.insert("id".into(), Value::String(new_item_id(&all_ids(data))));
    items_of_mut(&mut cats_of_mut(data)[ci]).insert(ii + 1, it);
    Some(ii + 1)
}

/// 카테고리 안에서 `delta` 만큼(끝을 넘으면 끝으로 — 옛 move_item). 새 번호.
pub fn move_item(data: &mut Value, ci: usize, ii: usize, delta: i64) -> Option<usize> {
    item_at(data, ci, ii)?;
    let items = items_of_mut(&mut cats_of_mut(data)[ci]);
    let j = (ii as i64).saturating_add(delta).clamp(0, items.len() as i64 - 1) as usize;
    if j != ii {
        let it = items.remove(ii);
        items.insert(j, it);
    }
    Some(j)
}

/// 다른 카테고리 끝으로(옛 move_to_cat). 같은 카테고리·없는 카테고리면 그대로 `(ci, ii)`.
pub fn move_item_to(data: &mut Value, ci: usize, ii: usize, cj: usize) -> Option<(usize, usize)> {
    item_at(data, ci, ii)?;
    let n = cats_of(data).len();
    if cj == ci || cj >= n {
        return Some((ci, ii));
    }
    let cats = cats_of_mut(data);
    let it = items_of_mut(&mut cats[ci]).remove(ii);
    let dest = items_of_mut(&mut cats[cj]);
    dest.push(it);
    Some((cj, dest.len() - 1))
}

/// 끌어 옮기기(0.7.0) — id 들의 버튼을 카테고리 `cj` 의 `before_id` 버튼 앞(없거나 옮기는 것이면 끝)으로, 고른 순서 그대로. 옮긴 수.
/// 같은 카테고리 안이면 순서 바꾸기.
pub fn move_ids(data: &mut Value, ids: &[String], cj: usize, before_id: Option<&str>) -> usize {
    if cj >= cats_of(data).len() {
        return 0;
    }
    let want: Vec<&str> = ids.iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    let mut objs: Vec<Value> = Vec::new();
    for c in cats_of(data) {
        for it in c.get("items").and_then(Value::as_array).into_iter().flatten() {
            let id = it.get("id").and_then(Value::as_str).unwrap_or("");
            if want.contains(&id) && !objs.contains(it) {
                objs.push(it.clone());
            }
        }
    }
    if objs.is_empty() {
        return 0;
    }
    let order = |it: &Value| want.iter().position(|w| Some(*w) == it.get("id").and_then(Value::as_str)).unwrap_or(usize::MAX);
    objs.sort_by_key(order); // 안정 정렬 — 파이썬 sort 와 같다
    let target: Option<Value> = before_id.filter(|b| !b.is_empty() && !want.contains(b)).and_then(|b| {
        cats_of(data)[cj].get("items").and_then(Value::as_array).and_then(|its| its.iter().find(|it| it.get("id").and_then(Value::as_str) == Some(b)).cloned())
    });
    for c in cats_of_mut(data) {
        items_of_mut(c).retain(|it| !objs.contains(it));
    }
    let dest = items_of_mut(&mut cats_of_mut(data)[cj]);
    let k = target.and_then(|t| dest.iter().position(|it| *it == t)).unwrap_or(dest.len());
    let n = objs.len();
    dest.splice(k..k, objs);
    n
}

/// 카테고리를 끌어 순서 바꾸기(0.7.0) — `ci` 를 `cj` 자리로. 새 번호.
pub fn move_category_to(data: &mut Value, ci: usize, cj: usize) -> usize {
    let cats = cats_of_mut(data);
    if ci >= cats.len() || cj >= cats.len() || ci == cj {
        return ci;
    }
    let c = cats.remove(ci);
    cats.insert(cj, c);
    cj
}

pub fn add_category(data: &mut Value, name: &str) -> usize {
    let cats = cats_of_mut(data);
    let n = name.trim();
    let n = if n.is_empty() { NEW_CAT_NAME } else { n };
    cats.push(json!({"name": clip_chars(n, CAT_MAX), "items": []}));
    cats.len() - 1
}

pub fn rename_category(data: &mut Value, ci: usize, name: &str) -> bool {
    let n = clip_chars(name.trim(), CAT_MAX);
    if n.is_empty() || ci >= cats_of(data).len() {
        return false;
    }
    cats_of_mut(data)[ci]["name"] = Value::String(n);
    true
}

/// 한 칸씩(옛 move_cat — 끝이면 그대로). 새 번호.
pub fn move_category(data: &mut Value, ci: usize, delta: i64) -> usize {
    let cats = cats_of_mut(data);
    let j = ci as i64 + delta;
    if ci >= cats.len() || j < 0 || j as usize >= cats.len() {
        return ci;
    }
    cats.swap(ci, j as usize);
    j as usize
}

pub fn delete_category(data: &mut Value, ci: usize) -> Option<Value> {
    let cats = cats_of_mut(data);
    (ci < cats.len()).then(|| cats.remove(ci))
}

/// 검색(옛 _visible): 이름 + 대상에 query(소문자) 가 들어간 항목 `(ci, ii)`. 빈 검색이면 전부. `label` 을 주면 그 색상 라벨 항목만.
pub fn filter_items(data: &Value, query: &str, label: &str) -> Vec<(usize, usize)> {
    let q = query.trim().to_lowercase();
    let mut out = Vec::new();
    for (ci, c) in cats_of(data).iter().enumerate() {
        for (ii, it) in c.get("items").and_then(Value::as_array).into_iter().flatten().enumerate() {
            if !q.is_empty() {
                let hay = format!("{} {}", it.get("name").map(py_str).unwrap_or_default(), it.get("target").map(py_str).unwrap_or_default()).to_lowercase();
                if !hay.contains(&q) {
                    continue;
                }
            }
            if !label.is_empty() && it.get("label").and_then(Value::as_str) != Some(label) {
                continue;
            }
            out.push((ci, ii));
        }
    }
    out
}

/// 여러 항목 `[(ci, ii)]` 에 색상 라벨(없음 = `None` 또는 ""). 바꾼 수.
pub fn set_labels(data: &mut Value, keys: &[(usize, usize)], label: Option<&str>) -> usize {
    let mut n = 0;
    for &(ci, ii) in keys {
        let Some(it) = cats_of_mut(data).get_mut(ci).and_then(|c| items_of_mut(c).get_mut(ii)).and_then(Value::as_object_mut) else { continue };
        match label {
            Some(l) if labeltags::is_label(l) => {
                if it.get("label").and_then(Value::as_str) != Some(l) {
                    it.insert("label".into(), Value::String(l.into()));
                    n += 1;
                }
            }
            _ => {
                if it.shift_remove("label").is_some() {
                    n += 1;
                }
            }
        }
    }
    n
}

// ════════════════════════════════════════════════════════════════════════
//  배치 (원본 533~560줄)
// ════════════════════════════════════════════════════════════════════════
/// 보기별 타일 `(폭, 높이, 아이콘)` px — `k` = 버튼 글자 줄 높이 비(`line_px / 14`). 크기(작게/보통/크게)도 비례.
/// 아이콘만 ≈ 40px 정사각, 아이콘+이름 ≈ 64px 폭, 목록 = 칸 폭 ≈ 170px 한 줄(작은 아이콘 16px).
pub fn view_tile(view: &str, size_key: &str, k: f64) -> (i64, i64, i64) {
    let sz = match size_key {
        "작게" => 0.85,
        "크게" => 1.2,
        _ => 1.0,
    };
    let s = sz * k.max(0.5);
    let t = |v: f64| (v * s) as i64;
    match view {
        "icons" => (t(40.0), t(40.0), t(24.0)),
        "icon_names" => (t(64.0), t(66.0), t(28.0)),
        "list" => (t(170.0), t(24.0), t(16.0)),
        _ => {
            let (w, h, _fs, ics) = size_of(size_key).unwrap_or((164, 92, 10, 19));
            let kk = k.max(0.5);
            ((w as f64 * kk) as i64, (h as f64 * kk) as i64, (ics as f64 * kk) as i64)
        }
    }
}

/// 옛 `_cols`: `max(1, (w - 8) // (tile_w + 10))`.
pub fn auto_columns(avail: f64, tile_w: f64, gap: f64, pad: f64) -> usize {
    let d = tile_w + gap;
    if d == 0.0 || !avail.is_finite() || !d.is_finite() {
        return 1;
    }
    (((avail - pad) / d).floor().max(1.0)) as usize
}

pub fn columns_for(columns: &str, avail: f64, tile_w: f64, gap: f64, pad: f64) -> usize {
    let v = normalize_columns(Some(&Value::String(columns.into())));
    match v.parse::<usize>() {
        Ok(n) => n.max(1),
        Err(_) => auto_columns(avail, tile_w, gap, pad),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  경로 -> 항목 (끌어놓기, 원본 565~628줄)
// ════════════════════════════════════════════════════════════════════════
/// `^[a-zA-Z][a-zA-Z0-9+.\-]*://`
pub fn is_url(s: &str) -> bool {
    let mut it = s.char_indices();
    match it.next() {
        Some((_, c)) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    let rest = &s[1..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))).unwrap_or(rest.len());
    rest[end..].starts_with("://")
}

pub fn guess_kind(path: &str, isdir: &dyn Fn(&str) -> bool) -> &'static str {
    let p = path.trim();
    if is_url(p) || p.to_lowercase().starts_with("www.") {
        "url"
    } else if isdir(p) {
        "folder"
    } else {
        "file"
    }
}

/// 인터넷 바로가기(.url) 의 `[InternetShortcut] URL=`. 없거나 못 읽으면 `None`.
/// 원본은 `configparser`(strict=False)로 utf-8-sig → 윈도 ANSI(mbcs)/latin-1 순으로 읽는다 — 여기서는 utf-8-sig → latin-1.
pub fn read_url_file(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let b = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    let texts = [std::str::from_utf8(b).ok().map(str::to_string), Some(bytes.iter().map(|&c| c as char).collect::<String>())];
    for t in texts.into_iter().flatten() {
        if let Some(sections) = parse_ini(&t) {
            for (sec, kv) in sections {
                if sec.to_lowercase() == "internetshortcut" {
                    for (k, v) in kv {
                        if k.to_lowercase() == "url" && !v.trim().is_empty() {
                            return Some(v.trim().to_string());
                        }
                    }
                }
            }
            return None; // 읽혔는데 URL 이 없다 — 원본도 다음 인코딩을 시험하지 않는다
        }
    }
    None
}

type IniSections = Vec<(String, Vec<(String, String)>)>;

/// `configparser.RawConfigParser(strict=False, interpolation=None)` 의 쓸 만한 부분 — `[구역]`·`키=값`·`키: 값`·`#`/`;` 주석.
/// 구역 앞의 줄이 있으면 `None`(MissingSectionHeaderError).
fn parse_ini(text: &str) -> Option<IniSections> {
    let mut out: IniSections = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        if let Some(rest) = t.strip_prefix('[') {
            if let Some(end) = rest.find(']') {
                let name = rest[..end].to_string();
                if !out.iter().any(|(n, _)| *n == name) {
                    out.push((name, Vec::new()));
                }
                continue;
            }
        }
        let cur = out.last_mut()?;
        let at = t.find(['=', ':']);
        match at {
            Some(i) => {
                let (k, v) = (t[..i].trim().to_lowercase(), t[i + 1..].trim().to_string());
                cur.1.retain(|(kk, _)| *kk != k); // strict=False — 뒤의 것이 이긴다
                cur.1.push((k, v));
            }
            None => cur.1.push((t.to_lowercase(), String::new())),
        }
    }
    Some(out)
}

/// 끌어놓은 경로 하나 -> 항목(옛 _add_paths). 빈 값이면 `None`.
///
/// - 이름 = 파일 이름(.lnk·.url 은 확장자를 뺀다), 폴더면 folder, 아니면 file(대상은 normpath).
/// - `.lnk` 는 옛 규칙대로 풀지 않고 그 바로가기 파일을 연다(Windows 가 대상으로 따라간다).
/// - `.url` 은 안의 주소를 읽어 url 버튼으로(못 읽으면 file 로 그 파일을 연다).
pub fn item_from_path(path: &str, isdir: &dyn Fn(&str) -> bool, flavor: Flavor) -> Option<Obj> {
    let p = path.trim().trim_matches('"'); // 파이썬 `str(path or "").strip().strip('"')`
    if p.is_empty() {
        return None;
    }
    let mut kind = guess_kind(p, isdir);
    let stripped = p.trim_end_matches(['\\', '/']);
    let b = pathfn::basename(stripped, flavor);
    let base = if b.is_empty() { p.to_string() } else { b };
    let ext = pathfn::splitext(&base, flavor).1.to_lowercase();
    let mut target = if kind != "url" { pathfn::normpath(p, flavor) } else { p.to_string() };
    let mut name = base.clone();
    if kind == "file" && (ext == ".lnk" || ext == ".url") {
        let stem = pathfn::splitext(&base, flavor).0;
        name = if stem.is_empty() { base.clone() } else { stem };
        if ext == ".url" {
            if let Some(u) = read_url_file(Path::new(p)) {
                kind = "url";
                target = u;
            }
        }
    }
    let raw = json!({"name": name, "kind": kind, "target": target, "args": "", "workdir": "", "badge": ""});
    Some(normalize_item(raw.as_object().expect("객체")))
}

/// 경로들을 카테고리 `ci`(없으면 첫 카테고리, 하나도 없으면 새로) 끝에 더한다. `(카테고리, 개수)`.
pub fn add_paths(data: &mut Value, paths_: &[String], ci: Option<usize>, isdir: &dyn Fn(&str) -> bool, flavor: Flavor) -> (usize, usize) {
    let ci = ensure_category(data, ci);
    let mut n = 0;
    for p in paths_ {
        let Some(mut it) = item_from_path(p, isdir, flavor) else { continue };
        it.insert("id".into(), Value::String(new_item_id(&all_ids(data))));
        items_of_mut(&mut cats_of_mut(data)[ci]).push(Value::Object(it));
        n += 1;
    }
    (ci, n)
}
