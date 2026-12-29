//! 도면 검색(W4) 의 화면 명령(`drawing_index_*`) — 규칙은 `drawbom_core::tools::drawing_index`, 화면은 `web/js/tools/drawing_index.js`.
//! 색인(행 수십만 개가 될 수 있다)은 **이 프로세스 메모리에 한 벌**만 두고 화면에는 검색 결과 행만 보낸다. 탭이 여럿이어도 같은 색인을 본다.
//! 오래 걸리는 일(색인 읽기·경로색인·엑셀 내보내기·미리보기)은 `#[tauri::command(async)]` — 창이 멈추지 않는다.
//! 이벤트: `drawing_index:progress` `{run, text}`(경로색인 진행 글). 취소는 같은 `run` 이름으로 `drawing_index_cancel`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use drawbom_core::explorer;
use drawbom_core::tools::drawing_index::auto_index::{self, Scheduler};
use drawbom_core::tools::drawing_index::dwg_preview::{self, PreviewCache};
use drawbom_core::tools::drawing_index::export::{self, ExportMeta};
use drawbom_core::tools::drawing_index::search::{self, Index};
use drawbom_core::tools::drawing_index::ui;
use drawbom_core::tools::drawing_index::{self as di, basename, Row4};
use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
struct Shared {
    index: Option<Arc<Index>>,
    loaded: bool,
    /// 마지막으로 읽거나 쓴 색인 파일의 (수정 시각, 크기) — 다른 창(다른 프로그램)의 경로색인을 알아채는 기준
    sig: Option<(u128, u64)>,
    /// 대상 폴더를 끈 결과 색인 — (키, 색인). 색인이 바뀌거나 끈 폴더가 바뀌면 다시 만든다
    filter: Option<(String, Arc<Index>)>,
    sched: Scheduler,
}

fn shared() -> &'static Mutex<Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Shared::default()))
}

fn lock() -> Result<std::sync::MutexGuard<'static, Shared>, String> {
    shared().lock().map_err(|_| "색인 잠금 오류".to_string())
}

fn runs() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static R: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(HashMap::new()))
}

struct RunGuard {
    run: String,
    stop: Arc<AtomicBool>,
}

