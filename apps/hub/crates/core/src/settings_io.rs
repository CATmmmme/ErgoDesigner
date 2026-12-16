//! 도구별 개인 설정 내보내기·가져오기(zip 한 개). 원본: drawbom/core/settings_io.py — 상수·함수 이름·기대값·오류 문구 그대로,
//! **파이썬 판(1.43.2)이 내보낸 zip 을 이 판이 읽고, 이 판이 내보낸 zip 을 파이썬 판이 읽는다**(왕복 시험: tests/settings_python_roundtrip.rs).
//!
//! zip 형식(`FORMAT` = 1):
//! ```text
//! manifest.json            {"kind": "drawbom-settings", "format": 1, "app": "DrawBOM", "app_version", "created": "2026-09-28T10:20:30",
//!                           "tools": [...], "options": {...}, "entries": [{"path": "sections/<섹션>.json", "tool", "type": "section",
//!                           "section", "size", "sha256"}, {"path": "files/<자리 기준 경로>", "tool", "type": "file", "rel", ...}]}
//! sections/<섹션>.json      설정 섹션 하나(settings.json 의 그 섹션 값)
//! files/<사용자 자리 기준 경로>  사용자 데이터 파일(할 일 등)
//! raw/settings.json        (자동 백업에만) 백업 당시 settings.json 원본 — 가져오기 때는 쓰지 않는다
//! ```
//! - PC 이름·사용자 이름은 넣지 않는다. 경로 값은 설정에 있는 그대로 들어간다(내보낸 zip 은 사용자가 고른 곳에만 쓴다).
//! - 같은 도구를 여러 개 연 경우(인스턴스) 2번부터의 섹션 `<섹션>#<n>` 도 그 도구에 넣고 꺼낸다([`section_base`]).
//! - 가져오기는 manifest 의 항목만 읽는다. 이름이 절대경로·`..`·드라이브면 zip 전체를 거부한다(zip slip). 크기 합계 상한 [`MAX_TOTAL_BYTES`].
//! - 적용: 섹션은 `replace`(통째로 바꿈 — 단 [`local_only_keys`] 는 이 PC 값 유지) 또는 `merge`. 파일은 원자적으로 쓴다. 이 PC 에만 있는 파일은 지우지 않는다.
//!
//! 원본과 다른 점: 원본 `TOOLS` 의 `flat`·`exclude` 항목(어느 도구도 쓰지 않는 자리)은 옮기지 않았다. 제외 규칙과 허용 자리는 같다.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::{paths, settings};

pub mod pages;
pub mod restart;

pub const KIND: &str = "drawbom-settings";
pub const FORMAT: i64 = 1;
pub const MANIFEST: &str = "manifest.json";
/// 풀었을 때 합계 상한(zip 폭탄 방지)
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 20000;
pub const BACKUP_DIR_REL: &str = "backups";
pub const TODO_REL: &str = "data/todo";
/// 할 일 폴더를 바꾸는 환경변수(R0688 — 옛 `DRAWBOM_TODO_DIR` 는 읽지 않는다)
pub const ENV_TODO_DIR: &str = "ERGOHUB_TODO_DIR";
pub const APP_NAME: &str = "DrawBOM";
const SKIP_SUFFIXES: [&str; 1] = [".tmp"];

/// 도구 정의 — 원본 `TOOLS` 한 칸. `optional`: 선택해야 넣는 폴더 `(옵션 이름, 라벨, 폴더)`
pub struct ToolSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub sections: &'static [&'static str],
    pub files: &'static [&'static str],
    pub dirs: &'static [&'static str],
    pub optional: &'static [(&'static str, &'static str, &'static str)],
}

/// 도구 키 → 포함 항목(원본 `TOOLS`). 순서는 [`TOOL_ORDER`] 와 같다.
pub const TOOLS: &[ToolSpec] = &[
    // 바로가기 버튼(옛 런처 launcher.json 모양) — 설정 섹션 없이 파일 하나. 버튼 아이콘 사본(0.6.0)
    ToolSpec { key: "shortcuts", label: "바로가기", sections: &["label_tags_shortcuts"], files: &["data/shortcuts.json"], dirs: &["shortcuts/icons"], optional: &[] },
    ToolSpec { key: "drawing_path", label: "도면 복사", sections: &["drawing_path", "classify"], files: &[], dirs: &[], optional: &[] },
    // 검색 색인은 PC 마다 다시 훑는다 — 넣으려면 선택(옮긴 PC 에서 바로 검색하고 싶을 때)
    ToolSpec { key: "drawing_index", label: "도면 검색", sections: &["drawing_index"], files: &[], dirs: &[], optional: &[("search_index", "검색 색인", "data/drawing_search")] },
    ToolSpec { key: "bom_compare", label: "BOM 비교", sections: &["bom_compare"], files: &["bomcheck/ERP열.json", "bomcheck/기본규칙.yaml", "bomcheck/규칙.yaml"], dirs: &[], optional: &[] },
    // 할 일 관리 — 시계 설정(clock: 시계 색·쉬는 시간 0.7.0)도 함께(바탕화면 시계 자리 desktop 은 이 PC 값 — 제외)
    ToolSpec { key: "todo", label: "할 일 관리", sections: &["todo", "clock", "label_tags_todo"], files: &[], dirs: &[TODO_REL], optional: &[] },
    // 화면 — 테마·라벨 크기 + 색상 라벨 글로벌 태그·탭 로컬 태그
    ToolSpec { key: "ui", label: "화면", sections: &["ui", "label_tags", "label_tags_tabs"], files: &[], dirs: &[], optional: &[] },
];

