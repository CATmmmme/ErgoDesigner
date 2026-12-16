//! 검색 폴더 색인 · 찾기(매칭 단계). 원본: core/drawing_path.py `build_index`·`_build_direct_index`·`_stages`·`_search`·`_find_files`(L256-509),
//! core/drawing_inventory.py `CopyIndex`(L206-246).
//!
//! 색인 = 이름·이름 없는 이름(stem)·정규화 이름 세 사전과 (정규화, 경로) 목록. [`CopyIndex`] 는 거기에 공유 폴더 기록(`Inventory`)을 묶어,
//! 고른 후보가 없어졌거나 못 찾았을 때만 검색 폴더를 다시 읽는다.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::{drop_last_alpha, name_excluded, norm_subst, normalize, path_excluded, splitext, strip_paren, subst_variants, ProcessCfg, Subst, TAG_ALPHA_DROP};
use crate::tools::drawing_index::inventory::{path_key, InvCfg, InvEnv, Inventory, WalkVisit};
use crate::tools::drawing_index::{is_set, join, scandir};

#[derive(Debug, Default, Clone)]
pub struct FileIndex {
    pub by_name: HashMap<String, Vec<String>>,
    pub by_stem: HashMap<String, Vec<String>>,
    pub by_norm: HashMap<String, Vec<String>>,
    /// (정규화한 이름, 경로) — 담은 순서
    pub flat: Vec<(String, String)>,
}

impl FileIndex {
    fn add(&mut self, fname: &str, full: &str, norm: String) {
        self.by_name.entry(fname.to_lowercase()).or_default().push(full.to_string());
        self.by_stem.entry(splitext(fname).0.to_lowercase()).or_default().push(full.to_string());
        self.by_norm.entry(norm.clone()).or_default().push(full.to_string());
        self.flat.push((norm, full.to_string()));
    }

    pub fn is_empty(&self) -> bool {
        self.flat.is_empty()
    }
}

/// 색인을 만들 때 읽는 설정(복사 cfg 에서 뽑은 것)
#[derive(Debug, Clone, Default)]
pub struct IndexCfg {
    pub dirs: Vec<String>,
    pub recursive: bool,
    pub exts: String,
    pub excl_contains: Vec<String>,
    pub excl_exact: Vec<String>,
    /// 제외 방식이 "검색에서 제외"인가(아니면 "복사만 제외")
    pub excl_search: bool,
}

impl IndexCfg {
    pub fn from_process(c: &ProcessCfg) -> IndexCfg {
        IndexCfg { dirs: c.dirs.clone(), recursive: c.recursive, exts: c.exts.clone(), excl_contains: c.excl.contains.clone(), excl_exact: c.excl.exact.clone(), excl_search: c.excl_mode == "search" }
    }

    /// 분류 배포의 작업 폴더 색인(확장자·제외 없음)
    pub fn work_dir(work: &str, recursive: bool) -> IndexCfg {
        IndexCfg { dirs: vec![work.to_string()], recursive, exts: String::new(), excl_contains: vec![], excl_exact: vec![], excl_search: true }
    }

    fn inv_cfg(&self) -> InvCfg {
        InvCfg { exts: self.exts.clone(), recursive: self.recursive, excl_search: self.excl_search, excl_contains: self.excl_contains.clone(), excl_exact: self.excl_exact.clone() }
    }
}

fn parse_exts(exts: &str) -> Vec<String> {
    exts.replace(',', "|").split('|').map(|x| x.trim().to_lowercase()).filter(|e| !e.is_empty()).map(|e| if e.starts_with('.') { e } else { format!(".{e}") }).collect()
}

