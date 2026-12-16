//! 앱 대표색(R0660, 사용자 2026-11-23 "사용자가 앱 내외로 이 대표컬러들을 바꿀 수 있게 해줘(배경아이콘도 같이!)").
//! 색 파일 읽기·쓰기·식은 공용 crate `ergo-common` 의 `app_colors`(orca-ui, R0714)가 맡고(여기서 고치지 않는다), 여기는 노트 쪽 연결만 한다:
//! 웹이 부르는 명령 셋(`app_colors`·`app_color_set`·`app_theme_set`)이 쓰는 값 만들기, 배경 아이콘 svg 다시 칠하기, 창·트레이 아이콘 RGBA 만들기.
//! 색 식·견본 목록·어두운 색 거절 문구는 JS 에 없다 — 웹은 여기서 뽑은 hex·목록을 CSS 변수·설정 줄에 넣고 거절 문구는 명령의 오류 글을 그대로 보인다(R0662). 색 파일 자리는 [`color_path`] 한 곳이고, 나머지는 경로를 인자로 받아 시험이 임시 폴더를 끼운다.

use crate::app_colors::{self, Accent, ColorFile, Theme};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// 색 파일에서 이 앱의 줄 이름
pub const APP: &str = "note";

/// 창 아이콘(작업 표시줄)·트레이 아이콘용 층 파일(ErgoLauncher `assets/icons/layers/`, 앱-색.md 꼴)
const LAYERS_WINDOW: &[u8] = include_bytes!("../icons/layers/note-64.bin");
const LAYERS_TRAY: &[u8] = include_bytes!("../icons/layers/note-32.bin");

/// 배경 아이콘 svg 원문 — 어둡게는 `web/css/deep.css`, 밝게는 `web/css/light.css` 의 `.main` data URI 와 글자까지 같다(기본 모양 유지, 시험이 대조).
/// 띠·고리 세 색은 입체 포인트의 약한 값이라 `{hi}`=acc_hi · `{mid}`=mid · `{lo}`=acc_lo, 투명도 `{op}` 는 테마마다 하나다.
const GHOST_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 96' opacity='{op}'><defs><linearGradient id='g' x1='.1' y1='0' x2='.9' y2='1'><stop offset='0' stop-color='{hi}'/><stop offset='.5' stop-color='{mid}'/><stop offset='1' stop-color='{lo}'/></linearGradient></defs><circle cx='48' cy='46' r='27' fill='none' stroke='url(#g)' stroke-width='14'/><rect x='3' y='47.5' width='90' height='15' rx='7.5' fill='{mid}' transform='rotate(-13 48 55)'/></svg>";

/// 안드로이드 색 파일 폴더(앱 설정 폴더). setup 이 한 번 정한다.
#[cfg(mobile)]
pub static MOBILE_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// 색 파일의 기본 자리 — 앱이 색 파일을 여는 곳은 여기 하나뿐이다.
pub fn color_path() -> Result<PathBuf, String> {
    // 안드로이드(R0688): HOME·XDG 가 없다 — 앱 설정 폴더 안 색 파일 하나(런처와 나누지 않는 이 기기 안 값, 시작 때 setup 이 정한다)
    #[cfg(mobile)]
    if let Some(d) = MOBILE_DIR.get() {
        return Ok(d.join(app_colors::FILE_NAME));
    }
    app_colors::default_path().ok_or_else(|| "색 파일 자리를 알 수 없어요".to_string())
}

/// 마지막으로 반영한 색 파일 수정 시각 — 창이 초점을 받을 때 바뀌었는지 보는 데 쓴다(타이머로 읽지 않는다).
#[derive(Default)]
pub struct ColorState(Mutex<Option<SystemTime>>);

impl ColorState {
    /// 지금 시각을 기록한다. 지난번과 다르면 true(= 다시 읽어야 한다).
    pub fn changed(&self, now: Option<SystemTime>) -> bool {
        let mut last = self.0.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::replace(&mut *last, now) != now
    }
}

/// 배경 아이콘 투명도(orca-ui `deep.light` 의 `ghost-opacity`: 어둡게 .24 · 밝게 .18 — 밝은 판에서 같은 짙기로 보이게)
const GHOST_OPACITY_DARK: &str = ".24";
const GHOST_OPACITY_LIGHT: &str = ".18";

fn svg_for(acc: &Accent, theme: Theme) -> String {
    let op = if theme == Theme::Light { GHOST_OPACITY_LIGHT } else { GHOST_OPACITY_DARK };
    GHOST_SVG.replace("{op}", op).replace("{hi}", &app_colors::to_hex(acc.acc_hi)).replace("{mid}", &app_colors::to_hex(acc.b)).replace("{lo}", &app_colors::to_hex(acc.acc_lo))
}

/// 테마 이름(웹과 주고받는 글)
pub fn theme_name(t: Theme) -> &'static str {
    if t == Theme::Light { "light" } else { "dark" }
}

