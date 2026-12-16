//! 분류 배포 뒤 폴더를 탐색기 창 하나에 탭으로 연다. 원본: drawbom/core/explorer.py
//! (옛 MDesign `tools/drawing_path_gui.py` 의 `open_after_distribute` 와 COM/UIA 도우미를 옮긴 것)
//!
//! Windows 에서만 탭 자동화가 된다. 탭 자동화가 안 되면(기능 탐지 실패·예외·시간 초과) 폴더마다 창으로 연다([`Opener::startfile`]).
//! 폴더가 [`FOLDER_OPEN_TAB_LIMIT`] 곳을 넘거나 Windows 가 아니면 열지 않고 목록([`OpenMode::List`])을 돌려준다 — 화면이 목록을 보여준다.
//! 도면 검색의 [폴더 열기] 는 [`show`] 모듈(원본 1.44.0 `show_in_folder`): 맨 앞 탐색기 창에 새 탭으로 열고 파일을 고른다.
//!
//! **워커 스레드에서 부른다**(COM STA 를 이 모듈이 새로 만드는 전용 스레드에서 초기화한다). 탭 하나에 0.6~0.9초, 멈춘 COM 호출은
//! 최대 `8 + 3 x 폴더 수` 초까지 기다리므로 화면 스레드에서 부르면 그동안 화면이 멈춘다.
//!
//! 옛 설계 기록(사용자 결정 2026-09-20): 분류명칭별 배포가 끝나면 배포된 폴더들을 탐색기 창 하나에 탭으로 연다. 공식 수단은 없다 —
//! explorer.exe 스위치 · IWebBrowser2::Navigate2(navOpenInNewTab) · IShellBrowser::BrowseObject(SBSP_NEWBROWSER) · 셸 verb
//! "opennewtab" 전부 새 창이 되거나(무시되거나) 조건이 안 맞는다. 되는 길은 하나뿐이다 — UI Automation 으로 탭 줄의
//! "새 탭 추가" 버튼(AutomationId "AddButton", 표시 이름은 한국어라도 이 값은 언어 무관)을 직접 찾아 InvokePattern::Invoke() 로 빈 탭을
//! 만들고, IShellWindows 를 다시 열거해 늘어난 항목(=그 새 탭)을 찾아 IWebBrowser2::Navigate2 로 경로를 넣는 것이다.
//! 합성 키 입력(SendInput 류)은 쓰지 않는다 — 사용자가 그 순간 다른 창을 클릭하면 주소창 문자열과 Enter 가 엉뚱한 창에 들어간다
//! (실측: 타이밍에 따라 절반쯤 실패).
//!
//! 원본과 다른 점: 원본은 ctypes 로 vtable 자리를 직접 불렀다(IDispatch 는 이름으로). 이 판은 `windows` 크레이트의 같은 COM 인터페이스
//! (IShellWindows·IWebBrowser2·IUIAutomation)를 쓴다 — 부르는 순서·AutomationId·시간 제한은 같다. 탭 열기 흐름은 [`TabDriver`] 뒤에 두어
//! 창 없이 시험하고, 진짜 COM 은 `explorer/com.rs`(Windows 전용)가 맡는다.

use std::collections::HashSet;
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::paths::win_path;

#[cfg(windows)]
mod com;
pub mod show;

/// 탭 하나 여는 데 0.6~0.9초 걸린다(실측). 조사 결과가 권한 상한 8~10 중 위쪽 끝을 썼다 — 10개면 첫 창 포함 6~9초로 참을 만하지만
/// 30개면 20초 안팎이라 실무에서 못 쓴다. 자동화가 안 되는 시스템에서 폴더마다 새 창을 띄우는 폴백도 창이 너무 많으면 마찬가지로
/// 못 쓰므로 같은 숫자를 쓴다.
pub const FOLDER_OPEN_TAB_LIMIT: usize = 10;
/// 배포 폴더 다시 열기·목록 창의 [모두 열기] (0.5.0, 사용자 요청 2026-09-29) — 이보다 많으면 화면이 "N개를 엽니다" 한 번 묻는다.
pub const OPEN_ALL_CONFIRM: usize = 30;

/// `%SystemRoot%\explorer.exe`(1.26.2 — 작업 폴더가 %TEMP% 라 이름만 주면 거기 놓인 같은 이름 파일을 먼저 찾을 수 있다).
/// SystemRoot 가 없으면 `C:\Windows`.
pub fn explorer_exe() -> String {
    let root = std::env::var("SystemRoot").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| r"C:\Windows".to_string());
    Path::new(&root).join("explorer.exe").to_string_lossy().into_owned()
}

