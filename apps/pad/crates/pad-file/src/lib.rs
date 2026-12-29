//! `.odpad` 읽기·쓰기(design-plan 2.2 `[사용자 2026-11-03]`).
//!
//! JSON 텍스트, UTF-8(BOM 없음)·2칸 들여쓰기·LF·키 순서 고정. 식은 `source` 한 줄만 저장한다.
//! 모르는 영역·키는 원문 JSON 으로 각 노드의 `extra`·[`pad_core::RegionBody::Unknown`] 에 보관해 되쓴다.
//! op 저널은 [`Journal`](2.2절). 범위 밖: `.assets/` 자산, `.odpadz`, `.results.json`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod board;
mod decode;
mod encode;
mod journal;
mod protect;
mod regions;
pub mod assets;
pub mod csvio;
pub mod dxf;
pub mod export;
pub mod looks;
pub mod mcdx;
pub mod opjson;
pub mod xlsx;

pub use journal::{Journal, JournalWarning, Recovered};
pub use protect::{export_protected, seal};

use pad_core::Document;
use std::{fmt, fs, io, io::Write, path::Path, sync::atomic::{AtomicU64, Ordering}};

/// 이 앱이 쓰는 파일 형식 판 `(주, 부)`. 1.1 = `meta.page`(용지 방향) 추가, 1.2 = math 영역의 `show_steps`(대입값 보이기, 켰을 때만 씀) 추가
/// , 1.3 = P2 영역 종류 8개(table·image·control·include·drawing·mechanism·verify·block)·공통 키 tags/memo·canvas·구역 area·meta 키 4개(calc_options·currency·styles·header_footer)
/// , 1.4 = P3 영역 종류 4개(program·solve·plot·analysis)·수식 영역의 `show{keywords:false}`(기호 키워드 숨김, 켰을 때만 씀)
/// , 1.5 = 배포용 저장(`meta.protected`·정적 영역 frozen; W6-3)
/// , 1.6 = P5 영역 계약(sheet 영역, plot 종류 polar·contour·surface·scatter3d 와 계열의 `z`, include 의 `xref` 키; 저널 7판의 `batch` op)
/// , 1.7 = 셀렉터 영역의 쓴 줄 `used`·선정 이유 `reason`(R0685, 비면 키를 쓰지 않는다; 저널 9판의 `set_selector_evidence` op)
/// , 1.8 = 셀렉터 영역의 작업대 상태 `workbench`(R0716 ②-B, 비면 키를 쓰지 않는다; 저널 10판의 `set_selector` 선택 키). 1.8 은 작업대 상태가 든 문서만 쓴다 — 아래 [`WORKBENCH_FORMAT_VERSION`].
/// , 1.9 = 교재 인용 영역 `cite`(교재 팩 설계서 S4; 저널 11판의 `kind` op 이름 `cite`). 1.9 는 인용 영역이 든 문서만 쓴다 — 아래 [`CITE_FORMAT_VERSION`].
/// , 1.11 = LM 가이드 계산 요약 영역 `lmcalc`(R0762; 저널 13판의 `kind` op 이름 `lmcalc`). 1.11 은 그 영역이 든 문서만 쓴다 — 아래 [`LMCALC_FORMAT_VERSION`].
/// , 1.10 = 프로젝트 보드 배치 층 최상위 `board` 키(보드 설계서 2.2·2.5; 저널 12판의 `board_patch` op). 1.10 은 보드가 든 문서(`.odboard`)만 쓴다 — 아래 [`BOARD_FORMAT_VERSION`].
/// — 새 키만 더했으므로 부 판을 올린다(design-plan 2.2). 옛 문서는 키가 없어 꺼진 채 열린다.
/// 배포용 저장(W6-3)은 평소 문서를 1.4 로 두려고 1.5 를 따로 알았으나(`KNOWN_VERSION`), 1.6 이 현재 판이 되어 그 구분을 없앴다 — 보호 사본·정적 영역 문서도 현재 판으로 쓰인다(옛 판 파일은 '옛 판' 알림만으로 열린다).
/// 이 상수는 작업대 상태가 없는 문서의 저장 판이다: 1.8 에서 키만 더했으므로 작업대 상태가 없는 문서는 저장 바이트가 1.7 때와 같고(판 글자 포함), 옛 판 알림도 1.7 미만에서만 뜬다.
pub const FORMAT_VERSION: (u32, u32) = (1, 7);

/// 작업대 상태(`SelectorSpec::workbench`)가 든 문서가 저장되는 판(1.8). 읽기는 이 판까지 알림 없이 받는다(그보다 높으면 '더 새 판' 알림).
pub const WORKBENCH_FORMAT_VERSION: (u32, u32) = (1, 8);

