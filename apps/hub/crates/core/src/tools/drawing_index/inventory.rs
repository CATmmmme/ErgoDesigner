//! 도면검색의 폴더 목록을 도면복사에서 읽기만 하는 연결 부품. 원본: core/drawing_inventory.py.
//!
//! schema 2 의 선택 키 `copy_inventory` 에 원래 열거 순서와 폴더 수정시각을 보존한다. 폴더 하나가 바뀌면 그 폴더만 다시 열고,
//! 파일 존재 확인은 실제 매칭 후보에 한정한다. 기존 DWG 목록은 순서를 알 수 없어 다중 후보를 직접 검색으로 재확인한다.
//! (`CopyIndex`·`resolve` 는 매칭 규칙이 있는 `drawing_path::index` 에 있다.)

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use serde_json::{json, Value};

use super::{is_set, scandir, Entry};
use crate::tools::drawing_path::name_excluded;

pub const KEY: &str = "copy_inventory";
pub const VERSION: i64 = 1;

/// 폴더 하나의 기록 — JSON `{"path", "mtime_ns", "entries": [[이름, 폴더?, 링크?], …]}`
#[derive(Debug, Clone, PartialEq)]
pub struct DirRecord {
    pub path: String,
    pub mtime_ns: i64,
    pub entries: Vec<(String, bool, bool)>,
}

impl DirRecord {
    pub fn to_json(&self) -> Value {
        json!({
            "path": self.path,
            "mtime_ns": self.mtime_ns,
            "entries": self.entries.iter().map(|(n, d, l)| json!([n, d, l])).collect::<Vec<_>>(),
        })
    }
}

/// 열쇠 — `os.path.normcase(abspath(normpath(...)))`. 윈도는 소문자·역슬래시, 그 밖은 정리만.
pub fn path_key(path: &str) -> String {
    let p = super::win_path(path);
    if cfg!(windows) {
        let abs = std::path::absolute(&p).map(|a| a.to_string_lossy().into_owned()).unwrap_or(p);
        abs.replace('/', "\\").to_lowercase()
    } else {
        let abs = if p.starts_with('/') { p } else { std::env::current_dir().map(|c| super::join(&c.to_string_lossy(), &p)).unwrap_or(p) };
        super::win_path(&abs)
    }
}

/// `path` 가 `root` 안(같음 포함)인가 — `commonpath` 와 같은 뜻
pub fn within(path: &str, root: &str) -> bool {
    let (p, r) = (path_key(path), path_key(root));
    if p == r {
        return true;
    }
    let sep = if cfg!(windows) { '\\' } else { '/' };
    let mut rr = r.clone();
    if !rr.ends_with(sep) {
        rr.push(sep);
    }
    p.starts_with(&rr)
}

pub fn directory_stamp(path: &str) -> Option<i64> {
    let m = std::fs::metadata(path).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    i64::try_from(t.as_nanos()).ok()
}

/// 이미 읽은 폴더 항목만 기록. 도중에 바뀌거나 분류에 실패하면 재사용하지 않는다.
pub fn capture(path: &str, entries: &[Result<Entry, ()>], before: Option<i64>) -> Option<DirRecord> {
    let before = before?;
    if directory_stamp(path) != Some(before) {
        return None;
    }
    let mut names = Vec::new();
    for e in entries {
        let e = e.as_ref().ok()?;
        names.push((e.name.clone(), e.follow_dir, e.is_symlink));
    }
    Some(DirRecord { path: path.to_string(), mtime_ns: before, entries: names })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.chars().any(|c| matches!(c, '/' | '\\' | '\0' | ':'))
}

/// JSON 한 칸이 올바른 폴더 기록인가 → 기록
fn valid_record(v: &Value) -> Option<DirRecord> {
    let o = v.as_object()?;
    let path = o.get("path")?.as_str()?;
    let mtime = o.get("mtime_ns")?;
    // 파이썬 isinstance(int) — bool 은 int 이지만 여기서는 JSON 정수만 받는다
    let mtime_ns = mtime.as_i64()?;
    let list = o.get("entries")?.as_array()?;
    let mut seen = HashSet::new();
    let mut entries = Vec::new();
    for e in list {
        let a = e.as_array()?;
        if a.len() != 3 {
            return None;
        }
        let name = a[0].as_str()?;
        if !valid_name(name) {
            return None;
        }
        let (d, l) = (a[1].as_bool()?, a[2].as_bool()?);
        if !seen.insert(name.to_lowercase()) {
            return None;
        }
        entries.push((name.to_string(), d, l));
    }
    Some(DirRecord { path: path.to_string(), mtime_ns, entries })
}

