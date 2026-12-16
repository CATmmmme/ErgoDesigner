//! 색 파일 연결(R0714 3차) — 껍데기 자체 화면(막대·설정)의 테마(`launcher.theme`)와 대표색(`launcher` 줄)을 색 파일에서 읽는다.
//! 색 파일·식은 공용 crate `ergo-common` 의 `app_colors`(orca-ui)가 맡고 여기서 고치지 않는다 — 여기는 읽어서 화면(`page_init.js` 의 `__setLook`)에 넘기는 연결뿐이다.
//! 열쇠를 `launcher` 로 쓰는 까닭(사용자 2026-11-30): 런처는 은퇴해 통합 앱이 그 자리를 잇는다 — 색 파일 `APPS` 에 새 앱을 더하지 않는다.
//! 노트·패드·허브 탭은 이미 자기 줄(`note`·`pad`·`hub`)을 읽으므로 건드리지 않는다. 다만 테마는 네 줄을 같은 값으로 맞춰 쓴다(`theme_share.rs`, 2026-12-04 사용자) — 시작 때(`setup` 맨 앞 — 단일 실행 확인 뒤)·창 초점 때·탭이 바꿨을 때 그쪽이 맞춘 뒤 `on_focus` 를 불러 곧바로 따라온다.
//! 알아채기는 노트·허브와 같다: 시작 때 읽고, 창이 초점을 받을 때 파일의 고친 시각(`modified`)이 바뀌었으면 다시 읽는다(타이머로 읽지 않는다).
//! 기본 모양: 줄이 없으면 런처 기본색(은회색 `#a7b0bd` 계열)·어둡게 — 옛 껍데기의 파란 포인트는 노트 기본색이었다(색 파일 연결 전 임시값).
use ergo_common::app_colors::{self, Theme};
use serde_json::{json, Value};
use std::path::PathBuf;
#[cfg(desktop)]
use std::{sync::Mutex, time::SystemTime};
#[cfg(desktop)]
use tauri::{AppHandle, Manager};

/// 색 파일에서 이 껍데기의 줄 이름
pub const APP: &str = "launcher";

/// 껍데기 자체 화면이 입는 모습 — 테마 판과 CSS 변수(대표색)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// "dark" | "light"
    pub theme: &'static str,
    /// 문서 뿌리에 얹는 CSS 변수(`--acc-hi`·`--acc-mid`·`--acc-lo`·`--acc-ink-light`)
    pub vars: Vec<(&'static str, String)>,
}

impl Default for Look {
    fn default() -> Self {
        look_from(&app_colors::ColorFile::default())
    }
}

impl Look {
    /// 화면(`page_init.js` 시작 스크립트·`__setLook`)에 주는 값
    pub fn to_json(&self) -> Value {
        json!({ "theme": self.theme, "vars": self.vars.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<_, _>>() })
    }
}

/// 색 파일 내용 → 모습. 줄이 없거나 기본 mid 와 같으면 런처 기본색(`accent_for` 규칙).
pub fn look_from(file: &app_colors::ColorFile) -> Look {
    let acc = app_colors::accent_for(APP, app_colors::app_index(APP).and_then(|i| file.colors[i]));
    let hex = app_colors::to_hex;
    let mut vars = vec![("--acc-hi", hex(acc.acc_hi)), ("--acc-mid", hex(acc.b)), ("--acc-lo", hex(acc.acc_lo)), ("--acc-ink-light", hex(app_colors::ink_on_light(acc.b)))];
    let light = file.theme_of(APP) == Theme::Light;
    // 막대 아이콘(노트·패드·허브)의 고리·띠 색 — 각 앱 탭이 쓰는 자기 대표색(색 파일 자기 줄, 없으면 앱 기본색)에서 뽑는다(R0737). 껍데기 자체 화면에만 입힌다.
    // 밝게 테마에선 판도 밝아지므로(bar.css 가 판을 --plate-a·b 로 칠함) 대표색을 짙게 눌러 대비를 맞춘다(사용자 2026-12-09 C안): 가운데 = b×0.8, 고리 밝은 끝 = 가운데×0.85, 짙은 끝 = 가운데×0.45, 띠 밝은 끝 = 가운데
    for (app, names) in ICON_VARS {
        let ac = app_colors::accent_for(app, app_colors::app_index(app).and_then(|i| file.colors[i]));
        let four = if light {
            let mid = scale(ac.b, 0.8);
            [scale(mid, 0.85), mid, scale(mid, 0.45), mid]
        } else {
            [ac.a, ac.b, ac.c, ac.hi]
        };
        for (name, c) in names.into_iter().zip(four) {
            vars.push((name, hex(c)));
        }
    }
    Look { theme: if light { "light" } else { "dark" }, vars }
}

