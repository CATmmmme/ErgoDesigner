//! 업데이트(폴더 배포) — 배포 zip 판정·풀기·검증, 교체 스크립트 만들기·실행, 백업·이전 판 고르기. 원본: drawbom/core/update.py
//!
//! 설계도 3절 계약: 배포 zip = `ErgoHub/ergo-hub.exe` + `ErgoHub/update.json`(`kind` drawbom-update, `format` 1, `app` DrawBOM(형식 표지 — 허브만 받는다, R0688), `version`,
//! `built`, `commit`, `files[path,size,sha256]` — update.json 자신은 빠진다). **폴더를 통째로 바꾸므로**(설치 폴더 → `.bak_<시각>`,
//! 푼 폴더 → 설치 폴더) 파이썬 판(`_internal/` 있는 폴더)과 이 판(exe 하나)이 서로를 바꿔도 남는 파일이 없다.
//!
//! 교체는 원본과 **같은 PowerShell 스크립트**(`update/updater.ps1`, 원본 `_SCRIPT` 를 한 글자도 안 바꾼 것)를 쓴다 — 이미 다른 PC 에서
//! 돌아 본 방식이고, 파이썬 판이 이 판 zip 을 바꿀 때 쓰는 스크립트와 같아 두 방향의 결과가 같다. 실행 중인 exe 는 스크립트가 앱
//! 종료를 기다린 뒤 폴더 이름을 바꾸므로 윈도의 "실행 중 exe 덮어쓰기 불가" 문제가 없다(원본과 같은 방식 — 다른 점 없음).
//! 새 판의 '정상 시작' 표식·결과 파일은 [`crate::update_mark`] 가 맡는다(이 모듈이 다시 만들지 않는다).
//!
//! 이 판이 원본과 다른 점: 설치 폴더 조건에 `_internal` 폴더가 없다([`install_info`]) · 개발 실행 판별은 부르는 쪽이 `dev` 로 준다
//! (파이썬의 `sys.frozen` 대신) · zip 안 `_internal/drawbom/changelog.json` 이 없으므로 새 판 변경 내역은 비어 있다.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use chrono::NaiveDateTime;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::appinfo::{self, AppProfile};
use crate::update_mark::MARK_WAIT_SEC;

pub const KIND: &str = "drawbom-update";
pub const FORMAT: i64 = 1;
pub const MANIFEST: &str = "update.json";
/// 교체 스크립트가 새 exe 를 띄울 때 지우는 환경 변수 이름(재업데이트 방지, 원본 `SMOKE_ENV`)
pub const SMOKE_ENV: &str = "ERGOHUB_SMOKE_UPDATE_ZIP";
pub const BAK_MARK: &str = ".bak_";
/// 되돌리기 모드에서 지금 판 폴더를 비켜 두는 이름(백업 목록에 들지 않게 `.bak_` 와 다르게)
pub const ROLLBACK_MARK: &str = ".rollback_";
/// 이 판부터 새 판이 '정상 시작' 표식을 남긴다 — 더 옛 판으로 가는 업데이트는 표식을 기다리지 않는다
pub const MARK_SINCE: &str = "1.26.0";
/// 직전 판 + 그 전 판
pub const KEEP_BACKUPS: i64 = 2;
/// 시연판 표식(설치 폴더) — `paths::PORTABLE_MARK` 와 같다
const PORTABLE_MARK: &str = crate::paths::PORTABLE_MARK;

const SCRIPT_TEMPLATE: &str = include_str!("update/updater.ps1");

// ════════════════════════════════════════════════════════════════════════
//  버전
// ════════════════════════════════════════════════════════════════════════

/// "0.1.10" → [0, 1, 10, 0]. 숫자.숫자… (최대 네 조각)이 아니면 None. 원본 `parse_version`.
pub fn parse_version(v: &str) -> Option<[u64; 4]> {
    let v = v.trim();
    let parts: Vec<&str> = v.split('.').collect();
    if parts.is_empty() || parts.len() > 4 || parts.iter().any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let mut out = [0u64; 4];
    for (i, p) in parts.iter().enumerate() {
        out[i] = p.parse().ok()?;
    }
    Some(out)
}

/// "new"(새 판이 높다)·"same"·"older". 해석 못 하면 None. 원본 `compare_versions`.
pub fn compare_versions(new: &str, cur: &str) -> Option<&'static str> {
    let (a, b) = (parse_version(new)?, parse_version(cur)?);
    Some(if a > b { "new" } else if a == b { "same" } else { "older" })
}

/// 그 판이 '정상 시작' 표식을 남기는 판(`MARK_SINCE` 이상)인가. 해석 못 하면 거짓. 원본 `writes_start_mark`.
pub fn writes_start_mark(version: &str) -> bool {
    matches!(compare_versions(version, MARK_SINCE), Some("new" | "same"))
}

// ════════════════════════════════════════════════════════════════════════
//  zip 판정
// ════════════════════════════════════════════════════════════════════════

/// zip 항목 이름 → `<top>/` 아래 상대 경로(/ 구분). 위험하거나 밖이면 None. 원본 `safe_rel`.
/// 거부: 절대경로(/·\ 로 시작), 드라이브(`C:`), NUL, `..`·`.`·빈 조각, 최상위가 `top` 이 아님.
pub fn safe_rel(name: &str, top: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let n = name.replace('\\', "/");
    if n.starts_with('/') || n.contains(':') || n.contains('\0') {
        return None;
    }
    let parts: Vec<&str> = n.trim_end_matches('/').split('/').collect();
    if parts.len() < 2 || parts[0] != top {
        return None;
    }
    let rest = &parts[1..];
    if rest.iter().any(|p| matches!(*p, "" | "." | "..")) {
        return None;
    }
    Some(rest.join("/"))
}

