//! 밝게·어둡게 공유(사용자 2026-12-04 "밝게 어둡게는 이제 디자이너 내에서 모두 공유하자") — 디자이너 안 어느 화면(노트·패드·허브 탭)에서 테마를 바꾸든 모든 탭과 껍데기가 곧바로 같은 테마가 된다.
//! 색 파일 약속(`ergo-common` `app_colors` v3, R0697)은 앱마다 테마 줄이 따로라(`note.theme`·`pad.theme`·`hub.theme`·`launcher.theme`) 약속 파일은 고치지 않고 여기서 네 줄을 같은 값으로 맞춘다.
//! 대표색 줄은 앱마다 그대로 따로다(테마만 공유). 단독 앱(노트·패드·허브를 따로 실행)의 동작은 바뀌지 않는다 — 그쪽 플러그인은 알림을 하나 더 보낼 뿐 듣는 이가 없다.
//!
//! **공유 값**: 디자이너가 마지막으로 맞춘 테마를 기억한다([`Shared`] — 그때 네 줄이 어떻게 읽혔는지도). 밖이 색 파일을 바꿔 네 줄 가운데 그 값과 다른 줄이 생기면 그 다른 값(두 값뿐이다)이 새 공유 값이 된다([`decide`]) —
//! 어느 줄이 바뀌었든(껍데기 줄이든 앱 줄이든) 같다. 시작 때는 기억한 값이 없어 `launcher.theme`(없으면 약속의 읽기 규칙)을 마지막 값으로 본다 — 그래서 디자이너를 끈 동안 단독 앱에서 고른 테마(다른 줄)가 이긴다.
//! 흐름: ① 탭의 테마 쓰기 명령(`plugin:<앱>|app_theme_set`)이 성공하면 그 플러그인이 `ergo-theme-set`(`{app, theme}`)를 앱 전체에 알린다 → [`listen`] 이 받아 [`share`]: 네 줄을 맞추고([`set_all`] — 이미 같은 줄은 건드리지 않는다)
//! 모든 화면에 곧바로 다시 읽게 한다([`refresh_all`]). ② 시작([`startup`], 단일 실행 확인 뒤 `setup` 에서)·창이 초점을 받을 때([`on_focus`])는 밖의 변경을 같은 규칙으로 맞춘다.
//! **쓰기가 안 되면**(읽기 전용 폴더 등) 오류는 남기고 모든 탭과 껍데기에 같은 테마를 메모리로 입힌다([`apply_memory`] — 파일은 그대로). 시작 때 못 쓴 것은 [`after_start`] 와 첫 초점에서 입힌다.
//! 한계: 거의 동시에 서로 다른 탭에서 바꾸면 나중에 처리된 쪽이 이긴다(경쟁은 고치지 않았다 — 결함 찾기 5번). 쓰기가 안 되는 동안 나중에 처음 열린 탭은 자기 줄을 읽어 열리고 다음 초점·알림 때 맞는다.
use crate::tabs::tab_label;
use ergo_common::app_colors::{self as ac, ColorFile, Theme};
use serde_json::Value;
use std::{
    io,
    path::Path,
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
};
use tauri::{AppHandle, Listener, Manager};

/// 테마를 같이 쓰는 줄 넷(색 파일 `APPS` 중 디자이너가 품은 것 — `viewer` 는 R0726 으로 디자이너에서 뺐다)
pub const SHARED: [&str; 4] = ["note", "pad", "hub", "launcher"];
/// 시작 때 기준이 되는 줄(껍데기 자체 줄 — 런처가 은퇴하고 통합 앱이 그 자리를 잇는다, `colors.rs`)
const MASTER: &str = crate::colors::APP;
/// 노트·패드·허브 플러그인이 테마 쓰기 성공 뒤 보내는 알림 이름 — 세 플러그인의 `THEME_SET_EVENT` 와 같은 글자(아래 시험이 대조)
pub const EVENT: &str = "ergo-theme-set";