impl RunGuard {
    fn start(run: &str) -> Result<RunGuard, String> {
        let mut g = runs().lock().map_err(|_| "실행 표 잠금 오류".to_string())?;
        if g.contains_key(run) {
            return Err("이미 경로색인 중입니다.".to_string());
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

fn scanning() -> bool {
    runs().lock().map(|g| !g.is_empty()).unwrap_or(false)
}

fn index_file() -> Option<PathBuf> {
    search::index_path().ok()
}

fn set_index(sh: &mut Shared, ix: Option<Index>) {
    sh.index = ix.map(Arc::new);
    sh.filter = None;
    sh.sig = index_file().and_then(|p| di::file_sig(&p));
    sh.loaded = true;
}

/// 색인을 아직 안 읽었으면 읽는다(옛 도구 목록도) → 알림 글
fn ensure_loaded() -> Result<String, String> {
    if lock()?.loaded {
        return Ok(String::new());
    }
    // 읽는 동안 잠그지 않는다(수십만 행이면 몇 초 — 그동안 다른 명령이 막히지 않게)
    let (ix, note) = search::load_current(None, None);
    let mut sh = lock()?;
    if !sh.loaded {
        set_index(&mut sh, ix);
    }
    Ok(note)
}

fn current() -> Result<Option<Arc<Index>>, String> {
    Ok(lock()?.index.clone())
}

// ---------------------------------------------------------------------------
// 상태
// ---------------------------------------------------------------------------
fn rules_json(r: &di::Rules, s: &search::SearchSettings, auto: bool) -> Value {
    json!({
        "exclude_classes": r.exclude_classes, "exclude_keywords": r.exclude_keywords, "link_to_server": r.link_to_server,
        "max_results": r.max_results, "max_results_view": s.max_results_view, "stale_days": s.stale_days, "auto_index": auto,
    })
}

/// 색인 상태 한 벌 — 상태 글·대상 폴더별 표·필터 칩. `roots` 는 화면의 대상 폴더 목록
fn status_value(roots: &[String], dwg_on: bool) -> Result<Value, String> {
    let rules = di::load_rules(None);
    let sset = search::load_search_settings(None);
    let index = current()?;
    let now = di::now_local();
    let (text, level, rows, chips) = match &index {
        None => (ui::IDLE_NO_INDEX.to_string(), "warn", vec![], chips_of(roots, None)),
        Some(ix) => {
            let st = search::staleness(ix, Some(&rules), Some(roots), now, sset.stale_days, dwg_on);
            let (mut t, mut lv) = ui::index_status(Some(ix), &st);
            if !ix.has_times() {
                (t, lv) = (format!("{t}\n{}", ui::NO_TIMES), "warn");
            }
            (t, lv, ui::root_rows(&ix.meta), chips_of(roots, Some(ix)))
        }
    };
    let out = di::output_path(None);
    Ok(json!({
        "text": text, "level": level, "rows": index.as_ref().map(|i| i.len()).unwrap_or(0), "has_dwg": index.as_ref().map(|i| i.has_dwg()).unwrap_or(false),
        "created_at": index.as_ref().map(|i| i.created_at()).unwrap_or_default(), "source": index.as_ref().map(|i| i.source()).unwrap_or_default(),
        "root_rows": rows, "chips": chips, "xlsx": out.to_string_lossy(), "xlsx_exists": out.is_file(),
    }))
}

/// 결과를 거를 대상 폴더 칩 — 화면 목록 + 색인 meta 의 roots + 색인 행의 루트(순서 유지·겹침 제거)
fn chips_of(roots: &[String], index: Option<&Arc<Index>>) -> Vec<Value> {
    let mut keys: Vec<String> = roots.to_vec();
    let mut skips: HashMap<String, String> = HashMap::new();
    if let Some(ix) = index {
        keys.extend(ix.meta.get("roots").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default());
        let mut seen: HashSet<&str> = HashSet::new();
        for r in ix.rows.iter().chain(ix.dwg_rows.iter().flatten()) {
            if seen.insert(r[3].as_str()) {
                keys.push(r[3].clone());
            }
        }
        for m in ix.meta.get("root_results").and_then(|v| v.as_array()).into_iter().flatten() {
            if m.get("ok").map(|v| v.as_bool().unwrap_or(!v.is_null())) != Some(true) {
                skips.insert(m.get("root").and_then(|v| v.as_str()).unwrap_or("").to_string(), m.get("reason").and_then(|v| v.as_str()).unwrap_or("").to_string());
            }
        }
    }
    let mut seen = HashSet::new();
    keys.retain(|k| seen.insert(k.clone()));
    keys.iter()
        .map(|k| {
            let b = basename(k.trim_end_matches(['\\', '/']));
            let skip = skips.get(k);
            json!({"root": k, "label": format!("{}{}", if b.is_empty() { k.clone() } else { b }, if skip.is_some() { " (건너뜀)" } else { "" }), "skipped": skip})
        })
        .collect()
}

/// 탭을 열 때 한 번 — 설정·색인 상태. 색인을 읽는 동안(몇 초) 화면은 "색인 읽는 중…" 을 보인다
#[tauri::command(async)]
pub fn drawing_index_state() -> Result<Value, String> {
    let note = ensure_loaded()?;
    let rules = di::load_rules(None);
    let sset = search::load_search_settings(None);
    let roots = di::default_targets(&rules);
    let dwg_on = search::load_dwg_search(None);
    let auto = auto_index::load_enabled(None);
    Ok(json!({
        "roots": roots, "rules": rules_json(&rules, &sset, auto), "recent": sset.recent_queries,
        "dwg_on": dwg_on, "panel_on": di::load_flag(search::PANEL_KEY, true, None), "note": note,
        "status": status_value(&roots, dwg_on)?, "xlsx_name": di::FIXED_XLSX_NAME, "auto_label": auto_index::LABEL,
        "idle": {"empty": ui::IDLE_EMPTY, "no_index": ui::IDLE_NO_INDEX, "ready": ui::IDLE_READY, "dwg_no_list": ui::DWG_NO_LIST},
        "many": {"missing_key": ui::MISSING_KEY, "capped_key": ui::CAPPED_KEY, "export_wait": ui::MANY_EXPORT_WAIT, "max": search::BATCH_MAX},
        "auto_sec": {"check": auto_index::CHECK_SEC, "first": auto_index::FIRST_CHECK_SEC},
        "limits": {"view": search::MAX_VIEW_LIMIT, "export": di::MAX_RESULTS_LIMIT},
    }))
}

/// 상태만 다시(대상 폴더 목록·규칙·[.DWG 검색]이 바뀐 뒤)
#[tauri::command(async, rename_all = "snake_case")]
pub fn drawing_index_status(roots: Vec<String>, dwg_on: bool) -> Result<Value, String> {
    ensure_loaded()?;
    status_value(&roots, dwg_on)
}

// ---------------------------------------------------------------------------
// 검색
// ---------------------------------------------------------------------------
#[derive(Deserialize)]
pub struct SearchArgs {
    query: String,
    #[serde(default)]
    path_query: String,
    #[serde(default)]
    dwg: bool,
    /// 결과에서 뺄 대상 폴더(칩을 끈 것)
    #[serde(default)]
    disabled: Vec<String>,
}

/// 검색 대상 색인에 `f(거른 색인, 전체 색인)` 을 돌린다 — [.DWG 검색]이면 DWG 줄 색인, 끈 대상 폴더(`disabled`)가 있으면 그 폴더 줄을 뺀 색인.
/// 색인이 없으면 None. 필터 색인은 (색인, DWG 여부, 끈 폴더)가 같으면 다시 만들지 않는다. 잠금은 `f` 를 돌리기 전에 푼다(여러 품번 검색은 몇 초 걸릴 수 있다).
fn on_view<R>(dwg: bool, disabled: &[String], f: impl FnOnce(&Index, &Index) -> R) -> Result<Option<R>, String> {
    ensure_loaded()?;
    let Some(index) = current()? else { return Ok(None) };
    let base: &Index = if dwg { index.dwg() } else { &index };
    if disabled.is_empty() {
        // 필터 없음 — 원래 색인을 그대로(복사 없이). DWG 줄 색인은 색인 안에 있어 Arc 로 못 넘기므로 참조로 쓴다
        return Ok(Some(f(base, &index)));
    }
    let view: Arc<Index> = {
        let mut dis = disabled.to_vec();
        dis.sort();
        let key = format!("{}|{}|{}", Arc::as_ptr(&index) as usize, dwg, dis.join("\u{1}"));
        let mut sh = lock()?;
        match &sh.filter {
            Some((k, f)) if *k == key => f.clone(),
            _ => {
                let off: HashSet<&str> = dis.iter().map(String::as_str).collect();
                let (rows, times): (Vec<Row4>, Vec<i64>) = base.rows.iter().enumerate().filter(|(_, r)| !off.contains(r[3].as_str())).map(|(i, r)| (r.clone(), base.time(i))).unzip();
                let times = if base.times.is_empty() { vec![] } else { times };
                let f = Arc::new(Index::new(rows, base.meta.clone(), None).with_times(times, vec![]));
                sh.filter = Some((key, f.clone()));
                f
            }
        }
    };
    Ok(Some(f(&view, &index)))
}

/// 검색 — 결과 행 `[이름, 업체, 경로, 루트, 상태, null, null, 수정일]`(상태: "완료" 제품명 완전 일치 · "흐림" 경로에만 걸림·이름이 같은 과거본 · null)와 건수 글.
/// 다섯째·여섯째 칸은 여러 품번 결과의 (품번 번호, 종류) 자리다
#[tauri::command(async)]
pub fn drawing_index_search(args: SearchArgs) -> Result<Value, String> {
    let limit = search::load_search_settings(None).max_results_view;
    let r = on_view(args.dwg, &args.disabled, |view, index| {
        let r = search::search(Some(view), &args.query, &args.path_query, limit);
        reply(view, index, &r, args.dwg)
    })?;
    Ok(r.unwrap_or_else(|| json!({"rows": [], "total": 0, "truncated": false, "empty": true, "elapsed_ms": 0.0, "count_text": "색인 없음", "dwg": args.dwg})))
}

fn reply(view: &Index, index: &Index, r: &search::SearchResult, dwg: bool) -> Value {
    let rows: Vec<Value> = r.hits.iter().zip(&r.ranks).zip(&r.old).map(|((i, rank), old)| {
        let [n, v, p, root] = &view.rows[*i];
        json!([n, v, p, root, ui::hit_status(*rank, *old), null, null, ui::time_text(view.time(*i))])
    }).collect();
    json!({"rows": rows, "total": r.total, "truncated": r.truncated(), "empty": r.empty, "elapsed_ms": r.elapsed_ms, "count_text": ui::count_text(r, Some(index), dwg), "dwg": dwg})
}

// ---------------------------------------------------------------------------
// 여러 품번(DrawBOM 1.45.0 `9b0f8c2`) · 표 머리 정렬
// ---------------------------------------------------------------------------
/// 붙여 넣은 글 → 품번 목록. `{terms, over, query, progress, notice}` — `query` 는 검색어 칸에 보일 글(`[여러 품번 N개]`), `notice` 는 500개를 넘었을 때의 알림.
/// 품번이 하나도 없으면 `terms` 가 비고 `notice` 에 안내 글(줄이 둘 이상일 때만 화면이 띄운다).
#[tauri::command]
pub fn drawing_index_paste_terms(text: String) -> Value {
    let (terms, over) = search::paste_terms(&text, search::BATCH_MAX);
    let n = terms.len();
    let notice = if n == 0 { Some(ui::MANY_NONE.to_string()) } else if over > 0 { Some(ui::many_over(n + over, n)) } else { None };
    json!({"terms": terms, "over": over, "query": ui::many_query(n), "progress": ui::many_progress(0, n), "notice": notice})
}

#[derive(Deserialize)]
pub struct ManyArgs {
    terms: Vec<String>,
    #[serde(default)]
    path_query: String,
    #[serde(default)]
    dwg: bool,
    #[serde(default)]
    disabled: Vec<String>,
    /// 화면이 매기는 늘어나는 번호 — 같은 `owner` 에서 더 큰 번호의 검색이 시작되면 앞 검색은 멈춘다(조건이 바뀌었으니 낡은 결과)
    seq: u64,
    /// 탭(화면 인스턴스)마다 다른 글자 — 한 탭의 새 검색이 다른 탭의 검색을 멈추지 않게 한다. 비어 있으면 모두 한 칸을 같이 쓴다
    #[serde(default)]
    owner: String,
    /// true 면 이 `owner` 의 하던 검색을 멈추고 번호를 잊는다(탭을 닫을 때)
    #[serde(default)]
    release: bool,
}

/// 탭마다 가장 새 여러 품번 검색 번호 — 번호가 달라지면 하던 검색은 낡은 것이다
#[derive(Default)]
struct ManyLatest(Mutex<HashMap<String, u64>>);

impl ManyLatest {
    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, u64>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// 새 검색 시작 — 이 탭의 가장 새 번호를 올린다(내려가지 않는다)
    fn start(&self, owner: &str, seq: u64) {
        let mut m = self.map();
        let e = m.entry(owner.to_string()).or_insert(0);
        *e = (*e).max(seq);
    }
    /// `seq` 가 아직 이 탭의 가장 새 검색인가
    fn is_current(&self, owner: &str, seq: u64) -> bool {
        self.map().get(owner) == Some(&seq)
    }
    fn release(&self, owner: &str) {
        self.map().remove(owner);
    }
}

fn many_latest() -> &'static ManyLatest {
    static L: OnceLock<ManyLatest> = OnceLock::new();
    L.get_or_init(ManyLatest::default)
}

/// 품번마다 같은 검색 규칙으로 찾는다(원본 `search_many`). 응답 줄 `[이름, 업체, 경로, 루트, 상태, 품번 번호, 종류, 수정일]` — 종류 "missing"(못 찾음)·"capped"(표 상한으로 생략)·null.
/// 진행은 이벤트 `drawing_index:many` `{seq, text}`(품번마다, 50ms 에 한 번쯤). 더 새 `seq` 가 시작되면 `{cancelled: true}`.
#[tauri::command(async)]
pub fn drawing_index_search_many(app: AppHandle, args: ManyArgs) -> Result<Value, String> {
    if args.release {
        many_latest().release(&args.owner);
        return Ok(json!({"cancelled": true}));
    }
    many_latest().start(&args.owner, args.seq);
    let mut terms = args.terms;
    terms.truncate(search::BATCH_MAX); // 화면이 이미 500개로 자르지만 명령 경계에서도 막는다
    let limit = search::load_search_settings(None).max_results_view;
    let total = terms.len();
    let seq = args.seq;
    let owner = args.owner.clone();
    let mut last: Option<Instant> = None;
    let mut step = |n: usize, _t: usize| {
        if !many_latest().is_current(&owner, seq) {
            return false;
        }
        if last.is_none_or(|t| t.elapsed() >= Duration::from_millis(50)) {
            last = Some(Instant::now());
            let _ = app.emit("drawing_index:many", json!({"seq": seq, "text": ui::many_progress(n + 1, total)}));
        }
        true
    };
    let out = on_view(args.dwg, &args.disabled, |view, index| {
        let got = search::search_many(Some(view), &terms, &args.path_query, limit, None, Some(&mut step));
        got.map(|(rows, results)| {
            let lines = ui::many_lines(view, &terms, &rows, &results);
            let shown = lines.iter().filter(|l| l.idx.is_some()).count();
            let found: usize = results.iter().map(|r| r.hits.len()).sum();
            let out: Vec<Value> = lines.iter().map(|l| json!([l.cells[0], l.cells[1], l.cells[2], l.cells[3], l.status, l.group, l.kind, l.idx.map(|i| ui::time_text(view.time(i))).unwrap_or_default()])).collect();
            json!({"rows": out, "count_text": ui::count_text_many(Some(index), &results, shown, found, args.dwg), "dwg": args.dwg, "cancelled": false})
        })
    })?;
    Ok(match out {
        None => json!({"rows": [], "count_text": "색인 없음", "dwg": args.dwg, "cancelled": false}),
        Some(None) => json!({"cancelled": true}),
        Some(Some(v)) => v,
    })
}

/// 표 머리를 눌렀을 때의 줄 순서(원래 줄 번호) — 한 열의 값을 자연 정렬(숫자는 크기 순·대소문자 무시, 같으면 원래 순서). `groups` 가 있으면 묶음 안에서만(여러 품번 결과).
#[tauri::command]
pub fn drawing_index_sort_order(values: Vec<String>, desc: bool, groups: Option<Vec<usize>>) -> Vec<usize> {
    search::sort_order(&values, desc, groups.as_deref())
}

/// 최근 검색어에 더하고 저장(다른 창이 넣은 것도 남게 파일의 최신 목록 위에 얹는다) → 새 목록
#[tauri::command(async)]
pub fn drawing_index_recent_add(query: String) -> Vec<String> {
    let base = search::load_search_settings(None).recent_queries;
    let rq = search::add_recent(&base, &query, search::RECENT_MAX);
    if rq != base {
        let _ = search::save_search_settings(&json!({"recent_queries": rq}), None);
    }
    rq
}

/// 켬/끔 하나 저장 — `dwg_search`(.DWG 검색)·`detail_panel`(상세 패널)
#[tauri::command(async)]
pub fn drawing_index_flag(key: String, on: bool) -> Result<(), String> {
    if key != search::DWG_KEY && key != search::PANEL_KEY {
        return Err(format!("알 수 없는 설정: {key}"));
    }
    di::save_flag(&key, on, None).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// 대상 폴더·규칙
// ---------------------------------------------------------------------------
/// 대상 폴더 목록에 더한다 — 정리(`win_path`)·대소문자 무시 중복 제외. `{roots, added, dup}`
#[tauri::command]
pub fn drawing_index_roots_add(roots: Vec<String>, add: Vec<String>) -> Value {
    let mut out: Vec<String> = roots;
    let (mut added, mut dup) = (0, 0);
    for p in add {
        let n = di::win_path(p.trim().trim_matches('"'));
        if n.is_empty() {
            continue;
        }
        if out.iter().any(|x| x.to_lowercase() == n.to_lowercase()) {
            dup += 1;
        } else {
            out.push(n);
            added += 1;
        }
    }
    json!({"roots": out, "added": added, "dup": dup})
}

/// 대상 폴더만 바꿔 저장 — 최신 저장 규칙 위에 얹는다(다른 창이 바꾼 규칙을 옛 사본으로 덮지 않게)
#[tauri::command(async)]
pub fn drawing_index_roots_save(roots: Vec<String>) -> Result<Vec<String>, String> {
    let mut latest = di::load_rules(None);
    latest.target_roots = di::norm_roots(&roots);
    latest.target_root = latest.target_roots.first().cloned().unwrap_or_default();
    di::save_rules(&latest, None).map_err(|e| e.to_string())?;
    Ok(latest.target_roots)
}

#[derive(Deserialize)]
pub struct RulesIn {
    exclude_classes: Vec<String>,
    exclude_keywords: Vec<String>,
    link_to_server: bool,
    max_results: Value,
    max_results_view: Value,
    stale_days: Value,
    auto_index: bool,
}

pub fn drawing_index_rules_get() -> Value {
    rules_json(&di::load_rules(None), &search::load_search_settings(None), auto_index::load_enabled(None))
}

/// 규칙 저장(원본 `save_rules`) — 최신 저장 규칙 위에 창의 값만 얹는다. 저장된(다듬어진) 규칙을 돌려준다
#[tauri::command(async)]
pub fn drawing_index_rules_save(values: RulesIn) -> Result<Value, String> {
    let mut latest = di::load_rules(None);
    let clean = |l: Vec<String>| -> Vec<String> { l.into_iter().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() };
    latest.exclude_classes = clean(values.exclude_classes);
    latest.exclude_keywords = clean(values.exclude_keywords);
    latest.link_to_server = values.link_to_server;
    latest.max_results = di::clamp_max_results(Some(&values.max_results));
    di::save_rules(&latest, None).map_err(|e| e.to_string())?;
    search::save_search_settings(&json!({"max_results_view": values.max_results_view, "stale_days": values.stale_days}), None).map_err(|e| e.to_string())?;
    auto_index::save_enabled(values.auto_index, None).map_err(|e| e.to_string())?;
    Ok(drawing_index_rules_get())
}

// ---------------------------------------------------------------------------
// 경로색인(다시 훑기)
// ---------------------------------------------------------------------------
/// 경로색인 — 저장된 대상 폴더·규칙으로 훑는다(화면이 대상 폴더를 바꿀 때마다 저장하므로 같다). 취소·진행은 `run` 이름으로.
/// 훑는 동안에도 이전 색인으로 검색된다(색인은 끝났을 때 한 번에 바꾼다).
#[tauri::command(async)]
pub fn drawing_index_scan(app: AppHandle, run: String, auto: bool) -> Result<Value, String> {
    let g = RunGuard::start(&run)?;
    ensure_loaded()?;
    let rules = di::load_rules(None);
    let roots = di::default_targets(&rules);
    if roots.is_empty() {
        return Err(ui::IDLE_EMPTY.to_string());
    }
    let prev = current()?;
    let mut last = Instant::now() - Duration::from_secs(1);
    let mut prog = |scanned: u64, products: u64, where_: &str| {
        if last.elapsed() >= Duration::from_millis(80) {
            last = Instant::now();
            let _ = app.emit("drawing_index:progress", json!({"run": run, "text": ui::progress_text(scanned, products, where_)}));
        }
    };
    let out = search::scan(&roots, &rules, prev.as_deref(), Some(&g.stop), Some(&mut prog), &|r| di::check_root(r, di::ROOT_CHECK_TIMEOUT), true, None)?;
    let cancelled = out.cancelled || out.index.is_none();
    if cancelled {
        return Ok(json!({"cancelled": true, "text": ui::cancel_text(Some(&out.stats)), "auto": auto}));
    }
    let ix = out.index.expect("취소가 아니면 색인이 있다");
    let st = ix.meta.get("stats").cloned().unwrap_or(Value::Null);
    let n = |k: &str| st.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let text = ui::scan_summary(ix.len(), n("roots_ok"), n("roots_skipped"), out.elapsed, ix.dwg_rows.as_ref().map(|d| d.len()), out.carried) + &ui::skipped_text(&out.skipped);
    let old: HashSet<String> = prev.as_ref().map(|p| p.rows.iter().chain(p.dwg_rows.iter().flatten()).map(|r| r[2].clone()).collect()).unwrap_or_default();
    let new: Vec<String> = ix.rows.iter().chain(ix.dwg_rows.iter().flatten()).filter(|r| !old.contains(&r[2])).map(|r| r[2].clone()).take(5000).collect();
    let rows = ix.len();
    set_index(&mut *lock()?, Some(ix));
    Ok(json!({"cancelled": false, "text": text, "rows": rows, "skipped": out.skipped.len(), "elapsed": out.elapsed, "auto": auto, "new_paths": new}))
}

#[tauri::command]
pub fn drawing_index_cancel(run: String) -> bool {
    match runs().lock() {
        Ok(g) => g.get(&run).map(|s| s.store(true, Ordering::SeqCst)).is_some(),
        Err(_) => false,
    }
}

/// 다른 창(다른 프로그램)이 경로색인으로 색인 파일을 바꿨으면 다시 읽는다(화면이 2초마다 부른다). `{changed, count, error}`
#[tauri::command(async)]
pub fn drawing_index_check_reload() -> Result<Value, String> {
    if scanning() || !lock()?.loaded {
        return Ok(json!({"changed": false}));
    }
    let Some(path) = index_file() else { return Ok(json!({"changed": false})) };
    let sig = di::file_sig(&path);
    if sig.is_none() || sig == lock()?.sig {
        return Ok(json!({"changed": false}));
    }
    match search::load_index(&path) {
        Ok(ix) => {
            let n = ix.len();
            let mut sh = lock()?;
            if scanning() {
                return Ok(json!({"changed": false}));
            }
            set_index(&mut sh, Some(ix));
            sh.sig = sig;
            Ok(json!({"changed": true, "count": n}))
        }
        // 같은 파일로 되풀이하지 않는다(다음 변경 때 다시)
        Err(e) => {
            lock()?.sig = sig;
            Ok(json!({"changed": false, "error": e}))
        }
    }
}

/// 자동 경로색인 칸(매일 09:00·17:00)이 됐는가 — 화면이 30초마다 부르고, 참이면 `drawing_index_scan(auto=true)` 를 돌린다.
/// 켜기·끄기는 매번 설정에서 다시 읽는다(다른 창에서 바꿔도 따른다). 두 프로그램이 한 칸을 한 번만 훑게 `.claim` 파일로 조정한다.
#[tauri::command(async)]
pub fn drawing_index_auto_check() -> Result<bool, String> {
    let rules = di::load_rules(None);
    if !lock()?.loaded || di::default_targets(&rules).is_empty() {
        return Ok(false);
    }
    let Some(folder) = index_file().and_then(|p| p.parent().map(Path::to_path_buf)) else { return Ok(false) };
    let enabled = auto_index::load_enabled(None);
    let busy = scanning();
    let mut sh = lock()?;
    let created = sh.index.as_ref().map(|i| i.created_at()).unwrap_or_default();
    let now = di::now_local();
    Ok(sh.sched.poll(now, &created, enabled, busy, &folder).is_some())
}

// ---------------------------------------------------------------------------
// 열기·복사·미리보기
// ---------------------------------------------------------------------------
/// 열 대상 — 경로가 있으면 그대로, 없으면 서버 주소 경로(드라이브 연결이 다른 PC), 둘 다 없으면 null. 확인은 일꾼 스레드에서
/// (끊긴 네트워크 드라이브가 창을 붙잡지 않게). 화면이 받은 경로를 `shell_open` 으로 연다.
#[tauri::command(async, rename_all = "snake_case")]
pub fn drawing_index_open_target(path: String, is_file: bool) -> Option<String> {
    let isdir: &dyn Fn(&str) -> bool = if is_file { &|p| Path::new(p).is_file() } else { &|p| Path::new(p).is_dir() };
    di::open_target(&path, isdir, Some(&di::drive_unc))
}

/// 끌어놓은 경로에서 폴더만 고른다(원본 `dragdrop.classify_paths`) — `{dir, skipped}`
#[tauri::command(async)]
pub fn drawing_index_classify_paths(paths: Vec<String>) -> Value {
    let (dir, rest): (Vec<String>, Vec<String>) = paths.into_iter().partition(|p| Path::new(p).is_dir());
    json!({"dir": dir, "skipped": rest.len()})
}

/// 상세 패널 제목 — 고른 줄 수와 이름(원본 `drawer_title`)
#[tauri::command]
pub fn drawing_index_drawer_title(rows: Vec<Row4>) -> String {
    ui::drawer_title(&rows)
}

/// 고른 줄이 열 곳 `[{folder, select}]` — [폴더 열기]·[상위 폴더 열기](`parent`)면 든 폴더 + 그 안에서 고를 이름, 같은 곳은 한 번만
/// (원본 `_open_path`·`open_selected`, 1.44.0).
#[tauri::command]
pub fn drawing_index_open_plan(paths: Vec<String>, parent: bool) -> Vec<di::Reveal> {
    di::open_plan(&paths, parent)
}

/// 폴더를 맨 앞 탐색기 창에 탭으로 열고 `select` 를 고른다(원본 `explorer.show_in_folder`, 1.44.0) — 탐색기가 없거나 탭이 안 되면 새 창.
/// 일꾼 스레드에서 돈다(COM·창 찾기가 화면을 붙잡지 않게). `{how: "tab"|"window", log: [글…]}`, 새 창도 못 띄우면 오류.
#[tauri::command(async)]
pub fn drawing_index_show_folder(path: String, select: Option<String>) -> Result<Value, String> {
    let mut log = Vec::new();
    let how = explorer::show::show_in_folder(&path, select.as_deref(), &mut |m| log.push(m.to_string())).map_err(|e| e.to_string())?;
    Ok(json!({"how": if how == explorer::show::ShowResult::Tab { "tab" } else { "window" }, "log": log}))
}

/// 여러 품번 결과(엑셀 `품번 검색` 시트) — 화면이 표에 보이는 순서로 보낸다(머리글 + 줄마다 [검색 품번, 제품명, 업체, 경로, 루트])
#[derive(Deserialize)]
pub struct FoundIn {
    head: Vec<String>,
    rows: Vec<Vec<String>>,
}

/// 만든 검색 엑셀(`도면위치검색.xlsx`)을 바탕화면에 — 원본 `export_excel`. `{path, backup, rows}`. `found` 가 있으면 `품번 검색` 시트를 더한다(1.45.0)
#[tauri::command(async)]
pub fn drawing_index_export(found: Option<FoundIn>) -> Result<Value, String> {
    let ix = current()?.filter(|i| !i.is_empty()).ok_or_else(|| "내보낼 색인이 없습니다 — 먼저 [경로색인] 을 하세요.".to_string())?;
    let rules = di::load_rules(None);
    let m = &ix.meta;
    let rr: Vec<Value> = m.get("root_results").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let ok_roots: Vec<String> = rr.iter().filter(|x| x.get("ok").map(|v| v.as_bool().unwrap_or(!v.is_null())) == Some(true)).filter_map(|x| x.get("root").and_then(|v| v.as_str()).map(String::from)).collect();
    let root = if ok_roots.is_empty() {
        m.get("roots").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" | ")).unwrap_or_default()
    } else {
        ok_roots.join(" | ")
    };
    let st = m.get("stats").cloned().unwrap_or(Value::Null);
    let n = |k: &str| st.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
    let meta = ExportMeta { created_at: ix.created_at(), root, excl_class: n("excl_class"), excl_keyword: n("excl_keyword"), denied: n("denied"), scanned: n("scanned"), elapsed: m.get("elapsed").and_then(|v| v.as_f64()).unwrap_or(0.0), roots: rr };
    let out = di::output_path(None);
    let (backup, _links) = export::export_rows(&ix.rows, &meta, Some(rules.max_results), rules.link_to_server, &out, Some(&di::drive_unc), found.as_ref().map(|f| (&f.head[..], &f.rows[..])))?;
    Ok(json!({"path": out.to_string_lossy(), "backup": backup.map(|b| b.to_string_lossy().into_owned()), "rows": ix.len()}))
}

fn cache() -> &'static PreviewCache {
    static C: OnceLock<PreviewCache> = OnceLock::new();
    C.get_or_init(|| PreviewCache::new(16))
}