/// 업데이트 zip 판정 결과(원본 `inspect_zip` 의 dict — 키 이름 그대로)
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Inspect {
    /// 거짓이면 업데이트 zip 이 아니다 — 다른 처리기(설정 가져오기 등)에게 넘긴다
    pub is_update: bool,
    /// 적용할 수 있는가(is_update 이고 오류 없음)
    pub ok: bool,
    pub error: String,
    pub path: String,
    pub version: String,
    pub current: String,
    /// "new" | "same" | "older"
    pub compare: Option<String>,
    pub files: usize,
    /// 풀린 크기 합
    pub size: u64,
    pub built: String,
    pub commit: String,
    pub manifest: Option<Value>,
    /// update.json 의 app
    pub app: String,
    /// 다른 프로그램의 업데이트면 그 이름(아니면 "")
    pub other_app: String,
    /// 시연판 zip
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub demo: bool,
}

/// 배포 zip 모양 이름(`<pack>-<판>.zip` — 구분은 `-`·`_`·공백)인가. `pack` 은 프로그램의 배포 이름(`AppProfile::pack`, 허브 `ErgoHub`·통합 앱 `ErgoDesigner`).
/// 옛 이름(`DrawBOM-…`)은 DrawBOM 의 것이라 이 프로그램이 업데이트 후보로도, 손상 판정으로도 다루지 않는다(R0688) — 다른 프로그램의 pack 도 같다.
fn looks_like_release_name(p: &Path, pack: &str) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let pre = pack.to_lowercase();
    n.ends_with(".zip") && n.len() > 4 + pre.len() && n.starts_with(&pre) && matches!(n.as_bytes()[pre.len()], b'-' | b'_' | b' ')
}

/// 파이썬 `str(v or "")` — 문자열·0 아닌 숫자만 글자로
fn py_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64().is_some_and(|f| f != 0.0) => n.to_string(),
        Some(Value::Bool(true)) => "True".to_string(),
        _ => String::new(),
    }
}

/// 다른 프로그램이 업데이트 zip 일 때 안내 문구(원본 `other_app_text`)
pub fn other_app_text(other: &str, me: &str) -> String {
    format!(
        "다른 프로그램({})의 업데이트 zip 입니다 — 이 프로그램({})에는 설치하지 않습니다.\n{} 창에 끌어놓으세요.",
        appinfo::display_name(Some(other)),
        appinfo::display_name(Some(me)),
        appinfo::display_name(Some(other))
    )
}

/// zip 이름 목록이 시연판(`<폴더>/portable.json` + `<폴더>/<프로그램>.exe`)이면 그 폴더 이름, 아니면 "". 원본 `demo_top`.
pub fn demo_top(names: &[String], exe: &str) -> String {
    let set: HashSet<&str> = names.iter().map(String::as_str).collect();
    for n in names {
        let parts: Vec<&str> = n.split('/').collect();
        if parts.len() == 2 && parts[1] == PORTABLE_MARK && set.contains(format!("{}/{}", parts[0], exe).as_str()) {
            return parts[0].to_string();
        }
    }
    String::new()
}

type Archive = zip::ZipArchive<fs::File>;

/// 항목 이름 그대로(지키지 않은 `..`·절대 경로도 그대로 — 판정은 [`safe_rel`] 이 한다). UTF-8 이 아니면 깨진 글자로.
fn entry_name<R: Read>(f: &zip::read::ZipFile<'_, R>) -> String {
    f.name().map(|c| c.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(f.name_raw()).into_owned())
}

fn read_entry(z: &mut Archive, name: &str) -> Option<Vec<u8>> {
    let mut f = z.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn read_manifest(z: &mut Archive, name: &str) -> Result<Value, String> {
    let raw = read_entry(z, name).ok_or_else(|| "항목을 읽지 못했습니다".to_string())?;
    let text = String::from_utf8(raw).map_err(|e| e.to_string())?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())
}

/// 다른 프로그램의 배포 zip 이면 그 내부 이름 — `<pack>/update.json` 의 kind·app 이 맞을 때(update.json 없이 `<pack>/<exe>` 만 있는
/// zip 도 그 프로그램 것으로 본다). 아니면 "". 원본 `_other_app_zip`.
fn other_app_zip(z: &mut Archive, names: &HashSet<String>, me: &str) -> String {
    for p in [appinfo::drawbom(), appinfo::filer()] {
        let name = p.name.clone();
        if name == me {
            continue;
        }
        let mn = format!("{}/{MANIFEST}", p.pack);
        if names.contains(&mn) {
            let Ok(man) = read_manifest(z, &mn) else { continue };
            if man.get("kind").and_then(Value::as_str) == Some(KIND) && man.get("app").and_then(Value::as_str) == Some(name.as_str()) {
                return name;
            }
        } else if names.contains(&format!("{}/{}", p.pack, p.exe_name())) {
            return name;
        }
    }
    String::new()
}

/// 업데이트 zip 인지 보고 돌려준다(오류는 값으로). `app` = 지금 프로그램(zip 최상위 폴더 `pack`·exe 이름·update.json 의 app `name`),
/// `current` = 지금 판. 원본 `inspect_zip`.
pub fn inspect_zip(path: &Path, current: &str, app: &AppProfile) -> Inspect {
    inspect_zip_with(path, current, app, &app.exe_name())
}

