//! Ergo 앱 대표색·테마 약속 v3 (R0660·R0662·R0697) — 원본 설명: OdysseyLauncher `docs/앱-색.md`, 설계 홈 리포 `docs/reviews/2026-11-23-appcolor-design.md`.
//!
//! 이 파일 하나를 각 앱 저장소(노트·패드·뷰어·허브)에 **그대로(바이트까지)** 복사해 쓴다. std 만 쓰고 `crate::` 를 참조하지 않는다(`client/suite_tray_client.rs` 와 같은 꼴).
//! 고치면 `docs/앱-색.md` 의 sha256 과 네 앱 사본을 같이 맞춘다.
//!
//! ## 색 파일
//! 윈도 `%APPDATA%\Ergo\app-colors.txt`, 그 밖(시험·개발)은 `$XDG_CONFIG_HOME/ergo/app-colors.txt`(없으면 `~/.config/ergo/`). PC 마다 한 벌.
//! 맨 위 `# ergo app colors v1`(v2·v3 도 머리는 그대로 — 옛 사본이 모르는 줄을 보존하므로 섞여도 안 깨진다), 줄마다 `<앱>=#rrggbb`(앱 ∈ [`APPS`], 소문자 hex — 읽을 때는 대문자도 받는다). 줄이 없으면 그 앱은 기본색.
//! 테마 줄(R0697, v3 — 앱마다 따로): `<앱>.theme=light|dark`(앱 ∈ [`APPS`]). 읽기: 자기 줄이 있으면 그 값(모르는 값이면 어둡게), 없으면 옛 공용 `theme=` 줄(R0662 — 지금 쓰던 값이 이어지게), 그것도 없으면 어둡게([`Theme::Dark`]).
//! 같은 줄이 여럿이면 마지막 줄이 이긴다. 쓰기: 자기 줄만, 어둡게도 `<앱>.theme=dark` 로 **명시해서** 쓴다(옛 공용 줄이 밝게여도 이기게). 옛 `theme=` 줄은 쓰지도 지우지도 않는다 — 다른 앱 줄·색 줄·모르는 줄과 함께 그대로 남는다.
//! 파일이 [`MAX_FILE_BYTES`] 를 넘으면 읽기는 기본(색 없음·어둡게), 쓰기는 오류로 거절한다.
//! 모르는 줄·깨진 줄은 읽을 때 무시하고 쓸 때 **그대로 남긴다**. 쓰기는 파일을 다시 읽어 그 앱(또는 테마)의 줄만 바꾸고 임시 파일(이름에 프로세스 번호와 프로세스 안 카운터, `create_new`) → 이름 바꾸기로 바꿔치운다(`None` 이면 줄을 지운다).
//! 프로세스 사이 잠금은 없다(읽고-고치고-바꾸기 사이에 다른 앱이 같은 파일을 쓰면 먼저 쓴 줄이 사라질 수 있다 — `docs/앱-색.md` 알려진 한계).
//! 경로를 인자로 받는 `*_from`·`*_to` 함수가 본체이고 [`read`]·[`write`]·[`read_theme`]·[`write_theme`]·[`modified`] 는 기본 경로([`default_path`])를 얹은 얇은 겉이다 — 시험은 임시 폴더 경로를 넣는다.
//!
//! ## 색 하나에서 다섯 색
//! 앱마다 색 하나(mid)를 고르면 [`derive`] 가 나머지를 정수 식으로 뽑는다(식 표·시험 벡터는 `docs/앱-색.md`). 줄이 없거나 기본 mid 와 같으면 [`default_accent`] 의
//! "문서의 원래 다섯 색"(orca-ui `icons/make_icons.py` `COLORS`)을 그대로 쓴다 — 기본 모양은 한 픽셀도 안 바뀐다.
//!
//! ## 밝은 판 위 포인트 글자·선 ([`ink_on_light`])
//! 밝게 테마에서 포인트(링크·고른 항목 글자·선택 테두리)는 `mid` 그대로면 명암비가 모자라 정수 식으로 짙게 만든다 — 식은 [`ink_on_light`].
//!
//! ## 아이콘 층 파일 (`assets/icons/layers/<앱>-<크기>.bin`, `scripts/make_icons.py --layers` 가 만든다) — 꼴을 여기에 못 박는다
//! 모든 값은 리틀엔디언. 머리 8바이트: `"ERGL"`(마법 글자) · 판 번호 `u8`(지금 1) · 무게 수 `u8`(지금 5) · 한 변 `n` `u16`. 이어서
//! ① 바탕 RGBA `4·n²` 바이트(다섯 색을 모두 검정으로 그린 그림 — 곧은 알파, 위에서 아래로·왼쪽에서 오른쪽으로),
//! ② 무게 다섯 장(차례 a·b·c·hi·dk, 장마다 `n²` 바이트, 0~255) — 무게ₖ = (ink k 만 흰색·나머지 검정으로 그린 장 − 바탕)의 채널 평균.
//! 아이콘 그림은 색에 선형이라 [`compose_icon`] 이 `채널 = (바탕·255 + Σ 무게ₖ·색ₖ + 127) / 255`(255 에서 자름), 알파는 바탕 그대로로 합친다.
#![allow(dead_code)]

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::SystemTime;

/// `[r, g, b]`.
pub type Rgb = [u8; 3];

/// 색 파일이 아는 앱(차례는 [`read_all_from`] 의 칸 차례).
pub const APPS: [&str; 5] = ["note", "pad", "viewer", "hub", "launcher"];
/// 색 파일 이름(폴더는 [`default_path`]).
pub const FILE_NAME: &str = "app-colors.txt";
/// 파일 맨 위 줄.
pub const HEADER: &str = "# ergo app colors v1";
/// 포인트 위 글자(`on-primary` `#0d0e12`)가 보이려면 mid 의 밝기(`(299r+587g+114b)/1000`)가 이 값 이상이어야 한다 `[AI 제안]`.
pub const MIN_BRIGHTNESS: u32 = 90;
/// 색 파일 크기 상한(바이트) — 넘으면 읽기는 기본값, 쓰기는 거절한다.
pub const MAX_FILE_BYTES: u64 = 64 * 1024;
/// 옛 공용 테마 줄의 열쇠(`theme=light`, v2). v3 는 읽기만 한다(자기 줄이 없을 때 따르는 값) — 쓰지도 지우지도 않는다.
pub const THEME_KEY: &str = "theme";
/// 앱별 테마 줄 열쇠의 끝(`note.theme=light`) — [`theme_key`].
pub const THEME_SUFFIX: &str = ".theme";
/// 설정 판 견본 색 여덟: 기본 다섯 앱의 mid + `[AI 제안]` 셋(분홍·노랑·초록).
pub const SWATCHES: [Rgb; 8] = [[0x2f, 0x86, 0xff], [0xff, 0x8f, 0x2e], [0x1f, 0xbf, 0xa6], [0x9b, 0x5c, 0xff], [0xa7, 0xb0, 0xbd], [0xff, 0x5c, 0x8a], [0xf2, 0xc2, 0x30], [0x5a, 0xd1, 0x5a]];
/// 너무 어두운 색([`too_dark`])을 골랐을 때 화면에 보이는 말.
pub const TOO_DARK_MSG: &str = "더 밝은 색을 골라 주세요";
/// 층 파일 머리 앞 네 글자.
pub const LAYER_MAGIC: [u8; 4] = *b"ERGL";
const LAYER_VERSION: u8 = 1;
const LAYER_INKS: usize = 5;
const LAYER_MAX_SIDE: usize = 1024;

