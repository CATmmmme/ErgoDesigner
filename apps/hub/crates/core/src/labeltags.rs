//! 색상 라벨 태그 — 색상 라벨에 "뜻"(태그 이름)을 붙인다. **화면 없음.** 원본: drawbom/core/labeltags.py (원본 0.7.0, 사용자 요청 2026-09-29)
//!
//! - 색 키: 기본 8색([`BUILTIN`] — 원본 0.4.0 부터의 키 그대로) + 사용자 색 `"#rrggbb"`(태그 관리에서 더한 색 — 그 자체가 키).
//!   저장 데이터(할 일·바로가기·탭 등)의 색 키는 바꾸지 않는다 — 태그는 색 키에 이름을 매다는 별도 설정.
//! - 글로벌 태그(설정 섹션 `label_tags`): 모든 도구에서 보이고 쓴다. 로컬 태그(`label_tags_<도구>` — 도구 종류별, 같은 도구의
//!   여러 창은 공유): 그 도구에서만. 같은 색에 둘 다 있으면 그 도구에서는 로컬 이름이 먼저(말풍선에 "글로벌: …").
//! - 항목 `{"key": 색 키, "name": 태그 이름(비우면 색 이름만), "desc": 설명}` — 목록 순서 = 메뉴 순서.
//! - 라벨 고르기 메뉴 순서: 로컬 → 글로벌 → 태그 없는 기본 색.
//!
//! 파이썬 판과 다른 점: 처리 안의 캐시(`reload`)와 `LABELS`·`NAMES` 같은 특수 사전은 없다 — 부르는 쪽이 [`Tags`] 를 쥐고
//! 있다가 넘긴다(`is_label`·`label_name` 이 그 몫). 색을 쓰는 곳 세기·지우기(`usage`·`clear_usage`)는 R0636 3차(틀 보완)에서
//! 옮겼다 — 할 일 몫은 `tools::todo::label_usage`, 바로가기 몫·탭 몫은 여기.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::py::py_repr;
use crate::settings;

pub const BUILTIN: [&str; 8] = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"];
pub const BUILTIN_NAMES: [(&str, &str); 8] = [
    ("red", "빨강"),
    ("orange", "주황"),
    ("yellow", "노랑"),
    ("green", "초록"),
    ("teal", "청록"),
    ("blue", "파랑"),
    ("purple", "보라"),
    ("pink", "분홍"),
];
/// 화면 토큰(ui.theme)과 같은 값 — 원본 `BUILTIN_HEX`.
pub const BUILTIN_HEX: [(&str, &str); 8] = [
    ("red", "#ef4444"),
    ("orange", "#f97316"),
    ("yellow", "#eab308"),
    ("green", "#22c55e"),
    ("teal", "#14b8a6"),
    ("blue", "#3b82f6"),
    ("purple", "#a855f7"),
    ("pink", "#ec4899"),
];
/// 원본 1.18.0 — 업무 정리("worknote")·자동화("flow") 범위를 뺐다(도구를 앱에서 뺌 [사용자 2026-10-23]). 그 로컬 태그 설정
/// `label_tags_worknote`·`label_tags_flow` 는 읽지도 고치지도 않는다([`save`] 는 SCOPES 섹션만 쓴다 — 옛 값 그대로 남음).
pub const SCOPES: [&str; 3] = ["tabs", "shortcuts", "todo"];
pub const SCOPE_LABEL: [(&str, &str); 3] = [("tabs", "탭"), ("shortcuts", "바로가기"), ("todo", "할 일 관리")];
pub const GLOBAL_SECTION: &str = "label_tags";
pub const LOCAL_PREFIX: &str = "label_tags_";
pub const ENTRIES_KEY: &str = "entries";
pub const NAME_MAX: usize = 30;
pub const DESC_MAX: usize = 200;
pub const ENTRIES_MAX: usize = 60;

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// `^#[0-9a-fA-F]{6}$` — 파이썬 `$` 는 끝의 줄바꿈 하나 앞에서도 맞으므로(원본이 그 상태로 쓴다) 그대로 받는다.
fn is_hex6(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// 기본 8색 또는 사용자 색 `#rrggbb` 인가.
pub fn is_label(v: &str) -> bool {
    BUILTIN.contains(&v) || is_hex6(v)
}

/// 색 키 정리 — 기본 색은 그대로, 사용자 색은 소문자. 아니면 None.
pub fn norm_key(v: &str) -> Option<String> {
    if BUILTIN.contains(&v) {
        Some(v.to_string())
    } else if is_hex6(v) {
        Some(v.to_lowercase())
    } else {
        None
    }
}

/// 색 키 → `#rrggbb`(기본 8색은 원래 색, 사용자 색은 그대로).
pub fn hex_of(key: &str) -> Option<String> {
    lookup(&BUILTIN_HEX, key).map(str::to_string).or_else(|| norm_key(key))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    /// 태그 이름(비우면 색 이름만).
    pub name: String,
    pub desc: String,
}

impl Entry {
    fn to_value(&self) -> Value {
        json!({"key": self.key, "name": self.name, "desc": self.desc})
    }
}

/// 글로벌 목록과 도구별 로컬 목록(키는 [`SCOPES`] 의 모든 범위).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tags {
    pub global: Vec<Entry>,
    pub local: BTreeMap<String, Vec<Entry>>,
}

