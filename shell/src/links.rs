//! 앱 사이 링크(R0726 연동 1단계, 설계 docs/연동.md §1): `ergo://` 글자를 읽고(`parse`) 그 탭의 원래 자리로 건너간다(`dispatch`). 링크 글자는 여기서만 만든다(`ergo_link_of`).
//!   ergo://note/<볼트 기준 경로>[#<제목>]        예 ergo://note/설계/축.md#하중
//!   ergo://pad/<패드 폴더 기준 경로>[#<영역 id>]  예 ergo://pad/축/축지름.odpad#r12
//!   ergo://hub/<task|memo|meeting|schedule>/<id> 예 ergo://hub/task/20261204-ab12
//! 글자 규칙: 경로 조각마다 UTF-8 퍼센트 부호화·NFC·구분자 `/`. 거절 — `..`·`.`·빈 조각·절대 경로·`\`·`:`(드라이브 글자·NTFS 대체 스트림)·제어 문자·2048자 초과·퍼센트가 풀린 뒤의 `/`.
//! 허브 id 는 동기화와 같은 규칙 `[A-Za-z0-9_-]{1,64}`. 만들 때(`to_uri`)는 `A-Za-z0-9-._~` 만 그대로 두고 모두 퍼센트 부호화한다(마크다운 `(…)`·공백에서도 안 깨진다) — 읽을 때는 날 유니코드도 받는다.
//! 건너가기: 노트·허브는 그 탭을 보이고 웹의 `window.__ergoLink(<값>)` 을 부른다 — 탭이 아직 준비 전이면 `PendingLinks` 에 세워 두었다가 `tabs::page_report` 의 `ready` 가 비운다.
//! 패드는 단독판과 같은 열기 대기열(`ergo_pad_plugin::open_at`)에 영역을 실어 보낸다. 패드 폴더 기준은 `PadFolder` — 디자이너 설정 탭의 `패드 폴더`(`src/pad_folder.rs`)가 정하고 시험 인자 `--pad-folder` 가 그보다 앞선다(없으면 패드 링크는 끈다).
use percent_encoding::percent_decode_str;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager, State, Webview};
use unicode_normalization::UnicodeNormalization;

const SCHEME: &str = "ergo://";
/// 링크 글자 전체의 상한(글자 수)
pub const MAX_CHARS: usize = 2048;
/// 허브 항목 종류(웹 `__ergoLink` 가 같은 이름을 쓴다)
pub const HUB_KINDS: [&str; 4] = ["task", "memo", "meeting", "schedule"];
// 패드 폴더 말 둘 — UNSET: 아직 정하지 않았을 때, MISSING: 정해 둔 폴더가 없어졌을 때(패드 [링크 복사]·`ergo://pad/` 열기 둘 다, 패드 웹이 이 글자로 끈 이유를 보인다)
pub use crate::embed_src::{PAD_FOLDER_MISSING, PAD_FOLDER_UNSET};
/// 패드 폴더 쪽 파일 시스템 호출이 시간 안에 안 돌아왔을 때의 말(끊긴 네트워크 폴더 등)
pub const PAD_FOLDER_STUCK: &str = "패드 폴더에 닿지 못했어요(네트워크 폴더가 끊겼는지 확인하세요)";
/// 사용자가 정한 패드 폴더에 닿는 호출(`canonicalize`·`is_dir`·폴더 훑기)을 기다리는 상한 — 끊긴 네트워크 폴더가 창·탭을 붙잡지 않게
const FS_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

/// `f`(패드 폴더에 닿는 일)를 다른 스레드에서 돌리고 `limit` 안에 안 끝나면 [`PAD_FOLDER_STUCK`]. 멈춘 스레드는 그대로 두고 기다림만 끊는다.
fn within_for<T: Send + 'static>(limit: std::time::Duration, f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    capped_for(limit, PAD_FOLDER_STUCK, f)
}

/// `within_for` 의 일반판: 시간이 넘으면 `stuck` 글을 오류로 낸다(허브 항목 읽기 같은 다른 일에도 쓴다).
fn capped_for<T: Send + 'static>(limit: std::time::Duration, stuck: &str, f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).map_err(|_| stuck.to_string())?
}

pub fn within<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    within_for(FS_LIMIT, f)
}

/// `within` 을 비동기 명령 안에서 — 기다리는 동안 비동기 일꾼을 붙잡지 않고 막는 풀 스레드에서 기다린다
pub async fn within_async<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || within(f)).await.map_err(|e| format!("패드 폴더 확인을 끝내지 못했어요: {e}"))?
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// 볼트 기준 경로(`/` 구분, NFC)·제목·볼트 이름(없으면 옛 꼴 — 지금 볼트로 연다, 연동.md §11)
    Note { path: String, heading: Option<String>, vault: Option<String> },
    /// 패드 폴더 기준 경로(`/` 구분, NFC)와 영역 id
    Pad { path: String, region: Option<String> },
    Hub { kind: &'static str, id: String },
}

impl Link {
    /// 갈 탭 id(tabs.json)
    pub fn tab(&self) -> &'static str {
        match self {
            Link::Note { .. } => "note",
            Link::Pad { .. } => "pad",
            Link::Hub { .. } => "hub",
        }
    }

    /// 웹 `window.__ergoLink` 에 넘기는 값(노트·허브). 패드는 웹 함수가 아니라 열기 대기열로 가서 None.
    /// `find` 는 찾기 탭에서 온 검색어 — 링크 글자와 따로 실린다(R0745, 링크 복사에 섞이지 않는다). 없으면 칸을 두지 않는다.
    fn payload(&self, find: Option<&str>) -> Option<Value> {
        let mut v = match self {
            Link::Note { path, heading, vault } => json!({ "path": path, "heading": heading, "vault": vault }),
            Link::Hub { kind, id } => json!({ "kind": kind, "id": id }),
            Link::Pad { .. } => return None,
        };
        if let Some(f) = find {
            v["find"] = json!(f);
        }
        Some(v)
    }

    /// 링크 글자(`parse` 가 되읽을 수 있는 꼴)
    pub fn to_uri(&self) -> String {
        let path = |p: &str| p.split('/').map(enc).collect::<Vec<_>>().join("/");
        let frag = |f: &Option<String>| f.as_deref().map_or_else(String::new, |f| format!("#{}", enc(f)));
        match self {
            Link::Note { path: p, heading, vault } => format!("{SCHEME}note/{}{}{}", path(p), vault.as_deref().map_or_else(String::new, |v| format!("?vault={}", enc(v))), frag(heading)),
            Link::Pad { path: p, region } => format!("{SCHEME}pad/{}{}", path(p), frag(region)),
            Link::Hub { kind, id } => format!("{SCHEME}hub/{kind}/{}", enc(id)),
        }
    }
}

use crate::pad_docs::enc;

/// 퍼센트를 풀고 NFC 로 맞춘다. UTF-8 이 아니면 거절. 퍼센트 꼴이 아닌 `%`(예 `100%.md`)는 글자 그대로 둔다.
fn decode(raw: &str) -> Result<String, String> {
    let d = percent_decode_str(raw).decode_utf8().map_err(|_| format!("퍼센트 부호가 UTF-8 이 아닙니다: {raw}"))?;
    Ok(d.nfc().collect())
}

/// 보이는 글을 속이는 문자만 거절한다: 방향 제어(U+200E·200F·202A–202E·2066–2069·061C)·폭 없는 공백(U+200B)·BOM(U+FEFF)·줄/문단 구분자(U+2028·2029).
/// ZWJ·ZWNJ(200C·200D)·변형 선택자·깃발 태그 문자(E0020–E007F)·소프트 하이픈은 이모지·이름에 흔히 쓰이니 받는다(R0726 2회차 1 — 볼트 이름이 막히면 그 볼트 모든 노트가 막힌다).
pub(crate) fn is_format_char(c: char) -> bool {
    matches!(c as u32, 0x061C | 0x200B | 0x200E | 0x200F | 0x2028..=0x202E | 0x2066..=0x2069 | 0xFEFF)
}

/// 윈도 장치 이름(확장자가 붙어도 장치) — 파일 이름이 아니라 장치로 열린다
fn is_device_name(d: &str) -> bool {
    let stem = d.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// 경로 조각 하나(날 글자)를 검사하고 풀어 돌려준다
fn piece(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("빈 경로 조각이 있습니다(절대 경로·`//`)".into());
    }
    if raw.contains('\\') {
        return Err("경로에 `\\` 를 쓸 수 없습니다 — `/` 로 구분하세요".into());
    }
    let d = decode(raw)?;
    if d == "." || d == ".." {
        return Err("경로에 `.`·`..` 를 쓸 수 없습니다".into());
    }
    if let Some(c) = d.chars().find(|c| matches!(c, '/' | '\\' | ':') || c.is_control() || is_format_char(*c)) {
        return Err(format!("경로 조각에 쓸 수 없는 글자가 있습니다({c:?})"));
    }
    // 윈도는 끝 점·끝 공백을 떼고 읽는다(`a.` = `a`, `.. ` = `..`)
    if d.ends_with('.') || d.ends_with(' ') {
        return Err("경로 조각은 점이나 공백으로 끝날 수 없습니다(윈도가 떼고 읽습니다)".into());
    }
    if is_device_name(&d) {
        return Err(format!("윈도 장치 이름은 경로에 쓸 수 없습니다: {d}"));
    }
    Ok(d)
}

fn pieces(raw: &str) -> Result<Vec<String>, String> {
    raw.split('/').map(piece).collect()
}

fn fragment(raw: &str) -> Result<String, String> {
    if raw.is_empty() {
        return Err("`#` 뒤가 비었습니다".into());
    }
    let d = decode(raw)?;
    if d.chars().any(|c| c.is_control() || is_format_char(c)) {
        return Err("`#`·`?vault=` 뒤에 제어·서식 문자가 있습니다".into());
    }
    Ok(d)
}

