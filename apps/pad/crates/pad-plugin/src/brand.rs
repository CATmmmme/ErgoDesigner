//! 앱 대표색 바꾸기(R0660, 사용자 2026-11-23 "사용자가 앱 내외로 이 대표컬러들을 바꿀 수 있게 해줘(배경아이콘도 같이!)").
//! 약속 v3 = `app_colors`(orca-ui 공용 crate `ergo-common`(R0714), 옛 원본 ErgoLauncher `client/app_colors.rs`(런처 `a886d3c`)와 바이트가 같다 — 식·색 파일·앱별 테마 줄 `pad.theme`(R0697)·층 합치기·견본·거절 문구는 거기에만 있고 여기서 다시 쓰지 않는다, 설계도 '앱 대표색').
//! 색 값은 색 파일(`%APPDATA%\Ergo\app-colors.txt` 의 `pad=` 줄) 한 곳에만 둔다 — 런처·다른 창과 같이 읽어야 해서 localStorage 에 두지 않는다.
//! 화면(`web/appcolor.js`)은 명령 셋으로 받는다: `app_colors`(일곱 색·기본색 여부·다시 칠한 큰 도형 svg 글·테마·밝게 글자색 `ink`·견본) · `app_color_set`(hex 또는 null) · `app_theme_set`(\"dark\"|\"light\"). JS 는 식을 갖지 않는다.
//! 앱 밖: 창 아이콘(`Window::set_icon`)과 자기 트레이 아이콘(`TrayIcon::set_icon`)을 층 파일로 합친 RGBA 로 바꾼다. 기본색이면 원래 아이콘 그대로.
//! 경로를 받는 함수(`view_at`·`set_at`)가 본체이고 명령은 기본 경로를 얹은 얇은 겉이다 — 시험은 임시 폴더 경로를 넣는다.

// 창 아이콘·트레이 칠하기는 데스크톱 몫 — 모바일에선 층 파일 도우미가 안 쓰인다(R0748)
#![cfg_attr(mobile, allow(dead_code, unused_variables))]

use crate::app_colors::{self, Accent, ColorFile, Rgb, Theme};
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, sync::Mutex, time::SystemTime};
use crate::Options;
use tauri::{AppHandle, Emitter, Manager, image::Image};

/// 색 파일에서 이 앱의 줄 열쇠.
const APP: &str = "pad";
/// 앱 화면이 테마를 바꾸는 데 성공하면 앱 전체에 보내는 알림(`{ "app": "pad", "theme": "dark"|"light" }`). 이 플러그인을 탭으로 품은 호스트(ErgoDesigner)가 들어 다른 탭에도 같은 테마를 입힌다 —
/// 단독판은 듣는 이가 없어 달라지는 것이 없다. 노트·허브 플러그인의 같은 이름 상수와 글자가 같아야 한다(호스트 시험이 대조).
pub const THEME_SET_EVENT: &str = "ergo-theme-set";
/// 화면 큰 도형(`deep.css` 의 `--ghost-img`)의 svg 글 — 원래 색(acc-hi·mid·acc-lo, 띠는 mid)이 박혀 있다. 시험이 deep.css 와 같은 글인지 대조한다.
const GHOST_SVG: &str = include_str!("../icons/ghost.svg");
/// 창 아이콘(작업 표시줄)·트레이 아이콘용 층 파일(`app_colors.rs` 머리 주석의 꼴) — ErgoLauncher `assets/icons/layers/pad-<크기>.bin` 사본.
const WINDOW_LAYERS: &[u8] = include_bytes!("../icons/layers/pad-64.bin");
#[cfg(any(feature = "tray", test))]
const TRAY_LAYERS: &[u8] = include_bytes!("../icons/layers/pad-32.bin");
/// 견본 여덟의 화면 이름(색은 `app_colors::SWATCHES` 순서 그대로 — 런처 설정 판과 같은 순서). 색 목록은 여기에 다시 적지 않는다.
const SWATCH_NAMES: [&str; 8] = ["파랑", "주황", "청록", "보라", "은회색", "분홍", "노랑", "초록"];
/// 큰 도형 svg 의 불투명도 글: 어둡게(`deep.css` 의 값, `icons/ghost.svg` 에 박힘) → 밝게 .18(orca-ui `deep.light` `ghost-opacity`, `theme-light.css` 의 `--ghost-img` 와 같다 — 시험이 대조).
const GHOST_OPACITY_DARK: &str = "opacity='.24'";
const GHOST_OPACITY_LIGHT: &str = "opacity='.18'";
/// 큰 도형 svg 안의 원래 세 색(고리 위·가운데(띠도 같다)·아래) = `default_accent("pad")` 의 acc_hi·b·acc_lo — 기본색 표(`app_colors.rs`)가 한 곳이라 여기에 hex 를 따로 적지 않는다.
fn ghost_defaults() -> [String; 3] {
    let d = app_colors::default_accent(APP);
    [hex(d.acc_hi), hex(d.b), hex(d.acc_lo)]
}