/// 같이 쓰는 줄이 모두 `theme` 이도록 어긋난 줄만 고쳐 쓴다(어둡게도 `<앱>.theme=dark` 로 명시). 돌려줌: 파일을 고쳤나. 다른 줄(대표색·옛 공용 `theme=`·모르는 줄)은 그대로 — 쓰기는 약속 파일이 한다.
pub fn set_all(path: &Path, theme: Theme) -> io::Result<bool> {
    let file = ac::read_file_from(path);
    let mut wrote = false;
    for app in SHARED.into_iter().filter(|a| file.theme_of(a) != theme) {
        ac::write_theme_to(path, app, theme)?;
        wrote = true;
    }
    Ok(wrote)
}

/// 네 줄이 지금 읽히는 값(차례는 [`SHARED`])
fn four(file: &ColorFile) -> [Theme; 4] {
    SHARED.map(|a| file.theme_of(a))
}

/// 그 앱 줄이 내는 의견: 자기 줄 → 옛 공용 `theme=` 줄 → 없음. 줄이 없는 앱은 어둡게로 읽히지만 "어둡게로 하겠다"는 의견은 아니다 — 시작 때 껍데기 줄만 있는 옛 파일이 어둡게로 뒤집히지 않게 의견만 센다.
fn opinion(file: &ColorFile, app: &str) -> Option<Theme> {
    ac::app_index(app).and_then(|i| file.themes[i]).or(file.shared_theme)
}

fn other(t: Theme) -> Theme {
    if t == Theme::Light { Theme::Dark } else { Theme::Light }
}

/// 디자이너가 마지막으로 맞춘 공유 값과, 그때(쓰기를 마친 뒤) 네 줄이 읽힌 값. `seen` 이 지금과 같으면 밖의 변경이 없다는 뜻이다(쓰기가 안 되어 어긋난 채인 경우에도 같은 판정을 되풀이해 뒤집지 않게).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shared {
    theme: Theme,
    seen: [Theme; 4],
}

/// 지금 색 파일을 보고 정한 공유 값. 기억이 없으면(시작) `launcher.theme` 을 마지막 값으로 보고, 있으면 그 값을 마지막 값으로 본다 —
/// 네 줄 가운데 마지막 값과 다른 의견([`opinion`])의 줄이 있으면 반대 값이 새 공유 값이고, 없으면 마지막 값 그대로. 기억한 뒤 네 줄이 그대로면(`seen`) 바뀐 것이 없다.
fn decide(mem: Option<&Shared>, file: &ColorFile) -> Theme {
    let now = four(file);
    let last = match mem {
        Some(m) if m.seen == now => return m.theme,
        Some(m) => m.theme,
        None => file.theme_of(MASTER),
    };
    if SHARED.iter().any(|a| opinion(file, a).is_some_and(|t| t != last)) { other(last) } else { last }
}

/// 네 줄을 `theme` 으로 맞추고(쓰기), 기억한다. 돌려줌: (쓰기 결과, 맞춘 뒤 파일이 정말 그 값으로 읽히나). 쓰기가 실패하면 파일에서 읽은 그대로를 `seen` 으로 기억한다.
fn commit(path: &Path, mem: &mut Option<Shared>, theme: Theme) -> (io::Result<bool>, bool) {
    let wrote = set_all(path, theme);
    let seen = four(&ac::read_file_from(path));
    *mem = Some(Shared { theme, seen });
    (wrote, seen == [theme; 4])
}

/// 밖의 변경까지 보고 공유 값을 정해 맞춘다([`decide`] → [`commit`]). 돌려줌: (공유 값, 쓰기 결과, 파일이 맞았나)
fn reconcile(path: &Path, mem: &mut Option<Shared>) -> (Theme, io::Result<bool>, bool) {
    let theme = decide(mem.as_ref(), &ac::read_file_from(path));
    let (wrote, agreed) = commit(path, mem, theme);
    (theme, wrote, agreed)
}

