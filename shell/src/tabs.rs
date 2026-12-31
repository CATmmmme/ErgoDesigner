//! 탭: 한 창(main)에 웹뷰 여럿 — 막대(bar) 하나와 탭마다 하나(`tab-<id>`). 탭 목록은 tabs.json 한 곳.
//! 자료 길(R0714 (다)): 막대·모든 탭이 웹 환경(자료 폴더) 하나를 쓰고 그 폴더는 tabs.json 의 `data_of`(노트 옛 폴더). 탭끼리 저장소(IndexedDB·localStorage)는
//! 출처로 가른다 — 노트 탭만 앱 출처(`origin: "app"`, 옛 단독판과 같은 출처라 자료가 이어짐), 나머지는 껍데기 전용 출처(`ergoshell`)로 같은 내장 화면을 내준다.
//! 탭 웹뷰는 처음 열 때 만든다. 전환은 hide/show 이고 show 할 때 그 탭에 set_bounds 를 다시 건다
//! (윈도에서 숨은 채 창 크기가 바뀐 탭이 옛 크기로 나옴 — docs/탭방식-시험.md).
use crate::colors::Look;
use crate::report::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use tauri::{
    webview::WebviewBuilder, window::Color, AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Runtime, State, UriSchemeContext, Webview, WebviewUrl, Window,
    WindowBuilder, WindowEvent,
};

pub const MAIN: &str = "main";
pub const BAR: &str = "bar";
/// 막대 높이(논리 px) — 한 곳. 막대 웹 화면은 웹뷰 크기를 그대로 채운다. 막대는 탭 줄과 제목 줄을 한 줄로 합친 것이다(R0714 2차).
pub const BAR_H: f64 = 40.0;
/// 창 가장자리 여백(논리 px). 윈도 틀 없는 창은 tao 가 창 가장자리 띠(`WM_NCHITTEST` — 시스템 틀 두께 `SM_CXFRAME`, 100% 배율에서 4~8px)에서만 크기 조절 끌기를 받는데
/// 자식 웹뷰가 그 띠를 덮으면 웹뷰가 마우스를 먼저 받는다. 그래서 웹뷰를 이 폭만큼 안쪽으로 들여 창이 직접 받게 한다(최대화·전체화면에서는 0). 리눅스는 가장자리 끌기가 없어 0.
pub const EDGE: f64 = if cfg!(windows) { 5.0 } else { 0.0 };
/// 창 바탕색(웹뷰 둘레 여백) — 테마 판마다. 값은 `web/theme.css` 의 `--bg`.
/// 창 바깥 모서리 반지름(px) — 사용자 2026-12-05(크롬 창 왼쪽 위 예시: 창 R·가장자리에서 단추까지·단추 R 이 모두 6~8): 창 바깥 8 · 칸 사이 8 · 칸 R 8.
/// 단독판(노트·허브·패드)은 옛 값(칸 24 + 사이 8 = 32) 그대로 두고, 탭 안에서만 `CELL_R` 로 덮는다(`page_init.js`).
pub const WIN_R: f64 = 8.0;
/// 칸 모서리 반지름(px) — 껍데기 자체 화면은 `web/theme.css` 의 `--loop-r`(같은 값), 앱 탭(노트·패드·허브)은 시작 스크립트가 `--loop-r`(노트·패드)·`--r-pane`(허브)을 이 값으로 덮는다.
pub const CELL_R: f64 = 8.0;
const WIN_BG_DARK: Color = Color(12, 13, 17, 255);
const WIN_BG_LIGHT: Color = Color(216, 219, 225, 255);

/// 웹뷰를 만들 때 깔 바탕 — 첫 그림이 그려지기 전에 비치는 색이 흰색(WebKitGTK 기본)이 아니라 테마 바탕이게 한다(흰 번쩍임 막기, R0721). 어둡게·밝게 둘 다 `web/theme.css` 의 `--bg`.
/// 윈도도 처음에는 이 불투명 바탕으로 만들고, 화면이 '준비'를 알리면(`page_report`) 투명으로 바꾼다(`see_through`) — 창 모서리를 둥글게 자르려면 웹뷰가 투명이어야 하지만
/// 처음부터 투명이면 첫 그림 전 한두 프레임 동안 투명한 창 뒤(바탕 화면)가 탭 자리 전체에 비친다(2026-12-02 윈도 11 가상 머신: 탭을 처음 열 때마다 30~80 ms, 어둡게·밝게 둘 다).
/// 준비 전 잠깐은 아래 모서리가 바탕색으로 각진다. 웹뷰 바탕은 wry 가 만들 때(`ICoreWebView2ControllerOptions3`)와 뒤에(`ICoreWebView2Controller2::put_DefaultBackgroundColor`) 같은 값으로 건다.
/// 같은 일로 WebView2 추가 인자도 여기서 건다(`WEBVIEW_ARGS`) — 막대·탭 웹뷰를 만드는 두 곳이 모두 이 함수를 거친다.
fn with_base<R: tauri::Runtime>(b: WebviewBuilder<R>, light: bool) -> WebviewBuilder<R> {
    b.background_color(if light { WIN_BG_LIGHT } else { WIN_BG_DARK }).additional_browser_args(WEBVIEW_ARGS)
}

/// WebView2 추가 인자 — 패드 단독판과 같은 값(`ergo_pad_plugin::WEBVIEW_ARGS`: WebRTC 가 프록시 밖으로 UDP 를 못 보내게 → 교재 틀 안 스크립트가 STUN 으로 바깥에 패킷을 보내는 길을 막는다).
/// WebView2 는 같은 사용자 자료 폴더를 쓰는 웹뷰끼리 인자가 모두 같아야 한다 — 막대·모든 탭(노트·패드·허브·설정·찾기)과 패드 인쇄 창(`Options::browser_args`, main.rs)이 전부 이 값이다.
/// 웹뷰를 새로 만드는 곳을 늘리면 이 값을 거쳐야 한다(아래 시험이 소스에서 만드는 곳을 센다). 리눅스(WebKitGTK)는 이 인자를 무시한다.
pub const WEBVIEW_ARGS: &str = ergo_pad_plugin::WEBVIEW_ARGS;

/// 윈도: 첫 그림이 그려진 웹뷰의 바탕을 투명으로 — 막대·탭 화면이 `clip-path` 로 자른 둥근 모서리 밖이 창 뒤로 비친다(`with_base`). 그 밖은 할 일 없음(창 모서리가 각지다).
fn see_through<R: tauri::Runtime>(wv: &Webview<R>) {
    if cfg!(windows) {
        let _ = wv.set_background_color(Some(Color(0, 0, 0, 0)));
    }
}

const TABS_JSON: &str = include_str!("../tabs.json");
/// 껍데기 전용 출처의 체계: 리눅스 `ergoshell://localhost/…`, 윈도 `http://ergoshell.localhost/…`. 앱이 등록한 체계의 화면은 Tauri 가 '내 화면'(local)으로 보아 권한(capabilities)이 웹뷰 이름표로 그대로 걸린다.
pub const SHELL_SCHEME: &str = "ergoshell";

#[derive(Deserialize)]
struct Config {
    /// 웹 환경 하나의 자료 폴더 = 그 identifier 앱의 로컬 자료 폴더(`<로컬 자료 폴더>/<identifier>`). 노트 옛 단독판 폴더(`app.odyssey.notes`) — 옮겨 오지 않고 그 자리의 IndexedDB 를 그대로 본다.
    #[serde(default)]
    data_of: Option<String>,
    tabs: Vec<Tab>,
}