/// DWG 미리보기 — 파일이면 그 파일, 폴더면 안의 DWG 앞 네 개. `[{name, w, h, png}]`(png = base64). 읽지 못하면 빈 목록
#[tauri::command(async)]
pub fn drawing_index_preview(path: String, folder: bool) -> Vec<Value> {
    let mut cands: Vec<PathBuf> = vec![];
    if !folder {
        cands.push(PathBuf::from(&path));
    } else if let Ok(rd) = std::fs::read_dir(&path) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().to_lowercase().ends_with(".dwg") && e.path().is_file() {
                cands.push(e.path());
                if cands.len() == 4 {
                    break;
                }
            }
        }
    }
    cands
        .iter()
        .filter_map(|c| {
            let p = cache().get(c)?;
            Some(json!({"name": c.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), "w": p.width, "h": p.height, "png": dwg_preview::base64(&p.to_png())}))
        })
        .collect()
}

/// 고른 파일·폴더 자체를 클립보드로(탐색기에 붙여넣기) — 윈도 전용(PowerShell `Set-Clipboard -Path`). 그 밖의 OS 는 오류 글
#[tauri::command(async)]
pub fn drawing_index_copy_files(paths: Vec<String>) -> Result<usize, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let list: Vec<String> = paths.iter().map(|p| di::win_path(p)).filter(|p| !p.is_empty()).collect();
        if list.is_empty() {
            return Ok(0);
        }
        // 경로를 환경변수로 넘긴다 — 명령 줄 글자에 섞이지 않아 따옴표·작은따옴표가 있어도 안전.
        // 넣는 이름과 읽는 이름은 상수 하나로 — R0688 이름 바꾸기 때 한쪽만 바뀌어 복사가 늘 실패했다(2026-11-27)
        const VAR: &str = "ERGOHUB_COPY_PATHS";
        let st = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &format!("Set-Clipboard -LiteralPath ($env:{VAR} -split \"`n\")")])
            .env(VAR, list.join("\n"))
            .creation_flags(0x0800_0000)
            .status()
            .map_err(|e| format!("클립보드를 열지 못했습니다: {e}"))?;
        if st.success() { Ok(list.len()) } else { Err("클립보드에 복사하지 못했습니다.".to_string()) }
    }
    #[cfg(not(windows))]
    {
        let _ = paths;
        Err("파일 복사는 윈도에서만 됩니다.".to_string())
    }
}