/// 색 파일을 마지막으로 읽었을 때의 고친 시각 — 창이 초점을 받을 때 바뀌었는지만 본다(매번 읽지 않는다).
#[derive(Default)]
pub struct Stamp(Mutex<Option<SystemTime>>);

/// 색 파일 기본 자리를 쓰는 곳은 여기 한 곳이다(시험은 경로를 직접 넣는다).
fn path() -> Option<PathBuf> {
    app_colors::default_path()
}

fn hex(c: Rgb) -> String {
    app_colors::to_hex(c)
}

/// 기본색(줄이 없거나 기본 mid 와 같다)인가.
fn is_default(mid: Option<Rgb>) -> bool {
    mid.is_none_or(|m| m == app_colors::default_mid(APP))
}

/// 큰 도형 svg: 원래 세 색을 새 색으로 한 번에 바꾸고(차례로 바꾸면 새 색이 다른 원래 색과 같을 때 겹쳐 바뀐다), 밝게면 불투명도를 .18 로 한다. 기본색·어둡게면 원래 글 그대로.
fn ghost_svg(accent: &Accent, default: bool, theme: Theme) -> String {
    let svg = ghost_recolored(accent, default);
    if theme == Theme::Light { svg.replacen(GHOST_OPACITY_DARK, GHOST_OPACITY_LIGHT, 1) } else { svg }
}