/// 탭 화면의 출처(IndexedDB·localStorage 가 갈리는 단위)
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// 껍데기 전용 출처(기본) — 노트 저장소가 보이지 않는다
    #[default]
    Shell,
    /// 앱 출처(`tauri://localhost`·윈도 `http://tauri.localhost`) — 옛 노트 단독판과 같은 출처
    App,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Tab {
    pub id: String,
    pub title: String,
    /// 앱이 싣는 화면 — frontendDist 안 경로(기본 `tabs/<id>.html`). 노트는 노트 저장소 web/ 을 빌드 때 `note/` 로 싣는다(build.rs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// 이 탭 화면의 출처. 노트만 `app`(옛 단독판과 같은 출처라 같은 자료 폴더의 노트 저장소가 이어진다), 나머지는 기본 `shell`.
    #[serde(default)]
    pub origin: Origin,
    /// 탭 막대 아이콘 — frontendDist 안 경로(앱 아이콘은 orca-ui `icons/*.svg` 그대로, 사용자 2026-11-30 "아이콘은 지금 것들 활용"; 막대가 인라인으로 넣어 색만 앱 대표색 변수로 칠한다, R0737). 없으면 글자만.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// '준비'를 알리는 때: 이 CSS 선택자에 맞는 요소가 문서에 생길 때(앱 화면이 그려진 때). 없으면 load 뒤 그림 틀 둘.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_selector: Option<String>,
    /// 막대 오른쪽(상태 점 뒤·창 단추 앞)에 아이콘 단추로 두는 탭(찾기 — R0726 3단계, 설정 톱니 — R0746 나1). 여는 길(`shell_switch_tab`)·화면 규칙은 다른 탭과 같다. 아이콘은 막대가 그린다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tool: bool,
    /// 막대에 단추를 두지 않는 탭(명령 팔레트 — 단축키로만 열린다, R0746 나3)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// 마지막 상태(열린 탭·보던 탭)에 적지 않는 '판' 탭 — 찾기·명령 팔레트 탭. 시작 때 이 탭으로 되살아나면 빈 화면이라 어색하다.
pub fn is_panel(id: &str) -> bool {
    id == crate::search::TAB || id == crate::palette::TAB
}

/// 설정 [화면·창]에서 끌 수 있는 탭 — 허브와 도구 탭은 끌 수 없다
pub const CAN_OFF: [&str; 2] = ["note", "pad"];

#[derive(Default)]
struct Live {
    /// 열린 탭(여는 순서 — 마지막 상태 기억이 그 순서로 되살린다)
    opened: Vec<String>,
    active: Option<String>,
    /// 마지막으로 본 앱 탭(도구 탭 — 찾기·팔레트·설정 — 이 아닌 탭). 찾기·팔레트의 Esc 가 돌아갈 곳(R0746 결함 찾기 2) — 찾기↔팔레트 둘 사이만 오가지 않게
    last_app: Option<String>,
    /// 찾기·팔레트를 열기 직전의 탭(마지막 앱 탭이 없으면 도구 탭이라도) — 찾기↔팔레트를 오가는 동안 그대로 지킨다
    before_panel: Option<String>,
}

impl Live {
    /// `id` 로 바꿀 때 부른다. 도구 탭이 아니면 '마지막 앱 탭'으로 적고, 찾기·팔레트로 가는 것이면 Esc 가 돌아갈 앱 탭을 돌려준다.
    fn switch_to(&mut self, tabs: &[Tab], id: &str) -> Option<String> {
        let is_tool = tabs.iter().any(|t| t.id == id && t.tool);
        let prev = self.active.replace(id.to_string());
        if !is_tool {
            self.last_app = Some(id.to_string());
        }
        if !is_panel(id) {
            return None;
        }
        // 판이 아닌 탭에서 판으로 올 때만 돌아갈 곳을 새로 정한다 — 마지막 앱 탭, 없으면 그 직전 탭(도구 탭이어도). 판→판은 그대로
        if !prev.as_deref().is_some_and(is_panel) {
            self.before_panel = self.last_app.clone().or(prev.filter(|p| p != id));
        }
        self.before_panel.clone()
    }
}

pub struct Shell {
    pub tabs: Vec<Tab>,
    /// tabs.json 의 `data_of`: 모든 웹뷰가 같이 쓰는 웹 자료 폴더(WebView2 사용자 데이터 폴더·WebKitGTK 자료 폴더)를 가리키는 앱 identifier
    data_of: Option<String>,
    /// `--profile`(시험용): 자료 폴더를 이 폴더로 바꾼다. 빈 폴더 `""` 는 껍데기 기본 폴더(옮겨 오지 않은 새 환경 — 실측 기준)
    profile: Option<PathBuf>,
    /// `--shared-origin`(시험용): 모든 탭을 앱 출처로 연다 — 출처로 가르기 시험의 대조(이때는 탭끼리 노트 저장소가 보여야 한다)
    shared_origin: bool,
    /// 처음 보일 탭(--first, 시험·실측용). 없으면 tabs.json 첫 탭.
    first: Option<String>,
    state: Mutex<Live>,
    /// 껍데기 자체 화면(막대·설정)의 모습 — 테마 판과 대표색. 색 파일 `launcher` 줄에서 읽고(`colors.rs`), 웹뷰를 만들 때 시작 스크립트로 붙으며, 바뀌면(`set_look`) 열린 화면에도 바로 붙는다
    look: Mutex<Look>,
    /// `--theme`(시험용)이 테마를 고정했다 — 색 파일이 바뀌어도 다시 읽지 않는다
    pinned: AtomicBool,
    /// 탭 만들기를 한 번에 하나로. 창 이벤트(주 스레드)는 이 자물쇠를 잡지 않는다 — add_child 가 주 스레드를 기다리는 동안 교착하지 않게.
    open_gate: Mutex<()>,
}

pub fn tab_label(id: &str) -> String {
    format!("tab-{id}")
}

impl Shell {
    /// `first`(`--first`, 시험용)는 없는 탭이면 오류, `tab`(`--tab`, 단독판이 껍데기를 띄우며 넘기는 인자)은 없는 탭이면 무시한다 — 둘 다 처음 보일 탭.
    pub fn new(profile: Option<PathBuf>, shared_origin: bool, first: Option<String>, tab: Option<String>, look: Look) -> Result<Shell, String> {
        let Config { data_of, tabs } = serde_json::from_str(TABS_JSON).map_err(|e| format!("tabs.json: {e}"))?;
        if let Some(bad) = first.as_ref().filter(|f| !tabs.iter().any(|t| &t.id == *f)) {
            return Err(format!("--first: 없는 탭 {bad}"));
        }
        let first = first.or_else(|| tab.filter(|t| tabs.iter().any(|x| &x.id == t)));
        Ok(Shell { tabs, data_of, profile, shared_origin, first, state: Mutex::default(), look: Mutex::new(look), pinned: AtomicBool::new(false), open_gate: Mutex::new(()) })
    }

    fn tab(&self, id: &str) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn first_id(&self) -> Option<String> {
        self.first.clone().or_else(|| self.tabs.first().map(|t| t.id.clone()))
    }

    /// 시작 때 스스로 열 수 있는 탭인가 — 판(찾기·팔레트)·없어진 탭·꺼 둔 탭(`off`)은 아니다
    pub fn can_start(&self, id: &str, off: &[String]) -> bool {
        !is_panel(id) && self.tab(id).is_some() && !off.iter().any(|o| o == id)
    }

    /// 찾기 탭을 닫고 열기 전 탭이 없을 때 돌아갈 탭(판이 아닌 탭)
    pub fn home_tab(&self, off: &[String]) -> Option<String> {
        self.first.clone().filter(|t| !is_panel(t)).or_else(|| self.tabs.iter().map(|t| t.id.clone()).find(|t| self.can_start(t, off)))
    }

    /// 처음 보일 탭: 실행 인자(`--first`·`--tab`)가 먼저(꺼 둔 탭이어도), 없으면 지난번에 보던 탭(찾기 탭·없어진 탭·꺼 둔 탭은 빼고), 그것도 없어졌으면(R0726 으로 뺀 탭 등) 기억한 열린 탭 중 아직 있는 첫 탭, 없으면 첫 탭
    pub fn start_tab(&self, saved_active: Option<&str>, saved_open: &[String], off: &[String]) -> Option<String> {
        self.first.clone()
            .or_else(|| saved_active.filter(|a| self.can_start(a, off)).map(str::to_owned))
            .or_else(|| saved_open.iter().find(|o| self.can_start(o, off)).cloned())
            .or_else(|| self.home_tab(off))
    }

    /// 처음 보일 탭 `first` 뒤에 숨은 채 되살릴 탭들(기억한 순서)
    fn revive_tabs(&self, first: &str, saved_open: Vec<String>, off: &[String]) -> Vec<String> {
        saved_open.into_iter().filter(|i| i != first && self.can_start(i, off)).collect()
    }

    /// 마지막 상태를 적을 자리: `--profile <폴더>`(시험용)가 있으면 그 폴더, 아니면 껍데기 자기 로컬 자료 폴더(`app.ergo.designer`). 노트 옛 폴더는 안 쓴다.
    pub fn state_dir(&self, app: &AppHandle) -> Option<PathBuf> {
        match &self.profile {
            Some(p) if !p.as_os_str().is_empty() => Some(p.clone()),
            _ => app.path().app_local_data_dir().ok(),
        }
    }

    /// 웹뷰(막대·탭 모두)의 자료 폴더: `--profile` 이 먼저(빈 값은 껍데기 기본 폴더 = None), 없으면 `data_of` 앱의 로컬 자료 폴더, 둘 다 없으면 None(껍데기 기본 폴더).
    pub fn data_dir(&self, app: &AppHandle) -> Option<PathBuf> {
        match &self.profile {
            Some(p) => Some(p.clone()).filter(|p| !p.as_os_str().is_empty()),
            None => app.path().local_data_dir().ok().zip(self.data_of.as_deref()).map(|(d, ident)| d.join(ident)),
        }
    }

    /// 탭 화면 주소
    fn url_of(&self, tab: &Tab) -> WebviewUrl {
        let page = tab.page.clone().unwrap_or_else(|| format!("tabs/{}.html", tab.id));
        page_url(if self.shared_origin { Origin::App } else { tab.origin }, &page)
    }

    /// 시작 때 색 파일에서 읽은 모습을 첫 모습으로 건다(`setup` — 단일 실행 확인과 테마 맞추기 뒤, 창을 만들기 전)
    pub fn init_look(&self, look: Look) {
        *self.look.lock().unwrap() = look;
    }

    pub fn look(&self) -> Look {
        self.look.lock().unwrap().clone()
    }

    /// `--theme` 로 테마를 고정했나(색 파일을 다시 읽지 않는다)
    pub fn look_pinned(&self) -> bool {
        self.pinned.load(Ordering::SeqCst)
    }

    pub fn shared_origin(&self) -> bool {
        self.shared_origin
    }

    pub fn active(&self) -> Option<String> {
        self.state.lock().unwrap().active.clone()
    }

    fn opened(&self) -> Vec<String> {
        self.state.lock().unwrap().opened.clone()
    }
}

/// 막대·탭 웹뷰 자리(논리 px) — 창 안쪽 크기에서 가장자리 여백(`EDGE`, 최대화·전체화면이면 0)을 뺀 것. 한 곳에서 정해 만들기·크기 바뀜·보이기·시험이 같이 쓴다.
pub struct Layout {
    pub bar: Rect,
    pub tab: Rect,
    /// 탭 웹뷰 크기(논리 px) — 시험이 웹뷰 안에서 잰 크기와 맞춘다
    pub tab_size: (f64, f64),
}

/// 창이 최대화됐나 — tao 가 크기 바뀜(WM_SIZE)에서 적어 두는 표시와 윈도가 지금 아는 상태(`IsZoomed`) 중 하나라도 참이면 참.
/// tao 의 표시는 창 상태 쪽 일(`set_outer_position` 등이 지우고 다시 맞추는 사이)과 겹치면 실제와 어긋나 남을 수 있는데, 그러면 최대화된 창에 보통 크기 자리(가장자리 여백·둥근 틀)가
/// 깔려 막대 둘레에 창 뒤가 비친다(R0714 제목줄 깨짐). 윈도 쪽 값은 어긋나지 않으니 같이 본다.
pub fn zoomed(win: &Window) -> bool {
    win.is_maximized().unwrap_or(false) || live_zoomed(win)
}

#[cfg(windows)]
fn live_zoomed(win: &Window) -> bool {
    win.hwnd().is_ok_and(|h| unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsZoomed(h.0 as _) != 0 })
}

