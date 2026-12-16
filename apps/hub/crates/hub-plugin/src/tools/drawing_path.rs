//! 도면 복사(W3) 의 화면 명령(`drawing_path_*`) — 규칙은 `drawbom_core::tools::drawing_path`, 화면은 `web/js/tools/drawing_path.js`.
//! 오래 걸리는 일(검색·복사·배포·분류 읽기)은 `#[tauri::command(async)]` 로 일꾼 스레드에서 돌고, 진행·로그는 이벤트로 화면에 보낸다:
//! `drawing_path:log` `{run, text, level}` · `drawing_path:progress` `{run, i, n}`. `run` 은 화면이 정한 실행 이름(탭 id + 종류) — 취소는 같은 이름으로 `drawing_path_cancel`.
//! 설정은 화면이 `settings_*` 공통 명령으로 읽고 쓰고, 여기는 값을 받아 규칙만 돌린다(인스턴스 섹션 이름 `drawing_path#2` 를 몰라도 된다).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use drawbom_core::explorer::{self, OpenMode, Opener, SystemOpener};
use drawbom_core::tools::drawing_index::inventory::InvEnv;
use drawbom_core::tools::drawing_path::process::{self, DistributeResult, ProcessResult};
use drawbom_core::tools::drawing_path::{self as dp, ui};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

type Runs = Mutex<HashMap<String, Arc<AtomicBool>>>;

fn runs() -> &'static Runs {
    static R: OnceLock<Runs> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 실행 하나의 중지 표 — 같은 이름이 이미 돌고 있으면 거절한다(겹쳐 돌리면 같은 엑셀을 두 번 고친다)
struct RunGuard {
    run: String,
    stop: Arc<AtomicBool>,
}

impl RunGuard {
    fn start(run: &str) -> Result<RunGuard, String> {
        let mut g = runs().lock().map_err(|_| "실행 표 잠금 오류".to_string())?;
        if g.contains_key(run) {
            return Err("이미 실행 중입니다.".to_string());
        }
        let stop = Arc::new(AtomicBool::new(false));
        g.insert(run.to_string(), stop.clone());
        Ok(RunGuard { run: run.to_string(), stop })
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        if let Ok(mut g) = runs().lock() {
            g.remove(&self.run);
        }
    }
}

/// 로그·진행을 화면에 보내는 도우미 — 진행은 50ms 마다만(행마다 보내면 화면이 밀린다)
struct Feed {
    app: AppHandle,
    run: String,
    last: Instant,
}

impl Feed {
    fn new(app: &AppHandle, run: &str) -> Feed {
        Feed { app: app.clone(), run: run.to_string(), last: Instant::now() - Duration::from_secs(1) }
    }
    fn log(&self, text: &str) {
        let _ = self.app.emit("drawing_path:log", json!({"run": self.run, "text": text, "level": ui::log_level(text)}));
    }
    fn progress(&mut self, i: usize, n: usize) {
        if i < n && self.last.elapsed() < Duration::from_millis(50) {
            return;
        }
        self.last = Instant::now();
        let _ = self.app.emit("drawing_path:progress", json!({"run": self.run, "i": i, "n": n}));
    }
}

#[derive(Serialize)]
pub struct ProcessReply {
    result: ProcessResult,
    lines: Vec<String>,
    msg: String,
    /// 찾은 도면·복사한 파일이 0개 — 화면이 '완료' 대신 확인 필요로 알린다
    warn: bool,
    cancelled: bool,
}

/// 화면 문구 상수 — 콤보 보기·대체 문구 방식·날짜 폴더 기본값
#[tauri::command]
pub fn drawing_path_info() -> Value {
    let pairs = |l: &[(&str, &str)]| l.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>();
    json!({
        "path_labels": pairs(&dp::PATH_LABELS), "dup_labels": pairs(&dp::DUP_LABELS), "excl_labels": pairs(&dp::EXCL_LABELS),
        "subst_modes": [["both", "양방향 같음"], ["a2b", "A→B 한 방향"]], "subst_max": dp::SUBST_MAX,
        "date_dir": dp::default_date_dir(), "class_excl_hint": ui::class_excl_hint(),
        "default_header": dp::DEFAULT_HEADER, "default_write_col": dp::DEFAULT_WRITE_COL, "default_copy_dir": dp::DEFAULT_COPY_DIR, "default_class_col": dp::DEFAULT_CLASS_COL,
        "classify_default_dup": dp::CLASSIFY_DEFAULT_DUP,
    })
}

