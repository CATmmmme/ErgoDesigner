//! 도면 검색 [폴더 열기] — 맨 앞 탐색기 창에 탭으로 열고 항목 고르기. 원본: drawbom/core/explorer.py 1.44.0 의 `show_in_folder`
//! 이하(사용자 결정 2026-12-01, R0722 로 옮김).
//!
//! 붙일 창 = z-순서 맨 위 탐색기 창(CabinetWClass). 같은 폴더 탭이 있으면 그 탭을 앞으로(WM_COMMAND 0xA221 n =
//! Ctrl+n 과 같은 비공개 명령 — 키 입력이 아님). 없으면 배포 뒤 열기와 같은 AddButton 방식으로 새 탭 + Navigate2. 탭 창 짝짓기는
//! IServiceProvider → IShellBrowser::GetWindow(= 그 탭의 ShellTabWindowClass). 방법 출처: w4po/ExplorerTabUtility
//! (MIT, ExplorerWatcher.cs). 탐색기 창이 없거나 탭 붙이기가 실패하면 `explorer.exe /select,"경로"` 새 창.
//!
//! 합성 키 입력(SendInput 류)은 쓰지 않는다. **작업 스레드에서** 부른다 — COM 은 이 안에서 만든 전용 STA 스레드가 맡고, 멈추면
//! 스레드는 버려두고 새 창으로 간다(`SHOW_DEADLINE`). 한 번에 하나(모듈 잠금).
//!
//! 원본과 다른 점: 원본은 ctypes vtable 호출, 이 판은 `windows` 크레이트 COM 인터페이스를 쓴다(`explorer/com.rs`, Windows 전용).
//! 판단(`plan_show`·`dir_key`·`open_command`)은 순수 함수, 진짜 COM 은 [`ShowDriver`] 뒤에 두어 창 없이 시험한다.
//! COM 포인터 해제는 Rust 의 Drop 이 맡는다(원본 `_com_release` 짝맞추기 대응).

use std::collections::HashSet;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

use super::{explorer_exe, panic_text, TabDriver};
use crate::paths::win_path;

/// 다른 [폴더 열기]가 끝나기를 기다리는 상한 — 넘으면 새 창.
pub const SHOW_LOCK_WAIT: Duration = Duration::from_secs(10);
/// 탭 작업 전체 상한 — COM 이 멈추면 스레드는 버려두고 새 창.
pub const SHOW_DEADLINE: Duration = Duration::from_secs(8);
/// 새 탭이 폴더로 옮겨 가기를 기다리는 상한 — 닿으면 고르기, 못 닿으면 새 창.
/// (이동을 낸 시각 + 이만큼 + 1초까지는 `SHOW_DEADLINE` 이 지나도 그 판정을 기다린다)
pub const SHOW_READY_WAIT: Duration = Duration::from_secs(3);

/// 고름·다른 고름 풂·보이게·포커스(원본 `_SVSI_SELECT`).
pub const SVSI_SELECT: i32 = 1 | 4 | 8 | 16;

/// 한 번에 하나(원본 `_SHOW_LOCK`).
static SHOW_LOCK: Mutex<()> = Mutex::new(());

const POLL: Duration = Duration::from_millis(100);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// 시간 상한 셋 — 시험이 줄여 쓴다(원본은 모듈 변수를 mock.patch 했다).
#[derive(Debug, Clone, Copy)]
pub struct ShowTiming {
    pub lock_wait: Duration,
    pub deadline: Duration,
    pub ready_wait: Duration,
}

impl Default for ShowTiming {
    fn default() -> Self {
        ShowTiming { lock_wait: SHOW_LOCK_WAIT, deadline: SHOW_DEADLINE, ready_wait: SHOW_READY_WAIT }
    }
}

// ===========================================================================
// 결정 — COM 과 뗀 순수 함수
// ===========================================================================