/// `os.walk(topdown)` 대응(공유 기록 없이 직접 읽기). 비재귀면 `os.listdir` 한 번(폴더 이름도 파일 목록에 들어간다).
fn direct_walk(root: &str, recursive: bool, stop: Option<&AtomicBool>, visit: WalkVisit) -> Result<(), String> {
    if !recursive {
        let names: Vec<String> = std::fs::read_dir(root).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        let mut files = names;
        visit(root, &mut vec![], &mut files);
        return Ok(());
    }
    let mut pending = vec![root.to_string()];
    while let Some(path) = pending.pop() {
        if is_set(&stop) {
            break;
        }
        let Ok(entries) = scandir(&path) else { continue };
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        let mut links: HashSet<String> = HashSet::new();
        for e in entries {
            match e {
                Ok(e) if e.follow_dir => {
                    if e.is_symlink {
                        links.insert(e.name.clone());
                    }
                    dirs.push(e.name);
                }
                Ok(e) => files.push(e.name),
                Err(()) => {}
            }
        }
        visit(&path, &mut dirs, &mut files);
        for name in dirs.iter().rev() {
            if !links.contains(name) {
                pending.push(join(&path, name));
            }
        }
    }
    Ok(())
}

/// 기존 열거·매칭용 목록 생성. 공유 기록이 없으면 이전 직접 검색 그대로. (색인, 복사제외 파일 집합)
pub fn build_direct_index(cfg: &IndexCfg, log: &mut dyn FnMut(&str), stop: Option<&AtomicBool>, mut inventory: Option<&mut Inventory>) -> Result<(FileIndex, HashSet<String>), String> {
    let mut idx = FileIndex::default();
    let mut excluded: HashSet<String> = HashSet::new();
    let exts = parse_exts(&cfg.exts);
    let (kws, exact) = (&cfg.excl_contains, &cfg.excl_exact);
    let (mut total, mut skip_dirs, mut skip_files) = (0u64, 0u64, 0u64);

    for root_dir in &cfg.dirs {
        if is_set(&stop) {
            break;
        }
        if !std::path::Path::new(root_dir).is_dir() {
            log(&format!("[경고] 폴더를 찾을 수 없습니다: {root_dir}"));
            continue;
        }
        log(&format!("[색인] {}: {root_dir}", if inventory.is_some() { "공유 기록 확인 중" } else { "검색 중" }));
        let root_start = idx.flat.len();
        let mut root_excluded: HashSet<String> = HashSet::new();
        let has_rules = !kws.is_empty() || !exact.is_empty();
        let mut visit = |cur: &str, subdirs: &mut Vec<String>, files: &mut Vec<String>| {
            if is_set(&stop) {
                subdirs.clear();
                return;
            }
            if has_rules && cfg.excl_search {
                let before = subdirs.len();
                subdirs.retain(|d| !name_excluded(d, kws, exact));
                skip_dirs += (before - subdirs.len()) as u64;
            }
            let cur_bad = has_rules && path_excluded(cur, root_dir, kws, exact);
            if cur_bad && cfg.excl_search {
                return;
            }
            for fname in files.iter() {
                let (stem, ext) = splitext(fname);
                if !exts.is_empty() && !exts.contains(&ext.to_lowercase()) {
                    continue;
                }
                let full = join(cur, fname);
                total += 1;
                if cur_bad {
                    excluded.insert(full.clone());
                    root_excluded.insert(full.clone());
                    skip_files += 1;
                }
                let n = normalize(&stem);
                idx.add(fname, &full, n);
            }
        };
        match inventory.as_deref_mut() {
            Some(inv) => inv.walk(root_dir, &mut visit).map_err(|e| e.to_string())?,
            None => direct_walk(root_dir, cfg.recursive, stop, &mut visit)?,
        }
        if let Some(inv) = inventory.as_deref_mut() {
            let root_flat = idx.flat[root_start..].to_vec();
            inv.parts.push((root_dir.clone(), root_flat, root_excluded));
        }
    }
    log(&format!("[색인] 파일 {}개 확인 완료", crate::tools::drawing_index::inventory::group3(total)));
    if skip_dirs > 0 {
        let all: Vec<&str> = exact.iter().chain(kws.iter()).map(|s| s.as_str()).collect();
        log(&format!("[제외] '{}' 폴더 {skip_dirs}개 건너뜀", all.join(" / ")));
    }
    if skip_files > 0 {
        log(&format!("[제외] 복사 대상에서 뺀 파일 {skip_files}개"));
    }
    Ok((idx, excluded))
}