/// 열기 방식 둘을 바꿔 끼우는 자리 — 진짜 구현은 [`SystemOpener`], 시험은 가짜.
pub trait Opener {
    /// 탭 자동화를 시도할 수 있는 OS 인가(원본 `os.name == "nt"`).
    fn is_windows(&self) -> bool {
        cfg!(windows)
    }
    /// `dirs[0]` 은 새 탐색기 창, 나머지는 그 창에 탭으로. `Ok((성공, 아직 못 연 폴더))` — 실패해도 `dirs[0]` 은 이미 열려 있을 수 있어
    /// 두 번째 값에서 뺀다. `Err` 는 예기치 않은 오류.
    fn tabs(&mut self, dirs: &[String], log: &mut dyn FnMut(&str)) -> Result<(bool, Vec<String>), String>;
    /// `os.startfile` — 폴더를 기본 창으로 연다.
    fn startfile(&mut self, path: &str) -> io::Result<()>;
}

/// 진짜 열기 — Windows 는 COM 탭 자동화·ShellExecute, 다른 OS 는 아무 것도 못 한다.
pub struct SystemOpener;

impl Opener for SystemOpener {
    fn tabs(&mut self, dirs: &[String], log: &mut dyn FnMut(&str)) -> Result<(bool, Vec<String>), String> {
        Ok(open_dirs_in_explorer_tabs(dirs, log))
    }

    fn startfile(&mut self, path: &str) -> io::Result<()> {
        #[cfg(windows)]
        {
            com::shell_open(path)
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            Err(io::Error::other("os.startfile 없음(Windows 전용)"))
        }
    }
}

// ===========================================================================
// 탭 열기 흐름 (COM 뒤에 둠)
// ===========================================================================

/// 탐색기 탭 자동화에 필요한 동작 — 진짜는 `com::ComDriver`. `Tab` 은 IWebBrowser2 하나(버리면 놓는다).
pub trait TabDriver {
    type Tab;
    /// 프레임 HWND 가 `hwnd` 인 탭 전부 `(hwnd, 탭)`. `None` 이면 거르지 않고 전부(새로 생긴 창을 찾을 때 씀).
    fn shell_tabs(&mut self, hwnd: Option<isize>) -> Vec<(isize, Self::Tab)>;
    /// `explorer.exe <경로>` 를 띄운다.
    fn launch_explorer(&mut self, path: &str) -> io::Result<()>;
    fn sleep(&mut self, d: Duration) {
        std::thread::sleep(d);
    }
    /// 최소화된 창은 UI Automation 트리에 AddButton 이 안 잡힌다(실측). 포커스를 뺏지 않고 복원한다(SW_SHOWNOACTIVATE).
    fn restore_if_minimized(&mut self, hwnd: isize);
    /// UI Automation 준비. 실패하면 HRESULT.
    fn start_uia(&mut self) -> Result<(), u32>;
    /// 탭 줄의 '새 탭 추가' 버튼(AutomationId "AddButton")이 있는가 — **기능 탐지**(윈도우 버전으로 가르지 않는다).
    fn add_button_exists(&mut self, hwnd: isize) -> bool;
    /// 버튼을 새로 찾아 InvokePattern::Invoke() — 빈 탭 하나가 생긴다. 못 찾거나 못 누르면 false.
    fn invoke_add_button(&mut self, hwnd: isize) -> bool;
    /// IWebBrowser2::Navigate2.
    fn navigate(&mut self, tab: &Self::Tab, path: &str) -> Result<(), String>;
}