/// [`inspect_zip`] 와 같은 검사에서 '꼭 들어 있어야 하는 파일'(`required`, zip 최상위 폴더 아래 경로)만 부르는 쪽이 정한다 — 실행 파일이 없는 배포물(에르고캐드플러그인 `ErgoCadPlugin`, 필수 `Install-TT.ps1`)이 같은 update.json 검사(크기·sha256·위험한 경로)를 쓰게 한다.
pub fn inspect_zip_with(path: &Path, current: &str, app: &AppProfile, required: &str) -> Inspect {
    let me = app.name.as_str();
    let top = app.pack.as_str();
    let exe = required.to_string();
    let mut out = Inspect {
        is_update: false, ok: false, error: String::new(), path: path.display().to_string(), version: String::new(),
        current: current.to_string(), compare: None, files: 0, size: 0, built: String::new(), commit: String::new(),
        manifest: None, app: String::new(), other_app: String::new(), demo: false,
    };
    fn bad(mut out: Inspect, msg: String) -> Inspect {
        out.is_update = true;
        out.error = msg;
        out
    }
    let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip || !path.is_file() {
        return out;
    }
    let opened = fs::File::open(path).map_err(|e| e.to_string()).and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()));
    let mut z = match opened {
        Ok(z) => z,
        Err(e) => {
            return if looks_like_release_name(path, top) { bad(out, format!("zip 을 열 수 없습니다(손상되었거나 zip 이 아님): {e}")) } else { out };
        }
    };
    // 항목 목록(이름·폴더 여부·풀린 크기) — 압축을 풀지 않고 목록만 읽는다
    let mut infos: Vec<(String, bool, u64)> = Vec::new();
    for i in 0..z.len() {
        match z.by_index_raw(i) {
            Ok(f) => infos.push((entry_name(&f), f.is_dir(), f.size())),
            Err(e) => {
                return if looks_like_release_name(path, top) { bad(out, format!("zip 목록을 읽을 수 없습니다: {e}")) } else { out };
            }
        }
    }
    let names_vec: Vec<String> = infos.iter().map(|i| i.0.clone()).collect();
    let names: HashSet<String> = names_vec.iter().cloned().collect();
    let demo = demo_top(&names_vec, &exe);
    if !demo.is_empty() {
        // 시연판 zip(0.8.0) — 업데이트가 아님
        out.is_update = true;
        out.demo = true;
        out.error = format!(
            "시연판(압축만 풀면 쓰는 판) zip 은 업데이트가 아닙니다 — 따로 풀어서 {demo}\\{exe} 로 실행하세요. 설치된 {}은 바꾸지 않았습니다.",
            app.label()
        );
        return out;
    }
    let man_name = format!("{top}/{MANIFEST}");
    if !names.contains(&man_name) {
        let other = other_app_zip(&mut z, &names, me);
        if !other.is_empty() {
            out.is_update = true;
            out.error = other_app_text(&other, me);
            out.app = other.clone();
            out.other_app = other;
            return out;
        }
        if names.contains(&format!("{top}/{exe}")) {
            return bad(out, "업데이트 정보(update.json)가 없는 배포 zip 입니다 — 이 zip 으로는 끌어놓기 업데이트를 할 수 없습니다. 폴더를 직접 바꾸거나 새 배포 zip 을 받으세요.".to_string());
        }
        return out; // 설정 zip 등 — 다른 처리기에게
    }
    let man = match read_manifest(&mut z, &man_name) {
        Ok(m) => m,
        Err(e) => return bad(out, format!("update.json 을 읽을 수 없습니다: {e}")),
    };
    if man.get("kind").and_then(Value::as_str) != Some(KIND) {
        return out; // 다른 종류 — 다른 처리기에게
    }
    if man.get("app").and_then(Value::as_str) != Some(me) {
        // 최상위 폴더는 내 이름인데 app 이 다른 프로그램
        let other = py_str(man.get("app"));
        if appinfo::by_name(&other).is_some() {
            out.is_update = true;
            out.error = other_app_text(&other, me);
            out.app = other.clone();
            out.other_app = other;
        }
        return out;
    }
    out.is_update = true;
    out.app = me.to_string();
    out.version = py_str(man.get("version"));
    out.built = py_str(man.get("built"));
    out.commit = py_str(man.get("commit"));
    out.manifest = Some(man.clone());
    match man.get("format") {
        None => {}
        Some(Value::Number(n)) if n.is_i64() && n.as_i64().is_some_and(|f| f <= FORMAT) => {}
        Some(f) => return bad(out, format!("이 프로그램이 모르는 업데이트 형식입니다(format={f}).")),
    }
    let Some(cmp) = compare_versions(&out.version, current) else {
        let (v, c) = (out.version.clone(), current.to_string());
        return bad(out, format!("버전을 해석할 수 없습니다: 새 '{v}' / 현재 '{c}'"));
    };
    out.compare = Some(cmp.to_string());
    // 항목 이름 검사(zip slip)
    let mut in_zip: HashMap<String, u64> = HashMap::new();
    let mut lower: HashSet<String> = HashSet::new();
    for (name, is_dir, size) in &infos {
        let Some(rel) = safe_rel(name, top) else {
            if name.replace('\\', "/").trim_end_matches('/') == top && *is_dir {
                continue;
            }
            return bad(out, format!("위험하거나 {top}/ 밖에 있는 항목이 있습니다: {name:?}"));
        };
        if *is_dir || rel == MANIFEST {
            continue;
        }
        if !lower.insert(rel.to_lowercase()) {
            return bad(out, format!("같은 이름의 항목이 두 번 있습니다: {rel}"));
        }
        in_zip.insert(rel, *size);
    }
    let files = match man.get("files").and_then(Value::as_array) {
        Some(f) if !f.is_empty() => f,
        _ => return bad(out, "update.json 에 파일 목록이 없습니다.".to_string()),
    };
    let mut listed: HashMap<String, u64> = HashMap::new();
    for f in files {
        let Some(obj) = f.as_object() else { return bad(out, "update.json 파일 목록 형식이 틀립니다.".to_string()) };
        let raw_path = obj.get("path").and_then(Value::as_str).unwrap_or("");
        let Some(rel) = safe_rel(&format!("{top}/{raw_path}"), top).filter(|r| r != MANIFEST) else {
            return bad(out, format!("update.json 에 위험한 경로가 있습니다: {:?}", obj.get("path").unwrap_or(&Value::Null)));
        };
        let sha = py_str(obj.get("sha256"));
        let size = obj.get("size").and_then(Value::as_u64);
        let sha_ok = sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit());
        let Some(size) = size.filter(|_| sha_ok) else {
            return bad(out, format!("update.json 의 크기·sha256 이 틀립니다: {rel}"));
        };
        listed.insert(rel, size);
    }
    let l: BTreeSet<&String> = listed.keys().collect();
    let z_: BTreeSet<&String> = in_zip.keys().collect();
    let missing: Vec<&&String> = l.difference(&z_).collect();
    let extra: Vec<&&String> = z_.difference(&l).collect();
    if let Some(m) = missing.first() {
        return bad(out, format!("update.json 에 있는데 zip 에 없는 파일 {}개(예: {m})", missing.len()));
    }
    if let Some(x) = extra.first() {
        return bad(out, format!("zip 에 있는데 update.json 에 없는 파일 {}개(예: {x})", extra.len()));
    }
    if !listed.contains_key(&exe) {
        return bad(out, format!("{exe} 가 zip 에 없습니다."));
    }
    for (rel, size) in &listed {
        if in_zip[rel] != *size {
            return bad(out, format!("크기가 update.json 과 다릅니다: {rel}"));
        }
    }
    out.files = listed.len();
    out.size = listed.values().sum();
    out.ok = true;
    out
}

