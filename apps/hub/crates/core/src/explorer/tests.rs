use super::*;
use crate::testutil::EnvGuard;
use std::cell::RefCell;
use std::rc::Rc;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// 열기 방식 가짜 — 부른 것을 적어 둔다(원본 시험의 `_tabs`·`_startfile` 자리).
struct FakeOpener {
    windows: bool,
    tabs_result: Result<(bool, Vec<String>), String>,
    /// true 면 `tabs_result` 대신 "첫 폴더만 열고 나머지를 돌려주는" 실패를 낸다(`lambda d, log: (False, d[1:])`)
    tabs_first_only: bool,
    tabs_calls: Vec<Vec<String>>,
    started: Vec<String>,
    fail_startfile: bool,
}

impl FakeOpener {
    fn new(windows: bool) -> FakeOpener {
        FakeOpener { windows, tabs_result: Ok((true, vec![])), tabs_first_only: false, tabs_calls: vec![], started: vec![], fail_startfile: false }
    }
}

impl Opener for FakeOpener {
    fn is_windows(&self) -> bool {
        self.windows
    }
    fn tabs(&mut self, dirs: &[String], log: &mut dyn FnMut(&str)) -> Result<(bool, Vec<String>), String> {
        self.tabs_calls.push(dirs.to_vec());
        if self.tabs_first_only {
            log("AddButton 없음(가짜)");
            return Ok((false, dirs[1..].to_vec()));
        }
        self.tabs_result.clone()
    }
    fn startfile(&mut self, path: &str) -> io::Result<()> {
        if self.fail_startfile {
            return Err(io::Error::other("가짜 실패"));
        }
        self.started.push(path.to_string());
        Ok(())
    }
}

fn run(dirs: &[String], op: &mut FakeOpener) -> ((OpenMode, Vec<String>), Vec<String>) {
    let mut logs = vec![];
    let r = open_after_distribute(dirs, &mut |m: &str| logs.push(m.to_string()), op);
    (r, logs)
}

// 원본: tests/test_drawbom_drawing_path.py OpenAfterDistributeTest.test_1_limit
#[test]
fn over_limit_or_empty_is_list_and_touches_nothing() {
    let many: Vec<String> = (0..FOLDER_OPEN_TAB_LIMIT + 5).map(|i| format!("C:\\상한테스트{i}")).collect();
    let mut op = FakeOpener::new(true);
    let ((mode, dirs), logs) = run(&many, &mut op);
    assert_eq!((mode, dirs), (OpenMode::List, many.clone()));
    assert!(op.tabs_calls.is_empty() && op.started.is_empty());
    assert!(logs[0].contains("상한(10곳)을 넘어"), "{logs:?}");
    assert_eq!(run(&[], &mut op).0, (OpenMode::List, vec![]));
    // 정확히 상한이면 연다
    let ten: Vec<String> = many[..FOLDER_OPEN_TAB_LIMIT].to_vec();
    assert_eq!(run(&ten, &mut op).0 .0, OpenMode::Tabs);
}

// 원본: 같은 클래스 test_1b_tabs_ok — 중복·빈 값 제거
#[test]
fn tabs_ok_dedups_and_drops_empty() {
    let few: Vec<String> = (0..3).map(|i| format!("C:\\폴백테스트{i}")).collect();
    let mut input = few.clone();
    input.push(few[0].clone());
    input.push(String::new());
    let mut op = FakeOpener::new(true);
    assert_eq!(run(&input, &mut op).0, (OpenMode::Tabs, few.clone()));
    assert_eq!(op.tabs_calls, [few]);
    assert!(op.started.is_empty());
}