/// 같은 폴더 비교용 — 대소문자·구분자·끝 역슬래시 무시(원본 `dir_key`).
pub fn dir_key(p: &str) -> String {
    let t = p.trim();
    win_path(if t.is_empty() { "." } else { t }).to_lowercase().trim_end_matches('\\').to_string()
}

/// 어느 창·탭에 열지(원본 `plan_show` 의 돌려줌 값).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowPlan {
    /// 같은 폴더 탭이 이미 있다 — 가장 위 창의 것.
    Reuse { frame: isize, tab: isize },
    /// 맨 앞 창에 새 탭.
    New { frame: isize },
}

/// 어느 창·탭에 열지 — COM 과 뗀 결정. `frames`: z-순서(위→아래) 보이는 탐색기 창. `tabs`: `(창, 탭 창, 보이는 폴더)`.
/// 탐색기가 없으면 None.
pub fn plan_show(frames: &[isize], tabs: &[(isize, isize, String)], folder: &str) -> Option<ShowPlan> {
    let first = *frames.first()?;
    let key = dir_key(folder);
    let hit = tabs
        .iter()
        .filter_map(|(f, t, p)| {
            let rank = frames.iter().position(|x| x == f)?;
            (*t != 0 && !p.is_empty() && dir_key(p) == key).then_some((rank, *f, *t))
        })
        .min_by_key(|h| h.0);
    Some(match hit {
        Some((_, frame, tab)) => ShowPlan::Reuse { frame, tab },
        None => ShowPlan::New { frame: first },
    })
}

/// 새 창 명령(원본 `open_command`) — 고를 이름이 있으면 `"explorer" /select,"폴더\이름"`(따옴표를 그대로 넘긴다), 없으면 `[explorer, 폴더]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenCommand {
    Select { exe: String, target: String },
    Folder { exe: String, folder: String },
}

/// `ntpath.join(a, b)` — b 는 파일 이름 하나.
fn nt_join(a: &str, b: &str) -> String {
    if a.is_empty() || a.ends_with(['\\', '/']) || (a.len() == 2 && a.ends_with(':')) {
        format!("{a}{b}")
    } else {
        format!("{a}\\{b}")
    }
}

pub fn open_command(folder: &str, select: Option<&str>, exe: Option<&str>) -> OpenCommand {
    let exe = exe.map(String::from).unwrap_or_else(explorer_exe);
    match select.filter(|s| !s.is_empty()) {
        Some(s) => OpenCommand::Select { exe, target: nt_join(folder, s) },
        None => OpenCommand::Folder { exe, folder: folder.to_string() },
    }
}

impl OpenCommand {
    /// 실제로 띄운다. 새 창 하나 — 못 띄우면 오류.
    pub fn spawn(&self) -> io::Result<()> {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use std::process::Command;
            match self {
                OpenCommand::Select { exe, target } => Command::new(exe).raw_arg(format!("/select,\"{target}\"")).spawn().map(|_| ()),
                OpenCommand::Folder { exe, folder } => Command::new(exe).arg(folder).spawn().map(|_| ()),
            }
        }
        #[cfg(not(windows))]
        {
            Err(io::Error::other("탐색기 새 창은 윈도 전용입니다"))
        }
    }
}

// ===========================================================================
// COM 뒤 — 시험은 가짜
// ===========================================================================