#[cfg(not(windows))]
fn live_zoomed(_: &Window) -> bool {
    false
}

/// 창이 최대화·전체화면인가 — 가장자리 여백 0·둥근 틀 없음
pub fn is_max(win: &Window) -> bool {
    zoomed(win) || win.is_fullscreen().unwrap_or(false)
}

/// 한 순간에 잰 창 모습 — 막대·탭 자리와 최대화 신호를 모두 이 한 벌로 건다(따로 재면 그 사이 창이 바뀌어 서로 다른 모습이 섞인다).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Snap {
    pub size: tauri::PhysicalSize<u32>,
    pub scale: f64,
    /// 최대화·전체화면(둥근 틀·여백 없음)
    pub max: bool,
    /// 최대화 단추 모양(전체화면은 아님)
    pub zoomed: bool,
}

pub fn snap(win: &Window) -> Option<Snap> {
    Some(Snap { size: win.inner_size().ok()?, scale: win.scale_factor().ok()?, max: is_max(win), zoomed: zoomed(win) })
}

/// 막대·탭 자리 — 순수 계산(`layout` 과 시험이 같이 쓴다)
pub fn layout_of(s: &Snap) -> Layout {
    let l: LogicalSize<f64> = s.size.to_logical(s.scale);
    let e = if s.max { 0.0 } else { EDGE };
    let (w, h) = ((l.width - 2.0 * e).max(1.0), (l.height - 2.0 * e - BAR_H).max(1.0));
    let rect = |y: f64, h: f64| Rect { position: LogicalPosition::new(e, y).into(), size: LogicalSize::new(w, h).into() };
    Layout { bar: rect(e, BAR_H), tab: rect(e + BAR_H, h), tab_size: (w, h) }
}

pub fn layout(win: &Window) -> Result<Layout, String> {
    snap(win).map(|s| layout_of(&s)).ok_or_else(|| "창 크기를 못 읽음".to_string())
}

fn place(app: &AppHandle, label: &str, r: Rect) {
    if let Some(wv) = app.get_webview(label) {
        let _ = wv.set_bounds(r);
    }
}

/// 내장 화면(frontendDist 안 경로) 주소 — 출처에 따라 앱 출처 또는 껍데기 전용 출처
fn page_url(origin: Origin, page: &str) -> WebviewUrl {
    match origin {
        Origin::App => WebviewUrl::App(page.into()),
        Origin::Shell => {
            let url = if cfg!(windows) { format!("http://{SHELL_SCHEME}.localhost/{page}") } else { format!("{SHELL_SCHEME}://localhost/{page}") };
            WebviewUrl::CustomProtocol(url.parse().expect("껍데기 화면 주소"))
        }
    }
}

/// 허브의 떠 있는 창 화면(`float/clock.html` 같은 `web/` 안 경로)의 주소 — 허브 화면은 껍데기 전용 출처의 `hub/` 아래에 있다(R0748, `hub_extras.rs`). 앱 출처로 열면 허브 CSP 가 안 걸린다
pub fn float_url(rel: &str) -> WebviewUrl {
    page_url(Origin::Shell, &format!("hub/{rel}"))
}

/// 껍데기 전용 출처의 응답: 요청 경로의 내장 화면(앱 출처와 같은 자산·같은 CSP 머리)을 내준다. 없으면 404.
pub fn serve<R: Runtime>(ctx: UriSchemeContext<'_, R>, req: tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    let path = req.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    match ctx.app_handle().asset_resolver().get(path.to_string()) {
        Some(a) => {
            let mut b = tauri::http::Response::builder().header("Content-Type", a.mime_type);
            // 패드 화면은 앱 전체 CSP(style-src 'self')가 아니라 패드 단독판과 같은 CSP — 인라인 style 속성(MathLive·ProseMirror)이 막히지 않게. 앱 전체 CSP 를 넓히면 다른 탭까지 풀린다.
            let csp = if path.starts_with("pad/") {
                Some(ergo_pad_plugin::CSP.to_owned())
            } else if path.starts_with("hub/") {
                Some(ergo_hub_plugin::CSP.to_owned()) // 허브 단독판과 같은 CSP(껍데기 전체 CSP 의 wasm·미디어·프레임을 허브 탭에는 안 푼다)
            } else {
                a.csp_header.map(|c| c.to_string())
            };
            if let Some(csp) = csp {
                b = b.header("Content-Security-Policy", csp);
            }
            b.body(a.bytes).unwrap_or_default()
        }
        None => tauri::http::Response::builder().status(404).body(Vec::new()).unwrap_or_default(),
    }
}

/// `look`: 껍데기 자체 화면이면 지금 모습(테마 판·대표색 변수), 앱 화면이면 None
/// `max`: 웹뷰를 만들 때 창이 최대화·전체화면인가(그 뒤 바뀜은 `push_max`)
fn init_script(label: &str, ready_selector: Option<&str>, look: Option<&Look>, max: bool, hidden: bool) -> String {
    // 창 모서리: 윈도만 둥글게 한다(창·웹뷰가 투명). 막대는 위쪽 두 모서리, 탭은 아래쪽 두 모서리
    let frame = if cfg!(windows) {
        json!({ "side": if label == BAR { "top" } else { "bottom" }, "r": WIN_R, "edge": { "dark": "rgba(128,128,128,0.25)", "light": "rgba(60,66,78,0.22)" } })
    } else {
        Value::Null
    };
    include_str!("page_init.js")
        .replace("__ERGO_FRAME__", &frame.to_string())
        .replace("__ERGO_CELLR__", &CELL_R.to_string())
        .replace("__ERGO_MAX__", &max.to_string())
        .replace("__ERGO_HIDDEN__", &hidden.to_string())
        .replace("__ERGO_ID__", label)
        .replace("__ERGO_READY__", &Value::from(ready_selector).to_string())
        .replace("__ERGO_LOOK__", &look.map_or(Value::Null, Look::to_json).to_string())
}

