//! 디자이너 동기화의 패드 영역(R0739 4d, `docs/연동.md` 5절·§24) — 선 위 경로 앞머리 `pad/docs/`(계산서 폴더)와 `pad/lib/`(표 라이브러리·서식·내 선정기), 갈래 둘이 영역 둘이다.
//! 둘은 같은 구조체(`PadFilesArea`)이고 `Kind` 로 경로 규칙·충돌 사본·한꺼번에 사라짐 규칙이 갈린다. 파일은 **바이트 그대로** 올리고 받는다(JSON 으로 다시 쓰지 않는다) —
//! 엔진이 다루는 값은 `{"b64": "<바이트의 base64>"}` 이고 `canonical_bytes` 가 그 바이트를 돌려준다(`base_mark` 가 `state.json` 에 표식만 남기는 이진 영역).
//!
//! - **계산서(`Kind::Docs`)**: 패드 폴더(껍데기가 `PadFolder` 로 정한 한 폴더 — 한 볼트가 있으면 `<볼트>/패드`) 안의 `.odpad`·`.odboard`(프로젝트 보드)·`.mdproj` 와 그 곁 그림 자산 `<이름>.assets/<sha256 64자>`(문서가 이름 대신 id 로 가리켜, 문서만 가면 그림이 깨진다). 프로젝트 보드의 그림 폴더는 `<이름>.odboard.assets/` 로 같은 이름 계산서의 `<이름>.assets/` 와 따로 있다(패드 `assets::dir_of` 와 같다).
//!   하위 폴더를 따라가고(깊이 16), 점으로 시작하는 폴더·파일(`.trash`·`.ergo`·임시 파일)·바로 가기는 올리지 않는다. **저널(`*.odpad.journal`·`*.odboard.journal`)·`.results.json` 은 기기 전용**이라 이 목록에 없다.
//!   - 합치지 않는다: 양쪽이 고쳤으면 원격 판을 받고 내 판은 `이름 (충돌 <기기> YYYY-MM-DD HH-MM).odpad` 로 옆에 남긴다(같은 이름이 있으면 ` 2`…) — 곁 그림 폴더(`이름.assets/`)도 같이 복사한다. 영역 배열을 id 로 합치면 다른 기기의 `fresh_id` 가 겹쳐 엉뚱한 문서가 된다.
//!   - 원격에서 지운 파일은 `<패드 폴더>/.trash/<같은 상대 경로>` 로 옮긴다(되살릴 수 있다). 그 자리가 막혀 있으면(같은 이름 파일·폴더 자리에 파일) 다른 이름으로, 그래도 안 되면 그 파일 하나만 건너뛰고 알린다.
//!   - **열려 있는 계산서는 받지도 지우지도 않고 미룬다**(`busy` — 패드는 열린 문서를 바깥 변경으로 다시 읽지 못한다). 열린 계산서의 곁 그림 자산도 같다. 남은 저널만 있고 열려 있지 않으면 열림이 아니다(패드가 다음에 열 때 저널 머리의 바탕으로 복구한다).
//!   - 한 파일 20 MiB 를 넘으면 올리지도 받지도 않고 `Report::oversize` 로 알린다. 한꺼번에 사라짐은 **노트 규칙**(`mass_relaxed`): 같은 내용의 새 파일은 옮김으로 빼고 알던 파일 20개 미만이면 전부 사라질 때만 멈춘다.
//! - **표·서식·내 선정기(`Kind::Lib`)**: 앱 자료 폴더(`<볼트>/.ergo/pad` 또는 옛 자리 `%LOCALAPPDATA%\app.odyssey.pad`) 안의 `library/**.csv`·`templates/<이름>.odpad`·`mysel/<id>.mdsel`·`mysel/<id>/pdf/<이름>.pdf`.
//!   팩·믿는 키·저널·화면 상태·`replaced/`(밀려난 판)는 이 목록에 없다. 충돌 사본은 표·서식만 옆에 만들고(내 선정기 id 규칙에 맞지 않는 이름이라) 선정기는 엔진의 `conflicts/` 로 남긴다. 한꺼번에 사라짐은 허브 규칙(3개 이상에서 절반 넘게).
//! - 갈래(`scopes`)에 **자료 폴더의 신원**(경로 글자의 해시)을 넣는다 — 켬·끔·다른 폴더로 바뀜이면 엔진이 이 영역의 기록을 버리고 처음부터 견준다(`forget_on_scope_change`) — 새 폴더에 없는 옛 폴더의 파일이 '지워짐'으로 서버에서 지워지지 않게.
//!   폴더에 닿지 못할 때(드라이브 끊김)는 영역이 쉬고(경로를 모른다 — 아무것도 올리지·지우지 않는다) 커서를 붙든다(`stalled`) — 닿으면 이어서 받는다. 닿는지 보는 일은 시간 상한이 있다(끊긴 네트워크 폴더가 맞춤을 붙잡지 않게).
//!   껍데기가 '정해 둔 볼트에 닿지 못해 옛 자리로 열렸다'고 알리면(`with_hold`) 폴더 자리를 모르는 채로 같은 식으로 쉰다 — 옛 자리를 새 신원으로 서버와 견주지 않는다.
//! - 훑기(`listing`): 읽지 못한 폴더는 '지웠다'가 아니고(`Listing::unreadable`), 경로 규칙에 안 맞아 못 올리는 계산서는 '못 올린 파일'로 알리며 사라진 것으로 세지 않는다(`Listing::unsynced`).
//!   대상 파일(규칙에 맞는 것)이 2만 개를 넘거나 폴더가 너무 크면 영역이 이번에는 쉰다(`rested` — 잘린 목록으로 지움을 셈하지 않는다). 파일은 지문(크기·수정 시각·inode)이 같으면 다시 읽지 않는다(`stamp`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};

use super::area::{base_mark_matches, base_mark_of, is_base_mark, Area, Listing, Merge, Unreadable};
use super::crypto::{b64_decode, b64_encode, random_bytes, to_hex};
use super::merge::Merged;
use super::{ErrKind, SyncError};

pub const DOCS_PREFIX: &str = "pad/docs/";
pub const LIB_PREFIX: &str = "pad/lib/";
/// 한 파일 상한 — 이보다 큰 것은 올리지도 받지도 않는다(20 MiB, 설계 5.3)
pub const MAX_FILE: usize = 20 * 1024 * 1024;
/// 서버 본문 상한 — 큰 파일 하나 + 암호 덧붙임·변경 목록 답
const MAX_BODY: u64 = MAX_FILE as u64 + (1 << 20);
/// 올리는 깊이(폴더 단계) — 이보다 깊은 계산서는 '못 올린 파일'이다
const MAX_DEPTH: usize = 16;
/// 계산서 폴더를 훑는 깊이 — 못 올리는 깊은 계산서도 알리려고 `MAX_DEPTH` 보다 더 내려가되, 끊긴 네트워크 폴더·고리가 붙잡지 않게 끊는다
const WALK_DEPTH: usize = 48;
/// 대상 파일 수 상한 — 넘으면 영역이 이번에는 쉰다(대상이 아닌 파일은 세지 않는다)
const MAX_ITEMS: usize = 20_000;
/// 훑으며 본 항목(대상 아닌 것 포함) 상한 — 폴더 안에 수십만 개의 다른 파일이 있어도 한 맞춤이 끝나지 않는 일이 없게
const MAX_VISITED: usize = 400_000;
/// 경로 전체(영역 안, 바이트)와 조각 하나의 상한 — 운영체제 한도에 가깝게(조각은 파일 이름 255바이트). 임시·휴지통·충돌 사본 이름은 이 안에 들게 줄여 만든다
const MAX_REL: usize = 1000;
const MAX_SEG: usize = 255;
/// '못 올린 파일' 목록 상한(보고가 끝없이 길어지지 않게)
const MAX_UNSYNCED: usize = 5_000;
/// 폴더에 닿는지 보는 일을 기다리는 상한 — 끊긴 네트워크 폴더가 맞춤을 붙잡지 않게
const REACH_LIMIT: Duration = Duration::from_secs(5);
/// 방금 바뀐 파일(이 시간 안)은 지문을 믿지 않는다 — 수정 시각이 거칠면 같은 시각에 두 번 바뀐 것을 못 가린다
const STAMP_SETTLE: Duration = Duration::from_secs(2);
/// 휴지통 폴더 이름 — 점으로 시작해 목록에서 빠진다
pub const TRASH: &str = ".trash";

/// `f` 를 다른 스레드에서 돌리고 `limit` 안에 안 끝나면 None — 멈춘 스레드는 그대로 두고 기다림만 끊는다(끊긴 네트워크 폴더에 닿는 호출용)
pub fn within<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(limit).ok()
}

/// 어느 파일이 열려 있는지 묻는 길 — 껍데기가 `ergo_pad_plugin::is_open` 으로 채운다(절대 경로를 받는다)
#[derive(Clone)]
pub struct OpenCheck(Arc<dyn Fn(&Path) -> bool + Send + Sync>);

impl OpenCheck {
    pub fn new(f: impl Fn(&Path) -> bool + Send + Sync + 'static) -> OpenCheck {
        OpenCheck(Arc::new(f))
    }

    fn is_open(&self, p: &Path) -> bool {
        (self.0)(p)
    }
}

impl std::fmt::Debug for OpenCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OpenCheck")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Docs,
    Lib,
}

pub struct PadFilesArea {
    kind: Kind,
    root: Option<PathBuf>,
    on: bool,
    open: Option<OpenCheck>,
    /// 껍데기가 알린 '자리를 모른다' 까닭(정해 둔 볼트에 닿지 못해 옛 자리로 열림) — 있으면 켜 있어도 쉰다
    hold: Option<String>,
    /// 이번 훑기에서 쉬게 된 까닭(`rested`)
    rest: Mutex<Option<String>>,
    /// 폴더에 닿는지(한 번만 본다 — 경로마다 묻지 않게)
    reach: OnceLock<bool>,
}

fn local_err(msg: impl Into<String>) -> SyncError {
    SyncError::new(ErrKind::Local, msg)
}

// ---------- 경로 규칙 ----------

/// 윈도 예약 장치 이름인가 — 첫 점 앞 줄기(끝 공백 뺌, 대문자)로 본다. `COM¹²³`·`LPT¹²³`·`CONIN$`·`CONOUT$`·`CLOCK$` 도 윈도는 장치로 연다
fn is_device_name(stem: &str) -> bool {
    let stem = stem.trim_end().to_ascii_uppercase();
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$") {
        return true;
    }
    let cs: Vec<char> = stem.chars().collect();
    cs.len() == 4 && matches!(cs[..3].iter().collect::<String>().as_str(), "COM" | "LPT") && matches!(cs[3], '1'..='9' | '¹' | '²' | '³')
}

/// 눈속임에 쓰는 보이지 않는 글자 — 방향 제어(U+202A~202E·2066~2069)와 폭 없는 글자(U+200B~200D·2060·FEFF)
fn is_invisible(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}')
}

/// 경로 조각 하나 — 윈도에서도 쓸 수 있는 이름이어야 한다(다른 기기가 윈도일 수 있다). 점으로 시작하는 이름은 숨김(휴지통·임시·`.ergo`)이라 싣지 않는다
fn seg_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_SEG
        && !s.starts_with(['.', ' '])
        && !s.ends_with(['.', ' '])
        && !is_device_name(s.split('.').next().unwrap_or_default())
        && !s.chars().any(|c| c.is_control() || is_invisible(c) || "<>:\"/\\|?*".contains(c))
}

