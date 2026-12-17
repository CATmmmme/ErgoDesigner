//! 앱 대표색·테마(R0660·R0662, 사용자 2026-11-23 "사용자가 앱 내외로 이 대표컬러들을 바꿀 수 있게 해줘(배경아이콘도 같이!)" · "테마도 지금은 어둡게로 두고 밝게 테마를 추가해줘 구분해줘 이제") — 약속은 ErgoLauncher `docs/앱-색.md`(v3),
//! 식·읽기·쓰기·아이콘 합치기는 약속 파일 `app_colors`(orca-ui 공용 crate `ergo-common`(R0714) — 옛 원본 런처 `client/app_colors.rs` 와 바이트가 같다, 고치지 않는다 — 여기서 식을 다시 쓰지 않는다).
//! 여기는 그 파일을 허브에 잇는 부분뿐이다: 색 상태(시작 때 읽고, 창이 초점을 받을 때 파일이 바뀌었으면 다시 읽는다) · 화면에 주는 값(명령 `app_colors`·`app_color_set`) ·
//! 큰 아이콘 도형 svg 다시 칠하기. (창·트레이 아이콘 다시 칠하기는 허브 단독판과 함께 걷었다 — R0748, 2026-12-12. 호스트 앱 아이콘은 ErgoDesigner 것이다.)
//! 테마(어둡게·밝게)도 같은 색 파일의 자기 줄 `hub.theme=` 이고(R0697 — 자기 줄 → 옛 공용 `theme=` 줄 → 어둡게로 읽고, 쓰기는 자기 줄만) 같은 길로 간다 — 색 파일을 한 번만 읽고(`read_file_from`), 알림 하나(`appcolor:changed`)에 색과 테마를 함께 실어 모든 창(주 창·떠 있는 창·도구 창)이 문서 뿌리에 반영한다.
//! 색은 **색 파일에만** 둔다 — 파이썬 판의 형식을 이어받은 `%APPDATA%\ErgoHub\settings.json` 과 `cmd.rs` `ui_set` 의 허용 키에는 넣지 않는다.
//! 설정 `ui.look` 이 `drawbom` 이면(DrawBOM 에서 온 사용자) 색 파일 대신 그 사용자의 DrawBOM 색([`Payload::vars`])을 얹는다. 허브에서 테마·대표색을 고르면 그 표시만 지우고 허브 모양으로 돌아가며, 넘어온 PC 에서는 [DrawBOM 색] 으로 다시 켠다(`ui.theme` 은 허브가 고치지 않아 같은 색이다).
//! 기본색(줄이 없거나 기본 mid 와 같음)이면 식을 쓰지 않고 원래 색·원래 글·원래 아이콘이다 — 기본 모양은 한 픽셀도 안 바뀐다.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::SystemTime;

use drawbom_core::drawbom_theme::{css_vars, resolve};
use drawbom_core::migrate::split::MARKER_FILE;
use drawbom_core::settings;
use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::app_colors::{accent_for, app_index, default_accent, default_path, ink_on_light, modified_of, parse_hex, read_file_from, to_hex, too_dark, write_theme_to, write_to, Accent, Rgb, Theme, SWATCHES, TOO_DARK_MSG};

/// 색 파일의 이 앱 열쇠(약속: note·pad·viewer·hub·launcher)
const APP: &str = "hub";
/// 설정 `ui.look` 의 값이자 화면이 테마 자리에 보내는 이름 — DrawBOM 색
const LOOK: &str = "drawbom";
/// 색이 바뀌었다고 모든 창에 알리는 이벤트 — payload 는 [`Payload`]
pub const EVENT: &str = "appcolor:changed";
/// 앱 화면이 테마를 바꾸는 데 성공하면 앱 전체에 보내는 알림(`{ "app": "hub", "theme": "dark"|"light" }`). 이 플러그인을 탭으로 품은 호스트(ErgoDesigner)가 들어 다른 탭에도 같은 테마를 입힌다 —
/// 단독판은 듣는 이가 없어 달라지는 것이 없다. 노트·패드 플러그인의 같은 이름 상수와 글자가 같아야 한다(호스트 시험이 대조).
pub const THEME_SET_EVENT: &str = "ergo-theme-set";
/// 큰 아이콘 도형(`web/css/loop.css` `.pane` 배경, design/hub.svg 의 고리 + 날개 셋)의 글. 색 셋은 기본 accent 의 `acc_hi`·`b`·`acc_lo`(`#c296ff #9b5cff #713fe6`) —
/// 새 색이면 이 셋만 글자 바꾸기한다(약속: 설계 4절). CSS 의 기본 글과 같아야 한다(시험 `ghost_svg_matches_the_css_default`).
const GHOST_SVG: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 96' opacity='.24'><defs><linearGradient id='g' x1='.1' y1='0' x2='.9' y2='1'><stop offset='0' stop-color='#c296ff'/><stop offset='.5' stop-color='#9b5cff'/><stop offset='1' stop-color='#713fe6'/></linearGradient></defs><circle cx='48' cy='46' r='27' fill='none' stroke='url(#g)' stroke-width='14'/><g fill='#9b5cff'><rect x='68' y='40.5' width='22' height='11' rx='5.5' transform='rotate(-90 48 46)'/><rect x='68' y='40.5' width='22' height='11' rx='5.5' transform='rotate(30 48 46)'/><rect x='68' y='40.5' width='22' height='11' rx='5.5' transform='rotate(150 48 46)'/></g></svg>";