/// 원본 `_open_dirs_in_explorer_tabs_locked` — 드라이버가 이 스레드에 COM 을 올려 둔 뒤에만 부른다.
/// `Ok((성공 여부, 아직 못 연 폴더 목록))`. `Err` 는 원본에서 예외로 새던 경우(탐색기를 못 띄움).
fn open_locked<D: TabDriver>(d: &mut D, dirs: &[String], log: &mut dyn FnMut(&str)) -> Result<(bool, Vec<String>), String> {
    let before: HashSet<isize> = d.shell_tabs(None).into_iter().map(|(h, _)| h).collect();

    d.launch_explorer(&win_path(&dirs[0])).map_err(|e| e.to_string())?;
    let mut hwnd = 0isize;
    for _ in 0..40 {
        // 최대 8초
        d.sleep(Duration::from_millis(200));
        let fresh: Vec<isize> = d.shell_tabs(None).into_iter().map(|(h, _)| h).filter(|h| !before.contains(h)).collect();
        if let Some(h) = fresh.first() {
            hwnd = *h;
            break;
        }
    }
    if hwnd == 0 {
        log("[배포 후 열기] 새 탐색기 창을 찾지 못했습니다 — 나머지는 창으로 엽니다");
        return Ok((false, dirs[1..].to_vec()));
    }
    log(&format!("[배포 후 열기] {}", win_path(&dirs[0])));

    if dirs.len() == 1 {
        return Ok((true, vec![]));
    }

    d.restore_if_minimized(hwnd);

    if let Err(hr) = d.start_uia() {
        log(&format!("[배포 후 열기] UI Automation 준비 실패(0x{hr:08x}) — 나머지는 창으로 엽니다"));
        return Ok((false, dirs[1..].to_vec()));
    }
    if !d.add_button_exists(hwnd) {
        log("[배포 후 열기] 이 시스템은 탐색기 탭 자동화(AddButton)를 지원하지 않습니다 — 나머지는 창으로 엽니다");
        return Ok((false, dirs[1..].to_vec()));
    }
    // 자리 확인만 했다 — 실제로 누를 때는 매번 새로 찾는다

    for path in &dirs[1..] {
        d.restore_if_minimized(hwnd);
        let n0 = d.shell_tabs(Some(hwnd)).len();
        if !d.invoke_add_button(hwnd) {
            log(&format!("[배포 후 열기] 탭 추가 실패 — {path}"));
            continue;
        }
        let mut new = None;
        for _ in 0..30 {
            // 최대 3초
            d.sleep(Duration::from_millis(100));
            let mut cur = d.shell_tabs(Some(hwnd));
            if cur.len() > n0 {
                new = cur.pop().map(|(_, t)| t);
                break;
            }
        }
        let Some(new) = new else {
            log(&format!("[배포 후 열기] 새 탭을 못 찾았습니다 — {path}"));
            continue;
        };
        match d.navigate(&new, &win_path(path)) {
            Ok(()) => log(&format!("[배포 후 열기] {}", win_path(path))),
            Err(e) => log(&format!("[배포 후 열기] 이동 실패 — {path} ({e})")),
        }
    }
    Ok((true, vec![]))
}

/// 원본 `_open_dirs_in_explorer_tabs_com` — 드라이버를 만들고(COM 초기화) 실제 작업. 반드시 전용 스레드 안에서만 부른다.
fn com_work<D, F>(factory: F, dirs: &[String], log: &mut dyn FnMut(&str)) -> (bool, Vec<String>)
where
    D: TabDriver,
    F: FnOnce() -> Result<D, u32>,
{
    let mut d = match factory() {
        Ok(d) => d,
        Err(hr) => {
            log(&format!("[배포 후 열기] COM 초기화 실패(0x{hr:08x}) — 창으로 엽니다"));
            return (false, dirs.to_vec());
        }
    };
    match open_locked(&mut d, dirs, log) {
        Ok(r) => r,
        Err(e) => {
            log(&format!("[배포 후 열기] 탭 자동화 중 예기치 않은 오류 — 창으로 엽니다 ({e})"));
            (false, dirs.to_vec())
        }
    }
}

/// 폴더 하나당 폴링 루프 상한(8초)들의 합보다 넉넉하게 — `8 + 3 x 폴더 수` 초.
pub fn tabs_deadline(n_dirs: usize) -> Duration {
    Duration::from_secs(8 + 3 * n_dirs as u64)
}

enum Msg {
    Log(String),
    Done(Result<(bool, Vec<String>), String>),
}