/// 알림 글(`{"app":…,"theme":"dark"|"light"}`)에서 테마. 두 값 말고는 None(깨진 글을 받아 파일을 고치지 않는다).
fn theme_of_payload(payload: &str) -> Option<Theme> {
    match serde_json::from_str::<Value>(payload).ok()?["theme"].as_str()? {
        "dark" => Some(Theme::Dark),
        "light" => Some(Theme::Light),
        _ => None,
    }
}

/// 공유 값 기억 겸 자물쇠 — 탭 둘이 거의 동시에 바꿔도 파일 쓰기와 다시 읽기가 뒤섞이지 않게(나중에 처리된 쪽이 이긴다)
static MEM: Mutex<Option<Shared>> = Mutex::new(None);
/// 마지막으로 처리한 색 파일 고친 시각(바깥 `None` = 아직 안 처리) — 창이 초점을 받을 때 파일이 그대로면 읽지도 다시 칠하지도 않고 돌아가게(기준판 방식). `MEM` 을 잡은 채로만 만진다.
static STAMP: Mutex<Option<Option<std::time::SystemTime>>> = Mutex::new(None);
/// 시험 실행(`--bench`·`--smoke-update`·`--state-probe`)인가
static TEST_RUN: AtomicBool = AtomicBool::new(false);

/// 시험 실행임을 알린다(`main`) — 시험은 진짜 색 파일을 스스로(시작·초점에) 고치지 않는다([`may_touch`])
pub fn set_test_run() {
    TEST_RUN.store(true, Ordering::SeqCst);
}

/// 시험 실행인가(`set_test_run` 을 불렀나) — 설정 파일 같은 다른 진짜 자리도 시험이 건드리지 않게 가를 때 쓴다
pub fn is_test_run() -> bool {
    TEST_RUN.load(Ordering::SeqCst)
}

/// 진짜 사용자 색 파일 자리인가 — 리눅스는 `~/.config/ergo`(`XDG_CONFIG_HOME` 을 돌리면 아니다), 윈도는 시험이 `APPDATA` 를 경로에 `colors-test` 가 든 폴더로 돌린다(`bench.rs` 와 같은 약속)
fn is_real_default(p: &Path) -> bool {
    if cfg!(windows) {
        !p.to_string_lossy().contains("colors-test")
    } else {
        std::env::var_os("HOME").map(|h| Path::new(&h).join(".config").join("ergo").join(ac::FILE_NAME)).as_deref() == Some(p)
    }
}

/// 스스로(알림 없이) 색 파일을 맞춰도 되나 — 시험 실행이 진짜 색 파일을 건드리지 않게
fn may_touch(path: &Path) -> bool {
    !TEST_RUN.load(Ordering::SeqCst) || !is_real_default(path)
}

fn lock() -> std::sync::MutexGuard<'static, Option<Shared>> {
    MEM.lock().unwrap_or_else(|e| e.into_inner())
}

/// 시작 때(단일 실행 확인 뒤 `setup` 맨 앞, 탭이 켜지기 전): 네 줄을 맞춘다 — 기억이 없으니 `launcher.theme`(읽기 규칙)이 마지막 값이고, 다른 줄이 있으면 그 값이 이긴다.
/// 파일을 고쳤으면 플러그인들이 이미 담아 둔 값(허브는 플러그인 초기화 때 테마·고친 시각을 메모리에 담는다)을 다시 읽게 한다 — 첫 초점 전에 화면이 값을 읽어도 맞게.
/// 쓰지 못해도 시작은 계속한다(오류만 남기고, 화면은 [`after_start`]·[`on_focus`] 가 메모리로 맞춘다). 돌려줌: 정한 공유 값(시험 실행이 건너뛰면 None) — 껍데기 첫 모습이 쓴다.
pub fn startup(app: &AppHandle) -> Option<Theme> {
    let path = ac::default_path().filter(|p| may_touch(p))?;
    let (theme, wrote, _) = reconcile(&path, &mut lock());
    match wrote {
        Ok(true) => {
            ergo_hub_plugin::accent::refresh_now(app);
            ergo_pad_plugin::brand::on_focus(app);
            refresh_note(app);
        }
        Ok(false) => {}
        Err(e) => eprintln!("테마 공유: 시작 때 색 파일을 맞추지 못했다 — {e}"),
    }
    Some(theme)
}