/// 밝게의 큰 아이콘 도형 불투명도(orca-ui `deep.light` `ghost-opacity`) — 어둡게는 위 글의 `.24`. CSS `loop.css` 밝게 줄의 기본 글과 같아야 한다(시험 `light_ghost_matches_the_css_default`).
const GHOST_OPACITY_DARK: &str = "opacity='.24'";
const GHOST_OPACITY_LIGHT: &str = "opacity='.18'";

/// 견본 8색의 이름 — 약속은 색(`SWATCHES`)만 정하고 이름은 화면 글이라 여기서 짝지어 둔다(순서는 `SWATCHES` 와 같다 — 시험이 색 글자를 `SWATCHES` 와 맞춰 본다)
const SWATCH_NAMES: [&str; 8] = ["파랑", "주황", "청록", "보라", "회색", "분홍", "노랑", "초록"];

/// 견본 하나 — 색 글자와 이름
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub hex: String,
    pub name: &'static str,
}

/// 화면이 받는 값 — 테마·일곱 색(`#rrggbb` 소문자)·기본색 여부·밝은 판 위 포인트 글자색·견본·다시 칠한 큰 아이콘 svg 글. 화면(JS)은 식을 갖지 않고 이것을 문서 뿌리와 CSS 변수에 얹기만 한다.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    /// `"dark"` | `"light"`
    pub theme: &'static str,
    pub is_default: bool,
    /// 밝게일 때 `--acc-ink` 에 얹을 값 = `ink_on_light(mid)`(기본색이면 `theme.css` 밝게 값 표의 글자와 같다 — 시험이 지킨다)
    pub ink: String,
    pub swatches: Vec<Swatch>,
    pub a: String,
    pub b: String,
    pub c: String,
    pub hi: String,
    pub dk: String,
    pub acc_hi: String,
    pub acc_lo: String,
    pub icon_svg: String,
    /// DrawBOM 색으로 보일 때만 — 화면이 문서 뿌리에 그대로 얹을 CSS 변수(`{"--bg": "#rrggbb", …}`). 이때 `theme` 은 그 색의 밝기다
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vars: Option<Map<String, Value>>,
    /// DrawBOM 에서 넘어온 PC 인가 — 화면은 이때만 [DrawBOM 색] 을 보인다
    pub drawbom: bool,
}

/// 색 상태 — 파일 자리·이 앱의 색·마지막으로 읽은 파일 수정 시각. 자리는 만들 때 넣는다(시험은 임시 폴더, 앱은 [`default_path`] — 한 곳).
pub struct Colors {
    path: Option<PathBuf>,
    mid: Option<Rgb>,
    theme: Theme,
    mtime: Option<SystemTime>,
    /// 허브 설정 파일(`ui.look`·`ui.theme`) — 없으면 DrawBOM 색을 쓰지 않는다
    settings: Option<PathBuf>,
}

/// 색 파일을 한 번 읽어 이 앱의 색과 테마를 낸다
fn read_app(p: &std::path::Path) -> (Option<Rgb>, Theme) {
    let f = read_file_from(p);
    (app_index(APP).and_then(|i| f.colors[i]), f.theme_of(APP))
}

fn theme_name(t: Theme) -> &'static str {
    match t {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
}

/// 화면이 보낸 테마 이름 — 모르는 값은 어둡게로 슬쩍 읽지 않고 거절한다
fn parse_theme(name: &str) -> Result<Theme, String> {
    match name {
        "dark" => Ok(Theme::Dark),
        "light" => Ok(Theme::Light),
        other => Err(format!("모르는 테마입니다({other}) — dark 또는 light")),
    }
}

impl Colors {
    pub fn load(path: Option<PathBuf>) -> Self {
        let (mid, theme, mtime) = match &path {
            Some(p) => {
                let (mid, theme) = read_app(p);
                (mid, theme, modified_of(p))
            }
            None => (None, Theme::Dark, None),
        };
        Colors { path, mid, theme, mtime, settings: None }
    }

    pub fn accent(&self) -> Accent {
        accent_for(APP, self.mid)
    }

    /// 기본색인가(줄이 없거나 기본 mid 와 같다) — 이때는 원래 화면·원래 아이콘을 그대로 둔다
    pub fn is_default(&self) -> bool {
        self.accent() == default_accent(APP)
    }

    /// `ui.look` 이 `drawbom` 일 때만 그 사용자의 DrawBOM 색(`resolve` 결과). 값을 낼 때마다 설정을 읽어 늘 지금 값이다
    fn look(&self) -> Option<Value> {
        let ui = settings::get_section("ui", Some(self.settings.as_deref()?));
        (ui["look"] == LOOK).then(|| resolve(&ui, &Value::Null))
    }

    /// 사용자가 허브에서 테마·대표색을 골랐다 — `ui.look` 만 지운다(없으면 설정 파일을 쓰지 않는다)
    fn leave_look(&self) -> Result<(), String> {
        let Some(p) = self.settings.as_deref() else { return Ok(()) };
        if settings::get_section("ui", Some(p)).get("look").is_none() {
            return Ok(());
        }
        let drop_look = |data: &mut Value| {
            if let Some(ui) = data["ui"].as_object_mut() {
                ui.shift_remove("look");
            }
        };
        settings::modify(drop_look, Some(p)).map(drop).map_err(|e| format!("설정을 저장하지 못했습니다 — {e}"))
    }