fn has_ext(name: &str, ext: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, e)| !stem.is_empty() && e.eq_ignore_ascii_case(ext))
}

/// 패드 영역이 올리는 계산서 확장자 — 계산서 `.odpad`·프로젝트 보드 `.odboard`(보드 0단계 — 판 파일이 노트 영역으로 새지 않게 소유 규칙을 같이 둔다)·옛 `.mdproj`
const DOC_EXTS: [&str; 3] = ["odpad", "odboard", "mdproj"];

fn is_doc_name(name: &str) -> bool {
    DOC_EXTS.iter().any(|ext| has_ext(name, ext))
}

/// 내 선정기 id(`pad-app` 의 `mysel::id_ok` 와 같다 — 파일 이름이 된다)
fn mysel_id_ok(id: &str) -> bool {
    id.len() <= 64 && id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) && seg_ok(id)
}

/// 그림 자산 id — 소문자 sha256 16진 64자(`pad-core` 의 `image::is_asset_id`)
fn asset_id_ok(name: &str) -> bool {
    name.len() == 64 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// 문서 `path` 의 곁 그림 폴더 경로 — 패드 `pad_file::assets::dir_of` 와 같은 규칙(보드 `.odboard` 만 파일 이름 전체 + `.assets`).
fn assets_dir_of(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("odboard")) {
        let mut name = path.as_os_str().to_owned();
        name.push(".assets");
        return PathBuf::from(name);
    }
    path.with_extension("assets")
}

/// 그림 폴더 이름(`<줄기>.assets`)의 주인 계산서 파일 이름인가 — 보드는 줄기 자체가 `….odboard` 인 파일이고(`<이름>.odboard.assets`), 그 밖은 줄기에 `.odpad`·`.mdproj` 를 붙인 파일이다. 확장자 대소문자는 가리지 않는다.
fn owns_assets(stem: &str, file: &str) -> bool {
    if file == stem {
        return has_ext(file, "odboard");
    }
    // 줄기가 `.odboard` 로 끝나는 그림 폴더는 판의 것이다 — `x.odboard.odpad` 같은 계산서는 주인으로 받지 않는다(같은 폴더를 나눠 쓰지 않게).
    if has_ext(stem, "odboard") {
        return false;
    }
    file.rsplit_once('.').is_some_and(|(st, ex)| st == stem && ["odpad", "mdproj"].iter().any(|d| ex.eq_ignore_ascii_case(d)))
}

fn is_asset(segs: &[&str]) -> bool {
    segs.len() >= 2 && segs[segs.len() - 2].len() > ".assets".len() && has_ext(segs[segs.len() - 2], "assets") && asset_id_ok(segs[segs.len() - 1])
}

/// 이름·길이 규칙 — 경로 전체와 조각마다(윈도·긴 이름에서도 쓸 수 있어야 한다)
fn names_ok(rel: &str) -> bool {
    rel.len() <= MAX_REL && !rel.contains('\\') && rel.split('/').all(seg_ok)
}

/// 모양 규칙 — 이 갈래가 올리는 종류의 파일이 놓일 자리(확장자·폴더 구조·깊이). 이름 규칙(`names_ok`)과 따로 보아, 모양은 맞는데 이름이 안 맞는 것을 '못 올린 파일'로 알린다
fn shape_ok(kind: Kind, rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    if segs.iter().any(|s| s.is_empty()) || segs.len() > MAX_DEPTH + 1 {
        return false;
    }
    let last = segs[segs.len() - 1];
    match kind {
        Kind::Docs => is_doc_name(last) || is_asset(&segs),
        Kind::Lib => match segs[0] {
            "library" => segs.len() >= 2 && segs.len() <= 6 && has_ext(last, "csv"),
            "templates" => segs.len() == 2 && has_ext(last, "odpad"),
            "mysel" => match segs.len() {
                2 => last.strip_suffix(".mdsel").is_some_and(mysel_id_ok),
                4 => mysel_id_ok(segs[1]) && segs[2] == "pdf" && has_ext(last, "pdf"),
                _ => false,
            },
            _ => false,
        },
    }
}

/// 영역 안 경로가 이 갈래의 규칙에 맞는가(서버가 준 경로도 이 검사를 통과해야 디스크에 닿는다)
pub fn rel_ok(kind: Kind, rel: &str) -> bool {
    names_ok(rel) && shape_ok(kind, rel)
}

/// 계산서 폴더 안에서 패드 영역이 올릴 **종류의 자리**인가 — 확장자(`.odpad`·`.odboard`·`.mdproj`)나 곁 그림 폴더 모양(`<이름>.assets/<sha256 64자>`)이 맞고, 빈 조각·점으로 시작하는 조각(숨김)이 없다.
/// 이름 규칙·길이·깊이는 보지 않는다 — 이름이 잘못된 계산서도 패드 몫이라, 패드가 '동기화 안 됨'으로 알린다(`rel_ok` 와 달리 올릴 수 있는지는 따로 본다)
fn doc_place(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    if segs.iter().any(|s| s.is_empty() || s.starts_with('.')) {
        return false;
    }
    let last = segs[segs.len() - 1];
    is_doc_name(last) || is_asset(&segs)
}

/// 노트 영역이 패드 영역에 맡기는 경로인가 — 패드 폴더(볼트 안) 아래에서 패드 영역이 맡는 **자리**: 계산서 파일·곁 그림 자산(이름·깊이가 잘못돼도 — 올리지 못하면 패드가 '동기화 안 됨'으로 알린다)·기기 전용 곁 파일(저널·`.results.json`)·휴지통.
/// 노트가 올리면 윈도에서 쓸 수 없는 이름이 쓰기 실패·대체 스트림이 되고 지움으로 퍼질 수 있어, 이런 이름을 노트가 보통 파일로 올리지 않는다(R0739 4d 2회차).
/// 노트 웹의 `padOwned`(`apps/note/web/js/sync.js`)와 같은 규칙이다(두 곳의 시험이 같은 표를 본다). `rel` 은 패드 폴더 기준 경로(`/` 구분)
pub fn owned_by_pad_docs(rel: &str) -> bool {
    let segs: Vec<&str> = rel.split('/').collect();
    let last = segs.last().copied().unwrap_or("");
    let lower = last.to_lowercase();
    segs.iter().any(|s| *s == TRASH) || lower.ends_with(".odpad.journal") || lower.ends_with(".odboard.journal") || lower.ends_with(".mdproj.journal") || lower.ends_with(".results.json") || doc_place(rel)
}

/// 폴더 신원 — 경로 글자의 해시 앞 8글자(`state.json` 의 갈래 항목에 적힌다)
fn identity(root: &Path) -> String {
    hash8(&root.to_string_lossy())
}

pub(super) fn hash8(s: &str) -> String {
    use sha2::{Digest, Sha256};
    to_hex(&Sha256::digest(s.as_bytes()))[..8].to_string()
}

fn bytes_of(v: &Value) -> Vec<u8> {
    v.get("b64").and_then(Value::as_str).and_then(b64_decode).unwrap_or_default()
}

fn value_of(bytes: &[u8]) -> Value {
    json!({ "b64": b64_encode(bytes) })
}

/// 기기 이름에서 파일 이름에 못 쓰는 글자와 노트의 충돌 사본 표시가 헷갈려 하는 글자를 뺀다
fn device_label(device: &str) -> String {
    let d: String = device.chars().filter(|c| !c.is_control() && !is_invisible(*c) && !"<>:\"|?*\\/()[]#^".contains(*c)).take(32).collect();
    let d = d.trim().to_string();
    if d.is_empty() { "기기".to_string() } else { d }
}

/// 훑는 동안 모으는 것
#[derive(Default)]
struct Walk {
    paths: Vec<String>,
    unsynced: Vec<String>,
    unreadable: Vec<String>,
    /// 지금까지 만난 대상 파일 수(`MAX_ITEMS` 와 견준다)와 본 항목 수(`MAX_VISITED`)
    targets: usize,
    visited: usize,
    /// 상한을 넘어 훑기를 그만뒀다 — 까닭
    over: Option<String>,
}

impl PadFilesArea {
    /// 계산서 폴더(`root` = 패드 폴더, 없으면 이 영역은 쉰다). `on` 이 꺼져 있어도 쉰다
    pub fn docs(root: Option<PathBuf>, on: bool, open: Option<OpenCheck>) -> PadFilesArea {
        PadFilesArea::new(Kind::Docs, root, on, open)
    }

    /// 앱 자료 폴더(`root` = 표 라이브러리·서식·내 선정기의 부모)
    pub fn lib(root: Option<PathBuf>, on: bool) -> PadFilesArea {
        PadFilesArea::new(Kind::Lib, root, on, None)
    }

    fn new(kind: Kind, root: Option<PathBuf>, on: bool, open: Option<OpenCheck>) -> PadFilesArea {
        PadFilesArea { kind, root, on, open, hold: None, rest: Mutex::new(None), reach: OnceLock::new() }
    }

    /// 껍데기가 '자리를 모른다'고 알렸다(정해 둔 볼트에 닿지 못해 옛 자리로 열림) — 켜 있어도 쉬고 커서를 붙든다. None 이면 영향 없다
    pub fn with_hold(mut self, why: Option<String>) -> PadFilesArea {
        self.hold = why;
        self
    }

    /// 지금 맞출 수 있는가 — 켜 있고 폴더에 닿는다(계산서는 폴더가 있어야 하고, 앱 자료는 폴더나 그 부모가 있으면 쓸 때 만든다). 닿는지 보는 일은 시간 상한이 있고(`REACH_LIMIT`) 이 영역은 한 번만 본다
    fn reachable(&self) -> bool {
        *self.reach.get_or_init(|| {
            let Some(r) = self.root.clone() else { return false };
            let kind = self.kind;
            within(REACH_LIMIT, move || match kind {
                Kind::Docs => r.is_dir(),
                Kind::Lib => r.is_dir() || r.parent().is_some_and(Path::is_dir),
            })
            .unwrap_or(false)
        })
    }

    fn walk_depth(&self) -> usize {
        match self.kind {
            Kind::Docs => WALK_DEPTH,
            Kind::Lib => MAX_DEPTH,
        }
    }

    /// 올리지 못하지만 이 갈래가 올릴 종류의 파일 — 이름·깊이가 안 맞아 못 올린 것(알린다, 사라진 것으로 세지 않는다)
    fn unsynced_like(&self, rel: &str) -> bool {
        match self.kind {
            Kind::Docs => doc_place(rel),
            Kind::Lib => shape_ok(Kind::Lib, rel),
        }
    }