// ---------------------------------------------------------------------------
// 매칭
// ---------------------------------------------------------------------------
/// 옛 매칭 단계(완전→이름→정규화→앞부분→부분) 그대로.
fn stages(cands: &[(String, String)], idx: &FileIndex) -> (Vec<String>, String) {
    for (k, tag) in cands {
        if let Some(v) = idx.by_name.get(&k.to_lowercase()) {
            return (v.clone(), format!("완전일치{tag}"));
        }
    }
    for (k, tag) in cands {
        if let Some(v) = idx.by_stem.get(&k.to_lowercase()) {
            return (v.clone(), format!("이름일치{tag}"));
        }
    }
    for (k, tag) in cands {
        let n = normalize(k);
        if !n.is_empty() {
            if let Some(v) = idx.by_norm.get(&n) {
                return (v.clone(), format!("정규화일치{tag}"));
            }
        }
    }
    for (k, tag) in cands {
        let n = normalize(k);
        if !n.is_empty() {
            let hits: Vec<String> = idx.flat.iter().filter(|(s, _)| s.starts_with(&n)).map(|(_, p)| p.clone()).collect();
            if !hits.is_empty() {
                return (hits, format!("앞부분일치{tag}"));
            }
        }
    }
    for (k, tag) in cands {
        let n = normalize(k);
        if n.chars().count() >= 2 {
            let hits: Vec<String> = idx.flat.iter().filter(|(s, _)| s.contains(&n)).map(|(_, p)| p.clone()).collect();
            if !hits.is_empty() {
                return (hits, format!("부분일치{tag}"));
            }
        }
    }
    (vec![], String::new())
}

/// 옛 단계 -> (못 찾으면) 대체 문구 변형으로 같은 단계.
fn search(key: &str, idx: &FileIndex, use_strip: bool, rules: &[Subst]) -> (Vec<String>, String) {
    let mut cands = vec![(key.to_string(), String::new())];
    if use_strip {
        let k2 = strip_paren(key);
        if !k2.is_empty() && k2.to_lowercase() != key.to_lowercase() {
            cands.push((k2, "·괄호제외".to_string()));
        }
    }
    let (paths, how) = stages(&cands, idx);
    if !paths.is_empty() {
        return (paths, how);
    }
    let mut ocands: Vec<(String, String)> = Vec::new();
    for (k, tag) in &cands {
        for (v, t) in subst_variants(k, rules) {
            ocands.push((v, format!("{tag}{t}")));
        }
    }
    if !ocands.is_empty() {
        return stages(&ocands, idx);
    }
    (vec![], String::new())
}

/// (찾은 경로 목록, 매칭 방식). 못 찾으면 ([], "").
///
/// 순서: 옛 단계(괄호 제외 포함) -> 대체 문구(`rules` — None 이면 기본 O000=O00) -> 조항 2(끝 영문자 1자 빼고 옛 단계 -> 대체 문구).
/// 앞 순서에서 찾으면 뒤는 쓰지 않으므로 옛 규칙으로 찾던 결과는 바뀌지 않는다.
pub fn find_files_in(key: &str, idx: &FileIndex, use_strip: bool, rules: &[Subst]) -> (Vec<String>, String) {
    let key = key.trim();
    if key.is_empty() {
        return (vec![], String::new());
    }
    let (paths, how) = search(key, idx, use_strip, rules);
    if !paths.is_empty() {
        return (paths, how);
    }
    if let Some(k2) = drop_last_alpha(key) {
        let (paths, how) = search(&k2, idx, use_strip, rules);
        if !paths.is_empty() {
            return (paths, format!("{how}{TAG_ALPHA_DROP}"));
        }
    }
    (vec![], String::new())
}

