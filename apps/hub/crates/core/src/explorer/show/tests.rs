//! 도면 검색 폴더 열기(1.44.0, R0722) 시험 — 원본 tests/test_drawbom_v1440_explorer_tab.py 34 건 중 탐색기 쪽 26 건
//! (PlanTest 5·ShowTest 7·ComFlowTest 11·DeadlineTest 3). 도면 검색 화면 쪽 8 건(TabOpenTest)은 `tools/drawing_index/tests.rs`(열 곳 계획)와
//! `tests/web/drawing_index_check.mjs`(화면 흐름)로 갔다.
//!
//! 진짜 탐색기·COM 은 건드리지 않는다 — 결정은 순수 함수로, `show_with` 는 가짜 COM 일·가짜 새 창 띄우기로, 흐름(`show_com_locked` 이하)은
//! 가짜 [`ShowDriver`] 로 본다. 시험 자료는 지어낸 경로만. 원본 시험이 세던 `_com_release` 짝은 Drop 이 대신한다 — 가짜 탭이 만들어진 수와
//! 놓인 수가 같은지로 본다.

use super::*;
use crate::testutil::EnvGuard;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::path::Path;
use std::sync::mpsc;

/// 리눅스에서는 `Path::join` 이 `/` 를 쓴다 — `explorer_exe` 와 같은 식으로 만든다(윈도에서는 `\`).
fn exe() -> String {
    Path::new(r"C:\가짜윈도").join("explorer.exe").to_string_lossy().into_owned()
}
const X: &str = r"Q:\가짜\X";