// ════════════════════════════════════════════════════════════════════════
//  설치 폴더
// ════════════════════════════════════════════════════════════════════════

/// 폴더에 파일을 만들고 지울 수 있으면 "", 아니면 오류 문구(원본 `_can_write_dir`)
pub fn can_write_dir(d: &Path) -> String {
    let name = format!(".drawbom_wtest_{}_{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos()));
    let p = d.join(name);
    match fs::OpenOptions::new().write(true).create_new(true).open(&p) {
        Ok(f) => {
            drop(f);
            match fs::remove_file(&p) {
                Ok(()) => String::new(),
                Err(e) => e.to_string(),
            }
        }
        Err(e) => e.to_string(),
    }
}

/// 시연판 거절 문구(원본 `PORTABLE_REFUSE`)
pub fn portable_refuse() -> String {
    format!(
        "시연판(압축만 풀면 쓰는 판)은 업데이트·이전 판으로 되돌리기를 하지 않습니다 — 설치 폴더 안 {} 에 개인 설정·할 일이 있어 폴더를 바꾸면 잃을 수 있습니다. 새 판은 새 폴더에 따로 풀어 쓰세요.",
        crate::paths::PORTABLE_DATA
    )
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct InstallInfo {
    pub ok: bool,
    pub reason: String,
    pub install_dir: String,
    pub exe: String,
    pub dev: bool,
}

/// `\\?\` 접두를 뗀 절대 경로(PowerShell 스크립트에 넣는 경로 — 파이썬 `Path.resolve()` 와 같은 모양). 없는 경로는 그대로.
pub fn resolve_path(p: &Path) -> PathBuf {
    let c = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => c,
    }
}

/// 실행 중인 프로그램 폴더를 업데이트할 수 있는가. 원본 `install_info`.
/// 조건: 개발 실행이 아님(`dev`), 시연판이 아님(`portable` — 설치 폴더 안 `ErgoHub_data` 보호), exe 이름 `<프로그램>.exe`,
/// 설치 폴더와 그 부모 폴더에 쓸 수 있음(이름 바꾸기·백업 자리). 관리자 권한은 요구하지 않는다.
/// **원본과 다른 점**: 옆에 `_internal` 폴더가 있어야 한다는 조건이 없다(이 판은 exe 하나 — 폴더 모양이 다르다).
pub fn install_info(exe_path: &Path, dev: bool, portable: bool, app: &AppProfile, can_write: &dyn Fn(&Path) -> String) -> InstallInfo {
    let mut out = InstallInfo { ok: false, reason: String::new(), install_dir: String::new(), exe: String::new(), dev };
    let exe_name = app.exe_name();
    if dev {
        out.reason = format!("개발 실행(cargo run)에서는 업데이트하지 않습니다 — 배포된 {exe_name} 에서 하세요.");
        return out;
    }
    if portable {
        out.reason = portable_refuse();
        return out;
    }
    let exe = resolve_path(exe_path);
    let Some(d) = exe.parent().map(Path::to_path_buf) else {
        out.reason = format!("실행 파일 자리를 알 수 없습니다: {}", exe.display());
        return out;
    };
    out.exe = exe.display().to_string();
    out.install_dir = d.display().to_string();
    if !exe.file_name().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&exe_name)) {
        out.reason = format!("배포된 {exe_name} 로 실행한 경우만 업데이트할 수 있습니다: {}", exe.display());
        return out;
    }
    let Some(parent) = d.parent().filter(|p| !p.as_os_str().is_empty()) else {
        out.reason = format!("드라이브 맨 위 폴더에서는 업데이트할 수 없습니다: {}", d.display());
        return out;
    };
    for (what, target) in [("설치 폴더", d.as_path()), ("설치 폴더의 상위 폴더", parent)] {
        let err = can_write(target);
        if !err.is_empty() {
            out.reason = format!(
                "{what}에 쓸 권한이 없어 업데이트할 수 없습니다: {}\n관리자 권한이 필요한 곳(Program Files 등)이면, 새 zip 을 쓰기 가능한 폴더(예: 문서·바탕화면)에 풀어 쓰세요.",
                target.display()
            );
            return out;
        }
    }
    out.ok = true;
    out
}