/// 칸 번호(`APPS` 안의 차례). 모르는 앱이면 None.
pub fn app_index(app: &str) -> Option<usize> {
    APPS.iter().position(|a| *a == app)
}

/// 화면 테마(R0662). 줄이 없거나 모르는 값이면 [`Theme::Dark`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

impl Theme {
    /// 테마 줄의 값(`light` — 대소문자 무관, 앞뒤 공백 무시). 그 밖은 어둡게.
    pub fn from_value(v: &str) -> Self {
        if v.trim().eq_ignore_ascii_case("light") {
            Self::Light
        } else {
            Self::Dark
        }
    }
}

/// 색 파일을 한 번 읽은 결과: 다섯 앱 색과 앱별 테마 줄(칸 차례는 모두 [`APPS`]), 옛 공용 테마 줄. 앱의 테마는 [`ColorFile::theme_of`] 로 읽는다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColorFile {
    pub colors: [Option<Rgb>; 5],
    /// 앱별 `<앱>.theme=` 줄(R0697). 줄이 없으면 None.
    pub themes: [Option<Theme>; 5],
    /// 옛 공용 `theme=` 줄(v2). 줄이 없으면 None.
    pub shared_theme: Option<Theme>,
}

impl ColorFile {
    /// `app` 의 테마: 자기 줄 → 옛 공용 줄 → 어둡게. 모르는 앱은 공용 줄 → 어둡게.
    pub fn theme_of(&self, app: &str) -> Theme {
        app_index(app).and_then(|i| self.themes[i]).or(self.shared_theme).unwrap_or_default()
    }
}

/// 앱별 테마 줄의 열쇠(`note.theme`).
pub fn theme_key(app: &str) -> String {
    format!("{app}{THEME_SUFFIX}")
}

// ---------------------------------------------------------------- 색 글자

/// `#rrggbb`(대소문자 무관)를 해독한다. `#` 가 없거나 길이·문자가 틀리면 None.
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// `#rrggbb`(소문자).
pub fn to_hex(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

// ---------------------------------------------------------------- 색 파일

/// 색 파일 폴더를 바꾸는 환경 값 — ErgoDesigner 가 한 볼트(`<볼트>/.ergo/settings`)를 쓸 때 건다(R0743).
pub const DIR_ENV: &str = "ERGO_COLORS_DIR";

/// 색 파일의 기본 자리. `ERGO_COLORS_DIR` 가 있으면 그 폴더, 없으면 플랫폼 설정 폴더. 폴더 환경 값을 알 수 없으면 None.
pub fn default_path() -> Option<PathBuf> {
    let nonempty = |v: Option<std::ffi::OsString>| v.filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if let Some(d) = nonempty(std::env::var_os(DIR_ENV)) {
        Some(d)
    } else if cfg!(windows) {
        nonempty(std::env::var_os("APPDATA")).map(|b| b.join("Ergo"))
    } else {
        nonempty(std::env::var_os("XDG_CONFIG_HOME")).or_else(|| nonempty(std::env::var_os("HOME")).map(|h| h.join(".config"))).map(|b| b.join("ergo"))
    };
    dir.map(|d| d.join(FILE_NAME))
}

/// 한 줄이 `<앱>=<값>` 꼴이면 (앱 이름, 값 글자). 주석·빈 줄·`=` 없는 줄은 None.
fn split_line(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with('#') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim(), v.trim()))
}

fn read_text(path: &Path) -> io::Result<Option<String>> {
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "색 파일이 64 KB 를 넘어 읽지 않았습니다"));
    }
    let s = String::from_utf8(bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "색 파일이 UTF-8 이 아니라서 고치지 않았습니다"))?;
    Ok(Some(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s)))
}

/// 파일을 한 번 읽어 다섯 앱 색과 테마 줄들을 낸다. 파일이 없거나 못 읽거나(64 KB 초과 포함) 줄이 없거나 깨졌으면 그 값은 기본(색·테마 줄 None → 어둡게).
/// 같은 앱 색 줄이 여럿이면 뒤의 읽히는 줄이, 테마 줄(앱별·공용 각각)이 여럿이면 마지막 줄이 이긴다.
pub fn read_file_from(path: &Path) -> ColorFile {
    let mut out = ColorFile::default();
    let Ok(Some(text)) = read_text(path) else { return out };
    for (k, v) in text.lines().filter_map(split_line) {
        if k == THEME_KEY {
            out.shared_theme = Some(Theme::from_value(v));
        } else if let Some(i) = k.strip_suffix(THEME_SUFFIX).and_then(app_index) {
            out.themes[i] = Some(Theme::from_value(v));
        } else if let Some((i, c)) = app_index(k).zip(parse_hex(v)) {
            out.colors[i] = Some(c);
        }
    }
    out
}

/// 파일의 다섯 앱 색(칸 차례는 [`APPS`]). 파일이 없거나 못 읽거나 줄이 없거나 깨졌으면 그 칸은 None(= 기본색).
pub fn read_all_from(path: &Path) -> [Option<Rgb>; 5] {
    read_file_from(path).colors
}

/// 파일에서 `app` 의 테마([`ColorFile::theme_of`] — 자기 줄 → 옛 공용 줄 → 어둡게).
pub fn read_theme_from(path: &Path, app: &str) -> Theme {
    read_file_from(path).theme_of(app)
}

/// `app` 의 색(없거나 모르는 앱이면 None).
pub fn read_from(path: &Path, app: &str) -> Option<Rgb> {
    read_all_from(path)[app_index(app)?]
}

/// 색 파일의 마지막 고친 시각(파일이 없으면 None) — 창이 초점을 받을 때 바뀌었는지 보려는 것.
pub fn modified_of(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// `app` 의 줄만 바꿔 쓴다(`None` = 줄을 지움 = 기본값). 파일을 다시 읽어 다른 줄은 그대로 두고, 폴더가 없으면 만들며, 임시 파일 → 이름 바꾸기로 바꿔치운다.
/// 모르는 앱이면 `InvalidInput`, 파일이 UTF-8 이 아니거나 64 KB 를 넘으면 `InvalidData` 로 아무것도 쓰지 않는다. 바뀔 것이 없으면(없는 줄을 또 지움 등) 파일을 건드리지 않는다.
pub fn write_to(path: &Path, app: &str, color: Option<Rgb>) -> io::Result<()> {
    if app_index(app).is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("모르는 앱 이름: {app}")));
    }
    write_line(path, app, color.map(|c| format!("{app}={}", to_hex(c))))
}

/// `app` 의 테마 줄(`<앱>.theme=`)만 바꿔 쓴다. 어둡게도 `dark` 로 명시해서 쓴다(옛 공용 `theme=light` 줄이 있어도 자기 줄이 이기게) — 옛 공용 줄은 건드리지 않는다.
/// 모르는 앱이면 `InvalidInput`. 나머지는 [`write_to`] 와 같다.
pub fn write_theme_to(path: &Path, app: &str, theme: Theme) -> io::Result<()> {
    if app_index(app).is_none() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("모르는 앱 이름: {app}")));
    }
    let value = if theme == Theme::Light { "light" } else { "dark" };
    let key = theme_key(app);
    write_line(path, &key, Some(format!("{key}={value}")))
}