/// 교재 인용 영역(`cite`)이 든 문서가 저장되는 판(1.9). 인용을 안 쓰는 문서의 저장 바이트는 그대로(1.7 또는 1.8)다.
/// 옛 판(1.8 이하) 앱은 `cite` 를 모르는 영역으로 원문 그대로 보존하고(`Region.body = Unknown`) 판 표지도 1.9 로 유지해 되쓴다(`encode` 의 '더 큰 부 판 유지').
pub const CITE_FORMAT_VERSION: (u32, u32) = (1, 9);

/// 프로젝트 보드(`Document.board`)가 든 문서가 저장되는 판(1.10). 보드가 없는 문서의 저장 바이트는 그대로(1.7~1.9)다.
/// 옛 판(1.9 이하) 앱은 `board` 를 모르는 최상위 키로 원문 보존하고 판 표지도 1.10 으로 유지해 되쓴다(`encode` 의 '더 큰 부 판 유지').
pub const BOARD_FORMAT_VERSION: (u32, u32) = (1, 10);

/// LM 가이드 계산 요약 영역(`lmcalc`, R0762)이 든 문서가 저장되는 판(1.11) — 이 앱이 아는 가장 높은 판이다. 그 영역을 안 쓰는 문서의 저장 바이트는 그대로(1.7~1.10)다.
/// 옛 판(1.10 이하) 앱은 `lmcalc` 를 모르는 영역으로 원문 그대로 보존하고 판 표지도 1.11 로 유지해 되쓴다(`encode` 의 '더 큰 부 판 유지').
pub const LMCALC_FORMAT_VERSION: (u32, u32) = (1, 11);

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// 빈 파일.
    Empty,
    /// JSON 문법 오류.
    Json(serde_json::Error),
    /// 구조 오류: 위치(`sections[0].regions[1]` 꼴)와 이유.
    Invalid { at: String, why: String },
    /// 파일의 주 판이 이 앱보다 크다(읽기 거부).
    UnsupportedMajor { file: (u32, u32) },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "파일 입출력 오류: {e}"),
            Error::Empty => write!(f, "빈 파일입니다"),
            Error::Json(e) => write!(f, "JSON 오류: {e}"),
            Error::Invalid { at, why } => write!(f, "{at}: {why}"),
            Error::UnsupportedMajor { file } => write!(
                f,
                "파일 형식 {}.{} 은 이 앱({}.{})보다 새 주 판이라 열 수 없습니다",
                file.0, file.1, FORMAT_VERSION.0, FORMAT_VERSION.1
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(e) => Some(e),
            Error::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Io(e)
    }
}

/// 열기는 성공했지만 사용자에게 알려야 하는 일.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Warning {
    /// 부 판이 더 큰 파일: 모르는 영역·키는 그대로 보존한다.
    NewerMinor { file: (u32, u32) },
    /// 옛 판 파일: 저장하면 현재 판으로 올라간다.
    OlderVersion { file: (u32, u32) },
    /// 모르는 영역 종류(원문 보존, 계산하지 않음).
    UnknownRegion { id: String, kind: String },
    /// 모르는 키(원문 보존).
    UnknownKeys { at: String, keys: Vec<String> },
    /// `meta.page` 의 값을 모른다: 방향은 세로로, 용지 크기는 A4 로 다룬다(문서는 그대로 열림). `key` 는 `page`·`size`·`orientation`.
    UnknownPageValue { key: String, value: String },
    /// 프로젝트 보드(`board`)의 어긋남을 열 때 고쳤다(불변식 5절 — 없는 영역을 가리키는 카드 줄·카드 없는 영역·겹친 id 등). 글은 한국어 한 줄.
    BoardHealed { what: String },
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::NewerMinor { file } => write!(
                f,
                "더 새로운 판({}.{})으로 저장된 파일입니다. 모르는 내용은 그대로 보존합니다",
                file.0, file.1
            ),
            Warning::OlderVersion { file } => write!(
                f,
                "옛 판({}.{}) 파일입니다. 저장하면 {}.{} 으로 올라갑니다",
                file.0, file.1, FORMAT_VERSION.0, FORMAT_VERSION.1
            ),
            Warning::UnknownRegion { id, kind } => {
                write!(f, "영역 '{id}': 모르는 종류 '{kind}' (보존만 하고 계산하지 않음)")
            }
            Warning::UnknownKeys { at, keys } => {
                write!(f, "{at}: 모르는 키 {} (보존)", keys.join(", "))
            }
            Warning::UnknownPageValue { key, value } => {
                let how = if key == "size" { "A4 로 다루고 저장 때 그대로 보존" } else { "세로로 다룸" };
                write!(f, "meta.page.{key}: 모르는 값 {value} ({how})")
            }
            Warning::BoardHealed { what } => write!(f, "보드: {what}"),
        }
    }
}