    fn rest_reason(&self) -> Option<String> {
        self.rest.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn active(&self) -> bool {
        self.on && self.hold.is_none() && self.reachable() && self.rest_reason().is_none()
    }

    fn root(&self) -> &Path {
        self.root.as_deref().unwrap_or_else(|| Path::new(""))
    }

    fn wire(&self, rel: &str) -> String {
        format!("{}{rel}", self.prefix())
    }

    /// 폴더 안 실제 경로 — 위쪽 폴더 중 바로 가기(심볼릭 링크)가 있으면 폴더 밖으로 나갈 수 있어 거절한다
    fn real(&self, rel: &str) -> Result<PathBuf, Unreadable> {
        let mut p = self.root().to_path_buf();
        let segs: Vec<&str> = rel.split('/').collect();
        for (i, s) in segs.iter().enumerate() {
            p.push(s);
            if i + 1 < segs.len() {
                match std::fs::symlink_metadata(&p) {
                    Ok(m) if m.file_type().is_symlink() || !m.is_dir() => return Err(Unreadable),
                    _ => {}
                }
            }
        }
        Ok(p)
    }

    fn walk(&self, dir: &Path, rel: &str, depth: usize, w: &mut Walk) {
        let rd = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            // 앱 자료의 세 폴더는 아직 없을 수 있다 — 없는 것은 비어 있는 것이다. 그 밖의 오류(권한·입출력)는 '읽지 못함'이라 그 안의 기록을 지웠다고 세지 않는다
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && depth > 0 => return,
            Err(_) => {
                w.unreadable.push(rel.to_string());
                return;
            }
        };
        for e in rd {
            let Ok(e) = e else {
                w.unreadable.push(rel.to_string());
                continue;
            };
            w.visited += 1;
            if w.visited > MAX_VISITED {
                w.over = Some(format!("폴더 안 항목이 {MAX_VISITED}개를 넘어 훑기를 마치지 못했어요."));
                return;
            }
            let name = e.file_name();
            let Some(n) = name.to_str() else {
                // 글자로 읽히지 않는 이름 — 올릴 수 없다(계산서 모양이면 못 올린 파일로 알린다)
                let lossy = name.to_string_lossy();
                if self.kind == Kind::Docs && is_doc_name(&lossy) && w.unsynced.len() < MAX_UNSYNCED {
                    w.unsynced.push(if rel.is_empty() { lossy.into_owned() } else { format!("{rel}/{lossy}") });
                }
                continue;
            };
            if n.starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else {
                w.unreadable.push(rel.to_string());
                continue;
            };
            let child = if rel.is_empty() { n.to_string() } else { format!("{rel}/{n}") };
            if ft.is_dir() {
                if depth < self.walk_depth() {
                    self.walk(&e.path(), &child, depth + 1, w);
                    if w.over.is_some() {
                        return;
                    }
                } else {
                    w.unreadable.push(child); // 너무 깊다 — 그 안의 기록은 지웠다고 세지 않는다
                }
            } else if ft.is_file() || ft.is_symlink() {
                // 바로 가기도 목록에 넣는다 — `read` 가 읽을 수 없는 것으로 돌려 엔진이 '지워짐'으로 세지 않는다(서버에서 지우지 않는다)
                if rel_ok(self.kind, &child) {
                    w.targets += 1;
                    if w.targets > MAX_ITEMS {
                        w.over = Some(format!("동기화할 파일이 {MAX_ITEMS}개를 넘어 훑기를 마치지 못했어요."));
                        return;
                    }
                    w.paths.push(child);
                } else if self.unsynced_like(&child) {
                    if w.unsynced.len() >= MAX_UNSYNCED {
                        w.over = Some(format!("올리지 못하는 파일이 {MAX_UNSYNCED}개를 넘어 훑기를 마치지 못했어요."));
                        return;
                    }
                    w.unsynced.push(child);
                }
            }
        }
    }