/// [`TabDriver`] 에 더해 탭 창 짝짓기·폴더 읽기·고르기·창 앞으로 — 진짜는 `com::ComDriver`.
pub trait ShowDriver: TabDriver {
    /// 보이는 탐색기 창(CabinetWClass) — z-순서 위에서 아래로.
    fn cabinet_frames(&mut self) -> Vec<isize>;
    /// 그 탭의 창(ShellTabWindowClass). 못 얻으면 0.
    fn tab_window(&mut self, tab: &Self::Tab) -> isize;
    /// 탭이 보여 주는 폴더(Document.Folder.Self.Path). 못 읽으면 "".
    fn tab_path(&mut self, tab: &Self::Tab) -> String;
    fn busy(&mut self, tab: &Self::Tab) -> bool;
    /// 활성 탭 = 창 안 맨 위 ShellTabWindowClass. 없으면 0.
    fn active_tab(&mut self, frame: isize) -> isize;
    /// `WM_COMMAND 0xA221 n`(Ctrl+n 과 같은 비공개 명령 — 키 입력 아님, 시간 상한 1초).
    fn send_tab_command(&mut self, frame: isize, n: usize);
    /// 최소화면 복원(SW_RESTORE) 후 앞으로 — 방금 사용자가 누른 프로그램이라 허용된다.
    fn bring_front(&mut self, frame: isize);
    /// 폴더 안에서 `name` 을 찾아 고른다. `Ok(false)` = 찾지 못함.
    fn select_item(&mut self, tab: &Self::Tab, name: &str) -> Result<bool, String>;
}

/// 시한 관문 — 진짜는 [`Gate`], 시험은 가짜. 원본 `gate(commit)` 의 세 쓰임을 가른 것.
pub trait ShowGate {
    /// 이동을 냈다고 적는다(그 시각부터 도착 판정 몫 `ready_wait`+1초를 더 기다린다). 버려졌고 아직 이동 전이면 false.
    fn commit(&self) -> bool;
    /// 화면을 건드려도 되나(버려졌고 아직 이동 전이면 거짓). 원본 `gate(False)`.
    fn can_touch(&self) -> bool;
    /// 아직 버려지지 않았나(읽기만). 원본 `gate(None)`.
    fn live(&self) -> bool;
    fn ready_wait(&self) -> Duration;
}

/// 도착 판정까지의 결과(원본 `"tab"`·`"none"`·`"fail"`·`"lost"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowOutcome {
    Tab,
    /// 탐색기 창이 없다.
    NoExplorer,
    /// 아무 것도 안 엶.
    Fail,
    /// 새 탭이 폴더에 닿지 못함 — 새 창으로.
    Lost,
}

/// 맨 앞 탐색기 창에 새 탭 → Navigate2. 돌려줌: 새 탭 또는 None(원본 `_new_tab`).
fn new_tab<D: ShowDriver>(d: &mut D, frame: isize, folder: &str, gate: &dyn ShowGate, log: &mut dyn FnMut(&str)) -> Option<D::Tab> {
    if !gate.can_touch() {
        return None; // 버려졌으면 창을 복원하지도 않는다
    }
    d.restore_if_minimized(frame);
    if d.start_uia().is_err() {
        log("[폴더 열기] UI Automation 준비 실패 — 새 창으로 엽니다");
        return None;
    }
    let mut before = tab_windows(d, frame);
    before.insert(0); // 탭 창을 못 얻은 항목(0)은 새 탭으로 치지 않는다
    if !(d.add_button_exists(frame) && gate.can_touch() && d.invoke_add_button(frame)) {
        log("[폴더 열기] 탐색기 탭 추가 버튼을 못 눌렀습니다 — 새 창으로 엽니다");
        return None;
    }
    for _ in 0..30 {
        // 최대 3초
        d.sleep(POLL);
        let Some(new) = fresh_tab(d, frame, &before) else { continue };
        let go = if gate.commit() { d.navigate(&new, folder) } else { Err("시한이 지나 그만둠".to_string()) };
        return match go {
            Ok(()) => Some(new),
            Err(e) => {
                log(&format!("[폴더 열기] 새 탭 이동 실패 — 새 창으로 엽니다 ({e})"));
                None
            }
        };
    }
    log("[폴더 열기] 새 탭을 못 찾았습니다 — 새 창으로 엽니다");
    None
}

/// 창의 탭 창 핸들 집합(원본 `_tab_windows`).
fn tab_windows<D: ShowDriver>(d: &mut D, frame: isize) -> HashSet<isize> {
    let tabs = d.shell_tabs(Some(frame));
    tabs.iter().map(|(_, t)| d.tab_window(t)).collect()
}