// 원본: test_2_fallback_remaining_only — 탭 자동화가 못 연 폴더만 창으로
#[test]
fn fallback_opens_only_remaining() {
    let few: Vec<String> = (0..3).map(|i| format!("C:\\폴백테스트{i}")).collect();
    let mut op = FakeOpener::new(true);
    op.tabs_first_only = true;
    let ((mode, _), logs) = run(&few, &mut op);
    assert_eq!(mode, OpenMode::Windows);
    assert_eq!(op.started, few[1..].iter().map(|d| win_path(d)).collect::<Vec<_>>());
    assert_eq!(logs, ["AddButton 없음(가짜)"]);
}

// 원본: test_3_exception_does_not_leak
#[test]
fn tabs_error_falls_back_to_windows_for_all() {
    let few: Vec<String> = (0..3).map(|i| format!("C:\\폴백테스트{i}")).collect();
    let mut op = FakeOpener::new(true);
    op.tabs_result = Err("uia 실패(가짜)".into());
    let ((mode, _), logs) = run(&few, &mut op);
    assert_eq!(mode, OpenMode::Windows);
    assert_eq!(op.started.len(), 3);
    assert!(logs[0].contains("예기치 않은 오류") && logs[0].contains("uia 실패(가짜)"));
}

// 원본: test_5_startfile_normalized (한 곳·여러 곳 모두 윈도 경로 모양으로 넘김)
#[test]
fn startfile_gets_normalized_paths() {
    let mut op = FakeOpener::new(true);
    run(&s(&["Z:/a/b/"]), &mut op);
    assert_eq!(op.started, ["Z:\\a\\b"]);
    let mut op = FakeOpener::new(true);
    op.tabs_result = Ok((false, s(&["Z:/a", "Z:/b/", "Z:/c\\d"])));
    run(&s(&["Z:/a", "Z:/b/", "Z:/c\\d"]), &mut op);
    assert_eq!(op.started, ["Z:\\a", "Z:\\b", "Z:\\c\\d"]);
}

// 원본: test_startfile_error_logged
#[test]
fn startfile_error_is_logged_with_count() {
    let mut op = FakeOpener::new(true);
    op.tabs_result = Ok((false, s(&["Z:/a", "Z:/b"])));
    op.fail_startfile = true;
    let ((mode, _), logs) = run(&s(&["Z:/a", "Z:/b"]), &mut op);
    assert_eq!(mode, OpenMode::Windows);
    assert!(logs.contains(&"[배포 후 열기] 2곳은 못 열었습니다.".to_string()), "{logs:?}");
    // 한 곳만 열 때 실패해도 "windows" 로 돌려주고 기록만 남긴다
    let mut op = FakeOpener::new(true);
    op.fail_startfile = true;
    let ((mode, dirs), logs) = run(&s(&["Z:/solo"]), &mut op);
    assert_eq!((mode, dirs), (OpenMode::Windows, s(&["Z:/solo"])));
    assert!(logs[0].starts_with("[배포 후 열기] 창 열기 실패 — Z:/solo ("));
}

#[test]
fn not_windows_gives_list_for_many_but_opens_single() {
    let mut op = FakeOpener::new(false);
    let ((mode, dirs), logs) = run(&s(&["a", "b"]), &mut op);
    assert_eq!((mode, dirs), (OpenMode::List, s(&["a", "b"])));
    assert_eq!(logs, ["[배포 후 열기] 윈도우가 아니라 목록으로 보여줍니다."]);
    assert!(op.tabs_calls.is_empty());
    assert_eq!(run(&s(&["one"]), &mut op).0 .0, OpenMode::Windows);
}