fn ghost_recolored(accent: &Accent, default: bool) -> String {
    if default {
        return GHOST_SVG.to_owned();
    }
    let new = [hex(accent.acc_hi), hex(accent.b), hex(accent.acc_lo)];
    let old = ghost_defaults();
    let mut out = String::with_capacity(GHOST_SVG.len());
    let mut rest = GHOST_SVG;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        match old.iter().position(|d| tail.starts_with(d.as_str())) {
            Some(k) => {
                out.push_str(&new[k]);
                rest = &tail[7..];
            }
            None => {
                out.push('#');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn theme_name(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
}

/// 화면이 받는 값: 일곱 색(hex 글자)·기본색 여부·다시 칠한 큰 도형 svg 글·테마·밝게일 때 판 위 글자·선 색(`ink` = `ink_on_light(mid)`)·견본(이름과 hex).
fn view_of(file: &ColorFile) -> Value {
    let mid = app_colors::app_index(APP).and_then(|i| file.colors[i]);
    let accent = app_colors::accent_for(APP, mid);
    let default = is_default(mid);
    let swatches: Vec<Value> = app_colors::SWATCHES.iter().zip(SWATCH_NAMES).map(|(c, name)| json!({ "name": name, "hex": hex(*c) })).collect();
    json!({
        "a": hex(accent.a), "b": hex(accent.b), "c": hex(accent.c), "hi": hex(accent.hi), "dk": hex(accent.dk),
        "acc_hi": hex(accent.acc_hi), "acc_lo": hex(accent.acc_lo),
        "default": default,
        "svg": ghost_svg(&accent, default, file.theme_of(APP)),
        "theme": theme_name(file.theme_of(APP)),
        "ink": hex(app_colors::ink_on_light(accent.b)),
        "swatches": swatches,
    })
}

/// 시작 번쩍임 막기(1회차 W4): 창은 처음부터 보이고 `app_colors` 답(화면 쪽 `appcolor.js` 가 받는다)이 올 때까지 정적 틀이 어둡게로 그려져, 밝게를 고른 사용자는 켤 때마다 어두운 화면이 잠깐 보였다.
/// 그래서 창을 띄우기 전에 색 파일을 한 번 읽어(`read_file_from`) 밝게일 때만 문서가 그려지기 전에 테마 속성 하나를 붙이는 글을 앱 초기화 스크립트(`append_invoke_initialization_script`)에 싣는다.
/// 글에는 색 식·값 표가 없다 — 테마 이름 `light` 와 속성 이름만. 뒤이어 오는 `app_colors` 답(`appcolor.js` 의 `theme()`)이 그대로 덮는다(어둡게면 속성을 뗀다).
/// tauri 2.12.5: 이 스크립트는 `manager/webview.rs` 가 창마다 main-frame 스크립트로 싣는데, wry 는 윈도에서 하위 프레임에도 돌리고(`for_main_frame_only` 는 윈도에서 무시) HTML 을 읽기 전에 돌아 `documentElement` 가 아직 없을 수 있다.
/// 그래서 글이 스스로 ① 최상위 문서가 아니면(nodeflow iframe) ② `print.html`(인쇄 창)이면 아무것도 안 하고 ③ `<html>` 이 생기는 즉시 붙인다(MutationObserver). 인쇄 결과는 테마와 무관해야 한다.
/// 시험(`browser_smoke.mjs` T14·`print_smoke.mjs`)이 이 상수의 글을 그대로 뽑아 돌린다 — 줄 바꿈 없이 한 줄로 둔다.
const EARLY_THEME_LIGHT: &str = r#";(()=>{if(top!==self||location.pathname.endsWith("/print.html"))return;const s=()=>{const r=document.documentElement;if(r)r.setAttribute("data-theme","light");return!!r};if(!s())new MutationObserver((_,o)=>{if(s())o.disconnect()}).observe(document,{childList:true})})();"#;

/// 읽은 색 파일에서 시작 스크립트 글을 만든다: 밝게면 위 글, 어둡게(줄 없음·`pad.theme=dark`·모르는 값 포함)면 빈 글(아무것도 안 붙인다).
fn early_theme_script_of(file: &ColorFile) -> &'static str {
    if file.theme_of(APP) == Theme::Light { EARLY_THEME_LIGHT } else { "" }
}

/// `main()` 에서 창을 만들기 전에 한 번: 색 파일 기본 자리를 읽어 시작 스크립트 글을 돌려준다(자리를 모르거나 파일이 없으면 빈 글).
pub fn early_theme_script() -> &'static str {
    early_theme_script_of(&current_file())
}

/// 색 파일을 한 번 읽는다(색과 테마 같이). 기본 자리를 모르면 기본값(색 없음·어둡게).
fn current_file() -> ColorFile {
    path().map_or_else(ColorFile::default, |p| app_colors::read_file_from(&p))
}

fn view_at(file: &Path) -> Value {
    view_of(&app_colors::read_file_from(file))
}

/// 고른 색을 색 파일의 이 앱 줄에 쓰고(`None` 이면 줄을 지운다 = 기본값) 새 값을 돌려준다. 깨진 글·너무 어두운 색은 저장하지 않고 오류 글을 돌려준다.
fn set_at(file: &Path, pick: Option<&str>) -> Result<Value, String> {
    let color = match pick {
        None => None,
        Some(text) => {
            let c = app_colors::parse_hex(text).ok_or("색은 #rrggbb 꼴로 골라 주세요")?;
            if app_colors::too_dark(c) {
                return Err(app_colors::TOO_DARK_MSG.into());
            }
            Some(c)
        }
    };
    app_colors::write_to(file, APP, color).map_err(|e| format!("색 파일을 쓰지 못했습니다: {e}"))?;
    Ok(view_at(file))
}

/// 테마("dark"·"light")를 색 파일의 이 앱 테마 줄 `pad.theme` 에 쓰고(어둡게도 줄로 명시한다 — R0697) 새 값을 돌려준다. 모르는 값·쓰기 실패는 오류 글(파일은 그대로).
fn set_theme_at(file: &Path, name: &str) -> Result<Value, String> {
    let theme = match name {
        "dark" => Theme::Dark,
        "light" => Theme::Light,
        _ => return Err("테마는 어둡게·밝게 중에서 골라 주세요".into()),
    };
    app_colors::write_theme_to(file, APP, theme).map_err(|e| format!("색 파일을 쓰지 못했습니다: {e}"))?;
    Ok(view_at(file))
}

/// 층 파일 → 아이콘. 기본색이면 None(원래 아이콘을 그대로 쓴다).
fn icon_for(layers: &[u8], mid: Option<Rgb>) -> Option<Image<'static>> {
    if is_default(mid) {
        return None;
    }
    let (n, rgba) = app_colors::compose_icon(layers, &app_colors::accent_for(APP, mid))?;
    Some(Image::new_owned(rgba, n, n))
}

fn mid_of(file: &ColorFile) -> Option<Rgb> {
    app_colors::app_index(APP).and_then(|i| file.colors[i])
}

/// 창 기본(빌드에 박힌) 아이콘.
fn original_icon(app: &AppHandle) -> Option<Image<'static>> {
    app.default_window_icon().cloned().map(Image::to_owned)
}

/// 자기 트레이 아이콘을 만들 때 쓸 그림: 색이 바뀌어 있으면 층으로 합친 것, 아니면 원래(창 기본) 아이콘. 트레이가 있는 호스트(단독판, 기능 `tray`)만.
#[cfg(feature = "tray")]
pub fn tray_icon(app: &AppHandle) -> Option<Image<'static>> {
    icon_for(TRAY_LAYERS, mid_of(&current_file())).or_else(|| original_icon(app))
}