impl Tags {
    fn local_of(&self, scope: Option<&str>) -> &[Entry] {
        match scope {
            Some(s) if SCOPES.contains(&s) => self.local.get(s).map(Vec::as_slice).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// 화면(태그 관리)이 읽고 되돌려 보내는 모양 — `{"global":[{key,name,desc,hex}], "local":{범위:[…]}}`. `hex` 는 색 견본용.
    pub fn to_value(&self) -> Value {
        let rows = |l: &[Entry]| Value::Array(l.iter().map(|e| json!({"key": e.key, "name": e.name, "desc": e.desc, "hex": hex_of(&e.key)})).collect());
        let local: Map<String, Value> = SCOPES.iter().map(|sc| (sc.to_string(), rows(self.local.get(*sc).map(Vec::as_slice).unwrap_or(&[])))).collect();
        json!({"global": rows(&self.global), "local": Value::Object(local)})
    }

    /// 화면이 보낸 모양 → 태그. 항목은 [`norm_entries`] 가 정리한다(색 키가 틀리거나 겹치면 버림·이름 30자·설명 200자·최대 60개).
    pub fn from_value(v: &Value) -> Tags {
        let mut t = Tags { global: norm_entries(v.get("global")), local: BTreeMap::new() };
        for sc in SCOPES {
            t.local.insert(sc.to_string(), norm_entries(v.get("local").and_then(|l| l.get(sc))));
        }
        t
    }
}

/// 태그 관리 화면이 한 번에 받는 것 — 태그([`Tags::to_value`]) + 범위 이름·기본 8색(이름·색)·길이 상한.
/// 원본 `tags_ui.TagPage` 가 `LT.SCOPE_LABEL`·`LT.BUILTIN_NAMES`·`LT.NAME_MAX` 를 직접 읽던 값이다.
pub fn manage_view(tags: &Tags) -> Value {
    let mut v = tags.to_value();
    if let Some(o) = v.as_object_mut() {
        o.insert("scopes".into(), Value::Array(SCOPE_LABEL.iter().map(|(k, l)| json!({"key": k, "label": l})).collect()));
        o.insert("builtin".into(), Value::Array(BUILTIN.iter().map(|k| json!({"key": k, "name": lookup(&BUILTIN_NAMES, k).unwrap_or(k), "hex": hex_of(k)})).collect()));
        o.insert("limits".into(), json!({"name": NAME_MAX, "desc": DESC_MAX, "entries": ENTRIES_MAX}));
    }
    v
}

/// 파이썬 `str(v or "")` — 거짓 값(없음·0·빈 글·빈 목록)은 빈 글, 아니면 글자로.
fn str_or_empty(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(Value::Array(a)) if a.is_empty() => String::new(),
        Some(Value::Object(o)) if o.is_empty() => String::new(),
        Some(other) => py_repr(other),
    }
}

fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

/// 저장된 항목 목록을 정리한다 — 객체가 아니거나 색 키가 틀리거나 겹치는 항목은 버리고, 이름·설명은 앞뒤 공백을 떼어
/// 길이를 자르고, 최대 [`ENTRIES_MAX`] 개.
pub fn norm_entries(v: Option<&Value>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    let Some(Value::Array(items)) = v else { return out };
    for e in items {
        let Some(obj) = e.as_object() else { continue };
        let Some(k) = obj.get("key").and_then(Value::as_str).and_then(norm_key) else { continue };
        if out.iter().any(|x| x.key == k) {
            continue;
        }
        out.push(Entry { key: k, name: clip(&str_or_empty(obj.get("name")), NAME_MAX), desc: clip(&str_or_empty(obj.get("desc")), DESC_MAX) });
    }
    out.truncate(ENTRIES_MAX);
    out
}

pub fn local_section(scope: &str) -> String {
    format!("{LOCAL_PREFIX}{scope}")
}

/// 설정(`settings::load` 가 돌려준 전체)에서 태그를 뽑는다.
pub fn load_from(settings_data: &Value) -> Tags {
    let g = settings_data.get(GLOBAL_SECTION).and_then(Value::as_object);
    let mut tags = Tags { global: norm_entries(g.and_then(|g| g.get(ENTRIES_KEY))), local: BTreeMap::new() };
    for sc in SCOPES {
        let sec = settings_data.get(local_section(sc)).and_then(Value::as_object);
        tags.local.insert(sc.to_string(), sec.map(|s| norm_entries(s.get(ENTRIES_KEY))).unwrap_or_default());
    }
    tags
}

/// 설정 파일을 읽어 태그를 뽑는다(읽지 못하면 기본값 — 태그 없음).
pub fn load() -> Tags {
    load_from(&settings::load(None))
}

fn entries_value(entries: &[Entry]) -> Value {
    Value::Array(entries.iter().map(Entry::to_value).collect())
}

/// 객체 `cur` 의 `entries` 만 바꾼다(다른 키·순서는 그대로, 객체가 아니면 새 객체).
fn with_entries(cur: Option<&Value>, entries: Value) -> Value {
    let mut m = match cur {
        Some(Value::Object(o)) => o.clone(),
        _ => Map::new(),
    };
    m.insert(ENTRIES_KEY.to_string(), entries);
    Value::Object(m)
}

/// 글로벌·로컬 목록을 저장한다(잠금 안에서 최신 설정에 — 다른 섹션은 그대로). 정리된 결과를 돌려준다.
pub fn save(tags: &Tags) -> Result<Tags, settings::Error> {
    save_at(tags, None)
}

fn save_at(tags: &Tags, path: Option<&std::path::Path>) -> Result<Tags, settings::Error> {
    let g = norm_entries(Some(&entries_value(&tags.global)));
    let mut loc = BTreeMap::new();
    for sc in SCOPES {
        let list = tags.local.get(sc).map(|l| entries_value(l)).unwrap_or_else(|| Value::Array(vec![]));
        loc.insert(sc.to_string(), norm_entries(Some(&list)));
    }
    let (gv, lv) = (entries_value(&g), loc.iter().map(|(k, v)| (k.clone(), entries_value(v))).collect::<Vec<_>>());
    settings::modify(
        |data| {
            let Some(root) = data.as_object_mut() else { return };
            let cur = with_entries(root.get(GLOBAL_SECTION), gv);
            root.insert(GLOBAL_SECTION.to_string(), cur);
            for (sc, v) in lv {
                let name = local_section(&sc);
                let cur = with_entries(root.get(&name), v);
                root.insert(name, cur);
            }
        },
        path,
    )?;
    Ok(Tags { global: g, local: loc })
}

// ════════════════════════════════════════════════════════════════════════
//  이름·메뉴
// ════════════════════════════════════════════════════════════════════════

fn entry<'a>(entries: &'a [Entry], key: &str) -> Option<&'a Entry> {
    entries.iter().find(|e| e.key == key)
}