/// 껍데기 첫 모습에 입힐 테마 이름("dark"|"light")
pub fn look_name(theme: Theme) -> &'static str {
    if theme == Theme::Light { "light" } else { "dark" }
}

/// 탭들이 시작된 뒤: 시작 때 못 쓴 것이 있으면 메모리로 입힌다.
pub fn after_start(app: &AppHandle) {
    let m = lock();
    memory_if_diverged(app, &m);
}

/// 시험이 창 초점 처리를 막았나 — 시작 맞추기만으로 화면이 맞는지(초점 처리기가 덮어 주지 않는지) 보려고(`--bench-theme-share`)
static IGNORE_WINDOW_FOCUS: AtomicBool = AtomicBool::new(false);

/// 시험용: 실제 창 초점 사건을 무시한다(시험이 [`on_focus`] 를 직접 부를 때만 처리).
pub fn ignore_window_focus() {
    IGNORE_WINDOW_FOCUS.store(true, Ordering::SeqCst);
}

/// 실제 창 초점 사건(`tabs.rs`)의 문 — 시험이 막았으면 돌아간다. 나머지는 [`on_focus`].
pub fn on_window_focus(app: &AppHandle) {
    if !IGNORE_WINDOW_FOCUS.load(Ordering::SeqCst) {
        on_focus(app);
    }
}

/// 창이 초점을 받을 때(`tabs.rs`): 밖이 바꾼 테마 줄을 같은 규칙으로 맞추고, 모든 화면이 색 파일을 다시 읽게 한다. 못 맞춘 채면 메모리로 입힌다.
pub fn on_focus(app: &AppHandle) {
    let mut m = lock();
    let stamp_now = ac::default_path().map(|p| ac::modified_of(&p));
    if stamp_now.is_some() && *stamp_guard() == stamp_now {
        return; // 지난번 처리한 뒤 색 파일이 그대로 — 읽지 않고 다시 칠하지도 않는다(쓸 수 없는 상태의 메모리 입히기도 여기서 멈춘다)
    }
    if let Some(path) = ac::default_path().filter(|p| may_touch(p)) {
        if let (_, Err(e), _) = reconcile(&path, &mut m) {
            eprintln!("테마 공유: 초점 때 색 파일을 맞추지 못했다 — {e}");
        }
    }
    refresh_all(app, false);
    memory_if_diverged(app, &m); // 다시 읽은 모습(파일)을 공유 값으로 덮는다 — 쓰기가 안 되는 동안 갈라지지 않게
    mark_stamp(); // 맞추며 고친 시각까지 처리한 것으로
}

fn stamp_guard() -> std::sync::MutexGuard<'static, Option<Option<std::time::SystemTime>>> {
    STAMP.lock().unwrap_or_else(|e| e.into_inner())
}

/// 지금 색 파일의 고친 시각을 처리한 것으로 기억한다
fn mark_stamp() {
    if let Some(p) = ac::default_path() {
        *stamp_guard() = Some(ac::modified_of(&p));
    }
}

/// 모든 탭·껍데기가 `theme` 가 되게 한다: 색 파일 네 줄을 맞추고 곧바로 다시 읽게 한다. 못 맞추면 메모리로.
pub fn share(app: &AppHandle, theme: Theme) {
    let mut m = lock();
    if let Some(path) = ac::default_path() {
        if let (Err(e), _) = commit(&path, &mut m, theme) {
            eprintln!("테마 공유: 색 파일을 맞추지 못했다 — {e}");
        }
    }
    refresh_all(app, true);
    memory_if_diverged(app, &m);
    mark_stamp();
}