/// 창이 숨어 있나(`--tray`·트레이) — 그동안은 그림 틀(rAF)이 안 돌 수 있어 화면이 '준비'를 바로 알린다
fn is_hidden(win: &Window) -> bool {
    !win.is_visible().unwrap_or(true)
}

/// 리눅스: wry 는 자식 웹뷰를 GTK 세로 상자에 쌓고 set_bounds 를 안 먹는다. 막대는 높이를 고정하고 탭은 남는 자리를 다 채우게 상자 속성을 바꾼다.
#[cfg(target_os = "linux")]
fn gtk_fix(wv: &Webview, fixed_h: Option<i32>) {
    let _ = wv.with_webview(move |pw| {
        use gtk::prelude::*;
        let w = pw.inner();
        if let Some(parent) = w.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) {
            match fixed_h {
                Some(h) => {
                    w.set_size_request(-1, h);
                    parent.set_child_packing(&w, false, true, 0, gtk::PackType::Start);
                }
                None => parent.set_child_packing(&w, true, true, 0, gtk::PackType::Start),
            }
        }
    });
}
#[cfg(not(target_os = "linux"))]
fn gtk_fix(_: &Webview, _: Option<i32>) {}

/// 주 창을 만들고 크기 바뀔 때 웹뷰 자리를 다시 맞추는 처리기를 건다. 웹뷰는 `start` 가 주 스레드 밖에서 붙인다.
pub fn create_window(app: &tauri::App, hidden: bool) -> tauri::Result<()> {
    // 창 틀은 끄고 막대(`bar.html`)가 제목 줄이다 — 노트·패드·허브 단독판과 같다(`decorations: false`). 그림자는 끈다: tao 는 그림자 있는 틀 없는 창에서 위쪽 가장자리만 크기 조절로 받는다(WM_NCHITTEST).
    let saved = app.state::<crate::state::Persist>().window();
    let mut wb = WindowBuilder::new(app, MAIN).title("ErgoDesigner").inner_size(1200.0, 760.0).min_inner_size(crate::state::MIN_W, crate::state::MIN_H).decorations(false).shadow(false);
    if saved.is_some() || hidden {
        wb = wb.visible(false); // 지난번 자리로 옮긴 뒤에 보인다(처음 자리에서 옮겨 가는 깜박임 없이)
    }
    // 윈도: 창이 투명(바탕색 없음 — 창 바탕색을 주면 tao 가 알파를 무시하고 그 색으로 칠해 모서리·가장자리 띠가 검게 나온다). 그 밖: 어두운 바탕
    wb = if cfg!(windows) { wb.transparent(true) } else { wb.background_color(WIN_BG_DARK) };
    let win = wb.build()?;
    if let Some(s) = saved {
        if hidden {
            app.state::<crate::state::Persist>().defer_restore(s); // 최대화 되살리기는 창을 보이게 하므로 처음 보일 때 한다
        } else {
            crate::state::restore(&win, s);
            let _ = win.show();
        }
    }
    let h = app.handle().clone();
    let w2 = win.clone();
    crate::state::Persist::note_window(&app.state::<crate::state::Persist>(), &h, &win); // 처음 모습(복원했든 아니든)을 기억의 바탕으로
    win.on_window_event(move |e| {
        match e {
            WindowEvent::Resized(_) => {
                on_resized(&h, &w2);
                h.state::<crate::state::Persist>().note_window(&h, &w2);
            }
            WindowEvent::Moved(_) => {
                // 최대화는 크기 바뀜 사건보다 이동 사건이 먼저·따로 올 수 있다(앞선 모습이 남은 채 끝나지 않게 최대화 여부가 달라졌으면 자리를 다시 건다)
                if is_max(&w2) != LAST_MAX.load(Ordering::SeqCst) {
                    on_resized(&h, &w2);
                }
                h.state::<crate::state::Persist>().note_window(&h, &w2)
            }
            // X·Alt+F4·닫기 단추: 트레이로 숨기거나 종료 흐름(`tray.rs`)
            WindowEvent::CloseRequested { api, .. } => crate::tray::on_close_requested(&h, api),
            // 앱 대표색 파일이 다른 앱(런처)에서 바뀌었으면 패드 탭에 알린다(`app-colors-changed`). 색 파일의 고친 시각만 보고 안 바뀌었으면 읽지 않는다.
            WindowEvent::Focused(true) => {
                crate::theme_share::on_window_focus(&h); // 밖이 바꾼 테마 줄(한 줄만이어도)을 같은 값으로 맞추고, 노트 탭(단독판이 하던 초점 때 알아채기 — 껍데기에는 없던 것)·껍데기 자체 화면(막대·설정, 색 파일 `launcher` 줄)에 다시 읽게 한다
            }
            _ => {}
        }
    });
    Ok(())
}

/// 창 크기가 바뀌면 보이는 탭·숨은 탭 모두 자리를 다시 맞추고, 최대화 상태를 막대에 알린다(창 단추 모양).
/// 마지막으로 건 자리의 최대화 여부 — 크기 바뀜 없이 오는 이동 사건이 최대화만 바뀐 것을 알아채는 데 쓴다(`WindowEvent::Moved`)
static LAST_MAX: AtomicBool = AtomicBool::new(false);

fn on_resized(app: &AppHandle, win: &Window) {
    // 한 순간에 잰 한 벌(`Snap`)로 막대·탭 자리와 최대화 신호를 모두 건다. 거는 동안 창이 또 바뀌었으면(다시 잰 값이 다르면) 새 값으로 다시 건다.
    let Some(mut cur) = snap(win) else { return };
    for _ in 0..4 {
        apply_snap(app, win, &cur);
        match snap(win) {
            Some(next) if next != cur => cur = next,
            _ => return,
        }
    }
}

fn apply_snap(app: &AppHandle, _win: &Window, s: &Snap) {
    LAST_MAX.store(s.max, Ordering::SeqCst);
    let l = layout_of(s);
    place(app, BAR, l.bar);
    for id in app.state::<Shell>().opened() {
        place(app, &tab_label(&id), l.tab);
    }
    if let Some(bar) = app.get_webview(BAR) {
        let _ = bar.eval(format!("window.__barMax && window.__barMax({})", s.zoomed));
    }
    // 둥근 모서리는 최대화·전체화면이면 R 0 — 열린 탭 모두(숨은 탭도)에 같은 신호
    for label in std::iter::once(BAR.to_string()).chain(app.state::<Shell>().opened().iter().map(|id| tab_label(id))) {
        push_max(app, &label, s.max);
    }
}

/// 웹뷰 하나에 최대화·전체화면 상태를 알린다(`page_init.js` 의 `__setMax` — 둥근 틀·바깥 선 끄기·켜기, 그리고 `__ergo.max`).
/// 부르는 때: 창 크기가 바뀔 때 · 탭을 보일 때(숨은 채 놓친 신호를 바로잡음) · 웹뷰가 '준비'를 보고할 때(다시 불러 와서 시작 스크립트가 처음 값으로 돌아간 경우).
fn push_max(app: &AppHandle, label: &str, max: bool) {
    if let Some(wv) = app.get_webview(label) {
        let _ = wv.eval(format!("window.__setMax && window.__setMax({max})"));
    }
}

/// 막대에 탭 하나의 '불러오는 중' 표시를 켜고 끈다(`bar.js` 의 `__barLoading`).
fn bar_loading(app: &AppHandle, id: &str, on: bool) {
    if let Some(bar) = app.get_webview(BAR) {
        let _ = bar.eval(format!("window.__barLoading && window.__barLoading({}, {on})", Value::from(id)));
    }
}