/// 이 색(`mid`)대로 창 아이콘과(떠 있으면) 트레이 아이콘을 바꾼다. 기본색이면 원래 아이콘으로 되돌린다. 색 파일은 부르는 쪽이 한 번 읽어 넘긴다.
fn apply_icons(app: &AppHandle, mid: Option<Rgb>) {
    // 앱 아이콘이 패드 것이 아닌 호스트(ErgoDesigner 껍데기)는 창 아이콘을 바꾸지 않는다 — 색 파일과 테마 알림(`app-colors-changed`)만 쓴다.
    if app.try_state::<Options>().is_some_and(|o| !o.own_icons) {
        return;
    }
    #[cfg(desktop)] // 창 아이콘은 모바일에 없다
    if let Some(window) = app.get_webview_window("main")
        && let Some(icon) = icon_for(WINDOW_LAYERS, mid).or_else(|| original_icon(app))
    {
        let _ = window.set_icon(icon);
    }
    #[cfg(feature = "tray")]
    if let Some(tray) = app.tray_by_id("main")
        && let Some(icon) = icon_for(TRAY_LAYERS, mid).or_else(|| original_icon(app))
    {
        let _ = tray.set_icon(Some(icon));
    }
}

/// 자기 트레이 아이콘만 지금 색 파일 색으로 다시 칠한다(R0660 W3). 런처가 트레이 주인인 동안 숨겨 둔 아이콘은 색이 바뀌어도 옛 그림이라, 다시 보일 때 부른다.
#[cfg(feature = "tray")]
pub fn refresh_tray(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id("main")
        && let Some(icon) = tray_icon(app)
    {
        let _ = tray.set_icon(Some(icon));
    }
}

fn remember(app: &AppHandle) {
    if let Some(stamp) = app.try_state::<Stamp>()
        && let Ok(mut stamp) = stamp.0.lock()
    {
        *stamp = path().and_then(|p| app_colors::modified_of(&p));
    }
}

/// setup 에서 한 번: 읽은 시각을 기억하고, 색이 바뀌어 있으면 창 아이콘을 바꾼다(기본색이면 아이콘을 건드리지 않는다).
pub fn start(app: &AppHandle) {
    app.manage(Stamp::default());
    remember(app);
    let mid = mid_of(&current_file());
    if !is_default(mid) {
        apply_icons(app, mid);
    }
}

/// 창이 초점을 받을 때(숨었던 창이 다시 보일 때도 초점을 받는다): 색 파일의 고친 시각이 바뀌었으면 색과 테마를 한 번에 다시 읽어 아이콘을 바꾸고 화면에 알린다(`app-colors-changed`). 안 바뀌었으면 파일을 읽지 않는다.
pub fn on_focus(app: &AppHandle) {
    let Some(stamp) = app.try_state::<Stamp>() else { return }; // setup 이 끝나기 전 초점
    let now = path().and_then(|p| app_colors::modified_of(&p));
    let changed = stamp.0.lock().is_ok_and(|mut last| std::mem::replace(&mut *last, now) != now);
    if changed {
        let file = current_file();
        apply_icons(app, mid_of(&file));
        let _ = app.emit("app-colors-changed", view_of(&file));
    }
}

/// 색 파일에 쓰지 못할 때(읽기 전용 폴더 등)에도 화면이 호스트와 갈라지지 않게: 파일은 그대로 두고 이 앱의 테마만 `theme` 로 바꾼 값을 화면에 알린다(`app-colors-changed`). 호스트(ErgoDesigner)가 부른다.
pub fn announce_theme(app: &AppHandle, theme: Theme) {
    let mut file = current_file();
    if let Some(i) = app_colors::app_index(APP) {
        file.themes[i] = Some(theme);
    }
    let _ = app.emit("app-colors-changed", view_of(&file));
}

#[tauri::command]
pub fn app_colors() -> Value {
    view_of(&current_file())
}

#[tauri::command(async)] // 창·트레이 아이콘을 바꾼다 — 윈도에서 동기 명령(메인 스레드)이 창을 만지면 창 사건과 플러그인 저장소 잠금이 엇갈릴 수 있다(R0748, 창 만지는 명령은 (async))
pub fn app_color_set(app: AppHandle, hex: Option<String>) -> Result<Value, String> {
    let file = path().ok_or("색 파일 자리를 알 수 없습니다")?;
    let value = set_at(&file, hex.as_deref())?;
    remember(&app);
    apply_icons(&app, mid_of(&app_colors::read_file_from(&file)));
    Ok(value)
}