    /// 파일을 임시 이름으로 쓰고 바꿔 끼운다 — 임시 이름은 점으로 시작하고 `.odtmp` 로 끝나 목록·노트 동기화에 안 잡힌다(노트의 `isTempName` 꼴 `.<이름>.<uuid>.odtmp`, 이름은 앞 40글자만)
    fn put_bytes(&self, rel: &str, p: &Path, bytes: &[u8], check_expect: &dyn Fn() -> bool) -> Result<bool, SyncError> {
        use std::io::Write;
        let parent = p.parent().ok_or_else(|| local_err(format!("{} 의 폴더를 알 수 없어요.", self.wire(rel))))?;
        std::fs::create_dir_all(parent).map_err(|e| local_err(format!("{} 의 폴더를 만들지 못했어요: {e}", self.wire(rel))))?;
        let tmp = tmp_path(parent, &p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
        let fail = |e: std::io::Error| local_err(format!("{} 를 쓰지 못했어요: {e}", self.wire(rel)));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(fail)?;
        let done = f.write_all(bytes).and_then(|()| f.sync_all());
        drop(f);
        if let Err(e) = done {
            let _ = std::fs::remove_file(&tmp);
            return Err(fail(e));
        }
        // 바꿔 끼우기 직전에 한 번 더 — 쓰는 동안 사용자가 고쳤으면 덮지 않는다
        if !check_expect() {
            let _ = std::fs::remove_file(&tmp);
            return Ok(false);
        }
        crate::settings::replace_retry(&tmp, p, None).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            fail(e)
        })?;
        Ok(true)
    }

    /// 충돌 사본·휴지통 이름의 꼬리 — `이름 (꼬리).확장자`
    fn suffixed(rel: &str, tail: &str) -> String {
        let (dir, file) = rel.rsplit_once('/').map_or(("", rel), |(d, f)| (d, f));
        let (stem, ext) = file.rsplit_once('.').map_or((file, ""), |(s, e)| (s, e));
        // 이름이 너무 길어지지 않게 줄기를 자른다(조각 상한 255바이트에 곁 파일 `.journal`·`.results.json` 자리 20)
        let room = (MAX_SEG - 20).saturating_sub(tail.len() + ext.len() + 4);
        let mut stem: String = stem.to_string();
        while stem.len() > room {
            stem.pop();
        }
        let name = if ext.is_empty() { format!("{stem} ({tail})") } else { format!("{stem} ({tail}).{ext}") };
        if dir.is_empty() { name } else { format!("{dir}/{name}") }
    }

    /// 휴지통에 놓을 자리 — `.trash/<같은 상대 경로>`, 있으면 `이름 (지움 …)`. 그 자리가 막혀 있으면(폴더 자리에 파일 등) `.trash/` 바로 밑 짧은 이름으로 돌려 본다. 모두 안 되면 오류
    fn trash_slot(&self, rel: &str) -> Result<PathBuf, SyncError> {
        let trash = self.root().join(TRASH);
        let stamp = chrono::Local::now().format("지움 %Y-%m-%d %H-%M-%S").to_string();
        let last = rel.rsplit('/').next().unwrap_or(rel);
        let flat = Self::suffixed(last, &hash8(rel));
        for base in [rel.to_string(), flat] {
            for n in 0..100 {
                let name = match n {
                    0 => base.clone(),
                    1 => Self::suffixed(&base, &stamp),
                    _ => Self::suffixed(&base, &format!("{stamp} {n}")),
                };
                let cand = rel_path_in(&trash, &name);
                if cand.parent().is_some_and(|d| std::fs::create_dir_all(d).is_err()) {
                    break; // 이 이름 쪽 폴더를 못 만든다 — 다음 후보 꼴로
                }
                match std::fs::symlink_metadata(&cand) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(cand),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        Err(local_err(format!("{} 를 둘 휴지통({TRASH}) 자리를 만들지 못했어요(같은 이름의 파일이 막고 있는지 확인하세요).", self.wire(rel))))
    }

    /// 계산서 `rel` 의 곁 그림 폴더(패드의 `assets::dir_of` 와 같다) — `<이름>.odpad`·`.mdproj` 는 `<이름>.assets`(확장자를 `assets` 로 바꾼다), 프로젝트 보드 `<이름>.odboard` 는 `<이름>.odboard.assets`(같은 이름 계산서와 폴더를 나누어 쓴다)
    fn assets_dir(&self, rel: &str) -> Option<PathBuf> {
        self.real(rel).ok().map(|p| assets_dir_of(&p))
    }
}

impl Area for PadFilesArea {
    fn prefix(&self) -> &str {
        match self.kind {
            Kind::Docs => DOCS_PREFIX,
            Kind::Lib => LIB_PREFIX,
        }
    }

    /// 켜 있고 폴더가 정해졌으면 폴더의 신원을 갈래로 단다 — 닿지 못해도 같다(닿았다 끊겨도 기록을 버리지 않는다, `stalled` 가 붙든다)
    fn scopes(&self) -> Vec<String> {
        match (&self.root, self.on) {
            (Some(r), true) => vec![format!("dir@{}", identity(r))],
            _ => Vec::new(),
        }
    }

    fn forget_on_scope_change(&self) -> bool {
        true
    }

    fn stalled(&self) -> bool {
        self.on && (self.hold.is_some() || (self.root.is_some() && !self.reachable()))
    }

    fn path_ok(&self, rel: &str) -> bool {
        self.active() && rel_ok(self.kind, rel)
    }

    fn list(&self) -> Vec<String> {
        self.listing().paths
    }

    fn listing(&self) -> Listing {
        *self.rest.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if !self.on || self.hold.is_some() || !self.reachable() {
            return Listing::default();
        }
        let mut w = Walk::default();
        match self.kind {
            Kind::Docs => self.walk(self.root(), "", 0, &mut w),
            // 앱 자료는 세 폴더만 본다(`replaced/`·`conflicts` 같은 다른 이름은 훑지 않는다)
            Kind::Lib => {
                for sub in ["library", "templates", "mysel"] {
                    self.walk(&self.root().join(sub), sub, 1, &mut w);
                    if w.over.is_some() {
                        break;
                    }
                }
            }
        }
        if let Some(why) = w.over {
            // 잘린 목록으로 '지웠다'를 셈하지 않는다 — 이번에는 영역이 쉰다(올리지·받지·지우지 않고 서버 커서를 붙든다)
            *self.rest.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
            return Listing::default();
        }
        w.paths.sort();
        w.unsynced.sort();
        w.unreadable.sort();
        w.unreadable.dedup();
        Listing { paths: w.paths, unsynced: w.unsynced, unreadable: w.unreadable }
    }

    fn rested(&self) -> Option<String> {
        self.rest_reason()
    }

    fn stamp(&self, rel: &str) -> Option<String> {
        let m = std::fs::symlink_metadata(self.real(rel).ok()?).ok()?;
        if !m.is_file() {
            return None;
        }
        let at = m.modified().ok()?;
        // 방금 바뀐 파일은 믿지 않는다(수정 시각의 눈금보다 짧은 사이에 또 바뀌었을 수 있다)
        if at.elapsed().map_or(true, |age| age < STAMP_SETTLE) {
            return None; // 미래의 수정 시각(시계가 어긋남)도 믿지 않는다
        }
        let ns = at.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        #[cfg(unix)]
        let ino = {
            use std::os::unix::fs::MetadataExt;
            format!(":{}", m.ino())
        };
        #[cfg(not(unix))]
        let ino = String::new();
        Some(format!("{}:{ns}{ino}", m.len()))
    }

    fn soft_local_errors(&self) -> bool {
        true
    }

    fn canonical(&self, _rel: &str, v: &Value) -> Value {
        v.clone()
    }

    fn canonical_bytes(&self, _rel: &str, v: &Value) -> Vec<u8> {
        bytes_of(v)
    }

    fn decode(&self, _rel: &str, plain: &[u8]) -> Option<Value> {
        Some(value_of(plain))
    }

    fn max_file(&self) -> usize {
        MAX_FILE
    }

    fn max_body(&self) -> u64 {
        MAX_BODY
    }

    fn base_mark(&self, _rel: &str, value: &Value) -> Value {
        // 이미 표식이거나 읽을 수 없는 값은 그대로(`Area::base_mark` 의 약속)
        if is_base_mark(value) || value.get("b64").and_then(Value::as_str).and_then(b64_decode).is_none() {
            return value.clone();
        }
        base_mark_of(&bytes_of(value))
    }

    fn trash(&self, _base: &Value) -> bool {
        false
    }

    fn mass_group(&self, rel: &str) -> &'static str {
        match self.kind {
            Kind::Docs => "패드 계산서",
            Kind::Lib => match rel.split('/').next() {
                Some("library") => "표 라이브러리",
                Some("templates") => "서식",
                _ => "내 선정기",
            },
        }
    }

    fn mass_place(&self, _rel: &str) -> String {
        match self.kind {
            Kind::Docs => format!("패드 폴더({})", self.root().display()),
            Kind::Lib => format!("패드 앱 자료 폴더({})", self.root().display()),
        }
    }

    fn mass_relaxed(&self, _group: &str) -> bool {
        self.kind == Kind::Docs
    }

    fn oversize(&self, rel: &str) -> bool {
        self.real(rel).ok().and_then(|p| std::fs::symlink_metadata(p).ok()).is_some_and(|m| m.is_file() && m.len() > MAX_FILE as u64)
    }

    fn recoverable_delete(&self) -> bool {
        true
    }

    /// 열려 있는 계산서와 그 곁 그림 자산만 — 저널만 남은 문서는 열림이 아니다(저널은 머리에 바탕 문서를 지녀 열 때 그것으로 복구한다, R0739 4d R4)
    fn busy(&self, rel: &str) -> bool {
        if self.kind != Kind::Docs {
            return false;
        }
        let Some(open) = &self.open else { return false };
        let segs: Vec<&str> = rel.split('/').collect();
        if is_asset(&segs) {
            // 그림 자산은 그것을 가리키는 계산서(`<이름>.odpad`·`.odboard`·`.mdproj`)가 열려 있는 동안 받지도 지우지도 않는다
            let folder = segs[segs.len() - 2];
            let stem = &folder[..folder.len() - ".assets".len()];
            // 주인 계산서 — 확장자 대소문자는 가리지 않는다(`보.ODPAD`·`보.Mdproj`). `<이름>.assets` 는 `<이름>.odpad`·`.mdproj`, `<이름>.odboard.assets` 는 `<이름>.odboard` 의 것이다(`owns_assets`). 이름이 정해진 자리와, 폴더를 읽어 주인 이름에 맞는 파일마다 열려 있는지 본다
            let Some(dir_real) = self.real(rel).ok().and_then(|p| p.parent().and_then(Path::parent).map(Path::to_path_buf)) else { return false };
            let fixed = if has_ext(stem, "odboard") { open.is_open(&dir_real.join(stem)) } else { ["odpad", "mdproj"].iter().any(|ext| open.is_open(&dir_real.join(format!("{stem}.{ext}")))) };
            return fixed
                || std::fs::read_dir(&dir_real).is_ok_and(|rd| rd.flatten().any(|e| owns_assets(stem, &e.file_name().to_string_lossy()) && open.is_open(&e.path())));
        }
        self.real(rel).is_ok_and(|p| open.is_open(&p))
    }

    /// 합치지 않는다 — 한쪽만 바꿨으면 그쪽이, 양쪽이 바꿨으면 원격 판을 받고 충돌로 알린다(진 쪽 = 내 판은 충돌 사본)
    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        // 내 쪽이 기준 그대로면 원격 것을 받는 것뿐이다(충돌 아님)
        let unchanged = base.is_some_and(|b| base_mark_matches(b, &bytes_of(local)));
        let conflicts = if unchanged { Vec::new() } else { vec!["file".to_string()] };
        Merge { merged: Merged { value: remote.clone(), conflicts }, prefer_local: false }
    }

    fn merge_at(&self, rel: &str, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        // 그림 자산은 이름이 내용의 sha256 이라 같은 이름이 다른 내용일 수 없다 — 다르면 원격 것으로 바로잡고 충돌 사본은 만들지 않는다
        if is_asset(&rel.split('/').collect::<Vec<_>>()) {
            return Merge { merged: Merged { value: remote.clone(), conflicts: Vec::new() }, prefer_local: false };
        }
        self.merge(base, local, remote)
    }

    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable> {
        let p = self.real(rel)?;
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_symlink() || !m.is_file() || m.len() > MAX_FILE as u64 => return Err(Unreadable),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(Unreadable),
        }
        let bytes = crate::settings::read_bytes_retry(&p, None).map_err(|_| Unreadable)?; // 다른 프로그램이 잡고 있는 순간(접근 거부)이면 잠깐 다시 읽는다
        if bytes.len() > MAX_FILE {
            return Err(Unreadable);
        }
        Ok(Some(value_of(&bytes)))
    }

    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let p = self.real(rel).map_err(|_| local_err(format!("{} 의 폴더가 바로 가기라 쓰지 않았어요.", self.wire(rel))))?;
        let now = || -> Result<Option<String>, SyncError> {
            self.read(rel).map(|c| c.as_ref().map(mac_of)).map_err(|_| local_err(format!("{} 를 읽지 못해 덮어쓰지 않았어요.", self.wire(rel))))
        };
        if now()?.as_deref() != expect || self.busy(rel) {
            return Ok(false); // 그사이 사용자가 고쳤다·열었다
        }
        let bytes = bytes_of(value);
        if bytes.len() > MAX_FILE {
            return Err(local_err(format!("{} 가 너무 커서 쓰지 않았어요.", self.wire(rel))));
        }
        if now()?.is_some() && std::fs::read(&p).is_ok_and(|cur| cur == bytes) {
            return Ok(true); // 이미 같다
        }
        self.put_bytes(rel, &p, &bytes, &|| now().is_ok_and(|c| c.as_deref() == expect))
    }

    /// 지우지 않고 `<자료 폴더>/.trash/<상대 경로>` 로 옮긴다 — 같은 이름이 있으면 `이름 (지움 YYYY-MM-DD HH-MM-SS).확장자`, 자리가 막혀 있으면 `.trash/` 바로 밑 짧은 이름
    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError> {
        let Ok(p) = self.real(rel) else { return Ok(false) };
        match self.read(rel) {
            Ok(Some(c)) if mac_of(&c) == expect => {}
            _ => return Ok(false),
        }
        if self.busy(rel) {
            return Ok(false);
        }
        let to = self.trash_slot(rel)?;
        crate::settings::replace_retry(&p, &to, None).map_err(|e| local_err(format!("{} 를 휴지통({})으로 옮기지 못했어요: {e}", self.wire(rel), TRASH)))?;
        Ok(true)
    }

    fn conflict_copy(&self, rel: &str, loser: &Value, device: &str, stamp: &str) -> Option<(String, Value)> {
        let segs: Vec<&str> = rel.split('/').collect();
        if is_asset(&segs) || (self.kind == Kind::Lib && segs[0] == "mysel") {
            return None; // 자산은 충돌이 없고, 내 선정기는 id 규칙 때문에 옆에 사본을 못 둔다 — 엔진의 `conflicts/` 로
        }
        let tail = format!("충돌 {} {stamp}", device_label(device));
        let mut name = Self::suffixed(rel, &tail);
        let mut n = 1;
        while self.real(&name).is_ok_and(|p| std::fs::symlink_metadata(p).is_ok()) && n < 100 {
            n += 1;
            name = Self::suffixed(rel, &format!("{tail} {n}"));
        }
        Some((name, loser.clone()))
    }

    /// 충돌 사본(`copy_rel`)의 곁 그림 폴더 — 내 판이 가리키는 그림이 사본에서도 보이게 `<이름>.assets/` 를 `<사본 이름>.assets/` 로 복사한다.
    /// 지금 있는 폴더에 없으면(이번 받기에서 원격이 그림을 지워 휴지통으로 옮겼다) 휴지통의 같은 자리에서 가져온다. 이미 있는 파일은 덮지 않고, 못 복사해도 사본(문서)은 이미 만들어졌다
    fn copy_companions(&self, rel: &str, copy_rel: &str) {
        if self.kind != Kind::Docs {
            return;
        }
        let (Some(from), Some(to)) = (self.assets_dir(rel), self.assets_dir(copy_rel)) else { return };
        let mut sources = vec![from];
        // 휴지통의 같은 자리 — `real` 과 같은 규칙(중간 폴더가 바로 가기면 따르지 않는다)으로 얻는다
        if let Some(name) = sources[0].file_name().map(|n| n.to_string_lossy().into_owned()) {
            let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
            let trashed = if dir.is_empty() { format!("{TRASH}/{name}") } else { format!("{TRASH}/{dir}/{name}") };
            if let Ok(p) = self.real(&trashed) {
                sources.push(p);
            }
        }
        // 도착 폴더가 바로 가기면 폴더 밖에 쓰게 되므로 쓰지 않는다
        if std::fs::symlink_metadata(&to).is_ok_and(|m| m.file_type().is_symlink() || !m.is_dir()) {
            return;
        }
        for src in sources {
            if !std::fs::symlink_metadata(&src).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
                continue;
            }
            let Ok(rd) = std::fs::read_dir(&src) else { continue };
            for e in rd.flatten() {
                let (Some(name), Ok(ft)) = (e.file_name().to_str().map(str::to_string), e.file_type()) else { continue };
                if !ft.is_file() || ft.is_symlink() || !asset_id_ok(&name) {
                    continue;
                }
                let dst = to.join(&name);
                if std::fs::symlink_metadata(&dst).is_ok() || std::fs::create_dir_all(&to).is_err() {
                    continue;
                }
                // 임시 파일에 복사한 뒤 이름을 바꾼다 — 중간에 끊겨도 잘린 그림이 자산 이름으로 남아 올라가지 않는다
                let tmp = tmp_path(&to, &name);
                if std::fs::copy(e.path(), &tmp).is_err() || std::fs::rename(&tmp, &dst).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
            }
        }
    }
}

/// 임시 파일 자리 — `.<이름 앞 40글자>.<uuid>.odtmp`(점으로 시작하고 `.odtmp` 로 끝나 목록·노트 동기화에 안 잡힌다, 노트의 `isTempName` 꼴)
fn tmp_path(parent: &Path, name: &str) -> PathBuf {
    let h = to_hex(&random_bytes::<16>());
    let uuid = format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]);
    let name: String = name.chars().take(40).collect();
    parent.join(format!(".{name}.{uuid}.odtmp"))
}