/// 대체 문구 표를 다듬고(`norm_subst`) 안내 글을 만든다
#[tauri::command]
pub fn drawing_path_subst(rules: Value) -> Value {
    let r = dp::norm_subst(Some(&rules));
    json!({"rules": r, "label": ui::subst_label(&r)})
}

/// 제외 폴더 두 목록을 다듬는다(`exclusion_cfg`) — 설정에 저장할 네 키와 단추 글
#[tauri::command]
pub fn drawing_path_exclusion(values: Value) -> Value {
    let e = dp::exclusion_cfg(&values);
    json!({"excl_exact": e.exact, "excl_contains": e.contains, "excl_kws": e.kws, "excl_kws_last_written": e.kws_last_written, "label": ui::exclusion_label(&e)})
}

/// 분류명칭 제외 단어 칸에 걸리는 분류 — 이름마다 `제외(분류명칭: 단어)` 또는 null
#[tauri::command]
pub fn drawing_path_class_excl(names: Vec<String>, kws: String) -> Vec<Option<String>> {
    names.iter().map(|n| ui::class_excl_of(n, &kws)).collect()
}

/// `Option<usize>` 목록 — 폴더마다 바로 아래 파일 수(못 읽으면 null)
#[tauri::command(async)]
pub fn drawing_path_count_files(dirs: Vec<String>) -> Vec<Option<usize>> {
    dirs.iter().map(|d| explorer::count_files(std::path::Path::new(d))).collect()
}

/// 1단계 — 검색·경로 기록·복사. `section` = 설정 섹션 위에 화면 값을 얹은 것(원본 `process_cfg(dict(section, **cfg))`)
#[tauri::command(async)]
pub fn drawing_path_process(app: AppHandle, run: String, section: Value) -> Result<ProcessReply, String> {
    let g = RunGuard::start(&run)?;
    let cfg = dp::process_cfg(&section);
    let mut feed = Feed::new(&app, &run);
    let feed_log = Feed::new(&app, &run);
    let mut log = |m: &str| feed_log.log(m);
    let mut prog = |i: usize, n: usize| feed.progress(i, n);
    let r = process::process(&cfg, &mut log, &g.stop, &mut prog, &InvEnv::default())?;
    let s = ui::process_summary(&r);
    Ok(ProcessReply { result: r, lines: s.lines, msg: s.msg, warn: s.warn, cancelled: g.stop.load(Ordering::SeqCst) })
}

/// 분류 배포 인자 — 원본 `classify_cfg`: 1단계 섹션(도면번호 열은 분류 칸 값으로 바꿔 받는다) + 분류 섹션 + 화면 칸 값
#[derive(serde::Deserialize)]
pub struct ClassArgs {
    section: Value,
    classify: Value,
    date_dir: Option<String>,
    dup_action: Option<String>,
    excel: Option<String>,
}

impl ClassArgs {
    fn cfg(&self) -> dp::DistributeCfg {
        dp::distribute_cfg(&self.section, &self.classify, self.date_dir.as_deref(), self.dup_action.as_deref(), self.excel.as_deref())
    }
}

/// 엑셀에서 분류명칭·건수 읽기(등장 순서) → `[{name, count}]`
#[tauri::command(async)]
pub fn drawing_path_read_classes(args: ClassArgs) -> Result<Vec<Value>, String> {
    Ok(process::read_classes(&args.cfg())?.into_iter().map(|(n, c)| json!({"name": n, "count": c})).collect())
}

#[derive(Serialize)]
pub struct DistributeReply {
    result: DistributeResult,
    lines: Vec<String>,
    msg: String,
    warn: bool,
    cancelled: bool,
    open_mode: &'static str,
    open_dirs: Vec<String>,
}

fn mode_name(m: OpenMode) -> &'static str {
    match m {
        OpenMode::Tabs => "tabs",
        OpenMode::Windows => "windows",
        OpenMode::List => "list",
    }
}

/// 2단계 — 분류명칭별 폴더로 복사하고, 끝나면 만든 폴더를 연다(원본 `work_distribute`: 같은 일꾼 스레드에서)
#[tauri::command(async)]
pub fn drawing_path_distribute(app: AppHandle, run: String, args: ClassArgs) -> Result<DistributeReply, String> {
    let g = RunGuard::start(&run)?;
    let cfg = args.cfg();
    let mapping = dp::class_map_of(&args.classify);
    let mut feed = Feed::new(&app, &run);
    let feed_log = Feed::new(&app, &run);
    let mut log = |m: &str| feed_log.log(m);
    let mut prog = |i: usize, n: usize| feed.progress(i, n);
    let r = process::distribute(&cfg, &mapping, &mut log, &g.stop, &mut prog, &InvEnv::default())?;
    // 배포가 끝난 뒤 폴더 열기 — 중지했으면 열지 않는다(사용자 결정 2026-09-20 은 끝까지 마친 배포 기준)
    let cancelled = g.stop.load(Ordering::SeqCst);
    let (mode, dirs) = if cancelled { (None, vec![]) } else {
        let (m, d) = explorer::open_after_distribute(&r.made_dirs, &mut log, &mut SystemOpener);
        (Some(m), d)
    };
    let s = ui::distribute_summary(&r, mode, &dirs);
    Ok(DistributeReply { result: r, lines: s.lines, msg: s.msg, warn: s.warn, cancelled, open_mode: mode.map(mode_name).unwrap_or(""), open_dirs: dirs })
}