    /// DrawBOM 에서 넘어온 PC 인가 — 복사가 설정 파일 옆에 남긴 표식(볼트로 옮겨도 따라간다)
    fn from_drawbom(&self) -> bool {
        self.settings.as_ref().is_some_and(|p| p.with_file_name(MARKER_FILE).is_file())
    }

    /// DrawBOM 색으로 돌아간다 — `ui.look` 만 다시 적는다
    fn use_look(&self) -> Result<(), String> {
        let Some(p) = self.settings.as_deref().filter(|_| self.from_drawbom()) else { return Err("DrawBOM 에서 넘어온 PC 가 아닙니다".to_string()) };
        settings::update_section("ui", &serde_json::json!({ "look": LOOK }), Some(p)).map(drop).map_err(|e| format!("설정을 저장하지 못했습니다 — {e}"))
    }

    pub fn payload(&self) -> Payload {
        let look = self.look();
        let (d, mut x, mut theme, mut is_default) = (default_accent(APP), self.accent(), self.theme, self.is_default());
        if let Some(l) = &look {
            let color = |name: &str| l["palette"][name].as_str().and_then(parse_hex).unwrap_or(d.b);
            x = Accent { acc_hi: color("ACCENT_H"), acc_lo: color("ACCENT_P"), ..accent_for(APP, Some(color("ACCENT"))) };
            theme = if l["light"] == true { Theme::Light } else { Theme::Dark };
            is_default = false;
        }
        // 기본색이면 글 바꾸기 없이 원래 글 — 아니면 기본 셋을 새 셋으로(한 번에 훑어 겹침 없이)
        let icon_svg = if is_default { GHOST_SVG.to_string() } else { repaint(GHOST_SVG, &[(d.acc_hi, x.acc_hi), (d.b, x.b), (d.acc_lo, x.acc_lo)]) };
        let icon_svg = if theme == Theme::Light { icon_svg.replacen(GHOST_OPACITY_DARK, GHOST_OPACITY_LIGHT, 1) } else { icon_svg };
        let swatches = SWATCHES.iter().zip(SWATCH_NAMES).map(|(c, name)| Swatch { hex: to_hex(*c), name }).collect();
        Payload { theme: theme_name(theme), ink: to_hex(ink_on_light(x.b)), swatches, is_default, a: to_hex(x.a), b: to_hex(x.b), c: to_hex(x.c), hi: to_hex(x.hi), dk: to_hex(x.dk), acc_hi: to_hex(x.acc_hi), acc_lo: to_hex(x.acc_lo), icon_svg, vars: look.as_ref().map(css_vars), drawbom: look.is_some() || self.from_drawbom() }
    }

    /// 파일 수정 시각이 바뀌었으면 다시 읽는다(색과 테마를 한 번에) — 앱이 쓰는 색 묶음이나 테마가 달라졌으면 true(창이 초점을 받을 때 부른다. 매 프레임·타이머로 읽지 않는다)
    pub fn refresh(&mut self) -> bool {
        let Some(p) = &self.path else { return false };
        let now = modified_of(p);
        if now == self.mtime {
            return false;
        }
        let (before, theme_before) = (self.accent(), self.theme);
        self.mtime = now;
        (self.mid, self.theme) = read_app(p);
        self.accent() != before || self.theme != theme_before
    }

    /// 색을 바꾼다(`None` = 기본값: 이 앱의 줄을 지운다). 깨진 글·어두운 색은 저장하지 않고 글을 돌려준다.
    pub fn set(&mut self, hex: Option<&str>) -> Result<(), String> {
        let color = match hex {
            None => None,
            Some(h) => {
                let c = parse_hex(h.trim()).ok_or_else(|| "색 글자가 올바르지 않습니다(#rrggbb)".to_string())?;
                if too_dark(c) {
                    return Err(TOO_DARK_MSG.to_string());
                }
                Some(c)
            }
        };
        let path = self.path.as_ref().ok_or_else(|| "색 파일 자리를 알 수 없습니다".to_string())?;
        write_to(path, APP, color).map_err(|e| format!("색 파일을 쓰지 못했습니다 — {e}"))?;
        self.mid = color;
        self.mtime = modified_of(path); // 내가 쓴 것을 초점 때 또 읽지 않는다
        self.leave_look()
    }

    /// 테마를 바꾼다 — 색 파일의 자기 줄 `hub.theme` 만(어둡게도 `dark` 로 명시, 옛 공용 `theme=` 줄·남의 줄은 그대로 — 약속 v3, R0697). 색 파일에만 쓴다.
    pub fn set_theme(&mut self, theme: Theme) -> Result<(), String> {
        let path = self.path.as_ref().ok_or_else(|| "색 파일 자리를 알 수 없습니다".to_string())?;
        write_theme_to(path, APP, theme).map_err(|e| format!("색 파일을 쓰지 못했습니다 — {e}"))?;
        self.theme = theme;
        self.mtime = modified_of(path);
        self.leave_look()
    }
}