/// 열쇠 `key` 의 줄을 `new_line`(None = 지움)으로 바꾼다 — `write_to`·`write_theme_to` 의 본체.
fn write_line(path: &Path, key: &str, new_line: Option<String>) -> io::Result<()> {
    let old = read_text(path)?;
    let mut lines: Vec<String> = old.as_deref().unwrap_or("").lines().map(str::to_string).collect();
    let mut placed = false;
    let mut out = Vec::with_capacity(lines.len() + 2);
    for line in lines.drain(..) {
        if split_line(&line).is_some_and(|(k, _)| k == key) {
            // 그 열쇠의 줄(깨진 값 포함): 첫 줄 자리에 새 줄을 두고 나머지는 버린다.
            if let (false, Some(n)) = (placed, &new_line) {
                out.push(n.clone());
                placed = true;
            }
        } else {
            out.push(line);
        }
    }
    if let (false, Some(n)) = (placed, new_line) {
        out.push(n);
    }
    if !out.iter().any(|l| l.trim() == HEADER) && !out.is_empty() {
        out.insert(0, HEADER.to_string());
    }
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    if old.is_none() && text.is_empty() {
        return Ok(()); // 파일이 없는데 지우려 했다.
    }
    if old.as_deref().map(|o| o.lines().collect::<Vec<_>>().join("\n") + "\n") == Some(text.clone()) {
        return Ok(());
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = write_new_tmp(path, &text)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// 임시 파일을 `create_new` 로 새로 만들어 글을 쓴다. 이름 = `<파일>.<프로세스 번호>.<프로세스 안 카운터>.tmp` — 같은 프로세스의 두 실이 같은 이름을 쓰지 않고, 남아 있던 옛 파일을 덮지 않는다.
fn write_new_tmp(path: &Path, text: &str) -> io::Result<PathBuf> {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    for _ in 0..32 {
        let tmp = path.with_file_name(format!("{FILE_NAME}.{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(mut f) => {
                return match f.write_all(text.as_bytes()) {
                    Ok(()) => Ok(tmp),
                    Err(e) => {
                        drop(f);
                        let _ = std::fs::remove_file(&tmp);
                        Err(e)
                    }
                };
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "임시 파일 이름을 정하지 못했습니다"))
}

/// 기본 자리의 파일에서 `app` 의 색.
pub fn read(app: &str) -> Option<Rgb> {
    read_from(&default_path()?, app)
}

/// 기본 자리의 파일에서 다섯 앱의 색.
pub fn read_all() -> [Option<Rgb>; 5] {
    default_path().map_or([None; 5], |p| read_all_from(&p))
}

/// 기본 자리의 파일에서 `app` 의 테마.
pub fn read_theme(app: &str) -> Theme {
    default_path().map_or(Theme::Dark, |p| read_theme_from(&p, app))
}

/// 기본 자리의 파일에 `app` 의 테마를 쓴다([`write_theme_to`]).
pub fn write_theme(app: &str, theme: Theme) -> io::Result<()> {
    let path = default_path().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "색 파일 자리를 알 수 없습니다"))?;
    write_theme_to(&path, app, theme)
}

/// 기본 자리의 파일에 `app` 의 색을 쓴다([`write_to`]).
pub fn write(app: &str, color: Option<Rgb>) -> io::Result<()> {
    let path = default_path().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "색 파일 자리를 알 수 없습니다"))?;
    write_to(&path, app, color)
}

/// 기본 자리의 파일의 마지막 고친 시각.
pub fn modified() -> Option<SystemTime> {
    modified_of(&default_path()?)
}

// ---------------------------------------------------------------- 다섯 색 뽑기

/// 한 앱의 색 묶음. `a`·`b`·`c`·`hi`·`dk` 는 아이콘 svg 의 다섯 색(원값), `acc_hi`·`acc_lo` 는 화면 입체 채움의 두 끝(원값 `a`·`c` 를 가운데 `b` 쪽으로 35% 당긴 것).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accent {
    /// 고리 밝은 끝.
    pub a: Rgb,
    /// 가운데(mid, `acc-mid`·`primary`).
    pub b: Rgb,
    /// 고리 짙은 끝.
    pub c: Rgb,
    /// 아이콘 속 도형(띠) 밝은 끝.
    pub hi: Rgb,
    /// 아이콘 속 그늘.
    pub dk: Rgb,
    /// `acc-hi`: `fill`·`fill-b` 위 끝.
    pub acc_hi: Rgb,
    /// `acc-lo`: `fill` 아래 끝.
    pub acc_lo: Rgb,
}

/// 채널마다 `(x·wx + y·wy + 50) / 100` — 가중치 합이 100 인 정수 섞기(반올림은 `(x + 50) / 100`).
fn blend(x: Rgb, wx: u32, y: Rgb, wy: u32) -> Rgb {
    let ch = |i: usize| ((x[i] as u32 * wx + y[i] as u32 * wy + 50) / 100) as u8;
    [ch(0), ch(1), ch(2)]
}

const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];

/// 두 끝(원값)을 가운데로 35% 당긴 `acc-hi`·`acc-lo`.
fn pulled(end: Rgb, mid: Rgb) -> Rgb {
    blend(end, 65, mid, 35)
}

/// 색 하나(mid)에서 다섯 색과 당긴 둘을 뽑는다 — 식은 `docs/앱-색.md`: `a = mid·50 + 255·50`, `c = mid·72`, `hi = mid·28 + 255·72`, `dk = mid·45`(모두 /100, 반올림),
/// `acc_hi = a·65 + mid·35`, `acc_lo = c·65 + mid·35`. 색상은 안 돌리고 밝기만 바꾼다 `[AI 제안]`.
pub fn derive(mid: Rgb) -> Accent {
    let a = blend(mid, 50, WHITE, 50);
    let c = blend(mid, 72, BLACK, 28);
    Accent { a, b: mid, c, hi: blend(mid, 28, WHITE, 72), dk: blend(mid, 45, BLACK, 55), acc_hi: pulled(a, mid), acc_lo: pulled(c, mid) }
}

/// 앱마다 문서의 원래 다섯 색 (a, b, c, hi, dk) — orca-ui `icons/make_icons.py` `COLORS`, 차례는 [`APPS`].
const DEFAULTS: [[Rgb; 5]; 5] = [
    [[0x6f, 0xd6, 0xff], [0x2f, 0x86, 0xff], [0x3a, 0x4b, 0xe0], [0xbf, 0xe6, 0xff], [0x1a, 0x25, 0x90]], // note
    [[0xff, 0xd1, 0x66], [0xff, 0x8f, 0x2e], [0xe7, 0x46, 0x2c], [0xff, 0xe1, 0x9c], [0x9c, 0x2a, 0x12]], // pad
    [[0x93, 0xf0, 0xc4], [0x1f, 0xbf, 0xa6], [0x0c, 0x7d, 0xa3], [0xbf, 0xf5, 0xd8], [0x07, 0x5a, 0x72]], // viewer
    [[0xd7, 0xb5, 0xff], [0x9b, 0x5c, 0xff], [0x5a, 0x2f, 0xd8], [0xee, 0xdf, 0xff], [0x2f, 0x14, 0x88]], // hub
    [[0xff, 0xff, 0xff], [0xa7, 0xb0, 0xbd], [0x47, 0x4f, 0x5c], [0xff, 0xff, 0xff], [0x1c, 0x21, 0x29]], // launcher(크롬)
];