pub fn handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        drawing_index_state,
        drawing_index_status,
        drawing_index_search,
        drawing_index_paste_terms,
        drawing_index_search_many,
        drawing_index_sort_order,
        drawing_index_recent_add,
        drawing_index_flag,
        drawing_index_roots_add,
        drawing_index_roots_save,
        drawing_index_rules_save,
        drawing_index_scan,
        drawing_index_cancel,
        drawing_index_check_reload,
        drawing_index_auto_check,
        drawing_index_open_target,
        drawing_index_open_plan,
        drawing_index_show_folder,
        drawing_index_drawer_title,
        drawing_index_classify_paths,
        drawing_index_export,
        drawing_index_preview,
        drawing_index_copy_files
    ]
}

#[cfg(test)]
mod many_tests {
    use super::ManyLatest;

    #[test]
    fn newer_search_of_same_tab_cancels_older_only_there() {
        let l = ManyLatest::default();
        l.start("a", 10);
        l.start("b", 5);
        assert!(l.is_current("a", 10) && l.is_current("b", 5));
        l.start("a", 11);                                  // a 탭의 새 검색
        assert!(!l.is_current("a", 10), "같은 탭의 앞 검색은 낡음");
        assert!(l.is_current("b", 5), "다른 탭의 검색은 그대로");
        l.start("a", 9);                                   // 번호는 내려가지 않는다
        assert!(l.is_current("a", 11));
    }

    #[test]
    fn release_cancels_and_forgets_the_tab() {
        let l = ManyLatest::default();
        l.start("a", 3);
        l.release("a");
        assert!(!l.is_current("a", 3), "닫은 탭의 검색은 멈춤");
        l.start("a", 4);
        assert!(l.is_current("a", 4));
    }

    #[test]
    fn higher_seq_in_another_tab_does_not_cancel() {
        // 탭마다 화면이 번호를 매기므로 다른 탭이 더 큰 번호를 써도 영향 없음(전에는 전역 한 칸이라 멈췄다)
        let l = ManyLatest::default();
        l.start("a", 5);
        l.start("b", 9_000_000_000_000_000);
        assert!(l.is_current("a", 5));
    }
}