/// 공유 기록(`Inventory`)을 묶은 색인 — 선택 후보만 확인한다.
pub struct CopyIndex {
    pub idx: FileIndex,
    pub inventory: Inventory,
    pub excluded: HashSet<String>,
    pub refreshed: bool,
    pub cfg: IndexCfg,
}

impl CopyIndex {
    /// 색인 만들기 — 원본 `build_index`.
    pub fn build(cfg: &IndexCfg, log: &mut dyn FnMut(&str), stop: Option<Arc<AtomicBool>>, env: &InvEnv) -> Result<CopyIndex, String> {
        let mut inventory = Inventory::new(cfg.inv_cfg(), stop.clone(), env, log);
        let (idx, excluded) = build_direct_index(cfg, log, stop.as_deref(), Some(&mut inventory))?;
        inventory.summary(log);
        Ok(CopyIndex { idx, inventory, excluded, refreshed: false, cfg: cfg.clone() })
    }

    /// 원본 `find_files` 가 CopyIndex 일 때 부르는 `resolve`.
    pub fn resolve(&mut self, key: &str, use_strip: bool, rules: &[Subst], log: &mut dyn FnMut(&str)) -> (Vec<String>, String) {
        let (paths, how) = find_files_in(key, &self.idx, use_strip, rules);
        let stopped = self.inventory.stop_ref().map(|s| s.load(Ordering::Relaxed)).unwrap_or(false);
        if key.trim().is_empty() || self.refreshed || self.inventory.cached_roots.is_empty() || stopped {
            return (paths, how);
        }
        let missing = paths.iter().any(|p| !std::path::Path::new(p).exists());
        if paths.is_empty() || missing || (self.inventory.legacy && paths.len() > 1) {
            let why = if paths.is_empty() {
                "찾지 못한 도면"
            } else if missing {
                "삭제·이동된 후보"
            } else {
                "기존 색인의 중복 순서"
            };
            log(&format!("[공유 색인] {why} 확인을 위해 검색 폴더를 다시 확인합니다"));
            let stop = self.inventory.stop_arc();
            let mut flat: Vec<(String, String)> = Vec::new();
            let mut excluded: HashSet<String> = HashSet::new();
            let parts = self.inventory.parts.clone();
            for (root, old_flat, old_excluded) in parts {
                if stop.as_deref().map(|s| s.load(Ordering::Relaxed)).unwrap_or(false) {
                    break;
                }
                if self.inventory.cached_roots.contains(&path_key(&root)) {
                    let mut c = self.cfg.clone();
                    c.dirs = vec![root.clone()];
                    // 직접 읽기에 실패해도 이미 있던 기록은 버리지 않는다(원본은 예외가 그대로 올라간다 — 열거 오류는 드물다)
                    if let Ok((values, part_excluded)) = build_direct_index(&c, log, stop.as_deref(), None) {
                        flat.extend(values.flat);
                        excluded.extend(part_excluded);
                    }
                } else {
                    flat.extend(old_flat);
                    excluded.extend(old_excluded);
                }
            }
            let mut fresh = FileIndex::default();
            for (norm, path) in &flat {
                let name = crate::tools::drawing_index::basename(path);
                fresh.by_name.entry(name.to_lowercase()).or_default().push(path.clone());
                fresh.by_stem.entry(splitext(&name).0.to_lowercase()).or_default().push(path.clone());
                fresh.by_norm.entry(norm.clone()).or_default().push(path.clone());
            }
            fresh.flat = flat;
            self.idx = fresh;
            self.excluded = excluded;
            self.refreshed = true;
            return find_files_in(key, &self.idx, use_strip, rules);
        }
        (paths, how)
    }

    /// 원본 `find_files(key, idx, ...)` — `rules` None 이면 기본 대체 항목.
    pub fn find_files(&mut self, key: &str, use_strip: bool, rules: Option<&[Subst]>, log: &mut dyn FnMut(&str)) -> (Vec<String>, String) {
        let r: Vec<Subst> = match rules {
            Some(r) => r.to_vec(),
            None => norm_subst(None),
        };
        self.resolve(key, use_strip, &r, log)
    }
}