/// 시작하지 못한 까닭을 알리고 [확인]을 기다린다 — 말없이 꺼지면 사용자는 까닭을 알 수 없다.
/// 옛 노트 단독판은 같은 웹 자료 폴더(`data_of`)를 다른 인자로 열어, 켜져 있으면 WebView2 가 우리 웹뷰를 거절한다(0x8007139F, 윈도 실측 2026-12-15).
pub fn tell_start_failed(app: &AppHandle, e: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    let note_up = app.state::<Shell>().data_of.as_deref().is_some_and(ergo_common::designer::running_as);
    app.dialog().message(start_failed_text(note_up, e)).title("ErgoDesigner").kind(MessageDialogKind::Error).blocking_show();
}

fn start_failed_text(note_up: bool, e: &str) -> String {
    let what = if note_up {
        "ErgoNote 가 켜져 있어 ErgoDesigner 를 열 수 없습니다.\nErgoNote 를 끝낸 뒤 ErgoDesigner 를 다시 켜세요."
    } else {
        "ErgoDesigner 를 열지 못했습니다. PC 를 다시 시작해도 같으면 Microsoft Edge WebView2 런타임이 설치되어 있는지 확인하세요."
    };
    format!("{what}\n\n까닭: {e}")
}

/// 막대를 붙이고 처음 탭을 연다. 윈도에서 add_child 는 주 스레드·이벤트 처리기 밖에서 불러야 해서 별도 스레드에서 돈다.
pub fn start(app: &AppHandle) -> Result<(), String> {
    let win = app.get_window(MAIN).ok_or("주 창 없음")?;
    let l = layout(&win)?;
    let mut bar = WebviewBuilder::new(BAR, page_url(if app.state::<Shell>().shared_origin { Origin::App } else { Origin::Shell }, "bar.html")).initialization_script(init_script(BAR, None, Some(&app.state::<Shell>().look()), is_max(&win), is_hidden(&win)));
    bar = with_base(bar, app.state::<Shell>().look().theme == "light"); // 윈도는 준비 뒤 투명으로 바뀐다(창 모서리 둥글림, `with_base`)
    if let Some(dir) = app.state::<Shell>().data_dir(app) {
        bar = bar.data_directory(dir);
    }
    let wv = win.add_child(bar, l.bar.position, l.bar.size).map_err(|e| e.to_string())?;
    gtk_fix(&wv, Some(BAR_H as i32));
    let saved = app.state::<crate::state::Persist>().tabs();
    let off = app.state::<crate::state::Persist>().tabs_off();
    let shell = app.state::<Shell>();
    let first = shell.start_tab(saved.active.as_deref(), &saved.open, &off).ok_or("탭 없음")?;
    // 지난번에 열어 둔 나머지 탭은 뒤에서 숨은 채 만든다. 목록은 첫 탭을 열기 전에 '되살리는 중'으로 걸어, 만드는 도중 끝나도 기억한 목록이 줄지 않게 한다.
    let rest = shell.revive_tabs(&first, saved.open, &off);
    app.state::<crate::state::Persist>().set_reviving(rest.clone());
    open_or_show(app, &first)?;
    if !rest.is_empty() {
        // 처음 화면을 늦추지 않게 별도 스레드 — 사용자가 먼저 누르면 그 탭이 먼저, 만들기는 한 번에 하나(`open_gate`)
        let h = app.clone();
        std::thread::spawn(move || {
            for id in rest {
                if let Err(e) = preload(&h, &id) {
                    eprintln!("지난번 탭 {id} 를 열지 못했습니다: {e}");
                }
                h.state::<crate::state::Persist>().done_reviving(&h, &id);
            }
        });
    }
    Ok(())
}

/// 탭 웹뷰를 (아직 없으면) 만든다 — 만들기는 한 번에 하나(`open_gate`를 쥔 채 부른다). 만든 웹뷰는 보이는 채이니 부르는 쪽이 보이거나 숨긴다.
fn create_if_new(app: &AppHandle, shell: &Shell, win: &Window, l: &Layout, id: &str) -> Result<(), String> {
    if shell.state.lock().unwrap().opened.iter().any(|o| o == id) {
        return Ok(());
    }
    let label = tab_label(id);
    let tab = shell.tab(id).ok_or_else(|| format!("없는 탭: {id}"))?;
    let own = tab.page.is_none().then(|| shell.look()); // 껍데기 자체 화면(설정)만 껍데기 모습을 받는다
    let mut b = WebviewBuilder::new(&label, shell.url_of(tab)).initialization_script(init_script(&label, tab.ready_selector.as_deref(), own.as_ref(), is_max(win), is_hidden(win)));
    // 노트 화면이 첫 그림 전에 밝게를 미리 붙이는 스크립트(색 파일의 테마) — 다른 탭에는 넣지 않는다
    if id == "note" {
        b = b.initialization_script(ergo_note_plugin::theme_init_script());
    }
    // 패드 화면의 시작 스크립트(머리띠 신뢰 설치·밝게 시작 테마) — 패드 탭 웹뷰에만
    if id == "pad" {
        for script in ergo_pad_plugin::init_scripts() {
            b = b.initialization_script(script);
        }
    }
    // 설정이 볼트에 있는 실행(R0743)이면 노트·패드 탭의 설정 칸을 볼트 파일에서 채우고 쓴다 — 시작 스크립트 하나(`settings_init.js`, 화면 코드는 그대로)
    if let Some(script) = crate::vault_settings::init_script(app, id) {
        b = b.initialization_script(script);
    }
    b = with_base(b, shell.look().theme == "light");
    if let Some(dir) = shell.data_dir(app) {
        b = b.data_directory(dir);
    }
    let wv = win.add_child(b, l.tab.position, l.tab.size).map_err(|e| e.to_string())?;
    gtk_fix(&wv, None);
    shell.state.lock().unwrap().opened.push(id.to_string());
    Ok(())
}

/// 탭을 (처음이면 만들고) 보인다. 나머지 열린 탭은 숨긴다.
pub fn open_or_show(app: &AppHandle, id: &str) -> Result<(), String> {
    let shell = app.state::<Shell>();
    if !shell.tabs.iter().any(|t| t.id == id) {
        return Err(format!("없는 탭: {id}"));
    }
    let _gate = shell.open_gate.lock().unwrap();
    let win = app.get_window(MAIN).ok_or("주 창 없음")?;
    let l = layout(&win)?;
    let label = tab_label(id);
    // 처음 만드는 웹 탭이면 막대에 '불러오는 중'을 켠다(막대가 1초 넘을 때만 보인다). 끄는 것은 그 화면이 준비를 알릴 때(`page_report`)·열기가 실패할 때(막대가 안다)
    if !shell.state.lock().unwrap().opened.iter().any(|o| o == id) {
        bar_loading(app, id, true);
    }
    create_if_new(app, &shell, &win, &l, id)?;
    let wv = app.get_webview(&label).ok_or_else(|| format!("웹뷰 없음: {label}"))?;
    // 막대·열린 탭을 지금 창 크기로 다시 맞춘다(숨어 있는 동안 놓친 최대화 신호도). 위 `l` 을 그대로 걸면 만드는 사이 바뀐 크기(`--tray` 창을 되살림)를
    // 놓친다 — 크기 바뀜 처리기는 아직 `opened` 에 없는 웹뷰를 건너뛴다(R0758)
    on_resized(app, &win);
    wv.show().map_err(|e| e.to_string())?;
    if id == "settings" {
        let _ = wv.eval("window.__ergoShown && window.__ergoShown()"); // 설정 탭은 숨어 있는 동안 바뀐 것(노트가 볼트를 열어 한 볼트가 정해짐 등)을 다시 읽는다(R0739)
    }
    if id == crate::palette::TAB {
        // 팔레트: 열려 있는 앱 탭들에게 명령 목록을 다시 알리게 하고(탭이 바뀐 상태를 반영), 팔레트는 목록을 다시 읽고 입력칸에 초점을 둔다
        for other in shell.opened().iter().filter(|o| o.as_str() != id) {
            if let Some(w) = app.get_webview(&tab_label(other)) {
                let _ = w.eval("window.__ergoCommandsChanged && window.__ergoCommandsChanged()");
            }
        }
        let _ = wv.set_focus();
        let _ = wv.eval("window.__paletteFocus && window.__paletteFocus()");
    }
    for other in shell.opened().iter().filter(|o| o.as_str() != id) {
        if let Some(w) = app.get_webview(&tab_label(other)) {
            let _ = w.hide();
        }
    }
    {
        let mut live = shell.state.lock().unwrap();
        let before = live.switch_to(&shell.tabs, id);
        if id == crate::search::TAB {
            crate::search::remember_before(before.as_deref()); // Esc 가 돌아갈 탭
        }
        if id == crate::palette::TAB {
            crate::palette::remember_before(before.as_deref());
        }
    }
    crate::palette::drop_pending_unless(id); // 설정 문이 세워 둔 명령은 다른 탭으로 옮기면 버린다(결함 찾기 13)
    if id != crate::search::TAB {
        crate::pick::clear(); // 고르기 모드는 찾기 탭에 머무는 동안만(R0746 나6)
    }
    if let Some(bar) = app.get_webview(BAR) {
        let _ = bar.eval(format!("window.__barActive && window.__barActive({})", Value::from(id)));
    }
    app.state::<crate::state::Persist>().note_tabs(app);
    if id == crate::search::TAB {
        crate::search::warm(app); // 뜻으로 찾기: 모델을 올리고 색인을 뒤에서 미리 만든다(R0740)
        // 찾기 탭은 열리면 바로 입력칸에 쓸 수 있게 — 웹뷰 자체에 키보드 초점을 옮기고(단추·단축키를 받은 웹뷰가 초점을 쥐고 있다) 그 안에서 입력칸에 초점(결함 찾기 1회차 1)
        let _ = wv.set_focus();
        let _ = wv.eval("window.__searchFocus && window.__searchFocus()");
        crate::pick::paint(app);
    }
    Ok(())
}