/// 창을 만들 때 문서에 미리 넣는 스크립트(R0662 W4 — 밝게를 고른 사용자가 켤 때마다 어두운 화면이 잠깐 보이지 않게). 색 파일의 테마가 밝게일 때만 문서 뿌리에
/// `data-theme="light"` 하나를 붙이고(웹 `setTheme`(js/ui/appcolor.js)과 같은 뜻), 어둡게·파일 없음·모르는 값이면 빈 글 = 아무것도 안 한다. 색 식·값 표는 없고,
/// 뒤이어 오는 `app_colors` 답을 `applyColors` 가 그대로 덮는다. 파일에서 읽은 글은 스크립트에 들어가지 않는다(밝게/어둡게 둘 중 상수만 고른다 — 따옴표 주입 없음).
/// 이 스크립트가 도는 때(HTML 해석 전)에는 `<html>` 이 아직 없을 수 있어 생기는 즉시 붙인다.
pub fn theme_init_script(path: &Path) -> String {
    if app_colors::read_theme_from(path, APP) != Theme::Light {
        return String::new();
    }
    format!(
        ";(()=>{{const f=()=>{{const r=document.documentElement;if(r)r.dataset.theme=\"{}\";return!!r}};f()||new MutationObserver((_,o)=>f()&&o.disconnect()).observe(document,{{childList:true}})}})();",
        theme_name(Theme::Light)
    )
}

/// 웹에 줄 값: 일곱 색(hex)·기본색 여부·테마·밝게에서 글자·선에 얹을 짙은 포인트(`ink`)·견본 목록·다시 칠한 배경 아이콘 svg 글(기본색이면 원래 글, 투명도는 테마를 따름).
pub fn colors_json(file: &ColorFile) -> serde_json::Value {
    let acc = app_colors::accent_for(APP, app_colors::app_index(APP).and_then(|i| file.colors[i]));
    let hex = app_colors::to_hex;
    serde_json::json!({
        "a": hex(acc.a), "b": hex(acc.b), "c": hex(acc.c), "hi": hex(acc.hi), "dk": hex(acc.dk),
        "acc_hi": hex(acc.acc_hi), "acc_lo": hex(acc.acc_lo),
        "is_default": acc == app_colors::default_accent(APP),
        "theme": theme_name(file.theme_of(APP)),
        "ink": hex(app_colors::ink_on_light(acc.b)),
        "swatches": app_colors::SWATCHES.map(hex),
        "ghost_svg": svg_for(&acc, file.theme_of(APP)),
    })
}

/// 그 자리 색 파일에서 이 앱의 값 — 파일은 한 번만 읽는다(색과 테마를 같이).
pub fn colors_at(path: &Path) -> serde_json::Value {
    colors_json(&app_colors::read_file_from(path))
}

/// 색을 정한다(`None` = 기본값으로 돌아가기 = 줄 지움). 깨진 hex·어두운 색은 아무것도 쓰지 않고 오류 글을 돌려준다. 성공하면 새 값.
pub fn set_at(path: &Path, hex: Option<&str>) -> Result<serde_json::Value, String> {
    let mid = match hex {
        None => None,
        Some(s) => {
            let c = app_colors::parse_hex(s).ok_or_else(|| "색 글자가 올바르지 않아요. #rrggbb 꼴이어야 해요.".to_string())?;
            if app_colors::too_dark(c) {
                return Err(app_colors::TOO_DARK_MSG.into());
            }
            Some(c)
        }
    };
    app_colors::write_to(path, APP, mid).map_err(|e| format!("색을 저장하지 못했어요: {e}"))?;
    Ok(colors_at(path))
}

