//! 선정기 팩(.odpack = tar.gz): (서명이 있으면 확인) → 모양·경로·겹침 검사 → 임시 폴더에 풀어 sha256 대조 → 바꿔 끼우기, 목록·지우기·시작 정리.
//! 서명은 필요 없다(개인이 만들어 개인이 쓴다): 서명 없는 팩도 그대로 들어가고, 서명이 있으면 확인해 깨졌을 때만 거절한다.
//! 규칙의 근거: docs/reviews/2026-11-09_pack_design.md 2~4절(note-0364·0365·0366). 팩 폴더는 사용자가 쓸 수 있는 곳이라 쓸 때마다 (서명이 있으면 서명과) files 를 다시 대조한다(`scan`).
use crate::engine::{FileRow, Manifest, sha256_hex, verify_rows};
use crate::screen_decl::{self, Screen};
use crate::wasm_decl::{HOST_PACK_APIS, PACK_WASM_PATH, WASM_PACK_API, WasmSection};
use flate2::read::GzDecoder;
use minisign_verify::{PublicKey, Signature};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// 오디세이 서명 공개 키(minisign 공개 키 파일 글, 둘째 줄이 키).
// shortcut: 자리만 — 시험 키와 다른 가짜 공개 키다. 실제 키는 P5 에서 사람이 `tauri signer generate` 로 만들어 이 파일을 바꾼다(파일은 base64 껍질을 벗긴 minisign 글).
const OUR_KEY: &str = include_str!("pack.pub");

/// 상한(설계서 물을 것 11, 리더 2026-11-09 권장안): .odpack 200 MB · 풀린 합 500 MB · 항목 10,000 · pack.json 1 MB.
const MAX_ODPACK: u64 = 200 << 20;
const MAX_UNPACKED: u64 = 500 << 20;
const MAX_FILES: usize = 10_000;
const MAX_META: u64 = 1 << 20;
const MAX_SIG: u64 = 4096;

const PACK_JSON: &str = "pack.json";
const PACK_SIG: &str = "pack.json.minisig";
const TRUSTED_KEYS: &str = "trusted_keys.json";

#[derive(Debug, Clone, PartialEq)]
pub enum PackError {
    Io(String),
    TooLarge(String),
    /// 첫 항목·pack.json 모양이 틀림.
    Format(String),
    /// 팩 파일이 아님(.odpack 이 아니거나 깨짐): 압축·묶음을 못 읽거나 첫 항목·pack.json 이 팩 꼴이 아니다. 글은 쉬운 말이고 원인(영어일 수 있음)은 [`PackError::detail`] 로만 본다.
    NotPack(String),
    BadSignature(String),
    /// 엔진 manifest 에 `pack_api` 가 없음(옛 전체 엔진).
    NoPackSupport,
    Incompatible {
        pack: u64,
        engine: u64,
    },
    Path(String),
    Conflict(String),
    /// 풀어 보니 files 와 다름(링크·폴더·여분·빠짐·크기·sha256).
    Content(String),
    NotFound(String),
    NotConfigured,
    /// 팩의 계산기 화면이 꼭 필요하다고 적은 것(`needs`)이 이 앱에 없음(R0768).
    NewerApp {
        screen: String,
        lacking: Vec<String>,
    },
    /// 팩 대체(`replaces`)를 거절함: 도구를 빠뜨리거나, 이미 대신 들어온 옛 팩을 다시 넣으려 함(R0716 ①-B).
    Replace(String),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(m) => write!(f, "팩 입출력 오류: {m}"),
            Self::TooLarge(m) => write!(f, "팩이 너무 큼: {m}"),
            Self::Format(m) => write!(f, "팩 모양이 틀림: {m}"),
            Self::NotPack(_) => write!(f, "{NOT_PACK_TEXT}"),
            Self::BadSignature(m) => write!(f, "팩 서명을 믿을 수 없음: {m}"),
            Self::NoPackSupport => write!(f, "이 판은 팩을 쓰지 않습니다"),
            Self::Incompatible { pack, engine } if *pack < WASM_PACK_API && *engine >= WASM_PACK_API => write!(
                f,
                "이 ErgoPad 판과 맞지 않는 팩입니다(팩 {pack}, 엔진 {engine}) — 옛 형식(파이썬) 팩이라 이 판에서는 쓰지 못합니다. 이 팩의 새 형식 판은 지금 제공되지 않습니다"
            ),
            Self::Incompatible { pack, engine } if *pack >= WASM_PACK_API && *engine < WASM_PACK_API => write!(
                f,
                "이 ErgoPad 판과 맞지 않는 팩입니다(팩 {pack}, 엔진 {engine}) — 새 형식(wasm) 팩은 이 판에서 쓰지 못합니다"
            ),
            Self::Incompatible { pack, engine } if *pack > *engine && *engine >= WASM_PACK_API => write!(
                f,
                "이 앱보다 새 형식의 팩입니다(팩 {pack}, 앱 {engine}) — ErgoDesigner 를 새 판으로 바꾸세요"
            ),
            Self::NewerApp { screen, lacking } => write!(
                f,
                "'{screen}' 화면에 꼭 필요한 기능이 이 앱에 없습니다({}) — ErgoDesigner 를 새 판으로 바꾸세요",
                lacking.join(", ")
            ),
            Self::Incompatible { pack, engine } => write!(
                f,
                "이 ErgoPad 판과 맞지 않는 팩입니다(팩 {pack}, 엔진 {engine})"
            ),
            Self::Path(m) => write!(f, "팩 경로가 올바르지 않음: {m}"),
            Self::Conflict(m) => write!(f, "팩이 엔진·다른 팩과 겹침: {m}"),
            Self::Content(m) => write!(f, "팩 내용이 pack.json 과 다름: {m}"),
            Self::NotFound(n) => write!(f, "설치된 팩에 없음: {n}"),
            Self::NotConfigured => write!(f, "엔진 또는 팩 폴더가 정해지지 않음"),
            Self::Replace(m) => write!(f, "팩을 대신할 수 없음: {m}"),
        }
    }
}
impl PackError {
    /// 자세히 보기에만 싣는 원인(쉬운 말 글에는 넣지 않는다). 없으면 None.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Self::NotPack(cause) => Some(cause),
            _ => None,
        }
    }
}
/// 팩 파일이 아닐 때 사용자에게 보이는 글.
pub const NOT_PACK_TEXT: &str = "팩 파일이 아니에요(.odpack 이 아니거나 깨졌어요)";
impl std::error::Error for PackError {}
impl From<io::Error> for PackError {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::FileTooLarge => Self::TooLarge("압축을 푼 크기가 상한을 넘음".into()),
            _ => Self::Io(e.to_string()),
        }
    }
}

/// 서명한 쪽. `Unsigned` 는 서명이 없는 팩(개인이 만들어 개인이 쓰는 기본 꼴 — 막지도 묻지도 않는다).
/// `Unknown` 은 서명 자체는 맞지만 우리 키도 믿는 키도 아님(개인 키 첫 팩, note-0365).
#[derive(Debug, Clone, PartialEq)]
pub enum Signer {
    Unsigned,
    Ours,
    Trusted(String),
    Unknown { key: String, fingerprint: String },
}

impl Signer {
    /// 목록에 보이는 이름: "오디세이" 또는 "개인 <키 지문>". 서명 없는 팩은 빈 글(표시하지 않는다).
    pub fn label(&self) -> String {
        match self {
            Self::Unsigned => String::new(),
            Self::Ours => "오디세이".into(),
            Self::Trusted(fp)
            | Self::Unknown {
                fingerprint: fp, ..
            } => format!("개인 {fp}"),
        }
    }
}

/// 키 지문 = 키 글(base64 한 줄)의 sha256 앞 16자리.
fn fingerprint(key: &str) -> String {
    sha256_hex(key.trim().as_bytes())[..16].to_string()
}

/// pack.json 에서 런타임이 쓰는 부분(설계서 2.2).
#[derive(Debug, Clone, PartialEq)]
pub struct PackMeta {
    pub name: String,
    pub title: String,
    pub version: String,
    pub serial: u64,
    pub pack_api: u64,
    pub tools: Vec<String>,
    /// 도구 이름 → 카탈로그 지문.
    pub catalogs: BTreeMap<String, String>,
    pub files: Vec<FileRow>,
    /// 도구 이름 → 입력 계약(키 목록) — 서명된 pack.json 의 `input_keys` 를 그대로(없으면 null). 읽는 쪽이 pack.json 을 다시 읽지 않게 한다(M8-R1 A1).
    pub input_keys: Value,
    /// wasm 팩(`pack_api` 4 이상)의 실행 선언. 파이썬 팩(3 이하)은 없다.
    pub wasm: Option<WasmSection>,
    /// 개인 키 팩이 자기 공개 키(base64 한 줄)를 밝히는 칸. 서명 확인에 쓰이는 후보일 뿐 믿음을 주지 않는다.
    pub signer_key: Option<String>,
    /// 이 팩이 대신하는 옛 팩 이름(R0716 ①-B, 없으면 빈 목록). 옛 패드는 이 키를 읽지 않는다.
    pub replaces: Vec<String>,
    /// 팩에 든 계산기 화면(`screens`, R0768). 없으면 빈 목록.
    pub screens: Vec<Screen>,
}

impl PackMeta {
    /// 화면이 꼭 필요하다고 적은 것 가운데 이 앱에 없는 것이 있으면 그 까닭.
    pub fn check_screens(&self) -> Result<(), PackError> {
        match self.screens.iter().find(|s| !s.lacking().is_empty()) {
            Some(s) => Err(PackError::NewerApp { screen: s.title.clone(), lacking: s.lacking().into_iter().map(str::to_string).collect() }),
            None => Ok(()),
        }
    }
}

/// `replaces` 에 적을 수 있는 이름 수 상한.
const MAX_REPLACES: usize = 8;

/// 윈도 장치 이름(확장자가 붙어도 장치): CON PRN AUX NUL COM0-9 LPT0-9 CONIN$ CONOUT$ (첨자 숫자 포함).
fn is_device(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_lowercase();
    let numbered = stem
        .strip_prefix("com")
        .or_else(|| stem.strip_prefix("lpt"));
    matches!(
        stem.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) || numbered.is_some_and(|n| {
        let mut chars = n.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c))
            && chars.next().is_none()
    })
}