fn sys_root() -> EnvGuard {
    EnvGuard::new(&[("SystemRoot", Some(r"C:\가짜윈도"))])
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

// ===========================================================================
// PlanTest — 결정 함수
// ===========================================================================

fn tab(f: isize, t: isize, p: &str) -> (isize, isize, String) {
    (f, t, p.to_string())
}

// 원본: PlanTest.test_golden_front_window_gets_new_tab
#[test]
fn plan_golden_front_window_gets_new_tab() {
    let tabs = [tab(20, 201, r"Q:\가짜\다른"), tab(10, 101, r"Q:\가짜\또다른")];
    assert_eq!(plan_show(&[10, 20], &tabs, X), Some(ShowPlan::New { frame: 10 }));
}

// 원본: PlanTest.test_golden_same_folder_tab_reused_topmost_window_first
#[test]
fn plan_golden_same_folder_tab_reused_topmost_window_first() {
    let tabs = [tab(20, 201, "q:\\가짜\\x\\"), tab(10, 101, r"Q:\가짜\다른"), tab(30, 301, "Q:/가짜/X")];
    assert_eq!(plan_show(&[10, 20, 30], &tabs, X), Some(ShowPlan::Reuse { frame: 20, tab: 201 }));
    assert_eq!(plan_show(&[30, 20], &tabs, X), Some(ShowPlan::Reuse { frame: 30, tab: 301 }));
}

// 원본: PlanTest.test_edge_no_window_and_hidden_or_unpaired_tabs_ignored
#[test]
fn plan_edge_no_window_and_hidden_or_unpaired_tabs_ignored() {
    assert_eq!(plan_show(&[], &[tab(10, 101, X)], X), None);
    // 숨은 창(99) · 탭 창 못 얻음(0) · 경로 없음
    let tabs = [tab(99, 991, X), tab(10, 0, X), tab(10, 102, "")];
    assert_eq!(plan_show(&[10], &tabs, X), Some(ShowPlan::New { frame: 10 }));
}

// 원본: PlanTest.test_golden_open_command_select_quoted_absolute_explorer
#[test]
fn open_command_golden_select_quoted_absolute_explorer() {
    let _env = sys_root();
    assert_eq!(
        open_command(r"Q:\가짜 폴더\X", Some("도면 1.dwg"), None),
        OpenCommand::Select { exe: exe(), target: r"Q:\가짜 폴더\X\도면 1.dwg".into() }
    );
    assert_eq!(open_command(r"Q:\가짜 폴더\X", None, None), OpenCommand::Folder { exe: exe(), folder: r"Q:\가짜 폴더\X".into() });
    assert_eq!(open_command("Q:\\", Some("X"), Some(&exe())), OpenCommand::Select { exe: exe(), target: "Q:\\X".into() });
}

// 원본: PlanTest.test_edge_reveal_is_plain_path_with_select — `Reveal` 은 `tools::drawing_index` 로 갔다(그 시험 참고). 여기는 폴더 비교 키.
#[test]
fn dir_key_ignores_case_separator_and_trailing_backslash() {
    assert_eq!(dir_key("Q:\\가짜\\X\\"), dir_key("q:/가짜/x"));
    assert_ne!(dir_key(X), dir_key(r"Q:\가짜\Y"));
    // 빈 값은 "." (원본 `strip() or "."`)
    assert_eq!(dir_key("  "), dir_key("."));
}

// ===========================================================================
// ShowTest — show_with (가짜 COM 일·가짜 새 창 띄우기)
// ===========================================================================

struct Shw {
    cmds: Arc<Mutex<Vec<OpenCommand>>>,
    logs: Vec<String>,
    lock: Mutex<()>,
    _env: EnvGuard,
}

impl Shw {
    fn new() -> Shw {
        Shw { cmds: Arc::new(Mutex::new(vec![])), logs: vec![], lock: Mutex::new(()), _env: sys_root() }
    }

    fn open_fn(&self) -> OpenFn {
        let cmds = self.cmds.clone();
        Arc::new(move |c: &OpenCommand| {
            cmds.lock().unwrap().push(c.clone());
            Ok(())
        })
    }

    fn timing(deadline: Duration, ready_wait: Duration) -> ShowTiming {
        ShowTiming { lock_wait: ms(2000), deadline, ready_wait }
    }

    fn show(&mut self, com: ComFn, select: Option<&str>, t: ShowTiming) -> ShowResult {
        let open = self.open_fn();
        let logs = &mut self.logs;
        show_with(&self.lock, t, X, select, &mut |m| logs.push(m.to_string()), Some(com), open).unwrap()
    }

    fn cmds(&self) -> Vec<OpenCommand> {
        self.cmds.lock().unwrap().clone()
    }
}

fn dflt() -> ShowTiming {
    Shw::timing(ms(5000), ms(3000))
}

// 원본: ShowTest.test_golden_tab_success_opens_no_window
#[test]
fn show_golden_tab_success_opens_no_window() {
    let mut s = Shw::new();
    let seen = Arc::new(Mutex::new(vec![]));
    let seen2 = seen.clone();
    let com: ComFn = Box::new(move |folder, select, gate| {
        seen2.lock().unwrap().push((folder.to_string(), select.map(String::from)));
        Ok(if gate.commit() { ShowOutcome::Tab } else { ShowOutcome::Fail })
    });
    assert_eq!(s.show(com, Some("a.dwg"), dflt()), ShowResult::Tab);
    assert_eq!(*seen.lock().unwrap(), vec![(X.to_string(), Some("a.dwg".to_string()))]);
    assert!(s.cmds().is_empty());
}

// 원본: ShowTest.test_golden_no_explorer_window_select_command
#[test]
fn show_golden_no_explorer_window_select_command() {
    let mut s = Shw::new();
    assert_eq!(s.show(Box::new(|_, _, _| Ok(ShowOutcome::NoExplorer)), Some("a.dwg"), dflt()), ShowResult::Window);
    assert_eq!(s.cmds(), vec![OpenCommand::Select { exe: exe(), target: format!(r"{X}\a.dwg") }]);
    assert_eq!(s.show(Box::new(|_, _, _| Ok(ShowOutcome::NoExplorer)), None, dflt()), ShowResult::Window);
    assert_eq!(s.cmds().last(), Some(&OpenCommand::Folder { exe: exe(), folder: X.into() }));
}

// 원본: ShowTest.test_regression_tab_failure_falls_back_to_one_window
#[test]
fn show_regression_tab_failure_falls_back_to_one_window() {
    let coms: Vec<fn() -> ComFn> = vec![
        || Box::new(|_, _, _| Ok(ShowOutcome::Fail)),
        || Box::new(|_, _, _| Err("AddButton 못 찾음".to_string())),
        || Box::new(|_, _, _| panic!("AddButton 못 찾음")), // 원본 `raise` 와 같은 뜻 — 일꾼의 panic 도 오류로 거둔다
    ];
    for make in coms {
        let mut s = Shw::new();
        assert_eq!(s.show(make(), Some("a.dwg"), dflt()), ShowResult::Window);
        assert_eq!(s.cmds().len(), 1);
    }
}

// 원본: ShowTest.test_regression_error_after_commit_no_duplicate_window
#[test]
fn show_regression_error_after_commit_no_duplicate_window() {
    let mut s = Shw::new();
    let com: ComFn = Box::new(|_, _, gate| {
        gate.commit(); // 이미 탭으로 이동을 냈다
        Err("고르기 중 오류".to_string())
    });
    assert_eq!(s.show(com, Some("a.dwg"), dflt()), ShowResult::Tab);
    assert!(s.cmds().is_empty());
}

// 원본: ShowTest.test_edge_timeout_before_commit_window_and_late_worker_stops
#[test]
fn show_edge_timeout_before_commit_window_and_late_worker_stops() {
    let mut s = Shw::new();
    let (go, rx) = mpsc::channel::<()>();
    let late = Arc::new(Mutex::new(vec![]));
    let late2 = late.clone();
    let com: ComFn = Box::new(move |_, _, gate| {
        let _ = rx.recv_timeout(Duration::from_secs(5));
        late2.lock().unwrap().push(gate.commit()); // 시한 뒤엔 더 열지 않는다
        Ok(ShowOutcome::Tab)
    });
    assert_eq!(s.show(com, Some("a.dwg"), Shw::timing(ms(200), ms(3000))), ShowResult::Window);
    assert_eq!(s.cmds().len(), 1);
    go.send(()).unwrap();
    for _ in 0..100 {
        if !late.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(ms(20));
    }
    assert_eq!(*late.lock().unwrap(), vec![false]);
}

// 원본: ShowTest.test_edge_timeout_after_commit_no_window
#[test]
fn show_edge_timeout_after_commit_no_window() {
    let mut s = Shw::new();
    let (go, rx) = mpsc::channel::<()>();
    let com: ComFn = Box::new(move |_, _, gate| {
        gate.commit();
        let _ = rx.recv_timeout(Duration::from_secs(5)); // 고르기에서 멈춤
        Ok(ShowOutcome::Tab)
    });
    // 이동을 낸 뒤 더 기다리는 몫(+1초)을 줄여 ready_wait 를 0.1초로
    assert_eq!(s.show(com, Some("a.dwg"), Shw::timing(ms(200), ms(100))), ShowResult::Tab);
    assert!(s.cmds().is_empty());
    let _ = go.send(());
}

// 원본: ShowTest.test_edge_busy_lock_goes_window_without_com
#[test]
fn show_edge_busy_lock_goes_window_without_com() {
    let mut s = Shw::new();
    let called = Arc::new(Mutex::new(0));
    let called2 = called.clone();
    let com: ComFn = Box::new(move |_, _, _| {
        *called2.lock().unwrap() += 1;
        Ok(ShowOutcome::Tab)
    });
    let held = s.lock.lock().unwrap();
    let open = s.open_fn();
    let r = show_with(&s.lock, ShowTiming { lock_wait: ms(50), ..dflt() }, X, Some("a.dwg"), &mut |m| s.logs.push(m.to_string()), Some(com), open);
    drop(held);
    assert_eq!(r.unwrap(), ShowResult::Window);
    assert_eq!(*called.lock().unwrap(), 0);
    assert_eq!(s.cmds().len(), 1);
    assert!(s.logs.iter().any(|l| l.contains("앞의 폴더 열기가 끝나지 않아")));
}

// ===========================================================================
// ComFlowTest — show_com_locked 이하(가짜 드라이버)
// ===========================================================================

/// 가짜 탭 하나 — 만든 수·놓은 수를 센다.
struct FTab {
    id: i32,
    rel: Rc<RefCell<Vec<i32>>>,
}

impl Drop for FTab {
    fn drop(&mut self) {
        self.rel.borrow_mut().push(self.id);
    }
}

struct Ft {
    id: i32,
    frame: isize,
    win: isize,
    path: String,
}

struct Fake {
    frames: Vec<isize>,
    tabs: Vec<Ft>,
    active: Vec<(isize, isize)>,
    /// `send_tab_command(frame, n)` 가 그 창의 n 번째 탭을 맨 위로 올리는가
    activate_ok: bool,
    /// 탭 추가 단추가 눌리는가(눌리면 새 탭이 그 창 맨 앞에 생긴다)
    press_ok: bool,
    /// 새 탭이 이동하면 그 폴더에 닿는가
    arrives: bool,
    busy: bool,
    select_found: bool,
    calls: Vec<String>,
    made: Rc<Cell<usize>>,
    rel: Rc<RefCell<Vec<i32>>>,
}

impl Fake {
    /// 창 10(맨 앞)·20, 탭 1(창 20 · 탭 창 201 · X)·2(창 10 · 탭 창 101 · 다른 폴더).
    fn world() -> Fake {
        Fake {
            frames: vec![10, 20],
            tabs: vec![Ft { id: 1, frame: 20, win: 201, path: X.into() }, Ft { id: 2, frame: 10, win: 101, path: r"Q:\가짜\Y".into() }],
            active: vec![(20, 999), (10, 101)],
            activate_ok: true,
            press_ok: true,
            arrives: true,
            busy: false,
            select_found: true,
            calls: vec![],
            made: Rc::new(Cell::new(0)),
            rel: Rc::new(RefCell::new(vec![])),
        }
    }

    fn mk(&self, id: i32) -> FTab {
        self.made.set(self.made.get() + 1);
        FTab { id, rel: self.rel.clone() }
    }

    fn find(&self, t: &FTab) -> &Ft {
        self.tabs.iter().find(|x| x.id == t.id).unwrap()
    }

    fn active_of(&self, frame: isize) -> isize {
        self.active.iter().find(|(f, _)| *f == frame).map(|(_, a)| *a).unwrap_or(0)
    }

    /// 기록에서 쉬는 줄(`sleep`)은 없다 — 부른 동작만.
    fn log(&self) -> Vec<&str> {
        self.calls.iter().map(String::as_str).collect()
    }

    /// 만든 탭이 전부 놓였는가(원본의 `_com_release` 짝맞추기)
    fn all_released(&self) -> bool {
        self.made.get() == self.rel.borrow().len()
    }
}

impl TabDriver for Fake {
    type Tab = FTab;
    fn shell_tabs(&mut self, hwnd: Option<isize>) -> Vec<(isize, FTab)> {
        self.tabs.iter().filter(|t| hwnd.is_none() || hwnd == Some(t.frame)).map(|t| (t.frame, self.mk(t.id))).collect()
    }
    fn launch_explorer(&mut self, _path: &str) -> io::Result<()> {
        unreachable!("폴더 열기는 새 창을 직접 띄우지 않는다")
    }
    fn sleep(&mut self, _d: Duration) {
        std::thread::sleep(ms(5));
    }
    fn restore_if_minimized(&mut self, hwnd: isize) {
        self.calls.push(format!("restore {hwnd}"));
    }
    fn start_uia(&mut self) -> Result<(), u32> {
        Ok(())
    }
    fn add_button_exists(&mut self, _hwnd: isize) -> bool {
        true
    }
    fn invoke_add_button(&mut self, hwnd: isize) -> bool {
        self.calls.push(format!("press {hwnd}"));
        if self.press_ok {
            self.tabs.insert(0, Ft { id: 3, frame: hwnd, win: 103, path: String::new() }); // 새 탭이 마지막이 아니라 맨 앞에 와도 창 번호로 고른다
        }
        self.press_ok
    }
    fn navigate(&mut self, tab: &FTab, path: &str) -> Result<(), String> {
        self.calls.push(format!("nav {} {path}", tab.id));
        if self.arrives {
            self.tabs.iter_mut().find(|t| t.id == tab.id).unwrap().path = path.to_string();
        }
        Ok(())
    }
}

impl ShowDriver for Fake {
    fn cabinet_frames(&mut self) -> Vec<isize> {
        self.frames.clone()
    }
    fn tab_window(&mut self, tab: &FTab) -> isize {
        self.find(tab).win
    }
    fn tab_path(&mut self, tab: &FTab) -> String {
        self.find(tab).path.clone()
    }
    fn busy(&mut self, _tab: &FTab) -> bool {
        self.busy
    }
    fn active_tab(&mut self, frame: isize) -> isize {
        self.active_of(frame)
    }
    fn send_tab_command(&mut self, frame: isize, n: usize) {
        self.calls.push(format!("cmd {frame} {n}"));
        if self.activate_ok {
            if let Some(win) = self.tabs.iter().filter(|t| t.frame == frame).nth(n - 1).map(|t| t.win) {
                self.active.retain(|(f, _)| *f != frame);
                self.active.push((frame, win));
            }
        }
    }
    fn bring_front(&mut self, frame: isize) {
        self.calls.push(format!("front {frame}"));
    }
    fn select_item(&mut self, tab: &FTab, name: &str) -> Result<bool, String> {
        self.calls.push(format!("sel {} {name}", tab.id));
        Ok(self.select_found)
    }
}

/// 가짜 관문 — 세 질문에 각자 답한다.
struct G {
    commit: Box<dyn Fn() -> bool>,
    touch: Box<dyn Fn() -> bool>,
    live: Box<dyn Fn() -> bool>,
    ready: Duration,
}

impl G {
    fn open() -> G {
        G { commit: Box::new(|| true), touch: Box::new(|| true), live: Box::new(|| true), ready: ms(3000) }
    }
}

impl ShowGate for G {
    fn commit(&self) -> bool {
        (self.commit)()
    }
    fn can_touch(&self) -> bool {
        (self.touch)()
    }
    fn live(&self) -> bool {
        (self.live)()
    }
    fn ready_wait(&self) -> Duration {
        self.ready
    }
}

fn run_locked(d: &mut Fake, folder: &str, select: Option<&str>, gate: &G) -> (ShowOutcome, Vec<String>) {
    let mut logs = vec![];
    let r = show_com_locked(d, folder, select, gate, &mut |m| logs.push(m.to_string()));
    (r, logs)
}

// 원본: ComFlowTest.test_golden_reuse_selects_with_that_tab_pointer
#[test]
fn flow_golden_reuse_selects_with_that_tab_pointer() {
    let mut d = Fake::world();
    let (r, _) = run_locked(&mut d, X, Some("a.dwg"), &G::open());
    assert_eq!(r, ShowOutcome::Tab);
    assert_eq!(d.log(), ["cmd 20 1", "front 20", "sel 1 a.dwg"]);
    assert!(d.all_released());
    assert!(d.rel.borrow().contains(&1) && d.rel.borrow().contains(&2));
}

// 원본: ComFlowTest.test_regression_activate_fail_new_tab_in_front_window_releases_all
#[test]
fn flow_regression_activate_fail_new_tab_in_front_window_releases_all() {
    let mut d = Fake::world();
    d.activate_ok = false;
    let (r, _) = run_locked(&mut d, X, Some("a.dwg"), &G::open());
    assert_eq!(r, ShowOutcome::Tab);
    // 같은 폴더 탭(창 20)으로 못 바꾸면 맨 앞 창(10)에 새 탭 — 새 탭(3)으로 고른다
    assert_eq!(d.log(), ["cmd 20 1", "restore 10", "press 10", format!("nav 3 {X}").as_str(), "front 10", "sel 3 a.dwg"]);
    assert!(d.all_released()); // 모든 탭 + 새 탭
}

// 원본: ComFlowTest.test_edge_new_tab_never_arrives_opens_one_window
#[test]
fn flow_edge_new_tab_never_arrives_opens_one_window() {
    let mut d = Fake::world();
    d.activate_ok = false;
    d.arrives = false;
    let gate = G { ready: ms(200), ..G::open() };
    let (r, logs) = run_locked(&mut d, r"Q:\가짜\Z", Some("a.dwg"), &gate);
    assert_eq!(r, ShowOutcome::Lost);
    assert!(logs.iter().any(|l| l.contains("닿지 못해 새 창으로")), "{logs:?}");
    assert!(d.all_released());
    // 그 판정이 새 창 하나가 된다(진짜 흐름을 `show_with` 로)
    let mut s = Shw::new();
    let com: ComFn = Box::new(|f, sel, g| {
        let mut d = Fake::world();
        d.activate_ok = false;
        d.arrives = false;
        show_com(|| Ok(d), f, sel, g)
    });
    let r = s.show(com, Some("a.dwg"), Shw::timing(ms(5000), ms(200)));
    assert_eq!(r, ShowResult::Window);
    assert_eq!(s.cmds().len(), 1);
    assert_eq!(s.cmds()[0], OpenCommand::Select { exe: exe(), target: format!(r"{X}\a.dwg") });
}

// 원본: ComFlowTest.test_edge_select_tries_once_when_path_same_but_busy
#[test]
fn flow_edge_select_tries_once_when_path_same_but_busy() {
    let mut d = Fake::world();
    d.busy = true; // 경로는 같은데 Busy 가 계속 참
    d.tabs[0].path = "q:\\가짜\\x\\".into(); // 대소문자·끝 역슬래시만 다르다
    let tab = d.mk(1);
    let mut logs = vec![];
    assert!(select_item(&mut d, &tab, X, Some("a.dwg"), ms(200), &mut |m| logs.push(m.to_string()), &|| true));
    assert_eq!(d.log(), ["sel 1 a.dwg"]);
    drop(tab);
    assert!(d.all_released());
}

// 원본: ComFlowTest.test_edge_select_path_never_reached_returns_false
#[test]
fn flow_edge_select_path_never_reached_returns_false() {
    let mut d = Fake::world();
    d.tabs[0].path = r"C:\가짜\홈".into();
    let tab = d.mk(1);
    assert!(!select_item(&mut d, &tab, X, Some("a.dwg"), ms(200), &mut |_| {}, &|| true));
    assert!(d.log().is_empty()); // 고르기를 시도하지 않는다
}

// 원본: ComFlowTest.test_edge_abandoned_activate_sends_nothing
#[test]
fn flow_edge_abandoned_activate_sends_nothing() {
    let mut d = Fake::world();
    d.tabs.push(Ft { id: 4, frame: 10, win: 301, path: String::new() }); // 창 10 의 탭 둘 이상
    let gate = G { touch: Box::new(|| false), ..G::open() };
    assert!(!activate_tab(&mut d, 10, 201, &gate));
    assert!(d.log().is_empty());
}

// 원본: ComFlowTest.test_golden_new_tab_picked_by_new_tab_window_not_last
#[test]
fn flow_golden_new_tab_picked_by_new_tab_window_not_last() {
    let mut d = Fake::world();
    d.tabs.push(Ft { id: 4, frame: 10, win: 102, path: String::new() }); // 창 10 에 탭 둘(101·102) — 누르면 새 탭(103)이 맨 앞에 생긴다
    let mut logs = vec![];
    let new = new_tab(&mut d, 10, X, &G::open(), &mut |m| logs.push(m.to_string()));
    let new = new.expect("새 탭");
    assert_eq!(new.id, 3); // 마지막(4)이 아니라 새 탭 창(103)의 항목
    assert_eq!(d.log(), ["restore 10", "press 10", format!("nav 3 {X}").as_str()]);
    assert!(!d.rel.borrow().contains(&3)); // 돌려준 것은 호출부가 놓는다
    drop(new);
    assert!(d.all_released());
}

// 원본: ComFlowTest.test_edge_abandoned_new_tab_does_not_press_add
#[test]
fn flow_edge_abandoned_new_tab_does_not_press_add() {
    let mut d = Fake::world();
    let n = Cell::new(0);
    // 복원 전엔 살아 있고, 누르기 직전에 버려짐
    let gate = G { touch: Box::new(move || { n.set(n.get() + 1); n.get() == 1 }), ..G::open() };
    assert!(new_tab(&mut d, 10, X, &gate, &mut |_| {}).is_none());
    assert_eq!(d.log(), ["restore 10"]);
}

// 원본: ComFlowTest.test_edge_abandoned_new_tab_does_not_restore_window
#[test]
fn flow_edge_abandoned_new_tab_does_not_restore_window() {
    let mut d = Fake::world();
    let gate = G { touch: Box::new(|| false), ..G::open() };
    assert!(new_tab(&mut d, 10, X, &gate, &mut |_| {}).is_none());
    assert!(d.log().is_empty());
}

// 원본: ComFlowTest.test_golden_activate_tab_switches_until_target
#[test]
fn flow_golden_activate_tab_switches_until_target() {
    let mut d = Fake::world();
    d.tabs.clear();
    // 창 10 의 탭 셋 — 1 번 = 102, 2 번 = 201(목표), 3 번 = 103. 지금 맨 위는 101
    for (id, win) in [(1, 102), (2, 201), (3, 103)] {
        d.tabs.push(Ft { id, frame: 10, win, path: String::new() });
    }
    assert!(activate_tab(&mut d, 10, 201, &G::open()));
    assert_eq!(d.log(), ["cmd 10 1", "cmd 10 2"]);
}

// 원본: ComFlowTest.test_edge_abandoned_after_commit_no_front_no_select
#[test]
fn flow_edge_abandoned_after_commit_no_front_no_select() {
    let mut d = Fake::world();
    // 이동은 냈고(commit) 그 뒤 버려짐
    let gate = G { live: Box::new(|| false), ..G::open() };
    let (r, _) = run_locked(&mut d, X, Some("a.dwg"), &gate);
    assert_eq!(r, ShowOutcome::Tab);
    assert!(!d.log().contains(&"front 20"), "{:?}", d.log());
    assert!(!d.log().iter().any(|c| c.starts_with("sel")), "{:?}", d.log());
    // 닿았는지만 보고 고르지 않는다
    let mut d = Fake::world();
    let tab = d.mk(1);
    assert!(select_item(&mut d, &tab, X, Some("a.dwg"), ms(200), &mut |_| {}, &|| false));
    assert!(d.log().is_empty());
}

/// 원본에 없는 틈새 — 창이 없으면 아무 것도 만지지 않는다 · COM 초기화 실패는 로그 하나 + 새 창.
#[test]
fn flow_edge_no_frames_and_com_init_failure() {
    let mut d = Fake::world();
    d.frames.clear();
    let (r, _) = run_locked(&mut d, X, Some("a.dwg"), &G::open());
    assert_eq!(r, ShowOutcome::NoExplorer);
    assert!(d.log().is_empty());

    let mut s = Shw::new();
    let com: ComFn = Box::new(|f, sel, g| show_com(|| Err::<Fake, u32>(0x8001_0106), f, sel, g));
    assert_eq!(s.show(com, Some("a.dwg"), dflt()), ShowResult::Window);
    assert!(s.logs.iter().any(|l| l.contains("COM 초기화 실패(0x80010106)")), "{:?}", s.logs);
}

// ===========================================================================
// DeadlineTest
// ===========================================================================

// 원본: DeadlineTest.test_edge_late_log_after_abandon_dropped
#[test]
fn deadline_edge_late_log_after_abandon_dropped() {
    let mut s = Shw::new();
    let (go, rx) = mpsc::channel::<()>();
    let seen = Arc::new(Mutex::new(vec![]));
    let seen2 = seen.clone();
    let com: ComFn = Box::new(move |_, _, gate| {
        let _ = rx.recv_timeout(Duration::from_secs(5));
        gate.log("늦은 로그");
        seen2.lock().unwrap().push(gate.0.st.lock().unwrap().logs.is_empty()); // 버려진 뒤라 쌓이지 않는다
        Ok(ShowOutcome::Tab)
    });
    assert_eq!(s.show(com, None, Shw::timing(ms(100), ms(3000))), ShowResult::Window);
    go.send(()).unwrap();
    for _ in 0..100 {
        if !seen.lock().unwrap().is_empty() {
            break;
        }
        std::thread::sleep(ms(20));
    }
    assert_eq!(*seen.lock().unwrap(), vec![true]);
    assert!(!s.logs.iter().any(|l| l == "늦은 로그"));
}

// 원본: DeadlineTest.test_regression_committed_then_lost_after_deadline_opens_window
#[test]
fn deadline_regression_committed_then_lost_after_deadline_opens_window() {
    let mut s = Shw::new();
    let com: ComFn = Box::new(|_, _, gate| {
        gate.commit(); // 이동을 냄
        std::thread::sleep(ms(300)); // 시한(0.1초)을 넘겨 도착 판정
        Ok(ShowOutcome::Lost)
    });
    let how = s.show(com, Some("a.dwg"), Shw::timing(ms(100), ms(500)));
    assert_eq!((how, s.cmds().len()), (ShowResult::Window, 1));
}

// 원본: DeadlineTest.test_edge_commit_near_deadline_late_lost_worker_opens_one_window
/// 이동을 시한 직전에 내고 판정이 기다림(이동 시각+대기+1초)보다 늦게 와도 새 창은 정확히 하나.
#[test]
fn deadline_edge_commit_near_deadline_late_lost_worker_opens_one_window() {
    let mut s = Shw::new();
    let com: ComFn = Box::new(|_, _, gate| {
        std::thread::sleep(ms(150));
        gate.commit(); // 시한(0.2초) 직전에 이동
        std::thread::sleep(ms(1500)); // 이동 시각 + 0.1 + 1초를 넘김
        Ok(ShowOutcome::Lost)
    });
    let t0 = Instant::now();
    let how = s.show(com, Some("a.dwg"), Shw::timing(ms(200), ms(100)));
    let waited = t0.elapsed();
    assert_eq!((how, s.cmds().len()), (ShowResult::Tab, 0)); // 화면은 판정 전에 떠남
    assert!(waited > ms(1100), "{waited:?}"); // 이동 시각(0.15) + 0.1 + 1초까지는 기다렸다
    for _ in 0..150 {
        if !s.cmds().is_empty() {
            break;
        }
        std::thread::sleep(ms(20));
    }
    std::thread::sleep(ms(200));
    assert_eq!(s.cmds().len(), 1); // 일꾼이 한 번만 띄움
}