/// 테마를 정한다(`"dark"` | `"light"` 만 받는다, 그 밖은 아무것도 쓰지 않고 오류 글). 성공하면 새 값.
pub fn theme_set_at(path: &Path, name: &str) -> Result<serde_json::Value, String> {
    let theme = match name {
        "dark" => Theme::Dark,
        "light" => Theme::Light,
        _ => return Err("모르는 테마예요. 어둡게나 밝게 중에 골라 주세요.".into()),
    };
    app_colors::write_theme_to(path, APP, theme).map_err(|e| format!("테마를 저장하지 못했어요: {e}"))?;
    Ok(colors_at(path))
}

/// 이 앱의 지금 색 묶음(색 파일 → 기본색이면 원래 다섯 색).
pub fn current_accent(path: &Path) -> Accent {
    app_colors::accent_for(APP, app_colors::read_from(path, APP))
}

pub fn is_default(acc: &Accent) -> bool {
    *acc == app_colors::default_accent(APP)
}

fn rgba_image(layers: &[u8], acc: &Accent) -> Option<tauri::image::Image<'static>> {
    let (n, px) = app_colors::compose_icon(layers, acc)?;
    Some(tauri::image::Image::new_owned(px, n, n))
}

/// 창 아이콘 — 기본색이면 None(= 지금 아이콘 그대로, 호출하는 쪽이 앱 기본 아이콘으로 돌린다).
pub fn window_icon(acc: &Accent) -> Option<tauri::image::Image<'static>> {
    if is_default(acc) { None } else { rgba_image(LAYERS_WINDOW, acc) }
}