// ════════════════════════════════════════════════════════════════════════
//  풀기·검증
// ════════════════════════════════════════════════════════════════════════

/// 풀기 실패(취소 포함) — 문구 그대로 화면에 보인다
#[derive(Debug, Clone, PartialEq)]
pub struct StageError(pub String);

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for StageError {}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Staged {
    pub staged_dir: String,
    pub stage_root: String,
    pub version: String,
    pub files: usize,
    pub size: u64,
}

/// 파이썬 `datetime.strftime("%Y%m%d-%H%M%S")`
pub fn stamp(now: Option<NaiveDateTime>) -> String {
    now.unwrap_or_else(|| chrono::Local::now().naive_local()).format("%Y%m%d-%H%M%S").to_string()
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// rel(`a/b/c`)이 `dest` 밖으로 나가지 않는지 — 모든 조각이 보통 이름이어야 한다
fn contained(dest: &Path, rel: &str) -> Option<PathBuf> {
    let mut t = dest.to_path_buf();
    for part in rel.split('/') {
        if !matches!(Path::new(part).components().next(), Some(Component::Normal(_))) || Path::new(part).components().count() != 1 {
            return None;
        }
        t.push(part);
    }
    Some(t)
}

/// 풀기 환경 — 풀 자리·지금 프로그램·지금 판·시각(시험은 시각을 정해 준다)
pub struct StageEnv<'a> {
    pub root: &'a Path,
    pub app: &'a AppProfile,
    pub current: &'a str,
    pub now: Option<NaiveDateTime>,
}

/// zip 을 `root/<버전>_<시각>/<프로그램>` 에 풀며 sha256·크기를 전부 검증한다. 실패하면 푼 것을 지운다(취소는 `cancel()` 이
/// 참일 때). 다른 풀기 흔적(이전 실패·중단)은 먼저 지운다. 원본 `stage`.
pub fn stage(
    path: &Path,
    info: Option<Inspect>,
    env: &StageEnv,
    progress: &mut dyn FnMut(f64, &str),
    cancel: &dyn Fn() -> bool,
) -> Result<Staged, StageError> {
    let StageEnv { root, app, current, now } = *env;
    let info = info.unwrap_or_else(|| inspect_zip(path, current, app));
    if !info.ok {
        return Err(StageError(if info.error.is_empty() { "업데이트 zip 이 아닙니다.".to_string() } else { info.error }));
    }
    fs::create_dir_all(root).map_err(|e| StageError(format!("풀기 자리를 만들지 못했습니다: {e}")))?;
    if let Ok(rd) = fs::read_dir(root) {
        for old in rd.flatten() {
            if old.path().is_dir() {
                let _ = fs::remove_dir_all(old.path());
            }
        }
    }
    let stage_root = root.join(format!("{}_{}", info.version, stamp(now)));
    let top = app.pack.as_str();
    let dest = stage_root.join(top);
    let man = info.manifest.clone().unwrap_or(Value::Null);
    let mut listed: Vec<(String, u64, String)> = Vec::new();
    for f in man["files"].as_array().into_iter().flatten() {
        let raw = f["path"].as_str().unwrap_or("");
        // 위험한 경로는 건너뛰지 않고 막는다(원본은 풀 때 포함 검사로 StageError)
        let Some(rel) = safe_rel(&format!("{top}/{raw}"), top) else { return Err(StageError(format!("위험한 경로: {raw}"))) };
        listed.push((rel, f["size"].as_u64().unwrap_or(0), f["sha256"].as_str().unwrap_or("").to_lowercase()));
    }
    listed.sort();
    let total = info.size.max(1) as f64;
    let mut done = 0u64;
    let result: Result<(), StageError> = (|| {
        fs::create_dir_all(&dest).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
        let f = fs::File::open(path).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
        // 항목 이름을 safe_rel 로 바꾼 이름 → 실제 항목 이름(역슬래시 이름도 찾는다)
        let mut actual: HashMap<String, String> = HashMap::new();
        for i in 0..z.len() {
            if let Ok(f) = z.by_index_raw(i) {
                let name = entry_name(&f);
                if let Some(rel) = safe_rel(&name, top) {
                    actual.insert(rel, name);
                }
            }
        }
        let count = listed.len();
        for (i, (rel, size, sha)) in listed.iter().enumerate() {
            if cancel() {
                return Err(StageError("취소했습니다.".to_string()));
            }
            let target = contained(&dest, rel).ok_or_else(|| StageError(format!("위험한 경로: {rel}")))?;
            if let Some(p) = target.parent() {
                fs::create_dir_all(p).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
                // 이미 있는 바로가기(심볼릭 링크)로 새어 나가지 않는지 — 실제 위치로 한 번 더
                let (cp, cd) = (fs::canonicalize(p), fs::canonicalize(&dest));
                if let (Ok(cp), Ok(cd)) = (cp, cd) {
                    if !cp.starts_with(&cd) {
                        return Err(StageError(format!("위험한 경로: {rel}")));
                    }
                }
            }
            let name = actual.get(rel).cloned().ok_or_else(|| StageError(format!("풀기 실패: zip 에 {rel} 이 없습니다")))?;
            let mut src = z.by_name(&name).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
            let mut dst = fs::File::create(&target).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
            let (mut h, mut n) = (Sha256::new(), 0u64);
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let k = src.read(&mut buf).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
                if k == 0 {
                    break;
                }
                h.update(&buf[..k]);
                dst.write_all(&buf[..k]).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
                n += k as u64;
            }
            if n != *size || hex(&h.finalize()) != *sha {
                return Err(StageError(format!("검증 실패(sha256·크기 불일치): {rel}")));
            }
            done += n;
            if i % 8 == 0 || i == count - 1 {
                progress(done as f64 / total, &format!("풀고 검증 {}/{}", i + 1, count));
            }
        }
        let manifest_bytes = read_entry(&mut z, &format!("{top}/{MANIFEST}")).ok_or_else(|| StageError("풀기 실패: update.json 을 읽지 못했습니다".to_string()))?;
        fs::write(dest.join(MANIFEST), manifest_bytes).map_err(|e| StageError(format!("풀기 실패: {e}")))?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&stage_root);
        return Err(e);
    }
    Ok(Staged {
        staged_dir: dest.display().to_string(),
        stage_root: stage_root.display().to_string(),
        version: info.version,
        files: listed.len(),
        size: info.size,
    })
}