#[tauri::command]
pub fn app_theme_set(app: AppHandle, theme: String) -> Result<Value, String> {
    let file = path().ok_or("색 파일 자리를 알 수 없습니다")?;
    let value = set_theme_at(&file, &theme)?;
    remember(&app); // 우리가 쓴 고친 시각을 기억해, 다음 초점에서 자기 쓰기를 바깥 변경으로 다시 읽지 않는다
    let _ = app.emit(THEME_SET_EVENT, json!({ "app": APP, "theme": theme })); // set_theme_at 이 통과시킨 "dark"|"light" 뿐
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// 시험마다 새 임시 폴더의 색 파일 경로(실제 사용자 폴더는 건드리지 않는다). 값이 버려질 때 폴더째 지운다(R0660 W5 — 시험이 /tmp 에 폴더를 남기지 않게).
    struct Scratch {
        dir: PathBuf,
        file: PathBuf,
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl std::ops::Deref for Scratch {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.file
        }
    }

    impl AsRef<Path> for Scratch {
        fn as_ref(&self) -> &Path {
            &self.file
        }
    }

    fn file() -> Scratch {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("pad-brand-t-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(app_colors::FILE_NAME);
        Scratch { dir, file }
    }

    fn text(v: &Value, k: &str) -> String {
        v[k].as_str().unwrap().to_owned()
    }

    #[test]
    fn early_theme_script_is_only_for_light_and_carries_no_colors() {
        let f = file();
        assert_eq!(early_theme_script_of(&app_colors::read_file_from(&f)), "", "파일 없음 = 어둡게");
        for (body, light) in [
            ("# ergo app colors v1\npad=#ff5c8a\n", false),
            ("theme=dark\n", false),
            ("theme=sepia\n", false), // 모르는 값은 어둡게
            ("theme=\n", false),
            ("theme=light\ntheme=dark\n", false), // 마지막 줄이 이긴다
            ("theme=light\n", true), // 자기 줄이 없으면 옛 공용 줄(R0697)
            ("pad.theme=light\n", true),
            ("pad.theme=sepia\ntheme=light\n", false),
            ("hub.theme=light\n", false), // 남의 줄은 안 본다
            ("# ergo app colors v1\npad=#ff5c8a\npad.theme = LIGHT \r\n", true),
        ] {
            std::fs::write(&f, body).unwrap();
            let script = early_theme_script_of(&app_colors::read_file_from(&f));
            assert_eq!(!script.is_empty(), light, "{body:?}");
            if light {
                assert_eq!(script, EARLY_THEME_LIGHT);
            }
        }
        // 글: 한 줄·속성 이름과 테마 이름만(색 식·값 표 없음)·최상위 문서와 인쇄 창 가드·<html> 이 생기는 즉시
        let s = EARLY_THEME_LIGHT;
        assert!(!s.contains('\n') && s.starts_with(';'), "앞 스크립트(trust.js)와 이어 붙어도 안전한 한 줄");
        assert!(s.contains(&format!("\"data-theme\",\"{}\"", theme_name(Theme::Light))), "{s}");
        assert!(!s.contains('#') && !s.contains("rgb") && !s.contains("--acc"), "색은 없다");
        assert!(s.contains("top!==self") && s.contains("/print.html") && s.contains("MutationObserver"), "{s}");
    }

    #[test]
    fn no_file_gives_the_default_colors_and_the_original_svg() {
        let v = view_at(&file());
        assert_eq!(v["default"], true);
        for (k, want) in [("a", "#ffd166"), ("b", "#ff8f2e"), ("c", "#e7462c"), ("hi", "#ffe19c"), ("dk", "#9c2a12"), ("acc_hi", "#ffba52"), ("acc_lo", "#ef602d")] {
            assert_eq!(text(&v, k), want, "{k}");
        }
        assert_eq!(text(&v, "svg"), GHOST_SVG);
    }

    #[test]
    fn a_picked_color_is_written_to_this_apps_line_only_and_recolors_the_svg() {
        let f = file();
        std::fs::write(&f, "# ergo app colors v1\nnote=#2f86ff\nfuture=#123456\n").unwrap();
        let v = set_at(&f, Some("#FF5C8A")).unwrap();
        assert_eq!(v["default"], false);
        // 시험 벡터(ErgoLauncher docs/앱-색.md): mid #ff5c8a → acc_hi #ff91b0, acc_lo #d14b71.
        assert_eq!((text(&v, "b"), text(&v, "acc_hi"), text(&v, "acc_lo")), ("#ff5c8a".into(), "#ff91b0".into(), "#d14b71".into()));
        let svg = text(&v, "svg");
        assert!(svg.contains("stop-color='#ff91b0'") && svg.contains("stop-color='#ff5c8a'") && svg.contains("stop-color='#d14b71'") && svg.contains("fill='#ff5c8a'"), "{svg}");
        assert!(!svg.contains("#ffba52") && !svg.contains("#ef602d") && !svg.contains("#ff8f2e"), "원래 색이 남지 않는다");
        assert!(svg.contains("stroke='url(#r)'"), "url(#r) 는 색이 아니라서 그대로");
        let written = std::fs::read_to_string(&f).unwrap();
        assert!(written.contains("pad=#ff5c8a\n") && written.contains("note=#2f86ff\n") && written.contains("future=#123456\n"), "{written}");
        assert_eq!(app_colors::read_from(&f, "pad"), Some([0xff, 0x5c, 0x8a]));
        assert_eq!(app_colors::read_from(&f, "note"), Some([0x2f, 0x86, 0xff]));
    }

    #[test]
    fn recoloring_swaps_the_three_colors_at_once_even_when_the_new_color_is_another_old_one() {
        // 새 mid 가 원래 acc_hi(#ffba52)라 차례로 바꾸면 고리 위·가운데가 겹쳐 버린다.
        let a = ghost_svg(&app_colors::derive([0xff, 0xba, 0x52]), false, Theme::Dark);
        assert!(a.contains("offset='.5' stop-color='#ffba52'"), "가운데는 새 mid");
        assert!(a.contains("fill='#ffba52'"), "띠는 새 mid");
        assert!(!a.contains("#ef602d") && !a.contains("#ff8f2e"));
    }

    #[test]
    fn too_dark_or_broken_colors_are_refused_and_nothing_is_written() {
        let f = file();
        assert_eq!(set_at(&f, Some("#101010")).unwrap_err(), app_colors::TOO_DARK_MSG);
        assert_eq!(set_at(&f, Some("#000000")).unwrap_err(), app_colors::TOO_DARK_MSG);
        assert!(set_at(&f, Some("red")).unwrap_err().contains("#rrggbb"));
        assert!(set_at(&f, Some("#12345")).is_err());
        assert!(!f.exists(), "거절하면 파일을 만들지 않는다");
    }

    #[test]
    fn default_value_removes_the_line_and_goes_back_to_the_original() {
        let f = file();
        set_at(&f, Some("#1fbfa6")).unwrap();
        assert_eq!(app_colors::read_from(&f, "pad"), Some([0x1f, 0xbf, 0xa6]));
        let v = set_at(&f, None).unwrap();
        assert_eq!(v["default"], true);
        assert_eq!(text(&v, "svg"), GHOST_SVG);
        assert_eq!(app_colors::read_from(&f, "pad"), None);
        assert!(!std::fs::read_to_string(&f).unwrap().contains("pad="));
    }

    #[test]
    fn picking_the_default_mid_is_still_the_default_look() {
        let f = file();
        let v = set_at(&f, Some("#ff8f2e")).unwrap();
        assert_eq!(v["default"], true);
        assert_eq!(text(&v, "svg"), GHOST_SVG);
        assert_eq!(text(&v, "acc_hi"), "#ffba52");
    }

    #[test]
    fn icons_follow_the_color_and_the_default_keeps_the_original_icon() {
        assert!(icon_for(WINDOW_LAYERS, None).is_none() && icon_for(TRAY_LAYERS, Some([0xff, 0x8f, 0x2e])).is_none(), "기본색이면 원래 아이콘");
        let teal = icon_for(WINDOW_LAYERS, Some([0x1f, 0xbf, 0xa6])).unwrap();
        let pink = icon_for(WINDOW_LAYERS, Some([0xff, 0x5c, 0x8a])).unwrap();
        assert_eq!((teal.width(), teal.height(), teal.rgba().len()), (64, 64, 64 * 64 * 4));
        assert_ne!(teal.rgba(), pink.rgba());
        let tray = icon_for(TRAY_LAYERS, Some([0x1f, 0xbf, 0xa6])).unwrap();
        assert_eq!((tray.width(), tray.height()), (32, 32));
        // 귀(모서리)는 투명한 채로 남는다 — 알파는 바탕 그대로.
        assert_eq!(teal.rgba()[3], 0);
    }

    #[test]
    fn the_svgs_original_three_colors_are_the_default_accent_and_the_scratch_dir_goes_away() {
        // W9: 기본 세 색은 default_accent("pad") 에서 온다 — svg 파일이 그 세 색을 그대로 지니고 있어야 다시 칠하기가 맞는다.
        let d = app_colors::default_accent(APP);
        for c in [d.acc_hi, d.b, d.acc_lo] {
            assert!(GHOST_SVG.contains(&hex(c)), "{}", hex(c));
        }
        assert_eq!(ghost_defaults(), [hex(d.acc_hi), hex(d.b), hex(d.acc_lo)]);
        // W5: 시험 임시 폴더는 값이 버려지면 사라진다.
        let dir = {
            let f = file();
            let dir = f.parent().unwrap().to_owned();
            assert!(dir.exists());
            dir
        };
        assert!(!dir.exists(), "임시 폴더가 남았다: {}", dir.display());
    }

    #[test]
    fn ghost_svg_file_matches_the_css_data_uri_in_deep_css() {
        // deep.css 의 --ghost-img 는 같은 글을 퍼센트 부호로 박은 것이다 — 한쪽만 고치면 여기서 걸린다.
        let css = include_str!("../../pad-app/web/deep.css");
        let line = css.lines().find(|l| l.trim_start().starts_with("--ghost-img:")).unwrap();
        let start = line.find("data:image/svg+xml,").unwrap() + "data:image/svg+xml,".len();
        let end = start + line[start..].find('"').unwrap();
        let decoded = line[start..end].replace("%3C", "<").replace("%3E", ">").replace("%23", "#");
        assert_eq!(decoded, GHOST_SVG);
    }

    #[test]
    fn the_light_theme_ghost_is_the_same_svg_at_opacity_018() {
        // 밝게(R0662): theme-light.css 의 --ghost-img 는 어둡게 도형과 불투명도(.24 → .18)만 다르다.
        let css = include_str!("../../pad-app/web/theme-light.css");
        let line = css.lines().find(|l| l.trim_start().starts_with("--ghost-img:")).unwrap();
        let start = line.find("data:image/svg+xml,").unwrap() + "data:image/svg+xml,".len();
        let end = start + line[start..].find('"').unwrap();
        let decoded = line[start..end].replace("%3C", "<").replace("%3E", ">").replace("%23", "#");
        assert!(GHOST_SVG.contains("opacity='.24'"));
        assert_eq!(decoded, GHOST_SVG.replacen("opacity='.24'", "opacity='.18'", 1));
    }

    #[test]
    fn the_answer_has_theme_ink_and_swatches_and_the_default_ink_is_the_light_tables_value() {
        let v = view_at(&file());
        assert_eq!(v["theme"], "dark", "파일이 없으면 어둡게");
        // 첫 마디 값 표(theme-light.css)의 --acc-ink 는 패드 기본색 mid × 0.5 — 약속의 ink_on_light 가 같은 값을 내야 한다.
        let css = include_str!("../../pad-app/web/theme-light.css");
        let line = css.lines().find(|l| l.trim_start().starts_with("--acc-ink:")).unwrap();
        let table = line.trim_start().trim_start_matches("--acc-ink:").trim().trim_end_matches(';').to_owned();
        assert_eq!(text(&v, "ink"), table);
        assert_eq!(text(&v, "ink"), "#804817");
        let sw = v["swatches"].as_array().unwrap();
        assert_eq!(sw.len(), app_colors::SWATCHES.len());
        for (i, c) in app_colors::SWATCHES.iter().enumerate() {
            assert_eq!(sw[i]["hex"], hex(*c), "견본 {i} 은 약속의 SWATCHES 그대로");
            assert!(!sw[i]["name"].as_str().unwrap().is_empty());
        }
        // 대표색을 고르면 ink 는 그 mid 의 식 값(약속 ink_on_light)을 따른다.
        let f = file();
        let p = set_at(&f, Some("#ff5c8a")).unwrap();
        assert_eq!(text(&p, "ink"), hex(app_colors::ink_on_light([0xff, 0x5c, 0x8a])));
        assert_eq!(text(&p, "ink"), "#802e45", "화면 시험(browser_smoke.mjs·appcolor.test.js)이 분홍 대표색의 ink 로 박아 둔 값");
        assert_ne!(text(&p, "ink"), table);
    }

    #[test]
    fn the_theme_line_is_written_and_read_in_a_temp_file_and_keeps_the_colors() {
        let f = file();
        std::fs::write(&f, "# ergo app colors v1\nnote=#2f86ff\n").unwrap();
        set_at(&f, Some("#ff5c8a")).unwrap();
        let v = set_theme_at(&f, "light").unwrap();
        assert_eq!(v["theme"], "light");
        assert_eq!(app_colors::read_theme_from(&f, APP), Theme::Light);
        assert_eq!(text(&v, "b"), "#ff5c8a", "테마를 써도 이 앱 색은 그대로");
        let written = std::fs::read_to_string(&f).unwrap();
        assert!(written.contains("note=#2f86ff\n") && written.contains("pad=#ff5c8a\n"), "{written}");
        // 다시 어둡게 — 응답과 파일이 같이 돌아온다.
        assert_eq!(set_theme_at(&f, "dark").unwrap()["theme"], "dark");
        assert_eq!(app_colors::read_theme_from(&f, APP), Theme::Dark);
        assert_eq!(view_at(&f)["theme"], "dark");
    }

    /// R0697(사용자 2026-11-25 "에르고허브를 밝게 했더니 노트도 밝아졌네"): 패드의 테마는 자기 줄 `pad.theme=` 이다 — 읽기는 자기 줄 → 옛 공용 `theme=` → 어둡게,
    /// 쓰기는 자기 줄만(어둡게도 명시), 남의 줄·옛 공용 줄은 그대로. 켜진 패드는 색 파일을 다시 읽는 길(`view_at`·`modified`)로 런처가 쓴 줄을 따라간다.
    #[test]
    fn the_pads_theme_is_its_own_line_and_other_apps_lines_do_not_move_it() {
        let f = file();
        let read = |body: &str| {
            std::fs::write(&f, format!("# ergo app colors v1\n{body}")).unwrap();
            (view_at(&f)["theme"].as_str().unwrap().to_owned(), early_theme_script_of(&app_colors::read_file_from(&f)).is_empty())
        };
        assert_eq!(read("theme=light\n"), ("light".into(), false), "옛 공용 줄만이면 지금 쓰던 값이 이어진다");
        assert_eq!(read("theme=light\npad.theme=dark\n"), ("dark".into(), true), "자기 줄(어둡게)이 옛 공용 밝게를 이긴다");
        assert_eq!(read("pad.theme=dark\ntheme=light\n"), ("dark".into(), true));
        assert_eq!(read("pad.theme=light\n"), ("light".into(), false), "런처가 쓴 패드 줄을 따라간다");
        assert_eq!(read("note.theme=light\nhub.theme=light\nviewer.theme=light\nlauncher.theme=light\n"), ("dark".into(), true), "남의 줄은 안 본다");
        // 쓰기: 자기 줄만, 어둡게도 명시
        std::fs::write(&f, "# ergo app colors v1\ntheme=dark\nnote.theme=light\n").unwrap();
        assert_eq!(set_theme_at(&f, "light").unwrap()["theme"], "light");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "# ergo app colors v1\ntheme=dark\nnote.theme=light\npad.theme=light\n");
        std::fs::write(&f, "# ergo app colors v1\ntheme=light\nhub.theme=light\n").unwrap();
        assert_eq!(set_theme_at(&f, "dark").unwrap()["theme"], "dark", "옛 공용 줄이 밝게여도 패드 자기 줄이 이긴다");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "# ergo app colors v1\ntheme=light\nhub.theme=light\npad.theme=dark\n");
    }

    #[test]
    fn an_unknown_theme_is_refused_and_a_failed_write_is_an_error_string() {
        let f = file();
        assert!(set_theme_at(&f, "sepia").is_err() && set_theme_at(&f, "").is_err() && set_theme_at(&f, "Light").is_err());
        assert!(!f.exists(), "거절하면 파일을 만들지 않는다");
        // 쓰기 실패: 색 파일 자리가 폴더면 쓸 수 없다.
        let bad = f.parent().unwrap().join("dir-as-file");
        std::fs::create_dir_all(&bad).unwrap();
        assert!(set_theme_at(&bad, "light").is_err());
    }

    #[test]
    fn the_light_answer_has_the_ghost_at_opacity_018_and_the_dark_one_is_unchanged() {
        let f = file();
        let dark = view_at(&f);
        assert_eq!(text(&dark, "svg"), GHOST_SVG, "어둡게·기본색은 지금 그대로");
        let light = set_theme_at(&f, "light").unwrap();
        assert_eq!(text(&light, "svg"), GHOST_SVG.replacen(GHOST_OPACITY_DARK, GHOST_OPACITY_LIGHT, 1));
        // 대표색을 바꿔도 밝게면 .18, 어둡게면 .24.
        let pink = set_at(&f, Some("#ff5c8a")).unwrap();
        assert!(text(&pink, "svg").contains(GHOST_OPACITY_LIGHT) && !text(&pink, "svg").contains(GHOST_OPACITY_DARK));
        let back = set_theme_at(&f, "dark").unwrap();
        assert!(text(&back, "svg").contains(GHOST_OPACITY_DARK));
    }

    #[test]
    fn there_is_one_swatch_list_and_one_refusal_text() {
        // 색 목록·거절 문구는 약속(app_colors.rs)에만 있다: brand.rs 는 이름만 붙이고 hex 를 다시 적지 않는다.
        let src = include_str!("brand.rs");
        let prod = &src[..src.find("#[cfg(test)]").unwrap()];
        for c in app_colors::SWATCHES {
            assert!(!prod.contains(&hex(c)), "견본 {} 를 다시 적었다", hex(c));
        }
        assert!(!prod.contains("더 밝은 색을 골라 주세요"), "거절 문구는 TOO_DARK_MSG 로만");
        assert_eq!(SWATCH_NAMES.len(), app_colors::SWATCHES.len());
    }
}