/// 중지 요청 — 같은 `run` 이름으로 돌고 있는 일을 멈추게 한다. 돌고 있지 않으면 false
#[tauri::command]
pub fn drawing_path_cancel(run: String) -> bool {
    match runs().lock() {
        Ok(g) => g.get(&run).map(|s| s.store(true, Ordering::SeqCst)).is_some(),
        Err(_) => false,
    }
}

/// 마지막 배포 폴더 다시 열기 — 사라진 폴더는 빼고(`gone`), 상한을 넘으면 열지 않고 목록으로(`mode: list`)
#[tauri::command(async)]
pub fn drawing_path_reopen(app: AppHandle, dirs: Vec<String>) -> Value {
    let (have, gone) = explorer::split_existing(&dirs);
    if have.is_empty() {
        return json!({"mode": "", "dirs": [], "gone": gone});
    }
    if have.len() > explorer::FOLDER_OPEN_TAB_LIMIT {
        return json!({"mode": "list", "dirs": have, "gone": gone});
    }
    let feed = Feed::new(&app, "reopen");
    let (m, d) = explorer::open_after_distribute(&have, &mut |t| feed.log(t), &mut SystemOpener);
    json!({"mode": mode_name(m), "dirs": d, "gone": gone})
}

/// 목록 창 [모두 열기] — 10개씩 탐색기 창 여러 개에 탭으로(실패하면 폴더마다 창)
#[tauri::command(async)]
pub fn drawing_path_open_all(app: AppHandle, dirs: Vec<String>) -> Value {
    let feed = Feed::new(&app, "open_all");
    let r = explorer::open_all(&dirs, &mut |t| feed.log(t), &mut SystemOpener, explorer::FOLDER_OPEN_TAB_LIMIT);
    json!({"opened": r.opened, "failed": r.failed, "groups": r.groups})
}

/// 폴더 하나 열기(목록 창 더블클릭) — 실패하면 오류 글
#[tauri::command(async)]
pub fn drawing_path_open_one(path: String) -> Result<(), String> {
    SystemOpener.startfile(&drawbom_core::tools::drawing_index::win_path(&path)).map_err(|e| e.to_string())
}

/// 경로 글자를 정리한다(원본 `win_path` — `ntpath.normpath(strip)`, 빈 값은 빈 값)
#[tauri::command]
pub fn drawing_path_norm(paths: Vec<String>) -> Vec<String> {
    paths.iter().map(|p| drawbom_core::tools::drawing_index::win_path(p.trim().trim_matches('"'))).collect()
}

/// 끌어놓은 경로를 가른다(원본 `dragdrop.classify_paths`) — 엑셀(xlsx·xlsm)·폴더·그 밖(건너뜀 개수)
#[tauri::command(async)]
pub fn drawing_path_classify_paths(paths: Vec<String>) -> Value {
    let (mut excel, mut dir, mut skipped) = (vec![], vec![], 0);
    for p in paths {
        let path = std::path::Path::new(&p);
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if path.is_dir() {
            dir.push(p);
        } else if path.is_file() && (ext == "xlsx" || ext == "xlsm") {
            excel.push(p);
        } else {
            skipped += 1;
        }
    }
    json!({"excel": excel, "dir": dir, "skipped": skipped})
}

/// 마지막 배포 기록 → "9/29 14:05 · 폴더 6개"
#[tauri::command]
pub fn drawing_path_last_dist(rec: Value) -> String {
    ui::last_dist_text(&rec)
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        drawing_path_info,
        drawing_path_subst,
        drawing_path_exclusion,
        drawing_path_class_excl,
        drawing_path_count_files,
        drawing_path_process,
        drawing_path_read_classes,
        drawing_path_distribute,
        drawing_path_cancel,
        drawing_path_reopen,
        drawing_path_open_all,
        drawing_path_open_one,
        drawing_path_last_dist,
        drawing_path_norm,
        drawing_path_classify_paths
    ]
}