/// 태그 이름(로컬 → 글로벌) — 없으면 빈 글자.
pub fn name_of(key: &str, scope: Option<&str>, tags: &Tags) -> String {
    let Some(k) = norm_key(key) else { return String::new() };
    if let Some(e) = entry(tags.local_of(scope), &k) {
        if !e.name.is_empty() {
            return e.name.clone();
        }
    }
    entry(&tags.global, &k).map(|e| e.name.clone()).unwrap_or_default()
}

/// 색 이름 — 기본 색은 "빨강"…, 사용자 색은 색 코드(소문자), 그 밖은 받은 글 그대로.
pub fn color_name(key: &str) -> String {
    lookup(&BUILTIN_NAMES, key).map(str::to_string).or_else(|| norm_key(key)).unwrap_or_else(|| key.to_string())
}

/// 원본 `NAMES.get(key)` — 기본 8색은 "빨강"…, 사용자 색은 (글로벌) 태그 이름 또는 색 코드, 그 밖은 None.
pub fn label_name(key: &str, tags: &Tags) -> Option<String> {
    if let Some(n) = lookup(&BUILTIN_NAMES, key) {
        return Some(n.to_string());
    }
    if is_hex6(key) {
        let n = name_of(key, None, tags);
        return Some(if n.is_empty() { key.to_lowercase() } else { n });
    }
    None
}

/// 메뉴·목록 글자 — "긴급"(태그가 없으면 "빨강"/"#aabbcc").
pub fn display(key: &str, scope: Option<&str>, tags: &Tags) -> String {
    let n = name_of(key, scope, tags);
    if n.is_empty() { color_name(key) } else { n }
}

/// 말풍선 — "긴급 (빨강)\n설명\n글로벌: …"(로컬이 글로벌을 가릴 때).
pub fn describe(key: &str, scope: Option<&str>, tags: &Tags) -> String {
    let Some(k) = norm_key(key) else { return String::new() };
    let mut lines: Vec<String> = Vec::new();
    let loc = entry(tags.local_of(scope), &k);
    let glo = entry(&tags.global, &k);
    let main = match loc {
        Some(l) if !l.name.is_empty() => Some(l),
        _ => glo,
    };
    match main {
        Some(m) if !m.name.is_empty() => {
            lines.push(format!("{} ({})", m.name, color_name(&k)));
            if !m.desc.is_empty() {
                lines.push(m.desc.clone());
            }
        }
        _ => lines.push(format!("색상 라벨: {}", color_name(&k))),
    }
    if let (Some(l), Some(g)) = (loc, glo) {
        if !l.name.is_empty() && !g.name.is_empty() && g.name != l.name {
            lines.push(format!("글로벌: {}", g.name));
        }
    }
    lines.join("\n")
}

/// 라벨 고르기 메뉴 항목의 무리.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Local,
    Global,
    Color,
}

impl Group {
    pub fn as_str(self) -> &'static str {
        match self {
            Group::Local => "local",
            Group::Global => "global",
            Group::Color => "color",
        }
    }
}

/// 라벨 고르기 메뉴 `(키, 글자, 무리)` — 로컬 → 글로벌 → 태그 없는 기본 색(중복 없이).
pub fn choices(scope: Option<&str>, tags: &Tags) -> Vec<(String, String, Group)> {
    let mut out: Vec<(String, String, Group)> = Vec::new();
    for (grp, entries) in [(Group::Local, tags.local_of(scope)), (Group::Global, tags.global.as_slice())] {
        for e in entries {
            if out.iter().any(|(k, _, _)| *k == e.key) {
                continue;
            }
            out.push((e.key.clone(), display(&e.key, scope, tags), grp));
        }
    }
    for k in BUILTIN {
        if !out.iter().any(|(x, _, _)| x == k) {
            out.push((k.to_string(), lookup(&BUILTIN_NAMES, k).unwrap_or(k).to_string(), Group::Color));
        }
    }
    out
}