// 원본: tests/test_drawbom_tab_drawing_path.py test_open_all_fallback
#[test]
fn open_all_fallback_and_failure() {
    let mut op = FakeOpener::new(true);
    op.tabs_first_only = true;
    let mut logs = vec![];
    let r = open_all(&s(&["a", "b", "c", "d"]), &mut |m: &str| logs.push(m.to_string()), &mut op, 3);
    assert_eq!((r.opened, r.groups, r.failed.clone()), (4, 2, vec![]));
    assert_eq!(op.started.len(), 3); // 첫 묶음 2개 + 둘째 묶음(1개짜리)은 창으로
    let mut op = FakeOpener::new(true);
    op.fail_startfile = true;
    let r = open_all(&s(&["x"]), &mut |m: &str| logs.push(m.to_string()), &mut op, FOLDER_OPEN_TAB_LIMIT);
    assert_eq!(r.failed, ["x"]);
    assert!(logs.iter().any(|l| l == "[폴더 열기] 1곳은 못 열었습니다."));
    // chunk 0 은 1 로, 탭이 다 열리면 묶음 수만큼 센다
    let mut op = FakeOpener::new(true);
    let r = open_all(&s(&["a", "b", "c"]), &mut |_: &str| {}, &mut op, 0);
    assert_eq!((r.opened, r.groups), (3, 3));
    let mut op = FakeOpener::new(true);
    let r = open_all(&s(&["a", "b", "c"]), &mut |_: &str| {}, &mut op, 10);
    assert_eq!((r.opened, r.groups, op.tabs_calls.len()), (3, 1, 1));
}

// 원본: tests/test_drawbom_v1262_fix.py test_golden_absolute_explorer
#[test]
fn explorer_exe_is_absolute_under_systemroot() {
    let g = EnvGuard::new(&[("SystemRoot", Some(r"D:\Win"))]);
    assert_eq!(explorer_exe(), Path::new(r"D:\Win").join("explorer.exe").to_string_lossy());
    drop(g);
    let _g = EnvGuard::new(&[("SystemRoot", None)]);
    assert_eq!(explorer_exe(), Path::new(r"C:\Windows").join("explorer.exe").to_string_lossy());
}

#[test]
fn split_existing_and_count_files() {
    let d = tempfile::tempdir().unwrap();
    let have = d.path().join("있음");
    std::fs::create_dir(&have).unwrap();
    std::fs::write(have.join("a.txt"), b"1").unwrap();
    std::fs::write(have.join("b.txt"), b"2").unwrap();
    std::fs::create_dir(have.join("하위")).unwrap();
    std::fs::write(have.join("하위").join("c.txt"), b"3").unwrap();
    let (h, p) = (have.to_string_lossy().into_owned(), d.path().join("없음").to_string_lossy().into_owned());
    let (got_have, got_gone) = split_existing(&[h.clone(), p.clone(), h.clone(), String::new()]);
    assert_eq!((got_have, got_gone), (vec![h], vec![p.clone()]));
    assert_eq!(count_files(&have), Some(2)); // 하위 폴더 안은 세지 않음
    assert_eq!(count_files(Path::new(&p)), None);
    assert_eq!(OPEN_ALL_CONFIRM, 30);
}

// ───── 탭 열기 흐름(가짜 탐색기) ─────

#[derive(Default)]
struct World {
    /// 지금 있는 탐색기 창들의 (hwnd, 탭 수)
    windows: Vec<(isize, usize)>,
    /// 탐색기를 띄운 뒤 몇 번째 `shell_tabs(None)` 부터 새 창이 보이는가(None 이면 영영 안 보임)
    appear_after: Option<usize>,
    polls: usize,
    launched: Vec<String>,
    navigated: Vec<String>,
    restores: usize,
    uia_error: Option<u32>,
    button: bool,
    invoke_works: bool,
    /// invoke 가 탭을 실제로 늘리는가
    invoke_adds_tab: bool,
    navigate_error: Option<String>,
    launch_error: bool,
}

struct FakeDriver(Rc<RefCell<World>>);

impl TabDriver for FakeDriver {
    type Tab = usize;