/// 트레이 아이콘 — 기본색이면 None.
pub fn tray_icon(acc: &Accent) -> Option<tauri::image::Image<'static>> {
    if is_default(acc) { None } else { rgba_image(LAYERS_TRAY, acc) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// 시험마다 새 임시 폴더의 색 파일 경로(실제 사용자 폴더는 건드리지 않는다). 시험이 끝나면(Drop) 폴더를 지운다(R0660 W5)
    struct TmpFile(PathBuf);
    impl std::ops::Deref for TmpFile {
        type Target = Path;
        fn deref(&self) -> &Path { &self.0 }
    }
    impl AsRef<Path> for TmpFile {
        fn as_ref(&self) -> &Path { &self.0 }
    }
    impl Drop for TmpFile {
        fn drop(&mut self) {
            if let Some(d) = self.0.parent() { let _ = std::fs::remove_dir_all(d); }
        }
    }
    fn tmp_file() -> TmpFile {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("ergo-note-color-t-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&d).unwrap();
        TmpFile(d.join(app_colors::FILE_NAME))
    }

    fn s<'a>(v: &'a serde_json::Value, k: &str) -> &'a str {
        v[k].as_str().unwrap()
    }

    /// css 글 속 첫 data URI 의 svg 를 풀어(%23 → #) 돌려준다
    fn ghost_in(css: &str) -> String {
        let from = css.find("data:image/svg+xml;utf8,").expect("배경 아이콘 data URI") + "data:image/svg+xml;utf8,".len();
        let end = css[from..].find("\")").unwrap() + from;
        css[from..end].replace("%23", "#")
    }
    /// deep.css(어둡게 값 표)의 배경 아이콘
    fn css_ghost_svg() -> String {
        ghost_in(include_str!("../../../web/css/deep.css"))
    }
    /// light.css(밝게 값 표)의 배경 아이콘
    fn light_css_ghost_svg() -> String {
        ghost_in(include_str!("../../../web/css/light.css"))
    }
    /// light.css 밝게 블록에서 변수 하나의 값(주석·끝 `;` 뺀 글)
    fn light_css_var(name: &str) -> String {
        let css = include_str!("../../../web/css/light.css");
        let at = css.find(&format!("  {name}:")).unwrap_or_else(|| panic!("{name} 없음"));
        let line = css[at..].lines().next().unwrap();
        let val = line.split_once(':').unwrap().1;
        let val = val.split("/*").next().unwrap().trim();
        val.trim_end_matches(';').trim().to_string()
    }

    #[test]
    fn no_line_means_the_default_colors_and_the_original_svg() {
        let p = tmp_file();
        let v = colors_at(&p);
        assert_eq!(v["is_default"], true);
        assert_eq!((s(&v, "acc_hi"), s(&v, "b"), s(&v, "acc_lo")), ("#59baff", "#2f86ff", "#3660eb"));
        assert_eq!((s(&v, "a"), s(&v, "c"), s(&v, "hi"), s(&v, "dk")), ("#6fd6ff", "#3a4be0", "#bfe6ff", "#1a2590"));
        assert_eq!(s(&v, "ghost_svg"), css_ghost_svg(), "기본색 svg 는 deep.css 에 박힌 글자와 같아야 한다");
        assert!(!p.exists(), "읽기만 하고 파일을 만들지 않는다");
        // 기본 mid 와 같은 줄도 기본색이다(식을 쓰지 않는다)
        std::fs::write(&p, "# ergo app colors v1\nnote=#2F86FF\n").unwrap();
        assert_eq!(colors_at(&p)["is_default"], true);
        assert_eq!(colors_at(&p)["ghost_svg"], v["ghost_svg"]);
    }

    #[test]
    fn a_chosen_color_gives_derived_colors_and_a_repainted_svg() {
        let p = tmp_file();
        let v = set_at(&p, Some("#FF5C8A")).unwrap();
        assert_eq!(v["is_default"], false);
        // 시험 벡터(ErgoLauncher docs/앱-색.md)
        assert_eq!((s(&v, "a"), s(&v, "c"), s(&v, "hi"), s(&v, "dk"), s(&v, "acc_hi"), s(&v, "acc_lo")), ("#ffaec5", "#b84263", "#ffd1de", "#73293e", "#ff91b0", "#d14b71"));
        assert_eq!(s(&v, "b"), "#ff5c8a");
        let svg = s(&v, "ghost_svg");
        assert!(svg.contains("stop-color='#ff91b0'") && svg.contains("stop-color='#ff5c8a'") && svg.contains("stop-color='#d14b71'"), "{svg}");
        assert!(svg.contains("fill='#ff5c8a'") && !svg.contains("59baff") && !svg.contains("2f86ff") && !svg.contains("3660eb"), "{svg}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nnote=#ff5c8a\n"); // 소문자로 쓴다
        assert_eq!(colors_at(&p), v); // 다시 읽어도 같다
    }

    #[test]
    fn the_answer_has_theme_ink_and_the_swatch_list_from_the_shared_file() {
        let p = tmp_file();
        let v = colors_at(&p);
        assert_eq!(v["theme"], "dark");
        assert_eq!(v["swatches"], serde_json::json!(["#2f86ff", "#ff8f2e", "#1fbfa6", "#9b5cff", "#a7b0bd", "#ff5c8a", "#f2c230", "#5ad15a"]));
        assert_eq!(v["swatches"].as_array().unwrap().len(), app_colors::SWATCHES.len());
        // 기본색의 ink 는 값 표(light.css)의 --acc-ink 와 같다 — 밝게에서 덮지 않아도(기본색) 값 표 그대로이므로
        assert_eq!(s(&v, "ink"), light_css_var("--acc-ink"));
        assert_eq!(s(&v, "ink"), "#184380");
        // 바꾼 색은 약속의 ink_on_light (분홍 #ff5c8a → 채널마다 (x·50+50)/100)
        let v = set_at(&p, Some("#FF5C8A")).unwrap();
        assert_eq!(s(&v, "ink"), "#802e45");
        // 옅은 색은 판 위 4.5:1 이 되게 더 짙어진다(약속 문서 #ffffff → #6c6c6c)
        assert_eq!(s(&set_at(&p, Some("#ffffff")).unwrap(), "ink"), "#6c6c6c");
    }

    #[test]
    fn the_light_svg_has_its_own_opacity_and_matches_light_css() {
        let p = tmp_file();
        // 밝게 + 기본색: 글자까지 light.css 에 박힌 그림과 같다(기본 모양 유지)
        theme_set_at(&p, "light").unwrap();
        let v = colors_at(&p);
        assert_eq!(v["theme"], "light");
        assert_eq!(v["is_default"], true);
        assert_eq!(s(&v, "ghost_svg"), light_css_ghost_svg());
        assert!(s(&v, "ghost_svg").contains("opacity='.18'") && css_ghost_svg().contains("opacity='.24'"));
        // 밝게 + 바꾼 색: 투명도 .18, 어둡게로 돌아가면 .24
        let v = set_at(&p, Some("#ff5c8a")).unwrap();
        assert!(s(&v, "ghost_svg").contains("opacity='.18'") && s(&v, "ghost_svg").contains("#ff5c8a"));
        let v = theme_set_at(&p, "dark").unwrap();
        assert!(s(&v, "ghost_svg").contains("opacity='.24'"));
    }

    #[test]
    fn theme_is_written_read_and_kept_apart_from_the_color_line() {
        let p = tmp_file();
        assert_eq!(colors_at(&p)["theme"], "dark");
        assert!(!p.exists(), "읽기만 하고 파일을 만들지 않는다");
        let v = theme_set_at(&p, "light").unwrap();
        assert_eq!((v["theme"].as_str(), v["is_default"].as_bool()), (Some("light"), Some(true)));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nnote.theme=light\n");
        // 색 줄을 더해도 테마 줄이, 테마를 바꿔도 색 줄이 그대로
        set_at(&p, Some("#ff5c8a")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("note.theme=light\n") && t.contains("note=#ff5c8a\n"), "{t}");
        assert_eq!(theme_set_at(&p, "dark").unwrap()["theme"], "dark");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\nnote.theme=dark\nnote=#ff5c8a\n", "어둡게도 줄로 명시한다");
        // 다른 앱 줄·모르는 줄은 그대로
        std::fs::write(&p, "# ergo app colors v1\npad=#ff8f2e\nfuture=1\n").unwrap();
        theme_set_at(&p, "light").unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("pad=#ff8f2e\n") && t.contains("future=1\n") && t.contains("note.theme=light\n"), "{t}");
    }

    /// R0697(사용자 2026-11-25 "에르고허브를 밝게 했더니 노트도 밝아졌네"): 노트의 테마는 자기 줄 `note.theme=` 이다 — 읽기는 자기 줄 → 옛 공용 `theme=` → 어둡게,
    /// 쓰기는 자기 줄만(어둡게도 명시), 남의 줄·옛 공용 줄은 그대로.
    #[test]
    fn the_notes_theme_is_its_own_line_and_other_apps_lines_do_not_move_it() {
        let p = tmp_file();
        let read = |body: &str| {
            std::fs::write(&p, format!("# ergo app colors v1\n{body}")).unwrap();
            (colors_at(&p)["theme"].as_str().unwrap().to_string(), theme_init_script(&p).is_empty())
        };
        // 옛 공용 줄만(v2 에서 올라온 사용자): 지금 쓰던 값이 이어진다
        assert_eq!(read("theme=light\n"), ("light".into(), false));
        // 자기 줄이 옛 공용 줄을 이긴다(어둡게도), 줄 차례와 무관
        assert_eq!(read("theme=light\nnote.theme=dark\n"), ("dark".into(), true));
        assert_eq!(read("note.theme=dark\ntheme=light\n"), ("dark".into(), true));
        assert_eq!(read("note.theme=light\n"), ("light".into(), false));
        // 남의 줄은 안 본다 — 허브가 밝게여도 노트는 어둡게
        assert_eq!(read("hub.theme=light\npad.theme=light\nviewer.theme=light\nlauncher.theme=light\n"), ("dark".into(), true));
        // 런처 같은 다른 프로그램이 노트 줄을 바꾸면 켜진 노트가 다시 읽는다(수정 시각이 바뀜) — 같은 길
        let st = ColorState::default();
        assert!(st.changed(app_colors::modified_of(&p)));
        std::fs::write(&p, "# ergo app colors v1\nnote.theme=light\n").unwrap();
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000)).unwrap();
        assert!(st.changed(app_colors::modified_of(&p)));
        assert_eq!(colors_at(&p)["theme"], "light");
        // 쓰기: 자기 줄만. 어둡게도 명시해서(옛 공용 줄이 밝게여도 이기게), 옛 공용 줄·남의 줄은 그대로
        std::fs::write(&p, "# ergo app colors v1\ntheme=dark\npad.theme=light\n").unwrap();
        let v = theme_set_at(&p, "light").unwrap();
        assert_eq!(v["theme"], "light");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\ntheme=dark\npad.theme=light\nnote.theme=light\n");
        std::fs::write(&p, "# ergo app colors v1\ntheme=light\nhub.theme=light\n").unwrap();
        let v = theme_set_at(&p, "dark").unwrap();
        assert_eq!(v["theme"], "dark", "옛 공용 줄이 밝게여도 노트 자기 줄이 이긴다");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\ntheme=light\nhub.theme=light\nnote.theme=dark\n");
    }

    #[test]
    fn unknown_theme_names_are_refused_without_writing() {
        let p = tmp_file();
        for bad in ["", "Light", "LIGHT", "auto", "밝게", "light\n"] {
            assert!(theme_set_at(&p, bad).unwrap_err().contains("모르는 테마"), "{bad:?}");
        }
        assert!(!p.exists());
        theme_set_at(&p, "light").unwrap();
        assert!(theme_set_at(&p, "auto").is_err());
        assert_eq!(colors_at(&p)["theme"], "light", "거절 뒤에도 있던 테마 그대로");
    }

    #[test]
    fn a_theme_changed_outside_is_noticed_by_the_file_time() {
        // 바깥(런처 등)이 테마 줄을 바꾸면 수정 시각이 바뀌어 초점 때 다시 읽힌다 — ColorState 가 같은 시각이면 한 번만 알린다
        let p = tmp_file();
        let st = ColorState::default();
        assert!(!st.changed(app_colors::modified_of(&p)));
        app_colors::write_theme_to(&p, APP, Theme::Light).unwrap();
        let t = app_colors::modified_of(&p);
        assert!(t.is_some());
        assert!(st.changed(t));
        assert_eq!(colors_at(&p)["theme"], "light");
        assert!(!st.changed(t));
    }

    #[test]
    fn only_the_note_line_is_touched() {
        let p = tmp_file();
        std::fs::write(&p, "# ergo app colors v1\npad=#ff8f2e\nhub=#9b5cff\n").unwrap();
        set_at(&p, Some("#ff5c8a")).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("pad=#ff8f2e\n") && t.contains("hub=#9b5cff\n") && t.contains("note=#ff5c8a\n"), "{t}");
        set_at(&p, None).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "# ergo app colors v1\npad=#ff8f2e\nhub=#9b5cff\n");
    }

    #[test]
    fn too_dark_and_broken_colors_are_refused_without_writing() {
        let p = tmp_file();
        assert_eq!(set_at(&p, Some("#000000")).unwrap_err(), app_colors::TOO_DARK_MSG); // 문구는 약속(ergo-common)의 것 그대로
        assert_eq!(set_at(&p, Some("#1a2590")).unwrap_err(), app_colors::TOO_DARK_MSG); // 노트의 그늘색 — 포인트로는 어둡다
        for bad in ["", "ff5c8a", "#ff5c8", "#gg5c8a", "빨강"] {
            assert!(set_at(&p, Some(bad)).unwrap_err().contains("올바르지"), "{bad:?}");
        }
        assert!(!p.exists());
        // 있던 색은 거절 뒤에도 그대로
        set_at(&p, Some("#ff5c8a")).unwrap();
        assert!(set_at(&p, Some("#000000")).is_err());
        assert_eq!(colors_at(&p)["b"], "#ff5c8a");
    }

    #[test]
    fn none_goes_back_to_the_default() {
        let p = tmp_file();
        set_at(&p, Some("#5ad15a")).unwrap();
        assert_eq!(colors_at(&p)["is_default"], false);
        let v = set_at(&p, None).unwrap();
        assert_eq!(v["is_default"], true);
        assert_eq!(s(&v, "ghost_svg"), css_ghost_svg());
        assert_eq!(app_colors::read_from(&p, APP), None);
        // 없는 줄을 또 지워도 오류가 아니다
        assert!(set_at(&p, None).is_ok());
    }

    #[test]
    fn color_state_notices_a_changed_file_once() {
        let st = ColorState::default();
        let t1 = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10));
        let t2 = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(20));
        assert!(!st.changed(None)); // 파일 없음 = 처음 상태와 같다
        assert!(st.changed(t1));
        assert!(!st.changed(t1)); // 같은 시각이면 다시 읽지 않는다
        assert!(st.changed(t2));
        assert!(st.changed(None)); // 파일이 지워졌다 = 기본색으로 돌아간다
    }

    #[test]
    fn icons_are_repainted_only_for_a_non_default_color() {
        assert!(window_icon(&app_colors::default_accent(APP)).is_none());
        assert!(tray_icon(&app_colors::default_accent(APP)).is_none());
        let acc = app_colors::derive([0xff, 0x5c, 0x8a]);
        let w = window_icon(&acc).unwrap();
        assert_eq!((w.width(), w.height(), w.rgba().len()), (64, 64, 64 * 64 * 4));
        let t = tray_icon(&acc).unwrap();
        assert_eq!((t.width(), t.height(), t.rgba().len()), (32, 32, 32 * 32 * 4));
        // 색이 실제로 바뀐다: 같은 층 파일에 기본색을 넣은 결과와 다르다
        let (_, base) = app_colors::compose_icon(LAYERS_TRAY, &app_colors::default_accent(APP)).unwrap();
        assert_ne!(t.rgba(), &base[..]);
        // 알파(모양)는 그대로
        assert!(t.rgba().chunks(4).zip(base.chunks(4)).all(|(x, y)| x[3] == y[3]));
    }

    #[test]
    fn the_start_script_marks_only_light_and_never_quotes_file_text() {
        let p = tmp_file();
        // 파일 없음·어둡게·모르는 값 = 아무것도 안 한다(빈 글)
        assert_eq!(theme_init_script(&p), "");
        for body in ["theme=dark\n", "theme=sepia\n", "theme=\n", "note=#ff5c8a\n", "theme=light\ntheme=dark\n", "theme=light\nnote.theme=dark\n", "hub.theme=light\n", "note.theme=sepia\n"] {
            std::fs::write(&p, format!("# ergo app colors v1\n{body}")).unwrap();
            assert_eq!(theme_init_script(&p), "", "{body:?}");
        }
        // 밝게 = 문서 뿌리에 data-theme="light" 하나(웹 setTheme 과 같은 뜻), 색 식·값 표 없음
        theme_set_at(&p, "light").unwrap();
        let js = theme_init_script(&p);
        assert!(js.contains("dataset.theme=\"light\""), "{js}");
        assert!(!js.contains('#') && !js.contains("rgb") && !js.contains("--"), "색 식·변수가 없다: {js}");
        assert_eq!(js.matches("dataset").count(), 1, "속성 하나만");
        // <html> 이 아직 없을 때(문서 해석 전)도 생기는 즉시 붙는다
        assert!(js.contains("MutationObserver") && js.contains("document.documentElement"), "{js}");
        // 대표색을 바꿔도 같은 글(색 값은 싣지 않는다)
        set_at(&p, Some("#ff5c8a")).unwrap();
        assert_eq!(theme_init_script(&p), js);
        // 파일에 따옴표·스크립트를 심어도 스크립트에 들어가지 않는다: 모르는 값이라 빈 글, 밝게 줄이 이겨도 글은 그대로
        for body in ["note.theme=light\");alert(1);(\"\n", "note.theme=light\"\n", "note.theme=\"light\"\n", "note=#ff5c8a\");alert(1)\nnote.theme=light\n"] {
            std::fs::write(&p, format!("# ergo app colors v1\n{body}")).unwrap();
            let got = theme_init_script(&p);
            assert!(got.is_empty() || got == js, "{body:?} → {got}");
            assert!(!got.contains("alert"), "{got}");
        }
    }
}