/// 설정 탭이 테마를 바꾼다 — 읽기·쓰기·확인을 잠금 안에서 한 덩어리로(두 번 거의 동시에 눌러도 섞이지 않는다). 파일이 새 테마로 읽히지 않으면(쓰기 실패) 모든 화면을 이전 테마로 확실히 되돌리고 Err(R0746 결함 찾기 8·2회차 2·7).
pub fn share_or_revert(app: &AppHandle, theme: Theme) -> Result<(), String> {
    let mut m = lock();
    let Some(path) = ac::default_path() else {
        return Err("색 파일 자리를 찾지 못해 테마를 저장하지 못했어요. 화면은 그대로 두었어요.".into());
    };
    let old = ac::read_file_from(&path).theme_of(crate::colors::APP);
    let (wrote, agreed) = commit(&path, &mut m, theme);
    if agreed {
        refresh_all(app, true);
        memory_if_diverged(app, &m);
        mark_stamp();
        return Ok(());
    }
    if let Err(e) = wrote {
        eprintln!("테마 공유: 색 파일을 맞추지 못했다 — {e}");
    }
    // 저장하지 못했다 — 기억(공유 값)을 이전 테마로 돌리고 화면은 메모리로 확실히 입힌다(파일은 쓸 수 없으니 읽기에 맡기지 않는다)
    let _ = commit(&path, &mut m, old);
    refresh_all(app, true);
    apply_memory(app, old);
    mark_stamp();
    Err("테마를 저장하지 못했어요 — 색 파일을 쓸 수 없는 상태예요. 화면은 이전 테마로 되돌렸어요.".into())
}

fn memory_if_diverged(app: &AppHandle, m: &Option<Shared>) {
    let (Some(s), Some(path)) = (m, ac::default_path()) else { return };
    if four(&ac::read_file_from(&path)) != [s.theme; 4] {
        apply_memory(app, s.theme);
    }
}

/// 파일은 그대로 두고 모든 탭과 껍데기에 `theme` 를 메모리로 입힌다(쓰기가 안 될 때) — 대표색은 파일 값 그대로.
pub fn apply_memory(app: &AppHandle, theme: Theme) {
    let Some(path) = ac::default_path() else { return };
    let mut file = ac::read_file_from(&path);
    for a in SHARED {
        if let Some(i) = ac::app_index(a) {
            file.themes[i] = Some(theme);
        }
    }
    ergo_pad_plugin::brand::announce_theme(app, theme);
    ergo_hub_plugin::accent::announce_theme(app, theme);
    push_note(app, &ergo_note_plugin::note_color::colors_json(&file));
    if !app.state::<crate::tabs::Shell>().look_pinned() {
        crate::tabs::set_look(app, crate::colors::look_from(&file));
    }
}

/// 모든 화면에 색 파일을 다시 읽게 한다. 각자 색 파일의 고친 시각이 바뀌었을 때만 읽고 알리므로(안 바뀌었으면 아무 일 없다) 여러 번 불러도 싸다.
/// `hub_now`: 허브는 곧바로 읽는다(알림 뒤) / 아니면 따로 돈다(초점 처리 — 창 이벤트가 파일 확인을 붙들지 않게).
fn refresh_all(app: &AppHandle, hub_now: bool) {
    ergo_pad_plugin::brand::on_focus(app); // 패드 탭 — `app-colors-changed`
    if hub_now {
        ergo_hub_plugin::accent::refresh_now(app); // 허브 탭 — `appcolor:changed`
    } else {
        ergo_hub_plugin::accent::on_focus(app);
    }
    refresh_note(app); // 노트 탭 — 화면의 `__setAppColors`
    crate::colors::on_focus(app); // 껍데기 자체 화면(막대·설정) — 시험 `--theme` 고정 중이면 건너뜀
}

/// 노트 탭 화면에 새 값을 `eval` 로 밀어 넣는다(`__setLook` 과 같은 꼴 — 노트 탭 웹뷰에 이벤트 듣기 권한을 주지 않는다). 탭이 아직 안 열렸으면 아무 일 없다(열릴 때 파일을 읽는다).
fn push_note(app: &AppHandle, colors: &Value) {
    if let Some(wv) = app.get_webview(&tab_label("note")) {
        let _ = wv.eval(format!("window.__setAppColors && window.__setAppColors({colors})"));
    }
}