/// 누르기 전에 없던 탭 창의 탭(원본 `_fresh_tab`) — 아직 없으면 None.
fn fresh_tab<D: ShowDriver>(d: &mut D, frame: isize, before: &HashSet<isize>) -> Option<D::Tab> {
    let mut new = None;
    for (_, t) in d.shell_tabs(Some(frame)) {
        if new.is_none() && !before.contains(&d.tab_window(&t)) {
            new = Some(t);
        }
    }
    new
}

/// 탭이 `folder` 로 옮겨 가기를 기다린 뒤(상한 `ready_wait`) `name` 을 고른다(없으면 기다리기만) — 원본 `_select_item`.
/// 돌려줌: 탭이 folder 에 닿았는가. 상한이 지나도 경로만 같으면(Busy 가 계속 참이어도) 한 번 고른다 — 닿은 것.
/// 경로가 끝내 다르면 false(호출부가 새 창으로 연다, 사용자 결정 2026-12-01 A). 못 고른 것은 log 만.
/// `live()` 가 거짓(시한이 지나 버려짐)이면 도착 판정만 하고 고르지 않는다.
fn select_item<D: ShowDriver>(
    d: &mut D,
    tab: &D::Tab,
    folder: &str,
    name: Option<&str>,
    ready_wait: Duration,
    log: &mut dyn FnMut(&str),
    live: &dyn Fn() -> bool,
) -> bool {
    let key = dir_key(folder);
    let end = Instant::now() + ready_wait;
    loop {
        let there = dir_key(&d.tab_path(tab)) == key;
        if there && !d.busy(tab) {
            break;
        }
        if Instant::now() > end {
            if !there {
                log("[폴더 열기] 새 탭이 폴더에 닿지 못해 새 창으로 엽니다");
                return false;
            }
            break;
        }
        d.sleep(POLL);
    }
    let Some(name) = name.filter(|n| !n.is_empty()) else { return true };
    if !live() {
        return true;
    }
    match d.select_item(tab, name) {
        Ok(true) => {}
        Ok(false) => log(&format!("[폴더 열기] 폴더 안에서 찾지 못해 고르지 않았습니다 — {name}")),
        Err(e) => log(&format!("[폴더 열기] 고르기 실패 — {name} ({e})")),
    }
    true
}

/// 창의 탭을 `tab` 으로 바꾼다 — 0xA221 n(1..탭 수)을 차례로 보내 맨 위 탭이 tab 이 될 때까지(순번 대응은 보장 없음).
/// 보낼 때마다 `can_touch` — 시한이 지나 버려졌으면 더 바꾸지 않는다(원본 `_activate_tab`).
fn activate_tab<D: ShowDriver>(d: &mut D, frame: isize, tab: isize, gate: &dyn ShowGate) -> bool {
    if d.active_tab(frame) == tab {
        return true;
    }
    let n_tabs = d.shell_tabs(Some(frame)).len();
    for n in 1..=n_tabs {
        if !gate.can_touch() {
            return false;
        }
        let before = d.active_tab(frame);
        d.send_tab_command(frame, n);
        for _ in 0..5 {
            // 최대 0.5초 — 바뀌거나 목표가 될 때까지
            let cur = d.active_tab(frame);
            if cur == tab {
                return true;
            }
            if cur != before {
                break;
            }
            d.sleep(POLL);
        }
    }
    false
}