/// `root` 아래 `rel`(`/` 구분) 경로
fn rel_path_in(root: &Path, rel: &str) -> PathBuf {
    let mut p = root.to_path_buf();
    for s in rel.split('/') {
        p.push(s);
    }
    p
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::todosync::crypto::{content_mac, Keys};

    fn docs(td: &Path) -> PadFilesArea {
        PadFilesArea::docs(Some(td.to_path_buf()), true, None)
    }

    fn mac_for<'a>(a: &'a PadFilesArea, rel: &'a str) -> impl Fn(&Value) -> String + 'a {
        let keys = Keys::from_bytes(&[7u8; 64]).unwrap();
        move |v: &Value| content_mac(&keys, &a.canonical_bytes(rel, v))
    }

    #[test]
    fn only_pad_documents_and_their_assets_pass_the_docs_rule() {
        let asset = "a".repeat(64);
        for ok in ["a.odpad", "폴더/보 해석 (1).odpad", "x.MDPROJ", "a/b/c/d.odpad", &format!("그림.assets/{asset}"), &format!("a/b.assets/{asset}")] {
            assert!(rel_ok(Kind::Docs, ok), "{ok}");
        }
        for bad in [
            "", "a.txt", ".odpad", "a.odpad.journal", "a.results.json", ".trash/a.odpad", "a/.hidden/b.odpad", "../a.odpad", "a/../b.odpad", "a\\b.odpad", "a:b.odpad", "a?.odpad", "a .odpad ", "a./b.odpad", "CON.odpad", "lpt1.odpad",
            ".odpad", "x.assets/short", &format!("x.assets/{}", "G".repeat(64)), &format!(".assets/{asset}"), &format!("x.assets/{asset}.png"), &format!("{}.odpad", "가".repeat(100)),
        ] {
            assert!(!rel_ok(Kind::Docs, bad), "{bad}");
        }
        assert!(owned_by_pad_docs("a.odpad") && owned_by_pad_docs("x/a.ODPAD.journal") && owned_by_pad_docs("a.results.json") && owned_by_pad_docs(&format!("x.assets/{asset}")) && owned_by_pad_docs(".trash/b.png"));
        for keep in ["메모.md", "그림.png", "표.csv", "x.assets/not-a-hash.png", "폴더/a.odpad.bak", "폴더/a.odboard.bak"] {
            assert!(!owned_by_pad_docs(keep), "{keep}");
        }
    }

    /// 프로젝트 보드(`.odboard`) — 계산서와 같은 자리·같은 규칙이고, 저널은 기기 전용이며, 노트 영역에 새지 않는다(보드 설계 7.2)
    #[test]
    fn project_boards_follow_the_same_rules_as_pad_documents() {
        let asset = "a".repeat(64);
        for ok in ["보드.odboard", "폴더/프로젝트 (충돌 집PC 2026-12-11 10-30).odboard", "x.ODBOARD", "a/b/c/d.odboard", &format!("보드.assets/{asset}"), &format!("보드.odboard.assets/{asset}")] {
            assert!(rel_ok(Kind::Docs, ok), "{ok}");
            assert!(owned_by_pad_docs(ok), "{ok}");
        }
        for bad in ["보드.odboard.journal", ".odboard", ".trash/a.odboard", "a/.hidden/b.odboard", "CON.odboard", "a:b.odboard", "a .odboard ", "a/../b.odboard", "보드.odboardz"] {
            assert!(!rel_ok(Kind::Docs, bad), "{bad}");
        }
        // 노트 영역은 판 파일·그 저널·휴지통을 올리지 않는다 — 이름이 잘못돼도 패드 몫이다
        for mine in ["보드.odboard", "x/a.ODBOARD.journal", "a:b.odboard", "CON.odboard", ".trash/a.odboard"] {
            assert!(owned_by_pad_docs(mine), "{mine}");
        }
        assert!(!owned_by_pad_docs("보드.odboardz") && !owned_by_pad_docs("폴더/a.odboard.bak"));
        // 템플릿 자리(`templates/`)는 `.odpad` 만 — 판은 서식이 아니다
        assert!(!rel_ok(Kind::Lib, "templates/보.odboard"));
    }

    /// 보드의 곁 그림 폴더는 `<이름>.odboard.assets/`(패드 `assets::dir_of`) — 같은 이름 계산서의 `<이름>.assets/` 와 주인이 다르다: 열림 확인도 충돌 사본의 그림 폴더도 각자의 것을 따른다
    #[test]
    fn a_board_owns_its_own_asset_folder_apart_from_the_same_named_pad_document() {
        let td = tempfile::tempdir().unwrap();
        let id = "b".repeat(64);
        for dir in ["축.assets", "축.odboard.assets"] {
            fs::create_dir_all(td.path().join(dir)).unwrap();
            fs::write(td.path().join(dir).join(&id), "img").unwrap();
        }
        fs::write(td.path().join("축.odpad"), "d").unwrap();
        fs::write(td.path().join("축.odboard"), "b").unwrap();
        for rel in [format!("축.assets/{id}"), format!("축.odboard.assets/{id}")] {
            assert!(rel_ok(Kind::Docs, &rel) && owned_by_pad_docs(&rel), "{rel}");
        }
        let open_only = |name: &'static str| {
            let want = td.path().join(name);
            PadFilesArea::docs(Some(td.path().to_path_buf()), true, Some(OpenCheck::new(move |p: &Path| p == want)))
        };
        let board_open = open_only("축.odboard");
        assert!(board_open.busy("축.odboard") && board_open.busy(&format!("축.odboard.assets/{id}")), "열린 보드의 그림 폴더는 바쁨");
        assert!(!board_open.busy(&format!("축.assets/{id}")), "보드가 열려 있어도 같은 이름 계산서의 그림 폴더는 바쁘지 않다");
        let pad_open = open_only("축.odpad");
        assert!(pad_open.busy(&format!("축.assets/{id}")) && !pad_open.busy(&format!("축.odboard.assets/{id}")), "계산서가 열려 있어도 보드의 그림 폴더는 바쁘지 않다");
        // 대소문자: 확장자가 `ODBOARD` 여도 같은 규칙이다.
        fs::write(td.path().join("대.ODBOARD"), "b").unwrap();
        fs::create_dir_all(td.path().join("대.ODBOARD.assets")).unwrap();
        fs::write(td.path().join("대.ODBOARD.assets").join(&id), "img").unwrap();
        assert!(open_only("대.ODBOARD").busy(&format!("대.ODBOARD.assets/{id}")));
        // 결함 찾기 2회차: 줄기가 `.odboard` 로 끝나는 계산서(`축.odboard.odpad`)는 판의 그림 폴더 주인이 아니다 — 그 계산서가 열려 있어도 판의 그림은 바쁘지 않다.
        fs::write(td.path().join("축.odboard.odpad"), "d").unwrap();
        assert!(!open_only("축.odboard.odpad").busy(&format!("축.odboard.assets/{id}")), "x.odboard.odpad 는 판 그림 폴더의 주인이 아니다");
        assert!(open_only("축.odboard").busy(&format!("축.odboard.assets/{id}")));
        assert!(owns_assets("축.odboard", "축.odboard") && !owns_assets("축.odboard", "축.odboard.odpad") && !owns_assets("축.odboard", "축.odboard.MDPROJ"));
        assert!(owns_assets("축", "축.odpad") && owns_assets("축", "축.MDPROJ"));
    }

    /// 보드의 충돌 사본은 `<사본 이름>.odboard.assets/` 로 그림을 가져간다
    #[test]
    fn a_board_conflict_copy_brings_its_own_asset_folder() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let i0 = "0".repeat(64);
        fs::create_dir_all(td.path().join("하위/b.odboard.assets")).unwrap();
        fs::write(td.path().join("하위/b.odboard"), "내 판").unwrap();
        fs::write(td.path().join("하위/b.odboard.assets").join(&i0), "PNG0").unwrap();
        let (name, v) = a.conflict_copy("하위/b.odboard", &value_of(b"mine"), "집PC", "2026-12-11 10-30").unwrap();
        let mac = mac_for(&a, &name);
        assert!(a.write(&name, None, &v, &mac).unwrap());
        a.copy_companions("하위/b.odboard", &name);
        let copy_assets = td.path().join("하위/b (충돌 집PC 2026-12-11 10-30).odboard.assets");
        assert_eq!(fs::read(copy_assets.join(&i0)).unwrap(), b"PNG0");
        assert!(rel_ok(Kind::Docs, &format!("하위/b (충돌 집PC 2026-12-11 10-30).odboard.assets/{i0}")));
    }

    /// 노트 웹 `padOwned` 시험과 같은 표(`apps/note/tests/js/pad_owned_cases.json`)를 본다 — 한쪽만 바뀌면 같은 파일을 둘이 올리거나 아무도 안 올린다
    #[test]
    fn the_note_and_the_pad_area_agree_on_who_owns_each_path_from_one_shared_table() {
        let table: Value = serde_json::from_str(include_str!("../../../../../note/tests/js/pad_owned_cases.json")).unwrap();
        let fill = |p: &str| p.replace("{H64}", &"a".repeat(64)).replace("{G64}", &"G".repeat(64));
        let list = |k: &str| table[k].as_array().unwrap().iter().map(|v| fill(v.as_str().unwrap())).collect::<Vec<_>>();
        let (owned, not_owned) = (list("owned"), list("not_owned"));
        assert!(owned.len() > 10 && not_owned.len() > 10, "표를 읽었다");
        for p in &owned {
            assert!(owned_by_pad_docs(p), "맡아야 한다: {p}");
        }
        for p in &not_owned {
            assert!(!owned_by_pad_docs(p), "맡지 않아야 한다: {p}");
        }
    }

    /// 4d 결함 찾기 R8·B7: 길이 한도는 운영체제 한도에 가깝게 — 긴 한글 경로도 올리고, 한도를 넘는 것만 막는다
    #[test]
    fn long_korean_paths_pass_up_to_the_widened_limits_and_no_further() {
        let long = "가".repeat(55); // 165바이트
        assert!(rel_ok(Kind::Docs, &format!("{long}/{long}/프로젝트/축 계산.odpad")), "옛 합 300바이트 한도를 넘는 긴 한글 경로");
        assert!(rel_ok(Kind::Docs, &format!("{}.odpad", "a".repeat(249))) && !rel_ok(Kind::Docs, &format!("{}.odpad", "a".repeat(250))), "조각 255바이트까지");
        assert!(rel_ok(Kind::Docs, &format!("{}/f.odpad", ["a"; 16].join("/"))) && !rel_ok(Kind::Docs, &format!("{}/f.odpad", ["a"; 17].join("/"))), "폴더 16단까지");
        let seg = "a".repeat(200);
        assert!(rel_ok(Kind::Docs, &format!("{seg}/{seg}/{seg}/{seg}.odpad")) && !rel_ok(Kind::Docs, &format!("{seg}/{seg}/{seg}/{seg}/{seg}.odpad")), "합 1000바이트까지");
    }

    /// 4d 결함 찾기 B6: 윈도 장치 이름(위 첨자 포함)·방향 제어·폭 없는 글자는 이름이 아니다
    #[test]
    fn windows_device_names_with_superscripts_and_invisible_characters_are_refused() {
        for bad in [
            "COM¹.odpad", "COM².odpad", "LPT³.odpad", "com¹.mdproj", "CONIN$.odpad", "CONOUT$.odpad", "CLOCK$.odpad", "clock$.odpad", "CON.odpad", "nul.txt.odpad",
            "\u{202e}gnp.odpad", "a\u{200b}b.odpad", "a\u{200c}b.odpad", "a\u{2060}b.odpad", "a\u{feff}b.odpad", "a\u{2066}b.odpad", "x\u{202a}.odpad",
        ] {
            assert!(!rel_ok(Kind::Docs, bad), "{bad:?}");
        }
        for ok in ["COM.odpad", "COM10.odpad", "COMx.odpad", "CONSOLE.odpad", "COM¹¹.odpad", "é.odpad", "a\u{a0}b.odpad", "a\u{301}.odpad"] {
            assert!(rel_ok(Kind::Docs, ok), "{ok:?}");
        }
    }

    #[test]
    fn the_app_data_rule_knows_tables_templates_and_my_selectors_only() {
        for ok in ["library/재료.csv", "library/강/H형강.csv", "templates/보.odpad", "mysel/abc-1.mdsel", "mysel/abc-1/pdf/카탈로그.pdf"] {
            assert!(rel_ok(Kind::Lib, ok), "{ok}");
        }
        for bad in [
            "packs/a.pack", "trusted_keys.json", "journals/a.journal", "library/a.txt", "library", "templates/sub/a.odpad", "templates/a.csv", "mysel/replaced/a_1.mdsel", "mysel/abc/pdf_replaced/1_a.pdf", "mysel/ab c.mdsel", "mysel/.x.mdsel",
            "mysel/abc/pdf/a.exe", "mysel/abc/other/a.pdf", "mysel/한글.mdsel", "mysel/abc.mdsel/x", "../library/a.csv", "library/../a.csv", "books_state.json",
        ] {
            assert!(!rel_ok(Kind::Lib, bad), "{bad}");
        }
    }

    #[test]
    fn list_follows_folders_but_skips_hidden_temp_trash_journals_and_foreign_files() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let asset = "b".repeat(64);
        for (p, c) in [
            ("a.odpad", "1"), ("하위/b.mdproj", "2"), ("하위/b.mdproj.journal", "x"), ("a.odpad.journal", "j"), ("a.results.json", "{}"), (".trash/old.odpad", "t"), (".ergo/x.odpad", "e"), ("메모.md", "m"),
            (".a.odpad.11111111-2222-3333-4444-555555555555.odtmp", "tmp"), ("a.assets/a", "no"),
        ] {
            let f = td.path().join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, c).unwrap();
        }
        fs::create_dir_all(td.path().join("a.assets")).unwrap();
        fs::write(td.path().join("a.assets").join(&asset), "img").unwrap();
        assert_eq!(a.list(), ["a.assets/".to_string() + &asset, "a.odpad".to_string(), "하위/b.mdproj".to_string()]);
        // 꺼져 있거나 폴더가 없으면 아무것도 안 낸다
        assert!(PadFilesArea::docs(Some(td.path().to_path_buf()), false, None).list().is_empty());
        assert!(PadFilesArea::docs(Some(td.path().join("없음")), true, None).list().is_empty());
        assert!(PadFilesArea::docs(None, true, None).list().is_empty());
    }

    #[test]
    fn a_symlink_is_listed_but_unreadable_so_the_engine_never_counts_it_as_deleted() {
        #[cfg(unix)]
        {
            let td = tempfile::tempdir().unwrap();
            let a = docs(td.path());
            fs::write(td.path().join("real.odpad"), "x").unwrap();
            std::os::unix::fs::symlink(td.path().join("real.odpad"), td.path().join("link.odpad")).unwrap();
            assert_eq!(a.list(), ["link.odpad", "real.odpad"]);
            assert!(a.read("link.odpad").is_err() && a.read("real.odpad").unwrap().is_some());
            // 바로 가기 폴더 밑으로는 쓰지 않는다
            let out = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(out.path(), td.path().join("밖")).unwrap();
            let mac = mac_for(&a, "밖/x.odpad");
            assert!(a.write("밖/x.odpad", None, &value_of(b"z"), &mac).is_err());
            assert!(!out.path().join("x.odpad").exists());
        }
    }

    #[test]
    fn bytes_roundtrip_exactly_and_an_identical_write_changes_nothing() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let raw: Vec<u8> = b"{\n  \"x\": 1 }\r\n\xEF\xBB\xBF\0\xFF".to_vec(); // JSON 이 아니어도·BOM·NUL 이 있어도 그대로
        fs::write(td.path().join("a.odpad"), &raw).unwrap();
        let v = a.read("a.odpad").unwrap().unwrap();
        assert_eq!(a.canonical_bytes("a.odpad", &v), raw);
        assert_eq!(a.decode("a.odpad", &raw).unwrap(), v);
        let mac = mac_for(&a, "a.odpad");
        let cur = mac(&v);
        let before = fs::metadata(td.path().join("a.odpad")).unwrap().modified().unwrap();
        assert!(a.write("a.odpad", Some(&cur), &v, &mac).unwrap());
        assert_eq!(fs::metadata(td.path().join("a.odpad")).unwrap().modified().unwrap(), before, "같은 내용은 다시 쓰지 않는다");
        // 새 내용 — 다른 하위 폴더도 만든다, 임시 파일은 남지 않는다
        assert!(a.write("새/폴더/n.odpad", None, &value_of(b"new"), &mac_for(&a, "새/폴더/n.odpad")).unwrap());
        assert_eq!(fs::read(td.path().join("새/폴더/n.odpad")).unwrap(), b"new");
        assert!(fs::read_dir(td.path().join("새/폴더")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".odtmp")));
        // 그사이 사용자가 고쳤으면(표식이 안 맞으면) 쓰지 않는다
        fs::write(td.path().join("a.odpad"), b"user edit").unwrap();
        assert!(!a.write("a.odpad", Some(&cur), &value_of(b"remote"), &mac).unwrap());
        assert_eq!(fs::read(td.path().join("a.odpad")).unwrap(), b"user edit");
    }

    #[test]
    fn a_remote_deletion_moves_the_file_to_dot_trash_and_never_overwrites_an_earlier_trashed_one() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let mac = mac_for(&a, "하위/b.odpad");
        fs::create_dir_all(td.path().join("하위")).unwrap();
        fs::write(td.path().join("하위/b.odpad"), "v1").unwrap();
        let m1 = mac(&a.read("하위/b.odpad").unwrap().unwrap());
        assert!(!a.delete("하위/b.odpad", "엉뚱한 표식", &mac).unwrap(), "표식이 다르면 지우지 않는다");
        assert!(a.delete("하위/b.odpad", &m1, &mac).unwrap());
        assert!(!td.path().join("하위/b.odpad").exists());
        assert_eq!(fs::read(td.path().join(".trash/하위/b.odpad")).unwrap(), b"v1");
        // 같은 이름을 또 지우면 앞의 휴지통 파일을 덮지 않고 ` (지움 …)` 이름으로
        fs::write(td.path().join("하위/b.odpad"), "v2").unwrap();
        let m2 = mac(&a.read("하위/b.odpad").unwrap().unwrap());
        assert!(a.delete("하위/b.odpad", &m2, &mac).unwrap());
        let kept: Vec<String> = fs::read_dir(td.path().join(".trash/하위")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert!(kept.iter().any(|n| n.starts_with("b (지움 ") && n.ends_with(").odpad")), "{kept:?}");
        assert_eq!(fs::read(td.path().join(".trash/하위/b.odpad")).unwrap(), b"v1");
        assert!(a.list().is_empty(), "휴지통 안은 목록에 없다");
    }

    #[test]
    fn an_open_document_is_busy_and_is_neither_written_nor_deleted_but_a_left_journal_alone_is_not_open() {
        let td = tempfile::tempdir().unwrap();
        let open: OpenCheck = {
            let want = td.path().join("열림.odpad");
            OpenCheck::new(move |p: &Path| p == want)
        };
        let a = PadFilesArea::docs(Some(td.path().to_path_buf()), true, Some(open));
        fs::write(td.path().join("열림.odpad"), "mine").unwrap();
        fs::write(td.path().join("닫힘.odpad"), "mine").unwrap();
        fs::write(td.path().join("저널.odpad"), "mine").unwrap();
        fs::write(td.path().join("저널.odpad.journal"), "left").unwrap();
        assert!(a.busy("열림.odpad") && !a.busy("닫힘.odpad"));
        assert!(!a.busy("저널.odpad"), "R4: 저널만 남은 문서는 열림이 아니다(받기를 미루지도 커서를 붙들지도 않는다)");
        let (m_open, m_closed) = (mac_for(&a, "열림.odpad"), mac_for(&a, "닫힘.odpad"));
        let cur = m_open(&a.read("열림.odpad").unwrap().unwrap());
        assert!(!a.write("열림.odpad", Some(&cur), &value_of(b"remote"), &m_open).unwrap());
        assert!(!a.delete("열림.odpad", &cur, &m_open).unwrap());
        assert_eq!(fs::read(td.path().join("열림.odpad")).unwrap(), b"mine");
        let cur = m_closed(&a.read("닫힘.odpad").unwrap().unwrap());
        assert!(a.write("닫힘.odpad", Some(&cur), &value_of(b"remote"), &m_closed).unwrap());
        let m_journal = mac_for(&a, "저널.odpad");
        let cur = m_journal(&a.read("저널.odpad").unwrap().unwrap());
        assert!(a.write("저널.odpad", Some(&cur), &value_of(b"remote"), &m_journal).unwrap(), "저널만 남은 문서는 받는다");
        assert!(!PadFilesArea::lib(Some(td.path().to_path_buf()), true).busy("library/x.csv"), "앱 자료에는 열림이 없다");
    }

    /// 4d 결함 찾기 R6: 열린 계산서의 그림 자산도 받지도 지우지도 않는다(문서가 아직 가리킨다)
    #[test]
    fn the_assets_of_an_open_document_are_busy_too_so_a_remote_deletion_waits() {
        let td = tempfile::tempdir().unwrap();
        let open: OpenCheck = {
            let want = td.path().join("하위/열림.odpad");
            OpenCheck::new(move |p: &Path| p == want)
        };
        let a = PadFilesArea::docs(Some(td.path().to_path_buf()), true, Some(open));
        let (mine, other) = ("a".repeat(64), "b".repeat(64));
        fs::create_dir_all(td.path().join("하위/열림.assets")).unwrap();
        fs::create_dir_all(td.path().join("하위/닫힘.assets")).unwrap();
        fs::write(td.path().join("하위/열림.assets").join(&mine), "img").unwrap();
        fs::write(td.path().join("하위/닫힘.assets").join(&other), "img").unwrap();
        assert!(a.busy(&format!("하위/열림.assets/{mine}")) && !a.busy(&format!("하위/닫힘.assets/{other}")));
        let rel = format!("하위/열림.assets/{mine}");
        let mac = mac_for(&a, &rel);
        let cur = mac(&a.read(&rel).unwrap().unwrap());
        assert!(!a.delete(&rel, &cur, &mac).unwrap(), "열린 문서의 자산은 휴지통으로 옮기지 않는다");
        assert!(td.path().join(&rel).exists());
        let rel = format!("하위/닫힘.assets/{other}");
        let mac = mac_for(&a, &rel);
        let cur = mac(&a.read(&rel).unwrap().unwrap());
        assert!(a.delete(&rel, &cur, &mac).unwrap());
    }

    #[test]
    fn a_conflict_copy_sits_beside_the_file_with_the_note_style_name_and_never_collides() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let (name, v) = a.conflict_copy("하위/보 해석.odpad", &value_of(b"mine"), "집PC", "2026-12-11 10-30").unwrap();
        assert_eq!(name, "하위/보 해석 (충돌 집PC 2026-12-11 10-30).odpad");
        assert_eq!(bytes_of(&v), b"mine");
        assert!(rel_ok(Kind::Docs, &name), "엔진은 사본 경로도 같은 규칙으로 거른다");
        fs::create_dir_all(td.path().join("하위")).unwrap();
        fs::write(td.path().join("하위").join("보 해석 (충돌 집PC 2026-12-11 10-30).odpad"), "x").unwrap();
        assert_eq!(a.conflict_copy("하위/보 해석.odpad", &v, "집PC", "2026-12-11 10-30").unwrap().0, "하위/보 해석 (충돌 집PC 2026-12-11 10-30 2).odpad");
        assert_eq!(a.conflict_copy("a.odpad", &v, "나쁜/이름(1)", "t").unwrap().0, "a (충돌 나쁜이름1 t).odpad");
        assert!(a.conflict_copy(&format!("x.assets/{}", "c".repeat(64)), &v, "d", "t").is_none(), "자산은 충돌 사본이 없다");
        let lib = PadFilesArea::lib(Some(td.path().to_path_buf()), true);
        assert_eq!(lib.conflict_copy("templates/보.odpad", &v, "d", "t").unwrap().0, "templates/보 (충돌 d t).odpad");
        assert!(lib.conflict_copy("mysel/abc.mdsel", &v, "d", "t").is_none(), "내 선정기는 엔진의 conflicts/ 로");
        // 긴 이름도 사본 이름이 조각 상한을 넘지 않고, 곁 파일(`.journal`·`.results.json`)이 붙어도 255바이트 안이다
        let long = format!("{}.odpad", "가".repeat(80));
        let (n, _) = a.conflict_copy(&long, &v, &"기".repeat(40), "2026-12-11 10-30").unwrap();
        assert!(n.len() + ".results.json".len() <= MAX_SEG && rel_ok(Kind::Docs, &n), "{} {}", n.len(), n);
    }

    #[test]
    fn merge_takes_the_remote_and_calls_it_a_conflict_only_when_both_sides_changed() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let (base, mine, theirs) = (value_of(b"base"), value_of(b"mine"), value_of(b"theirs"));
        let mark = a.base_mark("a.odpad", &base);
        assert!(is_base_mark(&mark) && a.base_mark("a.odpad", &mark) == mark, "표식은 거듭 불러도 같다");
        let both = a.merge_at("a.odpad", Some(&mark), &mine, &theirs);
        assert_eq!((bytes_of(&both.merged.value), both.merged.conflicts.len(), both.prefer_local), (b"theirs".to_vec(), 1, false));
        let only_remote = a.merge_at("a.odpad", Some(&mark), &base, &theirs);
        assert!(only_remote.merged.conflicts.is_empty(), "내 쪽이 기준 그대로면 충돌 아님");
        assert_eq!(a.merge_at("a.odpad", None, &mine, &theirs).merged.conflicts.len(), 1, "기준 없는 양쪽 새 파일은 충돌");
        let asset = format!("x.assets/{}", "d".repeat(64));
        assert!(a.merge_at(&asset, None, &mine, &theirs).merged.conflicts.is_empty());
        // 손상된 값은 패닉하지 않는다
        assert_eq!(a.base_mark("a.odpad", &json!({})), json!({}));
    }

    #[test]
    fn scopes_carry_the_folder_identity_and_a_vanished_folder_stalls_instead_of_deleting() {
        let td = tempfile::tempdir().unwrap();
        let (a, b) = (docs(td.path()), PadFilesArea::docs(Some(td.path().join("다른")), true, None));
        assert_eq!(a.scopes().len(), 1);
        assert_ne!(a.scopes(), b.scopes(), "다른 폴더는 다른 갈래 — 엔진이 기록을 버린다");
        assert!(PadFilesArea::docs(Some(td.path().to_path_buf()), false, None).scopes().is_empty() && PadFilesArea::docs(None, true, None).scopes().is_empty());
        assert!(!a.stalled() && b.stalled(), "정한 폴더에 안 닿으면 쉬고 커서를 붙든다");
        assert!(!PadFilesArea::docs(None, true, None).stalled() && !PadFilesArea::docs(Some(td.path().join("없음")), false, None).stalled());
        assert!(!b.path_ok("a.odpad") && a.path_ok("a.odpad"));
        assert!(a.mass_relaxed("패드 계산서") && !PadFilesArea::lib(Some(td.path().to_path_buf()), true).mass_relaxed("표 라이브러리"));
    }

    #[test]
    fn oversize_is_unreadable_and_named_as_such() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let f = fs::File::create(td.path().join("큼.odpad")).unwrap();
        f.set_len(MAX_FILE as u64 + 1).unwrap();
        let g = fs::File::create(td.path().join("딱.odpad")).unwrap();
        g.set_len(MAX_FILE as u64).unwrap();
        assert!(a.read("큼.odpad").is_err() && a.oversize("큼.odpad") && !a.oversize("딱.odpad"));
        assert!(a.read("딱.odpad").unwrap().is_some(), "상한 그대로는 올린다");
        assert!(!a.oversize("없음.odpad"));
    }

    #[test]
    fn the_app_data_lists_only_its_three_folders_and_creates_them_on_write() {
        let td = tempfile::tempdir().unwrap();
        let root = td.path().join("pad");
        let a = PadFilesArea::lib(Some(root.clone()), true);
        assert!(a.list().is_empty() && !a.stalled(), "폴더가 아직 없어도(부모는 있다) 쉬지 않는다");
        for (p, c) in [("library/t.csv", "1"), ("templates/s.odpad", "2"), ("mysel/m.mdsel", "3"), ("mysel/m/pdf/p.pdf", "4"), ("mysel/replaced/m_1.mdsel", "r"), ("packs/x.pack", "p"), ("trusted_keys.json", "k"), ("journals/a.journal", "j")] {
            let f = root.join(p);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, c).unwrap();
        }
        assert_eq!(a.list(), ["library/t.csv", "mysel/m.mdsel", "mysel/m/pdf/p.pdf", "templates/s.odpad"]);
        assert_eq!((a.mass_group("library/t.csv"), a.mass_group("templates/s.odpad"), a.mass_group("mysel/m.mdsel")), ("표 라이브러리", "서식", "내 선정기"));
        let fresh = PadFilesArea::lib(Some(td.path().join("새/자료")), true);
        assert!(fresh.stalled(), "부모도 없으면 쉰다 — 빠진 드라이브에 폴더를 지어내지 않는다");
    }

    /// 4d 결함 찾기 R2: 못 읽은 하위 폴더는 '읽지 못한 폴더'로 알리고 목록에서 슬쩍 빠뜨리지 않는다(엔진이 그 안의 기록을 지웠다고 세지 않는다)
    #[cfg(unix)]
    #[test]
    fn an_unreadable_subfolder_is_reported_instead_of_vanishing_from_the_list() {
        use std::os::unix::fs::PermissionsExt;
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        fs::write(td.path().join("앞.odpad"), "1").unwrap();
        fs::create_dir_all(td.path().join("하위/깊은")).unwrap();
        fs::write(td.path().join("하위/s0.odpad"), "2").unwrap();
        fs::set_permissions(td.path().join("하위"), fs::Permissions::from_mode(0o000)).unwrap();
        let l = a.listing();
        fs::set_permissions(td.path().join("하위"), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(l.paths, ["앞.odpad"]);
        assert_eq!(l.unreadable, ["하위"], "읽지 못한 폴더로 알린다");
        let again = a.listing();
        assert!(again.unreadable.is_empty() && again.paths == ["앞.odpad", "하위/s0.odpad"], "다시 읽히면 평소대로");
    }

    /// 4d 결함 찾기 R3·B4: 상한은 동기화 대상 파일만 센다 — 대상이 아닌 파일이 아무리 많아도 쉬지 않고, 대상이 상한을 넘으면 잘린 목록을 내지 않고 쉰다
    #[test]
    fn the_item_cap_counts_only_target_files_and_over_it_the_area_rests_with_an_empty_list() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        for i in 0..3 {
            fs::write(td.path().join(format!("앞{i}.odpad")), "x").unwrap();
        }
        let junk = td.path().join("그림모음");
        fs::create_dir_all(&junk).unwrap();
        for i in 0..(MAX_ITEMS + 5_000) {
            fs::write(junk.join(format!("{i}.png")), "x").unwrap();
        }
        let l = a.listing();
        assert_eq!(l.paths.len(), 3, "대상 아닌 파일 {}개는 세지 않는다", MAX_ITEMS + 5_000);
        assert!(a.rested().is_none() && a.path_ok("앞0.odpad"));
        // 대상이 상한을 넘는다 — 이번에는 쉰다: 목록 비움·경로 거절·까닭 있음
        let lib_root = td.path().join("자료");
        fs::create_dir_all(lib_root.join("library")).unwrap();
        for i in 0..=MAX_ITEMS {
            fs::write(lib_root.join("library").join(format!("{i}.csv")), "x").unwrap();
        }
        let lib = PadFilesArea::lib(Some(lib_root), true);
        let l = lib.listing();
        assert!(l.paths.is_empty() && l.unreadable.is_empty(), "잘린 목록을 내지 않는다");
        assert!(lib.rested().is_some_and(|r| r.contains("20000")), "{:?}", lib.rested());
        assert!(!lib.path_ok("library/1.csv") && !lib.stalled(), "경로는 거절하고, 폴더에 못 닿는 쉼(stalled)과는 다르다");
    }

    /// 앱이 만들지 않을 이름의 파일도 둔다 — 윈도 예약 이름(`CON` 등)은 `\\?\` 경로로만 만들어지므로 `canonicalize` 한 자리 밑에 쓴다.
    /// `:` 은 윈도 파일 이름에 있을 수 없어(대체 스트림이 된다) 윈도에서는 두지 않고 false 를 돌려준다
    fn put_odd(root: &Path, rel: &str) -> bool {
        if cfg!(windows) && rel.contains(':') {
            return false;
        }
        let p = rel.split('/').fold(fs::canonicalize(root).unwrap(), |p, s| p.join(s));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
        true
    }

    /// 4d 결함 찾기 R8·B7: 모양은 계산서인데 이름 규칙에 안 맞아 못 올리는 파일은 '못 올린 파일'로 알린다(목록에서 말없이 빠지지 않는다)
    #[test]
    fn a_sheet_that_the_name_rules_refuse_is_listed_as_unsynced_not_dropped() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        for n in ["fine.odpad", "메모.txt", "그림.png"] {
            fs::write(td.path().join(n), "x").unwrap();
        }
        // 이름 규칙에 안 맞는 것과, 경로 합이 1000바이트를 넘는 깊은 곳(조각은 모두 255바이트 안)
        let seg = "d".repeat(200);
        let mut want = vec!["COM¹.mdproj".to_string(), "CON.odpad".to_string(), "a:b.odpad".to_string(), format!("{seg}/{seg}/{seg}/{seg}/{seg}/깊음.odpad")];
        assert!(want.iter().all(|n| !rel_ok(Kind::Docs, n)));
        want.retain(|n| put_odd(td.path(), n));
        let l = a.listing();
        assert_eq!(l.paths, ["fine.odpad"]);
        want.sort();
        assert_eq!(l.unsynced, want, "txt·png 는 계산서가 아니라 알리지 않는다");
    }

    /// 4d 결함 찾기 R9·B2: 지문은 크기·수정 시각(·inode)이고, 방금 바뀐 파일은 믿지 않는다 — 그리고 내용이 바뀌면 지문도 바뀐다
    #[test]
    fn the_stamp_follows_size_and_time_and_is_withheld_for_a_file_that_just_changed() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let p = td.path().join("a.odpad");
        fs::write(&p, "12345").unwrap();
        assert!(a.stamp("a.odpad").is_none(), "방금 쓴 파일은 지문을 내지 않는다(수정 시각의 눈금 안에서 또 바뀔 수 있다)");
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let set_old = |p: &Path| fs::File::options().write(true).open(p).unwrap().set_modified(old).unwrap();
        set_old(&p);
        let s1 = a.stamp("a.odpad").expect("오래된 파일은 지문이 있다");
        assert_eq!(a.stamp("a.odpad").as_deref(), Some(s1.as_str()), "같은 파일은 같은 지문");
        fs::write(&p, "123456").unwrap();
        set_old(&p);
        assert_ne!(a.stamp("a.odpad").as_deref(), Some(s1.as_str()), "크기가 다르면 지문이 다르다");
        assert!(a.stamp("없음.odpad").is_none());
    }

    /// 4d 결함 찾기 B1: 휴지통 자리가 막혀 있으면(폴더 자리에 파일) 다른 이름으로 옮기고, 휴지통 자체가 파일이면 이 파일 하나만 오류로 남는다(엔진이 건너뛴다)
    #[test]
    fn a_blocked_trash_slot_gets_another_name_and_a_blocked_trash_folder_errors_only_that_file() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        fs::create_dir_all(td.path().join("하위")).unwrap();
        fs::write(td.path().join("하위/b.odpad"), "v1").unwrap();
        fs::create_dir_all(td.path().join(TRASH)).unwrap();
        fs::write(td.path().join(TRASH).join("하위"), "막는 파일").unwrap(); // `.trash/하위` 가 폴더여야 하는 자리에 파일
        let mac = mac_for(&a, "하위/b.odpad");
        let m = mac(&a.read("하위/b.odpad").unwrap().unwrap());
        assert!(a.delete("하위/b.odpad", &m, &mac).unwrap(), "다른 이름으로 옮긴다");
        assert!(!td.path().join("하위/b.odpad").exists());
        let moved: Vec<String> = fs::read_dir(td.path().join(TRASH)).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("b (")).collect();
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert_eq!(fs::read(td.path().join(TRASH).join(&moved[0])).unwrap(), b"v1");
        assert_eq!(fs::read(td.path().join(TRASH).join("하위")).unwrap(), "막는 파일".as_bytes(), "막던 파일은 건드리지 않는다");
        // 휴지통 자체가 파일이면 어디에도 못 둔다 — 오류(그 파일 하나의 일)이고 원본은 그대로
        let td2 = tempfile::tempdir().unwrap();
        let a2 = docs(td2.path());
        fs::write(td2.path().join("x.odpad"), "keep").unwrap();
        fs::write(td2.path().join(TRASH), "파일").unwrap();
        let mac2 = mac_for(&a2, "x.odpad");
        let m2 = mac2(&a2.read("x.odpad").unwrap().unwrap());
        assert!(a2.delete("x.odpad", &m2, &mac2).is_err());
        assert_eq!(fs::read(td2.path().join("x.odpad")).unwrap(), b"keep");
        assert!(a2.soft_local_errors());
    }

    /// 4d 결함 찾기 R5: 충돌 사본은 곁 그림 폴더(`<이름>.assets/`)도 따라간다 — 이번 받기에서 원격이 그림을 지워 휴지통으로 옮긴 것도 가져온다
    #[test]
    fn a_conflict_copy_brings_the_asset_folder_along_even_if_an_asset_was_just_trashed() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let (i0, i1) = ("0".repeat(64), "1".repeat(64));
        fs::create_dir_all(td.path().join("하위/a.assets")).unwrap();
        fs::write(td.path().join("하위/a.odpad"), "내 판").unwrap();
        fs::write(td.path().join("하위/a.assets").join(&i0), "PNG0").unwrap();
        fs::create_dir_all(td.path().join(TRASH).join("하위/a.assets")).unwrap();
        fs::write(td.path().join(TRASH).join("하위/a.assets").join(&i1), "PNG1").unwrap(); // 원격이 지워 방금 휴지통으로 간 그림
        let (name, v) = a.conflict_copy("하위/a.odpad", &value_of(b"mine"), "집PC", "2026-12-11 10-30").unwrap();
        let mac = mac_for(&a, &name);
        assert!(a.write(&name, None, &v, &mac).unwrap());
        a.copy_companions("하위/a.odpad", &name);
        let copy_assets = td.path().join("하위/a (충돌 집PC 2026-12-11 10-30).assets");
        assert_eq!(fs::read(copy_assets.join(&i0)).unwrap(), b"PNG0");
        assert_eq!(fs::read(copy_assets.join(&i1)).unwrap(), b"PNG1", "휴지통으로 간 그림도 사본 곁에 둔다");
        assert!(td.path().join("하위/a.assets").join(&i0).exists(), "원본 그림 폴더는 그대로");
        // 자산 사본 경로도 영역 규칙을 통과한다(엔진이 올린다)
        assert!(rel_ok(Kind::Docs, &format!("하위/a (충돌 집PC 2026-12-11 10-30).assets/{i0}")));
        // 앱 자료 갈래는 곁 폴더가 없다 — 아무 일도 안 한다
        PadFilesArea::lib(Some(td.path().to_path_buf()), true).copy_companions("templates/a.odpad", "templates/b.odpad");
    }

    /// 4d 결함 찾기 R7: 껍데기가 '볼트에 못 닿아 옛 자리로 열림'(hold)을 알리면 켜 있어도 쉰다 — 목록 비움·경로 거절·`stalled`(커서를 붙든다)
    #[test]
    fn a_hold_from_the_shell_rests_the_area_even_when_the_old_folder_exists() {
        let td = tempfile::tempdir().unwrap();
        fs::write(td.path().join("옛.odpad"), "old").unwrap();
        let held = docs(td.path()).with_hold(Some("볼트 폴더에 닿지 못했어요".into()));
        assert!(held.stalled() && held.list().is_empty() && !held.path_ok("옛.odpad"));
        let off = PadFilesArea::docs(Some(td.path().to_path_buf()), false, None).with_hold(Some("x".into()));
        assert!(!off.stalled(), "꺼 있으면 쉴 것도 없다");
        assert!(!docs(td.path()).stalled() && docs(td.path()).list() == ["옛.odpad"], "hold 가 없으면 평소대로");
    }

    /// 4d 결함 찾기 B8: 폴더에 닿는 호출은 시간 상한이 있다 — 안 돌아오는 호출은 기다림만 끊는다
    #[test]
    fn a_call_that_never_returns_is_cut_off_by_the_time_limit() {
        let t = std::time::Instant::now();
        assert_eq!(within(Duration::from_millis(50), || {
            std::thread::sleep(Duration::from_secs(5));
            1
        }), None);
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(within(Duration::from_secs(5), || 7), Some(7));
    }

    /// 2회차(보안 1): 곁 그림 폴더가 바로 가기면 따라가 읽거나 쓰지 않는다(엔진의 `real` 규칙과 같다)
    #[cfg(unix)]
    #[test]
    fn copy_companions_never_follows_a_symlinked_asset_folder() {
        let td = tempfile::tempdir().unwrap();
        let root = td.path().join("패드");
        let (outside, outside2) = (td.path().join("바깥"), td.path().join("바깥2"));
        for d in [&root, &outside, &outside2] {
            fs::create_dir_all(d).unwrap();
        }
        let id = "c".repeat(64);
        fs::write(outside.join(&id), "SECRET-OUTSIDE").unwrap();
        fs::write(root.join("a.odpad"), "mine").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("a.assets")).unwrap(); // 원본 곁 그림 폴더가 바깥으로 가는 바로 가기
        let a = docs(&root);
        fs::write(root.join("a (충돌 d t).odpad"), "copy").unwrap();
        a.copy_companions("a.odpad", "a (충돌 d t).odpad");
        assert!(!root.join("a (충돌 d t).assets").join(&id).exists(), "바로 가기 원본 폴더의 내용을 가져오지 않는다");
        // 사본 쪽 그림 폴더가 바로 가기면 폴더 밖에 쓰지 않는다
        let id2 = "d".repeat(64);
        fs::create_dir_all(root.join("b.assets")).unwrap();
        fs::write(root.join("b.assets").join(&id2), "REAL-IMG").unwrap();
        fs::write(root.join("b.odpad"), "mine").unwrap();
        std::os::unix::fs::symlink(&outside2, root.join("b (충돌 d t).assets")).unwrap();
        fs::write(root.join("b (충돌 d t).odpad"), "copy").unwrap();
        a.copy_companions("b.odpad", "b (충돌 d t).odpad");
        assert!(!outside2.join(&id2).exists(), "바로 가기 도착 폴더 밖에 쓰지 않는다");
        // 보통 폴더는 복사되고 임시 파일이 남지 않는다
        fs::create_dir_all(root.join("c.assets")).unwrap();
        fs::write(root.join("c.assets").join(&id2), "IMG").unwrap();
        fs::write(root.join("c.odpad"), "mine").unwrap();
        fs::write(root.join("c (충돌 d t).odpad"), "copy").unwrap();
        a.copy_companions("c.odpad", "c (충돌 d t).odpad");
        let names: Vec<String> = fs::read_dir(root.join("c (충돌 d t).assets")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names, [id2.clone()], "{names:?}");
    }

    /// 2회차(보안 3·자료 6): 깊이·이름이 한도를 넘는 계산서는 '못 올린 파일'이고 깊은 폴더가 '읽지 못한 폴더'로 매번 알려지지 않는다
    #[test]
    fn a_sheet_beyond_the_depth_or_name_rules_is_unsynced_and_a_deep_folder_is_not_unreadable() {
        let td = tempfile::tempdir().unwrap();
        let deep = (0..20).map(|_| "d").collect::<Vec<_>>().join("/");
        let mut want = vec![format!("{deep}/깊.odpad"), "CON.odpad".to_string(), "a:b.mdproj".to_string()];
        assert!(want.iter().all(|n| !rel_ok(Kind::Docs, n)));
        want.retain(|n| put_odd(td.path(), n));
        assert!(put_odd(td.path(), &format!("{deep}/메모.md")) && put_odd(td.path(), "ok.odpad"));
        let l = docs(td.path()).listing();
        assert_eq!(l.paths, ["ok.odpad"]);
        assert!(l.unreadable.is_empty(), "깊은 폴더를 읽지 못한 폴더로 알리지 않는다: {:?}", l.unreadable);
        want.sort();
        assert_eq!(l.unsynced, want);
    }

    /// 2회차(보안 5): 열림 확인은 확장자 대소문자를 가리지 않는다
    #[test]
    fn busy_ignores_the_case_of_the_extension_of_the_owner_document() {
        let td = tempfile::tempdir().unwrap();
        let want = td.path().join("보.Odpad");
        let open = OpenCheck::new(move |p: &Path| p == want);
        let a = PadFilesArea::docs(Some(td.path().to_path_buf()), true, Some(open));
        let id = "a".repeat(64);
        fs::create_dir_all(td.path().join("보.assets")).unwrap();
        fs::write(td.path().join("보.Odpad"), "d").unwrap();
        fs::write(td.path().join("보.assets").join(&id), "img").unwrap();
        assert!(a.busy("보.Odpad") && a.busy(&format!("보.assets/{id}")));
    }

    /// 2회차(자료 2): 미래의 수정 시각은 안정된 것으로 보지 않는다(지문 없음)
    #[test]
    fn a_future_modification_time_gets_no_stamp() {
        let td = tempfile::tempdir().unwrap();
        let a = docs(td.path());
        let p = td.path().join("x.odpad");
        fs::write(&p, "x").unwrap();
        fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::now() + Duration::from_secs(3600)).unwrap();
        assert!(a.stamp("x.odpad").is_none());
        fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
        assert!(a.stamp("x.odpad").is_some());
    }
}