/// `dirs[0]` 은 새 탐색기 창으로 열고, 나머지는 그 창에 탭으로 붙인다. `(성공 여부, 아직 못 연 폴더 목록)`.
///
/// **COM 초기화 자리 — 호출 스레드가 아니라 전용 스레드에 STA 로 초기화한다.** 다른 탐색기 창이 응답 없는 상태거나 네트워크 경로가
/// 느리면 IWebBrowser2 속성 하나(HWND·LocationURL)를 읽는 단일 COM 호출이 **끝나지 않고 멈출 수 있다**(직접 돌려서 실측 — 반복 실행 중
/// 한 번, 폴더 3개짜리 열기가 40초를 넘겨도 안 끝났다). COM 호출은 밖에서 강제로 끊을 수 없으므로, **시간을 정해 두고 그 안에 안 끝나면
/// 그 스레드는 버려두고 폴백으로 넘어간다** — 스레드 하나가 남아 있어도 다음 배포·다음 실행에는 영향이 없다.
/// 스레드 안의 기록은 통로로 받아 호출 스레드가 `log` 를 부른다(`log` 가 `Send` 가 아니어도 된다).
pub fn open_dirs_with<D, F>(dirs: &[String], log: &mut dyn FnMut(&str), factory: F, deadline: Duration) -> (bool, Vec<String>)
where
    D: TabDriver + 'static,
    F: FnOnce() -> Result<D, u32> + Send + 'static,
{
    let (tx, rx) = mpsc::channel::<Msg>();
    let owned: Vec<String> = dirs.to_vec();
    let spawned = std::thread::Builder::new().name("drawbom-explorer-tabs".into()).spawn(move || {
        let tx_log = tx.clone();
        let res = catch_unwind(AssertUnwindSafe(|| {
            com_work(factory, &owned, &mut |m: &str| {
                let _ = tx_log.send(Msg::Log(m.to_string()));
            })
        }));
        let _ = tx.send(Msg::Done(res.map_err(|p| panic_text(&p))));
    });
    if let Err(e) = spawned {
        log(&format!("[배포 후 열기] 탭 자동화 중 예기치 않은 오류 — 창으로 엽니다 ({e})"));
        return (false, dirs.to_vec());
    }

    let end = Instant::now() + deadline;
    loop {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(Msg::Log(m)) => log(&m),
            Ok(Msg::Done(Ok(v))) => return v,
            Ok(Msg::Done(Err(e))) => {
                log(&format!("[배포 후 열기] 탭 자동화 중 예기치 않은 오류 — 창으로 엽니다 ({e})"));
                return (false, dirs.to_vec());
            }
            Err(_) => {
                // 시간 초과(스레드는 그대로 두고 계속 진행) — 연결이 끊긴 경우도 같은 폴백
                log(&format!(
                    "[배포 후 열기] {:.0}초가 지나도 끝나지 않아 창으로 전환합니다(자동화 스레드는 그대로 두고 계속 진행합니다)",
                    deadline.as_secs_f64()
                ));
                return (false, dirs.to_vec());
            }
        }
    }
}

fn panic_text(p: &Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "알 수 없는 오류".to_string())
}

/// 진짜 COM 으로 탭을 연다(Windows 가 아니면 준비 안 됨 → 전부 창으로).
fn open_dirs_in_explorer_tabs(dirs: &[String], log: &mut dyn FnMut(&str)) -> (bool, Vec<String>) {
    #[cfg(windows)]
    {
        open_dirs_with(dirs, log, com::ComDriver::new, tabs_deadline(dirs.len()))
    }
    #[cfg(not(windows))]
    {
        log("[배포 후 열기] 이 시스템에서는 탭 자동화 준비가 안 됐습니다 — 나머지는 창으로 엽니다");
        (false, dirs.to_vec())
    }
}

// ===========================================================================
// 열기 규칙
// ===========================================================================

/// 빈 값·겹침을 빼고 처음 나온 순서를 지킨다.
fn dedup_keep_order(seq: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    seq.iter().filter(|x| !x.is_empty() && seen.insert(x.as_str())).cloned().collect()
}

/// 열기 결과 — 원본의 `"tabs"` · `"windows"` · `"list"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenMode {
    /// 탐색기 창 하나에 탭으로 열었다.
    Tabs,
    /// 자동화가 안 되거나(기능 탐지 실패) 중간에 실패해서 폴더마다 새 창을 하나씩 띄웠다.
    Windows,
    /// 아무 것도 열지 않았다 — 폴더가 상한을 넘었거나(많으면 창을 그만큼 띄우는 것도 못 쓴다), 아예 없거나, Windows 가 아닐 때.
    List,
}