/// COM 이 이 스레드에 STA 로 올라간 뒤에만. 이동을 낸 뒤에도 버려졌으면(`live()` 거짓) 창을 앞으로 가져오거나 고르지 않는다
/// (원본 `_show_com_locked`).
pub fn show_com_locked<D: ShowDriver>(d: &mut D, folder: &str, select: Option<&str>, gate: &dyn ShowGate, log: &mut dyn FnMut(&str)) -> ShowOutcome {
    let live = || gate.live();
    let frames = d.cabinet_frames();
    if frames.is_empty() {
        return ShowOutcome::NoExplorer;
    }
    let frame = {
        let tabs = d.shell_tabs(None);
        let info: Vec<(isize, isize, String)> = tabs.iter().map(|(h, p)| (*h, d.tab_window(p), d.tab_path(p))).collect();
        match plan_show(&frames, &info, folder) {
            Some(ShowPlan::Reuse { frame, tab }) => {
                let idx = info.iter().position(|(_, t, _)| *t == tab).expect("계획의 탭은 목록에서 나왔다");
                if activate_tab(d, frame, tab, gate) {
                    if !gate.commit() {
                        return ShowOutcome::Fail;
                    }
                    if live() {
                        d.bring_front(frame);
                    }
                    if let Some(name) = select {
                        select_item(d, &tabs[idx].1, folder, Some(name), gate.ready_wait(), log, &live);
                    }
                    return ShowOutcome::Tab;
                }
                log("[폴더 열기] 열려 있는 같은 폴더 탭으로 바꾸지 못해 새 탭으로 엽니다");
                frames[0]
            }
            Some(ShowPlan::New { frame }) => frame,
            None => return ShowOutcome::NoExplorer,
        }
    }; // 탭 포인터는 여기서 놓는다(원본 finally)
    let Some(new) = new_tab(d, frame, folder, gate, log) else { return ShowOutcome::Fail };
    if live() {
        d.bring_front(frame);
    }
    if select_item(d, &new, folder, select, gate.ready_wait(), log, &live) {
        ShowOutcome::Tab
    } else {
        ShowOutcome::Lost
    }
}

/// COM 초기화 + 실제 작업 — 전용 스레드 안에서만(원본 `_show_com`). `factory` 가 이 스레드에 COM 을 STA 로 올린다.
pub fn show_com<D, F>(factory: F, folder: &str, select: Option<&str>, gate: &Gate) -> Result<ShowOutcome, String>
where
    D: ShowDriver,
    F: FnOnce() -> Result<D, u32>,
{
    let mut log = |m: &str| gate.log(m);
    let mut d = match factory() {
        Ok(d) => d,
        Err(hr) => {
            log(&format!("[폴더 열기] COM 초기화 실패(0x{hr:08x}) — 새 창으로 엽니다"));
            return Ok(ShowOutcome::Fail);
        }
    };
    Ok(show_com_locked(&mut d, folder, select, gate, &mut log))
}

// ===========================================================================
// 시한 — 멈춘 COM 은 버려두고 새 창
// ===========================================================================

struct State {
    abandoned: bool,
    committed: Option<Instant>,
    handed: bool,
    opened: bool,
    result: Option<Result<ShowOutcome, String>>,
    logs: Vec<String>,
}

struct Shared {
    st: Mutex<State>,
    cv: Condvar,
    ready_wait: Duration,
}

/// 일꾼 스레드가 쥐는 관문 — 호출 스레드와 상태를 나눈다(원본 `_run_with_deadline` 의 `gate`·`wlog`).
#[derive(Clone)]
pub struct Gate(Arc<Shared>);

impl Gate {
    /// 일꾼의 기록 — 버려진 뒤에는 버린다. 호출 스레드가 받아 `log` 를 부른다(`log` 가 `Send` 가 아니어도 된다).
    pub fn log(&self, msg: &str) {
        let mut st = lock(&self.0.st);
        if !st.abandoned {
            st.logs.push(msg.to_string());
            self.0.cv.notify_all();
        }
    }
}

impl ShowGate for Gate {
    fn commit(&self) -> bool {
        let mut st = lock(&self.0.st);
        if st.abandoned && st.committed.is_none() {
            return false;
        }
        st.committed.get_or_insert_with(Instant::now);
        true
    }
    fn can_touch(&self) -> bool {
        let st = lock(&self.0.st);
        !(st.abandoned && st.committed.is_none())
    }
    fn live(&self) -> bool {
        !lock(&self.0.st).abandoned
    }
    fn ready_wait(&self) -> Duration {
        self.0.ready_wait
    }
}