/// 내보내기 창에 보일 쉬운 설명(내부 섹션 이름 대신)
pub const TOOL_WHAT: &[(&str, &str)] = &[
    ("shortcuts", "단추 목록·아이콘·색상 라벨"),
    ("drawing_path", "입력값·분류 배포 값"),
    ("drawing_index", "검색 규칙·대상 폴더"),
    ("bom_compare", "내보내기 폴더·상태 필터·ERP 열 이름·BOM 검사 규칙(부품 종류 짝 등)"),
    ("todo", "할 일·메모·일정·시계 설정·색상 라벨"),
    ("ui", "테마·글자 크기·색상 라벨"),
];
pub const TOOL_ORDER: [&str; 6] = ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "todo", "ui"];
/// 옛 설정 묶음의 제거된 도구 항목은 건너뛴다. PC의 기존 자료·설정은 그대로 둔다.
pub const REMOVED_TOOLS: [&str; 4] = ["worknote", "flow", "memo", "bom_drawing"];

fn spec(key: &str) -> Option<&'static ToolSpec> {
    TOOLS.iter().find(|t| t.key == key)
}

/// 없어진 규칙은 설정 묶음에서 빼고 옛 묶음에서도 무시한다(원본 `REMOVED_KEYS`)
fn removed_keys(base: &str) -> &'static [&'static str] {
    match base {
        "drawing_index" => &["bundle_skip_prefixes", "all_folder_roots"],
        _ => &[],
    }
}

/// 섹션별로 내보내지 않고, 가져올 때 이 PC 값을 그대로 두는 키(PC 상태 표식 — 원본 `LOCAL_ONLY_KEYS`). 업데이트 확인 폴더(0.5.0)·'다시 묻지 않기'(0.7.0)는
/// 경로가 PC 마다 다를 수 있어 내보내지 않는다.
pub fn local_only_keys(base: &str) -> &'static [&'static str] {
    match base {
        "ui" => &["migration_notice_shown", "update_dir", "update_on_start", "update_skip", "update_last", "update_ask_off"],
        "ui_filer" => &["update_dir", "update_on_start", "update_skip", "update_last", "update_ask_off"],
        "drawing_index" => &["recent_queries", "last_query", "last_path"],
        "drawing_path" => &["last_distribute"], // 마지막 배포 폴더(0.5.0) — 이 PC 경로
        "clock" => &["desktop"],                // 바탕화면 시계 자리·켬(0.6.0) — 이 PC 값
        _ => &[],
    }
}

/// 설정 zip 이 아니거나 손상·위험한 경우(문구는 사용자에게 보일 것)
#[derive(Debug, Clone, PartialEq)]
pub struct SettingsZipError(pub String);

impl std::fmt::Display for SettingsZipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SettingsZipError {}

fn err<T>(s: impl Into<String>) -> Result<T, SettingsZipError> {
    Err(SettingsZipError(s.into()))
}

// ════════════════════════════════════════════════════════════════════════
//  이름·경로
// ════════════════════════════════════════════════════════════════════════

/// 인스턴스 섹션 이름 → 도구 섹션 이름(`"bom_compare#2"` → `"bom_compare"`). 아니면 그대로.
pub fn section_base(name: &str) -> &str {
    if let Some((base, n)) = name.rsplit_once('#') {
        if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) && n.parse::<u64>().is_ok_and(|v| v >= 2) {
            return base;
        }
    }
    name
}

/// 섹션 `name` 과 그 인스턴스 섹션들(`name#2`…, 번호 순) 중 설정에 있는 것 — `name` 은 늘 먼저.
pub fn section_names(data: &Value, name: &str) -> Vec<String> {
    let mut extra: Vec<(u64, String)> = data
        .as_object()
        .map(|o| {
            o.keys()
                .filter(|k| k.as_str() != name && section_base(k) == name)
                .map(|k| (k.rsplit_once('#').and_then(|(_, n)| n.parse().ok()).unwrap_or(0), k.clone()))
                .collect()
        })
        .unwrap_or_default();
    extra.sort();
    std::iter::once(name.to_string()).chain(extra.into_iter().map(|(_, k)| k)).collect()
}

/// 도구 이름(보이는 곳·내보내기 파일 이름). 베타 표기(" (beta)")는 R0746 가9 로 걷었다 — 붙는 도구가 없었다.
pub fn tool_label(key: &str) -> String {
    spec(key).map_or(key, |t| t.label).to_string()
}

/// 알려진 도구만 [`TOOL_ORDER`] 순서로. None 이면 전체.
pub fn normalize_tools(tools: Option<&[String]>) -> Vec<String> {
    match tools {
        None => TOOL_ORDER.iter().map(|s| s.to_string()).collect(),
        Some(t) => TOOL_ORDER.iter().filter(|k| t.iter().any(|x| x == *k)).map(|s| s.to_string()).collect(),
    }
}

/// `ErgoHub설정_<도구 또는 전체>_<yyyymmdd>.zip`. 도구 이름의 빈칸·기호는 뺀다.
pub fn default_export_name(tools: Option<&[String]>, today: Option<chrono::NaiveDate>) -> String {
    let tools = normalize_tools(tools);
    let d = today.unwrap_or_else(|| chrono::Local::now().date_naive()).format("%Y%m%d").to_string();
    let what = if tools.len() == TOOL_ORDER.len() {
        "전체".to_string()
    } else if tools.len() == 1 {
        tool_label(&tools[0]).chars().filter(|c| c.is_alphanumeric()).collect()
    } else {
        format!("도구{}개", tools.len())
    };
    format!("ErgoHub설정_{what}_{d}.zip")
}