// ════════════════════════════════════════════════════════════════════════
//  교체 스크립트
// ════════════════════════════════════════════════════════════════════════

/// PowerShell 작은따옴표 문자열(원본 `_ps`)
pub fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// 교체 스크립트 값(원본 `write_updater_script` 의 인수 — 이름·기본값 그대로)
#[derive(Debug, Clone)]
pub struct ScriptOpts {
    pub pid: u32,
    pub relaunch_exe: PathBuf,
    pub from_version: String,
    pub to_version: String,
    pub expected_files: Option<usize>,
    pub log_file: PathBuf,
    pub result_file: PathBuf,
    pub started_file: PathBuf,
    pub wait_seconds: i64,
    pub others_seconds: i64,
    pub rename_retries: i64,
    pub check_seconds: i64,
    pub mark_seconds: Option<i64>,
    pub keep_backups: i64,
    pub script_dir: Option<PathBuf>,
    pub now: Option<NaiveDateTime>,
    /// 풀기 자리(푼 폴더의 위 폴더를 지울지 판단 — 원본 `update_root()`)
    pub update_root: PathBuf,
}

impl ScriptOpts {
    /// 기본값은 원본과 같다(`wait_seconds` 60·`others_seconds` 30·`rename_retries` 20·`check_seconds` 5·`keep_backups` 2)
    pub fn new(update_root: &Path, pid: u32, relaunch_exe: &Path, from_version: &str, to_version: &str) -> Self {
        ScriptOpts {
            pid, relaunch_exe: relaunch_exe.to_path_buf(), from_version: from_version.to_string(), to_version: to_version.to_string(),
            expected_files: None,
            log_file: update_root.join(crate::update_mark::LOG_NAME),
            result_file: update_root.join(crate::update_mark::RESULT_NAME),
            started_file: update_root.join(crate::update_mark::STARTED_NAME),
            wait_seconds: 60, others_seconds: 30, rename_retries: 20, check_seconds: 5, mark_seconds: None, keep_backups: KEEP_BACKUPS,
            script_dir: None, now: None, update_root: update_root.to_path_buf(),
        }
    }
}

fn count_files(d: &Path) -> usize {
    let Ok(rd) = fs::read_dir(d) else { return 0 };
    rd.flatten().map(|e| if e.path().is_dir() { count_files(&e.path()) } else { 1 }).sum()
}