/// 이름·도구 id 로 쓸 수 있는 글자: 영문·숫자·`_`·`-`, 1~40자, `-` 로 시작하지 않음, 윈도 장치 이름 아님.
fn valid_name(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && !s.starts_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !is_device(s)
}

/// 경로 조각 하나: 비어 있지 않고, `.`·`..` 아님, 윈도에서 못 쓰는 글자(`\`·`:` 포함)·제어문자·장치 이름 없음, `.`·공백으로 끝나지 않음.
pub(crate) fn safe_component(c: &str) -> bool {
    !c.is_empty()
        && c != "."
        && c != ".."
        && !is_device(c)
        && !c.ends_with(['.', ' '])
        && !c
            .chars()
            .any(|ch| ch.is_control() || "\\/:*?\"<>|".contains(ch))
}

/// 팩 안 경로 규칙: `app/…`, `data/tools/<이 팩의 도구>/…` 또는 `data/scene/…`(3D 도식 장면 — 읽기는 도구 tool.json 이 가리킨 경로만, pad-app scenes.rs), 조각마다 `safe_component`.
fn check_path(path: &str, tools: &[String]) -> Result<(), PackError> {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().any(|c| !safe_component(c)) {
        return Err(PackError::Path(format!(
            "`..`·드라이브·`:`·`\\`·빈 조각이 있음: {path}"
        )));
    }
    match parts.as_slice() {
        ["app", rest @ ..] if !rest.is_empty() => Ok(()),
        ["data", "tools", tool, rest @ ..]
            if !rest.is_empty() && tools.iter().any(|t| t == tool) =>
        {
            Ok(())
        }
        ["data", "scene", rest @ ..] if !rest.is_empty() => Ok(()),
        _ => Err(PackError::Path(format!(
            "app/·data/scene/ 또는 data/tools/<팩 도구>/ 아래가 아님: {path}"
        ))),
    }
}

/// pack.json 모양 검사(서명을 확인한 뒤 부른다). 경로 규칙·상한도 여기서 본다.
pub(crate) fn parse_meta(v: &Value) -> Result<PackMeta, PackError> {
    let bad = |what: &str| PackError::Format(format!("pack.json {what}"));
    if v["pack_format"].as_u64() != Some(1) {
        return Err(bad("pack_format 이 1 이 아님"));
    }
    let text = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
    let name = text("name")
        .filter(|n| valid_name(n))
        .ok_or_else(|| bad("name 이 올바르지 않음"))?;
    let title = text("title").ok_or_else(|| bad("title 없음"))?;
    let version = text("version").ok_or_else(|| bad("version 없음"))?;
    let serial = v["serial"]
        .as_u64()
        .ok_or_else(|| bad("serial 이 정수가 아님"))?;
    let pack_api = v["requires"]["pack_api"]
        .as_u64()
        .ok_or_else(|| bad("requires.pack_api 가 정수가 아님"))?;
    let tools: Vec<String> = v["tools"]
        .as_array()
        .and_then(|a| a.iter().map(|t| t.as_str().map(str::to_string)).collect())
        .ok_or_else(|| bad("tools 가 문자열 배열이 아님"))?;
    let unique: HashSet<&String> = tools.iter().collect();
    if tools.is_empty() || unique.len() != tools.len() || !tools.iter().all(|t| valid_name(t)) {
        return Err(bad(
            "tools 가 비었거나 겹치거나 올바르지 않은 도구 이름이 있음",
        ));
    }
    let catalogs: BTreeMap<String, String> = v["catalogs"]
        .as_object()
        .and_then(|o| {
            o.iter()
                .map(|(k, s)| Some((k.clone(), s.as_str()?.to_string())))
                .collect()
        })
        .ok_or_else(|| bad("catalogs 가 문자열 객체가 아님"))?;
    if catalogs.keys().any(|k| !tools.contains(k)) {
        return Err(bad("catalogs 에 tools 에 없는 도구가 있음"));
    }
    // 보조(sidecar)가 도구 이름으로 읽는 조각: 다른 팩·엔진 도구를 끼워 넣어 init 을 어긋나게 하지 못하게 자기 tools 안만 받는다.
    for (what, part) in [
        ("catalog_tools", &v["catalog_tools"]),
        ("input_keys", &v["input_keys"]),
        ("pdf_manifest.tools", &v["pdf_manifest"]["tools"]),
    ] {
        match part {
            Value::Null => {}
            Value::Object(o) if o.keys().all(|k| tools.contains(k)) => {}
            Value::Object(_) => return Err(bad(&format!("{what} 에 tools 에 없는 도구가 있음"))),
            _ => return Err(bad(&format!("{what} 가 객체가 아님"))),
        }
    }
    let signer_key = match v.get("signer_key") {
        None | Some(Value::Null) => None,
        Some(k) => Some(
            k.as_str()
                .map(|s| s.trim().to_string())
                .ok_or_else(|| bad("signer_key 가 문자열이 아님"))?,
        ),
    };
    let replaces: Vec<String> = match v.get("replaces") {
        None | Some(Value::Null) => Vec::new(),
        Some(r) => r
            .as_array()
            .and_then(|a| a.iter().map(|t| t.as_str().map(str::to_string)).collect())
            .ok_or_else(|| bad("replaces 가 문자열 배열이 아님"))?,
    };
    let lowered: HashSet<String> = replaces.iter().map(|r| r.to_ascii_lowercase()).collect();
    if replaces.len() > MAX_REPLACES
        || lowered.len() != replaces.len()
        || lowered.contains(&name.to_ascii_lowercase())
        || !replaces.iter().all(|r| valid_name(r))
    {
        return Err(bad(&format!(
            "replaces 가 올바르지 않음({MAX_REPLACES}개 이하, 겹치지 않는 팩 이름, 자기 이름 아님)"
        )));
    }
    let rows = v["files"]
        .as_array()
        .ok_or_else(|| bad("files 가 배열이 아님"))?;
    if rows.is_empty() || rows.len() > MAX_FILES {
        return Err(PackError::TooLarge(format!(
            "files 항목 {}개(1~{MAX_FILES} 만 받음)",
            rows.len()
        )));
    }
    let (mut files, mut total, mut seen) = (Vec::with_capacity(rows.len()), 0u64, HashSet::new());
    for r in rows {
        let (Some(path), Some(bytes), Some(sha)) = (
            r["path"].as_str(),
            r["bytes"].as_u64(),
            r["sha256"].as_str(),
        ) else {
            return Err(bad("files 가 {path, bytes, sha256} 배열이 아님"));
        };
        check_path(path, &tools)?;
        if sha.len() != 64 || !sha.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(bad("sha256 이 소문자 16진 64자가 아님"));
        }
        if !seen.insert(path.to_lowercase()) {
            return Err(PackError::Path(format!(
                "같은 경로가 두 번(대소문자 무시): {path}"
            )));
        }
        total = total.saturating_add(bytes);
        files.push(FileRow {
            path: path.to_string(),
            bytes,
            sha256: sha.to_string(),
        });
    }
    if total > MAX_UNPACKED {
        return Err(PackError::TooLarge(format!(
            "풀린 크기 합 {total} B (상한 {MAX_UNPACKED} B)"
        )));
    }
    let wasm = parse_wasm(v, pack_api, &tools, &files)?;
    let screens = screen_decl::parse(&v["screens"], &tools, |p| files.iter().find(|r| r.path == p).map(|r| r.bytes)).map_err(|e| bad(&e))?;
    Ok(PackMeta {
        name,
        title,
        version,
        serial,
        pack_api,
        tools,
        catalogs,
        files,
        input_keys: v["input_keys"].clone(),
        wasm,
        signer_key,
        replaces,
        screens,
    })
}

/// `wasm` 절(M8-S3): `pack_api` 4 이상이면 있어야 하고 `app/pack.wasm` 의 sha256 이 files 행과 같아야 한다. 3 이하(파이썬 팩)에는 없어야 한다.
fn parse_wasm(
    v: &Value,
    pack_api: u64,
    tools: &[String],
    files: &[FileRow],
) -> Result<Option<WasmSection>, PackError> {
    let bad = |what: &str| PackError::Format(format!("pack.json {what}"));
    let has_section = !matches!(v.get("wasm"), None | Some(Value::Null));
    if pack_api < WASM_PACK_API {
        return if has_section {
            Err(bad(&format!("pack_api {pack_api} 팩에 wasm 절이 있음")))
        } else {
            Ok(None)
        };
    }
    // 이 앱이 모르는 새 번호면 `wasm` 절의 뜻도 바뀌었을 수 있다 — 해석하지 않고 번호 대조(`Incompatible`)에 맡긴다.
    if !HOST_PACK_APIS.contains(&pack_api) {
        return Ok(None);
    }
    if !has_section {
        return Err(bad(&format!("pack_api {pack_api} 팩에 wasm 절이 없음")));
    }
    let section = WasmSection::parse(&v["wasm"], tools).map_err(|e| bad(&e))?;
    let has = |path: &str| files.iter().find(|r| r.path == path);
    let row = has(PACK_WASM_PATH).ok_or_else(|| bad(&format!("files 에 {PACK_WASM_PATH} 가 없음")))?;
    if row.sha256 != section.sha256 {
        return Err(bad(&format!("wasm.sha256 이 files 의 {PACK_WASM_PATH} 와 다름")));
    }
    if let Some(dir) = &section.catalog_dir {
        for name in &section.catalogs {
            let path = format!("app/{dir}/{name}.json");
            if has(&path).is_none() {
                return Err(bad(&format!("files 에 카탈로그 {path} 가 없음")));
            }
        }
    }
    Ok(Some(section))
}

/// 팩 파일 → 엔진 폴더 기준 경로(`app/x` 는 엔진의 `runtime/app/x`).
fn engine_path(p: &str) -> String {
    match p.strip_prefix("app/") {
        Some(rest) => format!("runtime/app/{rest}"),
        None => p.to_string(),
    }
    .to_lowercase()
}