/// `#rrggbb` 글자를 한 번 훑으며 `from` 의 색을 `to` 로 바꾼다(앞에서 바꾼 글자를 다시 바꾸지 않게 한 번에). 대소문자는 가리지 않는다.
fn repaint(svg: &str, map: &[(Rgb, Rgb)]) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(i) = rest.find('#') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let hit = tail.get(..7).and_then(parse_hex).and_then(|c| map.iter().find(|(from, _)| *from == c));
        match hit {
            Some((_, to)) => {
                out.push_str(&to_hex(*to));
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

/// 앱 상태 — 명령·창 이벤트가 같이 쓴다
pub struct ColorState(Mutex<Colors>);

impl ColorState {
    /// 시작 때 한 번 읽는다 — 기본 경로를 쓰는 곳은 여기 한 곳
    pub fn load() -> Self {
        ColorState(Mutex::new(Colors { settings: settings::settings_path().ok(), ..Colors::load(default_path()) }))
    }

    fn lock(&self) -> MutexGuard<'_, Colors> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// 색·테마가 바뀐 것을 열린 모든 창(화면)에 알린다 — 알림 하나에 색과 테마를 함께 싣는다
fn announce(app: &AppHandle, payload: &Payload) {
    let _ = app.emit(EVENT, payload);
}

/// 창이 초점을 받았다 — 색 파일이 바뀌었으면(다른 앱·런처가 썼다) 다시 읽어 바로 반영한다. 파일 확인이 창 이벤트(메인 스레드)를 붙들지 않게 따로 돈다
pub fn on_focus(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || refresh_now(&app));
}

/// 색 파일 수정 시각이 바뀌었으면(색이든 테마든) 지금 읽어 열린 창에 반영한다 — 초점을 받을 때(`on_focus`)와 호스트가 색 파일을 다시 볼 때가 같이 쓴다
pub fn refresh_now(app: &AppHandle) {
    let payload = {
        let Some(st) = app.try_state::<ColorState>() else { return }; // 자료 폴더를 못 열어 시작이 실패했으면 상태가 없다
        let mut c = st.lock();
        if !c.refresh() {
            return;
        }
        c.payload()
    };
    announce(app, &payload);
}

/// 색 파일에 쓰지 못할 때(읽기 전용 폴더 등)에도 화면이 호스트와 갈라지지 않게: 파일은 그대로 두고 메모리의 테마만 `theme` 로 바꿔 모든 창에 알린다. 호스트(ErgoDesigner)가 부른다.
/// 파일의 고친 시각은 그대로라 다음 `refresh` 가 이 값을 덮지 않는다(파일이 다시 바뀌기 전까지). 사용자가 허브에서 고른 것이 아니라 `ui.look` 은 그대로 둔다.
pub fn announce_theme(app: &AppHandle, theme: Theme) {
    let Some(st) = app.try_state::<ColorState>() else { return };
    st.lock().theme = theme;
    announce_now(app);
}

/// 지금 값을 모든 창에 알린다 — 밖(동기화)에서 허브 설정(`ui.look`·`ui.theme`)이 바뀌었을 때도 부른다
pub fn announce_now(app: &AppHandle) {
    let Some(st) = app.try_state::<ColorState>() else { return };
    let payload = st.lock().payload();
    announce(app, &payload);
}

/// 이 앱의 테마·대표색 값(화면이 시작할 때·설정 쪽을 열 때 읽는다)
#[tauri::command]
pub fn app_colors(state: State<ColorState>) -> Payload {
    state.lock().payload()
}

/// 테마를 바꾼다(`"dark"` | `"light"`, 모르는 값은 오류 글) — 색 파일의 `theme` 줄만 고친다. `"drawbom"` 은 DrawBOM 색으로 돌아간다(허브만 — 다른 탭의 테마는 그대로). 성공하면 새 값을 돌려주고 모든 창이 따라간다.
#[tauri::command(async)]
pub fn app_theme_set(app: AppHandle, state: State<ColorState>, theme: String) -> Result<Payload, String> {
    let theme = (theme != LOOK).then(|| parse_theme(&theme)).transpose()?;
    let payload = {
        let mut c = state.lock();
        match theme {
            Some(t) => c.set_theme(t)?,
            None => c.use_look()?,
        }
        c.payload()
    };
    announce(&app, &payload);
    if let Some(t) = theme {
        let _ = app.emit(THEME_SET_EVENT, serde_json::json!({ "app": APP, "theme": theme_name(t) }));
    }
    Ok(payload)
}

/// 대표색을 바꾼다 — `hex` 가 `null` 이면 기본값(줄을 지움). 어두운 색·깨진 글은 글로 거절한다. 성공하면 새 값을 돌려주고 모든 창·아이콘이 따라간다.
#[tauri::command(async)]
pub fn app_color_set(app: AppHandle, state: State<ColorState>, hex: Option<String>) -> Result<Payload, String> {
    let payload = {
        let mut c = state.lock();
        c.set(hex.as_deref())?;
        c.payload()
    };
    announce(&app, &payload);
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_colors::{read_from, read_theme_from};
    use std::fs;

    /// 시험마다 따로 쓰는 임시 폴더 안의 색 파일 자리(실제 사용자 폴더는 건드리지 않는다) — 값이 사라질 때 폴더도 지운다(R0660 W5: `/tmp/ergohub-accent-*` 를 남기던 것)
    struct TempColors(PathBuf);

    impl TempColors {
        fn path(&self) -> PathBuf {
            self.0.join("app-colors.txt")
        }
    }

    impl Drop for TempColors {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_path(name: &str) -> TempColors {
        let dir = std::env::temp_dir().join(format!("ergohub-accent-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempColors(dir)
    }

    #[test]
    fn no_file_means_default_colors_and_the_original_svg() {
        let t = temp_path("none");
        let c = Colors::load(Some(t.path()));
        let p = c.payload();
        let d = default_accent(APP);
        assert!(p.is_default && c.is_default());
        assert_eq!((p.b.as_str(), p.acc_hi.as_str(), p.acc_lo.as_str()), ("#9b5cff", "#c296ff", "#713fe6"));
        assert_eq!(p.a, to_hex(d.a));
        assert_eq!(p.icon_svg, GHOST_SVG, "기본색은 원래 글 그대로");
    }

    #[test]
    fn setting_a_color_writes_only_the_hub_line_and_repaints_the_svg() {
        let tmp = temp_path("set");
        let path = tmp.path();
        fs::write(&path, "# ergo app colors v1\nnote=#2f86ff\n").unwrap();
        let mut c = Colors::load(Some(path.clone()));
        c.set(Some("#FF5C8A")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("note=#2f86ff\n") && text.contains("hub=#ff5c8a"), "{text}");
        assert!(!text.contains("pad=") && !text.contains("launcher="), "다른 앱의 줄을 쓰지 않는다");
        let p = c.payload();
        // 약속 시험 벡터(docs/앱-색.md): mid #ff5c8a
        assert_eq!((p.b.as_str(), p.a.as_str(), p.c.as_str(), p.hi.as_str(), p.dk.as_str(), p.acc_hi.as_str(), p.acc_lo.as_str()), ("#ff5c8a", "#ffaec5", "#b84263", "#ffd1de", "#73293e", "#ff91b0", "#d14b71"));
        assert!(!p.is_default);
        for old in ["#c296ff", "#9b5cff", "#713fe6"] {
            assert!(!p.icon_svg.contains(old), "{old} 가 남았다");
        }
        assert_eq!(p.icon_svg.matches("#ff5c8a").count(), 2, "고리 가운데 끝 + 날개");
        assert!(p.icon_svg.contains("stop-color='#ff91b0'") && p.icon_svg.contains("stop-color='#d14b71'"));
        assert!(p.icon_svg.contains("stroke='url(#g)'"), "url(#g) 는 색이 아니다");
        assert_eq!(read_from(&path, "note"), Some([0x2f, 0x86, 0xff]), "다른 앱의 줄은 그대로");
    }

    #[test]
    fn dark_or_broken_colors_are_refused_and_nothing_is_written() {
        let tmp = temp_path("dark");
        let path = tmp.path();
        let mut c = Colors::load(Some(path.clone()));
        assert_eq!(c.set(Some("#101010")).unwrap_err(), TOO_DARK_MSG);
        assert!(c.set(Some("파랑")).unwrap_err().contains("#rrggbb"));
        assert!(c.set(Some("#12345")).is_err());
        assert!(!path.exists(), "거절하면 파일을 만들지 않는다");
        assert!(c.is_default());
    }

    #[test]
    fn default_value_removes_the_line_and_returns_to_the_original() {
        let tmp = temp_path("reset");
        let path = tmp.path();
        let mut c = Colors::load(Some(path.clone()));
        c.set(Some("#5ad15a")).unwrap();
        assert!(!c.is_default());
        c.set(None).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("hub="));
        assert!(c.is_default());
        assert_eq!(c.payload().icon_svg, GHOST_SVG);
    }

    #[test]
    fn choosing_the_default_mid_is_the_default_look() {
        let tmp = temp_path("same");
        let mut c = Colors::load(Some(tmp.path()));
        c.set(Some("#9b5cff")).unwrap();
        assert!(c.is_default() && c.payload().icon_svg == GHOST_SVG);
    }

    #[test]
    fn refresh_notices_an_outside_change_once() {
        let tmp = temp_path("refresh");
        let path = tmp.path();
        let mut c = Colors::load(Some(path.clone()));
        assert!(!c.refresh(), "바뀐 것 없음");
        write_to(&path, "hub", Some([0x1f, 0xbf, 0xa6])).unwrap(); // 런처 같은 다른 프로그램이 씀
        assert!(c.refresh() && c.accent() == accent_for(APP, Some([0x1f, 0xbf, 0xa6])));
        assert!(!c.refresh(), "같은 변경을 두 번 알리지 않는다");
        write_to(&path, "note", Some([0xff, 0x5c, 0x8a])).unwrap(); // 다른 앱의 줄만 바뀜
        assert!(!c.refresh(), "허브의 색이 그대로면 반영할 것이 없다");
    }

    #[test]
    fn own_write_is_not_reread_on_focus() {
        let tmp = temp_path("own");
        let mut c = Colors::load(Some(tmp.path()));
        c.set(Some("#f2c230")).unwrap();
        assert!(!c.refresh());
    }

    #[test]
    fn unknown_path_keeps_the_default_and_refuses_to_save() {
        let mut c = Colors::load(None);
        assert!(c.is_default() && !c.refresh());
        assert!(c.set(Some("#ff5c8a")).unwrap_err().contains("자리"));
    }

    #[test]
    fn repaint_swaps_in_one_pass_so_a_new_color_equal_to_another_old_one_is_not_swapped_twice() {
        let a: Rgb = [1, 2, 3];
        let b: Rgb = [4, 5, 6];
        assert_eq!(repaint("x #010203 y #040506 z #070809 #", &[(a, b), (b, a)]), "x #040506 y #010203 z #070809 #");
    }

    #[test]
    fn ghost_svg_matches_the_css_default() {
        let css = include_str!("../../../web/css/loop.css");
        let from = css.find("url(\"data:image/svg+xml;utf8,").expect("loop.css 에 큰 아이콘 도형이 있어야 한다") + "url(\"data:image/svg+xml;utf8,".len();
        let end = from + css[from..].find("\")").unwrap();
        assert_eq!(css[from..end].replace("%23", "#"), GHOST_SVG, "loop.css 의 기본 글과 accent.rs 의 GHOST_SVG 가 어긋났다");
        // 셋은 기본 accent 의 acc_hi·b·acc_lo
        let d = default_accent(APP);
        for c in [d.acc_hi, d.b, d.acc_lo] {
            assert!(GHOST_SVG.contains(&to_hex(c)));
        }
    }

    #[test]
    fn theme_line_is_read_and_written_and_other_lines_stay() {
        let tmp = temp_path("theme");
        let path = tmp.path();
        fs::write(&path, "# ergo app colors v1\nnote=#2f86ff\nhub=#1fbfa6\n").unwrap();
        let mut c = Colors::load(Some(path.clone()));
        assert_eq!((c.payload().theme, read_theme_from(&path, APP)), ("dark", Theme::Dark), "줄이 없으면 어둡게");
        c.set_theme(Theme::Light).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("hub.theme=light") && text.contains("note=#2f86ff") && text.contains("hub=#1fbfa6"), "{text}");
        assert_eq!((c.payload().theme, read_theme_from(&path, APP)), ("light", Theme::Light));
        assert!(!c.refresh(), "내가 쓴 테마를 초점 때 또 알리지 않는다");
        assert_eq!(read_from(&path, "hub"), Some([0x1f, 0xbf, 0xa6]), "색은 그대로");
        c.set_theme(Theme::Dark).unwrap();
        assert!(fs::read_to_string(&path).unwrap().contains("hub.theme=dark"), "어둡게도 자기 줄로 명시한다(약속 v3)");
    }

    /// R0697(사용자 2026-11-25 "에르고허브를 밝게 했더니 노트도 밝아졌네"): 허브의 테마는 자기 줄 `hub.theme=` 이다 — 읽기는 자기 줄 → 옛 공용 `theme=` → 어둡게,
    /// 쓰기는 자기 줄만(어둡게도 명시), 남의 줄·옛 공용 줄은 그대로. 켜진 허브는 런처가 쓴 자기 줄을 초점 때 따라간다(`refresh`).
    #[test]
    fn the_hubs_theme_is_its_own_line_and_other_apps_lines_do_not_move_it() {
        let tmp = temp_path("theme-own");
        let path = tmp.path();
        for (body, want) in [
            ("theme=light\n", "light"), // 옛 공용 줄만이면 지금 쓰던 값이 이어진다
            ("theme=light\nhub.theme=dark\n", "dark"), // 자기 줄(어둡게)이 옛 공용 밝게를 이긴다
            ("hub.theme=dark\ntheme=light\n", "dark"),
            ("hub.theme=light\n", "light"),
            ("note.theme=light\npad.theme=light\nviewer.theme=light\nlauncher.theme=light\n", "dark"), // 남의 줄은 안 본다
        ] {
            fs::write(&path, format!("# ergo app colors v1\n{body}")).unwrap();
            assert_eq!(Colors::load(Some(path.clone())).payload().theme, want, "{body:?}");
        }
        // 쓰기: 자기 줄만, 어둡게도 명시 — 옛 공용 줄·남의 줄은 그대로
        fs::write(&path, "# ergo app colors v1\ntheme=dark\nnote.theme=light\n").unwrap();
        let mut c = Colors::load(Some(path.clone()));
        c.set_theme(Theme::Light).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "# ergo app colors v1\ntheme=dark\nnote.theme=light\nhub.theme=light\n");
        fs::write(&path, "# ergo app colors v1\ntheme=light\nnote.theme=light\n").unwrap();
        let mut c = Colors::load(Some(path.clone()));
        c.set_theme(Theme::Dark).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "# ergo app colors v1\ntheme=light\nnote.theme=light\nhub.theme=dark\n");
        assert_eq!(c.payload().theme, "dark", "옛 공용 줄이 밝게여도 허브 자기 줄이 이긴다");
        assert!(!c.refresh(), "내가 쓴 것을 초점 때 또 알리지 않는다");
        // 켜진 허브: 남의 줄이 바뀌어도 화면 값은 그대로, 런처가 허브 줄을 바꾸면 따라간다
        fs::write(&path, "# ergo app colors v1\n").unwrap();
        let mut c = Colors::load(Some(path.clone()));
        fs::write(&path, "# ergo app colors v1\nnote.theme=light\n").unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_000)).unwrap();
        assert!(!c.refresh() && c.payload().theme == "dark", "노트 줄은 허브 화면을 안 바꾼다(알릴 변화 없음)");
        fs::write(&path, "# ergo app colors v1\nnote.theme=light\nhub.theme=light\n").unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_800_000_100)).unwrap();
        assert!(c.refresh() && c.payload().theme == "light", "런처가 쓴 허브 줄을 따라간다");
    }

    #[test]
    fn outside_theme_change_is_noticed_once_on_focus_together_with_the_color() {
        let tmp = temp_path("theme-outside");
        let path = tmp.path();
        let mut c = Colors::load(Some(path.clone()));
        write_theme_to(&path, APP, Theme::Light).unwrap(); // 런처가 씀
        assert!(c.refresh() && c.payload().theme == "light");
        assert!(!c.refresh(), "같은 변경을 두 번 알리지 않는다");
        write_to(&path, "hub", Some([0xff, 0x5c, 0x8a])).unwrap();
        assert!(c.refresh() && c.payload().theme == "light" && c.payload().b == "#ff5c8a", "색 바뀜도 테마를 지닌 채 온다");
    }

    #[test]
    fn theme_names_are_strict() {
        assert_eq!(parse_theme("dark"), Ok(Theme::Dark));
        assert_eq!(parse_theme("light"), Ok(Theme::Light));
        for bad in ["", "Light", "밝게", "auto"] {
            assert!(parse_theme(bad).unwrap_err().contains("모르는 테마"), "{bad}");
        }
        let mut c = Colors::load(None);
        assert!(c.set_theme(Theme::Light).unwrap_err().contains("자리"), "자리를 모르면 쓰지 않고 글로 거절");
        assert_eq!(c.payload().theme, "dark");
    }

    #[test]
    fn payload_shape_theme_ink_and_swatches() {
        let tmp = temp_path("shape");
        let mut c = Colors::load(Some(tmp.path()));
        let p = c.payload();
        assert_eq!((p.theme, p.ink.as_str()), ("dark", "#4e2e80"));
        // 기본색의 ink 는 theme.css 밝게 값 표의 --acc-ink 와 같다(허브 기본 mid × 0.5)
        let css = include_str!("../../../web/css/theme.css");
        let light = &css[css.find(":root[data-theme=\"light\"]").expect("밝게 값 표")..];
        assert!(light.contains(&format!("--acc-ink: {};", p.ink)), "값 표의 --acc-ink 와 기본색 ink({})가 어긋났다", p.ink);
        assert_eq!(p.swatches.len(), 8);
        assert_eq!(p.swatches.iter().map(|s| s.hex.as_str()).collect::<Vec<_>>(), SWATCHES.iter().map(|c| to_hex(*c)).collect::<Vec<_>>(), "견본 색은 약속의 SWATCHES 그대로");
        assert!(p.swatches.iter().all(|s| !s.name.is_empty()));
        // 분홍을 고르면 ink 가 약속 벡터(#802e45)로 따라간다
        c.set(Some("#ff5c8a")).unwrap();
        assert_eq!(c.payload().ink, "#802e45");
    }

    #[test]
    fn light_ghost_matches_the_css_default() {
        let tmp = temp_path("light-ghost");
        let mut c = Colors::load(Some(tmp.path()));
        c.set_theme(Theme::Light).unwrap();
        let p = c.payload();
        assert!(p.icon_svg.contains(GHOST_OPACITY_LIGHT) && !p.icon_svg.contains(GHOST_OPACITY_DARK));
        assert_eq!(p.icon_svg.replace(GHOST_OPACITY_LIGHT, GHOST_OPACITY_DARK), GHOST_SVG, "불투명도만 다르다");
        let css = include_str!("../../../web/css/loop.css");
        let from = css.rfind("url(\"data:image/svg+xml;utf8,").expect("밝게 줄의 기본 글") + "url(\"data:image/svg+xml;utf8,".len();
        let end = from + css[from..].find("\")").unwrap();
        assert_eq!(css[from..end].replace("%23", "#"), p.icon_svg, "loop.css 밝게 줄 기본 글과 어긋났다");
    }

    /// DrawBOM 색 시험 자리 — 색 파일과 설정 파일(`ui` 섹션)을 임시 폴더에 둔다
    fn with_ui(tmp: &TempColors, ui: Value) -> Colors {
        let p = tmp.0.join("settings.json");
        fs::write(&p, serde_json::json!({ "schema": 1, "ui": ui, "clock": { "style": { "bold": true } } }).to_string()).unwrap();
        Colors { settings: Some(p), ..Colors::load(Some(tmp.path())) }
    }

    fn saved(c: &Colors) -> Value {
        serde_json::from_str(&fs::read_to_string(c.settings.as_ref().unwrap()).unwrap()).unwrap()
    }

    #[test]
    fn golden_look_uses_the_users_drawbom_colors() {
        let tmp = temp_path("look");
        for (preset, theme, b, hi, lo) in [("dark", "dark", "#3a85c2", "#5ea3db", "#377fb9"), ("light", "light", "#2a6fa8", "#275c88", "#2f75ae")] {
            let ui = serde_json::json!({ "look": "drawbom", "theme": { "preset": preset, "gen": 2 } });
            let p = with_ui(&tmp, ui.clone()).payload();
            assert_eq!(p.vars, Some(css_vars(&resolve(&ui, &Value::Null))), "{preset}");
            assert_eq!((p.theme, p.is_default, p.b.as_str(), p.acc_hi.as_str(), p.acc_lo.as_str()), (theme, false, b, hi, lo));
            assert!([b, hi, lo].iter().all(|c| p.icon_svg.contains(c)) && !p.icon_svg.contains("#9b5cff"), "{}", p.icon_svg);
        }
    }

    #[test]
    fn regression_without_look_the_old_theme_changes_nothing() {
        let tmp = temp_path("look-off");
        let want = serde_json::to_string(&Colors::load(Some(tmp.path())).payload()).unwrap();
        assert!(!want.contains("vars"), "꺼져 있으면 열쇠도 없다");
        for ui in [serde_json::json!({ "theme": { "preset": "cad", "gen": 2 } }), serde_json::json!({ "theme": { "preset": "cad" }, "look": "hub" }), serde_json::json!({ "look": true }), serde_json::json!({})] {
            assert_eq!(serde_json::to_string(&with_ui(&tmp, ui.clone()).payload()).unwrap(), want, "{ui}");
        }
    }

    #[test]
    fn regression_choosing_in_the_hub_drops_only_the_look() {
        let tmp = temp_path("look-leave");
        let ui = serde_json::json!({ "font_scale": 1.2, "look": "drawbom", "theme": { "preset": "cad", "gen": 2 } });
        for pick in [|c: &mut Colors| c.set_theme(Theme::Dark), |c: &mut Colors| c.set(Some("#ff5c8a")), |c: &mut Colors| c.set(None)] {
            let mut c = with_ui(&tmp, ui.clone());
            pick(&mut c).unwrap();
            assert!(c.payload().vars.is_none());
            let now = saved(&c);
            assert!(now["ui"].get("look").is_none() && now["ui"]["theme"] == ui["theme"] && now["ui"]["font_scale"] == ui["font_scale"] && now["clock"]["style"]["bold"] == true, "{now}");
        }
        // 거절된 색·밖에서 바뀐 테마는 사용자가 고른 것이 아니다 — 그대로
        let mut c = with_ui(&tmp, ui.clone());
        assert!(c.set(Some("#101010")).is_err());
        write_theme_to(&tmp.path(), APP, Theme::Light).unwrap();
        c.refresh();
        assert!(c.payload().vars.is_some() && saved(&c)["ui"]["look"] == "drawbom");
        // 표시가 없으면 설정 파일을 건드리지 않는다
        let mut c = with_ui(&tmp, serde_json::json!({ "theme": { "preset": "cad" } }));
        let before = fs::read(c.settings.as_ref().unwrap()).unwrap();
        c.set_theme(Theme::Light).unwrap();
        assert_eq!(fs::read(c.settings.as_ref().unwrap()).unwrap(), before);
    }

    /// 넘어온 PC: 다른 색을 골랐다가 돌아오면 처음과 같은 값이고, 바뀌는 설정은 이 PC 에만 두는 `ui.look` 하나다
    #[test]
    fn golden_returning_to_the_look_gives_the_first_colors() {
        let tmp = temp_path("look-back");
        fs::write(tmp.0.join(MARKER_FILE), "{}").unwrap();
        let ui = serde_json::json!({ "look": "drawbom", "theme": { "preset": "cad", "gen": 2, "colors": { "accent": "#d9480f" } } });
        let mut c = with_ui(&tmp, ui);
        let first = c.payload();
        for pick in [|c: &mut Colors| c.set_theme(Theme::Light), |c: &mut Colors| c.set(Some("#ff5c8a")), |c: &mut Colors| c.set(None)] {
            pick(&mut c).unwrap();
            let (left, mut before) = (c.payload(), saved(&c));
            assert!(left.vars.is_none() && left.drawbom && before["ui"].get("look").is_none());
            c.use_look().unwrap();
            let now = c.payload();
            assert_eq!((&now.vars, now.theme, &now.b, &now.icon_svg), (&first.vars, first.theme, &first.b, &first.icon_svg));
            before["ui"]["look"] = LOOK.into();
            assert_eq!(saved(&c), before);
        }
        assert!(drawbom_core::todosync::hubarea::device_keys("ui").contains(&"look"));
    }

    #[test]
    fn edge_a_pc_that_did_not_come_from_drawbom_has_no_look_to_choose() {
        let tmp = temp_path("look-none");
        let c = with_ui(&tmp, serde_json::json!({ "theme": { "preset": "cad" } }));
        let before = fs::read(c.settings.as_ref().unwrap()).unwrap();
        assert!(!c.payload().drawbom && c.use_look().is_err());
        assert_eq!(fs::read(c.settings.as_ref().unwrap()).unwrap(), before);
        assert!(!Colors::load(Some(tmp.path())).payload().drawbom);
    }

    #[test]
    fn edge_broken_theme_or_settings_still_gives_colors() {
        let tmp = temp_path("look-broken");
        let dark = with_ui(&tmp, serde_json::json!({ "look": "drawbom" })).payload().vars;
        assert!(dark.is_some());
        for theme in [serde_json::json!(3), serde_json::json!("없는 테마"), serde_json::json!({ "preset": [], "colors": "x" })] {
            assert_eq!(with_ui(&tmp, serde_json::json!({ "look": "drawbom", "theme": theme.clone() })).payload().vars, dark, "{theme}");
        }
        let c = with_ui(&tmp, serde_json::json!({}));
        fs::write(c.settings.as_ref().unwrap(), "{깨진 글").unwrap();
        assert!(c.payload().vars.is_none(), "설정을 못 읽으면 허브 모양");
    }
}