/// 스크립트 본문(BOM·CRLF 만 빼고 파일에 쓰는 글 그대로) — 시험·파일 쓰기가 같이 쓴다
pub fn script_text(staged_dir: &Path, install_dir: &Path, mode: &str, o: &ScriptOpts) -> Result<String, String> {
    if mode != "update" && mode != "rollback" {
        return Err(format!("mode: {mode:?}"));
    }
    let staged = resolve_path(staged_dir);
    let install = resolve_path(install_dir);
    let exe = if o.relaunch_exe.is_absolute() { o.relaunch_exe.clone() } else { install.join(&o.relaunch_exe) };
    let expected = o.expected_files.unwrap_or_else(|| count_files(&staged));
    let stamp = stamp(o.now);
    let mut mark_seconds = o.mark_seconds.unwrap_or(if writes_start_mark(&o.to_version) { MARK_WAIT_SEC as i64 } else { 0 });
    let rollback = mode == "rollback";
    let (bak, failed, stage_root): (String, String, String);
    if rollback {
        mark_seconds = 0; // 옛 판은 표식을 남기지 않을 수 있다 — 예전 확인
        bak = format!("{}{ROLLBACK_MARK}{stamp}", install.display());
        failed = staged.display().to_string();
        stage_root = String::new();
    } else {
        let urt = resolve_path(&o.update_root);
        bak = format!("{}{BAK_MARK}{stamp}", install.display());
        failed = format!("{}.failed_{stamp}", install.display());
        stage_root = match staged.parent() {
            Some(p) if p != urt && staged.ancestors().skip(1).any(|a| a == urt) => p.display().to_string(),
            _ => String::new(),
        };
    }
    let vals: Vec<(&str, String)> = vec![
        ("__MODE__", ps_quote(mode)),
        ("__PID__", o.pid.to_string()),
        ("__INSTALL__", ps_quote(&install.display().to_string())),
        ("__STAGED__", ps_quote(&staged.display().to_string())),
        ("__STAGE_ROOT__", ps_quote(&stage_root)),
        ("__EXE__", ps_quote(&exe.display().to_string())),
        ("__FROM__", ps_quote(&o.from_version)),
        ("__TO__", ps_quote(&o.to_version)),
        ("__STAMP__", ps_quote(&stamp)),
        ("__LOG__", ps_quote(&o.log_file.display().to_string())),
        ("__RESULT__", ps_quote(&o.result_file.display().to_string())),
        ("__MARKFILE__", ps_quote(&o.started_file.display().to_string())),
        ("__WAIT__", o.wait_seconds.to_string()),
        ("__OTHERS__", o.others_seconds.max(0).to_string()),
        ("__RETRIES__", o.rename_retries.max(1).to_string()),
        ("__CHECK__", o.check_seconds.max(0).to_string()),
        ("__MARKSEC__", mark_seconds.max(0).to_string()),
        ("__EXPECTED__", expected.to_string()),
        ("__KEEPBAK__", o.keep_backups.max(1).to_string()),
        ("__BAK__", ps_quote(&bak)),
        ("__FAILED__", ps_quote(&failed)),
        ("__SMOKE_ENV__", SMOKE_ENV.to_string()),
    ];
    let mut text = SCRIPT_TEMPLATE.to_string();
    for (k, v) in vals {
        text = text.replace(k, &v);
    }
    Ok(text)
}

/// 교체 PowerShell 스크립트를 `%TEMP%`(또는 `script_dir`)에 UTF-8 BOM·CRLF 로 쓰고 경로를 돌려준다. 원본 `write_updater_script`.
///
/// 순서: (1) pid 종료 대기(최대 `wait_seconds`, 넘으면 아무것도 안 바꾸고 끝), 이어 설치 폴더 exe 로 도는 다른 프로세스가 끝나길 최대
/// `others_seconds` 대기(강제로 끝내지 않음) (2) 설치 폴더를 `<설치 폴더>.bak_<시각>` 으로 이름 바꾸기(실패하면 아무것도 안 바꾸고 기존 exe
/// 다시 실행) (3) 푼 폴더를 설치 폴더로 이동(같은 드라이브) 또는 복사, 실행 파일·파일 수 확인 (4) 성공 결과를 먼저 기록하고 새 exe 실행 —
/// `mark_seconds` > 0 이면 그 안에 같은 stamp 의 '정상 시작' 표식이 없으면 실패(새 판·설치 폴더 프로세스를 끝냄), 0 이면 `check_seconds` 안에
/// 0 아닌 코드로 끝나면 실패 (3·4 실패: 새 폴더를 치우고 `.bak` 를 되돌리고 기존 exe 실행) (5) 성공: 풀기 폴더 지움, 백업은 최신
/// `keep_backups`(기본 2)개만 남김.
pub fn write_updater_script(staged_dir: &Path, install_dir: &Path, mode: &str, o: &ScriptOpts) -> io::Result<PathBuf> {
    let text = script_text(staged_dir, install_dir, mode, o).map_err(io::Error::other)?;
    let d = o.script_dir.clone().unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&d)?;
    let out = d.join(format!("drawbom_{}_{}_{}.ps1", if mode == "rollback" { "rollback" } else { "update" }, stamp(o.now), std::process::id()));
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.replace('\n', "\r\n").as_bytes());
    fs::write(&out, bytes)?;
    Ok(out)
}

/// [이전 판으로] — 같은 교체 스크립트를 '되돌리기 모드'로: `backup_dir`(`.bak_`)을 설치 폴더로. 원본 `write_rollback_script`.
pub fn write_rollback_script(backup_dir: &Path, install_dir: &Path, o: &ScriptOpts) -> io::Result<PathBuf> {
    write_updater_script(backup_dir, install_dir, "rollback", o)
}

/// 윈도 PowerShell 5.1 자리(원본 `powershell_exe`)
pub fn powershell_exe() -> String {
    let root = std::env::var("SystemRoot").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| r"C:\Windows".to_string());
    let p = Path::new(&root).join("System32").join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    if p.is_file() { p.display().to_string() } else { "powershell.exe".to_string() }
}