/// 파이썬이 같은 이름으로 읽는 모듈 파일의 키(`runtime/app/` 아래 .py·.pyc·.pyd·.so: 확장자를 떼고, `x/__init__.py` 는 `x`).
/// 경로가 달라도 키가 같으면 앞 팩의 모듈이 뒤 팩의 것을 가린다. 인자는 `engine_path` 꼴(소문자).
fn module_key(path: &str) -> Option<String> {
    let rest = path.strip_prefix("runtime/app/")?;
    let (dir, file) = rest.rsplit_once('/').unwrap_or(("", rest));
    let (stem, ext) = file.split_once('.')?;
    if !matches!(ext.rsplit('.').next(), Some("py" | "pyc" | "pyd" | "so")) {
        return None;
    }
    match (stem, dir) {
        ("__init__", "") => None,
        ("__init__", dir) => Some(dir.to_string()),
        (stem, "") => Some(stem.to_string()),
        (stem, dir) => Some(format!("{dir}/{stem}")),
    }
}

/// `x/__init__.py` 꼴 — 패키지 폴더이므로 그 아래 하위 모듈은 같은 패키지의 것이다.
fn is_package(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|f| f.starts_with("__init__."))
}

/// 모듈 키 모음 `(키, 패키지 여부, 주인)`. 같은 키이거나, 일반 모듈(`a/b.py`) 아래에 하위(`a/b/c`)가 놓이면 겹친다
/// (`a/b` 가 일반 모듈이면 `a.b.c` 를 가져올 수 없다). 패키지 아래 하위 모듈은 겹침이 아니다.
struct Modules<'a> {
    all: HashMap<String, &'a str>,
    plain: HashMap<String, &'a str>,
    parents: HashMap<String, &'a str>,
}

impl<'a> Modules<'a> {
    fn new(items: impl Iterator<Item = (String, bool, &'a str)>) -> Self {
        let mut m = Self {
            all: HashMap::new(),
            plain: HashMap::new(),
            parents: HashMap::new(),
        };
        for (key, pkg, owner) in items {
            let mut dir = key.as_str();
            while let Some((up, _)) = dir.rsplit_once('/') {
                m.parents.insert(up.to_string(), owner);
                dir = up;
            }
            if !pkg {
                m.plain.insert(key.clone(), owner);
            }
            m.all.insert(key, owner);
        }
        m
    }

    /// 겹치는 기존 모듈 키와 그 주인.
    fn hit(&self, key: &str, pkg: bool) -> Option<(String, &'a str)> {
        if let Some(o) = self.all.get(key) {
            return Some((key.to_string(), o));
        }
        let mut dir = key;
        while let Some((up, _)) = dir.rsplit_once('/') {
            if let Some(o) = self.plain.get(up) {
                return Some((up.to_string(), o));
            }
            dir = up;
        }
        if pkg {
            return None;
        }
        self.parents.get(key).map(|o| (key.to_string(), *o))
    }
}

/// 엔진·다른 팩과 도구 이름이나 파일(대소문자 무시)·모듈 이름이 겹치면 이유를 돌려준다.
pub(crate) fn conflict(meta: &PackMeta, engine: &Manifest, others: &[&PackMeta]) -> Option<String> {
    let engine_files: HashSet<String> =
        engine.files.iter().map(|r| r.path.to_lowercase()).collect();
    let engine_modules = Modules::new(
        engine_files
            .iter()
            .filter_map(|p| Some((module_key(p)?, is_package(p), ""))),
    );
    // wasm 팩(`wasm` 절)의 파일은 팩 폴더 안에서만 읽혀(엔진 폴더·다른 팩과 이름 공간을 나누지 않음) 파일·모듈 겹침을 보지 않는다 — 도구 이름만 겹칠 수 있다.
    let shared: Vec<&&PackMeta> = others.iter().filter(|o| o.wasm.is_none()).collect();
    let their_modules = Modules::new(shared.iter().flat_map(|o| {
        o.files.iter().filter_map(|r| {
            let p = engine_path(&r.path);
            Some((module_key(&p)?, is_package(&p), o.name.as_str()))
        })
    }));
    for t in &meta.tools {
        if t == crate::bound::MYSEL_TOOL && meta.name != crate::bound::MYSEL_PACK {
            return Some(format!("도구 {t} 는 {} 팩만 쓸 수 있음", crate::bound::MYSEL_PACK));
        }
        if engine.tools.contains(t) {
            return Some(format!("도구 {t} 는 엔진에 이미 있음"));
        }
        if let Some(o) = others.iter().find(|o| o.tools.contains(t)) {
            return Some(format!("도구 {t} 는 팩 {} 에 이미 있음", o.name));
        }
    }
    let theirs: HashMap<String, &str> = shared
        .iter()
        .flat_map(|o| {
            o.files
                .iter()
                .map(|r| (r.path.to_lowercase(), o.name.as_str()))
        })
        .collect();
    for r in meta.files.iter().filter(|_| meta.wasm.is_none()) {
        if engine_files.contains(&engine_path(&r.path)) {
            return Some(format!("파일 {} 는 엔진 파일과 같음", r.path));
        }
        if let Some(o) = theirs.get(&r.path.to_lowercase()) {
            return Some(format!("파일 {} 는 팩 {o} 에 이미 있음", r.path));
        }
        let p = engine_path(&r.path);
        if let Some(key) = module_key(&p) {
            let pkg = is_package(&p);
            if let Some((m, _)) = engine_modules.hit(&key, pkg) {
                return Some(format!("파일 {} 는 엔진의 모듈 {m} 와 겹침", r.path));
            }
            if let Some((m, o)) = their_modules.hit(&key, pkg) {
                return Some(format!("파일 {} 는 팩 {o} 의 모듈 {m} 와 겹침", r.path));
            }
        }
    }
    None
}

/// 서명 확인. 후보 키는 우리 키 → 믿는 키 → (있으면) 팩이 밝힌 `signer_key`. 서명이 틀리면 늘 거절한다.
/// 밝힌 키로만 맞으면 `Unknown` — 호출자가 사용자에게 믿을지 묻는다.
fn verify_signature(
    json_bytes: &[u8],
    sig_text: &str,
    claimed: Option<&str>,
    ours: &[String],
    trusted: &[String],
) -> Result<Signer, PackError> {
    let sig = Signature::decode(sig_text)
        .map_err(|e| PackError::BadSignature(format!("{PACK_SIG} 를 읽을 수 없음: {e}")))?;
    let mut candidates: Vec<(&str, Signer)> =
        ours.iter().map(|k| (k.as_str(), Signer::Ours)).collect();
    for k in trusted.iter().filter(|k| !ours.contains(k)) {
        candidates.push((k, Signer::Trusted(fingerprint(k))));
    }
    if let Some(c) = claimed.filter(|c| !candidates.iter().any(|(k, _)| k == c)) {
        let unknown = Signer::Unknown {
            key: c.to_string(),
            fingerprint: fingerprint(c),
        };
        candidates.push((c, unknown));
    }
    for (key, signer) in candidates {
        if PublicKey::from_base64(key).is_ok_and(|pk| pk.verify(json_bytes, &sig, true).is_ok()) {
            return Ok(signer);
        }
    }
    Err(PackError::BadSignature(
        "서명이 틀렸거나 오디세이 키·믿는 키·팩이 밝힌 키 어느 것으로도 확인되지 않음".into(),
    ))
}

/// tar 항목이 `want` 이름의 일반 파일인가.
fn is_file_named<R: Read>(entry: &tar::Entry<'_, R>, want: &str) -> bool {
    &*entry.path_bytes() == want.as_bytes() && entry.header().entry_type() == tar::EntryType::Regular
}

/// 항목 내용을 `max` 바이트까지 읽는다(`want` 는 오류 글용 이름).
fn read_entry<R: Read>(entry: &mut tar::Entry<'_, R>, want: &str, max: u64) -> Result<Vec<u8>, PackError> {
    if entry.size() > max {
        return Err(PackError::TooLarge(format!("{want} 가 {max} B 를 넘음")));
    }
    let mut buf = Vec::new();
    entry.by_ref().take(max).read_to_end(&mut buf)?;
    if buf.len() as u64 != entry.size() {
        return Err(PackError::Format(format!("{want} 가 중간에 끝남")));
    }
    Ok(buf)
}

/// 첫 항목은 `pack.json` 이어야 한다(일반 파일). 내용을 `max` 바이트까지 읽는다.
fn take_first<R: Read>(entries: &mut tar::Entries<'_, R>, max: u64) -> Result<Vec<u8>, PackError> {
    let mut entry = entries
        .next()
        .ok_or_else(|| PackError::Format("첫 항목은 pack.json 이어야 함".into()))??;
    if !is_file_named(&entry, PACK_JSON) {
        return Err(PackError::Format("첫 항목은 pack.json 이어야 함".into()));
    }
    read_entry(&mut entry, PACK_JSON, max)
}

/// 둘째 항목이 `pack.json.minisig` 이면 그 글을, 아니면(서명 없는 팩) `None` 을 돌려준다. 둘째 항목의 내용은 읽지 않는다.
fn take_sig<R: Read>(entries: &mut tar::Entries<'_, R>, max: u64) -> Result<Option<Vec<u8>>, PackError> {
    match entries.next() {
        Some(entry) => {
            let mut entry = entry?;
            is_file_named(&entry, PACK_SIG)
                .then(|| read_entry(&mut entry, PACK_SIG, max))
                .transpose()
        }
        None => Ok(None),
    }
}

/// 압축을 푼 바이트가 `left` 를 넘으면 `FileTooLarge` 오류로 끝나는 읽기 래퍼.
/// tar 는 GNU longname·PAX 확장 머리 전체를 메모리에 읽으므로(서명 확인 전에도) 읽는 쪽에서 막는다.
struct Capped<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        // 남은 몫이 0 이어도 1 바이트는 읽어 본다: 끝(EOF)이면 정상, 더 있으면 상한 초과.
        let want = buf
            .len()
            .min(usize::try_from(self.left).unwrap_or(usize::MAX).max(1));
        let n = self.inner.read(&mut buf[..want])?;
        self.left = self
            .left
            .checked_sub(n as u64)
            .ok_or(io::ErrorKind::FileTooLarge)?;
        Ok(n)
    }
}

type PackArchive = tar::Archive<Capped<GzDecoder<File>>>;