/// 폴더 항목 하나(이름, 폴더?, 링크?)
pub type Ent = (String, bool, bool);

/// 한 루트가 모은 (루트, (정규화, 경로) 목록, 복사 제외 파일 집합)
pub type PartRec = (String, Vec<(String, String)>, HashSet<String>);

/// `os.walk` 한 폴더 방문 — (폴더, 하위 폴더 이름들(고치면 가지치기), 파일 이름들)
pub type WalkVisit<'a> = &'a mut dyn FnMut(&str, &mut Vec<String>, &mut Vec<String>);

#[derive(Debug, Clone)]
struct Stored {
    rec: DirRecord,
    /// 옛 DWG 색인에서 되살린 기록의 "이 시각 이후로 바뀌었으면 무효" 기준(초)
    legacy_time: Option<f64>,
}

/// 읽는 설정(복사 쪽 cfg 에서 뽑은 것)
#[derive(Debug, Clone, Default)]
pub struct InvCfg {
    pub exts: String,
    pub recursive: bool,
    /// 검색에서 제외(`excl_mode == "search"`)일 때만 제외 단어를 건다
    pub excl_search: bool,
    pub excl_contains: Vec<String>,
    pub excl_exact: Vec<String>,
}

/// 색인 파일 자리(시험용으로 바꿀 수 있다)
#[derive(Debug, Clone, Default)]
pub struct InvEnv {
    pub index_file: Option<PathBuf>,
    pub settings_path: Option<PathBuf>,
}

pub struct Inventory {
    cfg: InvCfg,
    stop: Option<std::sync::Arc<AtomicBool>>,
    records: HashMap<String, Stored>,
    pub legacy: bool,
    pub reused: u64,
    pub read: u64,
    pub cached_roots: HashSet<String>,
    /// (루트, 그 루트가 모은 (정규화, 경로) 목록, 복사 제외 파일 집합)
    pub parts: Vec<PartRec>,
    /// 시험용: 기록을 못 써서 직접 읽은 폴더들(원본 시험이 `os.scandir` 호출 인자를 모으던 자리)
    #[cfg(test)]
    pub read_paths: Vec<String>,
}

fn parse_exts(exts: &str) -> HashSet<String> {
    exts.replace(',', "|").split('|').map(|e| e.trim().to_lowercase().trim_start_matches('.').to_string()).filter(|e| !e.is_empty()).collect()
}