/// 탭을 보이지 않고 만들어 둔다(지난번에 열어 둔 탭 되살리기). 이미 열려 있으면 아무것도 안 한다. 보이는 탭·막대 표시는 바꾸지 않는다.
pub fn preload(app: &AppHandle, id: &str) -> Result<(), String> {
    let shell = app.state::<Shell>();
    if !shell.tabs.iter().any(|t| t.id == id) || is_panel(id) {
        return Err(format!("미리 열 수 없는 탭: {id}"));
    }
    let _gate = shell.open_gate.lock().unwrap();
    let win = app.get_window(MAIN).ok_or("주 창 없음")?;
    let l = layout(&win)?;
    let was_open = shell.state.lock().unwrap().opened.iter().any(|o| o == id);
    create_if_new(app, &shell, &win, &l, id)?;
    if !was_open {
        if let Some(w) = app.get_webview(&tab_label(id)) {
            let _ = w.hide(); // 보이는 탭 위에 겹치지 않게 만들자마자 숨긴다
        }
        on_resized(app, &win); // 만드는 사이 창 크기가 바뀌었을 수 있다(`open_or_show` 와 같다)
        app.state::<crate::state::Persist>().note_tabs(app);
    }
    Ok(())
}

/// 지금 열린 탭(여는 순서)과 보이는 탭
pub fn snapshot(app: &AppHandle) -> (Vec<String>, Option<String>) {
    let shell = app.state::<Shell>();
    (shell.opened(), shell.active())
}

/// 열린 탭 웹뷰 이름표들(종료 때 저장을 밀어 넣을 곳)
pub fn open_labels(app: &AppHandle) -> Vec<String> {
    app.state::<Shell>().opened().iter().map(|id| tab_label(id)).collect()
}

/// 껍데기 자체 화면(막대·설정)의 모습을 바꾼다 — 창 바탕색(웹뷰 둘레 여백)과 열린 화면의 `data-theme`·대표색 변수(`page_init.js` 의 `__setLook`).
/// 앱 화면(노트·패드·허브)은 각자 색 파일의 자기 줄을 따른다. 부르는 곳: 시작 때 색 파일(`colors.rs`)·창이 초점을 받을 때 색 파일이 바뀌었을 때·시험 `--theme`.
pub fn set_look(app: &AppHandle, look: Look) {
    let light = look.theme == "light";
    if let Some(w) = app.get_window(MAIN).filter(|_| !cfg!(windows)) {
        let _ = w.set_background_color(Some(if light { WIN_BG_LIGHT } else { WIN_BG_DARK })); // 윈도는 창이 투명이라 바탕색이 없다
    }
    if !cfg!(windows) {
        // 열려 있는 웹뷰(막대·모든 탭)의 바탕 — 다음에 새로 열 화면뿐 아니라 숨은 탭도 테마를 따라간다(흰 번쩍임 막기, `with_base`). 윈도는 준비된 웹뷰가 투명이라(`see_through`) 건드리지 않는다
        for wv in app.webviews().values() {
            let _ = wv.set_background_color(Some(if light { WIN_BG_LIGHT } else { WIN_BG_DARK }));
        }
    }
    let js = format!("window.__setLook && window.__setLook({})", look.to_json());
    *app.state::<Shell>().look.lock().unwrap() = look;
    for label in std::iter::once(BAR.to_string()).chain(app.state::<Shell>().tabs.iter().filter(|t| t.page.is_none()).map(|t| tab_label(&t.id))) {
        if let Some(wv) = app.get_webview(&label) {
            let _ = wv.eval(&js);
        }
    }
}

/// 시험 `--theme dark|light`: 테마를 고정한다(대표색은 지금 값 그대로, 이후 색 파일 변화는 무시).
pub fn pin_theme(app: &AppHandle, name: &str) {
    let mut look = app.state::<Shell>().look();
    look.theme = if name == "light" { "light" } else { "dark" };
    app.state::<Shell>().pinned.store(true, Ordering::SeqCst);
    set_look(app, look);
}

/// 실행 인자(첫 실행이든 두 번째 실행이 넘긴 것이든)에서 `--tab <id>`·`--tab=<id>` 의 탭 id — **첫 실행과 두 번째 실행이 이 함수 하나로 읽는다**(`main.rs` `parse_args`).
/// 되풀이되면 앞의 것이 이기고, 빈 값(`--tab=`·`--tab ""`)은 없음으로 보고 뒤의 값을 찾는다 — 빈 `Some` 이 `--open` 의 첫 탭 고르기를 막지 않게. 단독판이 껍데기가 켜진 것을 보면 이 인자로 넘기고 끝난다.
pub fn tab_arg(args: &[String]) -> Option<String> {
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = if a == "--tab" { it.next().map(String::as_str) } else { a.strip_prefix("--tab=") };
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            return Some(v.to_string());
        }
    }
    None
}

/// 두 번째 실행(`--tab <id>`·`--open <경로>`)이 왔을 때: 창을 보이고 앞으로 가져온 뒤 그 탭을 열고 파일을 확장자별 탭으로 보낸다(`open.rs`). add_child 는 단일 실행 처리기(이벤트 고리) 밖에서 불러야 해서(윈도 교착) 별도 스레드에서 한다.
pub fn second_instance(app: &AppHandle, args: &[String], cwd: &str) {
    if !tray_arg(args) {
        raise_main(app); // 시작 프로그램이 켠 것(`--tray`)은 켜진 창을 앞으로 가져오지 않는다
    }
    let tab = tab_arg(args);
    let files = crate::open::open_args(args, std::path::Path::new(cwd));
    let links = crate::open::link_args(args);
    if tab.is_none() && files.is_empty() && links.is_empty() {
        return;
    }
    let h = app.clone();
    std::thread::spawn(move || {
        if let Some(id) = tab {
            if let Err(e) = open_or_show(&h, &id) {
                eprintln!("--tab {id}: {e}");
            }
        }
        crate::open::dispatch(&h, files);
        crate::links::dispatch_all(&h, links);
    });
}

/// 실행 인자에 `--tray` 가 있나 — 창을 보이지 않고 트레이에만 뜬다(윈도 시작 프로그램, R0758)
pub fn tray_arg(args: &[String]) -> bool {
    args.iter().any(|a| a == "--tray")
}

/// 첫 창을 보이고 앞으로 가져온다(숨겨졌거나 접혔어도). 이미 앞에 있으면 그대로다. 어느 스레드에서 불러도 주 스레드에서 한다.
pub fn raise_main(app: &AppHandle) {
    let h = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = h.get_window(MAIN) {
            if let Some(s) = h.state::<crate::state::Persist>().take_deferred() {
                crate::state::restore(&w, s);
            }
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    });
}

// ---- 막대·탭이 부르는 명령(권한은 capabilities/ 와 build.rs 의 COMMANDS) ---------------------

#[derive(Serialize)]
pub struct TabList {
    tabs: Vec<Tab>,
    active: Option<String>,
    /// 꺼 둔 탭 — 막대가 단추를 숨긴다(보고 있는 동안만 보인다)
    off: Vec<String>,
}

#[tauri::command]
pub fn shell_tabs(shell: State<Shell>, persist: State<crate::state::Persist>) -> TabList {
    TabList { tabs: shell.tabs.clone(), active: shell.active(), off: persist.tabs_off() }
}