/// zip 항목 이름이 안전하면 정리한 이름(`/` 구분), 아니면 None. 절대경로·드라이브(`C:`)·UNC·`..`·빈 조각·NUL 은 안전하지 않다.
pub fn safe_member(name: &str) -> Option<String> {
    if name.is_empty() || name.contains('\0') {
        return None;
    }
    let n = name.replace('\\', "/");
    if n.starts_with('/') || n.chars().nth(1) == Some(':') || n.contains(':') {
        return None;
    }
    let parts: Vec<&str> = n.split('/').collect();
    if parts.iter().any(|p| matches!(*p, "" | "." | "..")) {
        return None;
    }
    Some(parts.join("/"))
}

/// 사용자 자리 기준 경로 `rel` 의 실제 위치. 할 일 폴더는 `ERGOHUB_TODO_DIR` 를 따른다(`env` 로 시험이 바꿔 낀다).
fn local_base(rel: &str, env: &dyn Fn(&str) -> Option<String>) -> io::Result<PathBuf> {
    let rel = rel.replace('\\', "/");
    if rel == TODO_REL || rel.starts_with(&format!("{TODO_REL}/")) {
        if let Some(e) = env(ENV_TODO_DIR).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            let rest = rel[TODO_REL.len()..].trim_start_matches('/').to_string();
            let base = abspath(Path::new(&e));
            return Ok(if rest.is_empty() { base } else { base.join(rest) });
        }
    }
    Ok(paths::user_root()?.join(rel))
}

fn real_env(k: &str) -> Option<String> {
    std::env::var(k).ok()
}

/// 파이썬 `os.path.abspath` — 상대 경로를 지금 폴더 기준으로, `.`·`..` 정리(링크는 따르지 않는다)
fn abspath(p: &Path) -> PathBuf {
    let base = if p.is_absolute() { PathBuf::new() } else { std::env::current_dir().unwrap_or_default() };
    let mut out = base;
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn roots_of(s: &ToolSpec) -> Vec<&'static str> {
    let mut v: Vec<&str> = s.files.iter().chain(s.dirs.iter()).copied().collect();
    v.extend(s.optional.iter().map(|(_, _, d)| *d));
    v
}

/// manifest 의 `rel` → 이 PC 의 실제 경로. 허용된 자리(도구 정의의 files·dirs·optional) 밖이거나 탈출하면 [`SettingsZipError`].
pub fn local_path_of(rel: &str) -> Result<PathBuf, SettingsZipError> {
    local_path_with(rel, &real_env)
}

pub fn local_path_with(rel: &str, env: &dyn Fn(&str) -> Option<String>) -> Result<PathBuf, SettingsZipError> {
    let Some(rel) = safe_member(rel) else { return err("안전하지 않은 파일 경로") };
    for s in TOOLS {
        for root in roots_of(s) {
            if rel == root || rel.starts_with(&format!("{root}/")) {
                let base = local_base(root, env).map_err(|e| SettingsZipError(e.to_string()))?;
                let rest = rel[root.len()..].trim_start_matches('/');
                let target = if rest.is_empty() { base.clone() } else { base.join(rest) };
                let (b, t) = (abspath(&base), abspath(&target));
                if t != b && !t.starts_with(&b) {
                    return err(format!("허용 자리 밖 경로: {rel}"));
                }
                return Ok(t);
            }
        }
    }
    err(format!("허용되지 않은 파일: {rel}"))
}

fn owner_tool(rel: &str) -> Option<&'static str> {
    TOOLS.iter().find(|s| roots_of(s).iter().any(|r| rel == *r || rel.starts_with(&format!("{r}/")))).map(|s| s.key)
}

pub fn backups_dir() -> io::Result<PathBuf> {
    let d = paths::user_path(BACKUP_DIR_REL)?;
    fs::create_dir_all(&d)?;
    Ok(d)
}

// ════════════════════════════════════════════════════════════════════════
//  모으기(내보낼 것)
// ════════════════════════════════════════════════════════════════════════