/// 허브 id: 동기화와 같은 규칙 `[A-Za-z0-9_-]{1,64}`
fn hub_id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// `ergo://…` 글자를 읽는다(순수 함수)
pub fn parse(uri: &str) -> Result<Link, String> {
    if uri.chars().count() > MAX_CHARS {
        return Err(format!("링크가 {MAX_CHARS}자를 넘습니다"));
    }
    let rest = uri
        .get(..SCHEME.len())
        .filter(|s| s.eq_ignore_ascii_case(SCHEME))
        .map(|_| &uri[SCHEME.len()..])
        .ok_or_else(|| "ergo:// 로 시작하는 링크가 아닙니다".to_string())?;
    let (body, frag) = match rest.split_once('#') {
        Some((b, f)) => (b, Some(f)),
        None => (rest, None),
    };
    let (app, tail) = body.split_once('/').ok_or_else(|| "링크에 경로가 없습니다".to_string())?;
    let app = app.to_ascii_lowercase();
    let frag = frag.map(fragment).transpose()?;
    match app.as_str() {
        "note" => {
            // 노트만 `?vault=<볼트 이름>` 을 쥔다(`to_uri` 는 경로 안의 `?` 를 %3F 로 쓰니 날 `?` 는 구분자뿐)
            let (tail, vault) = match tail.split_once('?') {
                Some((t, q)) => (t, Some(fragment(q.strip_prefix("vault=").filter(|v| !v.contains('&')).ok_or("노트 링크의 `?` 뒤는 vault=<볼트 이름> 하나만 받습니다")?)?)),
                None => (tail, None),
            };
            Ok(Link::Note { path: pieces(tail)?.join("/"), heading: frag, vault })
        }
        "pad" => {
            let parts = pieces(tail)?;
            let ext_ok = parts.last().and_then(|f| f.rsplit_once('.')).is_some_and(|(_, e)| ["odpad", "odboard", "mdproj"].iter().any(|x| e.eq_ignore_ascii_case(x)));
            if !ext_ok {
                return Err("패드 링크는 .odpad·.odboard·.mdproj 문서만 가리킵니다".into());
            }
            Ok(Link::Pad { path: parts.join("/"), region: frag })
        }
        "hub" => {
            if frag.is_some() {
                return Err("허브 링크에는 `#` 를 쓰지 않습니다".into());
            }
            let parts = pieces(tail)?;
            let [kind, id] = parts.as_slice() else {
                return Err("허브 링크는 ergo://hub/<종류>/<id> 꼴입니다".into());
            };
            let kind = HUB_KINDS.iter().find(|k| k.eq_ignore_ascii_case(kind)).ok_or_else(|| format!("허브 종류는 {} 중 하나입니다", HUB_KINDS.join("·")))?;
            if !hub_id_ok(id) {
                return Err("허브 id 는 영문·숫자·_·- 1~64자입니다".into());
            }
            Ok(Link::Hub { kind, id: id.clone() })
        }
        _ => Err(format!("알 수 없는 앱: {app}(note·pad·hub)")),
    }
}

// ---- 패드 폴더 --------------------------------------------------------------------------------

/// 패드 문서 폴더(동기화 패드 폴더). 값이 정해지는 길은 둘 — 디자이너 설정 화면의 `패드 폴더`(저장값, `src/pad_folder.rs` 가 `settings.json` 의 `pad_folder` 로 적고 읽는다)와
/// 시험 인자 `--pad-folder`(`forced`, 저장값보다 앞선다). 저장값은 바뀌면 다시 켜지 않아도 곧바로 여기에 반영된다.
#[derive(Default)]
pub struct PadFolder {
    forced: Option<PathBuf>,
    /// 한 볼트가 있으면 그 안 `패드/`(R0739) — 시험 인자 다음, 저장값보다 앞선다(저장값은 옛 자리에서 옮겨 올 때만 읽고 건드리지 않는다)
    vault_default: Option<PathBuf>,
    saved: Mutex<Option<PathBuf>>,
    /// 시험(`--bench`)만 채운다 — [고르기]의 폴더 대화 상자를 대신할 답(`Some(None)` = 취소). 웹 화면은 이 값을 못 만진다.
    pick_hook: Mutex<Option<Option<PathBuf>>>,
    /// 시험(`--bench` 권한 표)이 설정 명령을 부르는 동안 — [고르기]·[지우기]가 아무것도 안 바꾸고 돌아온다
    probing: std::sync::atomic::AtomicBool,
}

impl PadFolder {
    pub fn new(forced: Option<PathBuf>, saved: Option<PathBuf>) -> PadFolder {
        PadFolder { forced, vault_default: None, saved: Mutex::new(saved), pick_hook: Mutex::new(None), probing: Default::default() }
    }

    /// 한 볼트의 `패드/` 를 기본 폴더로 삼는다(시작 때 한 번)
    pub fn with_vault_default(mut self, folder: Option<PathBuf>) -> PadFolder {
        self.vault_default = folder;
        self
    }

    /// 지금 쓰는 폴더 — 시험 인자가 있으면 그것, 다음 한 볼트의 `패드/`, 아니면 저장값
    pub fn get(&self) -> Option<PathBuf> {
        self.forced.clone().or_else(|| self.vault_default.clone()).or_else(|| self.saved())
    }

    /// 한 볼트가 정해 준 패드 폴더(`<볼트>/패드`)
    pub fn vault_default(&self) -> Option<PathBuf> {
        self.vault_default.clone()
    }

    /// 시험 인자 `--pad-folder` 가 정한 폴더
    pub fn forced(&self) -> Option<PathBuf> {
        self.forced.clone()
    }