impl Inventory {
    pub fn new(cfg: InvCfg, stop: Option<std::sync::Arc<AtomicBool>>, env: &InvEnv, log: &mut dyn FnMut(&str)) -> Inventory {
        let mut inv = Inventory { cfg, stop, records: HashMap::new(), legacy: false, reused: 0, read: 0, cached_roots: HashSet::new(), parts: vec![], #[cfg(test)] read_paths: vec![] };
        if !is_set(&inv.stop.as_deref()) {
            inv.load(env, log);
        }
        inv
    }

    pub fn stop_ref(&self) -> Option<&AtomicBool> {
        self.stop.as_deref()
    }

    pub fn stop_arc(&self) -> Option<std::sync::Arc<AtomicBool>> {
        self.stop.clone()
    }

    pub fn cfg(&self) -> &InvCfg {
        &self.cfg
    }

    fn load(&mut self, env: &InvEnv, log: &mut dyn FnMut(&str)) {
        if let Err(why) = self.try_load(env) {
            self.records.clear();
            log(&format!("[공유 색인] 직접 검색으로 보완: {why}"));
        }
    }

    fn try_load(&mut self, env: &InvEnv) -> Result<(), String> {
        use super::search as ds;
        let path = match &env.index_file {
            Some(p) => p.clone(),
            None => ds::index_path().map_err(|e| e.to_string())?,
        };
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let raw: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let index = ds::index_from_json(&raw)?;
        let stale = ds::staleness(&index, None, None, chrono::Local::now().naive_local(), ds::load_search_settings(env.settings_path.as_deref()).stale_days, false);
        // 건너뛴 다른 루트는 정상 루트의 기록까지 무효로 만들지 않는다.
        let reasons: Vec<&String> = stale.reasons.iter().filter(|r| !r.starts_with("건너뛴 대상 폴더")).collect();
        let created = ds::parse_time(&index.created_at());
        let age = stale.age_days.unwrap_or(0.0);
        if !reasons.is_empty() || created.is_none() || age < 0.0 {
            let why = if reasons.is_empty() { "만든 시각 확인 필요".to_string() } else { reasons.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" / ") };
            return Err(why);
        }
        let roots = raw.get("root_results").and_then(|v| v.as_array()).filter(|a| !a.is_empty() && a.iter().all(|r| r.is_object())).ok_or("범위 기록 없음")?;
        let covered: Vec<String> = roots.iter().filter(|r| r.get("ok").and_then(|v| v.as_bool()) == Some(true)).filter_map(|r| r.get("root").and_then(|v| v.as_str()).map(String::from)).collect();
        if let Some(saved) = raw.get(KEY).filter(|v| !v.is_null()) {
            let ok = saved.get("version").and_then(|v| v.as_i64()) == Some(VERSION);
            let dirs = saved.get("directories").and_then(|v| v.as_array());
            let (true, Some(dirs)) = (ok, dirs) else { return Err("폴더 기록 형식 확인 필요".into()) };
            for r in dirs {
                if let Some(rec) = valid_record(r) {
                    if covered.iter().any(|root| within(&rec.path, root)) {
                        self.records.insert(path_key(&rec.path), Stored { rec, legacy_time: None });
                    }
                }
            }
            return Ok(());
        }
        // 1.15 이후 DWG 색인: 정상 훑기 + 같은 규칙 + DWG만 요청한 범위.
        let exts = parse_exts(&self.cfg.exts);
        let rules = super::load_rules(env.settings_path.as_deref());
        let only_dwg: HashSet<String> = ["dwg".to_string()].into_iter().collect();
        if exts != only_dwg || raw.get("rules_stamp").and_then(|v| v.as_str()) != Some(ds::rules_stamp(&rules).as_str()) {
            return Err("기존 DWG 색인의 확장자·규칙 범위와 다름".into());
        }
        let (kws, exact): (&[String], &[String]) = if self.cfg.excl_search { (&self.cfg.excl_contains, &self.cfg.excl_exact) } else { (&[], &[]) };
        if rules.exclude_classes.iter().any(|w| !name_excluded(w, kws, exact)) || rules.exclude_keywords.iter().any(|w| !name_excluded(w, kws, &[])) {
            return Err("기존 DWG 색인에서 제외한 폴더의 추가 검색 필요".into());
        }
        let rows = raw.get("rows").and_then(|v| v.as_array());
        let row_ok = |r: &Value| r.as_array().map(|a| a.len() == 4 && a.iter().all(|x| x.is_string())).unwrap_or(false);
        if raw.get("row_count").and_then(|v| v.as_i64()) != rows.map(|r| r.len() as i64) || !rows.map(|r| r.iter().all(row_ok)).unwrap_or(false) {
            return Err("불완전한 폴더 목록".into());
        }
        let dwg = raw.get("dwg_rows").and_then(|v| v.as_array());
        let dwg_bad = match dwg {
            Some(d) => raw.get("dwg_count").and_then(|v| v.as_i64()) != Some(d.len() as i64) || !d.iter().all(|r| row_ok(r) && super::is_dwg_name(&super::basename(r[2].as_str().unwrap_or("")))),
            None => true,
        };
        if dwg_bad {
            return Err("DWG 목록 없음 또는 불완전한 기록".into());
        }
        let dwg = dwg.unwrap();
        let elapsed = raw.get("elapsed").and_then(|v| v.as_f64()).filter(|e| e.is_finite() && *e >= 0.0 && !raw["elapsed"].is_boolean());
        let Some(elapsed) = elapsed else { return Err("기존 DWG 색인의 시작 시각 확인 필요".into()) };
        // created_at 은 초 단위 종료시각, elapsed 는 소수 둘째 자리 반올림이다. 경과시간을 올림하고 1초를 더 뺀다.
        let created_ts = created.map(|c| c.and_local_timezone(chrono::Local).earliest().map(|t| t.timestamp() as f64).unwrap_or(0.0)).unwrap_or(0.0);
        let safe_before = created_ts - elapsed.ceil() - 1.0;
        let falsy = |v: Option<&Value>| match v {
            None | Some(Value::Null) | Some(Value::Bool(false)) => true,
            Some(Value::Number(n)) => n.as_f64() == Some(0.0),
            Some(Value::String(s)) => s.is_empty(),
            Some(Value::Array(a)) => a.is_empty(),
            _ => false,
        };
        let complete: Vec<String> = roots
            .iter()
            .filter(|r| r.get("ok").and_then(|v| v.as_bool()) == Some(true) && r.get("denied").and_then(|v| v.as_i64()) == Some(0) && falsy(r.get("carried")))
            .filter_map(|r| r.get("root").and_then(|v| v.as_str()).map(String::from))
            .collect();
        let mut dirs: Vec<String> = complete.clone();
        for row in &index.rows {
            if complete.iter().any(|r| within(&row[2], r)) {
                dirs.push(row[2].clone());
            }
        }
        let mut entries: HashMap<String, (String, Vec<Ent>)> = HashMap::new();
        for p in &dirs {
            entries.entry(path_key(p)).or_insert_with(|| (p.clone(), vec![]));
        }
        let mut uniq: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for p in &dirs {
            if seen.insert(path_key(p)) {
                uniq.push(p.clone());
            }
        }
        for p in &uniq {
            let parent = path_key(&super::dirname(p));
            if let Some(par) = entries.get_mut(&parent) {
                par.1.push((super::basename(p), true, false));
            }
        }
        for row in dwg {
            let p = row[2].as_str().unwrap_or("");
            let parent = path_key(&super::dirname(p));
            if let Some(par) = entries.get_mut(&parent) {
                par.1.push((super::basename(p), false, false));
            }
        }
        // 폴더 이름 순서가 원본 열거 순서가 아니므로 다중 매칭은 나중에 재확인한다.
        self.records = entries.into_iter().map(|(k, (p, e))| (k, Stored { rec: DirRecord { path: p, mtime_ns: 0, entries: e }, legacy_time: Some(safe_before) })).collect();
        self.legacy = true;
        Ok(())
    }