/// 색을 검정 쪽으로 누른다(채널마다 × k, 반올림)
fn scale(c: [u8; 3], k: f64) -> [u8; 3] {
    c.map(|x| (f64::from(x) * k).round() as u8)
}

/// 막대 아이콘 색 변수 — 앱마다 (고리 밝은 끝·가운데·짙은 끝, 띠 밝은 끝). orca-ui `make_icons.py` 의 a·b·c·hi 와 같은 자리(`app_colors::Accent`)
const ICON_VARS: [(&str, [&str; 4]); 3] = [
    ("note", ["--ic-note-a", "--ic-note-b", "--ic-note-c", "--ic-note-hi"]),
    ("pad", ["--ic-pad-a", "--ic-pad-b", "--ic-pad-c", "--ic-pad-hi"]),
    ("hub", ["--ic-hub-a", "--ic-hub-b", "--ic-hub-c", "--ic-hub-hi"]),
];

/// 색 파일의 기본 자리(윈도 `%APPDATA%\Ergo`, 그 밖 `$XDG_CONFIG_HOME/ergo`) — 껍데기가 색 파일을 여는 곳은 여기 하나뿐이다.
pub(crate) fn path() -> Option<PathBuf> {
    app_colors::default_path()
}

/// 지금 색 파일에서 읽은 모습. 파일이 없거나 못 읽으면 기본(런처 기본색·어둡게).
pub fn read_look() -> Look {
    path().map_or_else(Look::default, |p| look_from(&app_colors::read_file_from(&p)))
}

/// 마지막으로 반영한 색 파일 수정 시각 — 창이 초점을 받을 때 바뀌었는지 보는 데 쓴다. (데스크톱만 — 폰은 `phone.rs` 가 자기 방식으로 본다)
#[cfg(desktop)]
#[derive(Default)]
pub struct ColorState(Mutex<Option<SystemTime>>);

#[cfg(desktop)]
impl ColorState {
    /// 지금 시각을 기록한다. 지난번과 다르면 true(= 다시 읽어야 한다).
    fn changed(&self, now: Option<SystemTime>) -> bool {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()), now) != now
    }

    /// 시작 때 읽을 모습을 정하고 수정 시각을 기록한다(`Shell::new` 가 이 값을 첫 모습으로 쓴다).
    pub fn load(&self) -> Look {
        self.changed(path().and_then(|p| app_colors::modified_of(&p)));
        read_look()
    }
}

