//! 아이콘 — 셸 아이콘(링크 상태 훑기와 함께)·"아이콘 바꾸기"의 파일 아이콘 번호 격자·PNG 사본. 원본: ui/tabs/shortcuts.py `scan_items`·
//! `IconPicker`·`save_icon_copy` 의 계산 몫 + core/winicon.py.
//!
//! 윈도 아이콘을 꺼내는 일(ExtractIconExW·PrivateExtractIconsW·SHGetFileInfoW)은 [`IconBackend`] 뒤에 둔다 — 실물 [`SystemIcons`] 는 `cfg(windows)`
//! (`winicon.rs`), 리눅스는 못 꺼내는 빈 구현이고 시험은 가짜를 넣는다(W1 `explorer::Opener` 방식).

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::pathfn::{self, Flavor};
use super::png::{self, PngError};
use super::status::{link_status_with, Status};
use super::{all_ids, new_item_id, py_str};

/// 아이콘 고르기 격자에 보일 최대 수.
pub const ICON_GRID_MAX: usize = 240;
/// 파일 아이콘 사본 크기(꺼낼 때 요청하는 px).
pub const ICON_COPY_PX: u32 = 48;
/// 사본을 줄이는 최대 변(px) — 원본 `save_icon_copy` 의 `fit_rgba(…, 128)`.
pub const COPY_MAX: u32 = 128;
/// 셸 아이콘 캐시 상한(원본 `ICON_MAX`) — 화면이 센다.
pub const ICON_MAX: usize = 400;
/// 아이콘 파일 확장자(원본 `winicon.ICON_EXTS`).
pub const ICON_EXTS: [&str; 5] = [".ico", ".exe", ".dll", ".icl", ".cpl"];

/// 8bit RGBA 한 장.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Rgba {
    pub fn to_png(&self) -> Result<Vec<u8>, PngError> {
        png::encode_png(self.w, self.h, &self.data)
    }

    /// 화면 `<img src>` 에 바로 쓰는 `data:` 주소.
    pub fn data_url(&self) -> Option<String> {
        self.to_png().ok().map(|p| png::data_url(&p))
    }
}

/// 윈도 아이콘을 꺼내는 쪽 — 못 꺼내면 0·`None`(예외를 내지 않는다 — 원본 winicon 과 같다).
pub trait IconBackend {
    /// `.ico`/`.exe`/`.dll` 에 든 아이콘 수(`ExtractIconExW(path, -1)`).
    fn count(&self, path: &str) -> u32;
    /// 그 번호 아이콘을 `size` px 로(`PrivateExtractIconsW`).
    fn extract(&self, path: &str, index: u32, size: u32) -> Option<Rgba>;
    /// 파일·폴더의 셸 아이콘(큰 아이콘, `SHGetFileInfoW`).
    fn shell_icon(&self, path: &str) -> Option<Rgba>;
}

/// 실물 — 윈도는 `winicon.rs`, 그 밖은 늘 못 꺼낸다.
#[derive(Debug, Default)]
pub struct SystemIcons;

#[cfg(windows)]
impl IconBackend for SystemIcons {
    fn count(&self, path: &str) -> u32 {
        super::winicon::icon_count(path)
    }
    fn extract(&self, path: &str, index: u32, size: u32) -> Option<Rgba> {
        super::winicon::extract_rgba(path, index as i32, size as i32)
    }
    fn shell_icon(&self, path: &str) -> Option<Rgba> {
        super::winicon::shell_icon_rgba(path)
    }
}

#[cfg(not(windows))]
impl IconBackend for SystemIcons {
    fn count(&self, _path: &str) -> u32 {
        0
    }
    fn extract(&self, _path: &str, _index: u32, _size: u32) -> Option<Rgba> {
        None
    }
    fn shell_icon(&self, _path: &str) -> Option<Rgba> {
        None
    }
}

/// Windows 아이콘 모음(shell32.dll·imageres.dll) 경로 — 원본 `system_libraries`.
pub fn system_libraries() -> Vec<String> {
    let root = std::env::var("SystemRoot").ok().filter(|r| !r.is_empty()).unwrap_or_else(|| r"C:\Windows".into());
    ["shell32.dll", "imageres.dll"].iter().map(|n| format!("{root}\\System32\\{n}")).collect()
}

// ════════════════════════════════════════════════════════════════════════
//  링크 상태 + 셸 아이콘 훑기 (원본 scan_items, 282줄)
// ════════════════════════════════════════════════════════════════════════
/// 한 항목의 훑기 결과.
#[derive(Debug, Clone)]
pub struct Scanned {
    pub key: String,
    pub status: Status,
    pub icon: Option<Rgba>,
}

/// `[(열쇠, 항목)]` 마다 링크 상태와(폴더·파일이고 있으면) 셸 아이콘. 열쇠는 화면이 정한다(상태가 달라질 수 있는 값 = 종류·대상·작업 폴더).
pub fn scan_items(
    entries: &[(String, Value)],
    icons: bool,
    backend: &dyn IconBackend,
    flavor: Flavor,
    get_env: &dyn Fn(&str) -> Option<String>,
) -> Vec<Scanned> {
    entries
        .iter()
        .map(|(key, item)| {
            let status = link_status_with(item, flavor, get_env);
            let kind = item.get("kind").and_then(Value::as_str).unwrap_or("");
            let icon = if icons && matches!(kind, "folder" | "file") && matches!(status.state, "ok" | "warn") {
                let target = item.get("target").map(py_str).unwrap_or_default();
                backend.shell_icon(&pathfn::normpath(target.trim(), flavor))
            } else {
                None
            };
            Scanned { key: key.clone(), status, icon }
        })
        .collect()
}