/// 화면(웹)이 라벨 고르기 메뉴·점 색을 그리는 데 쓰는 모양 — `{"scope", "choices": [{"key","hex","text","group","tip"}…]}`.
/// `choices` 는 [`choices`] 의 순서(로컬 → 글로벌 → 태그 없는 기본 색), `hex` 는 `#rrggbb`, `text` 는 메뉴 글자, `group` 은 local·global·color,
/// `tip` 은 말풍선([`describe`]). 이 목록에 없는 색 키(저장된 데이터에 남은 옛 사용자 색)는 키가 `#rrggbb` 면 그 자체가 색이다.
pub fn view(scope: Option<&str>, tags: &Tags) -> Value {
    let items: Vec<Value> = choices(scope, tags)
        .into_iter()
        .map(|(k, text, g)| json!({"key": k, "hex": hex_of(&k), "text": text, "group": g.as_str(), "tip": describe(&k, scope, tags)}))
        .collect();
    json!({"scope": scope, "choices": items})
}

pub fn keys_for(scope: Option<&str>, tags: &Tags) -> Vec<String> {
    choices(scope, tags).into_iter().map(|(k, _, _)| k).collect()
}

/// 메뉴 글자(태그 이름·색 이름·색 코드) → 색 키. 모르면 None.
pub fn key_of_display(text: &str, scope: Option<&str>, tags: &Tags) -> Option<String> {
    let t = text.trim().trim_start_matches('●').trim();
    for (k, lab, _g) in choices(scope, tags) {
        if lab == t || color_name(&k) == t {
            return Some(k);
        }
    }
    norm_key(t)
}

// ════════════════════════════════════════════════════════════════════════
//  쓰는 곳 세기·지우기(사용자 색을 지울 때 — 확인 창에 수를 보이고 그 항목들은 라벨 없음으로). 원본 labeltags.py 237~340줄
// ════════════════════════════════════════════════════════════════════════

/// 그 색 키를 쓰는 곳 수(원본 `usage` 의 `{"todo","shortcuts","tabs"}`). 할 일 몫은 할 일·일정·회의·메모.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub todo: usize,
    pub shortcuts: usize,
    pub tabs: usize,
}

impl Usage {
    pub fn total(&self) -> usize {
        self.todo + self.shortcuts + self.tabs
    }
    pub fn to_value(&self) -> Value {
        json!({"todo": self.todo, "shortcuts": self.shortcuts, "tabs": self.tabs, "total": self.total()})
    }
}

/// 자료 자리를 정해 주는 꼴 — 시험이 임시 폴더로 돌린다. 모두 None 이면 사용자 자리(설정 파일·바로가기 파일·할 일 폴더).
#[derive(Debug, Clone, Copy, Default)]
pub struct UsagePaths<'a> {
    pub settings: Option<&'a std::path::Path>,
    pub shortcuts: Option<&'a std::path::Path>,
    pub todo_dir: Option<&'a std::path::Path>,
}

/// 그 색 키를 쓰는 곳 수. 키가 틀리면 0 (읽기 실패는 그 몫을 0 으로 센다 — 원본은 `usage` 에서 예외를 삼킨다).
pub fn usage(key: &str) -> Usage {
    walk(key, &UsagePaths::default(), false).unwrap_or_default()
}

/// 그 색 키를 쓰는 곳을 모두 라벨 없음으로(저장). 지운 수. 실패하면 오류 글(원본 `RuntimeError`).
pub fn clear_usage(key: &str) -> Result<Usage, String> {
    walk(key, &UsagePaths::default(), true)
}

/// `usage`·`clear_usage` 의 본체 — 몫마다 따로 걷는다. 지울 때는 첫 실패에서 멈추고 그 오류를, 셀 때는 실패한 몫만 0 으로 둔다.
pub fn walk(key: &str, p: &UsagePaths, clear: bool) -> Result<Usage, String> {
    let mut out = Usage::default();
    let Some(k) = norm_key(key) else { return Ok(out) };
    let soft = |r: Result<usize, String>| -> Result<usize, String> { if clear { r } else { Ok(r.unwrap_or(0)) } };

    // 할 일(+일정·회의·메모) — tools::todo::labels
    out.todo = soft(match p.todo_dir {
        Some(d) => crate::tools::todo::labels::label_usage_at(d, &k, clear, chrono::Local::now().naive_local()),
        None => crate::tools::todo::label_usage(&k, clear),
    })?;
    // 바로가기
    out.shortcuts = soft(shortcuts_usage(&k, p.shortcuts, clear).map_err(|e| format!("바로가기 색상 정리에 실패했습니다: {e}")))?;
    // 탭 색(작업 공간) — 1.18.0: 업무 정리·자동화 자료(worknote/·flow/)는 읽지도 고치지도 않는다(원본 주석)
    out.tabs = soft(tabs_usage(&k, p.settings, clear).map_err(|e| format!("탭 색상 정리에 실패했습니다: {e}")))?;
    Ok(out)
}