/// 그 앱의 기본 mid. 모르는 앱은 런처(크롬)의 것.
pub fn default_mid(app: &str) -> Rgb {
    DEFAULTS[app_index(app).unwrap_or(4)][1]
}

/// 그 앱의 원래 다섯 색 + 35% 당긴 둘(문서 `loop-theme.md` 표). 모르는 앱은 런처(크롬)의 것 — 색을 정해 주지 않은 앱이 지금까지 쓰던 색이다.
pub fn default_accent(app: &str) -> Accent {
    let [a, b, c, hi, dk] = DEFAULTS[app_index(app).unwrap_or(4)];
    Accent { a, b, c, hi, dk, acc_hi: pulled(a, b), acc_lo: pulled(c, b) }
}

/// 색 파일의 값(없으면 None)에서 그 앱이 쓸 색 묶음: 없거나 기본 mid 와 같으면 [`default_accent`], 아니면 [`derive`].
pub fn accent_for(app: &str, mid: Option<Rgb>) -> Accent {
    match mid {
        Some(m) if m != default_mid(app) => derive(m),
        _ => default_accent(app),
    }
}

/// mid 가 포인트 위 글자가 안 보일 만큼 어두운가 — 화면이 저장 전에 막는 데 쓴다("더 밝은 색을 골라 주세요").
pub fn too_dark(mid: Rgb) -> bool {
    (299 * mid[0] as u32 + 587 * mid[1] as u32 + 114 * mid[2] as u32) / 1000 < MIN_BRIGHTNESS
}

// ---------------------------------------------------------------- 밝은 판 위 포인트

/// 밝은 판에서 가장 어두운 끝(`plate-b` `#edeff3`) — 포인트 글자·선은 이 위에서 명암비 4.5:1 이상이어야 한다.
pub const LIGHT_PLATE_DARK_END: Rgb = [0xed, 0xef, 0xf3];
/// 그 위에서 4.5:1 이 되는 상대 휘도 상한 ×10⁶: `(L(#edeff3) + 0.05) / 4.5 − 0.05 = 0.152685…` 를 소수 넷째 자리까지 내림(2026-11-23, f64 로 계산한 상수).
const INK_MAX_LUMINANCE_PPM: u64 = 152_600;
/// sRGB 채널값(0..=255)의 선형화 ×10⁶ 을 16 간격(마지막은 255)으로 찍은 표(WCAG: `c/255 ≤ 0.03928 ? c/12.92 : ((c/255+0.055)/1.055)^2.4`).
/// 사이는 직선으로 잇는다 — 곡선이 아래로 볼록이라 실제보다 같거나 크게(최대 0.0015) 나와 판정이 늘 조심스러운 쪽이다.
const LINEAR_PPM: [u32; 17] = [0, 5_182, 14_444, 29_557, 51_269, 80_220, 116_971, 162_029, 215_861, 278_894, 351_533, 434_154, 527_115, 630_757, 745_404, 871_367, 1_000_000];

fn linear_ppm(c: u8) -> u64 {
    let c = c as u32;
    let (i, span) = if c >= 240 { (15, 15) } else { (c as usize / 16, 16) };
    let (lo, hi) = (LINEAR_PPM[i] as u64, LINEAR_PPM[i + 1] as u64);
    lo + (hi - lo) * (c - i as u32 * 16) as u64 / span
}

/// 상대 휘도 ×10⁶(정수 식 — 부동소수·`powf` 를 쓰지 않아 플랫폼마다 같은 값이 나온다).
fn luminance_ppm(c: Rgb) -> u64 {
    (2126 * linear_ppm(c[0]) + 7152 * linear_ppm(c[1]) + 722 * linear_ppm(c[2])) / 10_000
}

/// 밝은 판 위에서 글자·선으로 쓰는 포인트 색(R0662, orca-ui `accent-ink-mix 0.5`): 채널마다 `(mid·50 + 50) / 100`(mid 50% + 검정 50%).
/// 옅은 색(흰색·옅은 회색·밝은 노랑 등)은 그래도 `#edeff3`([`LIGHT_PLATE_DARK_END`]) 위에서 4.5:1 에 못 미치므로, 휘도가 상한을 넘는 동안 채널을 `×97/100`(내림)으로 비례해 줄인다.
/// 견본 여덟 색([`SWATCHES`])은 줄이지 않는다 — 결과가 위 기본 식과 같다.
pub fn ink_on_light(mid: Rgb) -> Rgb {
    let mut ink = blend(mid, 50, BLACK, 50);
    while luminance_ppm(ink) > INK_MAX_LUMINANCE_PPM {
        ink = ink.map(|c| (c as u32 * 97 / 100) as u8);
    }
    ink
}

// ---------------------------------------------------------------- 아이콘 합치기

/// 층 파일(머리 주석의 꼴)과 색 묶음 → (한 변, RGBA 곧은 알파 `4·n²` 바이트). 머리·길이가 틀리면 None.
pub fn compose_icon(layers: &[u8], accent: &Accent) -> Option<(u32, Vec<u8>)> {
    if layers.len() < 8 || layers[..4] != LAYER_MAGIC || layers[4] != LAYER_VERSION || layers[5] as usize != LAYER_INKS {
        return None;
    }
    let n = u16::from_le_bytes([layers[6], layers[7]]) as usize;
    if n == 0 || n > LAYER_MAX_SIDE || layers.len() != 8 + n * n * (4 + LAYER_INKS) {
        return None;
    }
    let px = n * n;
    let base = &layers[8..8 + 4 * px];
    let weights = &layers[8 + 4 * px..];
    let inks = [accent.a, accent.b, accent.c, accent.hi, accent.dk];
    let mut out = base.to_vec();
    for i in 0..px {
        for ch in 0..3 {
            let mut acc = base[4 * i + ch] as u32 * 255;
            for (k, ink) in inks.iter().enumerate() {
                acc += weights[k * px + i] as u32 * ink[ch] as u32;
            }
            out[4 * i + ch] = ((acc + 127) / 255).min(255) as u8;
        }
    }
    Some((n as u32, out))
}

// ---------------------------------------------------------------- 시험

#[cfg(test)]
mod tests {
    use super::*;
    /// 시험 하나가 쓰는 임시 폴더 — 시험이 끝나면(실패해도) 지운다. 실제 사용자 폴더는 건드리지 않는다.
    struct TmpDir(PathBuf);

    impl TmpDir {
        fn join(&self, p: impl AsRef<Path>) -> PathBuf {
            self.0.join(p)
        }
    }