/// 꺼 둔 탭이 바뀌었다 — 막대에 바로 반영한다. 열려 있는 웹뷰는 그대로 둔다(저장 안 된 글이 사라지지 않게), 다음 시작부터 만들지 않는다.
pub fn bar_off(app: &AppHandle, off: &[String]) {
    if let Some(bar) = app.get_webview(BAR) {
        let _ = bar.eval(format!("window.__barOff && window.__barOff({})", Value::from(off)));
    }
}

/// async — 윈도에서 add_child 는 동기 명령 안에서 부르면 교착한다.
#[tauri::command]
pub async fn shell_switch_tab(app: AppHandle, id: String) -> Result<(), String> {
    open_or_show(&app, &id)?;
    // 앱 탭에서 대표색을 고친 뒤 다른 탭으로 옮기면 막대 아이콘(앱 대표색을 따른다, R0737)이 따라온다 — 앱은 색 변경 알림을 안 보내므로(테마만 보낸다) 색 파일 고친 시각이 바뀌었을 때만 다시 읽는다(싸다)
    crate::colors::on_focus(&app);
    Ok(())
}

/// 웹뷰가 자기 이름표로 보고한다(준비·시험 응답). 보낸 웹뷰는 Tauri 가 알려 주므로 남의 이름으로 못 보낸다.
#[tauri::command]
pub fn page_report(webview: Webview, store: State<Store>, kind: String, data: Value) {
    // 찾기(R0726 3단계): 노트 탭의 답은 기다리는 칸으로, 단축키는 찾기 탭 열기로 — 둘 다 `Store`(시험용 모음)에 쌓지 않는다
    match kind.as_str() {
        "search_hits" => return crate::search::on_hits(webview.app_handle(), webview.label(), &data),
        "hotkey" => return crate::search::on_hotkey(webview.app_handle()),
        "palette" => return crate::palette::on_hotkey(webview.app_handle()), // R0746 나3: 공용 명령 팔레트
        "commands" => return crate::palette::on_commands(webview.app_handle(), webview.label(), &data),
        "settings" => return crate::app_settings::on_settings(webview.app_handle(), webview.label(), &data), // 나2 2단계: 앱별 설정 한 틀
        "settings_open" => return crate::app_settings::on_open(webview.app_handle(), webview.label(), &data),
        _ => {}
    }
    if kind == "settings_ready" && webview.label() == tab_label("settings") {
        crate::app_settings::on_settings_ready(webview.app_handle()); // 처음 만들어지던 설정 탭에 기다리던 갈래로 가기를 다시 보낸다(나2 결함 찾기 1회차 2)
    }
    // '준비'가 올 때 창 상태를 한 번 더 알린다 — 페이지를 다시 불러 시작 스크립트가 만들 때의 값으로 돌아갔어도 바로잡힌다
    if kind == "ready" {
        see_through(&webview);
        if let Some(id) = webview.label().strip_prefix("tab-") {
            bar_loading(webview.app_handle(), id, false);
            crate::app_settings::on_reloaded(webview.app_handle(), id); // 불려 온 앱 화면은 옛 설정 상태를 비우고 다시 알리게(나2 1회차 8)
            crate::links::on_ready(webview.app_handle(), id); // 준비 전에 온 `ergo://` 링크를 이제 보낸다(R0726)
            if id == crate::search::TAB {
                crate::pick::paint(webview.app_handle()); // 처음 열릴 때는 위 eval 이 불러오기 전이라 준비 신호에 맞춰 한 번 더
            }
        }
        let _ = webview.eval(format!("window.__setMax && window.__setMax({})", is_max(&webview.window())));
        if webview.label() == BAR {
            let _ = webview.eval(format!("window.__barMax && window.__barMax({})", zoomed(&webview.window()))); // 막대의 창 단추 모양도(껍데기가 웹뷰 생기기 전에 알린 것은 못 받았다)
        }
    }
    store.push(webview.label(), &kind, data);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 결함 찾기 2: 찾기↔팔레트(와 설정)를 거쳐도 Esc 가 돌아갈 곳은 마지막 앱 탭이다 — 둘 사이만 오가지 않는다
    #[test]
    fn panels_remember_the_last_app_tab_not_another_tool() {
        let shell = Shell::new(None, false, None, None, Look::default()).unwrap();
        let mut live = Live::default();
        assert_eq!(live.switch_to(&shell.tabs, "pad"), None);
        assert_eq!(live.switch_to(&shell.tabs, "search").as_deref(), Some("pad"));
        assert_eq!(live.switch_to(&shell.tabs, "palette").as_deref(), Some("pad"), "찾기에서 팔레트로 가도 앱 탭을 기억");
        assert_eq!(live.switch_to(&shell.tabs, "search").as_deref(), Some("pad"));
        assert_eq!(live.switch_to(&shell.tabs, "settings"), None);
        assert_eq!(live.switch_to(&shell.tabs, "palette").as_deref(), Some("pad"), "설정을 거쳐도 마찬가지");
        assert_eq!(live.switch_to(&shell.tabs, "hub"), None);
        assert_eq!(live.switch_to(&shell.tabs, "search").as_deref(), Some("hub"));
        // 결함 찾기 2회차 5: 앱 탭을 본 적이 없으면(설정으로 시작) 그 직전 탭으로, 판 사이를 오가도 그대로
        let mut live = Live::default();
        assert_eq!(live.switch_to(&shell.tabs, "settings"), None);
        assert_eq!(live.switch_to(&shell.tabs, "search").as_deref(), Some("settings"));
        assert_eq!(live.switch_to(&shell.tabs, "palette").as_deref(), Some("settings"));
        // 아무 탭도 없이 판으로 시작하면 돌아갈 곳이 없다(= 첫 탭으로 가는 쪽이 처리)
        let mut live = Live::default();
        assert_eq!(live.switch_to(&shell.tabs, "search"), None);
    }

    /// 지적 7: 첫 실행이 `--tab search` 이면 판을 닫을 때 돌아갈 탭이 있어야 한다(열기 전 탭 기억이 없다)
    #[test]
    fn search_panel_has_a_tab_to_go_back_to_when_it_was_the_first_tab() {
        let shell = Shell::new(None, false, None, Some(crate::search::TAB.into()), Look::default()).unwrap();
        assert_eq!(shell.first_id().as_deref(), Some(crate::search::TAB));
        let home = shell.home_tab(&[]).expect("돌아갈 탭이 없다 — 판 닫기가 아무 일도 안 한다");
        assert_ne!(home, crate::search::TAB);
        assert!(shell.tabs.iter().any(|t| t.id == home));
        // 보통 시작이면 첫 탭
        let plain = Shell::new(None, false, None, None, Look::default()).unwrap();
        assert_eq!(plain.home_tab(&[]), plain.tabs.first().map(|t| t.id.clone()));
    }

    /// R0726: 기억한 보던 탭(뷰어·보드)이 없어졌으면 첫 탭(노트)이 아니라 기억한 열린 탭 중 남은 첫 탭으로 시작한다
    #[test]
    fn a_removed_active_tab_falls_back_to_the_first_remembered_open_tab() {
        let shell = Shell::new(None, false, None, None, Look::default()).unwrap();
        let open = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(shell.start_tab(Some("viewer"), &open(&["pad", "viewer"]), &[]).as_deref(), Some("pad"));
        assert_eq!(shell.start_tab(Some("viewer"), &open(&["board", "hub", "pad"]), &[]).as_deref(), Some("hub"));
        // 남은 탭이 없으면 첫 탭, 있는 활성 탭은 그대로
        assert_eq!(shell.start_tab(Some("viewer"), &open(&["viewer", "board"]), &[]), shell.tabs.first().map(|t| t.id.clone()));
        assert_eq!(shell.start_tab(Some("hub"), &open(&["pad", "hub"]), &[]).as_deref(), Some("hub"));
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    /// 꺼 둔 탭이 없으면 시작 탭·되살릴 목록이 끄기 기능이 없던 때와 같다
    #[test]
    fn regression_without_off_tabs_the_start_is_unchanged() {
        let shell = Shell::new(None, false, None, None, Look::default()).unwrap();
        assert_eq!(shell.start_tab(None, &[], &[]).as_deref(), Some("note"));
        assert_eq!(shell.home_tab(&[]).as_deref(), Some("note"));
        assert_eq!(shell.start_tab(Some("pad"), &ids(&["note", "pad"]), &[]).as_deref(), Some("pad"));
        assert_eq!(shell.revive_tabs("pad", ids(&["note", "pad", "search", "viewer", "settings", "hub"]), &[]), ["note", "settings", "hub"]);
    }

    /// 다 꺼도 허브로 시작하고, `--tab` 으로 부른 꺼 둔 탭은 열리며, 그때도 다른 꺼 둔 탭은 되살리지 않는다
    #[test]
    fn edge_all_off_starts_at_the_hub_and_an_explicit_tab_still_opens() {
        let shell = Shell::new(None, false, None, None, Look::default()).unwrap();
        let off = ids(&CAN_OFF);
        assert_eq!(shell.start_tab(Some("note"), &ids(&["note", "pad"]), &off).as_deref(), Some("hub"));
        assert_eq!(shell.home_tab(&off).as_deref(), Some("hub"));
        assert!(shell.revive_tabs("hub", ids(&["note", "pad", "hub"]), &off).is_empty());
        let asked = Shell::new(None, false, None, Some("pad".into()), Look::default()).unwrap();
        assert_eq!(asked.start_tab(Some("hub"), &ids(&["note", "hub"]), &off).as_deref(), Some("pad"));
        assert_eq!(asked.revive_tabs("pad", ids(&["note", "hub"]), &off), ["hub"]);
    }

    /// 켜고 끈 조합마다 (끈 탭, 저장된 것이 없을 때 시작 탭, 노트를 보다 끝냈을 때 시작 탭, 되살릴 탭). 막대 목록 조합은 `test/bar_check.mjs`
    #[test]
    fn golden_start_and_revived_tabs_per_off_combination() {
        let shell = Shell::new(None, false, None, None, Look::default()).unwrap();
        let open = ids(&["hub", "note", "pad", "settings"]);
        let cases: [(&[&str], &str, &str, &[&str]); 4] = [
            (&[], "note", "note", &["hub", "pad", "settings"]),
            (&["note"], "pad", "hub", &["pad", "settings"]),
            (&["pad"], "note", "note", &["hub", "settings"]),
            (&["note", "pad"], "hub", "hub", &["settings"]),
        ];
        for (off, fresh, again, rest) in cases {
            let off = ids(off);
            assert_eq!(shell.start_tab(None, &[], &off).as_deref(), Some(fresh), "{off:?}");
            assert_eq!(shell.start_tab(Some("note"), &open, &off).as_deref(), Some(again), "{off:?}");
            assert_eq!(shell.revive_tabs(again, open.clone(), &off), rest, "{off:?}");
        }
    }

    #[test]
    fn regression_start_failure_names_the_old_note_that_blocks_it() {
        let e = "WebView2 error: HRESULT(0x8007139F)";
        let t = start_failed_text(true, e);
        assert!(t.contains("ErgoNote") && t.contains("끝낸 뒤") && t.contains(e), "{t}");
    }

    #[test]
    fn edge_start_failure_without_old_note_does_not_blame_it() {
        let t = start_failed_text(false, "x");
        assert!(!t.contains("ErgoNote") && t.contains("WebView2") && t.ends_with("까닭: x"), "{t}");
    }

    /// 노트 단독판과 겹치는지는 `data_of` 식별자로 본다 — 단독판의 식별자와 같아야 알아본다.
    #[test]
    fn golden_data_of_is_the_note_standalone_identifier() {
        let shell = Shell::new(None, false, None, None, Look::default()).unwrap();
        let note: serde_json::Value = serde_json::from_str(include_str!("../../apps/note/src-tauri/tauri.conf.json")).unwrap();
        assert_eq!(shell.data_of.as_deref(), note["identifier"].as_str());
    }

    /// 웹뷰 추가 인자: 패드 단독판과 같은 값이고(WebRTC 비프록시 UDP 차단 + wry 기본 인자 유지), 웹뷰를 만드는 곳은 모두 `with_base` 를 거친다.
    /// 같은 자료 폴더 웹뷰끼리 인자가 하나라도 다르면 WebView2 가 뒤에 만든 웹뷰를 못 만든다 — 그래서 소스에서 만드는 곳을 세어 대조한다.
    #[test]
    fn every_webview_gets_the_pad_standalone_browser_args() {
        assert_eq!(WEBVIEW_ARGS, ergo_pad_plugin::WEBVIEW_ARGS);
        for flag in ["--force-webrtc-ip-handling-policy=disable_non_proxied_udp", "--webrtc-ip-handling-policy=disable_non_proxied_udp"] {
            assert!(WEBVIEW_ARGS.split(' ').any(|a| a == flag), "{flag}");
        }
        assert!(WEBVIEW_ARGS.contains("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection"), "wry 기본 인자를 덮어쓰므로 다시 적는다");
        let body = |src: &str| src.split("#[cfg(test)]\nmod tests").next().unwrap().to_string();
        let tabs = body(include_str!("tabs.rs"));
        // 만드는 곳: 막대·탭 둘(`WebviewBuilder::new(` 은 이 시험 문자열이 아니라 본문에서만 센다). `with_base(` 호출도 둘
        assert_eq!(tabs.matches("WebviewBuilder::new(").count(), 2, "웹뷰를 만드는 곳이 늘었다 — with_base 를 거치게 하고 이 수를 고친다");
        assert_eq!(tabs.matches("with_base(").count(), 2, "막대·탭 웹뷰가 with_base 를 거쳐야 한다");
        assert!(tabs.contains(".additional_browser_args(WEBVIEW_ARGS)"));
        // 껍데기의 다른 파일이 웹뷰·창을 새로 만들면 이 시험이 알린다(플러그인 crate 는 ErgoPad 인쇄 창 하나뿐 — main.rs 시험이 대조)
        for (name, src) in [("main.rs", include_str!("main.rs")), ("bench.rs", include_str!("bench.rs")), ("links.rs", include_str!("links.rs")), ("tray.rs", include_str!("tray.rs")), ("open.rs", include_str!("open.rs")), ("winctl.rs", include_str!("winctl.rs"))] {
            let src = body(src);
            for what in ["WebviewBuilder::new(", "WebviewWindowBuilder::new(", "WebviewWindow::builder("] {
                assert!(!src.contains(what), "{name} 가 {what} 로 웹뷰를 직접 만든다 — tabs.rs 의 with_base 를 거치게");
            }
        }
    }

    /// 패드 탭 화면 응답의 CSP: 교재 판(ergobook 틀)이 열리게 `frame-src` 에 두 꼴(리눅스 `ergobook:`·윈도 `http://ergobook.localhost`)이 있고 `ergoshell` 응답이 이 글을 쓴다.
    #[test]
    fn pad_tab_csp_lets_the_book_frame_open() {
        assert!(ergo_pad_plugin::CSP.contains("frame-src 'self' ergobook: http://ergobook.localhost ergocalc: http://ergocalc.localhost;"));
        assert!(include_str!("tabs.rs").contains("Some(ergo_pad_plugin::CSP.to_owned())"));
    }

    /// 숨은 창에서 만든 웹뷰는 그림 틀을 기다리지 않는다(`page_init.js`). 채우지 않은 자리표가 남으면 스크립트 전체가 죽는다
    #[test]
    fn init_script_fills_every_placeholder() {
        for hidden in [false, true] {
            let js = init_script("bar", None, None, false, hidden);
            assert!(js.contains(&format!("const startedHidden = {hidden};")));
            for name in ["FRAME", "CELLR", "MAX", "HIDDEN", "ID", "READY", "LOOK"] {
                assert!(!js.contains(&format!("= __ERGO_{name}__")) && !js.contains(&format!("\"__ERGO_{name}__\"")), "{name}");
            }
        }
    }

    fn snap_of(w: u32, h: u32, scale: f64, max: bool) -> Snap {
        Snap { size: tauri::PhysicalSize::new(w, h), scale, max, zoomed: max }
    }

    /// 최대화면 막대·탭이 창 안쪽을 여백 없이 채우고 둥근 틀이 없다. 보통이면 가장자리 여백(EDGE)·둥근 아래 모서리.
    #[test]
    fn max_fills_the_client_and_normal_keeps_the_edge() {
        let m = snap_of(1920, 1032, 1.0, true);
        let l = layout_of(&m);
        assert_eq!(l.tab_size, (1920.0, 1032.0 - BAR_H));
        let n = snap_of(1920, 1032, 1.0, false);
        assert_eq!(layout_of(&n).tab_size, (1920.0 - 2.0 * EDGE, 1032.0 - 2.0 * EDGE - BAR_H));
    }
}