/// 바로가기 데이터(`categories[].items[]`)에서 `label == k` 를 세고, `clear` 면 `label` 을 지운다(`pop`). 센 수. 시험이 파일 없이 쓴다.
pub fn shortcuts_walk(data: &mut Value, k: &str, clear: bool) -> usize {
    let mut n = 0;
    let Some(cats) = data.get_mut("categories").and_then(Value::as_array_mut) else { return 0 };
    for c in cats {
        let Some(items) = c.get_mut("items").and_then(Value::as_array_mut) else { continue };
        for it in items {
            let Some(o) = it.as_object_mut() else { continue };
            if o.get("label").and_then(Value::as_str) == Some(k) {
                n += 1;
                if clear {
                    o.shift_remove("label");
                }
            }
        }
    }
    n
}

fn shortcuts_usage(k: &str, path: Option<&std::path::Path>, clear: bool) -> Result<usize, String> {
    use crate::tools::shortcuts as sc;
    let (mut data, _warn) = sc::load(path, false);
    let n = shortcuts_walk(&mut data, k, clear);
    if clear && n > 0 {
        sc::save(&data, path, false).map_err(|e| e.to_string())?;
    }
    Ok(n)
}

/// 작업 공간 `ui.workspace.instances` 에서 `color == k` 를 세고, `clear` 면 `color` 를 null 로(원본 `m["color"] = None`). 센 수.
pub fn tabs_walk(ui: &mut Value, k: &str, clear: bool) -> usize {
    let Some(inst) = ui.get_mut("workspace").and_then(|w| w.get_mut("instances")).and_then(Value::as_object_mut) else { return 0 };
    let mut n = 0;
    for m in inst.values_mut() {
        let Some(o) = m.as_object_mut() else { continue };
        if o.get("color").and_then(Value::as_str) == Some(k) {
            n += 1;
            if clear {
                o.insert("color".to_string(), Value::Null);
            }
        }
    }
    n
}