/// 창이 초점을 받을 때 — 색 파일이 바뀌었으면 다시 읽어 껍데기 자체 화면에 입힌다. 시험 `--theme`(고정) 중이면 파일을 보지 않는다.
#[cfg(desktop)]
pub fn on_focus(app: &AppHandle) {
    let Some(st) = app.try_state::<ColorState>() else { return };
    if app.state::<crate::tabs::Shell>().look_pinned() || !st.changed(path().and_then(|p| app_colors::modified_of(&p))) {
        return;
    }
    crate::tabs::set_look(app, read_look());
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_colors::ColorFile;

    fn file(text: &str) -> ColorFile {
        // 시험은 병렬로 돈다 — 글 길이만으로 폴더를 가르면 같은 길이끼리 한 폴더를 쓰다 지우며 가끔 깨졌다(11-30 `cargo test --workspace` 1회 실패, 같은 시험 5회 재실행은 통과), 번호를 따로 매긴다
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let d = std::env::temp_dir().join(format!("ergo-designer-colors-test-{}-{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(app_colors::FILE_NAME);
        std::fs::write(&p, text).unwrap();
        let f = app_colors::read_file_from(&p);
        let _ = std::fs::remove_dir_all(&d);
        f
    }

    #[test]
    fn launcher_line_decides_theme_and_accent() {
        assert_eq!(look_from(&file("")).theme, "dark");
        assert_eq!(look_from(&file("# ergo app colors v1\nlauncher.theme=light\n")).theme, "light");
        // 다른 앱의 줄은 이 껍데기에 영향이 없다(앱별 테마 R0697)
        // (앱 줄의 대표색은 막대 아이콘 변수 `--ic-*` 에만 닿는다 — 껍데기 자기 색은 앞 네 변수)
        let other = look_from(&file("note.theme=light\nhub.theme=light\npad=#ff0000\n"));
        assert_eq!((other.theme, &other.vars[..4]), (Look::default().theme, &Look::default().vars[..4]));
        // 옛 공용 줄은 launcher 줄이 없을 때만
        assert_eq!(look_from(&file("theme=light\n")).theme, "light");
        assert_eq!(look_from(&file("theme=light\nlauncher.theme=dark\n")).theme, "dark");
    }

    #[test]
    fn accent_follows_launcher_and_default_is_the_launcher_default() {
        let d = look_from(&file(""));
        assert_eq!(d.vars[1].1, "#a7b0bd"); // 런처 기본 mid
        let l = look_from(&file("launcher=#ff5c8a\n"));
        assert_eq!(l.vars[1].1, "#ff5c8a");
        assert_ne!(l.vars, d.vars);
        assert_eq!(l.vars[3].1, app_colors::to_hex(app_colors::ink_on_light([0xff, 0x5c, 0x8a])));
        // 기본 mid 와 같은 줄은 기본 다섯 색(문서의 원래 색)을 그대로
        assert_eq!(look_from(&file("launcher=#a7b0bd\n")).vars, d.vars);
    }

    #[test]
    fn icon_colors_follow_each_app_line_not_the_launcher_line() {
        let get = |l: &Look, k: &str| l.vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()).unwrap();
        let d = look_from(&file(""));
        // 줄이 없으면 앱 기본색(orca-ui make_icons.py): 노트 파랑·패드 주황·허브 보라
        assert_eq!((get(&d, "--ic-note-b").as_str(), get(&d, "--ic-pad-b").as_str(), get(&d, "--ic-hub-b").as_str()), ("#2f86ff", "#ff8f2e", "#9b5cff"));
        assert_eq!(get(&d, "--ic-hub-a"), "#d7b5ff");
        assert_eq!(get(&d, "--ic-hub-hi"), "#eedfff");
        // 허브 줄만 바꾸면 허브 아이콘만 바뀐다 — 런처 줄(껍데기 자기 색)은 아이콘에 영향이 없다
        let h = look_from(&file("hub=#ff5c8a\n"));
        assert_eq!(get(&h, "--ic-hub-b"), "#ff5c8a");
        assert_ne!(get(&h, "--ic-hub-a"), get(&d, "--ic-hub-a"));
        assert_eq!(get(&h, "--ic-note-b"), get(&d, "--ic-note-b"));
        assert_eq!(get(&look_from(&file("launcher=#ff5c8a\n")), "--ic-hub-b"), get(&d, "--ic-hub-b"));
        // 밝게 테마는 판이 밝아지므로 아이콘 색을 짙게 누른다(C안): 허브 기본 #9b5cff × 0.8 = #7c4acc, 짙은 끝은 그 × 0.45
        let l = look_from(&file("hub.theme=light\nlauncher.theme=light\n"));
        assert_eq!(get(&l, "--ic-hub-b"), "#7c4acc");
        assert_eq!(get(&l, "--ic-hub-hi"), "#7c4acc");
        assert_eq!(get(&l, "--ic-hub-c"), "#38215c");
    }

    #[test]
    fn css_fallback_is_the_launcher_default() {
        let d = look_from(&file(""));
        let css = include_str!("../web/theme.css");
        for (name, hex) in &d.vars[..3] {
            assert!(css.contains(&format!("{name}: {hex};")), "theme.css 의 {name} 기본값이 런처 기본색 {hex} 와 다르다");
        }
    }
}