    fn shell_tabs(&mut self, hwnd: Option<isize>) -> Vec<(isize, usize)> {
        let mut w = self.0.borrow_mut();
        if hwnd.is_none() {
            w.polls += 1;
            if !w.launched.is_empty() && w.appear_after.is_some_and(|n| w.polls > n) && !w.windows.iter().any(|(h, _)| *h == 500) {
                w.windows.push((500, 1));
            }
        }
        let mut out = vec![];
        for (h, n) in &w.windows {
            if hwnd.is_none() {
                out.push((*h, 0));
            } else if Some(*h) == hwnd {
                out.extend((0..*n).map(|i| (*h, i)));
            }
        }
        out
    }
    fn launch_explorer(&mut self, path: &str) -> io::Result<()> {
        let mut w = self.0.borrow_mut();
        if w.launch_error {
            return Err(io::Error::other("explorer 못 띄움(가짜)"));
        }
        w.launched.push(path.to_string());
        Ok(())
    }
    fn sleep(&mut self, _d: Duration) {}
    fn restore_if_minimized(&mut self, _hwnd: isize) {
        self.0.borrow_mut().restores += 1;
    }
    fn start_uia(&mut self) -> Result<(), u32> {
        self.0.borrow().uia_error.map_or(Ok(()), Err)
    }
    fn add_button_exists(&mut self, _hwnd: isize) -> bool {
        self.0.borrow().button
    }
    fn invoke_add_button(&mut self, hwnd: isize) -> bool {
        let mut w = self.0.borrow_mut();
        if !w.invoke_works {
            return false;
        }
        if w.invoke_adds_tab {
            if let Some(win) = w.windows.iter_mut().find(|(h, _)| *h == hwnd) {
                win.1 += 1;
            }
        }
        true
    }
    fn navigate(&mut self, _tab: &usize, path: &str) -> Result<(), String> {
        let mut w = self.0.borrow_mut();
        match w.navigate_error.clone() {
            Some(e) => Err(e),
            None => {
                w.navigated.push(path.to_string());
                Ok(())
            }
        }
    }
}

fn world(f: impl FnOnce(&mut World)) -> Rc<RefCell<World>> {
    let mut w = World { windows: vec![(100, 2)], appear_after: Some(2), button: true, invoke_works: true, invoke_adds_tab: true, ..Default::default() };
    f(&mut w);
    Rc::new(RefCell::new(w))
}

type Opened = Result<(bool, Vec<String>), String>;

fn locked(w: &Rc<RefCell<World>>, dirs: &[&str]) -> (Opened, Vec<String>) {
    let mut logs = vec![];
    let r = open_locked(&mut FakeDriver(w.clone()), &s(dirs), &mut |m: &str| logs.push(m.to_string()));
    (r, logs)
}

// 원본: tests/test_drawbom_drawing_path.py test_4b_explorer_arg_normalized — 첫 폴더는 윈도 경로 모양으로 explorer 에 넘기고, 새 창이 안 보이면 나머지를 돌려준다
#[test]
fn first_dir_is_launched_normalized_and_missing_window_returns_rest() {
    let w = world(|w| w.appear_after = None);
    let (r, logs) = locked(&w, &["Z:/a/b", "Z:/a\\b/"]);
    assert_eq!(r, Ok((false, s(&["Z:/a\\b/"]))));
    assert_eq!(w.borrow().launched, ["Z:\\a\\b"]);
    assert_eq!(w.borrow().polls, 1 + 40); // 처음 한 번 + 최대 8초(200ms x 40)
    assert_eq!(logs, ["[배포 후 열기] 새 탐색기 창을 찾지 못했습니다 — 나머지는 창으로 엽니다"]);
}

#[test]
fn full_tab_flow_opens_each_dir_in_new_tab() {
    let w = world(|_| {});
    let (r, logs) = locked(&w, &["Z:/a", "Z:/b/", "Z:/c\\d"]);
    assert_eq!(r, Ok((true, vec![])));
    assert_eq!(w.borrow().navigated, ["Z:\\b", "Z:\\c\\d"]);
    assert_eq!(logs, ["[배포 후 열기] Z:\\a", "[배포 후 열기] Z:\\b", "[배포 후 열기] Z:\\c\\d"]);
    assert_eq!(w.borrow().windows, [(100, 2), (500, 3)]);
    assert!(w.borrow().restores >= 3); // 새 창 복원 한 번 + 탭마다 한 번
}