/// `.odpack` 을 열고 압축 푼 크기를 `cap` 바이트로 막는다.
fn open(odpack: &Path, cap: u64) -> Result<PackArchive, PackError> {
    Ok(tar::Archive::new(Capped {
        inner: GzDecoder::new(File::open(odpack)?),
        left: cap,
    }))
}

/// 파일 하나를 `max` 바이트까지 읽는다(넘으면 오류 글).
fn read_small(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut buf))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if buf.len() as u64 > max {
        return Err(format!("{} 가 {max} B 를 넘음", path.display()));
    }
    Ok(buf)
}

/// 몇 건만 보이고 나머지는 개수로.
fn brief(diffs: &[String]) -> String {
    let shown = diffs.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
    match diffs.len().saturating_sub(5) {
        0 => shown,
        n => format!("{shown} 외 {n}건"),
    }
}

/// `dir` 아래 모든 일반 파일의 상대 경로(`/`). 링크는 `->` 를 붙여 돌려줘 files 와 절대 맞지 않게 한다.
pub(crate) fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let rel = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            out.push(format!("{rel} -> 링크"));
        } else if kind.is_dir() {
            walk(&entry.path(), &format!("{rel}/"), out)?;
        } else {
            out.push(rel);
        }
    }
    Ok(())
}

/// 사용자가 확인 창에서 본 것에 대한 답. 본 것(키 지문·판)에 묶여 있어 다른 키·다른 판 팩에는 통하지 않는다.
/// 처음 호출은 `Consent::default()`, 멈춘 `Hold` 의 [`Hold::consent`] 로 만든 값을 담아 다시 부른다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Consent {
    /// 믿기로 한 개인 키의 지문(`Hold::NeedsTrust::fingerprint`).
    pub trust_fingerprint: Option<String>,
    /// 낮은 판으로 바꾸기로 한 것: (이름, 설치된 serial, 들어오는 serial).
    pub older: Option<(String, u64, u64)>,
    /// 옛 팩을 대신하기로 한 것: (새 팩 이름, 새 팩 serial, 대신당할 설치 폴더 이름들) — `Hold::NeedsReplace` 가 보여 준 그대로여야 통한다.
    pub replace: Option<(String, u64, Vec<String>)>,
}

/// `Hold::NeedsReplace` 가 보여 주는, 대신당할 설치된 팩 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplacedPack {
    pub name: String,
    pub title: String,
    pub tools: usize,
}

/// 호출자가 사용자에게 물어야 해서 멈춘 경우(설치는 하지 않았다).
#[derive(Debug, Clone, PartialEq)]
pub enum Hold {
    AlreadyInstalled {
        name: String,
        version: String,
    },
    /// 서명은 맞지만 처음 보는 개인 키. 확인 문구에 '이 팩의 계산 코드가 PC 에서 실행됩니다' 를 넣는다(note-0365).
    NeedsTrust {
        name: String,
        title: String,
        tools: Vec<String>,
        fingerprint: String,
        /// 팩이 교재(`app/books/…`, 스크립트가 든 html)를 싣는다 — 확인 문구에 한 줄 더한다(교재 팩 설계서 1-4).
        books: bool,
        /// 팩에 계산기 화면(`screens`)이 들어 있다 — 확인 문구에 한 줄 더한다(R0768).
        screens: bool,
    },
    /// 이미 있는 판보다 낮은 판.
    NeedsOlder {
        name: String,
        installed_version: String,
        incoming_version: String,
        installed_serial: u64,
        incoming_serial: u64,
    },
    /// 이 팩이 설치된 옛 팩을 대신한다(R0716 ①-B). 서명한 쪽이 같고 옛 팩의 도구를 다 가진 경우에만 여기서 사용자에게 묻는다.
    NeedsReplace {
        name: String,
        title: String,
        serial: u64,
        replaced: Vec<ReplacedPack>,
    },
}