/// 노트 탭에 색 파일이 바뀐 것을 알린다 — 노트 단독판은 창이 초점을 받을 때 `app-color` 를 보내 주지만(src-tauri `tray.rs`) 껍데기에는 그 일을 하는 곳이 없었다. 고친 시각이 바뀌었을 때만.
pub fn refresh_note(app: &AppHandle) {
    let (Ok(path), Some(st)) = (ergo_note_plugin::note_color::color_path(), app.try_state::<ergo_note_plugin::note_color::ColorState>()) else { return };
    if st.changed(ac::modified_of(&path)) {
        push_note(app, &ergo_note_plugin::note_color::colors_at(&path));
    }
}

/// 플러그인의 테마 알림을 듣는다(setup 에서 한 번). 알림을 낸 스레드에서 그대로 처리한다 — 거의 동시에 온 알림이 뒤바뀌지 않게.
pub fn listen(app: &AppHandle) {
    let h = app.clone();
    app.listen(EVENT, move |e| {
        if let Some(theme) = theme_of_payload(e.payload()) {
            share(&h, theme);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 시험마다 새 임시 폴더의 색 파일 자리(진짜 색 파일은 건드리지 않는다). 버려질 때 폴더째 지운다.
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(text: Option<&str>) -> Scratch {
            static N: AtomicUsize = AtomicUsize::new(0);
            let d = std::env::temp_dir().join(format!("ergo-designer-theme-share-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
            std::fs::create_dir_all(&d).unwrap();
            let p = d.join(ac::FILE_NAME);
            if let Some(t) = text {
                std::fs::write(&p, t).unwrap();
            }
            Scratch(p)
        }
        fn themes(&self) -> Vec<Theme> {
            let f = ac::read_file_from(&self.0);
            SHARED.iter().map(|a| f.theme_of(a)).collect()
        }
        fn text(&self) -> String {
            std::fs::read_to_string(&self.0).unwrap_or_default()
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    #[test]
    fn set_all_writes_the_four_lines_and_keeps_everything_else() {
        let s = Scratch::new(Some("# ergo app colors v1\nnote=#ff5c8a\nviewer.theme=light\nhub.theme=light\nfuture-key=1\ntheme=dark\npad.theme=dark\n"));
        assert!(set_all(&s.0, Theme::Light).unwrap());
        assert_eq!(s.themes(), vec![Theme::Light; 4]);
        let t = s.text();
        // 네 줄 모두 명시(어둡게도 줄로 쓴다), 대표색·viewer 줄·모르는 줄·옛 공용 줄은 그대로
        for l in ["note.theme=light", "pad.theme=light", "hub.theme=light", "launcher.theme=light", "note=#ff5c8a", "viewer.theme=light", "future-key=1", "theme=dark"] {
            assert!(t.lines().any(|x| x == l), "{l} 줄이 없다:\n{t}");
        }
        assert!(set_all(&s.0, Theme::Dark).unwrap());
        assert_eq!(s.themes(), vec![Theme::Dark; 4]);
        assert!(s.text().contains("launcher.theme=dark") && s.text().contains("viewer.theme=light"));
    }

    #[test]
    fn set_all_touches_nothing_when_the_lines_already_agree() {
        let s = Scratch::new(Some("# ergo app colors v1\nnote.theme=light\npad.theme=light\nhub.theme=light\nlauncher.theme=light\n"));
        let before = ac::modified_of(&s.0);
        assert!(!set_all(&s.0, Theme::Light).unwrap());
        assert_eq!(ac::modified_of(&s.0), before, "같은 값이면 파일을 다시 쓰지 않는다");
        // 줄이 없어도 옛 공용 줄이 같은 값으로 읽히게 하면 어긋남이 아니다
        let legacy = Scratch::new(Some("theme=light\n"));
        assert!(!set_all(&legacy.0, Theme::Light).unwrap());
        assert_eq!(legacy.text(), "theme=light\n");
        // 파일이 없고 어둡게로 맞추면 만들지 않는다
        let none = Scratch::new(None);
        assert!(!set_all(&none.0, Theme::Dark).unwrap());
        assert!(!none.0.exists());
    }

    /// 시작: 기억 없이 맞춘다 → (공유 값, 파일이 맞았나)
    fn start(s: &Scratch) -> (Theme, bool) {
        let (t, w, agreed) = reconcile(&s.0, &mut None);
        w.unwrap();
        (t, agreed)
    }

    #[test]
    fn startup_takes_launcher_as_last_value_and_a_differing_line_wins() {
        // 껍데기 줄(마지막 값)이 밝게, 다른 줄이 어둡게 → 다른 줄(어둡게)이 이긴다(디자이너를 끈 동안 단독 앱에서 고른 값이 산다)
        let a = Scratch::new(Some("launcher.theme=light\nnote.theme=dark\npad.theme=dark\n"));
        assert_eq!(start(&a), (Theme::Dark, true));
        assert_eq!(a.themes(), vec![Theme::Dark; 4]);
        // 껍데기 줄 어둡게 + 다른 줄 밝게 → 밝게
        let b = Scratch::new(Some("launcher.theme=dark\nnote.theme=light\npad.theme=light\nhub.theme=light\n"));
        assert_eq!(start(&b), (Theme::Light, true));
        assert_eq!(b.themes(), vec![Theme::Light; 4]);
        // 줄 하나만 다르면 그 줄이 이긴다(어느 앱이든)
        for odd in ["note", "pad", "hub"] {
            let c = Scratch::new(Some(&format!("launcher.theme=dark\nnote.theme=dark\npad.theme=dark\nhub.theme=dark\n{odd}.theme=light\n")));
            assert_eq!(start(&c).0, Theme::Light, "{odd}");
            assert_eq!(c.themes(), vec![Theme::Light; 4]);
        }
        // 껍데기 줄이 없으면 읽기 규칙(옛 공용 줄)이 마지막 값 — 자기 줄이 다른 앱이 이긴다
        let d = Scratch::new(Some("theme=light\nhub.theme=dark\n"));
        assert_eq!(start(&d).0, Theme::Dark);
        assert_eq!(d.themes(), vec![Theme::Dark; 4]);
        // 어긋남이 없으면 그대로(옛 공용 줄만 밝게면 모두 밝게로 읽혀 줄을 쓰지 않는다)
        let e = Scratch::new(Some("theme=light\n"));
        assert_eq!(start(&e), (Theme::Light, true));
        assert_eq!(e.text(), "theme=light\n");
        // 껍데기 줄만 있는 옛 파일: 줄이 없는 앱은 의견이 없다 → 밝게 그대로, 네 줄을 밝게로 쓴다
        let g = Scratch::new(Some("# ergo app colors v1\nlauncher.theme=light\n"));
        assert_eq!(start(&g), (Theme::Light, true));
        assert_eq!(g.themes(), vec![Theme::Light; 4]);
        // 줄이 하나도 없으면 어둡게 — 파일을 만들지 않는다
        let f = Scratch::new(None);
        assert_eq!(start(&f), (Theme::Dark, true));
        assert!(!f.0.exists());
    }

    #[test]
    fn focus_follows_an_outside_change_of_any_single_line() {
        // 디자이너가 맞춘 공유 값(어둡게)을 기억한 뒤 밖이 한 줄만 바꾼다: 껍데기 줄이든 앱 줄이든 같은 규칙
        for line in SHARED {
            for from in [Theme::Dark, Theme::Light] {
                let v = if from == Theme::Light { "light" } else { "dark" };
                let s = Scratch::new(Some(&format!("note.theme={v}\npad.theme={v}\nhub.theme={v}\nlauncher.theme={v}\nhub=#ff5c8a\n")));
                let mut mem = None;
                assert_eq!(reconcile(&s.0, &mut mem).0, from);
                ac::write_theme_to(&s.0, line, other(from)).unwrap(); // 단독 앱·런처 같은 바깥이 그 줄만 고쳤다
                let (t, w, agreed) = reconcile(&s.0, &mut mem);
                assert_eq!((t, w.unwrap(), agreed), (other(from), true, true), "{line} from {from:?}");
                assert_eq!(s.themes(), vec![other(from); 4]);
                assert_eq!(ac::read_file_from(&s.0).colors[ac::app_index("hub").unwrap()], ac::parse_hex("#ff5c8a"), "대표색 줄은 그대로");
                // 바뀐 것이 없으면 다시 뒤집히지 않는다
                assert_eq!(reconcile(&s.0, &mut mem).0, other(from));
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_color_file_keeps_the_decision_and_does_not_flip_on_every_focus() {
        use std::os::unix::fs::PermissionsExt;
        let s = Scratch::new(Some("launcher.theme=dark\nnote.theme=dark\npad.theme=light\nhub.theme=dark\n"));
        let dir = s.0.parent().unwrap().to_path_buf();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let can_write = std::fs::File::create(dir.join("probe")).is_ok(); // 루트 등은 막히지 않는다 — 그러면 시험하지 않는다
        if !can_write {
            let before = s.text();
            let mut mem = None;
            let (t, w, agreed) = reconcile(&s.0, &mut mem);
            assert_eq!(t, Theme::Light, "다른 줄(패드)이 이긴다");
            assert!(w.is_err() && !agreed, "쓰기는 실패하고 오류가 돌아온다");
            assert_eq!(s.text(), before, "파일은 그대로");
            // 같은 파일로 초점이 또 와도 결정이 뒤집히지 않는다(메모리로 입힌 값 그대로)
            assert_eq!(reconcile(&s.0, &mut mem).0, Theme::Light);
            assert_eq!(reconcile(&s.0, &mut mem).0, Theme::Light);
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(set_all(&s.0, Theme::Light).unwrap(), "권한을 돌려놓으면 쓰인다");
    }

    #[test]
    fn a_change_from_any_tab_reaches_every_line() {
        // 탭이 자기 줄만 쓰고(플러그인) → share 가 나머지를 맞추는(set_all) 흐름을 파일 수준에서: 어느 앱이 쓰든 네 줄이 같은 값이 된다
        for origin in SHARED {
            for to in [Theme::Light, Theme::Dark] {
                let from = if to == Theme::Light { "dark" } else { "light" };
                let s = Scratch::new(Some(&format!("# ergo app colors v1\nnote.theme={from}\npad.theme={from}\nhub.theme={from}\nlauncher.theme={from}\npad=#ff5c8a\n")));
                ac::write_theme_to(&s.0, origin, to).unwrap(); // 그 탭 플러그인의 `app_theme_set`
                assert!(set_all(&s.0, to).unwrap());
                assert_eq!(s.themes(), vec![to; 4], "{origin} → {to:?}");
                assert_eq!(ac::read_file_from(&s.0).colors[ac::app_index("pad").unwrap()], ac::parse_hex("#ff5c8a"), "대표색 줄은 그대로");
            }
        }
    }

    #[test]
    fn payload_only_accepts_the_two_themes() {
        assert_eq!(theme_of_payload(r#"{"app":"pad","theme":"light"}"#), Some(Theme::Light));
        assert_eq!(theme_of_payload(r#"{"app":"hub","theme":"dark"}"#), Some(Theme::Dark));
        for bad in ["", "light", r#"{"theme":"Light"}"#, r#"{"theme":"sepia"}"#, r#"{"theme":1}"#, r#"{"app":"note"}"#, "null"] {
            assert_eq!(theme_of_payload(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn event_name_is_the_same_in_all_three_plugins() {
        assert_eq!(ergo_note_plugin::THEME_SET_EVENT, EVENT);
        assert_eq!(ergo_pad_plugin::brand::THEME_SET_EVENT, EVENT);
        assert_eq!(ergo_hub_plugin::accent::THEME_SET_EVENT, EVENT);
        assert_eq!(MASTER, "launcher");
    }
}