/// `distribute()` 가 돌려준 폴더들을 사용자 결정대로 연다(2026-09-20 결정). `(모드, 실제로 연 폴더 목록)`.
/// 실패는 밖으로 새지 않는다 — 전부 `log` 로 한 줄 남기고 다음 폴백으로 내려간다.
pub fn open_after_distribute(dirs: &[String], log: &mut dyn FnMut(&str), opener: &mut dyn Opener) -> (OpenMode, Vec<String>) {
    let dirs = dedup_keep_order(dirs);
    if dirs.is_empty() {
        return (OpenMode::List, vec![]);
    }

    if dirs.len() > FOLDER_OPEN_TAB_LIMIT {
        log(&format!("[배포 후 열기] 폴더 {}곳 — 상한({FOLDER_OPEN_TAB_LIMIT}곳)을 넘어 자동으로 열지 않고 목록으로 보여줍니다.", dirs.len()));
        return (OpenMode::List, dirs);
    }

    if dirs.len() == 1 {
        if let Err(e) = opener.startfile(&win_path(&dirs[0])) {
            log(&format!("[배포 후 열기] 창 열기 실패 — {} ({e})", dirs[0]));
        }
        return (OpenMode::Windows, dirs);
    }

    if !opener.is_windows() {
        log("[배포 후 열기] 윈도우가 아니라 목록으로 보여줍니다.");
        return (OpenMode::List, dirs);
    }

    let (ok, remaining) = match opener.tabs(&dirs, log) {
        Ok(r) => r,
        Err(e) => {
            log(&format!("[배포 후 열기] 예기치 않은 오류 — 창으로 엽니다 ({e})"));
            (false, dirs.clone())
        }
    };
    if ok {
        return (OpenMode::Tabs, dirs);
    }

    let mut fail = 0;
    for d in &remaining {
        if let Err(e) = opener.startfile(&win_path(d)) {
            fail += 1;
            log(&format!("[배포 후 열기] 창 열기 실패 — {d} ({e})"));
        }
    }
    if fail > 0 {
        log(&format!("[배포 후 열기] {fail}곳은 못 열었습니다."));
    }
    (OpenMode::Windows, dirs)
}

/// `(있는 폴더, 사라진 폴더)` — 순서 유지·겹침 제거.
pub fn split_existing(dirs: &[String]) -> (Vec<String>, Vec<String>) {
    dedup_keep_order(dirs).into_iter().partition(|d| Path::new(d).is_dir())
}

/// 폴더 바로 아래 파일 수(하위 폴더 안은 세지 않음). 못 읽으면 None.
pub fn count_files(path: &Path) -> Option<usize> {
    let mut n = 0;
    for e in std::fs::read_dir(path).ok()? {
        let e = e.ok()?;
        // 원본 `DirEntry.is_file()` 처럼 바로가기(심볼릭 링크)는 따라가고, 못 읽으면 파일이 아닌 것으로 센다
        if std::fs::metadata(e.path()).map(|m| m.is_file()).unwrap_or(false) {
            n += 1;
        }
    }
    Some(n)
}

/// [`open_all`] 의 결과.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OpenAllResult {
    pub opened: usize,
    pub failed: Vec<String>,
    pub groups: usize,
}

/// 모든 폴더를 연다 — `chunk`(탭 상한 10)개씩 나눠 탐색기 창 여러 개에 탭으로(기존 COM 방식), 자동화가 안 되거나 실패한 것은 폴더마다
/// `startfile`. 실패를 밖으로 던지지 않는다. **워커 스레드에서** 부른다(COM STA).
pub fn open_all(dirs: &[String], log: &mut dyn FnMut(&str), opener: &mut dyn Opener, chunk: usize) -> OpenAllResult {
    let dirs = dedup_keep_order(dirs);
    let chunk = chunk.max(1);
    let mut res = OpenAllResult::default();

    fn one(d: &str, res: &mut OpenAllResult, log: &mut dyn FnMut(&str), opener: &mut dyn Opener) {
        match opener.startfile(&win_path(d)) {
            Ok(()) => res.opened += 1,
            Err(e) => {
                res.failed.push(d.to_string());
                log(&format!("[폴더 열기] 창 열기 실패 — {d} ({e})"));
            }
        }
    }

    for part in dirs.chunks(chunk) {
        res.groups += 1;
        if part.len() == 1 || !opener.is_windows() {
            for d in part {
                one(d, &mut res, log, opener);
            }
            continue;
        }
        let (ok, remaining) = match opener.tabs(part, log) {
            Ok(r) => r,
            Err(e) => {
                log(&format!("[폴더 열기] 예기치 않은 오류 — 창으로 엽니다 ({e})"));
                (false, part.to_vec())
            }
        };
        if ok {
            res.opened += part.len();
            continue;
        }
        res.opened += part.len().saturating_sub(remaining.len());
        for d in &remaining {
            one(d, &mut res, log, opener);
        }
    }
    if !res.failed.is_empty() {
        log(&format!("[폴더 열기] {}곳은 못 열었습니다.", res.failed.len()));
    }
    res
}

#[cfg(test)]
mod tests;