impl Hold {
    /// 사용자가 이 멈춤을 허락했을 때 다시 부르며 넘길 값. 허락할 게 없는 멈춤(이미 있는 판)은 `None`.
    pub fn consent(&self) -> Option<Consent> {
        match self {
            Self::AlreadyInstalled { .. } => None,
            Self::NeedsTrust { fingerprint, .. } => Some(Consent {
                trust_fingerprint: Some(fingerprint.clone()),
                ..Consent::default()
            }),
            Self::NeedsOlder {
                name,
                installed_serial,
                incoming_serial,
                ..
            } => Some(Consent {
                older: Some((name.clone(), *installed_serial, *incoming_serial)),
                ..Consent::default()
            }),
            Self::NeedsReplace {
                name,
                serial,
                replaced,
                ..
            } => Some(Consent {
                replace: Some((
                    name.clone(),
                    *serial,
                    replaced.iter().map(|r| r.name.clone()).collect(),
                )),
                ..Consent::default()
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub name: String,
    pub title: String,
    pub version: String,
    pub tools: Vec<String>,
    pub replaced: bool,
    /// 이 팩이 대신해 지운 옛 팩의 설치 폴더 이름(없으면 빈 목록).
    pub superseded: Vec<String>,
}

/// 팩 폴더를 바꾸는 일(바꿔 끼우기·지우기·믿음 기록·정리)은 한 번에 하나씩. 앱은 이 잠금 앞에 `Selector` 잠금을 쥔다(거꾸로 잡지 않는다).
static STORE_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    STORE_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

mod batch;
pub use batch::{BatchAsks, BatchConsent, BatchDone, BatchLine, BatchPrep, BatchReady, BatchRun, OlderAsk, Outcome, RemoveAsk, RemovedPack, TrustAsk};
use batch::BatchView;

/// 풀고 대조까지 끝난 임시 폴더. `commit` 전에 버리면(Drop) 임시 폴더를 지운다.
pub struct Staged {
    dir: PathBuf,
    store: PackStore,
    engine: Manifest,
    meta: PackMeta,
    signer: Signer,
    consent: Consent,
    json_bytes: Vec<u8>,
    sig_bytes: Vec<u8>,
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir); // commit 뒤에는 이미 없다
    }
}

impl Staged {
    pub fn meta(&self) -> &PackMeta {
        &self.meta
    }

    /// 바꿔 끼우기: 잠금 안에서 임시 폴더를 다시 대조하고 설치 상태(겹침·판·서명한 쪽)를 다시 판단한 뒤,
    /// `<이름>` → `.old-<이름>`, 임시 → `<이름>`, `.old` 지움. 이름 바꾸기가 실패하면 옛것을 되돌린다.
    /// 풀기와 바꾸기 사이에 다른 설치가 있었으면 `Err(Hold)` 로 멈출 수 있다.
    /// 호출자는 먼저 보조 세션을 끝내야 한다(열린 파일이 있으면 윈도가 이름 바꾸기를 막는다).
    pub fn commit(self) -> Result<Result<Installed, Hold>, PackError> {
        let _guard = lock();
        let store = &self.store;
        self.verify_staged()?;
        settle(&store.root); // 멈춘 교체를 되돌린 뒤의 상태를 보고 판단한다
        let verdict = store.decide(&self.meta, &self.signer, &self.engine, &self.consent)?;
        let (replaced, trust, remove) = match verdict {
            Verdict::Hold(hold) => return Ok(Err(hold)),
            Verdict::Go {
                replaced,
                trust,
                remove,
            } => (replaced, trust, remove),
        };
        // 풀기·sha256 대조가 끝난 뒤에야 믿음을 적는다(거절된 팩이 키를 믿는 목록에 남지 않게).
        if let Some(key) = trust {
            store.trust(&key)?;
        }
        let dest = store.root.join(&self.meta.name);
        let old = store.root.join(format!(".old-{}", self.meta.name));
        let had = dest.exists();
        if had {
            fs::rename(&dest, &old)?;
        }
        if let Err(e) = fs::rename(&self.dir, &dest) {
            if had {
                let _ = fs::rename(&old, &dest);
            }
            return Err(e.into());
        }
        let _ = fs::remove_dir_all(&old); // 못 지우면 다음 `settle` 이 지운다(`<이름>` 이 있으므로 되살리지 않는다)
        // 새 팩이 제자리에 놓인 뒤에야 옛 팩을 지운다. 여기서 멈추거나 못 지워도 `scan` 이 옛 팩을 '대체됨' 으로 보고 다음 시작 정리가 지운다.
        for name in &remove {
            let _ = store.discard(name, &store.root.join(name));
        }
        Ok(Ok(Installed {
            name: self.meta.name.clone(),
            title: self.meta.title.clone(),
            version: self.meta.version.clone(),
            tools: self.meta.tools.clone(),
            replaced,
            superseded: remove,
        }))
    }

    /// 풀어 둔 임시 폴더가 확인한 pack.json·서명·files 그대로인지 다시 본다(풀기 뒤 바뀌었을 수 있다).
    fn verify_staged(&self) -> Result<(), PackError> {
        let same = |name: &str, want: &[u8]| {
            read_small(&self.dir.join(name), MAX_META).is_ok_and(|b| b == want)
        };
        let sig_ok = if self.sig_bytes.is_empty() {
            !self.dir.join(PACK_SIG).exists()
        } else {
            same(PACK_SIG, &self.sig_bytes)
        };
        if !same(PACK_JSON, &self.json_bytes) || !sig_ok {
            return Err(PackError::Content(
                "임시 폴더의 pack.json·서명이 바뀜".into(),
            ));
        }
        let diffs = dir_diffs(&self.dir, &self.meta).map_err(PackError::Content)?;
        if diffs.is_empty() {
            Ok(())
        } else {
            Err(PackError::Content(format!(
                "임시 폴더가 바뀜: {}",
                brief(&diffs)
            )))
        }
    }
}

/// 교체·지우기가 멈춘 흔적 정리(잠금 안에서): `.old-<이름>` 만 있으면 되돌리고 둘 다면 `.old` 를 지운다.
/// `.del-<이름>`(지우기)은 되돌리지 않고 지우기만 한다.
fn settle(root: &Path) {
    batch::recover(root); // 한꺼번에 넣다 멈췄으면 넣기 전으로 되돌린 뒤 아래 흔적 정리를 한다
    let Ok(rd) = fs::read_dir(root) else { return };
    for entry in rd.flatten() {
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if file_name.starts_with(".del-") {
            let _ = fs::remove_dir_all(entry.path());
        } else if let Some(name) = file_name.strip_prefix(".old-") {
            let dest = root.join(name);
            if dest.exists() {
                let _ = fs::remove_dir_all(entry.path());
            } else {
                let _ = fs::rename(entry.path(), dest);
            }
        }
    }
}

/// 설치 상태를 본 판단. `Go` 의 `trust` 는 커밋 때 믿는 키 목록에 더할 키.
enum Verdict {
    Go {
        replaced: bool,
        trust: Option<String>,
        /// 대신해 지울 설치 폴더 이름.
        remove: Vec<String>,
    },
    Hold(Hold),
}

pub enum Stage {
    Ready(Box<Staged>),
    Hold(Hold),
}

#[derive(Debug, Clone, PartialEq)]
pub enum PackState {
    Ok,
    Incompatible,
    Broken(String),
    /// 정상 팩 `<이름>` 이 대신하는 옛 팩 — 싣지 않고 다음 시작 정리가 지운다(R0716 ①-B).
    Replaced(String),
}

/// 설치된 팩 하나를 읽어 대조한 결과.
#[derive(Debug, Clone)]
pub struct LoadedPack {
    pub dir: PathBuf,
    pub name: String,
    pub meta: Option<PackMeta>,
    pub signer: Option<Signer>,
    pub state: PackState,
}

impl LoadedPack {
    pub fn is_ok(&self) -> bool {
        self.state == PackState::Ok
    }

    pub fn info(&self) -> PackInfo {
        let m = self.meta.as_ref();
        PackInfo {
            name: self.name.clone(),
            title: m.map_or_else(|| self.name.clone(), |m| m.title.clone()),
            version: m.map_or_else(String::new, |m| m.version.clone()),
            tools: m.map_or_else(Vec::new, |m| m.tools.clone()),
            state: match &self.state {
                PackState::Ok => "정상".into(),
                PackState::Incompatible => "엔진과 맞지 않음".into(),
                PackState::Broken(why) => format!("손상: {why}"),
                PackState::Replaced(by) => format!("{by} 팩이 대신함"),
            },
            signer: self.signer.as_ref().map_or_else(String::new, Signer::label),
        }
    }
}

/// 팩 목록 한 줄(`pack_list` 응답의 한 원소).
#[derive(Debug, Clone, PartialEq)]
pub struct PackInfo {
    pub name: String,
    pub title: String,
    pub version: String,
    pub tools: Vec<String>,
    /// "정상" | "손상: …" | "엔진과 맞지 않음"
    pub state: String,
    /// "오디세이" | "개인 <키 지문>"
    pub signer: String,
}

impl PackInfo {
    pub fn to_json(&self) -> Value {
        json!({"name": self.name, "title": self.title, "version": self.version,
               "tools": self.tools, "state": self.state, "signer": self.signer})
    }
}

fn names_pack(names: &[String], name: &str) -> bool {
    names.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// 설치된 팩 `a` 가 설치된 팩 `b` 를 대신하는 중인가(`scan` 이 `b` 를 싣지 않는 조건): `a.replaces` 에 `b` 의 이름이 있고 `a` 가 `b` 의 도구를 다 가졌다(서명은 보지 않는다).
/// 도구를 빠뜨린 `a` 는 `b` 를 숨기지 않는다(손으로 둔 폴더가 도구를 잃게 하지 않는다).
fn supersedes(a: &PackMeta, b: &PackMeta) -> bool {
    names_pack(&a.replaces, &b.name) && b.tools.iter().all(|t| a.tools.contains(t))
}

static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

/// 팩 폴더(`<root>/<이름>/`) 하나의 주인. 믿는 키 목록은 `root` 옆 `trusted_keys.json`.
#[derive(Debug, Clone)]
pub struct PackStore {
    root: PathBuf,
    /// 우리 공개 키(base64 한 줄) 목록.
    ours: Vec<String>,
}

impl PackStore {
    pub fn new(root: &Path) -> Self {
        Self::with_keys(root, &[OUR_KEY.lines().nth(1).unwrap_or("")])
    }

    /// 우리 키 목록을 직접 정한다(시험은 시험 키).
    pub fn with_keys(root: &Path, our_keys: &[&str]) -> Self {
        Self {
            root: root.into(),
            ours: our_keys.iter().map(|k| k.trim().to_string()).collect(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn trusted_path(&self) -> PathBuf {
        self.root.with_file_name(TRUSTED_KEYS)
    }

    /// 믿는 키 목록 파일을 읽는다. 없으면 빈 목록, 깨졌으면 오류(덮어써서 믿는 키를 잃지 않으려고).
    fn read_trusted(&self) -> Result<Vec<String>, PackError> {
        let text = match fs::read_to_string(self.trusted_path()) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let broken = |why: String| {
            PackError::Io(format!(
                "{TRUSTED_KEYS} 이 깨짐(고치거나 지운 뒤 다시 시도): {why}"
            ))
        };
        let v: Value = serde_json::from_str(&text).map_err(|e| broken(e.to_string()))?;
        v["keys"]
            .as_array()
            .and_then(|a| a.iter().map(|k| k.as_str().map(str::to_string)).collect())
            .ok_or_else(|| broken("keys 가 문자열 배열이 아님".into()))
    }

    /// 믿는 키(base64 한 줄) 목록. 파일이 없거나 깨졌으면 빈 목록(서명 확인은 믿지 않는 쪽으로 기운다).
    pub fn trusted_keys(&self) -> Vec<String> {
        self.read_trusted().unwrap_or_default()
    }

    /// 키를 믿는 목록에 더한다(`commit` 의 잠금 안에서). 임시 파일에 쓰고 이름을 바꿔 중간에 끊겨도 옛 목록이 남는다.
    fn trust(&self, key: &str) -> Result<(), PackError> {
        let mut keys = self.read_trusted()?;
        if !keys.iter().any(|k| k == key) {
            keys.push(key.to_string());
            let path = self.trusted_path();
            let tmp = path.with_extension("json.tmp");
            fs::write(&tmp, json!({"keys": keys}).to_string())?;
            fs::rename(&tmp, &path).inspect_err(|_| {
                let _ = fs::remove_file(&tmp);
            })?;
        }
        Ok(())
    }

    /// 시작 정리: `.staging-*` 지움, `.old-<이름>` 만 있으면 되돌림, 둘 다면 `.old` 지움, `.del-*`(지우다 만 것) 지움.
    pub fn cleanup(&self) {
        let _guard = lock();
        if let Ok(rd) = fs::read_dir(&self.root) {
            for entry in rd.flatten() {
                if entry.file_name().to_string_lossy().starts_with(".staging-") {
                    let _ = fs::remove_dir_all(entry.path());
                }
            }
        }
        settle(&self.root);
    }

    /// 서명 글(`sig_bytes`, 없으면 빈 글)을 확인한다. 서명이 없으면 `Unsigned`, 있는데 틀리면 거절한다.
    fn signer_of(&self, json_bytes: &[u8], sig_bytes: &[u8], v: &Value, trusted: &[String]) -> Result<Signer, PackError> {
        if sig_bytes.is_empty() {
            return Ok(Signer::Unsigned);
        }
        let sig_text = std::str::from_utf8(sig_bytes)
            .map_err(|_| PackError::BadSignature(format!("{PACK_SIG} 가 글이 아님")))?;
        verify_signature(json_bytes, sig_text, v["signer_key"].as_str().map(str::trim), &self.ours, trusted)
    }

    /// pack.json(서명이 있으면 서명도)을 읽어 모양·엔진 호환까지 본다(몸통은 풀지 않는다).
    fn inspect(
        &self,
        odpack: &Path,
        engine: &Manifest,
    ) -> Result<(Vec<u8>, Vec<u8>, PackMeta, Signer), PackError> {
        let len = fs::metadata(odpack)?.len();
        if len > MAX_ODPACK {
            return Err(PackError::TooLarge(format!(
                ".odpack {len} B (상한 {MAX_ODPACK} B)"
            )));
        }
        // 서명 확인 전이라 첫 두 항목(머리·본문·덧칸)만큼만 풀게 한다: 거대한 확장 머리로 메모리를 채우지 못하게.
        // 읽을 수 없는 압축·묶음, 팩 꼴이 아닌 첫 항목·pack.json 은 '팩 파일이 아님' 으로 쉬운 말로 알린다(원인은 detail).
        let not_pack = |e: PackError| match e {
            PackError::Io(m) | PackError::Format(m) => PackError::NotPack(m),
            other => other,
        };
        let mut archive = open(odpack, MAX_META + MAX_SIG + 8192)?;
        let mut entries = archive.entries().map_err(|e| not_pack(e.into()))?;
        let json_bytes = take_first(&mut entries, MAX_META).map_err(not_pack)?;
        let sig_bytes = take_sig(&mut entries, MAX_SIG).map_err(not_pack)?;
        if sig_bytes.as_ref().is_some_and(Vec::is_empty) {
            return Err(PackError::BadSignature(format!("{PACK_SIG} 가 비어 있음")));
        }
        let sig_bytes = sig_bytes.unwrap_or_default();
        let v: Value = serde_json::from_slice(&json_bytes)
            .map_err(|e| PackError::NotPack(format!("pack.json: {e}")))?;
        // 서명이 있으면 모양보다 먼저 본다: 믿을 수 없는 글은 내용을 해석하지 않는다. 서명이 없으면 그대로 모양 검사로 간다.
        let signer = self.signer_of(&json_bytes, &sig_bytes, &v, &self.trusted_keys())?;
        let meta = parse_meta(&v)?;
        let engine_api = engine.pack_api.ok_or(PackError::NoPackSupport)?;
        if !engine.accepts(meta.pack_api) {
            return Err(PackError::Incompatible {
                pack: meta.pack_api,
                engine: engine_api,
            });
        }
        meta.check_screens()?;
        Ok((json_bytes, sig_bytes, meta, signer))
    }

    /// 팩 폴더 안 일반 폴더(이름이 `.` 로 시작하지 않는 것) 이름 순.
    fn dirs(&self) -> Vec<(String, PathBuf)> {
        let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(n, _)| !n.starts_with('.'))
            .collect();
        dirs.sort();
        dirs
    }

    /// 설치된 팩(서명·files 를 다시 대조한 정상 팩만 겹침 판단에 쓴다)에 비춰 이 팩을 넣어도 되는지 본다:
    /// 대신하기(`replaces`) 거절 → 겹침 → 판 → 개인 키 믿음 → 대신하기 동의 순(서명한 쪽은 보지 않고 팩 name·판 번호로만 가린다). 이름은 대소문자를 무시해 같은 팩으로 본다(윈도 폴더가 그렇다).
    /// `stage` 와 잠금 안의 `commit` 이 같은 함수를 쓴다.
    fn decide(
        &self,
        meta: &PackMeta,
        signer: &Signer,
        engine: &Manifest,
        consent: &Consent,
    ) -> Result<Verdict, PackError> {
        self.decide_in(&self.scan(engine), meta, signer, engine, consent, &BatchView::default())
    }

    /// `decide` 의 본체. `packs` 는 미리 훑어 둔 설치 상태이고, `view` 는 한꺼번에 넣을 때만 채운다(한 팩씩 넣을 때는 비어 있다).
    fn decide_in(
        &self,
        packs: &[LoadedPack],
        meta: &PackMeta,
        signer: &Signer,
        engine: &Manifest,
        consent: &Consent,
        view: &BatchView,
    ) -> Result<Verdict, PackError> {
        let is_same = |p: &LoadedPack| p.name.eq_ignore_ascii_case(&meta.name);
        let same = packs.iter().find(|p| is_same(p));
        // 거꾸로: 이 팩의 이름을 이미 대신한 정상 팩이 있으면 옛 팩을 다시 넣지 않는다.
        if let Some(by) = packs.iter().filter(|p| p.is_ok() && !is_same(p)).find_map(|p| {
            let m = p.meta.as_ref()?;
            // 대신한 팩보다 판(serial)이 새 팩은 막지 않는다 — 재편으로 다시 갈라진 새 구성(THK·NSK)이 옛 PARTS 를 갈음한다.
            (names_pack(&m.replaces, &meta.name) && m.serial >= meta.serial).then_some(&m.name)
        }) {
            return Err(PackError::Replace(format!(
                "{by} 팩이 {} 팩을 이미 대신함 — 옛 팩은 다시 넣지 않습니다",
                meta.name
            )));
        }
        // 이 팩이 대신할 설치된 팩. 도구를 다 가져야 한다 — 아니면 거절한다(pack.json 을 읽을 수 없는 팩은 건드리지 않는다).
        let mut targets: Vec<&LoadedPack> = Vec::new();
        for p in packs
            .iter()
            .filter(|p| !is_same(p) && names_pack(&meta.replaces, &p.name))
        {
            let Some(old) = p.meta.as_ref() else {
                continue;
            };
            let missing: Vec<&str> = old
                .tools
                .iter()
                .filter(|t| !meta.tools.contains(t))
                .map(String::as_str)
                .collect();
            if !missing.is_empty() {
                return Err(PackError::Replace(format!(
                    "{} 팩의 도구 {} 가 이 팩에 없음",
                    p.name,
                    missing.join(", ")
                )));
            }
            targets.push(p);
        }
        let mut others: Vec<&PackMeta> = packs
            .iter()
            .filter(|p| p.is_ok() && !is_same(p) && !targets.iter().any(|t| t.name == p.name) && !view.gone.iter().any(|g| g.eq_ignore_ascii_case(&p.name)))
            .filter_map(|p| p.meta.as_ref())
            .collect();
        others.extend(view.siblings.iter().copied().filter(|m| !m.name.eq_ignore_ascii_case(&meta.name)));
        if let Some(why) = conflict(meta, engine, &others) {
            return Err(PackError::Conflict(why));
        }
        // 본문만 깨진 팩도 읽을 수 있는 pack.json 의 판은 지킨다.
        // pack.json·서명이 깨져 meta 가 없는 팩만 비교 없이 고쳐 넣는다.
        if let Some(inst) = same.and_then(|p| p.meta.as_ref()) {
            // 같은 판이라도 손상된 팩은 '이미 있음' 으로 막지 않고 고쳐 넣는다.
            if meta.serial == inst.serial && same.is_some_and(LoadedPack::is_ok) {
                return Ok(Verdict::Hold(Hold::AlreadyInstalled {
                    name: meta.name.clone(),
                    version: inst.version.clone(),
                }));
            }
            let allowed = Some((meta.name.clone(), inst.serial, meta.serial));
            if meta.serial < inst.serial && consent.older != allowed {
                return Ok(Verdict::Hold(Hold::NeedsOlder {
                    name: meta.name.clone(),
                    installed_version: inst.version.clone(),
                    incoming_version: meta.version.clone(),
                    installed_serial: inst.serial,
                    incoming_serial: meta.serial,
                }));
            }
        }
        let mut trust = None;
        if let Signer::Unknown { key, fingerprint } = signer {
            if consent.trust_fingerprint.as_deref() != Some(fingerprint.as_str()) {
                return Ok(Verdict::Hold(Hold::NeedsTrust {
                    name: meta.name.clone(),
                    title: meta.title.clone(),
                    tools: meta.tools.clone(),
                    fingerprint: fingerprint.clone(),
                    books: meta.files.iter().any(|f| f.path.starts_with("app/books/")),
                    screens: !meta.screens.is_empty(),
                }));
            }
            trust = Some(key.clone());
        }
        let remove: Vec<String> = targets.iter().map(|p| p.name.clone()).collect();
        if !view.batch
            && !remove.is_empty()
            && consent.replace != Some((meta.name.clone(), meta.serial, remove.clone()))
        {
            return Ok(Verdict::Hold(Hold::NeedsReplace {
                name: meta.name.clone(),
                title: meta.title.clone(),
                serial: meta.serial,
                replaced: targets
                    .iter()
                    .filter_map(|p| Some((p, p.meta.as_ref()?)))
                    .map(|(p, m)| ReplacedPack {
                        name: p.name.clone(),
                        title: m.title.clone(),
                        tools: m.tools.len(),
                    })
                    .collect(),
            }));
        }
        Ok(Verdict::Go {
            replaced: same.is_some(),
            trust,
            remove,
        })
    }

    /// 확인 → 임시 폴더에 풀기. 사용자 확인이 필요하면 풀기 전에 `Hold` 로 멈춘다(믿음은 `commit` 이 적는다).
    /// `files` 에 있는 일반 파일만 풀고 크기·sha256 을 대조한다. 어긋나면 임시 폴더를 지우고 거절한다.
    pub fn stage(
        &self,
        odpack: &Path,
        engine: &Manifest,
        consent: Consent,
    ) -> Result<Stage, PackError> {
        let (json_bytes, sig_bytes, meta, signer) = self.inspect(odpack, engine)?;
        if let Verdict::Hold(hold) = self.decide(&meta, &signer, engine, &consent)? {
            return Ok(Stage::Hold(hold));
        }
        fs::create_dir_all(&self.root)?;
        let dir = self.root.join(format!(
            ".staging-{}-{}",
            std::process::id(),
            STAGING_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir)?;
        let staged = Staged {
            dir,
            store: self.clone(),
            engine: engine.clone(),
            meta,
            signer,
            consent,
            json_bytes,
            sig_bytes,
        };
        unpack(odpack, &staged)?;
        Ok(Stage::Ready(Box::new(staged)))
    }

    /// `stage` + `commit`(보조 세션을 끝낼 필요가 없을 때·시험용). 앱은 `Selector::install_pack` 을 쓴다.
    pub fn install(
        &self,
        odpack: &Path,
        engine: &Manifest,
        consent: Consent,
    ) -> Result<Result<Installed, Hold>, PackError> {
        match self.stage(odpack, engine, consent)? {
            Stage::Ready(staged) => staged.commit(),
            Stage::Hold(hold) => Ok(Err(hold)),
        }
    }

    /// 설치된 팩 전부를 서명·files 까지 다시 대조한다. 깨진 팩은 `Broken` 으로 남기고 계속한다.
    pub fn scan(&self, engine: &Manifest) -> Vec<LoadedPack> {
        let trusted = self.trusted_keys();
        let mut packs: Vec<LoadedPack> = self
            .dirs()
            .into_iter()
            .map(|(name, dir)| {
                let mut p = LoadedPack {
                    name,
                    dir,
                    meta: None,
                    signer: None,
                    state: PackState::Ok,
                };
                if let Err(why) = self.check(&mut p, engine, &trusted) {
                    p.state = PackState::Broken(why);
                }
                p
            })
            .collect();
        // 정상 팩이 대신하는 옛 팩은 싣지 않고 겹침도 따지지 않는다(대체 도중 꺼졌거나 옛 팩이 되돌아온 경우). 대신하는 팩이 먼저 이름순으로 정해지고, 대신당한 팩은 다른 팩을 대신하지 못한다.
        let mut gone: Vec<(usize, String)> = Vec::new();
        for (i, a) in packs.iter().enumerate().filter(|(_, p)| p.is_ok()) {
            let Some(am) = a.meta.as_ref() else {
                continue;
            };
            if gone.iter().any(|(j, _)| *j == i) {
                continue;
            }
            for (j, b) in packs.iter().enumerate().filter(|(j, _)| *j != i) {
                if let Some(bm) = b.meta.as_ref()
                    && !gone.iter().any(|(k, _)| *k == j)
                    && supersedes(am, bm)
                {
                    gone.push((j, a.name.clone()));
                }
            }
        }
        for (j, by) in gone {
            packs[j].state = PackState::Replaced(by);
        }
        let mut accepted: Vec<PackMeta> = Vec::new();
        for p in &mut packs {
            let Some(meta) = p.meta.as_ref().filter(|_| p.is_ok()) else {
                continue;
            };
            match conflict(meta, engine, &accepted.iter().collect::<Vec<_>>()) {
                Some(why) => p.state = PackState::Broken(why),
                None => accepted.push(meta.clone()),
            }
        }
        packs
    }

    fn check(
        &self,
        p: &mut LoadedPack,
        engine: &Manifest,
        trusted: &[String],
    ) -> Result<(), String> {
        let json_bytes = read_small(&p.dir.join(PACK_JSON), MAX_META)?;
        // 서명 파일이 없는 팩은 서명 없는 팩이다. 있는데 비었거나 틀리면 손상이다.
        let sig_bytes = if p.dir.join(PACK_SIG).exists() {
            let b = read_small(&p.dir.join(PACK_SIG), MAX_SIG)?;
            if b.is_empty() {
                return Err(format!("{PACK_SIG} 가 비어 있음"));
            }
            b
        } else {
            Vec::new()
        };
        let v: Value =
            serde_json::from_slice(&json_bytes).map_err(|e| format!("pack.json: {e}"))?;
        let signer = self
            .signer_of(&json_bytes, &sig_bytes, &v, trusted)
            .map_err(|e| e.to_string())?;
        p.signer = Some(signer.clone());
        let meta = parse_meta(&v).map_err(|e| e.to_string())?;
        p.meta = Some(meta.clone());
        if matches!(signer, Signer::Unknown { .. }) {
            return Err("서명한 키를 믿지 않음".into());
        }
        if meta.name != p.name {
            return Err(format!(
                "폴더 이름 {} 과 pack.json name {} 이 다름",
                p.name, meta.name
            ));
        }
        if !engine.accepts(meta.pack_api) || meta.check_screens().is_err() {
            p.state = PackState::Incompatible;
            return Ok(());
        }
        let diffs = dir_diffs(&p.dir, &meta)?;
        if diffs.is_empty() {
            Ok(())
        } else {
            Err(brief(&diffs))
        }
    }

    /// 목록: 설치 폴더마다 한 줄.
    pub fn list(&self, engine: &Manifest) -> Vec<PackInfo> {
        self.scan(engine).iter().map(LoadedPack::info).collect()
    }

    /// 이름으로 설치 목록에서 찾아 지운다(경로를 밖에서 받지 않는다): `<이름>` → `.del-<이름>` → 지움.
    /// 지우다 멈춘 `.del-` 은 되살리지 않고 다음 정리가 지우기만 한다(교체 중단의 `.old-` 와 다르다). 호출자는 먼저 보조 세션을 끝낸다.
    pub fn remove(&self, name: &str) -> Result<(), PackError> {
        let _guard = lock();
        let (found, dir) = self
            .dirs()
            .into_iter()
            .find(|(n, _)| n == name)
            .ok_or_else(|| PackError::NotFound(name.to_string()))?;
        self.discard(&found, &dir)
    }

    /// 팩 폴더 하나를 치운다(잠금 안에서): 남은 `.old-`·`.del-` 을 먼저 지우고(안 지우면 지운 팩이 되살아난다) `<이름>` → `.del-<이름>` → 지움.
    fn discard(&self, found: &str, dir: &Path) -> Result<(), PackError> {
        let del = self.root.join(format!(".del-{found}"));
        for leftover in [self.root.join(format!(".old-{found}")), del.clone()] {
            if leftover.exists() {
                fs::remove_dir_all(leftover)?;
            }
        }
        fs::rename(dir, &del)?;
        fs::remove_dir_all(&del).map_err(|e| {
            PackError::Io(format!(
                "팩 {found} 는 목록에서 빠졌으나 {} 를 다 지우지 못함(다음 시작 때 다시 지움): {e}",
                del.display()
            ))
        })
    }

    /// 시작 정리의 둘째(`cleanup` 뒤): 정상 팩이 대신하는 옛 팩(`PackState::Replaced`) 폴더를 지운다 — 대체 도중 꺼졌거나 윈도가 이름 바꾸기를 막았던 것. 지운 폴더 이름을 돌려준다.
    pub fn sweep_replaced(&self, engine: &Manifest) -> Vec<String> {
        let _guard = lock();
        self.scan(engine)
            .into_iter()
            .filter(|p| matches!(p.state, PackState::Replaced(_)))
            .filter(|p| self.discard(&p.name, &p.dir).is_ok())
            .map(|p| p.name)
            .collect()
    }
}

/// `dir` 의 실제 파일을 pack.json 의 files 와 대조한 어긋남(링크·여분 포함). 폴더를 못 읽으면 `Err`.
fn dir_diffs(dir: &Path, meta: &PackMeta) -> Result<Vec<String>, String> {
    let mut diffs = verify_rows(dir, &meta.files);
    let mut present = Vec::new();
    walk(dir, "", &mut present).map_err(|e| e.to_string())?;
    let listed: HashSet<&str> = meta
        .files
        .iter()
        .map(|r| r.path.as_str())
        .chain([PACK_JSON, PACK_SIG])
        .collect();
    diffs.extend(
        present
            .iter()
            .filter(|f| !listed.contains(f.as_str()))
            .map(|f| format!("여분 {f}")),
    );
    Ok(diffs)
}

/// 검증한 pack.json·서명과 files 의 일반 파일만 임시 폴더에 풀고 크기·sha256 을 대조한다.
fn unpack(odpack: &Path, staged: &Staged) -> Result<(), PackError> {
    let (json_bytes, sig_bytes) = (&staged.json_bytes, &staged.sig_bytes);
    let content = |m: String| PackError::Content(m);
    // 서명한 files 가 말하는 크기에 항목마다 머리·덧칸·긴 이름 몫을 더한 만큼만 풀게 한다(바뀐 파일의 거대한 확장 머리를 막는다).
    let cap = (json_bytes.len() + sig_bytes.len()) as u64
        + 16384
        + staged
            .meta
            .files
            .iter()
            .map(|r| r.bytes + 4096 + 2 * r.path.len() as u64)
            .sum::<u64>();
    let mut archive = open(odpack, cap)?;
    let mut entries = archive.entries()?;
    // 확인한 뒤 파일이 바뀌지 않았는지: pack.json 과 서명(있으면)이 그때와 같아야 한다. 서명 없는 팩의 둘째 항목은 몸통 파일이라 아래 반복에서 그대로 받는다.
    if take_first(&mut entries, MAX_META)? != *json_bytes {
        return Err(content("확인한 뒤 팩 파일이 바뀜".into()));
    }
    fs::write(staged.dir.join(PACK_JSON), json_bytes)?;
    let mut first_body = true;
    let rows: HashMap<&str, &FileRow> = staged
        .meta
        .files
        .iter()
        .map(|r| (r.path.as_str(), r))
        .collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut buf = vec![0u8; 64 << 10];
    for entry in entries {
        let mut entry = entry?;
        if std::mem::take(&mut first_body) {
            let signed = is_file_named(&entry, PACK_SIG);
            if signed != !sig_bytes.is_empty() {
                return Err(content("확인한 뒤 팩 파일이 바뀜".into()));
            }
            if signed {
                if read_entry(&mut entry, PACK_SIG, MAX_SIG)? != *sig_bytes {
                    return Err(content("확인한 뒤 팩 파일이 바뀜".into()));
                }
                fs::write(staged.dir.join(PACK_SIG), sig_bytes)?;
                continue;
            }
        }
        let path = String::from_utf8(entry.path_bytes().into_owned())
            .map_err(|_| content("UTF-8 이 아닌 항목 이름".into()))?;
        if entry.header().entry_type() != tar::EntryType::Regular {
            return Err(content(format!(
                "링크·폴더 등 일반 파일이 아닌 항목: {path}"
            )));
        }
        let Some(row) = rows.get(path.as_str()) else {
            return Err(content(format!("files 에 없는 항목: {path}")));
        };
        if !seen.insert(path.clone()) {
            return Err(content(format!("같은 항목이 두 번: {path}")));
        }
        if entry.size() != row.bytes {
            return Err(content(format!(
                "크기 다름 {path} ({} ≠ files {})",
                entry.size(),
                row.bytes
            )));
        }
        let target = staged.dir.join(&path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create_new(&target)?;
        let (mut hasher, mut left) = (Sha256::new(), row.bytes);
        while left > 0 {
            let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let n = entry.read(&mut buf[..want])?;
            if n == 0 {
                return Err(content(format!("본문이 짧음: {path}")));
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n])?;
            left -= n as u64;
        }
        if format!("{:x}", hasher.finalize()) != row.sha256 {
            return Err(content(format!("sha256 다름: {path}")));
        }
    }
    if first_body && !sig_bytes.is_empty() {   // 서명이 있었는데 둘째 항목이 아예 없음
        return Err(content("확인한 뒤 팩 파일이 바뀜".into()));
    }
    let mut missing: Vec<String> = rows
        .keys()
        .filter(|p| !seen.contains(**p))
        .map(|p| format!("빠진 파일 {p}"))
        .collect();
    missing.sort();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(content(brief(&missing)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Value {
        json!({"pack_format": 1, "name": "THK", "title": "THK 선정기", "version": "v1", "serial": 7,
            "requires": {"pack_api": 1}, "tools": ["actuator"], "catalogs": {"actuator": "aa"},
            "files": [{"path": "app/tools/actuator.py", "bytes": 3, "sha256": "0".repeat(64)},
                      {"path": "data/tools/actuator/tool.json", "bytes": 2, "sha256": "1".repeat(64)}]})
    }

    fn rejects(mutate: impl FnOnce(&mut Value)) -> PackError {
        let mut v = good();
        mutate(&mut v);
        match parse_meta(&v) {
            Err(e) => e,
            Ok(m) => panic!("거절해야 하는데 받음: {m:?}"),
        }
    }

    #[test]
    fn parse_accepts_the_design_shape() {
        let m = parse_meta(&good()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((m.name.as_str(), m.serial, m.pack_api), ("THK", 7, 1));
        assert_eq!(m.files.len(), 2);
    }

    #[test]
    fn parse_rejects_wrong_shapes_with_reasons() {
        let fmt = |e: PackError| matches!(e, PackError::Format(_));
        assert!(fmt(rejects(|v| v["pack_format"] = json!(2))));
        assert!(fmt(rejects(|v| v["name"] = json!("a/b"))));
        assert!(fmt(rejects(|v| v["name"] = json!("NUL"))));
        assert!(fmt(rejects(|v| v["name"] = json!("com1"))));
        assert!(fmt(rejects(|v| v["serial"] = json!("7"))));
        assert!(fmt(rejects(|v| v["requires"] = json!({}))));
        assert!(fmt(rejects(|v| v["tools"] = json!([]))));
        assert!(fmt(rejects(|v| v["tools"] = json!(["a", "a"]))));
        assert!(fmt(rejects(|v| v["catalogs"] = json!({"other": "aa"}))));
        assert!(fmt(rejects(|v| {
            if let Some(o) = v["files"][0].as_object_mut() {
                o.remove("bytes");
            }
        })));
        assert!(fmt(rejects(|v| v["files"][0]["sha256"] = json!("ABC"))));
        assert!(fmt(rejects(|v| v["signer_key"] = json!(5))));
    }

    #[test]
    fn parse_reads_replaces_and_refuses_odd_ones() {
        assert!(parse_meta(&good()).is_ok_and(|m| m.replaces.is_empty()));
        let m = parse_meta(&{
            let mut v = good();
            v["replaces"] = json!(["NSK", "MISUMI"]);
            v
        })
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(m.replaces, ["NSK", "MISUMI"]);
        let fmt = |e: PackError| matches!(e, PackError::Format(_));
        assert!(fmt(rejects(|v| v["replaces"] = json!("NSK"))));
        assert!(fmt(rejects(|v| v["replaces"] = json!([1]))));
        assert!(fmt(rejects(|v| v["replaces"] = json!(["thk"])))); // 자기 이름(대소문자 무시)
        assert!(fmt(rejects(|v| v["replaces"] = json!(["NSK", "nsk"]))));
        assert!(fmt(rejects(|v| v["replaces"] = json!(["a/b"]))));
        assert!(fmt(rejects(|v| v["replaces"] = json!(["a", "b", "c", "d", "e", "f", "g", "h", "i"]))));
    }

    #[test]
    fn supersedes_needs_the_name_and_every_old_tool_but_not_the_signer() {
        let pack = |name: &str, tools: &[&str], replaces: &[&str]| {
            let mut m = parse_meta(&good()).unwrap_or_else(|e| panic!("{e}"));
            m.name = name.into();
            m.tools = tools.iter().map(|t| t.to_string()).collect();
            m.replaces = replaces.iter().map(|t| t.to_string()).collect();
            m
        };
        let new = pack("PARTS", &["a", "b", "c"], &["THK", "nsk"]);
        let old = pack("THK", &["a", "b"], &[]);
        assert!(supersedes(&new, &old));
        assert!(supersedes(&new, &pack("NSK", &["c"], &[]))); // 이름은 대소문자를 무시한다
        assert!(!supersedes(&new, &pack("MISUMI", &["a"], &[]))); // 목록에 없는 팩
        assert!(!supersedes(&new, &pack("THK", &["a", "z"], &[]))); // 새 팩에 없는 도구 z
        assert!(!supersedes(&old, &new)); // 거꾸로는 아님
    }

    #[test]
    fn parse_rejects_unsafe_paths() {
        for bad in [
            "app/../x.py",
            "app/./x.py",
            "/app/x.py",
            "app//x.py",
            "app/x.py/",
            "C:/x.py",
            "app/C:x.py",
            "app\\x.py",
            "app/x.py.",
            "app/x.py ",
            "app/a:b",
            "tools/x.py",
            "app",
            "app/",
            "data/tools/other/tool.json",
            "data/tools/actuator",
            "data/x.json",
            "data/scene",
            "data/scene/",
            "data/scene/../x.json",
            "data/scene/a:b.json",
            "pack.json",
            // 윈도 장치 이름(확장자·대소문자·첨자 숫자가 붙어도)
            "app/NUL",
            "app/nul.py",
            "app/sub/Con.txt",
            "app/aux",
            "app/PRN.x.y",
            "app/COM1",
            "app/com9.py",
            "app/lpt3",
            "app/CONOUT$",
            "app/conin$.py",
            "app/COM\u{b9}",
        ] {
            let e = rejects(|v| v["files"][0]["path"] = json!(bad));
            assert!(matches!(e, PackError::Path(_)), "{bad}: {e:?}");
        }
        let e = rejects(|v| v["files"][1]["path"] = json!("app/Tools/Actuator.py"));
        assert!(matches!(e, PackError::Path(m) if m.contains("두 번")));
    }

    /// 3D 도식 장면 파일(P2-L2)은 `data/scene/…` 로 팩에 실린다.
    #[test]
    fn parse_accepts_scene_files_under_data_scene() {
        let mut v = good();
        v["files"][1]["path"] = json!("data/scene/tools/actuator/LRU22.2.json");
        let meta = parse_meta(&v).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(meta.files[1].path, "data/scene/tools/actuator/LRU22.2.json");
    }

    #[test]
    fn device_like_but_ordinary_names_are_fine() {
        for ok in [
            "console.py",
            "com10",
            "comx",
            "lpt",
            "nullable.py",
            "app",
            "a.nul",
        ] {
            assert!(!is_device(ok), "{ok}");
        }
    }

    /// 보조(sidecar)가 도구 이름으로 읽는 조각은 자기 tools 안만 받는다(E).
    #[test]
    fn parse_rejects_tool_parts_outside_the_packs_own_tools() {
        let fmt = |e: PackError| matches!(e, PackError::Format(_));
        for part in ["catalog_tools", "input_keys"] {
            assert!(
                parse_meta(&{
                    let mut v = good();
                    v[part] = json!({"actuator": ["THK/ACT"]});
                    v
                })
                .is_ok()
            );
            assert!(
                fmt(rejects(|v| v[part] = json!({"other_pack_tool": ["X/Y"]}))),
                "{part}"
            );
            assert!(fmt(rejects(|v| v[part] = json!(["actuator"]))), "{part}");
        }
        assert!(fmt(rejects(
            |v| v["pdf_manifest"] = json!({"tools": {"x": 1}})
        )));
    }

    #[test]
    fn parse_rejects_limit_overruns() {
        let e = rejects(|v| v["files"][0]["bytes"] = json!(MAX_UNPACKED));
        assert!(matches!(e, PackError::TooLarge(_)), "{e:?}");
        let e = rejects(|v| {
            v["files"] = Value::Array(
                (0..=MAX_FILES)
                    .map(|i| json!({"path": format!("app/f{i}.py"), "bytes": 1, "sha256": "0".repeat(64)}))
                    .collect(),
            );
        });
        assert!(matches!(e, PackError::TooLarge(_)), "{e:?}");
    }

    fn engine(files: &[&str], tools: &[&str]) -> Manifest {
        let rows: Vec<Value> = files
            .iter()
            .map(|p| json!({"path": p, "bytes": 1, "sha256": "0"}))
            .collect();
        let text = json!({"selector": {"commit": "c"}, "tools": tools, "catalogs": {}, "files": rows,
            "pdf_manifest": {"path": "p", "sha256": "0"}, "pack_api": 1});
        Manifest::parse(&text.to_string()).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn conflict_names_the_overlap() {
        let meta = parse_meta(&good()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(conflict(&meta, &engine(&[], &[]), &[]), None);
        let why = conflict(&meta, &engine(&[], &["actuator"]), &[]);
        assert_eq!(why.as_deref(), Some("도구 actuator 는 엔진에 이미 있음"));
        // 엔진의 runtime/app/… 가 팩의 app/… 과 같은 파일(대소문자 무시).
        let why = conflict(&meta, &engine(&["runtime/app/Tools/actuator.py"], &[]), &[]);
        assert_eq!(
            why.as_deref(),
            Some("파일 app/tools/actuator.py 는 엔진 파일과 같음")
        );
        let why = conflict(&meta, &engine(&["data/tools/actuator/tool.json"], &[]), &[]);
        assert!(why.is_some_and(|w| w.contains("엔진 파일")));
        let mut other = meta.clone();
        other.name = "OTHER".into();
        assert!(
            conflict(&meta, &engine(&[], &[]), &[&other]).is_some_and(|w| w.contains("팩 OTHER"))
        );
        other.tools = vec!["x".into()];
        assert!(conflict(&meta, &engine(&[], &[]), &[&other]).is_some_and(|w| w.contains("파일")));
    }

    /// 내 선정기 계산은 MYSEL 팩만 맡는다 — 다른 팩이 먼저 차지하면 진짜 팩이 '이미 있음'으로 거절된다.
    #[test]
    fn regression_only_the_mysel_pack_may_claim_the_mysel_tool() {
        let mut meta = parse_meta(&good()).unwrap_or_else(|e| panic!("{e}"));
        meta.tools = vec!["mysel".into()];
        assert_eq!(conflict(&meta, &engine(&[], &[]), &[]).as_deref(), Some("도구 mysel 는 MYSEL 팩만 쓸 수 있음"));
        meta.name = "MYSEL".into();
        assert_eq!(conflict(&meta, &engine(&[], &[]), &[]), None);
    }

    #[test]
    fn module_key_ignores_extension_and_init() {
        let key = |p: &str| module_key(&engine_path(p));
        let x = Some("mdesign/calc/x".to_string());
        assert_eq!(key("app/mdesign/calc/x.py"), x);
        assert_eq!(key("app/mdesign/calc/x/__init__.py"), x);
        assert_eq!(key("app/mdesign/calc/X.cp312-win_amd64.pyd"), x);
        assert_eq!(key("app/top.py"), Some("top".into()));
        assert_eq!(key("app/__init__.py"), None);
        assert_eq!(key("app/mdesign/calc/x.json"), None); // 모듈이 아닌 파일
        assert_eq!(key("data/tools/t/x.py"), None);
    }

    #[test]
    fn conflict_sees_the_same_module_under_different_paths() {
        let mut one = parse_meta(&good()).unwrap_or_else(|e| panic!("{e}"));
        let mut two = one.clone();
        (one.name, two.name) = ("ONE".into(), "TWO".into());
        two.tools = vec!["other".into()];
        one.files[0].path = "app/mdesign/calc/x.py".into();
        two.files[0].path = "app/mdesign/calc/x/__init__.py".into();
        let why = conflict(&two, &engine(&[], &[]), &[&one]);
        assert!(why.is_some_and(|w| w.contains("팩 ONE 의 모듈 mdesign/calc/x")));
        // 엔진의 모듈과도 겹친다.
        let eng = engine(&["runtime/app/mdesign/calc/x.pyd"], &[]);
        let why = conflict(&two, &eng, &[]);
        assert!(why.is_some_and(|w| w.contains("엔진의 모듈 mdesign/calc/x")));
    }

    #[test]
    fn fingerprint_is_stable_16_hex() {
        let fp = fingerprint(" RWQabc \n");
        assert_eq!(fp, fingerprint("RWQabc"));
        assert_eq!(fp.len(), 16);
    }
}