    pub fn saved(&self) -> Option<PathBuf> {
        self.saved.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set_saved(&self, folder: Option<PathBuf>) {
        *self.saved.lock().unwrap_or_else(|e| e.into_inner()) = folder;
    }

    /// 시험용: 다음 [고르기] 의 답을 미리 정한다(`None` = 취소)
    pub fn set_pick_hook(&self, answer: Option<Option<PathBuf>>) {
        *self.pick_hook.lock().unwrap_or_else(|e| e.into_inner()) = answer;
    }

    pub fn set_probing(&self, on: bool) {
        self.probing.store(on, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn probing(&self) -> bool {
        self.probing.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn take_pick_hook(&self) -> Option<Option<PathBuf>> {
        self.pick_hook.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// 대화 상자가 준 경로를 폴더로 확인한다 — 경로는 깎지 않고(공백·따옴표도 이름의 일부), 글자로 읽히는 전체 경로여야 하며 실제로 있는 폴더여야 한다(`canonicalize` 로 본다).
    /// 돌려주는 것은 가리킨 경로 그대로다(윈도에서 `canonicalize` 가 붙이는 `\\?\` 앞머리를 화면·저장에 남기지 않는다 — 폴더 안 문서 견주기는 `relative_to` 가 실제 경로로 다시 한다).
    /// 파일 시스템을 부르므로 `within` 안에서 부른다.
    pub fn check(path: &Path) -> Result<PathBuf, String> {
        if path.as_os_str().is_empty() {
            return Err("패드 폴더를 고르세요".into());
        }
        // 설정 파일은 글자(JSON)라 글자로 못 읽는 이름은 저장할 수 없다 — 받지 않는다
        let text = path.to_str().ok_or("폴더 이름을 글자로 읽을 수 없어 쓸 수 없어요")?;
        if !path.is_absolute() {
            return Err(format!("전체 경로가 필요해요: {text}"));
        }
        let real = path.canonicalize().map_err(|_| format!("폴더를 찾을 수 없어요: {text}"))?;
        if !real.is_dir() {
            return Err(format!("폴더가 아니에요: {text}"));
        }
        Ok(path.to_path_buf())
    }
}

/// `/` 로 나눌 수 있는 순수 이름들만 남은 경로면 그 이름들(`..`·루트·드라이브 접두어가 있으면 None)
fn normal_parts(rel: &Path) -> Option<Vec<String>> {
    rel.components()
        .map(|c| match c {
            std::path::Component::Normal(n) => n.to_str().map(str::to_owned),
            _ => None,
        })
        .collect()
}

/// 문서 경로를 패드 폴더 기준 `/` 경로로. 폴더 밖이면 거절.
fn relative_to(folder: &Path, doc: &Path) -> Result<String, String> {
    const OUTSIDE: &str = "패드 폴더 밖 계산서에는 링크를 만들 수 없어요";
    let direct = doc.strip_prefix(folder).ok().and_then(normal_parts);
    // 둘 다 실제로 있으면 실제 위치로 견준다 — 폴더 안 이름이 밖을 가리키는 심볼릭 링크는 밖이다(1회차 4)
    let real = doc.canonicalize().ok().zip(folder.canonicalize().ok());
    if real.as_ref().is_some_and(|(d, f)| !d.starts_with(f)) {
        return Err(OUTSIDE.into());
    }
    // 링크·`..` 표기 차이는 실제 경로로 다시 견준다
    let parts = direct.or_else(|| real.and_then(|(d, f)| normal_parts(d.strip_prefix(f).ok()?)));
    match parts {
        Some(p) if !p.is_empty() => Ok(p.join("/")),
        _ => Err(OUTSIDE.into()),
    }
}

/// 링크의 폴더 기준 조각들을 실제 파일로 푼다. 이름은 NFC·NFD 둘 다 맞춰 본다(맥에서 온 폴더는 디스크 이름이 NFD 다 — 1회차 2).
/// 풀린 위치가 폴더 안이어야 한다: 폴더 안의 심볼릭 링크가 밖을 가리키면 거절(1회차 4). 파일이 없어도 거절.
fn resolve_in(folder: &Path, parts: &[String]) -> Result<PathBuf, String> {
    if !folder.is_dir() {
        return Err(PAD_FOLDER_MISSING.into());
    }
    let mut cur = folder.to_path_buf();
    for p in parts {
        let nfc: String = p.nfc().collect();
        let nfd: String = p.nfd().collect();
        let hit = [nfc.as_str(), nfd.as_str()].into_iter().map(|n| cur.join(n)).find(|c| c.symlink_metadata().is_ok()).or_else(|| {
            // 둘이 섞인 이름(풀어 쓴 글자와 완성형이 한 이름에)은 폴더를 훑어 NFC 로 견준다
            std::fs::read_dir(&cur).ok()?.flatten().find(|e| e.file_name().to_str().is_some_and(|n| n.nfc().eq(nfc.chars()))).map(|e| e.path())
        });
        cur = hit.ok_or_else(|| format!("패드 문서가 없어요: {}", parts.join("/")))?;
    }
    let (real, base) = cur.canonicalize().ok().zip(folder.canonicalize().ok()).ok_or_else(|| format!("패드 문서가 없어요: {}", parts.join("/")))?;
    if !real.starts_with(&base) {
        return Err("패드 폴더 밖 문서는 열지 않아요(폴더 안 바로 가기가 밖을 가리킵니다)".into());
    }
    Ok(cur)
}

/// 부른 탭(`label`)이 알려 준 자리로 링크 글자를 만든다. 노트는 `path` 가 볼트 기준 경로·`region` 이 제목, 패드는 `path` 가 문서 절대 경로·`region` 이 영역 id,
/// 허브는 `path` 가 `<종류>/<id>`. 만든 글자는 `parse` 로 되읽어 검증한다(`to_uri` 로 다시 쓴 것을 돌려준다).
#[cfg(test)]
pub fn link_for(label: &str, path: &str, region: Option<&str>, pad_folder: Option<&Path>) -> Result<String, String> {
    link_for_vault(label, path, region, None, pad_folder)
}

/// `link_for` + 노트 링크에 싣는 볼트 이름(노트 탭만 쓴다 — 다른 탭에서는 무시, 빈 이름은 없는 것)
pub fn link_for_vault(label: &str, path: &str, region: Option<&str>, vault: Option<&str>, pad_folder: Option<&Path>) -> Result<String, String> {
    let region = region.filter(|r| !r.is_empty());
    let raw = |p: &str| p.split('/').map(enc).collect::<Vec<_>>().join("/");
    let frag = region.map_or_else(String::new, |r| format!("#{}", enc(r)));
    let uri = match label {
        "tab-note" => format!("{SCHEME}note/{}{}{frag}", raw(path), vault.filter(|v| !v.is_empty()).map_or_else(String::new, |v| format!("?vault={}", enc(v)))),
        "tab-pad" => {
            let folder = pad_folder.ok_or(PAD_FOLDER_UNSET)?;
            if !folder.is_dir() {
                return Err(PAD_FOLDER_MISSING.into()); // 없어진 폴더 글자로 앞부분을 견주지 않는다
            }
            format!("{SCHEME}pad/{}{frag}", raw(&relative_to(folder, Path::new(path))?))
        }
        "tab-hub" => format!("{SCHEME}hub/{}", raw(path)),
        other => return Err(format!("이 탭은 링크를 만들지 않아요: {other}")),
    };
    parse(&uri).map(|l| l.to_uri())
}

#[tauri::command]
pub async fn ergo_link_of(webview: Webview, folder: State<'_, PadFolder>, path: String, region: Option<String>, vault: Option<String>) -> Result<String, String> {
    // async — 패드 링크는 사용자가 정한 폴더(네트워크 폴더일 수 있다)에 닿으므로 주 스레드에서 돌리지 않고 시간 제한을 둔다
    let (label, folder) = (webview.label().to_owned(), folder.get());
    within_async(move || {
        link_for_vault(&label, &path, region.as_deref(), vault.as_deref(), folder.as_deref())
    })
    .await
}

// ---- 건너가기 ---------------------------------------------------------------------------------

/// 준비 전인 탭에 보낼 링크를 세워 두는 곳. 탭마다 `ready` 가 오면 비우고 그 뒤로는 바로 보낸다.
#[derive(Default)]
pub struct PendingLinks(Mutex<PendingInner>);

#[derive(Default)]
struct PendingInner {
    ready: HashSet<String>,
    queue: HashMap<String, Vec<Opened>>,
}

/// 건네려는 링크와 찾기 탭에서 온 검색어(없으면 None)
pub type Opened = (Link, Option<String>);

/// 찾기 탭이 보낸 검색어를 건넬 만한 꼴로 다듬는다: 앞뒤 공백을 떼고 200자까지(찾기 탭의 상한과 같다), 제어·방향 제어 문자가 있거나 비면 None.
/// 검색어는 화면에 강조를 칠 때만 쓰이므로 틀려도 열기는 막지 않는다 — 나쁜 값은 버린다.
pub fn clean_find(find: Option<String>) -> Option<String> {
    let f: String = find?.trim().chars().take(MAX_FIND_CHARS).collect();
    (!f.is_empty() && !has_odd_chars(&f, false)).then_some(f)
}

/// 검색어 글자 수 상한 — 찾기 탭 `search.js` 의 `MAX_QUERY_CHARS`·`search.rs` 와 같은 값
const MAX_FIND_CHARS: usize = 200;

impl PendingLinks {
    /// 탭이 준비됐으면 true(바로 보낸다), 아니면 줄에 세우고 false
    fn send_or_queue(&self, link: Link, find: Option<String>) -> bool {
        let mut g = self.0.lock().unwrap();
        let tab = link.tab();
        if g.ready.contains(tab) {
            return true;
        }
        g.queue.entry(tab.to_owned()).or_default().push((link, find));
        false
    }

    /// 그 탭의 화면이 준비를 알렸나(찾기가 노트 탭에 묻기 전에 본다)
    pub fn is_ready(&self, tab: &str) -> bool {
        self.0.lock().unwrap().ready.contains(tab)
    }

    /// 탭이 준비됐다고 적고 세워 둔 것을 받는다
    pub fn mark_ready(&self, tab: &str) -> Vec<Opened> {
        let mut g = self.0.lock().unwrap();
        g.ready.insert(tab.to_owned());
        g.queue.remove(tab).unwrap_or_default()
    }
}

/// 노트·허브 탭의 웹에 링크를 건넨다. 웹은 `__ergoLink` 를 일찍(모듈 맨 위) 세우고 부팅이 끝나면 쌓인 것을 처리한다.
fn eval_to_tab(app: &AppHandle, link: &Link, find: Option<&str>) {
    let Some(payload) = link.payload(find) else { return };
    if let Some(wv) = app.get_webview(&crate::tabs::tab_label(link.tab())) {
        let _ = wv.eval(format!("window.__ergoLink && window.__ergoLink({payload})"));
    }
}

/// `tabs::page_report` 의 `ready` 가지 — 세워 둔 링크를 보낸다
pub fn on_ready(app: &AppHandle, tab: &str) {
    for (link, find) in app.state::<PendingLinks>().mark_ready(tab) {
        eval_to_tab(app, &link, find.as_deref());
    }
}

/// 링크가 가리키는 탭을 보이고 건너간다. 탭 만들기를 부르니 주 스레드·이벤트 처리기 밖에서 부른다.
/// `find`(찾기 탭의 검색어, R0745)는 링크 글자와 따로 받는 탭 알림 값이다 — 받은 탭이 찾은 글을 강조하고 첫 일치를 가운데로 굴린다.
pub fn dispatch(app: &AppHandle, link: Link, find: Option<String>) -> Result<(), String> {
    let find = clean_find(find);
    match &link {
        Link::Pad { path, region } => {
            let folder = app.state::<PadFolder>().get().ok_or(PAD_FOLDER_UNSET)?;
            let parts: Vec<String> = path.split('/').map(str::to_owned).collect();
            let full = within(move || resolve_in(&folder, &parts))?;
            crate::tabs::preload(app, "pad")?;
            if !ergo_pad_plugin::open_at(app, &full, region.as_deref(), find.as_deref()) {
                return Err(format!("패드 문서를 열 수 없어요(파일이 없거나 형식이 다릅니다): {path}"));
            }
            crate::tabs::open_or_show(app, "pad")
        }
        Link::Note { .. } | Link::Hub { .. } => {
            crate::tabs::open_or_show(app, link.tab())?;
            if app.state::<PendingLinks>().send_or_queue(link.clone(), find.clone()) {
                eval_to_tab(app, &link, find.as_deref());
            }
            Ok(())
        }
    }
}

/// 웹 탭이 링크를 눌렀을 때. async — 탭 만들기(add_child)는 동기 명령 안에서 부르면 윈도에서 교착한다.
#[tauri::command]
pub async fn ergo_open(app: AppHandle, webview: tauri::Webview, uri: String, find: Option<String>, title: Option<String>) -> Result<(), String> {
    // 고르기 모드(R0746 나6)에서 찾기 탭이 부른 것이면 열지 않고 불러 온 탭에 건넨다
    if webview.label() == crate::tabs::tab_label(crate::search::TAB) && crate::pick::deliver(&app, &uri, title.as_deref())? {
        return Ok(());
    }
    dispatch(&app, parse(&uri)?, find)
}

// ---- 이음새 손질(R0746 가6·가7, 설계 docs/설계도.md '이음새 손질') -------------------------------------

/// 빈 화면 목록이 한 번에 돌려줄 문서 수(기본·상한)와 폴더를 훑는 한계(깊이·항목 수) — shortcut: 네트워크 폴더가 크면 일부만 보임, 그때는 [열기] 대화상자로
const RECENT_DEFAULT: usize = 8;

use crate::pad_docs::{is_pad_doc, kind_of, scan, RECENT_MAX};

/// 패드 폴더 안 문서(`.odboard`·`.mdproj`)를 최근 수정 순으로 — 패드 탭 빈 화면 안내 카드의 목록. 숨김 폴더(`.ergo` 등)와 바로 가기(심볼릭 링크)는 훑지 않고(`pad_docs::scan`)
/// 열 때는 `uri` 를 `ergo_open` 에 넘긴다(폴더 안 검사는 거기서 다시 한다). 폴더를 안 정했으면 `folder_set:false`, 폴더가 없어졌으면 오류. 파일 시스템을 부르니 `within` 안에서 부른다.
pub fn recent_pad_docs(folder: Option<&Path>, limit: usize) -> Result<Value, String> {
    let Some(folder) = folder else { return Ok(json!({ "folder_set": false, "docs": [], "total": 0 })) };
    if !folder.is_dir() {
        return Err(PAD_FOLDER_MISSING.into());
    }
    let found = scan(folder);
    let total = found.len();
    let docs: Vec<Value> = found
        .into_iter()
        .filter_map(|(m, path)| {
            let uri = link_for_vault("tab-pad", &path.to_string_lossy(), None, None, Some(folder)).ok()?;
            let rel = relative_to(folder, &path).ok()?;
            let ms = m.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            let name = path.file_stem()?.to_string_lossy().into_owned();
            Some(json!({ "name": name, "rel": rel, "uri": uri, "modified": ms, "kind": kind_of(&rel) }))
        })
        .take(limit.clamp(1, RECENT_MAX))
        .collect();
    Ok(json!({ "folder_set": true, "docs": docs, "total": total }))
}

/// 패드 탭 빈 화면의 최근 계산서 목록(`ergo_open` 으로 여는 `uri` 포함). 패드 탭만 받는다.
#[tauri::command]
pub async fn ergo_pad_recent(folder: State<'_, PadFolder>, limit: Option<usize>) -> Result<Value, String> {
    let folder = folder.get();
    within_async(move || recent_pad_docs(folder.as_deref(), limit.unwrap_or(RECENT_DEFAULT))).await
}

/// 노트 나무의 파일(전체 경로)이 패드 폴더 안 계산서면 그 `ergo://pad/…` 링크, 아니면 None(폴더 미설정·없어짐·폴더 밖·계산서 아님). 파일 시스템을 부르니 `within` 안에서
fn pad_uri_for_file(folder: Option<&Path>, path: &str) -> Option<String> {
    let folder = folder.filter(|f| f.is_dir())?;
    if !is_pad_doc(path) {
        return None;
    }
    link_for_vault("tab-pad", path, None, None, Some(folder)).ok()
}

/// 노트 탭이 나무에서 `.odpad` 를 눌렀을 때 — 전체 경로가 패드 폴더 안이면 패드 탭에서 연다(true). 패드 폴더를 안 정했거나 폴더 밖 파일이면 false:
/// 노트는 지금처럼 '파일 카드'를 보인다. 파일이 없거나 탭을 못 여는 진짜 실패만 오류로 돌려 노트가 알린다. 노트 탭만 받는다.
#[tauri::command]
pub async fn ergo_open_pad_file(app: AppHandle, folder: State<'_, PadFolder>, path: String) -> Result<bool, String> {
    let folder = folder.get();
    let uri = within_async(move || Ok(pad_uri_for_file(folder.as_deref(), &path))).await?;
    match uri {
        Some(uri) => dispatch(&app, parse(&uri)?, None).map(|()| true),
        None => Ok(false),
    }
}

// ---- 바로 만들기·미리보기(R0726 연동 2단계, 설계 docs/연동.md §2·§3) -----------------------------------

/// 링크 카드가 기다리는 상한(열린 문서는 바로, 안 열린 문서는 읽고 계산하는 시간까지) — 패드 몫(`ergo_pad_plugin::peek`)도 같은 5초
const PEEK_LIMIT: std::time::Duration = std::time::Duration::from_secs(5);
/// 허브 할 일 하나에 붙일 수 있는 링크 수와 글자 수 상한(허브 core `todo::link` 와 같은 값 — 어기면 허브가 거절한다)
const TASK_LINKS_MAX: usize = 20;
const TASK_TITLE_MAX: usize = 200;
const TASK_NOTE_MAX: usize = 20_000;
const HUB_STUCK: &str = "허브 자료를 읽는 데 시간이 너무 걸려요";

/// `ergo_task_new` 에 실려 오는 링크 한 줄(링크 글자와 이름표)
#[derive(serde::Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct TaskLink {
    pub uri: String,
    pub title: String,
}

/// 보이는 글을 속이는 문자·제어 문자가 하나라도 있나(줄바꿈·탭은 `keep_newline` 이면 허용)
fn has_odd_chars(s: &str, keep_newline: bool) -> bool {
    s.chars().any(|c| is_format_char(c) || (c.is_control() && !(keep_newline && matches!(c, '\n' | '\r' | '\t'))))
}

/// 허브 `task_new` 에 넘길 (제목, 메모, [(주소, 이름)])
type TaskArgs = (String, String, Vec<(String, String)>);

/// `ergo_task_new` 입력을 검사하고 허브가 받을 꼴로 만든다: 제목 1~200자(앞뒤 공백 뗌)·글 20000자·링크 20개까지.
/// 링크는 `parse` 로 읽혀야 하고 글자는 `to_uri` 로 고쳐 쓴다(껍데기만 링크 글자를 만든다는 약속). 이름표가 비면 앱 이름, 같은 링크는 한 번만.
pub fn task_args(title: &str, note: &str, links: &[TaskLink]) -> Result<TaskArgs, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("할 일 제목을 적어 주세요".into());
    }
    if title.chars().count() > TASK_TITLE_MAX {
        return Err(format!("제목은 {TASK_TITLE_MAX}자까지예요"));
    }
    if has_odd_chars(title, false) {
        return Err("제목에 쓸 수 없는 글자가 있어요".into());
    }
    if note.chars().count() > TASK_NOTE_MAX {
        return Err(format!("메모는 {TASK_NOTE_MAX}자까지예요"));
    }
    if has_odd_chars(note, true) {
        return Err("메모에 쓸 수 없는 글자가 있어요".into());
    }
    if links.len() > TASK_LINKS_MAX {
        return Err(format!("붙임은 {TASK_LINKS_MAX}개까지예요"));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for l in links {
        let link = parse(&l.uri)?;
        let uri = link.to_uri();
        let name: String = l.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if has_odd_chars(&name, false) {
            return Err("링크 이름표에 쓸 수 없는 글자가 있어요".into());
        }
        let name = if name.is_empty() { app_label(&link).to_owned() } else { name.chars().take(TASK_TITLE_MAX).collect() };
        if !out.iter().any(|(u, _)| *u == uri) {
            out.push((uri, name));
        }
    }
    Ok((title.to_owned(), note.to_owned(), out))
}

/// 앱 이름(링크 이름표가 비었을 때)
fn app_label(l: &Link) -> &'static str {
    match l {
        Link::Note { .. } => "노트",
        Link::Pad { .. } => "패드",
        Link::Hub { .. } => "허브",
    }
}

/// 허브에 할 일 하나를 바로 만든다(노트·패드 탭만, `capabilities/`). 보드 첫 칸에 들어가고 새 할 일 id 를 돌려준다.
/// 노트·패드 탭은 `plugin:hub|…` 를 부르지 못한다 — 이 명령이 허브 플러그인의 `link::task_new` 일반 함수로 닿는 좁은 문 하나다. 허브 탭이 닫혀 있어도 된다(자료 폴더에 쓴다).
#[tauri::command]
pub async fn ergo_task_new(title: String, note: Option<String>, links: Option<Vec<TaskLink>>) -> Result<String, String> {
    let (title, note, links) = task_args(&title, note.as_deref().unwrap_or(""), links.as_deref().unwrap_or(&[]))?;
    tauri::async_runtime::spawn_blocking(move || ergo_hub_plugin::link::task_new(&title, &note, &links)).await.map_err(|e| format!("할 일을 만들지 못했어요: {e}"))?
}

/// 링크 카드가 보여 줄 지금 값·상태(노트 탭만). 패드는 지금 보이는 영역 결과 글, 허브는 항목의 제목·상태 — 둘 다 5초 안에 답하거나 오류다.
/// 노트 링크는 카드가 필요 없어(누르면 바로 건너간다) 오류. 답에 `app`(note·pad·hub)을 더한다 — 허브가 준 `kind`(task·memo…)는 그대로 둔다.
#[tauri::command]
pub async fn ergo_peek(app: AppHandle, folder: State<'_, PadFolder>, uri: String) -> Result<Value, String> {
    let started = std::time::Instant::now(); // 전체 상한(PEEK_LIMIT)은 이 시각부터 — 폴더 풀기·패드 잠금 기다리기·계산이 나눠 쓴다
    let link = parse(&uri)?;
    let kind = link.tab();
    let mut out = match link {
        Link::Hub { kind, id } => {
            let work = move || capped_for(PEEK_LIMIT, HUB_STUCK, move || ergo_hub_plugin::link::peek(kind, &id));
            tauri::async_runtime::spawn_blocking(work).await.map_err(|e| format!("허브 항목을 읽지 못했어요: {e}"))??
        }
        Link::Pad { path, region } => {
            let folder = folder.get().ok_or(PAD_FOLDER_UNSET)?;
            let parts: Vec<String> = path.split('/').map(str::to_owned).collect();
            let full = within_async(move || resolve_in(&folder, &parts)).await?;
            ergo_pad_plugin::peek(&app, &full, region.as_deref().unwrap_or(""), PEEK_LIMIT.saturating_sub(started.elapsed())).await?
        }
        Link::Note { .. } => return Err("노트 링크는 미리보기가 없어요".into()),
    };
    out["app"] = json!(kind); // 탭 이름은 `app` — 허브 항목 종류 `kind`(task·memo…)를 덮어쓰지 않는다(카드가 kind 로 완료·칸·마감을 그린다)
    Ok(out)
}

// ---- 실행 인자 `--open ergo://…` ---------------------------------------------------------------

/// `--open` 값이 링크인가(파일 경로로 풀기 전에 가른다)
pub fn is_link(v: &str) -> bool {
    v.get(..SCHEME.len()).is_some_and(|s| s.eq_ignore_ascii_case(SCHEME))
}

/// 첫 실행에서 처음 보일 탭 — 읽히는 첫 링크의 탭(잘못된 링크는 건너뛴다)
pub fn first_tab(uris: &[String]) -> Option<&'static str> {
    uris.iter().find_map(|u| parse(u).ok()).map(|l| l.tab())
}

/// `--open ergo://…` 로 온 링크들을 건넨다. 읽을 수 없거나 건너가지 못한 것은 알린다.
pub fn dispatch_all(app: &AppHandle, uris: Vec<String>) {
    for uri in uris {
        if let Err(e) = parse(&uri).and_then(|l| dispatch(app, l, None)) {
            crate::open::notify(app, &format!("링크를 열지 못했습니다 — {e}\n\n{uri}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pad_docs::KEEP;
    use percent_encoding::utf8_percent_encode;

    fn note(path: &str, heading: Option<&str>) -> Link {
        Link::Note { path: path.into(), heading: heading.map(Into::into), vault: None }
    }

    #[test]
    fn the_three_forms_parse() {
        assert_eq!(parse("ergo://note/설계/축.md#하중"), Ok(note("설계/축.md", Some("하중"))));
        assert_eq!(parse("ergo://note/a.md"), Ok(note("a.md", None)));
        assert_eq!(parse("ergo://pad/축/축지름.odpad#r12"), Ok(Link::Pad { path: "축/축지름.odpad".into(), region: Some("r12".into()) }));
        assert_eq!(parse("ergo://pad/축/보드.odboard#c1"), Ok(Link::Pad { path: "축/보드.odboard".into(), region: Some("c1".into()) }));
        assert_eq!(parse("ergo://pad/p.MDPROJ"), Ok(Link::Pad { path: "p.MDPROJ".into(), region: None }));
        assert_eq!(parse("ergo://hub/task/20261204-ab12"), Ok(Link::Hub { kind: "task", id: "20261204-ab12".into() }));
        for k in HUB_KINDS {
            assert!(parse(&format!("ergo://hub/{k}/x_1")).is_ok(), "{k}");
        }
        assert!(parse("ERGO://note/a.md").is_ok(), "스킴은 대소문자를 가리지 않는다(윈도 프로토콜이 소문자로 바꾸는 일이 있다)");
    }

    /// 나쁜 경로 종류별로 하나 이상 — 설계 §6 시험 칸(10종 이상)
    #[test]
    fn bad_paths_are_rejected_by_kind() {
        let long = format!("ergo://note/{}.md", "a".repeat(2048));
        let cases: Vec<(&str, String)> = vec![
            ("상위 폴더", "ergo://note/a/../b.md".into()),
            ("상위 폴더(퍼센트)", "ergo://note/a/%2e%2e/b.md".into()),
            ("상위 폴더(첫 조각)", "ergo://pad/../x.odpad".into()),
            ("현재 폴더", "ergo://note/a/./b.md".into()),
            ("빈 조각(가운데)", "ergo://note/a//b.md".into()),
            ("빈 조각(끝 슬래시)", "ergo://note/a/".into()),
            ("절대 경로", "ergo://note//etc/passwd".into()),
            ("절대 경로(퍼센트 슬래시)", "ergo://note/%2Fetc%2Fpasswd".into()),
            ("역슬래시", "ergo://note/a\\b.md".into()),
            ("역슬래시(퍼센트)", "ergo://note/a%5Cb.md".into()),
            ("드라이브 글자", "ergo://note/C:/x.md".into()),
            ("대체 스트림", "ergo://note/a.md:hidden".into()),
            ("제어 문자", "ergo://note/a%00b.md".into()),
            ("줄바꿈", "ergo://note/a%0Ab.md".into()),
            ("UTF-8 아님", "ergo://note/%FF%FE.md".into()),
            ("2048자 초과", long),
            ("2048자 초과(제목)", format!("ergo://note/a.md#{}", "가".repeat(2048))),
            ("빈 제목", "ergo://note/a.md#".into()),
            ("제목 제어 문자", "ergo://note/a.md#x%01".into()),
            ("경로 없음", "ergo://note".into()),
            ("알 수 없는 앱", "ergo://viewer/a.dwg".into()),
            ("스킴 아님", "https://example.com/a".into()),
            ("패드 확장자", "ergo://pad/a.md".into()),
            ("패드 확장자 없음", "ergo://pad/a".into()),
            ("허브 종류", "ergo://hub/event/abc".into()),
            ("허브 id 빈", "ergo://hub/task".into()),
            ("허브 id 글자", "ergo://hub/task/a.b".into()),
            ("허브 id 한글", "ergo://hub/task/할일".into()),
            ("허브 id 65자", format!("ergo://hub/task/{}", "a".repeat(65))),
            ("허브 조각 셋", "ergo://hub/task/abc/def".into()),
            ("허브 #", "ergo://hub/task/abc#x".into()),
        ];
        for (kind, uri) in &cases {
            assert!(parse(uri).is_err(), "{kind}: {uri:.60}");
        }
        assert!(cases.len() >= 10);
        // 경계: 허브 id 64자·2048자 딱 맞는 글자는 받는다
        assert!(parse(&format!("ergo://hub/task/{}", "a".repeat(64))).is_ok());
        let edge = format!("ergo://note/{}", "a".repeat(2048 - "ergo://note/".len()));
        assert_eq!(edge.chars().count(), 2048);
        assert!(parse(&edge).is_ok());
    }

    #[test]
    fn percent_decoding_and_nfc_are_per_piece() {
        // 풀어 쓴 한글(NFD)도 완성형(NFC) 하나로 맞춘다
        let nfd = "ergo://note/\u{1112}\u{1161}\u{11AB}.md"; // ㅎ+ㅏ+ㄴ → 한
        assert_eq!(parse(nfd), Ok(note("\u{D55C}.md", None)));
        assert_eq!(parse("ergo://note/%ED%95%9C%20%EA%B8%80.md#%EC%A0%9C%EB%AA%A9"), Ok(note("한 글.md", Some("제목"))));
        assert_eq!(parse("ergo://note/100%.md"), Ok(note("100%.md", None)), "퍼센트 꼴이 아닌 % 는 글자 그대로");
        assert_eq!(parse("ergo://note/a%20b/c.md"), Ok(note("a b/c.md", None)));
    }

    #[test]
    fn to_uri_encodes_everything_but_unreserved_and_round_trips() {
        let l = note("설계 (초안)/축 #1.md", Some("하중 & 응력 #2"));
        let uri = l.to_uri();
        assert!(uri.is_ascii(), "{uri}");
        assert!(!uri.contains(' ') && !uri.contains('(') && !uri.contains(')'), "마크다운 링크 괄호·공백에서 안 깨진다: {uri}");
        assert_eq!(parse(&uri), Ok(l));
        let p = Link::Pad { path: "축/지름~1_a-b.odpad".into(), region: Some("r12".into()) };
        assert_eq!(p.to_uri(), "ergo://pad/%EC%B6%95/%EC%A7%80%EB%A6%84~1_a-b.odpad#r12");
        assert_eq!(parse(&p.to_uri()), Ok(p));
        let h = Link::Hub { kind: "meeting", id: "m-1_A".into() };
        assert_eq!(h.to_uri(), "ergo://hub/meeting/m-1_A");
        assert_eq!(parse(&h.to_uri()), Ok(h));
    }

    #[test]
    fn link_for_decides_the_app_from_the_calling_tab() {
        assert_eq!(link_for("tab-note", "설계/축.md", Some("하중"), None).unwrap(), "ergo://note/%EC%84%A4%EA%B3%84/%EC%B6%95.md#%ED%95%98%EC%A4%91");
        assert_eq!(link_for("tab-note", "a.md", None, None).unwrap(), "ergo://note/a.md");
        assert_eq!(link_for("tab-note", "a.md", Some(""), None).unwrap(), "ergo://note/a.md", "빈 영역은 없는 것");
        assert_eq!(link_for("tab-hub", "task/abc-1", None, None).unwrap(), "ergo://hub/task/abc-1");
        assert!(link_for("tab-hub", "task/a.b", None, None).is_err());
        assert!(link_for("tab-note", "../x.md", None, None).is_err());
        assert!(link_for("tab-note", "/abs.md", None, None).is_err());
        for other in ["bar", "tab-settings", ""] {
            assert!(link_for(other, "a.md", None, None).is_err(), "{other}");
        }
    }

    #[test]
    fn pad_links_need_the_pad_folder_and_stay_inside_it() {
        assert_eq!(link_for("tab-pad", "/sync/pad/축/a.odpad", Some("r1"), None), Err(PAD_FOLDER_UNSET.into()), "폴더를 아직 정하지 않았다");
        let base = std::env::temp_dir().join(format!("ergo-links-padlinks-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let (folder, doc) = (base.as_path(), |rel: &str| base.join(rel).to_string_lossy().into_owned());
        assert_eq!(link_for("tab-pad", &doc("축/a.odpad"), Some("r1"), Some(folder)).unwrap(), "ergo://pad/%EC%B6%95/a.odpad#r1");
        assert_eq!(link_for("tab-pad", &doc("a.mdproj"), None, Some(folder)).unwrap(), "ergo://pad/a.mdproj");
        let outside = link_for("tab-pad", "/home/me/a.odpad", Some("r1"), Some(folder));
        assert!(outside.is_err_and(|e| e.contains("밖")), "패드 폴더 밖 계산서에는 링크를 내지 않는다");
        assert!(link_for("tab-pad", &doc("../x/a.odpad"), None, Some(folder)).is_err());
        assert!(link_for("tab-pad", &doc("a.md"), None, Some(folder)).is_err(), "패드 문서가 아니다");
        assert!(link_for("tab-pad", &doc(""), None, Some(folder)).is_err(), "폴더 자신");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// R0746 가6: 빈 화면 최근 목록 — 최근 수정 순·문서만(.odboard·.mdproj)·숨김 폴더와 바로 가기는 안 훑음·uri 는 폴더 기준 링크·폴더 미설정과 없어진 폴더
    #[test]
    fn recent_pad_docs_lists_newest_first_and_skips_hidden_and_links() {
        assert_eq!(recent_pad_docs(None, 8).unwrap()["folder_set"], json!(false));
        let base = tempfile::tempdir().unwrap();
        let f = base.path();
        std::fs::create_dir_all(f.join("축")).unwrap();
        std::fs::create_dir_all(f.join(".ergo")).unwrap();
        let set = |rel: &str, secs: u64| {
            let p = f.join(rel);
            std::fs::write(&p, "{}").unwrap();
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + secs);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        };
        set("오래된.odboard", 10);
        set("축/새것.odboard", 300);
        set("노드.mdproj", 200);
        set("축/보드.odboard", 100); // 프로젝트 보드도 패드 문서다
        set("보드.odboard.journal", 999); // 저널은 문서가 아니다
        set("메모.md", 999); // 패드 문서가 아니다
        set(".ergo/숨김.odboard", 999); // 숨김 폴더
        set("옛.odpad", 999); // 패드가 더 열지 않는 옛 계산서
        set("축/옛.ODPAD", 999);
        #[cfg(unix)]
        std::os::unix::fs::symlink(f.join("축"), f.join("바로가기")).unwrap(); // 링크는 따라가지 않는다
        let r = recent_pad_docs(Some(f), 8).unwrap();
        let names: Vec<&str> = r["docs"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["새것", "노드", "보드", "오래된"]);
        assert_eq!(r["total"], json!(4));
        assert_eq!(r["docs"][0]["uri"], json!("ergo://pad/%EC%B6%95/%EC%83%88%EA%B2%83.odboard"));
        assert_eq!(r["docs"][0]["rel"], json!("축/새것.odboard"));
        assert_eq!(r["docs"][1]["kind"], json!("mdproj"));
        assert_eq!(r["docs"][2]["kind"], json!("odboard"));
        assert_eq!(recent_pad_docs(Some(f), 2).unwrap()["docs"].as_array().unwrap().len(), 2, "limit");
        assert_eq!(recent_pad_docs(Some(f), 2).unwrap()["total"], json!(4), "total 은 limit 과 무관");
        assert!(parse(r["docs"][0]["uri"].as_str().unwrap()).is_ok(), "ergo_open 이 읽는다");
        assert_eq!(recent_pad_docs(Some(&f.join("없는폴더")), 8), Err(PAD_FOLDER_MISSING.into()));
    }

    /// 옛 계산서는 목록에서만 감춘다 — 파일은 그대로 있고, 이미 적힌 링크는 여전히 읽혀 패드의 안내까지 간다
    #[test]
    fn regression_old_sheets_are_hidden_from_recents_but_written_links_still_resolve() {
        let base = tempfile::tempdir().unwrap();
        let f = base.path();
        std::fs::write(f.join("옛.odpad"), "{}").unwrap();
        let r = recent_pad_docs(Some(f), 8).unwrap();
        assert_eq!((r["docs"].as_array().unwrap().len(), &r["total"]), (0, &json!(0)));
        let uri = pad_uri_for_file(Some(f), &f.join("옛.odpad").to_string_lossy()).unwrap();
        let Link::Pad { path, .. } = parse(&uri).unwrap() else { panic!("{uri}") };
        assert!(resolve_in(f, &[path]).unwrap().is_file());
    }

    /// R0746 가7: 노트 나무의 .odpad → 패드 폴더 안이면 링크, 밖·미설정·없어진 폴더·계산서 아님이면 None(노트가 파일 카드를 보임)
    #[test]
    fn pad_file_from_note_tree_opens_only_inside_the_pad_folder() {
        let base = tempfile::tempdir().unwrap();
        let f = base.path().join("패드");
        std::fs::create_dir_all(f.join("축")).unwrap();
        let inside = f.join("축").join("a.odpad").to_string_lossy().into_owned();
        assert_eq!(pad_uri_for_file(Some(&f), &inside).as_deref(), Some("ergo://pad/%EC%B6%95/a.odpad"));
        assert_eq!(pad_uri_for_file(None, &inside), None, "패드 폴더 미설정");
        assert_eq!(pad_uri_for_file(Some(&f), &base.path().join("밖.odpad").to_string_lossy()), None, "패드 폴더 밖");
        assert_eq!(pad_uri_for_file(Some(&f), &f.join("축").join("a.md").to_string_lossy()), None, "계산서가 아님");
        assert_eq!(pad_uri_for_file(Some(&f), "축/a.odpad"), None, "전체 경로가 아님");
        assert_eq!(pad_uri_for_file(Some(&base.path().join("없는폴더")), &inside), None, "없어진 폴더");
    }

    /// 결함 찾기 1회 3: 정해 둔 폴더가 없어졌으면 링크 복사·링크 열기가 같은 글로 거절하고, 없는 폴더 글자로 앞부분을 견주지 않는다
    #[test]
    fn a_vanished_pad_folder_is_refused_with_one_message() {
        let gone = std::env::temp_dir().join(format!("ergo-links-gone-{}", std::process::id()));
        assert!(!gone.exists());
        let doc = gone.join("축").join("a.odpad").to_string_lossy().into_owned();
        assert_eq!(link_for("tab-pad", &doc, Some("r1"), Some(&gone)), Err(PAD_FOLDER_MISSING.into()), "문서가 폴더 안인 듯 보여도 폴더가 없으면 거절");
        assert_eq!(resolve_in(&gone, &["축".to_string(), "a.odpad".to_string()]), Err(PAD_FOLDER_MISSING.into()));
    }

    /// 결함 찾기 1회 2: 끊긴 폴더(안 돌아오는 호출)는 상한 뒤 글로 알리고, 정상 호출은 값을 그대로 돌려준다
    #[test]
    fn calls_that_never_return_are_cut_off_with_a_message() {
        let limit = std::time::Duration::from_millis(60);
        assert_eq!(within_for(limit, || -> Result<u8, String> { Ok(7) }), Ok(7));
        assert_eq!(within_for(limit, || -> Result<u8, String> { Err("원래 오류".into()) }), Err("원래 오류".into()));
        let t0 = std::time::Instant::now();
        let stuck = within_for(limit, || -> Result<u8, String> {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            Ok(1)
        });
        assert_eq!(stuck, Err(PAD_FOLDER_STUCK.into()));
        assert!(t0.elapsed() < std::time::Duration::from_millis(1000), "상한에서 기다림을 끊는다: {:?}", t0.elapsed());
    }

    /// 패드 폴더 값: 시험 인자가 저장값보다 앞서고, 저장값은 바뀌면 곧바로 따른다
    #[test]
    fn pad_folder_forced_value_beats_the_saved_one_and_saved_changes_apply_at_once() {
        let pf = PadFolder::new(None, None);
        assert_eq!(pf.get(), None);
        pf.set_saved(Some("/a".into()));
        assert_eq!(pf.get(), Some(PathBuf::from("/a")), "저장값이 곧바로 반영");
        pf.set_saved(Some("/b".into()));
        assert_eq!(pf.get(), Some(PathBuf::from("/b")));
        pf.set_saved(None);
        assert_eq!(pf.get(), None, "지우면 곧바로 꺼진다");
        let forced = PadFolder::new(Some("/t".into()), Some("/a".into()));
        assert_eq!(forced.get(), Some(PathBuf::from("/t")), "--pad-folder 가 저장값보다 앞선다");
        forced.set_saved(Some("/c".into()));
        assert_eq!(forced.get(), Some(PathBuf::from("/t")));
        assert_eq!((forced.forced(), forced.saved()), (Some(PathBuf::from("/t")), Some(PathBuf::from("/c"))), "저장값은 따로 남는다");
        let none_forced = PadFolder::new(None, Some("/a".into()));
        assert_eq!(none_forced.forced(), None);
    }

    /// 대화 상자가 준 경로: 없는 폴더·파일·상대 경로·빈 경로·글자로 못 읽는 이름은 거절, 있는 폴더는 경로를 깎지 않고 그대로 받는다
    #[test]
    fn pad_folder_check_rejects_missing_files_relative_and_empty() {
        let base = std::env::temp_dir().join(format!("ergo-padfolder-{}", std::process::id()));
        let dir = base.join("패드 폴더");
        // 공백·따옴표가 이름 안에 든 폴더도 있다(깎으면 다른 폴더가 된다)
        let odd = base.join(" 앞뒤 공백 \"따옴표\" ");
        std::fs::create_dir_all(&dir).unwrap();
        let odd_ok = std::fs::create_dir_all(&odd).is_ok();
        std::fs::write(base.join("file.txt"), "x").unwrap();
        assert_eq!(PadFolder::check(&dir).unwrap(), dir);
        if odd_ok {
            assert_eq!(PadFolder::check(&odd).unwrap(), odd, "받은 경로는 깎지 않는다");
        }
        assert!(PadFolder::check(&base.join("없는")).is_err_and(|e| e.contains("찾을 수 없어요")), "없는 폴더");
        assert!(PadFolder::check(&base.join("file.txt")).is_err_and(|e| e.contains("폴더가 아니에요")), "파일");
        assert!(PadFolder::check(Path::new("패드/상대")).is_err_and(|e| e.contains("전체 경로")), "상대 경로");
        assert!(PadFolder::check(Path::new("")).is_err(), "빈 경로");
        assert!(PadFolder::check(Path::new("   ")).is_err_and(|e| e.contains("전체 경로")), "공백만이면 상대 경로 한 칸 — 깎아 빈 글자로 만들지 않는다");
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bad = base.join(std::ffi::OsStr::from_bytes(b"\xff\xfe-latin1"));
            assert!(std::fs::create_dir_all(&bad).is_ok());
            assert!(PadFolder::check(&bad).is_err_and(|e| e.contains("글자로 읽을 수 없어")), "글자가 아닌 이름은 저장할 수 없어 받지 않는다");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn relative_to_resolves_symlink_spelling_with_the_real_path() {
        let base = std::env::temp_dir().join(format!("ergo-links-{}", std::process::id()));
        let real = base.join("real");
        std::fs::create_dir_all(real.join("sub")).unwrap();
        std::fs::write(real.join("sub/a.odpad"), "{}").unwrap();
        // `..` 로 돌아간 표기: 글자 그대로는 접두어가 안 맞아도 실제 경로로는 폴더 안
        let spelled = real.join("sub/../sub/a.odpad");
        assert_eq!(relative_to(&real, &spelled).unwrap(), "sub/a.odpad");
        assert!(relative_to(&real.join("sub"), &real.join("sub/../a.odpad")).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn pending_links_queue_until_the_tab_is_ready_then_flow_straight() {
        let p = PendingLinks::default();
        let n1 = note("a.md", None);
        let n2 = note("b.md", Some("h"));
        let h = Link::Hub { kind: "task", id: "t1".into() };
        assert!(!p.send_or_queue(n1.clone(), None), "준비 전이면 세운다");
        assert!(!p.send_or_queue(n2.clone(), Some("축".into())));
        assert!(!p.send_or_queue(h.clone(), None));
        assert_eq!(p.mark_ready("note"), vec![(n1, None), (n2.clone(), Some("축".into()))], "받은 순서대로, 그 탭 것만(검색어도 같이)");
        assert!(p.mark_ready("note").is_empty(), "한 번 비우면 비어 있다");
        assert!(p.send_or_queue(n2, None), "준비된 탭은 바로 보낸다");
        assert!(!p.send_or_queue(Link::Hub { kind: "memo", id: "m".into() }, None), "다른 탭은 아직");
        assert_eq!(p.mark_ready("hub").len(), 2);
        assert!(p.mark_ready("pad").is_empty());
    }

    #[test]
    fn open_values_that_are_links_are_told_apart() {
        assert!(is_link("ergo://note/a.md"));
        assert!(is_link("ERGO://x"));
        assert!(!is_link("a.odpad"));
        assert!(!is_link("/ergo://a"));
        assert!(!is_link("ergo:/note"));
        let uris: Vec<String> = ["ergo://viewer/x", "ergo://hub/task/a", "ergo://note/b.md"].iter().map(|s| (*s).to_string()).collect();
        assert_eq!(first_tab(&uris), Some("hub"), "읽히는 첫 링크의 탭");
        assert_eq!(first_tab(&uris[..1]), None);
        assert_eq!(first_tab(&[]), None);
    }

    /// 도착 탭 id 는 tabs.json 에 있는 탭이어야 한다
    #[test]
    fn destinations_are_tabs_of_tabs_json() {
        let cfg: Value = serde_json::from_str(include_str!("../tabs.json")).unwrap();
        let ids: Vec<&str> = cfg["tabs"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
        for l in [note("a.md", None), Link::Pad { path: "a.odpad".into(), region: None }, Link::Hub { kind: "task", id: "a".into() }] {
            assert!(ids.contains(&l.tab()), "{}", l.tab());
        }
    }

    /// 결함 찾기 1회차 5: 윈도가 다르게 읽는 이름 — 끝 점·끝 공백·`..`+공백·장치 이름(확장자가 붙어도)
    #[test]
    fn windows_path_quirks_are_rejected() {
        for bad in [
            "ergo://note/a./b.md", "ergo://note/a%20/b.md", "ergo://note/x.md.", "ergo://note/x.md%20", "ergo://note/..%20/a.md", "ergo://note/.../a.md",
            "ergo://note/CON", "ergo://note/con.md", "ergo://note/a/PRN.txt", "ergo://note/AUX.tar.gz", "ergo://note/nul", "ergo://note/COM1.md", "ergo://note/com9", "ergo://note/LPT1.md", "ergo://note/lpt9.a.b",
            "ergo://pad/축/CON.odpad", "ergo://pad/NUL.mdproj", "ergo://note/CON%20.md",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        for good in ["ergo://note/COM0.md", "ergo://note/COM10.md", "ergo://note/CONSOLE.md", "ergo://note/.hidden.md", "ergo://note/a.b.md", "ergo://note/LPT.md"] {
            assert!(parse(good).is_ok(), "{good}");
        }
    }

    /// 결함 찾기 1회차 9 → 2회차 1: 보이는 글을 속이는 문자(방향 제어·폭 없는 공백·BOM·줄 구분자)만 거절하고, 이모지·이름에 쓰이는 ZWJ·변형 선택자·태그 문자·소프트 하이픈은 받는다
    #[test]
    fn deceiving_format_characters_are_rejected_but_emoji_joiners_are_not() {
        for c in ['\u{202E}', '\u{200B}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202D}', '\u{2066}', '\u{2069}', '\u{061C}', '\u{FEFF}', '\u{2028}', '\u{2029}'] {
            let enc = utf8_percent_encode(&c.to_string(), KEEP).to_string();
            assert!(parse(&format!("ergo://note/a{c}.md")).is_err(), "경로 {c:?}");
            assert!(parse(&format!("ergo://note/a{enc}.md")).is_err(), "경로(퍼센트) {c:?}");
            assert!(parse(&format!("ergo://note/a.md#x{c}")).is_err(), "제목 {c:?}");
            assert!(parse(&format!("ergo://note/a.md?vault=v{enc}")).is_err(), "볼트 이름 {c:?}");
            assert!(parse(&format!("ergo://pad/a{enc}.odpad#r{enc}")).is_err(), "패드 {c:?}");
        }
        for c in ['\u{200D}', '\u{200C}', '\u{FE0F}', '\u{E0067}', '\u{E007F}', '\u{00AD}', '\u{2060}'] {
            let enc = utf8_percent_encode(&c.to_string(), KEEP).to_string();
            for uri in [format!("ergo://note/a{c}b.md"), format!("ergo://note/a{enc}b.md"), format!("ergo://note/a.md#x{enc}"), format!("ergo://note/a.md?vault=v{enc}"), format!("ergo://pad/a{enc}.odpad#r{enc}")] {
                assert!(parse(&uri).is_ok(), "{c:?}: {uri}");
            }
        }
        // 👩‍🔧(ZWJ 이모지)·깃발(🏴 + 태그 문자)이 든 경로·볼트 이름은 링크 복사 왕복이 된다
        let woman = "\u{1F469}\u{200D}\u{1F527}";
        let flag = "\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
        let uri = link_for_vault("tab-note", &format!("{woman}/{flag}.md"), None, Some(&format!("{woman} 볼트")), None).unwrap();
        assert_eq!(parse(&uri), Ok(Link::Note { path: format!("{woman}/{flag}.md"), heading: None, vault: Some(format!("{woman} 볼트")) }));
        assert!(parse("ergo://note/한글.md#제목 하나").is_ok(), "보통 글은 그대로");
    }

    /// 결함 찾기 1회차 6: 스킴·앱 이름·허브 종류의 대소문자
    #[test]
    fn scheme_and_app_names_ignore_case() {
        assert_eq!(parse("ergo://NOTE/a.md"), Ok(note("a.md", None)));
        assert_eq!(parse("Ergo://Pad/a.ODPAD#r1"), Ok(Link::Pad { path: "a.ODPAD".into(), region: Some("r1".into()) }));
        assert_eq!(parse("ERGO://HUB/Task/x1"), Ok(Link::Hub { kind: "task", id: "x1".into() }));
        assert_eq!(first_tab(&["ergo://HUB/memo/m1".to_string()]), Some("hub"));
    }

    /// 결함 찾기 1회차 4: 폴더 안 심볼릭 링크가 폴더 밖을 가리키면 그 문서는 폴더 밖이다(이름이 아니라 실제 위치로)
    #[cfg(unix)]
    #[test]
    fn a_real_symlink_out_of_the_folder_is_outside() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("ergo-links-sym-{}", std::process::id()));
        let folder = base.join("pad");
        let outside = base.join("secret");
        std::fs::create_dir_all(folder.join("inside")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("x.odpad"), "{}").unwrap();
        std::fs::write(folder.join("inside/ok.odpad"), "{}").unwrap();
        symlink(&outside, folder.join("out")).unwrap(); // 폴더 안 이름, 밖 위치
        symlink(folder.join("inside"), folder.join("alias")).unwrap(); // 폴더 안 이름, 안 위치
        symlink(outside.join("x.odpad"), folder.join("file.odpad")).unwrap(); // 파일 링크
        // 링크 글자 만들기: 밖을 가리키면 거절, 안이면 이름 그대로
        assert!(relative_to(&folder, &folder.join("out/x.odpad")).is_err(), "폴더 밖 디렉터리 링크");
        assert!(relative_to(&folder, &folder.join("file.odpad")).is_err(), "폴더 밖 파일 링크");
        assert_eq!(relative_to(&folder, &folder.join("alias/ok.odpad")).unwrap(), "alias/ok.odpad");
        // 링크 열기: 같은 판정
        let parts = |s: &str| s.split('/').map(String::from).collect::<Vec<_>>();
        assert!(resolve_in(&folder, &parts("out/x.odpad")).is_err());
        assert!(resolve_in(&folder, &parts("file.odpad")).is_err());
        assert!(resolve_in(&folder, &parts("alias/ok.odpad")).is_ok());
        assert!(resolve_in(&folder, &parts("inside/ok.odpad")).is_ok());
        assert!(resolve_in(&folder, &parts("inside/none.odpad")).is_err(), "없는 파일");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 결함 찾기 1회차 2: 디스크 이름이 NFD 여도(맥에서 온 폴더·동기화) NFC 로 바뀐 링크가 찾는다
    #[test]
    fn nfd_names_on_disk_are_found_by_the_nfc_link() {
        let base = std::env::temp_dir().join(format!("ergo-links-nfd-{}", std::process::id()));
        let nfd_dir: String = "축".nfd().collect();
        let nfd_file: String = "지름.odpad".nfd().collect();
        assert_ne!(nfd_dir, "축");
        std::fs::create_dir_all(base.join(&nfd_dir)).unwrap();
        std::fs::write(base.join(&nfd_dir).join(&nfd_file), "{}").unwrap();
        let parts = vec!["축".to_string(), "지름.odpad".to_string()];
        let found = resolve_in(&base, &parts).unwrap();
        assert!(found.is_file(), "{found:?}");
        // 링크를 만들 때는 디스크 이름이 무엇이든 NFC 링크가 나온다
        let l = link_for("tab-pad", &found.to_string_lossy(), None, Some(&base)).unwrap();
        assert_eq!(l, "ergo://pad/%EC%B6%95/%EC%A7%80%EB%A6%84.odpad");
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 결함 찾기 1회차 1: 노트 링크에 볼트 이름 — 만들고 읽고, 없는 옛 꼴은 `vault: None`
    #[test]
    fn note_links_carry_the_vault_name() {
        let l = Link::Note { path: "설계/축.md".into(), heading: Some("하중".into()), vault: Some("내 볼트".into()) };
        let uri = l.to_uri();
        assert_eq!(uri, "ergo://note/%EC%84%A4%EA%B3%84/%EC%B6%95.md?vault=%EB%82%B4%20%EB%B3%BC%ED%8A%B8#%ED%95%98%EC%A4%91");
        assert_eq!(parse(&uri), Ok(l));
        assert_eq!(parse("ergo://note/a.md?vault=V"), Ok(Link::Note { path: "a.md".into(), heading: None, vault: Some("V".into()) }));
        assert_eq!(parse("ergo://note/a.md"), Ok(note("a.md", None)), "옛 꼴은 볼트 없음");
        for bad in ["ergo://note/a.md?", "ergo://note/a.md?vault=", "ergo://note/a.md?x=1", "ergo://note/a.md?vault=a&b=c", "ergo://note/a.md?vault=%00", "ergo://note/a.md?vault=a%E2%80%AEb"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert_eq!(link_for_vault("tab-note", "a.md", None, Some("V"), None).unwrap(), "ergo://note/a.md?vault=V");
        assert_eq!(link_for_vault("tab-note", "a.md", Some("h"), Some(""), None).unwrap(), "ergo://note/a.md#h", "빈 볼트 이름은 없는 것");
        assert_eq!(link_for_vault("tab-hub", "task/t-1", None, Some("V"), None).unwrap(), "ergo://hub/task/t-1", "볼트는 노트 링크에만");
        assert!(l_payload_has_vault());
    }

    fn l_payload_has_vault() -> bool {
        Link::Note { path: "a.md".into(), heading: None, vault: Some("V".into()) }.payload(None).is_some_and(|p| p["vault"] == json!("V"))
    }

    #[test]
    fn find_rides_beside_the_link_and_is_cleaned() {
        // 검색어는 링크 글자가 아니라 알림 값에 따로 실린다(R0745) — 링크 글자는 그대로
        let n = Link::Note { path: "a.md".into(), heading: None, vault: None };
        assert!(n.payload(None).is_some_and(|p| p.get("find").is_none()), "없으면 칸을 두지 않는다");
        assert_eq!(n.payload(Some("축 지름")).unwrap()["find"], json!("축 지름"));
        assert_eq!(n.to_uri(), "ergo://note/a.md");
        let h = Link::Hub { kind: "task", id: "t1".into() };
        assert_eq!(h.payload(Some("x")).unwrap()["find"], json!("x"));
        assert!(Link::Pad { path: "a.odpad".into(), region: None }.payload(Some("x")).is_none(), "패드는 열기 대기열로 간다");
        assert_eq!(clean_find(Some("  축 지름 ".into())).as_deref(), Some("축 지름"));
        assert_eq!(clean_find(Some("   ".into())), None);
        assert_eq!(clean_find(None), None);
        assert_eq!(clean_find(Some("a\u{0}b".into())), None, "제어 문자");
        assert_eq!(clean_find(Some("a\u{202e}b".into())), None, "방향 제어");
        assert_eq!(clean_find(Some("가".repeat(300))).unwrap().chars().count(), 200, "200자까지");
    }

    // ---- 2단계: ergo_task_new 입력 검사 ----------------------------------------------------------------
    fn tl(uri: &str, title: &str) -> TaskLink {
        TaskLink { uri: uri.into(), title: title.into() }
    }

    #[test]
    fn task_args_trims_the_title_and_rewrites_links_the_way_to_uri_does() {
        let (t, n, l) = task_args("  축 지름 확인  ", "본문\n둘째 줄", &[tl("ERGO://Pad/축/a.odpad#r1", " d =  42.3\tmm "), tl("ergo://hub/task/t-1", "")]).unwrap();
        assert_eq!((t.as_str(), n.as_str()), ("축 지름 확인", "본문\n둘째 줄"));
        assert_eq!(l[0], ("ergo://pad/%EC%B6%95/a.odpad#r1".to_string(), "d = 42.3 mm".to_string()), "껍데기 글자로 고쳐 쓰고 이름표 공백을 정리");
        assert_eq!(l[1], ("ergo://hub/task/t-1".to_string(), "허브".to_string()), "이름표가 비면 앱 이름");
    }

    #[test]
    fn task_args_refuses_what_the_hub_would_refuse_before_calling_it() {
        let ok = tl("ergo://note/a.md", "a");
        assert!(task_args("   ", "", &[]).unwrap_err().contains("제목"));
        assert!(task_args(&"가".repeat(201), "", &[]).unwrap_err().contains("200자"));
        assert!(task_args(&"가".repeat(200), "", &[]).is_ok());
        assert!(task_args("a\u{0}b", "", &[]).unwrap_err().contains("쓸 수 없는"));
        assert!(task_args("a\u{202E}b", "", &[]).unwrap_err().contains("쓸 수 없는"), "방향 제어 문자");
        assert!(task_args("a\nb", "", &[]).is_err(), "제목은 한 줄");
        assert!(task_args("a", &"x".repeat(20_001), &[]).unwrap_err().contains("20000자"));
        assert!(task_args("a", "줄\r\n탭\t", &[]).is_ok(), "메모에는 줄바꿈·탭을 쓴다");
        assert!(task_args("a", "x\u{7}", &[]).is_err());
        assert!(task_args("a", "", &vec![ok.clone(); 20]).is_ok(), "같은 링크 20개는 하나로 합쳐 통과");
        assert!(task_args("a", "", &vec![ok; 21]).unwrap_err().contains("20개"), "넘는 입력은 합치기 전에 거절");
        let many: Vec<TaskLink> = (0..21).map(|i| tl(&format!("ergo://note/{i}.md"), "n")).collect();
        assert!(task_args("a", "", &many).unwrap_err().contains("20개"));
        for bad in ["https://a.b/c", "ergo://viewer/a.dwg", "ergo://note/../x.md", "ergo://hub/task/a.b", "javascript:alert(1)"] {
            assert!(task_args("a", "", &[tl(bad, "x")]).is_err(), "{bad}");
        }
        assert!(task_args("a", "", &[tl("ergo://note/a.md", "a\u{200B}b")]).is_err(), "이름표의 보이지 않는 글자");
    }

    #[test]
    fn task_args_keeps_one_row_per_link_and_cuts_a_long_name() {
        let (_, _, l) = task_args("a", "", &[tl("ergo://note/a.md", "처음"), tl("ergo://NOTE/a.md", "나중"), tl("ergo://note/b.md", &"가".repeat(300))]).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].1, "처음");
        assert_eq!(l[1].1.chars().count(), 200);
    }

    #[test]
    fn capped_for_reports_the_given_message_when_the_work_is_too_slow() {
        let started = std::time::Instant::now();
        let r: Result<(), String> = capped_for(std::time::Duration::from_millis(80), "느려요", || {
            std::thread::sleep(std::time::Duration::from_millis(800));
            Ok(())
        });
        assert_eq!(r, Err("느려요".to_string()));
        assert!(started.elapsed() < std::time::Duration::from_millis(600));
        assert_eq!(capped_for(std::time::Duration::from_millis(500), "느려요", || Ok(7)), Ok(7));
    }

    /// R0739: 요청함·자료실을 걷었으므로 그 링크는 알 수 없는 앱이다(오류 글에 남은 앱 이름만 나온다)
    #[test]
    fn inbox_and_library_links_are_gone() {
        for old in ["ergo://inbox/20261205-143012-a3f9", "ergo://library/it-0badf00d", "ergo://library/it-0badf00d#값"] {
            let e = parse(old).unwrap_err();
            assert!(e.contains("알 수 없는 앱") && e.contains("note·pad·hub"), "{old}: {e}");
        }
    }
}