#[test]
fn single_dir_stops_after_window_appears() {
    let w = world(|_| {});
    assert_eq!(locked(&w, &["Z:/solo"]).0, Ok((true, vec![])));
    assert_eq!(w.borrow().restores, 0);
}

#[test]
fn uia_failure_and_missing_button_fall_back_with_rest() {
    let w = world(|w| w.uia_error = Some(0x8000_4005));
    let (r, logs) = locked(&w, &["Z:/a", "Z:/b", "Z:/c"]);
    assert_eq!(r, Ok((false, s(&["Z:/b", "Z:/c"]))));
    assert_eq!(logs[1], "[배포 후 열기] UI Automation 준비 실패(0x80004005) — 나머지는 창으로 엽니다");
    let w = world(|w| w.button = false);
    let (r, logs) = locked(&w, &["Z:/a", "Z:/b"]);
    assert_eq!(r, Ok((false, s(&["Z:/b"]))));
    assert!(logs[1].contains("AddButton") && logs[1].contains("지원하지 않습니다"));
}

#[test]
fn per_tab_failures_are_logged_and_skipped() {
    // 버튼을 못 누름
    let w = world(|w| w.invoke_works = false);
    let (r, logs) = locked(&w, &["Z:/a", "Z:/b"]);
    assert_eq!(r, Ok((true, vec![])));
    assert_eq!(logs[1], "[배포 후 열기] 탭 추가 실패 — Z:/b");
    // 눌렀는데 탭이 안 늘어남(30번 기다린 뒤 포기)
    let w = world(|w| w.invoke_adds_tab = false);
    let (_, logs) = locked(&w, &["Z:/a", "Z:/b"]);
    assert_eq!(logs[1], "[배포 후 열기] 새 탭을 못 찾았습니다 — Z:/b");
    assert!(w.borrow().navigated.is_empty());
    // 이동 실패
    let w = world(|w| w.navigate_error = Some("hr=0x80004005".into()));
    let (r, logs) = locked(&w, &["Z:/a", "Z:/b"]);
    assert_eq!(r, Ok((true, vec![])));
    assert_eq!(logs[1], "[배포 후 열기] 이동 실패 — Z:/b (hr=0x80004005)");
}

#[test]
fn launch_failure_is_an_error_for_the_caller() {
    let w = world(|w| w.launch_error = true);
    assert_eq!(locked(&w, &["Z:/a", "Z:/b"]).0, Err("explorer 못 띄움(가짜)".to_string()));
}

// ───── 전용 스레드·시간 제한 ─────

fn run_threaded<D: TabDriver + 'static>(factory: impl FnOnce() -> Result<D, u32> + Send + 'static, dirs: &[&str], deadline: Duration) -> ((bool, Vec<String>), Vec<String>) {
    let mut logs = vec![];
    let r = open_dirs_with(&s(dirs), &mut |m: &str| logs.push(m.to_string()), factory, deadline);
    (r, logs)
}

#[test]
fn deadline_formula() {
    assert_eq!(tabs_deadline(3), Duration::from_secs(17));
    assert_eq!(tabs_deadline(1), Duration::from_secs(11));
}

// 드라이버는 전용 스레드 안에서 만들어지고, 기록은 호출 스레드로 온다
#[test]
fn threaded_flow_delivers_logs_to_caller() {
    let caller = std::thread::current().id();
    let ((ok, rest), logs) = run_threaded(
        move || {
            assert_ne!(std::thread::current().id(), caller);
            Ok(FakeDriver(world(|_| {})))
        },
        &["Z:/a", "Z:/b"],
        Duration::from_secs(10),
    );
    assert!(ok && rest.is_empty());
    assert_eq!(logs, ["[배포 후 열기] Z:\\a", "[배포 후 열기] Z:\\b"]);
}