/// 글 영역 body(ProseMirror JSON 원문)로 받아도 되는가: 빈 문자열(빈 글)이거나 JSON 객체 하나.
/// 경계(저널 읽기·앱 명령)가 `EditOp::SetBody` 를 만들기 전에 부른다. 깊은 중첩은 serde_json 의 재귀 한도가 오류로 거른다.
pub fn check_body(body: &str) -> std::result::Result<(), String> {
    if body.is_empty() {
        return Ok(());
    }
    match serde_json::from_str::<serde_json::Value>(body) {
        Ok(serde_json::Value::Object(_)) => Ok(()),
        Ok(_) => Err("글 body 는 JSON 객체여야 합니다".into()),
        Err(e) => Err(format!("글 body 가 JSON 이 아닙니다: {e}")),
    }
}

/// 화면이 보낸 종류 op(`{"kind":"table","region":"r1","spec":{…}}`, `name` 은 생략하면 "set")를 `EditOp::Kind` 로 바꾼다.
/// 저널 줄과 같은 검사(모르는 종류·키, 표 모양)를 거친다. 경계(앱 명령)가 `apply_op` 전에 부른다.
pub fn kind_op_from_json(mut value: serde_json::Value) -> std::result::Result<pad_core::EditOp, String> {
    let serde_json::Value::Object(map) = &mut value else { return Err("편집이 객체가 아닙니다".into()) };
    map.entry("name").or_insert_with(|| "set".into());
    let mut cx = decode::Ctx { warnings: Vec::new() };
    regions::op_from_value(map, &mut cx).map(|(region, op)| pad_core::EditOp::Kind { region, op })
}

/// 문자열에서 문서를 읽는다.
pub fn from_str(text: &str) -> Result<(Document, Vec<Warning>)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        return Err(Error::Empty);
    }
    let value = serde_json::from_str(text).map_err(|e| {
        if e.to_string().starts_with("recursion limit exceeded") {
            Error::Invalid { at: "$".into(), why: "섹션 중첩이 너무 깊음 (JSON 재귀 한도 초과)".into() }
        } else {
            Error::Json(e)
        }
    })?;
    decode::decode(value)
}

/// 문서를 `.odpad` 텍스트(끝에 LF 한 줄)로 만든다.
pub fn to_string(doc: &Document) -> Result<String> {
    encode::encode(doc)
}

pub fn read(path: impl AsRef<Path>) -> Result<(Document, Vec<Warning>)> {
    from_str(&fs::read_to_string(path)?)
}

/// 원자 저장: 같은 폴더 임시 파일에 쓰고 fsync 한 뒤 `rename` 으로 교체한다.
/// 어느 단계에서 실패해도 원본은 그대로이고 임시 파일은 지운다.
// shortcut: 폴더 fsync 는 안 한다(Windows 에는 없음), 정전 직후 rename 소실 가능 — op 저널이 막는다.
pub fn write(path: impl AsRef<Path>, doc: &Document) -> Result<()> {
    write_guarded(path, doc, &|| Ok(()))
}

/// `write` 인데 교체(rename) 직전에 `before_rename` 을 부른다. 오류를 돌려주면 쓰지 않고 임시 파일을 지운다(바깥이 그 사이 바꾼 파일을 덮지 않으려는 마지막 확인).
pub fn write_guarded(path: impl AsRef<Path>, doc: &Document, before_rename: &dyn Fn() -> io::Result<()>) -> Result<()> {
    let text = encode::encode(doc)?;
    assets::before_write(path.as_ref(), doc)?; // 자산 먼저(design-plan 2.2), 지금은 자리만
    write_atomic_guarded(path.as_ref(), text.as_bytes(), before_rename)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic_guarded(path, bytes, &|| Ok(()))
}

// shortcut: 확인과 rename 사이 마이크로초 틈은 남는다(파일 잠금 없이는 못 막음), 바깥 편집기가 그 틈에 저장하면 덮는다 — 잠금이 필요해지면 고친다.
pub fn write_atomic_guarded(path: &Path, bytes: &[u8], before_rename: &dyn Fn() -> io::Result<()>) -> Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "파일 이름이 없는 경로"))?;
    let mut tmp_name = name.to_os_string();
    // 호출마다 유일한 이름 + create_new: 동시 저장이 서로의 임시 파일을 열거나 지우지 않는다.
    static SEQ: AtomicU64 = AtomicU64::new(0);
    tmp_name.push(format!(".{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let tmp = path.with_file_name(tmp_name);
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| before_rename()).and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(result?)
}