    /// 폴더 항목 — 기록이 맞으면 재사용, 아니면 직접 읽는다. 원본 `entries`.
    pub fn entries(&mut self, path: &str, root: &str) -> std::io::Result<Vec<Ent>> {
        if let Some(st) = self.records.get(&path_key(path)) {
            let stamp = directory_stamp(path);
            let valid = match (stamp, st.legacy_time) {
                (Some(s), Some(lt)) if self.legacy => (s as f64 / 1e9) <= lt,
                (Some(s), _) if !self.legacy => s == st.rec.mtime_ns,
                _ => false,
            };
            // 옛 색인은 링크 여부를 기록하지 않았다. 링크 폴더는 직접 확인한다.
            let is_link = self.legacy && std::fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false);
            if valid && !is_link {
                self.reused += 1;
                self.cached_roots.insert(path_key(root));
                return Ok(st.rec.entries.clone());
            }
        }
        self.read += 1;
        #[cfg(test)]
        self.read_paths.push(path.to_string());
        let mut out = Vec::new();
        for e in scandir(path)? {
            if is_set(&self.stop.as_deref()) {
                break;
            }
            // 항목 분류 실패는 os.walk 와 같이 폴더 아님으로
            if let Ok(e) = e {
                out.push((e.name, e.follow_dir, e.is_symlink));
            }
        }
        Ok(out)
    }

    /// `os.walk(topdown=True)` 의 순서·가지치기를 유지하며 폴더별 기록을 읽는다. `visit(폴더, &mut 하위 폴더 이름들, &mut 파일 이름들)` 가
    /// 하위 폴더 목록을 고치면 그만큼만 내려간다(가지치기).
    pub fn walk(&mut self, root: &str, visit: WalkVisit) -> std::io::Result<()> {
        let mut pending = vec![root.to_string()];
        while let Some(path) = pending.pop() {
            if is_set(&self.stop.as_deref()) {
                break;
            }
            let entries = match self.entries(&path, root) {
                Ok(e) => e,
                Err(e) => {
                    if !self.cfg.recursive {
                        return Err(e);
                    }
                    continue;
                }
            };
            if !self.cfg.recursive {
                // 기존 비재귀 os.listdir 는 폴더 이름도 반환한다(그 동작까지 유지).
                let mut files: Vec<String> = entries.iter().map(|e| e.0.clone()).collect();
                visit(&path, &mut vec![], &mut files);
                return Ok(());
            }
            let mut dirs: Vec<String> = entries.iter().filter(|e| e.1).map(|e| e.0.clone()).collect();
            let mut files: Vec<String> = entries.iter().filter(|e| !e.1).map(|e| e.0.clone()).collect();
            let links: HashSet<&str> = entries.iter().filter(|e| e.1 && e.2).map(|e| e.0.as_str()).collect();
            visit(&path, &mut dirs, &mut files);
            let links: HashSet<String> = links.into_iter().map(String::from).collect();
            for name in dirs.iter().rev() {
                if !links.contains(name) {
                    pending.push(super::join(&path, name));
                }
            }
        }
        Ok(())
    }

    pub fn summary(&self, log: &mut dyn FnMut(&str)) {
        log(&format!(
            "[공유 색인] 폴더 {}개 재사용 · {}개 추가 검색{}",
            group3(self.reused),
            group3(self.read),
            if self.legacy && self.reused > 0 { " (기존 DWG 목록)" } else { "" }
        ));
    }
}

/// 파이썬 `format(n, ",")`
pub fn group3(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