/// 일꾼이 돌려줄 일 — `(폴더, 고를 이름, 관문)`. 진짜는 [`show_com`], 시험은 가짜.
pub type ComFn = Box<dyn FnOnce(&str, Option<&str>, &Gate) -> Result<ShowOutcome, String> + Send>;
/// 새 창을 띄우는 동작 — 시험은 명령만 적는다.
pub type OpenFn = Arc<dyn Fn(&OpenCommand) -> io::Result<()> + Send + Sync>;

/// 새 창을 **많아야 한 번** 띄운다.
fn window(sh: &Shared, open: &dyn Fn() -> io::Result<()>) -> io::Result<()> {
    {
        let mut st = lock(&sh.st);
        if st.opened {
            return Ok(());
        }
        st.opened = true;
    }
    open()
}

/// 쌓인 기록을 호출 스레드가 내보내고, 결과가 오거나 `until` 이 될 때까지 기다린다.
fn wait_result(sh: &Shared, until: Instant, log: &mut dyn FnMut(&str)) {
    let mut st = lock(&sh.st);
    loop {
        if !st.logs.is_empty() {
            let logs = std::mem::take(&mut st.logs);
            drop(st);
            logs.iter().for_each(|m| log(m));
            st = lock(&sh.st);
            continue;
        }
        let now = Instant::now();
        if st.result.is_some() || now >= until {
            return;
        }
        st = sh.cv.wait_timeout(st, until - now).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// `com` 을 전용 스레드에서 돌리고 결과대로 새 창을 **많아야 한 번** 띄운다(원본 `_run_with_deadline`). 돌려줌: [`ShowResult`].
///
/// 시한이 지났는데 이동 전이면 버리고 새 창. 이동 뒤라 기다려도 판정이 안 오면 화면은 `Tab` 으로 떠나고, 일꾼이 나중에 못 닿았다고
/// (`Lost`·`Fail`·`NoExplorer`) 판정하면 그 일꾼이 새 창을 띄운다 — 새 창은 잠금 아래 표시로 한 번만. 버려진 뒤의 로그는 버린다.
fn run_with_deadline(
    com: ComFn,
    folder: &str,
    select: Option<&str>,
    log: &mut dyn FnMut(&str),
    t: ShowTiming,
    open_window: Arc<dyn Fn() -> io::Result<()> + Send + Sync>,
) -> io::Result<ShowResult> {
    let sh = Arc::new(Shared {
        st: Mutex::new(State { abandoned: false, committed: None, handed: false, opened: false, result: None, logs: vec![] }),
        cv: Condvar::new(),
        ready_wait: t.ready_wait,
    });
    let gate = Gate(sh.clone());
    let (f, s, open2) = (folder.to_string(), select.map(String::from), open_window.clone());
    let spawned = std::thread::Builder::new().name("drawbom-explorer-show".into()).spawn(move || {
        let r = catch_unwind(AssertUnwindSafe(|| com(&f, s.as_deref(), &gate))).unwrap_or_else(|p| Err(panic_text(&p)));
        let late = {
            let mut st = lock(&gate.0.st);
            st.result = Some(r.clone());
            gate.0.cv.notify_all();
            st.handed
        };
        // 화면은 "tab" 으로 떠났다 — 못 닿았으니 여기서 새 창
        if late && matches!(r, Ok(ShowOutcome::Lost | ShowOutcome::Fail | ShowOutcome::NoExplorer)) {
            let _ = window(&gate.0, &*open2);
        }
    });
    if let Err(e) = spawned {
        log(&format!("[폴더 열기] 탭 작업 중 오류 ({e})"));
        window(&sh, &*open_window)?;
        return Ok(ShowResult::Window);
    }

    wait_result(&sh, Instant::now() + t.deadline, log);
    let at = {
        let mut st = lock(&sh.st);
        if st.result.is_none() && st.committed.is_none() {
            st.abandoned = true;
        }
        st.committed
    };
    if let Some(at) = at {
        wait_result(&sh, at + t.ready_wait + Duration::from_secs(1), log);
    }
    let (v, committed) = {
        let mut st = lock(&sh.st);
        let committed = st.committed.is_some();
        if st.result.is_none() {
            st.abandoned = true;
            st.handed = committed;
        }
        (st.result.clone(), committed)
    };
    wait_result(&sh, Instant::now(), log); // 남은 기록
    match v {
        None => {
            log(&format!("[폴더 열기] {:.0}초가 지나도 탭 작업이 끝나지 않았습니다", t.deadline.as_secs_f64()));
            if committed {
                return Ok(ShowResult::Tab);
            }
        }
        Some(Err(e)) => {
            log(&format!("[폴더 열기] 탭 작업 중 오류 ({e})"));
            if committed {
                return Ok(ShowResult::Tab);
            }
        }
        Some(Ok(ShowOutcome::Tab)) => return Ok(ShowResult::Tab),
        Some(Ok(_)) => {}
    }
    window(&sh, &*open_window)?;
    Ok(ShowResult::Window)
}

/// 열린 방식(원본 `"tab"`·`"window"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShowResult {
    Tab,
    Window,
}

/// 한 번에 하나의 잠금을 `wait` 까지 기다려 잡는다.
fn acquire(m: &Mutex<()>, wait: Duration) -> Option<MutexGuard<'_, ()>> {
    let end = Instant::now() + wait;
    loop {
        match m.try_lock() {
            Ok(g) => return Some(g),
            Err(TryLockError::Poisoned(e)) => return Some(e.into_inner()),
            Err(TryLockError::WouldBlock) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Err(TryLockError::WouldBlock) => return None,
        }
    }
}