#[test]
fn com_init_failure_opens_everything_as_windows() {
    let ((ok, rest), logs) = run_threaded(|| Err::<FakeDriver, u32>(0x8001_0106), &["Z:/a", "Z:/b"], Duration::from_secs(10));
    assert_eq!((ok, rest), (false, s(&["Z:/a", "Z:/b"])));
    assert_eq!(logs, ["[배포 후 열기] COM 초기화 실패(0x80010106) — 창으로 엽니다"]);
}

#[test]
fn explorer_launch_error_and_panic_fall_back_for_all() {
    let ((ok, rest), logs) = run_threaded(|| Ok(FakeDriver(world(|w| w.launch_error = true))), &["Z:/a", "Z:/b"], Duration::from_secs(10));
    assert_eq!((ok, rest), (false, s(&["Z:/a", "Z:/b"])));
    assert!(logs[0].contains("탭 자동화 중 예기치 않은 오류") && logs[0].contains("explorer 못 띄움(가짜)"));
    let ((ok, rest), logs) = run_threaded(|| -> Result<FakeDriver, u32> { panic!("COM 부품이 멈춤(가짜)") }, &["Z:/a", "Z:/b"], Duration::from_secs(10));
    assert_eq!((ok, rest), (false, s(&["Z:/a", "Z:/b"])));
    assert!(logs[0].contains("COM 부품이 멈춤(가짜)"), "{logs:?}");
}

// 원본 "멈춘 COM 호출" 사고 — 시간 안에 안 끝나면 그 스레드는 두고 전부 창으로
#[test]
fn hung_thread_times_out_and_falls_back() {
    struct Hung;
    impl TabDriver for Hung {
        type Tab = ();
        fn shell_tabs(&mut self, _h: Option<isize>) -> Vec<(isize, ())> {
            std::thread::sleep(Duration::from_secs(3)); // 끝나지 않는 COM 호출 흉내
            vec![]
        }
        fn launch_explorer(&mut self, _p: &str) -> io::Result<()> {
            Ok(())
        }
        fn restore_if_minimized(&mut self, _h: isize) {}
        fn start_uia(&mut self) -> Result<(), u32> {
            Ok(())
        }
        fn add_button_exists(&mut self, _h: isize) -> bool {
            true
        }
        fn invoke_add_button(&mut self, _h: isize) -> bool {
            true
        }
        fn navigate(&mut self, _t: &(), _p: &str) -> Result<(), String> {
            Ok(())
        }
    }
    let t0 = Instant::now();
    let ((ok, rest), logs) = run_threaded(|| Ok(Hung), &["Z:/a", "Z:/b"], Duration::from_millis(300));
    assert!(t0.elapsed() < Duration::from_secs(2), "기다리지 않고 돌아와야 한다: {:?}", t0.elapsed());
    assert_eq!((ok, rest), (false, s(&["Z:/a", "Z:/b"])));
    assert_eq!(logs, ["[배포 후 열기] 0초가 지나도 끝나지 않아 창으로 전환합니다(자동화 스레드는 그대로 두고 계속 진행합니다)"]);
}

#[cfg(not(windows))]
#[test]
fn system_opener_without_windows_cannot_do_tabs_or_startfile() {
    let mut op = SystemOpener;
    assert!(!op.is_windows());
    let mut logs = vec![];
    assert_eq!(op.tabs(&s(&["a", "b"]), &mut |m: &str| logs.push(m.to_string())), Ok((false, s(&["a", "b"]))));
    assert!(logs[0].contains("탭 자동화 준비가 안 됐습니다"));
    assert!(op.startfile("a").unwrap_err().to_string().contains("os.startfile 없음"));
}