fn tabs_usage(k: &str, path: Option<&std::path::Path>, clear: bool) -> Result<usize, String> {
    let data = settings::load(path);
    let mut ui = data.get("ui").cloned().filter(Value::is_object).unwrap_or(Value::Null);
    let n = tabs_walk(&mut ui, k, false);
    if clear && n > 0 {
        settings::modify(
            |d| {
                if let Some(ui) = d.get_mut("ui") {
                    tabs_walk(ui, k, true);
                }
            },
            path,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn e(key: &str, name: &str, desc: &str) -> Entry {
        Entry { key: key.into(), name: name.into(), desc: desc.into() }
    }

    // 원본: tests/test_drawbom_v070.py test_tags_global_local_custom
    fn sample() -> Tags {
        let mut local = BTreeMap::new();
        local.insert("todo".to_string(), vec![e("red", "당일", ""), e("blue", "회의", "")]);
        Tags { global: vec![e("red", "긴급", "오늘 안"), e("#12ab34", "협력사", "")], local }
    }

    #[test]
    fn tags_global_local_custom() {
        assert!(is_label("#aabbcc") && is_label("red") && !is_label("purple2"));
        assert_eq!(SCOPES, ["tabs", "shortcuts", "todo"]);
        let t = sample();
        assert_eq!(display("red", Some("todo"), &t), "당일"); // 로컬 먼저
        assert_eq!(display("red", Some("shortcuts"), &t), "긴급");
        assert_eq!(display("#12AB34", None, &t), "협력사"); // 대소문자 무관
        assert_eq!(display("green", None, &t), "초록");
        assert!(describe("red", Some("todo"), &t).contains("글로벌: 긴급"));
        let ch = choices(Some("todo"), &t);
        let groups: Vec<_> = ch.iter().take(3).map(|(_, _, g)| g.as_str()).collect();
        assert_eq!(groups, ["local", "local", "global"]);
        assert_eq!((ch[0].0.as_str(), ch[0].1.as_str()), ("red", "당일"));
        assert_eq!(key_of_display("회의", Some("todo"), &t).as_deref(), Some("blue"));
        assert_eq!(key_of_display("빨강", Some("todo"), &t).as_deref(), Some("red"));
        assert_eq!(key_of_display("● 긴급", None, &t).as_deref(), Some("red"));
        assert_eq!(key_of_display("#ABCDEF", None, &t).as_deref(), Some("#abcdef"));
        assert_eq!(key_of_display("모름", None, &t), None);
        assert_eq!(label_name("#12ab34", &t).as_deref(), Some("협력사"));
        assert_eq!(label_name("#00ff00", &t).as_deref(), Some("#00ff00"));
        assert_eq!(label_name("red", &t).as_deref(), Some("빨강"));
        assert_eq!(label_name("nope", &t), None);
        // 메뉴는 중복 없이 기본 색 8개가 모두 한 번씩
        let keys = keys_for(Some("todo"), &t);
        assert_eq!(keys.len(), 9); // red·blue·#12ab34 + 나머지 기본 6색
        for b in BUILTIN {
            assert_eq!(keys.iter().filter(|k| *k == b).count(), 1, "{b}");
        }
    }

    #[test]
    fn describe_shapes() {
        let t = sample();
        assert_eq!(describe("red", Some("shortcuts"), &t), "긴급 (빨강)\n오늘 안");
        assert_eq!(describe("red", Some("todo"), &t), "당일 (빨강)\n글로벌: 긴급");
        assert_eq!(describe("green", None, &t), "색상 라벨: 초록");
        assert_eq!(describe("#12AB34", None, &t), "협력사 (#12ab34)");
        assert_eq!(describe("엉뚱", None, &t), "");
        assert_eq!(color_name("엉뚱"), "엉뚱");
        assert_eq!(color_name("#ABCDEF"), "#abcdef");
        assert_eq!(hex_of("red").as_deref(), Some("#ef4444"));
        assert_eq!(hex_of("#ABCDEF").as_deref(), Some("#abcdef"));
        assert_eq!(hex_of("nope"), None);
    }

    #[test]
    fn norm_entries_rules() {
        let long_name = "가".repeat(40);
        let v = json!([
            {"key": "red", "name": "  긴급  ", "desc": " d "},
            {"key": "RED", "name": "대문자 red 는 틀린 키"},
            {"key": "red", "name": "겹침"},
            {"key": "#AABBCC", "name": long_name, "desc": null},
            {"key": "blue", "name": 5, "desc": true},
            {"key": 7, "name": "숫자 키"},
            "문자열",
            {"name": "키 없음"},
            {"key": "pink", "name": ["a", "b"], "desc": {"x": 1}},
            {"key": "teal", "name": 0, "desc": []},
        ]);
        let got = norm_entries(Some(&v));
        let keys: Vec<&str> = got.iter().map(|x| x.key.as_str()).collect();
        assert_eq!(keys, ["red", "#aabbcc", "blue", "pink", "teal"]);
        assert_eq!(got[0], e("red", "긴급", "d"));
        assert_eq!(got[1].name.chars().count(), NAME_MAX);
        assert_eq!(got[1].desc, "");
        assert_eq!((got[2].name.as_str(), got[2].desc.as_str()), ("5", "True"));
        assert_eq!((got[3].name.as_str(), got[3].desc.as_str()), ("['a', 'b']", "{'x': 1}"));
        assert_eq!((got[4].name.as_str(), got[4].desc.as_str()), ("", ""));
        assert!(norm_entries(None).is_empty() && norm_entries(Some(&json!({"a": 1}))).is_empty());
        // 상한
        let many: Vec<Value> = (0..100).map(|i| json!({"key": format!("#{:06x}", i)})).collect();
        assert_eq!(norm_entries(Some(&Value::Array(many))).len(), ENTRIES_MAX);
    }

    #[test]
    fn trailing_newline_hex_is_accepted_like_python() {
        // 파이썬 정규식 `$` 가 끝의 줄바꿈 하나 앞에서도 맞는다 — 그 상태로 읽던 자료를 버리지 않는다.
        assert!(is_label("#aabbcc\n"));
        assert_eq!(norm_key("#AABBCC\n").as_deref(), Some("#aabbcc\n"));
        assert!(!is_label("#aabbcc\n\n") && !is_label("#aabbc") && !is_label("aabbcc") && !is_label("#aabbcg"));
    }

    // 원본: tests/test_drawbom_v070.py test_tags_global_local_custom 의 저장 줄 · v100 TagPageEditKeepTest 의 저장·읽기 — 파이썬 판의 설정 파일 모양 그대로
    #[test]
    fn save_keeps_other_sections_and_unknown_keys() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(settings::SETTINGS_FILE);
        fs::write(
            &p,
            r#"{
  "label_tags": {"future": 1, "entries": [{"key": "red", "name": "옛", "desc": ""}]},
  "label_tags_worknote": {"entries": [{"key": "red", "name": "옛 업무 정리", "desc": ""}]},
  "ui": {"width": 900}
}"#,
        )
        .unwrap();
        let out = save_at(&sample(), Some(&p)).unwrap();
        assert_eq!(out.global.len(), 2);
        let data = settings::load(Some(&p));
        assert_eq!(data["ui"]["width"], json!(900));
        // 알려진 범위가 아닌 로컬 태그(옛 업무 정리)는 읽지도 고치지도 않는다
        assert_eq!(data["label_tags_worknote"]["entries"][0]["name"], json!("옛 업무 정리"));
        // 같은 섹션의 모르는 키 보존 + entries 는 제자리
        let keys: Vec<&String> = data["label_tags"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["future", "entries"]);
        assert_eq!(data["label_tags"]["entries"][1], json!({"key": "#12ab34", "name": "협력사", "desc": ""}));
        assert!(data.get("label_tags_tabs").is_some() && data.get("label_tags_shortcuts").is_some());
        let back = load_from(&data);
        assert_eq!(back, out);
        assert_eq!(back.local["todo"][0], e("red", "당일", ""));
        // 비우고 저장 — 목록이 빈다
        let out = save_at(&Tags::default(), Some(&p)).unwrap();
        assert!(out.global.is_empty() && out.local.len() == 3);
        assert_eq!(load_from(&settings::load(Some(&p))).local["todo"], vec![]);
    }

    #[test]
    fn view_gives_menu_order_hex_and_tips() {
        let v = view(Some("todo"), &sample());
        let ch = v["choices"].as_array().unwrap();
        assert_eq!(v["scope"], json!("todo"));
        assert_eq!(ch.len(), 9);
        assert_eq!(ch[0]["key"], json!("red"));
        assert_eq!(ch[0]["text"], json!("당일"));
        assert_eq!(ch[0]["group"], json!("local"));
        assert_eq!(ch[0]["hex"], json!(hex_of("red")));
        assert!(ch[0]["tip"].as_str().unwrap().contains("글로벌: 긴급"));
        let custom = ch.iter().find(|c| c["key"] == json!("#12ab34")).unwrap();
        assert_eq!((custom["hex"].clone(), custom["group"].clone()), (json!("#12ab34"), json!("global")));
        assert_eq!(view(None, &Tags::default())["choices"].as_array().unwrap().len(), 8); // 태그가 없으면 기본 8색만
    }

    #[test]
    fn load_from_handles_garbage_sections() {
        let t = load_from(&json!({"label_tags": 5, "label_tags_todo": "x", "label_tags_tabs": {"entries": "no"}}));
        assert_eq!(t.global, vec![]);
        assert_eq!(t.local.len(), 3);
        assert!(t.local.values().all(Vec::is_empty));
    }

    // ───── 쓰는 곳 세기·지우기 — 원본: tests/test_drawbom_v070.py test_usage_and_clear · v1190_notes test_golden_custom_label_usage_and_clear · v1180_remove test_regression_tags_and_label_usage_leave_old_sections
    use crate::tools::shortcuts as sc;
    use crate::tools::todo::schedule::{ItemKind, ItemStore};
    use crate::tools::todo::{notes, store::Store};

    fn fixture(root: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf) {
        let todo = root.join("todo");
        let (settings_p, sc_p) = (root.join(settings::SETTINGS_FILE), root.join("shortcuts.json"));
        let now = chrono::NaiveDate::from_ymd_opt(2026, 9, 29).unwrap().and_hms_opt(9, 0, 0).unwrap();
        // 할 일 하나(라벨 #12ab34)·메모 하나·일정·회의
        let st = Store::new(&todo);
        let mut t = st.new_task("가짜 일", now, &Default::default(), &mut crate::tools::todo::rng::Sys::new());
        t.insert("label".into(), json!("#12ab34"));
        st.save_task(&mut t, now).unwrap();
        let ns = notes::Store::new(&todo);
        let mut note = notes::new_note("메모", "본문", now, &mut crate::tools::todo::rng::Sys::new(), &[], None).unwrap();
        note.insert("label".into(), json!("#12ab34"));
        ns.items.create(&serde_json::Value::Object(note)).unwrap();
        let ss = ItemStore::new(ItemKind::Sched, &todo);
        let sid = crate::tools::todo::schedule::new_id(ItemKind::Sched, now, &mut crate::tools::todo::rng::Sys::new(), &[]);
        ss.create(&json!({"id": sid, "person": "가", "title": "일정", "start": "2026-09-29", "end": "2026-09-29", "label": "#12ab34"})).unwrap();
        // 바로가기 — 라벨 하나 + 다른 색 하나
        let data = sc::normalize(&json!({"categories": [{"name": "가", "items": [
            {"name": "가짜", "kind": "folder", "target": "C:/가짜", "label": "#12ab34"},
            {"name": "다른", "kind": "folder", "target": "C:/다른", "label": "red"}]}]}), true).unwrap();
        sc::save(&data, Some(&sc_p), false).unwrap();
        // 탭 색 — 작업 공간 인스턴스 둘 중 하나
        settings::replace_in_section("ui", &json!({"workspace": {"version": 1, "instances": {"todo": {"tool": "todo", "num": 1, "color": "#12ab34"}, "shortcuts": {"tool": "shortcuts", "num": 1, "color": null}}}}), Some(&settings_p)).unwrap();
        (todo, sc_p, settings_p)
    }

    #[test]
    fn usage_and_clear_all_three() {
        let d = tempfile::tempdir().unwrap();
        let (todo, sc_p, settings_p) = fixture(d.path());
        // 옛 판 업무 정리 자료(1.18.0 — 안 읽는다)
        let old = d.path().join("worknote");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("w1.json"), br##"{"id": "w1", "cards": [{"id": "c1", "label": "#12ab34"}]}"##).unwrap();
        let before = fs::read(old.join("w1.json")).unwrap();
        let p = UsagePaths { settings: Some(&settings_p), shortcuts: Some(&sc_p), todo_dir: Some(&todo) };

        let u = walk("#12AB34", &p, false).unwrap(); // 대문자도 같은 색
        assert_eq!(u.shortcuts, 1);
        assert_eq!(u.tabs, 1);
        assert_eq!(u.todo, 3, "할 일 1 + 메모 1 + 일정 1"); // 일정·회의는 원본 `_walk` 에 없던 걷기(docs/stage3/frame.md)
        assert_eq!(walk("red", &p, false).unwrap(), Usage { todo: 0, shortcuts: 1, tabs: 0 });
        assert_eq!(walk("엉뚱", &p, true).unwrap(), Usage::default()); // 틀린 키는 아무것도 안 함

        let c = walk("#12ab34", &p, true).unwrap();
        assert_eq!(c.total(), u.total());
        assert_eq!(walk("#12ab34", &p, false).unwrap().total(), 0);
        // 다른 색·다른 항목은 그대로
        assert_eq!(walk("red", &p, false).unwrap().shortcuts, 1);
        let (data, _) = sc::load(Some(&sc_p), false);
        assert!(data["categories"][0]["items"][0].get("label").is_none());
        let ws = settings::get_section("ui", Some(&settings_p));
        assert_eq!(ws["workspace"]["instances"]["todo"]["color"], Value::Null);
        assert_eq!(ws["workspace"]["instances"]["shortcuts"]["color"], Value::Null);
        let st = Store::new(&todo);
        assert!(st.load_tasks(None).0.iter().all(|t| t.get("label").is_none()));
        assert_eq!(fs::read(old.join("w1.json")).unwrap(), before); // 옛 업무 정리 파일은 그대로
    }

    #[test]
    fn usage_counts_custom_color_in_notes_and_leaves_empty_data_alone() {
        // 원본 test_golden_custom_label_usage_and_clear — 메모 한 개
        let d = tempfile::tempdir().unwrap();
        let todo = d.path().join("todo");
        let now = chrono::NaiveDate::from_ymd_opt(2026, 9, 29).unwrap().and_hms_opt(9, 0, 0).unwrap();
        let ns = notes::Store::new(&todo);
        let mut note = notes::new_note("메모", "본문", now, &mut crate::tools::todo::rng::Sys::new(), &[], None).unwrap();
        note.insert("label".into(), json!("#123456"));
        ns.items.create(&Value::Object(note.clone())).unwrap();
        assert_eq!(crate::tools::todo::labels::label_usage_at(&todo, "#123456", false, now), Ok(1));
        assert_eq!(crate::tools::todo::labels::label_usage_at(&todo, "#123456", true, now), Ok(1));
        let (items, _) = ns.load_all();
        assert!(items.iter().all(|i| i.get("label").is_none()));
        assert_eq!(crate::tools::todo::labels::label_usage_at(&todo, "#123456", false, now), Ok(0));
        // 자료가 하나도 없는 폴더 — 세기·지우기 모두 0, 오류 없음, 폴더를 만들지도 않는다
        let none = d.path().join("없음");
        assert_eq!(crate::tools::todo::labels::label_usage_at(&none, "red", true, now), Ok(0));
        assert!(!none.exists());
        // 바로가기·탭 걷기(파일 없이) — 같은 색만 센다
        let mut data = json!({"categories": [{"name": "a", "items": [{"label": "red"}, {"label": "blue"}, {"name": "x"}]}, {"name": "b", "items": null}]});
        assert_eq!(shortcuts_walk(&mut data, "red", true), 1);
        assert_eq!(shortcuts_walk(&mut data, "red", false), 0);
        assert_eq!(shortcuts_walk(&mut data, "blue", false), 1);
        let mut ui = json!({"workspace": {"instances": {"a": {"color": "red"}, "b": {"color": "blue"}, "c": 5}}});
        assert_eq!(tabs_walk(&mut ui, "red", true), 1);
        assert_eq!(ui["workspace"]["instances"]["a"]["color"], Value::Null);
        assert_eq!(tabs_walk(&mut json!({}), "red", true), 0);
    }

    #[test]
    fn manage_view_round_trip_and_normalizing() {
        let t = sample();
        let v = manage_view(&t);
        assert_eq!(v["global"][0], json!({"key": "red", "name": "긴급", "desc": "오늘 안", "hex": "#ef4444"}));
        assert_eq!(v["local"]["todo"][1]["key"], json!("blue"));
        assert_eq!(v["local"]["tabs"], json!([]));
        assert_eq!(v["scopes"][2], json!({"key": "todo", "label": "할 일 관리"}));
        assert_eq!(v["builtin"].as_array().unwrap().len(), 8);
        assert_eq!(v["builtin"][0], json!({"key": "red", "name": "빨강", "hex": "#ef4444"}));
        assert_eq!(v["limits"], json!({"name": 30, "desc": 200, "entries": 60}));
        let back = Tags::from_value(&v); // 보낸 그대로 돌아온다(범위는 늘 셋 다 있다)
        assert_eq!((&back.global, &back.local["todo"]), (&t.global, &t.local["todo"]));
        assert_eq!(back.to_value()["global"], v["global"]);
        // 틀린 키·겹침·긴 이름은 정리된다(저장 길은 늘 이 정리를 거친다)
        let messy = json!({"global": [{"key": "RED", "name": "x"}, {"key": "#ABCDEF", "name": "가".repeat(40)}, {"key": "#abcdef", "name": "겹침"}], "local": {"todo": "no", "엉뚱": [{"key": "red"}]}});
        let got = Tags::from_value(&messy);
        assert_eq!(got.global.len(), 1);
        assert_eq!(got.global[0].key, "#abcdef");
        assert_eq!(got.global[0].name.chars().count(), NAME_MAX);
        assert_eq!(got.local.len(), 3);
        assert!(got.local.values().all(Vec::is_empty));
    }
}