/// [`show_in_folder`] 의 몸통 — 잠금·COM 일·새 창 띄우기를 바꿔 끼울 수 있다(시험).
pub fn show_with(
    show_lock: &Mutex<()>,
    t: ShowTiming,
    folder: &str,
    select: Option<&str>,
    log: &mut dyn FnMut(&str),
    com: Option<ComFn>,
    open: OpenFn,
) -> io::Result<ShowResult> {
    let folder = win_path(folder);
    let select = select.filter(|s| !s.is_empty());
    let exe = explorer_exe();
    let open_window: Arc<dyn Fn() -> io::Result<()> + Send + Sync> = {
        let (f, s) = (folder.clone(), select.map(String::from));
        Arc::new(move || open(&open_command(&f, s.as_deref(), Some(&exe))))
    };
    if let Some(com) = com {
        if let Some(_guard) = acquire(show_lock, t.lock_wait) {
            return run_with_deadline(com, &folder, select, log, t, open_window);
        }
        log("[폴더 열기] 앞의 폴더 열기가 끝나지 않아 새 창으로 엽니다");
    }
    open_window()?;
    Ok(ShowResult::Window)
}

/// `folder` 를 맨 앞 탐색기 창에 탭으로 열고 `select`(이름)를 고른다. 돌려줌 [`ShowResult`].
///
/// 탐색기 창이 없거나 탭 작업이 실패·시한 초과거나 새 탭이 폴더에 닿지 못하면 새 창([`open_command`]). 새 창을 못 띄우면 `Err`.
/// **작업 스레드에서** 부른다 — COM 은 이 안에서 만든 전용 STA 스레드가 맡는다. 한 번에 하나(모듈 잠금).
pub fn show_in_folder(folder: &str, select: Option<&str>, log: &mut dyn FnMut(&str)) -> io::Result<ShowResult> {
    show_with(&SHOW_LOCK, ShowTiming::default(), folder, select, log, system_com(), Arc::new(OpenCommand::spawn))
}

fn system_com() -> Option<ComFn> {
    #[cfg(windows)]
    {
        Some(Box::new(|f, s, g| show_com(super::com::ComDriver::new, f, s, g)))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests;