fn sha(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// 내보낼 항목 하나 — 원본 `collect` 의 dict(키 순서: path·tool·type·section|rel)
#[derive(Debug, Clone)]
pub struct Item {
    pub path: String,
    pub tool: String,
    /// "section" | "file" | "raw"
    pub kind: &'static str,
    pub section: Option<String>,
    pub rel: Option<String>,
    pub data: Vec<u8>,
}

/// 파이썬 `json.dumps(v, ensure_ascii=False, indent=2) + "\n"`
fn dumps_indent(v: &Value) -> String {
    let mut s = serde_json::to_string_pretty(v).expect("JSON");
    s.push('\n');
    s
}

fn section_values(data: &Value, name: &str) -> Value {
    let mut sec = match data.get(name) {
        Some(Value::Object(o)) => o.clone(),
        _ => Map::new(),
    };
    for k in local_only_keys(section_base(name)) {
        sec.shift_remove(*k);
    }
    for k in removed_keys(section_base(name)) {
        sec.shift_remove(*k);
    }
    Value::Object(sec)
}

/// 할 일 동기화 폴더 표식(R0688) — 이 PC·이 폴더의 연결에 묶인 것이라 설정과 함께 내보내지도 가져와 쓰지도 않는다(가져온 PC 가 남의 표식을 받으면 폴더 대조가 어긋난다)
fn is_sync_mark(rel_or_name: &str) -> bool {
    rel_or_name.rsplit(['/', '\\']).next() == Some(crate::todosync::state::FOLDER_MARK)
}

/// 폴더 `rel_dir` 아래 파일들(사용자 자리 기준 rel, `/` 구분, 정렬). 없으면 [].
fn walk_files(rel_dir: &str, env: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let Ok(base) = local_base(rel_dir, env) else { return vec![] };
    let mut out = vec![];
    fn walk(base: &Path, d: &Path, rel_dir: &str, out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        let mut ents: Vec<_> = rd.flatten().collect();
        ents.sort_by_key(|e| e.file_name());
        // 파이썬 os.walk: 이 폴더의 파일들(정렬)을 먼저, 그다음 하위 폴더(정렬)
        for e in ents.iter().filter(|e| !e.path().is_dir()) {
            let name = e.file_name().to_string_lossy().to_string();
            if SKIP_SUFFIXES.iter().any(|s| name.ends_with(s)) || is_sync_mark(&name) {
                continue;
            }
            let sub = e.path().strip_prefix(base).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
            out.push(format!("{rel_dir}/{sub}"));
        }
        for e in ents.iter().filter(|e| e.path().is_dir()) {
            walk(base, &e.path(), rel_dir, out);
        }
    }
    if base.is_dir() {
        walk(&base, &base, rel_dir, &mut out);
    }
    out
}

/// 내보낼 항목 목록. `data` 가 None 이면 설정 파일을 읽는다. `options`: 선택 폴더 이름 → 켬.
pub fn collect(tools: Option<&[String]>, options: &BTreeMap<String, bool>, data: Option<&Value>) -> Vec<Item> {
    collect_with(tools, options, data, &real_env)
}

pub fn collect_with(tools: Option<&[String]>, options: &BTreeMap<String, bool>, data: Option<&Value>, env: &dyn Fn(&str) -> Option<String>) -> Vec<Item> {
    let tools = normalize_tools(tools);
    let loaded;
    let data = match data {
        Some(d) => d,
        None => {
            loaded = settings::load(None);
            &loaded
        }
    };
    let mut items = vec![];
    for key in &tools {
        let Some(s) = spec(key) else { continue };
        for base in s.sections {
            for name in section_names(data, base) {
                let raw = dumps_indent(&section_values(data, &name)).into_bytes();
                items.push(Item { path: format!("sections/{name}.json"), tool: key.clone(), kind: "section", section: Some(name), rel: None, data: raw });
            }
        }
        let mut rels: Vec<String> = vec![];
        for rel in s.files {
            if local_base(rel, env).is_ok_and(|p| p.is_file()) {
                rels.push((*rel).to_string());
            }
        }
        for rel in s.dirs {
            rels.extend(walk_files(rel, env));
        }
        for (opt, _label, rel) in s.optional {
            if options.get(*opt).copied().unwrap_or(false) {
                rels.extend(walk_files(rel, env));
            }
        }
        for rel in rels {
            let Ok(p) = local_path_with(&rel, env) else { continue };
            let Ok(raw) = fs::read(p) else { continue };
            items.push(Item { path: format!("files/{rel}"), tool: key.clone(), kind: "file", section: None, rel: Some(rel), data: raw });
        }
    }
    items
}

/// update.json 같은 manifest 본문(원본 `build_manifest` — 키 순서 그대로). `extra` 는 끝에 얹는다(자동 백업의 `backup`).
pub fn build_manifest(tools: Option<&[String]>, items: &[Item], options: &BTreeMap<String, bool>, now: Option<NaiveDateTime>, extra: Option<(&str, &str)>) -> Value {
    let created = now.unwrap_or_else(|| chrono::Local::now().naive_local()).format("%Y-%m-%dT%H:%M:%S").to_string();
    let mut m = Map::new();
    m.insert("kind".into(), json!(KIND));
    m.insert("format".into(), json!(FORMAT));
    m.insert("app".into(), json!(APP_NAME));
    m.insert("app_version".into(), json!(env!("CARGO_PKG_VERSION")));
    m.insert("created".into(), json!(created));
    m.insert("tools".into(), json!(normalize_tools(tools)));
    m.insert("options".into(), serde_json::to_value(options).unwrap_or(Value::Null));
    let entries: Vec<Value> = items
        .iter()
        .map(|it| {
            let mut e = Map::new();
            e.insert("path".into(), json!(it.path));
            e.insert("tool".into(), json!(it.tool));
            e.insert("type".into(), json!(it.kind));
            if let Some(s) = &it.section {
                e.insert("section".into(), json!(s));
            }
            if let Some(r) = &it.rel {
                e.insert("rel".into(), json!(r));
            }
            e.insert("size".into(), json!(it.data.len()));
            e.insert("sha256".into(), json!(sha(&it.data)));
            Value::Object(e)
        })
        .collect();
    m.insert("entries".into(), Value::Array(entries));
    if let Some((k, v)) = extra {
        m.insert(k.into(), json!(v));
    }
    Value::Object(m)
}

/// 임시 파일에 쓰고 이름 바꾸기 — 중간에 실패해도 덜 쓴 zip 이 남지 않는다
fn write_zip(dest: &Path, manifest: &Value, items: &[Item]) -> io::Result<()> {
    if let Some(parent) = dest.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    let mut tmp_name = dest.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    tmp_name.push(format!(".{}.tmp", std::process::id()));
    let tmp = dest.with_file_name(tmp_name);
    let r = (|| -> io::Result<()> {
        let f = fs::File::create(&tmp)?;
        let mut z = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file(MANIFEST, opt).map_err(io::Error::other)?;
        z.write_all(dumps_indent(manifest).as_bytes())?;
        for it in items {
            z.start_file(it.path.as_str(), opt).map_err(io::Error::other)?;
            z.write_all(&it.data)?;
        }
        z.finish().map_err(io::Error::other)?;
        settings::replace_retry(&tmp, dest, None)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

/// 내보내기 결과(원본 dict)
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ExportResult {
    pub path: String,
    pub tools: Vec<String>,
    pub sections: usize,
    pub files: usize,
    pub bytes: u64,
}

/// `dest` 에 설정 zip 을 쓴다. 도구가 하나도 없으면 `Err("내보낼 도구를 하나 이상 고르세요")`.
pub fn export_zip(dest: &Path, tools: Option<&[String]>, options: &BTreeMap<String, bool>, now: Option<NaiveDateTime>) -> Result<ExportResult, String> {
    let tools = normalize_tools(tools);
    if tools.is_empty() {
        return Err("내보낼 도구를 하나 이상 고르세요".to_string());
    }
    let items = collect(Some(&tools), options, None);
    let manifest = build_manifest(Some(&tools), &items, options, now, None);
    write_zip(dest, &manifest, &items).map_err(|e| e.to_string())?;
    Ok(ExportResult {
        path: dest.display().to_string(),
        tools,
        sections: items.iter().filter(|i| i.kind == "section").count(),
        files: items.iter().filter(|i| i.kind == "file").count(),
        bytes: fs::metadata(dest).map_err(|e| e.to_string())?.len(),
    })
}

/// 지금 상태(전체 도구 + 선택 폴더 전부 + settings.json 원본)를 `backups/` 에 zip 으로(원본 `backup_now`).
pub fn backup_now(reason: &str, now: Option<NaiveDateTime>) -> Result<PathBuf, String> {
    let now = now.unwrap_or_else(|| chrono::Local::now().naive_local());
    let opts: BTreeMap<String, bool> = TOOLS.iter().flat_map(|t| t.optional.iter().map(|(o, _, _)| (o.to_string(), true))).collect();
    let (raw, data) = {
        let _g = settings::locked(None, None).map_err(|e| e.to_string())?;
        let p = settings::settings_path().map_err(|e| e.to_string())?;
        let raw = fs::read(&p).ok();
        let parsed = raw.as_ref().and_then(|b| {
            let body = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(b);
            serde_json::from_slice::<Value>(body).ok().filter(Value::is_object)
        });
        let data = match parsed {
            Some(v) => settings::deep_merge(&settings::defaults(), &settings::migrate(v)),
            None => settings::defaults(),
        };
        (raw, data)
    };
    let mut items = collect(None, &opts, Some(&data));
    if let Some(raw) = raw {
        items.push(Item { path: "raw/settings.json".into(), tool: "_raw".into(), kind: "raw", section: None, rel: None, data: raw });
    }
    let manifest = build_manifest(None, &items, &opts, Some(now), Some(("backup", reason)));
    let base = backups_dir().map_err(|e| e.to_string())?.join(format!("ErgoHub설정_백업_{}.zip", now.format("%Y%m%d_%H%M%S")));
    let mut dest = base.clone();
    let mut n = 1;
    while dest.exists() {
        n += 1;
        let stem = base.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        dest = base.with_file_name(format!("{stem}_{n}.zip"));
    }
    write_zip(&dest, &manifest, &items).map_err(|e| e.to_string())?;
    Ok(dest)
}

// ════════════════════════════════════════════════════════════════════════
//  읽기·검증
// ════════════════════════════════════════════════════════════════════════

/// 검증을 통과한 설정 zip 내용(메모리). `sections`: 섹션 → 값, `files`: rel → 바이트
#[derive(Debug, Clone)]
pub struct Bundle {
    pub path: String,
    pub manifest: Value,
    pub sections: BTreeMap<String, Value>,
    /// 읽은 순서를 지키려고 목록으로 둔다(미리보기는 정렬해서 쓴다)
    pub files: BTreeMap<String, Vec<u8>>,
    pub entries: Vec<Value>,
}

impl Bundle {
    /// 들어 있는 도구
    pub fn tools(&self) -> Vec<String> {
        let t: Vec<String> = self.manifest.get("tools").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default();
        normalize_tools(Some(&t))
    }
}

/// zip 의 manifest `kind`(가벼운 확인 — 끌어놓기 처리기용). zip·manifest 가 아니면 None.
pub fn peek_kind(path: &Path) -> Option<String> {
    let f = fs::File::open(path).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut e = z.by_name(MANIFEST).ok()?;
    let mut buf = Vec::new();
    e.by_ref().take(1024 * 1024).read_to_end(&mut buf).ok()?;
    let m: Value = serde_json::from_slice(&buf).ok()?;
    m.get("kind").and_then(Value::as_str).map(str::to_string)
}

pub fn is_settings_zip(path: &Path) -> bool {
    path.to_string_lossy().to_lowercase().ends_with(".zip") && peek_kind(path).as_deref() == Some(KIND)
}

fn zip_err_name(e: &zip::result::ZipError) -> &'static str {
    match e {
        zip::result::ZipError::Io(io) if io.kind() == io::ErrorKind::NotFound => "FileNotFoundError",
        zip::result::ZipError::Io(_) => "OSError",
        _ => "BadZipFile",
    }
}

/// zip 을 열어 검증하고 [`Bundle`]. 문제가 있으면 [`SettingsZipError`](문구는 원본 그대로).
pub fn read_bundle(path: &Path) -> Result<Bundle, SettingsZipError> {
    read_bundle_with(path, &real_env)
}

pub fn read_bundle_with(path: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<Bundle, SettingsZipError> {
    let f = fs::File::open(path).map_err(|e| SettingsZipError(format!("zip 파일을 열 수 없습니다({})", if e.kind() == io::ErrorKind::NotFound { "FileNotFoundError" } else { "OSError" })))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| SettingsZipError(format!("zip 파일을 열 수 없습니다({})", zip_err_name(&e))))?;
    parse_archive(&mut z, path, env)
}

fn parse_archive(z: &mut zip::ZipArchive<fs::File>, path: &Path, env: &dyn Fn(&str) -> Option<String>) -> Result<Bundle, SettingsZipError> {
    let n = z.len();
    if n > MAX_ENTRIES {
        return err(format!("항목이 너무 많습니다({n}개)"));
    }
    let mut total: u64 = 0;
    for i in 0..n {
        let e = z.by_index_raw(i).map_err(|e| SettingsZipError(format!("zip 파일을 열 수 없습니다({})", zip_err_name(&e))))?;
        let name = String::from_utf8_lossy(e.name_raw()).to_string();
        let chk = if e.is_dir() { name.trim_end_matches('/').to_string() } else { name.clone() };
        if safe_member(&chk).is_none() {
            return err(format!("안전하지 않은 경로가 들어 있습니다: {name}"));
        }
        total += e.size();
    }
    if total > MAX_TOTAL_BYTES {
        return err("풀었을 때 크기가 너무 큽니다");
    }
    let manifest: Value = match read_member(z, MANIFEST) {
        Err(Member::Missing) => return err("ErgoHub 설정 파일이 아닙니다(manifest.json 없음)"),
        Err(Member::Bad) => return err("manifest.json 을 읽을 수 없습니다"),
        Ok(b) => match String::from_utf8(b).ok().and_then(|t| serde_json::from_str(&t).ok()) {
            Some(v) => v,
            None => return err("manifest.json 을 읽을 수 없습니다"),
        },
    };
    let kind = manifest.get("kind").and_then(Value::as_str);
    if !manifest.is_object() || kind != Some(KIND) {
        let shown = match manifest.get("kind") {
            Some(Value::String(s)) => s.clone(),
            Some(v) if manifest.is_object() => v.to_string(),
            _ if manifest.is_object() => "None".to_string(),
            _ => "?".to_string(),
        };
        return err(format!("ErgoHub 설정 파일이 아닙니다(종류: {shown})"));
    }
    let fmt = manifest.get("format").and_then(Value::as_i64).filter(|_| manifest.get("format").is_some_and(|v| v.is_i64() || v.is_u64()));
    match fmt {
        Some(f) if (1..=FORMAT).contains(&f) => {}
        _ => {
            let shown = manifest.get("format").map_or("None".to_string(), |v| v.as_str().map_or(v.to_string(), str::to_string));
            return err(format!("지원하지 않는 형식 판({shown}) — 프로그램을 새 판으로 바꾸세요"));
        }
    }
    let Some(entries) = manifest.get("entries").and_then(Value::as_array) else { return err("manifest 의 항목 목록이 없습니다") };
    let mut sections = BTreeMap::new();
    let mut files = BTreeMap::new();
    let mut good = vec![];
    for e in entries {
        let Some(eo) = e.as_object() else { return err("manifest 항목 형식 오류") };
        let raw_path = eo.get("path").map(|v| v.as_str().map_or(v.to_string(), str::to_string)).unwrap_or_default();
        let Some(name) = safe_member(&raw_path) else { return err(format!("안전하지 않은 경로: {}", eo.get("path").map_or("None".to_string(), |v| v.as_str().map_or(v.to_string(), str::to_string)))) };
        let data = match read_member(z, &name) {
            Err(Member::Missing) => return err(format!("zip 에 없는 항목: {name}")),
            Err(Member::Bad) => return err(format!("손상된 항목: {name}")),
            Ok(b) => b,
        };
        if Some(sha(&data).as_str()) != eo.get("sha256").and_then(Value::as_str) {
            return err(format!("검사값(sha256)이 맞지 않습니다: {name}"));
        }
        let typ = eo.get("type").and_then(Value::as_str);
        let tool = eo.get("tool").and_then(Value::as_str).unwrap_or("");
        if typ == Some("raw") {
            continue;
        }
        if REMOVED_TOOLS.contains(&tool) {
            continue; // 뺀 도구 항목은 건너뜀(쓰지 않음)
        }
        let Some(ts) = spec(tool) else { return err(format!("모르는 도구: {tool}")) };
        match typ {
            Some("section") => {
                let sec = eo.get("section").and_then(Value::as_str).unwrap_or("");
                if !ts.sections.contains(&section_base(sec)) || name != format!("sections/{sec}.json") {
                    return err(format!("도구에 맞지 않는 섹션: {name}"));
                }
                let val: Value = match String::from_utf8(data).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                    Some(v) => v,
                    None => return err(format!("섹션을 읽을 수 없습니다: {name}")),
                };
                if !val.is_object() {
                    return err(format!("섹션 형식 오류: {name}"));
                }
                sections.insert(sec.to_string(), val);
            }
            Some("file") => {
                let rel = safe_member(eo.get("rel").and_then(Value::as_str).unwrap_or(""));
                let Some(rel) = rel.filter(|r| name == format!("files/{r}")) else { return err(format!("파일 경로가 맞지 않습니다: {name}")) };
                local_path_with(&rel, env)?; // 허용 자리 밖이면 여기서 거부
                if owner_tool(&rel) != Some(tool) {
                    return err(format!("도구에 맞지 않는 파일: {rel}"));
                }
                if is_sync_mark(&rel) {
                    continue; // 옛 묶음에 들어 있어도 쓰지 않는다
                }
                files.insert(rel, data);
            }
            other => return err(format!("모르는 항목 종류: {}", other.unwrap_or("None"))),
        }
        good.push(e.clone());
    }
    Ok(Bundle { path: path.display().to_string(), manifest, sections, files, entries: good })
}

enum Member {
    Missing,
    Bad,
}

fn read_member(z: &mut zip::ZipArchive<fs::File>, name: &str) -> Result<Vec<u8>, Member> {
    let mut e = match z.by_name(name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Err(Member::Missing),
        Err(_) => return Err(Member::Bad),
    };
    let mut buf = Vec::new();
    e.read_to_end(&mut buf).map_err(|_| Member::Bad)?;
    Ok(buf)
}

// ════════════════════════════════════════════════════════════════════════
//  미리보기·적용
// ════════════════════════════════════════════════════════════════════════

/// 설정 zip 에 든 도구 `key` 의 섹션 이름들(인스턴스 섹션 포함, 도구 섹션 순서·번호 순)
fn bundle_sections(b: &Bundle, key: &str) -> Vec<String> {
    let as_value = Value::Object(b.sections.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
    let mut out = vec![];
    if let Some(s) = spec(key) {
        for base in s.sections {
            out.extend(section_names(&as_value, base).into_iter().filter(|n| b.sections.contains_key(n)));
        }
    }
    out
}

/// 가져온 섹션으로 만든 새 섹션(원본 `_new_section`) — 이 PC 값(`local_only_keys`)은 지키고, 없어진 규칙은 뺀다
fn new_section(cur: &Value, incoming: &Value, name: &str, mode: &str) -> Value {
    let base = section_base(name);
    let local = local_only_keys(base);
    let cur_o = cur.as_object().cloned().unwrap_or_default();
    let keep: Vec<(String, Value)> = local.iter().filter_map(|k| cur_o.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
    let inc: Map<String, Value> = incoming.as_object().map(|o| o.iter().filter(|(k, _)| !local.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
    let mut out = if mode == "merge" {
        let mut m = settings::deep_merge(cur, &Value::Object(inc.clone()));
        // 들여온 옛 테마 색에 지금 테마의 세대가 남으면 옛 판정(`theme.normalize_theme`)을 건너뛴다
        if base == "ui" {
            if let Some(theme) = inc.get("theme").and_then(Value::as_object) {
                if theme.contains_key("colors") && !theme.contains_key("gen") {
                    if let Some(t) = m.get_mut("theme").and_then(Value::as_object_mut) {
                        t.shift_remove("gen");
                    }
                }
            }
        }
        m
    } else {
        Value::Object(inc)
    };
    if let Some(o) = out.as_object_mut() {
        for (k, v) in keep {
            o.insert(k, v);
        }
        for k in removed_keys(base) {
            o.shift_remove(*k);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SectionPreview {
    pub name: String,
    pub keys: usize,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ToolPreview {
    pub tool: String,
    pub label: String,
    pub sections: Vec<SectionPreview>,
    pub files_new: Vec<String>,
    pub files_overwrite: Vec<String>,
    pub files_same: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Preview {
    pub tools: Vec<ToolPreview>,
    pub mode: String,
    pub created: String,
    pub app_version: String,
}

fn pick_tools(b: &Bundle, tools: Option<&[String]>) -> Vec<String> {
    let have = b.tools();
    let wanted = match tools {
        Some(t) => normalize_tools(Some(t)),
        None => have.clone(),
    };
    wanted.into_iter().filter(|t| have.contains(t)).collect()
}

fn str_of(m: &Value, k: &str) -> String {
    m.get(k).map(|v| v.as_str().map_or(v.to_string(), str::to_string)).unwrap_or_default()
}

/// 적용하면 무엇이 바뀌는지. `changed`: 값이 달라지는 키, `removed`: 교체하면 사라지는 키(병합이면 없음). 원본 `preview`.
pub fn preview(b: &Bundle, tools: Option<&[String]>, mode: &str, data: Option<&Value>) -> Preview {
    let loaded;
    let data = match data {
        Some(d) => d,
        None => {
            loaded = settings::load(None);
            &loaded
        }
    };
    let mut out = vec![];
    for key in pick_tools(b, tools) {
        let mut secs = vec![];
        for name in bundle_sections(b, &key) {
            let cur = match data.get(&name) {
                Some(v) if v.is_object() => v.clone(),
                _ => json!({}),
            };
            let new = new_section(&cur, &b.sections[&name], &name, mode);
            let (co, no) = (cur.as_object().cloned().unwrap_or_default(), new.as_object().cloned().unwrap_or_default());
            let mut changed: Vec<String> = no.iter().filter(|(k, v)| co.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
            let mut removed: Vec<String> = co.keys().filter(|k| !no.contains_key(*k)).cloned().collect();
            changed.sort();
            removed.sort();
            secs.push(SectionPreview { name: name.clone(), keys: b.sections[&name].as_object().map_or(0, Map::len), changed, removed });
        }
        let (mut fnew, mut fover, mut fsame) = (vec![], vec![], vec![]);
        for (rel, raw) in &b.files {
            if owner_tool(rel) != Some(key.as_str()) {
                continue;
            }
            let Ok(p) = local_path_of(rel) else { continue };
            if !p.is_file() {
                fnew.push(rel.clone());
            } else if fs::read(&p).is_ok_and(|cur| cur == *raw) {
                fsame.push(rel.clone());
            } else {
                fover.push(rel.clone());
            }
        }
        out.push(ToolPreview { label: tool_label(&key), tool: key, sections: secs, files_new: fnew, files_overwrite: fover, files_same: fsame });
    }
    Preview { tools: out, mode: mode.to_string(), created: str_of(&b.manifest, "created"), app_version: str_of(&b.manifest, "app_version") }
}

/// 미리보기 → 사람이 읽을 여러 줄 문구(원본 `preview_text`)
pub fn preview_text(pv: &Preview, max_files: usize) -> String {
    let mut lines: Vec<String> = vec![];
    for t in &pv.tools {
        lines.push(format!("[{}]", t.label));
        for s in &t.sections {
            let mut ln = format!("  설정 {}: 키 {}개, 바뀌는 키 {}개", s.name, s.keys, s.changed.len());
            if !s.removed.is_empty() {
                ln += &format!(", 없어지는 키 {}개", s.removed.len());
            }
            lines.push(ln);
            if !s.changed.is_empty() {
                let shown: Vec<&str> = s.changed.iter().take(10).map(String::as_str).collect();
                lines.push(format!("    바뀜: {}{}", shown.join(", "), if s.changed.len() > 10 { " …" } else { "" }));
            }
        }
        let nf = t.files_new.len() + t.files_overwrite.len() + t.files_same.len();
        if nf > 0 {
            lines.push(format!("  파일 {nf}개: 새로 {} · 덮어씀 {} · 같음 {}", t.files_new.len(), t.files_overwrite.len(), t.files_same.len()));
            for rel in t.files_overwrite.iter().take(max_files) {
                lines.push(format!("    덮어씀: {rel}"));
            }
            if t.files_overwrite.len() > max_files {
                lines.push(format!("    … 외 {}개", t.files_overwrite.len() - max_files));
            }
        }
    }
    if pv.tools.is_empty() {
        lines.push("(적용할 도구가 없습니다)".to_string());
    }
    lines.join("\n")
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ApplyResult {
    pub backup: Option<String>,
    pub tools: Vec<String>,
    pub sections: Vec<String>,
    pub files: Vec<String>,
    pub mode: String,
    pub settings_was_broken: bool,
}

/// 가져오기 적용 — 먼저 현재 상태를 백업(`backup`)하고, 섹션을 한 번에 저장한 뒤 파일을 쓴다. 백업이 실패하면 아무것도 바꾸지 않고 `Err`.
pub fn apply(b: &Bundle, tools: Option<&[String]>, mode: &str, backup: bool, now: Option<NaiveDateTime>) -> Result<ApplyResult, String> {
    if mode != "replace" && mode != "merge" {
        return Err("mode 는 replace 또는 merge".to_string());
    }
    let tools = pick_tools(b, tools);
    {
        let _g = settings::locked(None, None).map_err(|e| e.to_string())?; // 읽지 못하는 원본이면 백업도 시작하지 않는다
        settings::load_ex(None, true).map_err(|e| e.to_string())?;
    }
    let bpath = if backup { Some(backup_now("가져오기 전", now)?) } else { None };
    let mut done_secs: Vec<String> = vec![];
    let broken;
    {
        let _g = settings::locked(None, None).map_err(|e| e.to_string())?; // 같은 설정을 쓰는 다른 프로그램과 겹치지 않게
        let (mut data, e) = settings::load_ex(None, true).map_err(|e| e.to_string())?;
        broken = !e.is_empty();
        for key in &tools {
            for name in bundle_sections(b, key) {
                let cur = match data.get(&name) {
                    Some(v) if v.is_object() => v.clone(),
                    _ => json!({}),
                };
                let new = new_section(&cur, &b.sections[&name], &name, mode);
                if let Some(o) = data.as_object_mut() {
                    o.insert(name.clone(), new);
                }
                done_secs.push(name);
            }
        }
        if !done_secs.is_empty() {
            settings::save(&data, None).map_err(|e| e.to_string())?;
        }
    }
    let mut written = vec![];
    for (rel, raw) in &b.files {
        if is_sync_mark(rel) {
            continue;
        }
        if owner_tool(rel).is_some_and(|o| tools.iter().any(|t| t == o)) {
            let p = local_path_of(rel).map_err(|e| e.to_string())?;
            settings::atomic_write_bytes(&p, raw, false).map_err(|e| e.to_string())?;
            written.push(rel.clone());
        }
    }
    Ok(ApplyResult { backup: bpath.map(|p| p.display().to_string()), tools, sections: done_secs, files: written, mode: mode.to_string(), settings_was_broken: broken })
}