    impl Drop for TmpDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// 시험마다 새 임시 폴더(프로세스 번호·카운터로 이름이 겹치지 않는다).
    fn tmp(name: &str) -> TmpDir {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("ergo-app-colors-t-{}-{}-{name}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&d).unwrap();
        TmpDir(d)
    }

    fn hx(s: &str) -> Rgb {
        parse_hex(s).unwrap()
    }

    /// 시험 벡터 — 식을 한 채널씩 푼 값(독립 계산). 손계산 예, mid #ff5c8a: a 초록 = (92·50 + 255·50 + 50)/100 = 174(0xae), c 빨강 = (255·72 + 50)/100 = 184(0xb8),
    /// hi 초록 = (92·28 + 255·72 + 50)/100 = 209(0xd1), dk 빨강 = (255·45 + 50)/100 = 115(0x73), acc_hi 초록 = (174·65 + 92·35 + 50)/100 = 145(0x91).
    #[test]
    fn derive_matches_hand_computed_vectors() {
        // (mid, a, c, hi, dk, acc_hi, acc_lo)
        let cases = [
            ("#ff5c8a", "#ffaec5", "#b84263", "#ffd1de", "#73293e", "#ff91b0", "#d14b71"),
            ("#f2c230", "#f9e198", "#ae8c23", "#fbeec5", "#6d5716", "#f7d674", "#c69f28"),
            ("#5ad15a", "#ade8ad", "#419641", "#d1f2d1", "#295e29", "#90e090", "#4aab4a"),
            ("#808080", "#c0c0c0", "#5c5c5c", "#dbdbdb", "#3a3a3a", "#aaaaaa", "#696969"),
            ("#2f86ff", "#97c3ff", "#2260b8", "#c5ddff", "#153c73", "#73aeff", "#276dd1"), // 노트 기본 mid 에 식을 쓴 값(기본 화면은 이 식을 안 쓴다)
            ("#000000", "#808080", "#000000", "#b8b8b8", "#000000", "#535353", "#000000"),
            ("#ffffff", "#ffffff", "#b8b8b8", "#ffffff", "#737373", "#ffffff", "#d1d1d1"),
        ];
        for (mid, a, c, hi, dk, acc_hi, acc_lo) in cases {
            let got = derive(hx(mid));
            assert_eq!(got.b, hx(mid));
            assert_eq!([to_hex(got.a), to_hex(got.c), to_hex(got.hi), to_hex(got.dk), to_hex(got.acc_hi), to_hex(got.acc_lo)], [a, c, hi, dk, acc_hi, acc_lo].map(String::from), "{mid}");
        }
        // 반올림은 정수 `(x + 50)/100` — 딱 절반(50)은 올리고 49 는 내린다.
        assert_eq!(blend([1, 0, 0], 50, BLACK, 50)[0], 1);
        assert_eq!(blend([99, 0, 0], 50, BLACK, 50)[0], 50); // 49.5 → 50
        assert_eq!(blend([97, 0, 0], 50, BLACK, 50)[0], 49); // 48.5 → 49
        assert_eq!(blend([0, 0, 0], 50, BLACK, 50)[0], 0);
    }

    #[test]
    fn defaults_are_the_documents_original_five_and_pulled_values() {
        // loop-theme.md '입체 포인트 색' 표(노트·패드)·뷰어 plate.rs `ACC`·허브 theme.css·런처 크롬(theme.rs `chrome()`)의 값.
        let want = [
            ("note", "#59baff", "#2f86ff", "#3660eb"),
            ("pad", "#ffba52", "#ff8f2e", "#ef602d"),
            ("viewer", "#6adfba", "#1fbfa6", "#1394a4"),
            ("hub", "#c296ff", "#9b5cff", "#713fe6"),
            ("launcher", "#e0e3e8", "#a7b0bd", "#69717e"),
        ];
        for (app, hi, mid, lo) in want {
            let d = default_accent(app);
            assert_eq!((to_hex(d.acc_hi), to_hex(d.b), to_hex(d.acc_lo)), (hi.to_string(), mid.to_string(), lo.to_string()), "{app}");
            assert_eq!(default_mid(app), hx(mid));
        }
        // 모르는 앱은 크롬.
        assert_eq!(default_accent("calc"), default_accent("launcher"));
    }

    #[test]
    fn accent_for_uses_the_original_five_when_unset_or_equal_to_default() {
        for app in APPS {
            assert_eq!(accent_for(app, None), default_accent(app));
            assert_eq!(accent_for(app, Some(default_mid(app))), default_accent(app));
        }
        let other = accent_for("note", Some(hx("#ff5c8a")));
        assert_eq!(other, derive(hx("#ff5c8a")));
        assert_ne!(other, default_accent("note"));
    }

    #[test]
    fn default_colors_are_not_too_dark_and_black_is() {
        for app in APPS {
            assert!(!too_dark(default_mid(app)), "{app}");
        }
        assert!(too_dark([0, 0, 0]));
        assert!(too_dark(hx("#1a2590"))); // 노트의 그늘색 — 포인트로는 어둡다
        assert!(!too_dark(hx("#ff5c8a")) && !too_dark(hx("#f2c230")) && !too_dark(hx("#5ad15a")));
        // 경계: 밝기 89 는 어둡고 90 은 괜찮다(회색 한 값).
        assert!(too_dark([89, 89, 89]));
        assert!(!too_dark([90, 90, 90]));
    }

    #[test]
    fn hex_parse_and_print() {
        assert_eq!(parse_hex("#2f86ff"), Some([0x2f, 0x86, 0xff]));
        assert_eq!(parse_hex("#2F86FF"), Some([0x2f, 0x86, 0xff])); // 대문자도 받는다
        assert_eq!(parse_hex(" #2f86ff "), Some([0x2f, 0x86, 0xff]));
        for bad in ["", "#", "2f86ff", "#2f86f", "#2f86ffa", "#2f86gg", "#+f86ff", "#2f 86ff"] {
            assert_eq!(parse_hex(bad), None, "{bad:?}");
        }
        assert_eq!(to_hex([0x0a, 0xb0, 0xff]), "#0ab0ff");
    }

    #[test]
    fn write_then_read_round_trips_and_creates_the_folder() {
        let guard_roundtrip = tmp("roundtrip");
        let p = guard_roundtrip.join("새 폴더").join(FILE_NAME);
        assert_eq!(read_all_from(&p), [None; 5]);
        write_to(&p, "pad", Some(hx("#ff5c8a"))).unwrap();
        write_to(&p, "note", Some(hx("#F2C230"))).unwrap(); // 대문자로 와도 소문자로 쓴다
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\npad=#ff5c8a\nnote=#f2c230\n");
        assert_eq!(read_from(&p, "pad"), Some(hx("#ff5c8a")));
        assert_eq!(read_all_from(&p), [Some(hx("#f2c230")), Some(hx("#ff5c8a")), None, None, None]);
        write_to(&p, "pad", Some(hx("#5ad15a"))).unwrap(); // 같은 자리에서 값만 바뀐다
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\npad=#5ad15a\nnote=#f2c230\n");
        assert!(modified_of(&p).is_some());
        assert!(modified_of(&p.with_file_name("없음.txt")).is_none());
    }

    #[test]
    fn unknown_and_broken_lines_are_ignored_on_read_and_kept_on_write() {
        let guard_keep = tmp("keep");
        let p = guard_keep.join(FILE_NAME);
        let text = "# ergo app colors v1\n# 내 메모\n\nfuture=#123456\nnote=#zzzzzz\r\npad=#ff8f2e\nhub = #9B5CFF \nnot a line\nviewer=\n";
        std::fs::write(&p, text).unwrap();
        // 깨진 note·viewer 는 기본색(None), 공백 낀 대문자 hub 는 읽힌다.
        assert_eq!(read_all_from(&p), [None, Some(hx("#ff8f2e")), None, Some(hx("#9b5cff")), None]);
        write_to(&p, "launcher", Some(hx("#5ad15a"))).unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        for keep in ["# 내 메모", "future=#123456", "note=#zzzzzz", "hub = #9B5CFF ", "not a line", "viewer="] {
            assert!(after.lines().any(|l| l == keep), "{keep:?} 가 남아야 한다: {after:?}");
        }
        assert!(after.ends_with("launcher=#5ad15a\n"));
        // 깨진 값인 note 줄을 새 값으로 쓰면 그 줄 자리에서 바뀐다.
        write_to(&p, "note", Some(hx("#2f86ff"))).unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        assert!(after.contains("note=#2f86ff\n") && !after.contains("zzzzzz"), "{after:?}");
    }

    #[test]
    fn none_removes_only_that_apps_line_and_header_stays() {
        let guard_remove = tmp("remove");
        let p = guard_remove.join(FILE_NAME);
        write_to(&p, "note", Some(hx("#ff5c8a"))).unwrap();
        write_to(&p, "pad", Some(hx("#f2c230"))).unwrap();
        write_to(&p, "note", None).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\npad=#f2c230\n");
        write_to(&p, "pad", None).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\n");
        assert_eq!(read_all_from(&p), [None; 5]);
        // 없는 줄·없는 파일을 지우는 것은 아무 일도 아니다(파일을 만들지 않는다).
        let guard_remove2 = tmp("remove2");
        let q = guard_remove2.join(FILE_NAME);
        write_to(&q, "note", None).unwrap();
        assert!(!q.exists());
    }

    #[test]
    fn duplicate_lines_collapse_and_the_last_readable_one_wins_on_read() {
        let guard_dup = tmp("dup");
        let p = guard_dup.join(FILE_NAME);
        std::fs::write(&p, "# ergo app colors v1\nnote=#111111\nnote=#222222\npad=#ff8f2e\n").unwrap();
        assert_eq!(read_from(&p, "note"), Some([0x22, 0x22, 0x22]));
        write_to(&p, "note", Some(hx("#ff5c8a"))).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nnote=#ff5c8a\npad=#ff8f2e\n");
    }

    #[test]
    fn unchanged_write_does_not_touch_the_file_and_bad_input_is_refused() {
        let guard_noop = tmp("noop");
        let p = guard_noop.join(FILE_NAME);
        write_to(&p, "note", Some(hx("#ff5c8a"))).unwrap();
        let before = modified_of(&p);
        // 되돌려 놓은 옛 시각으로 맞춰 두면 다시 쓰기가 일어났는지 시각으로 알 수 있다.
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        write_to(&p, "note", Some(hx("#ff5c8a"))).unwrap();
        assert_eq!(modified_of(&p), Some(old));
        assert_ne!(before, Some(old));
        assert_eq!(write_to(&p, "calc", Some([1, 2, 3])).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        // UTF-8 이 아닌 파일은 덮어쓰지 않는다.
        let guard_binary = tmp("binary");
        let q = guard_binary.join(FILE_NAME);
        std::fs::write(&q, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        assert_eq!(write_to(&q, "note", Some([1, 2, 3])).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read(&q).unwrap(), [0xff, 0xfe, 0x00, 0x80]);
        // 임시 파일이 남지 않는다.
        let names: Vec<_> = std::fs::read_dir(p.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [std::ffi::OsString::from(FILE_NAME)]);
    }

    #[test]
    fn bom_and_crlf_files_are_read_and_rewritten_cleanly() {
        let guard_bom = tmp("bom");
        let p = guard_bom.join(FILE_NAME);
        std::fs::write(&p, "\u{feff}# ergo app colors v1\r\nnote=#2f86ff\r\n").unwrap();
        assert_eq!(read_from(&p, "note"), Some(hx("#2f86ff")));
        write_to(&p, "pad", Some(hx("#ff8f2e"))).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nnote=#2f86ff\npad=#ff8f2e\n");
    }

    #[test]
    fn default_path_follows_the_platform_folder_rules() {
        // 환경 값을 바꾸지 않고(시험은 병렬) 현재 값에서 낸 결과의 끝만 본다.
        if std::env::var_os(DIR_ENV).is_some_and(|v| !v.is_empty()) {
            return; // 바꾼 폴더를 쓰는 실행에서는 플랫폼 규칙을 볼 수 없다
        }
        if let Some(p) = default_path() {
            let tail: Vec<_> = p.components().rev().take(2).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            assert_eq!(tail, [FILE_NAME, if cfg!(windows) { "Ergo" } else { "ergo" }]);
        }
    }

    /// 합성 층 파일(2×2): 바탕 하나, 무게 다섯 장.
    fn synthetic(base: [u8; 16], weights: [[u8; 4]; 5]) -> Vec<u8> {
        let mut v = LAYER_MAGIC.to_vec();
        v.extend([1, 5, 2, 0]);
        v.extend(base);
        for w in weights {
            v.extend(w);
        }
        v
    }

    #[test]
    fn compose_icon_adds_weighted_inks_to_the_base() {
        // 픽셀 0: 바탕만. 1: a 만 255(색 그대로). 2: a·b 반반(127·128). 3: 가득 찬 합(자름).
        let base = [10, 20, 30, 255, 0, 0, 0, 255, 0, 0, 0, 128, 200, 200, 200, 255];
        let layers = synthetic(base, [[0, 255, 127, 255], [0, 0, 128, 255], [0, 0, 0, 255], [0, 0, 0, 0], [0, 0, 0, 0]]);
        let acc = Accent { a: [255, 0, 100], b: [0, 255, 100], c: [255, 255, 255], hi: [1, 2, 3], dk: [4, 5, 6], acc_hi: [0; 3], acc_lo: [0; 3] };
        let (n, px) = compose_icon(&layers, &acc).unwrap();
        assert_eq!(n, 2);
        assert_eq!(&px[0..4], [10, 20, 30, 255]);
        assert_eq!(&px[4..8], [255, 0, 100, 255]);
        // 픽셀 2: 알파는 바탕 그대로(128). 채널 = (0·255 + 127·a + 128·b + 127)/255.
        assert_eq!(&px[8..12], [((127 * 255 + 127) / 255) as u8, ((128 * 255 + 127) / 255) as u8, ((127 * 100 + 128 * 100 + 127) / 255) as u8, 128]);
        // 픽셀 3: 200·255 + 255·(a+b+c) 는 255 에서 자른다.
        assert_eq!(&px[12..16], [255, 255, 255, 255]);
        // 머리·길이가 틀리면 None.
        for bad in [&layers[..layers.len() - 1], &layers[..7], &b"XXXX\x01\x05\x02\x00"[..]] {
            assert!(compose_icon(bad, &acc).is_none());
        }
        let mut wrong_ver = layers.clone();
        wrong_ver[4] = 2;
        assert!(compose_icon(&wrong_ver, &acc).is_none());
        let mut zero = layers.clone();
        zero[6] = 0;
        assert!(compose_icon(&zero, &acc).is_none());
    }

    // ------------------------------------------------------------ v3: 앱별 테마 줄 (R0697)

    #[test]
    fn theme_reads_own_line_then_the_old_shared_line_then_dark() {
        let d = tmp("theme-read");
        let p = d.join(FILE_NAME);
        assert_eq!(read_theme_from(&p, "note"), Theme::Dark); // 파일 없음
        for (text, app, want) in [
            ("# ergo app colors v1\nnote=#ff5c8a\n", "note", Theme::Dark),
            ("note.theme=light\n", "note", Theme::Light),
            ("note.theme=light\n", "pad", Theme::Dark), // 남의 줄은 안 본다
            ("theme=light\n", "pad", Theme::Light), // 자기 줄이 없으면 옛 공용 줄
            ("theme=light\n", "launcher", Theme::Light),
            ("theme=light\npad.theme=dark\n", "pad", Theme::Dark), // 자기 줄(어둡게 명시)이 옛 공용 밝게를 이긴다
            ("pad.theme=dark\ntheme=light\n", "pad", Theme::Dark), // 줄 차례와 무관
            ("theme=dark\nhub.theme=light\n", "hub", Theme::Light),
            ("theme=light\nviewer.theme=sepia\n", "viewer", Theme::Dark), // 자기 줄의 모르는 값은 어둡게(v2 와 같은 규칙)
            ("note.theme=light\nnote.theme=dark\n", "note", Theme::Dark), // 마지막 줄이 이긴다
            ("note.theme=dark\nnote.theme=light\n", "note", Theme::Light),
            ("theme=light\ntheme=dark\n", "note", Theme::Dark),
            ("note.theme = LIGHT \r\n", "note", Theme::Light),
            ("\u{feff}# ergo app colors v1\nhub.theme=light\n", "hub", Theme::Light),
            ("future.theme=light\n", "note", Theme::Dark), // 모르는 앱의 테마 줄은 무시
            ("note.theme=light\n", "future", Theme::Dark), // 모르는 앱 이름으로 읽으면 공용 줄 → 어둡게
            ("Note.theme=light\n", "note", Theme::Dark), // 열쇠는 대소문자를 가린다(v2 와 같다)
        ] {
            std::fs::write(&p, text).unwrap();
            assert_eq!(read_theme_from(&p, app), want, "{app} {text:?}");
        }
        // 색 줄과 한 번에: 색 읽기는 테마 줄에 영향을 받지 않고, 줄 하나가 색·테마를 한꺼번에 읽힌다.
        std::fs::write(&p, "# ergo app colors v1\npad=#ff5c8a\ntheme=light\nhub.theme=dark\n").unwrap();
        let f = read_file_from(&p);
        assert_eq!(f.colors, [None, Some(hx("#ff5c8a")), None, None, None]);
        assert_eq!((f.shared_theme, f.themes), (Some(Theme::Light), [None, None, None, Some(Theme::Dark), None]));
        assert_eq!((f.theme_of("pad"), f.theme_of("hub")), (Theme::Light, Theme::Dark));
        assert_eq!(read_all_from(&p), f.colors);
    }

    #[test]
    fn theme_write_touches_only_the_own_line_and_writes_dark_explicitly() {
        let d = tmp("theme-write");
        let p = d.join("새 폴더").join(FILE_NAME);
        write_theme_to(&p, "hub", Theme::Dark).unwrap(); // 어둡게도 명시한다 — 없는 파일이면 머리 줄과 함께 만든다
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nhub.theme=dark\n");
        write_theme_to(&p, "hub", Theme::Light).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nhub.theme=light\n");
        write_to(&p, "pad", Some(hx("#ff5c8a"))).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nhub.theme=light\npad=#ff5c8a\n");
        assert_eq!((read_theme_from(&p, "hub"), read_from(&p, "pad")), (Theme::Light, Some(hx("#ff5c8a"))));
        // 한 앱의 테마를 바꿔도 다른 앱이 읽는 값은 안 바뀐다.
        assert_eq!(read_theme_from(&p, "note"), Theme::Dark);
        write_theme_to(&p, "note", Theme::Light).unwrap();
        write_theme_to(&p, "hub", Theme::Dark).unwrap();
        assert_eq!((read_theme_from(&p, "note"), read_theme_from(&p, "hub"), read_theme_from(&p, "pad")), (Theme::Light, Theme::Dark, Theme::Dark));
        // 옛 공용 줄·모르는 줄·다른 앱 줄·중복된 자기 줄: 공용 줄은 그대로(밝게여도 자기 어둡게가 이긴다), 자기 줄은 한 줄이 된다.
        std::fs::write(&p, "# ergo app colors v1\nfuture=#123456\ntheme=light\nnote=#2f86ff\npad.theme=light\nnote.theme=sepia\nnot a line\nnote.theme=light\n").unwrap();
        write_theme_to(&p, "note", Theme::Dark).unwrap();
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "# ergo app colors v1\nfuture=#123456\ntheme=light\nnote=#2f86ff\npad.theme=light\nnote.theme=dark\nnot a line\n"
        );
        assert_eq!((read_theme_from(&p, "note"), read_theme_from(&p, "pad"), read_theme_from(&p, "hub")), (Theme::Dark, Theme::Light, Theme::Light));
        // 같은 값을 또 쓰면 파일을 건드리지 않는다.
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap();
        write_theme_to(&p, "note", Theme::Dark).unwrap();
        assert_eq!(modified_of(&p), Some(old));
        // 색 줄을 지워도(None) 테마 줄은 남고, 색 줄을 써도 테마 줄은 그대로다.
        write_to(&p, "note", None).unwrap();
        write_to(&p, "note", Some(hx("#ff5c8a"))).unwrap();
        assert_eq!(read_theme_from(&p, "note"), Theme::Dark);
        assert!(std::fs::read_to_string(&p).unwrap().lines().any(|l| l == "theme=light"));
        // 모르는 앱 이름은 거절하고 파일을 건드리지 않는다.
        let before = std::fs::read_to_string(&p).unwrap();
        assert_eq!(write_theme_to(&p, "future", Theme::Light).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
    }

    #[test]
    fn an_old_copy_that_writes_colors_or_the_shared_line_keeps_and_never_breaks_the_app_theme_lines() {
        // v2 사본은 `note.theme` 같은 열쇠를 모르는 앱 이름 줄과 똑같이 모르는 줄로 본다 — 색 쓰기·공용 테마 쓰기가 그 줄을 지우지 않는다.
        // 아래는 v2 의 줄 바꾸기(`split_line` 의 열쇠가 같은 줄만 바꾼다)와 같은 길을 이 사본의 `write_to` 로 확인한다(실제 v2 소스로 한 시험은 커밋 메시지).
        let d = tmp("theme-v2-mix");
        let p = d.join(FILE_NAME);
        std::fs::write(&p, "# ergo app colors v1\ntheme=light\nhub.theme=dark\nnote.theme=light\n").unwrap();
        write_to(&p, "hub", Some(hx("#9b5cff"))).unwrap();
        write_to(&p, "hub", None).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\ntheme=light\nhub.theme=dark\nnote.theme=light\n");
        assert_eq!((read_theme_from(&p, "hub"), read_theme_from(&p, "note"), read_theme_from(&p, "pad")), (Theme::Dark, Theme::Light, Theme::Light));
    }

    // ------------------------------------------------------------ v2: 밝은 판 위 포인트

    /// WCAG 2.x 상대 휘도(f64, 시험 안에서만 — orca-ui `loop-theme.md` '밝게' 식).
    fn wcag_luminance(c: Rgb) -> f64 {
        let lin = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (la, lb) = (wcag_luminance(a), wcag_luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn ink_on_light_is_the_plain_half_mix_for_the_swatches() {
        // loop-theme.md '밝게' 표의 ink 값 — 견본 여덟은 식 그대로(더 짙게 만들지 않는다). 표의 런처 `#54585e`(파랑 189·50% = 94.5)·초록 견본 `#2d682d`(초록 209·50% = 104.5)는
        // 파이썬 `round`(짝수 쪽)로 94·104 로 쓴 것이고, 정수 식 `(x·50 + 50)/100` 은 95·105(`5f`·`69`)라 한 칸 다르다(지시서 식을 따른다).
        let want = ["#184380", "#804817", "#106053", "#4e2e80", "#54585f", "#802e45", "#796118", "#2d692d"];
        for (sw, w) in SWATCHES.iter().zip(want) {
            assert_eq!(to_hex(ink_on_light(*sw)), w, "{}", to_hex(*sw));
            assert_eq!(ink_on_light(*sw), blend(*sw, 50, BLACK, 50));
        }
        assert_eq!(ink_on_light([47, 134, 255]), [24, 67, 128]); // (x·50 + 50)/100: 47 → 24(23.5 올림)
        assert_eq!(ink_on_light([0, 0, 0]), [0, 0, 0]);
    }

    #[test]
    fn ink_on_light_reaches_4_5_to_1_on_the_dark_end_of_the_light_plate() {
        let mut colors: Vec<Rgb> = SWATCHES.to_vec();
        colors.extend(["#ffffff", "#e0e0e0", "#c8c8c9", "#f7f38a", "#ffff00", "#00ff00", "#00ffff"].map(hx));
        for mid in colors {
            let ink = ink_on_light(mid);
            let c = contrast(ink, LIGHT_PLATE_DARK_END);
            assert!(c >= 4.5, "{} → {} : {c:.3}", to_hex(mid), to_hex(ink));
        }
        // 촘촘한 격자(채널마다 15 간격, 18³ = 5832 색)에서도 모두 넘는다.
        for r in (0..=255u16).step_by(15) {
            for g in (0..=255u16).step_by(15) {
                for b in (0..=255u16).step_by(15) {
                    let mid = [r as u8, g as u8, b as u8];
                    let c = contrast(ink_on_light(mid), LIGHT_PLATE_DARK_END);
                    assert!(c >= 4.5, "{}: {c:.3}", to_hex(mid));
                }
            }
        }
        // 옅은 색은 줄어든다(흰색 → 같은 색상 비율로 짙은 회색).
        let white = ink_on_light([255, 255, 255]);
        assert!(white[0] < 128 && white[0] == white[1] && white[1] == white[2], "{white:?}");
    }

    #[test]
    fn integer_luminance_never_undershoots_the_exact_value_by_more_than_rounding() {
        for c in 0..=255u8 {
            let exact = wcag_luminance([c, c, c]);
            let got = luminance_ppm([c, c, c]) as f64 / 1e6;
            assert!(got >= exact - 2e-6, "{c}: {got} < {exact}");
            assert!(got - exact <= 0.002, "{c}: {got} vs {exact}");
        }
        // 상한 상수는 `#edeff3` 에서 나온 값보다 같거나 작다(조심스러운 쪽).
        let limit = (wcag_luminance(LIGHT_PLATE_DARK_END) + 0.05) / 4.5 - 0.05;
        assert!(INK_MAX_LUMINANCE_PPM as f64 / 1e6 <= limit && limit - INK_MAX_LUMINANCE_PPM as f64 / 1e6 < 0.0002, "{limit}");
    }

    #[test]
    fn swatches_and_the_too_dark_message_live_here_once() {
        assert_eq!(SWATCHES.len(), 8);
        let mids: Vec<Rgb> = APPS.iter().map(|a| default_mid(a)).collect();
        assert_eq!(&SWATCHES[..5], mids.as_slice()); // 앞 다섯은 기본 다섯 앱 mid(차례는 APPS)
        assert!(SWATCHES.iter().all(|c| !too_dark(*c)));
        assert_eq!(TOO_DARK_MSG, "더 밝은 색을 골라 주세요");
    }

    // ------------------------------------------------------------ v2: 결함 찾기 1회차 5·10·7

    #[test]
    fn concurrent_writes_in_one_process_never_fail() {
        // #5: 임시 파일 이름이 `<pid>.tmp` 하나이던 때는 두 실이 겹쳐 `NotFound` 로 실패했다. (프로세스 사이 잠금은 없어 마지막에 어느 줄이 남는지는 정하지 않는다 — 실패·깨짐만 본다.)
        let d = tmp("concurrent");
        let p = d.join(FILE_NAME);
        let errors: Vec<String> = std::thread::scope(|s| {
            let hs: Vec<_> = ["note", "pad", "hub"]
                .into_iter()
                .map(|app| {
                    let p = &p;
                    s.spawn(move || {
                        let mut errs = Vec::new();
                        for i in 0..300u32 {
                            let c = [(i % 200) as u8 + 50, 100, 150];
                            if let Err(e) = write_to(p, app, Some(c)) {
                                errs.push(format!("{app} {i}: {e}"));
                            }
                        }
                        errs
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        assert!(errors.is_empty(), "{} 건 실패, 처음 것: {:?}", errors.len(), errors.first());
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.starts_with(HEADER), "{text:?}");
        let names: Vec<_> = std::fs::read_dir(d.join("")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [std::ffi::OsString::from(FILE_NAME)], "임시 파일이 남았다");
    }

    #[test]
    fn a_stale_temp_file_with_the_same_name_is_not_overwritten() {
        let d = tmp("stale-tmp");
        let p = d.join(FILE_NAME);
        // 다음 카운터 이름의 옛 파일을 미리 깔아 두어도 `create_new` 가 비켜 가고 그 파일은 그대로다.
        let seq = {
            let probe = write_new_tmp(&p, "x").unwrap();
            std::fs::remove_file(&probe).unwrap();
            probe.file_name().unwrap().to_string_lossy().rsplit('.').nth(1).unwrap().parse::<u32>().unwrap()
        };
        let stale = d.join(format!("{FILE_NAME}.{}.{}.tmp", std::process::id(), seq + 1));
        std::fs::write(&stale, "옛 것").unwrap();
        write_to(&p, "note", Some(hx("#ff5c8a"))).unwrap();
        assert_eq!(std::fs::read_to_string(&stale).unwrap(), "옛 것");
        assert_eq!(read_from(&p, "note"), Some(hx("#ff5c8a")));
    }

    #[test]
    fn a_file_over_64_kb_reads_as_default_and_refuses_writes() {
        // #10
        let d = tmp("big");
        let p = d.join(FILE_NAME);
        let mut text = String::from("# ergo app colors v1\nnote=#ff5c8a\nnote.theme=light\ntheme=light\n");
        text.push_str(&"# 메모\n".repeat(MAX_FILE_BYTES as usize / 4));
        assert!(text.len() as u64 > MAX_FILE_BYTES);
        std::fs::write(&p, &text).unwrap();
        assert_eq!(read_file_from(&p), ColorFile::default());
        assert_eq!((read_from(&p, "note"), read_theme_from(&p, "note")), (None, Theme::Dark));
        assert_eq!(write_to(&p, "pad", Some([1, 2, 3])).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(write_theme_to(&p, "note", Theme::Dark).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "거절한 쓰기는 파일을 건드리지 않는다");
        // 딱 상한 크기는 읽힌다.
        let mut ok = String::from("# ergo app colors v1\nnote=#ff5c8a\n");
        ok.push_str(&"#".repeat(MAX_FILE_BYTES as usize - ok.len() - 1));
        ok.push('\n');
        assert_eq!(ok.len() as u64, MAX_FILE_BYTES);
        std::fs::write(&p, &ok).unwrap();
        assert_eq!(read_from(&p, "note"), Some(hx("#ff5c8a")));
    }

    #[test]
    fn the_test_temp_folder_is_removed_at_the_end() {
        // #7
        let kept;
        {
            let d = tmp("cleanup");
            std::fs::write(d.join("x"), "x").unwrap();
            kept = d.0.clone();
            assert!(kept.exists());
        }
        assert!(!kept.exists());
    }
}