/// 실행 명령(원본 `updater_command`) — `ps` 는 시험에서 리눅스 pwsh 로 바꿔 끼운다
pub fn updater_command(ps: &str, script: &Path) -> Vec<String> {
    let mut v = vec![ps.to_string()];
    v.extend(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass"].map(String::from));
    // 창 모양 옵션은 윈도 PowerShell 에만 있다(리눅스 pwsh 는 거절 — 리눅스 시험용으로 갈랐다)
    #[cfg(windows)]
    v.extend(["-WindowStyle", "Hidden"].map(String::from));
    v.push("-File".to_string());
    v.push(script.display().to_string());
    v
}

/// 스크립트를 창 없이 분리 프로세스로 실행(작업 폴더 `%TEMP%` — 설치 폴더를 잡지 않게). `wait` 면 끝날 때까지 기다려 종료코드를 준다
/// (시험용). 아니면 바로 돌려준다. 원본 `launch_updater`.
pub fn launch_updater(ps: &str, script: &Path, wait: bool) -> io::Result<Option<i32>> {
    use std::process::{Command, Stdio};
    let cmd = updater_command(ps, script);
    let mk = || {
        let mut c = Command::new(&cmd[0]);
        c.args(&cmd[1..]).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        let flags = CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP;
        if wait {
            return mk().creation_flags(flags).status().map(|s| s.code());
        }
        // 작업 묶음(job)에서 떼어 앱이 끝나도 스크립트가 살게 — 못 떼면(권한) 떼지 않고 다시
        match mk().creation_flags(flags | CREATE_BREAKAWAY_FROM_JOB).spawn() {
            Ok(_) => Ok(None),
            Err(_) => mk().creation_flags(flags).spawn().map(|_| None),
        }
    }
    #[cfg(not(windows))]
    {
        if wait {
            return mk().status().map(|s| s.code());
        }
        mk().spawn().map(|_| None)
    }
}

// ════════════════════════════════════════════════════════════════════════
//  [이전 판으로] — 설치 폴더 옆 백업 고르기
// ════════════════════════════════════════════════════════════════════════

fn is_stamp(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 15 && b[8] == b'-' && b.iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
}

/// 폴더 이름이 `<leaf>.bak_<yyyymmdd-HHMMSS>` 이면 그 시각 글자, 아니면 ""(`.rollback_`·`.failed_`·다른 이름). 원본 `backup_stamp`.
pub fn backup_stamp(name: &str, leaf: &str) -> String {
    let pre = format!("{leaf}{BAK_MARK}");
    match name.strip_prefix(&pre) {
        Some(s) if is_stamp(s) => s.to_string(),
        _ => String::new(),
    }
}

/// 백업 폴더 안 `update.json` 의 판(업데이트로 놓인 폴더·배포 zip 을 푼 폴더에 있다). 없으면 "". 원본 `backup_version`.
pub fn backup_version(folder: &Path) -> String {
    let Ok(text) = fs::read_to_string(folder.join(MANIFEST)) else { return String::new() };
    let Ok(man) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return String::new() };
    match man.get("version").and_then(Value::as_str) {
        Some(v) if parse_version(v).is_some() => v.to_string(),
        _ => String::new(),
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Backup {
    pub path: String,
    pub stamp: String,
    pub version: String,
}

/// 설치 폴더 옆 백업 — 새것 먼저. 실행 파일이 없는 폴더는 뺀다(되돌려도 못 띄움). 원본 `list_backups`.
pub fn list_backups(install_dir: &Path, exe_name: &str) -> Vec<Backup> {
    let (Some(parent), Some(leaf)) = (install_dir.parent(), install_dir.file_name().map(|n| n.to_string_lossy().to_string())) else { return vec![] };
    let Ok(rd) = fs::read_dir(parent) else { return vec![] };
    let mut out: Vec<Backup> = rd
        .flatten()
        .filter_map(|e| {
            let (p, name) = (e.path(), e.file_name().to_string_lossy().to_string());
            let st = backup_stamp(&name, &leaf);
            (!st.is_empty() && p.is_dir() && p.join(exe_name).is_file()).then(|| Backup { version: backup_version(&p), path: p.display().to_string(), stamp: st })
        })
        .collect();
    out.sort_by(|a, b| b.stamp.cmp(&a.stamp));
    out
}

/// "20261028-140301" → "2026-10-28 14:03"(모르는 모양이면 그대로). 원본 `stamp_text`.
pub fn stamp_text(stamp: &str) -> String {
    if !is_stamp(stamp) {
        return stamp.to_string();
    }
    format!("{}-{}-{} {}:{}", &stamp[0..4], &stamp[4..6], &stamp[6..8], &stamp[9..11], &stamp[11..13])
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RollbackInfo {
    pub ok: bool,
    pub reason: String,
    pub install_dir: String,
    pub exe: String,
    pub backup: String,
    pub version: String,
    pub stamp: String,
    pub backups: Vec<Backup>,
}

/// [이전 판으로] 할 수 있나. 설치 폴더 조건은 업데이트와 같다([`install_info`]). 남은 `.bak_` 백업 중 가장 최근 것을 고른다. 원본 `rollback_info`.
pub fn rollback_info(inst: &InstallInfo, exe_name: &str) -> RollbackInfo {
    let mut out = RollbackInfo {
        ok: false, reason: inst.reason.clone(), install_dir: inst.install_dir.clone(), exe: inst.exe.clone(),
        backup: String::new(), version: String::new(), stamp: String::new(), backups: vec![],
    };
    if !inst.ok {
        return out;
    }
    let dir = Path::new(&inst.install_dir);
    let baks = list_backups(dir, exe_name);
    out.backups = baks.clone();
    let Some(top) = baks.first() else {
        let leaf = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        out.reason = format!("되돌릴 이전 판이 없습니다 — 업데이트하면 직전 판이 설치 폴더 옆에 {leaf}.bak_<시각> 으로 남습니다.");
        return out;
    };
    out.ok = true;
    out.backup = top.path.clone();
    out.version = top.version.clone();
    out.stamp = top.stamp.clone();
    out
}