// ════════════════════════════════════════════════════════════════════════
//  아이콘 바꾸기 (원본 IconPicker·save_icon_copy)
// ════════════════════════════════════════════════════════════════════════
pub fn is_png_path(path: &str) -> bool {
    path.to_lowercase().ends_with(".png")
}

/// 고른 파일의 안내 — `.png` 는 읽을 수 있는지, 그 밖은 아이콘 수.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconInfo {
    Png { w: u32, h: u32 },
    PngBad(String),
    Count(u32),
}

pub fn icon_info(path: &str, backend: &dyn IconBackend) -> IconInfo {
    if is_png_path(path) {
        return match png::read_png(Path::new(path)) {
            Ok((w, h, _)) => IconInfo::Png { w, h },
            Err(e) => IconInfo::PngBad(e.to_string()),
        };
    }
    IconInfo::Count(backend.count(path))
}

/// 아이콘 격자 조각 — `start` 번부터 `n` 개(`ICON_GRID_MAX` 안), 32px 미리 보기를 PNG `data:` 주소로. 못 꺼낸 번호는 `None`.
pub fn icon_thumbs(path: &str, start: usize, n: usize, backend: &dyn IconBackend) -> Vec<Option<String>> {
    (start..(start + n).min(ICON_GRID_MAX)).map(|i| backend.extract(path, i as u32, 32).and_then(|px| px.data_url())).collect()
}

/// 아이콘 픽셀 → `<icons>/<id>.png` 사본. `(id, 사본 이름)` — 항목에 id 가 없었으면 새로 만든다(원본 `save_icon_copy` 가 항목에 `id` 를 심던 것).
pub fn save_icon_copy(data: &Value, item_id: Option<&str>, px: &Rgba, dir: &Path) -> io::Result<(String, String)> {
    let (w, h, rgba) = png::fit_rgba(px.w, px.h, &px.data, COPY_MAX);
    let sid = match item_id.filter(|s| !s.is_empty()) {
        Some(s) => s.to_string(),
        None => new_item_id(&all_ids(data)),
    };
    let name = format!("{sid}.png");
    png::write_png(&dir.join(&name), w, h, &rgba)?;
    Ok((sid, name))
}

/// [적용] — 고른 파일 아이콘의 픽셀을 꺼내 PNG 사본을 저장하고 `(아이콘 값, 항목 id)`. 못 꺼내면 `Err(안내 글)`.
pub fn apply_file_icon(
    data: &Value,
    item_id: Option<&str>,
    path: &str,
    index: i64,
    backend: &dyn IconBackend,
    dir: &Path,
) -> Result<(Value, String), String> {
    let px = if is_png_path(path) {
        match png::read_png(Path::new(path)) {
            Ok((w, h, data)) => Some(Rgba { w, h, data }),
            Err(e) => return Err(format!("아이콘을 읽지 못했습니다: {e}")),
        }
    } else {
        backend.extract(path, index.max(0) as u32, ICON_COPY_PX)
    };
    let Some(px) = px else { return Err("이 번호의 아이콘을 꺼내지 못했습니다".into()) };
    let (sid, name) = save_icon_copy(data, item_id, &px, dir).map_err(|e| format!("아이콘을 읽지 못했습니다: {e}"))?;
    Ok((json!({"kind": "file", "path": path, "index": index, "copy": name}), sid))
}

/// 저장된 PNG 사본 → 화면 `data:` 주소(읽어 해석되는 것만 — 원본 `custom_texture` 가 못 읽으면 기본 아이콘으로 두던 것).
pub fn copy_data_url(path: &PathBuf) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    png::decode_png(&bytes).ok()?;
    Some(png::data_url(&bytes))
}

/// `icon_summary`(편집 창의 아이콘 줄 글) — 원본 2319줄.
pub fn icon_summary(icon: Option<&Value>, label_name: &dyn Fn(&str) -> Option<String>, flavor: Flavor) -> String {
    let Some(ic) = icon.and_then(Value::as_object) else { return "기본(셸 아이콘)".into() };
    match ic.get("kind").and_then(Value::as_str) {
        Some("badge") => {
            let c = ic.get("color").map(py_str).unwrap_or_default();
            format!("글자 배지 '{}' ({})", ic.get("text").map(py_str).unwrap_or_default(), label_name(&c).unwrap_or(c))
        }
        Some("file") => {
            let path = ic.get("path").map(py_str).unwrap_or_default();
            let base = pathfn::basename(&path, flavor);
            let idx = ic.get("index").and_then(Value::as_i64).unwrap_or(0);
            format!("파일 아이콘: {}{}", if base.is_empty() { "(사본)".to_string() } else { base }, if path.to_lowercase().ends_with(".png") { String::new() } else { format!(" #{idx}") })
        }
        _ => "기본(셸 아이콘)".into(),
    }
}
