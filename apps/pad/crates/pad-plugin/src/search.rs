//! 한 곳에서 찾기의 패드 몫(R0726 연동 3단계, ErgoDesigner `docs/연동.md` §4): 패드 폴더의 판(`.odboard`)을 훑어 수식 원문·글 영역의 글·표 칸·구역 이름·메모·카드 제목·파일 이름에서 찾는다(5단계부터 옛 `.odpad` 는 색인하지 않는다 — 화면에서 열지 않는 파일이다).
//! 껍데기(ErgoDesigner `ergo_search`)가 부르는 **일반 함수**다 — `#[tauri::command]` 가 아니라 탭 ACL 에 안 오른다. 링크 글자(`ergo://pad/…#<영역 id>`)는 껍데기가 만든다(여기는 폴더 기준 경로와 영역 id 만 돌려준다).
//!
//! 캐시: 파일마다 (경로, 수정 시각, 크기)를 열쇠로 '찾을 글'을 한 번 만들고, 그 뒤 찾기는 폴더를 훑어 `stat` 만 한다(바뀐 파일만 다시 읽는다). 처음 찾을 때 만드는 시간은 `budget` 안에서만 쓰고,
//! 넘으면 만든 데까지로 찾아 `complete: false` 로 알린다 — 다음 찾기가 이어서 만든다. 열려 있는 문서의 저장 안 한 편집은 보지 않는다(디스크의 글을 본다).
//! shortcut: 하위 폴더 깊이 12·파일 20,000개·한 파일 20 MiB 까지만 본다(그 너머는 건너뜀). 심볼릭 링크와 `.`으로 시작하는 폴더(`.trash` 등)는 따라가지 않는다 — 폴더 밖으로 나가지 않게.

use pad_core::{Document, Region, RegionBody, Section};
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};

/// 결과 상한(호출자가 더 크게 줘도 이 값에서 자른다)
pub const MAX_HITS: usize = 200;
const MAX_DEPTH: usize = 12;
const MAX_FILES: usize = 20_000;
const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// 한 파일에서 결과로 내는 영역 수(한 계산서가 결과를 다 차지하지 않게)
const PER_FILE: usize = 3;
const MAX_QUERY_CHARS: usize = 200;
const MAX_TERMS: usize = 8;
const SNIPPET_CHARS: usize = 90;
/// 결과 제목 글자 수 상한(캐시도 이만큼만 쥔다) — 거대한 제목이 화면을 멈추지 않게(결함 찾기 1회차 4). [AI 제안] 200자(질문 상한·요청함 공급자와 같은 값)
const MAX_TITLE_CHARS: usize = 200;
/// 예산이 훑기에 다 쓰여도 찾기 한 번이 최소한 만드는 파일 수(결함 찾기 1회차 7) — 여러 번 찾으면 색인이 끝까지 는다. [AI 제안] 20개
const MIN_FILES_PER_SEARCH: usize = 20;
/// 영역 하나에서 모아 두는 글자 수 상한(표·긴 글이 캐시를 키우지 않게)
const UNIT_CHARS: usize = 4_000;

/// 결과 한 줄 — 껍데기가 `path`·`region` 으로 `ergo://pad/<path>#<region>` 를 만든다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// 패드 폴더 기준 경로(`/` 구분)
    pub path: String,
    /// 영역 id(파일 이름·제목만 맞았으면 없음)
    pub region: Option<String>,
    /// 문서 제목(`meta.title`, 없으면 파일 이름에서 `.odboard` 뺀 것)
    pub title: String,
    pub snippet: String,
    /// 파일 수정 시각(유닉스 초)
    pub when: i64,
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub hits: Vec<Hit>,
    /// 폴더에서 본 `.odboard` 파일 수와 그 가운데 찾을 글이 만들어진 수(만들기가 시간 안에 끝났으면 둘이 같다)
    pub files: usize,
    pub indexed: usize,
}

impl Found {
    pub fn complete(&self) -> bool {
        self.indexed >= self.files
    }
}

struct Unit {
    region: Option<String>,
    text: String,
    low: String,
}

struct Doc {
    title: String,
    name_low: String,
    units: Vec<Unit>,
}

/// 파일 서명: (수정 시각 ns, 크기, 바뀐 표지). 바뀐 표지는 유닉스는 ctime(시각을 되돌려도 안 되돌려진다), 그 밖은 앞·뒤 조각 해시(결함 찾기 1회차 10)
type Sig = (u128, u64, u128);

/// 프로세스 안에서 한 벌. 열쇠는 파일의 실제 경로(폴더가 달라도 겹치지 않는다).
type Cache = HashMap<PathBuf, (Sig, Arc<Doc>)>;
static CACHE: Mutex<Option<Cache>> = Mutex::new(None);

fn mtime_ns(t: SystemTime) -> u128 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

#[cfg_attr(unix, allow(dead_code))]
/// 앞·뒤 4 KiB 조각의 해시(FNV-1a 64) — 바뀐 시각(ctime)을 못 얻는 곳에서 '크기 같고 수정 시각만 되돌린' 파일을 가리는 표지(결함 찾기 1회차 10)
fn sample_hash(path: &Path, len: u64) -> u128 {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return 0 };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut buf = [0u8; 4096];
    for at in [0, len.saturating_sub(4096)] {
        if f.seek(SeekFrom::Start(at)).is_err() {
            return 0;
        }
        let n = f.read(&mut buf).unwrap_or(0);
        for b in &buf[..n] {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        if len <= 4096 {
            break;
        }
    }
    u128::from(h)
}

#[cfg(unix)]
fn change_stamp(_path: &Path, md: &fs::Metadata) -> u128 {
    use std::os::unix::fs::MetadataExt;
    (md.ctime().max(0) as u128) * 1_000_000_000 + md.ctime_nsec().max(0) as u128
}

#[cfg(not(unix))]
fn change_stamp(path: &Path, md: &fs::Metadata) -> u128 {
    sample_hash(path, md.len()) // std 는 윈도의 '바뀐 시각'을 안 준다 — 앞·뒤 조각으로 가린다(한계: 가운데만 같은 크기로 바뀌고 시각이 되돌려지면 놓친다)
}

struct Entry {
    path: PathBuf,
    sig: Sig,
}

/// `root` 아래 판(`.odboard`) 파일 목록(경로·서명) — 옛 `.odpad` 는 화면에서 열지 않으므로(5단계) 색인하지 않는다. 심볼릭 링크·숨은 폴더는 안 따라간다. 이름순으로 고정해 만들기가 매번 같은 차례로 이어진다.
fn walk(root: &Path) -> Vec<Entry> {
    let mut out = vec![];
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.filter_map(Result::ok) {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let name = e.file_name();
            let name_s = name.to_string_lossy();
            if ft.is_dir() {
                if depth < MAX_DEPTH && !name_s.starts_with('.') {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() && e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("odboard")) && !name_s.starts_with('.') {
                let Ok(md) = e.metadata() else { continue };
                if md.len() > MAX_FILE_BYTES {
                    continue;
                }
                out.push(Entry { path: e.path(), sig: (md.modified().map(mtime_ns).unwrap_or(0), md.len(), change_stamp(&e.path(), &md)) });
                if out.len() >= MAX_FILES {
                    out.sort_by(|a, b| a.path.cmp(&b.path));
                    return out;
                }
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// 글 영역(ProseMirror JSON)에서 글자만 뽑는다: 글 조각·글 안 수식의 LaTeX, 블록이 끝나면 줄바꿈.
fn pm_text(v: &Value, out: &mut String, depth: usize) {
    if depth > 64 || out.chars().count() > UNIT_CHARS {
        return;
    }
    if let Some(t) = v.get("text").and_then(Value::as_str) {
        out.push_str(t);
        return;
    }
    if v.get("type").and_then(Value::as_str) == Some("math_inline") {
        if let Some(l) = v.get("attrs").and_then(|a| a.get("latex")).and_then(Value::as_str) {
            out.push_str(l);
        }
        return;
    }
    if let Some(kids) = v.get("content").and_then(Value::as_array) {
        for k in kids {
            pm_text(k, out, depth + 1);
        }
        if matches!(v.get("type").and_then(Value::as_str), Some("paragraph" | "heading" | "list_item")) {
            out.push('\n');
        }
    }
}

/// 글자 하나씩 소문자로(첫 글자만) — 'İ' 처럼 소문자가 두 글자로 늘어나는 글자가 있어도 위치가 어긋나지 않게(요청함 `find.rs` 와 같은 방식, 결함 찾기 1회차 9)
fn lower(s: &str) -> String {
    s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
}

/// `max` 글자를 넘으면 앞 `max` 글자 + `…`
fn clip_title(s: &str) -> String {
    match s.char_indices().nth(MAX_TITLE_CHARS) {
        None => s.to_string(),
        Some((i, _)) => format!("{}…", &s[..i]),
    }
}

fn clip(mut s: String) -> String {
    if let Some((i, _)) = s.char_indices().nth(UNIT_CHARS) {
        s.truncate(i);
    }
    s
}

fn region_text(r: &Region) -> String {
    let mut s = match &r.body {
        RegionBody::Math { source } => source.clone(),
        RegionBody::Text(json) => {
            let mut t = String::new();
            if let Ok(v) = serde_json::from_str::<Value>(json) {
                pm_text(&v, &mut t, 0);
            }
            t
        }
        RegionBody::Selector(sp) => format!("{}\n{}", sp.tool_id, sp.reason),
        RegionBody::Table(t) => {
            let head = t.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>().join(" | ");
            let rows = t.cells.iter().take(200).map(|row| row.join(" | ")).collect::<Vec<_>>().join("\n");
            format!("{head}\n{rows}")
        }
        _ => String::new(),
    };
    if !r.memo.trim().is_empty() {
        s.push('\n');
        s.push_str(&r.memo);
    }
    clip(s)
}

fn collect(sec: &Section, units: &mut Vec<Unit>) {
    let first = sec.regions.first().map(|r| r.id.clone());
    if let Some(name) = sec.name.as_deref().filter(|n| !n.trim().is_empty()) {
        let name = clip(name.to_string());
        units.push(Unit { region: first, low: lower(&name), text: name });
    }
    for r in &sec.regions {
        let text = region_text(r);
        if !text.trim().is_empty() {
            units.push(Unit { region: Some(r.id.clone()), low: lower(&text), text });
        }
    }
    for c in &sec.children {
        collect(c, units);
    }
}

fn build(path: &Path) -> Doc {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut doc = Doc { title: clip_title(&stem), name_low: lower(&clip_title(&stem)), units: vec![] };
    let Ok((d, _warn)) = pad_file::read(path) else { return doc }; // 못 읽는 파일은 이름만 찾는다(알려진 모양이 아니면 건너뜀)
    index_document(&d, &mut doc);
    doc
}

fn index_document(d: &Document, doc: &mut Doc) {
    if !d.meta.title.trim().is_empty() {
        doc.title = clip_title(d.meta.title.trim()); // 거대한 제목은 여기서 자른다 — 캐시도 잘린 것만 쥔다(결함 찾기 1회차 4)
        doc.name_low = format!("{} {}", doc.name_low, lower(&doc.title));
    }
    for s in &d.sections {
        collect(s, &mut doc.units);
    }
    board_titles(&d.board, &mut doc.units);
}

/// 판(`.odboard`)의 카드 제목(`board.nodes[].title`)을 찾을 글에 더한다 — 그 카드의 첫 영역으로 간다(영역이 없는 카드는 문서만). 제목이 없는 카드는 종류 이름이 화면 기본이라 색인하지 않는다.
fn board_titles(board: &str, units: &mut Vec<Unit>) {
    let Ok(Value::Object(b)) = serde_json::from_str::<Value>(board) else { return };
    for node in b.get("nodes").and_then(Value::as_array).into_iter().flatten() {
        let Some(title) = node.get("title").and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty()) else { continue };
        let region = node.get("regions").and_then(Value::as_array).and_then(|r| r.first()).and_then(Value::as_str).map(str::to_owned);
        let title = clip(title.to_owned());
        units.push(Unit { region, low: lower(&title), text: title });
    }
}

pub fn terms(query: &str) -> Vec<String> {
    lower(&query.chars().take(MAX_QUERY_CHARS).collect::<String>()).split_whitespace().take(MAX_TERMS).map(str::to_owned).collect()
}

fn snippet(text: &str, terms: &[String]) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let hit = lines.iter().find_map(|l| {
        let low: Vec<char> = lower(l).chars().collect(); // 글자 수가 원문과 같다 — 위치가 어긋나지 않는다
        terms.iter().filter_map(|t| find_chars(&low, &t.chars().collect::<Vec<_>>())).min().map(|at| (*l, at))
    });
    let Some((line, at)) = hit.or_else(|| lines.first().map(|l| (*l, 0))) else { return String::new() };
    let chars: Vec<char> = line.chars().collect();
    let start = at.saturating_sub(SNIPPET_CHARS / 3).min(chars.len());
    let end = (start + SNIPPET_CHARS).min(chars.len());
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < chars.len() {
        out.push('…');
    }
    out
}

fn find_chars(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (0..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// `entries` 가운데 찾을 글이 만들어진 것(캐시에서 서명이 같은 것 + 시간 안에 새로 만든 것). 찾기(`search`)와 뜻으로 찾기용 글 꺼내기(`texts`)가 같이 쓴다.
fn load(root: &Path, entries: &[Entry], deadline: Instant, hard: Instant) -> HashMap<PathBuf, Arc<Doc>> {
    // 1) 캐시에서 서명이 같은 것을 꺼내고, 바뀌었거나 없는 것을 모은다
    let mut docs: HashMap<PathBuf, Arc<Doc>> = HashMap::new();
    let mut todo: Vec<&Entry> = vec![];
    {
        let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let cache = g.get_or_insert_with(HashMap::new);
        let live: HashSet<&PathBuf> = entries.iter().map(|e| &e.path).collect();
        cache.retain(|p, _| p.starts_with(root) && live.contains(p)); // 지워진 파일과 다른 폴더(패드 폴더를 바꾼 옛 폴더)는 캐시에서도 뺀다(결함 찾기 1회차 6)
        for e in entries {
            match cache.get(&e.path) {
                Some((sig, d)) if *sig == e.sig => {
                    docs.insert(e.path.clone(), d.clone());
                }
                _ => todo.push(e),
            }
        }
    }
    // 2) 모자란 것을 시간 안에서 만든다(몇 갈래로 나눠 읽는다 — 파일 읽기와 JSON 풀기가 일의 전부)
    if !todo.is_empty() {
        let n = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
        let built: Mutex<Vec<(PathBuf, Sig, Arc<Doc>)>> = Mutex::new(vec![]);
        let next = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..n {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(e) = todo.get(i) else { return };
                        let now = Instant::now();
                        if now >= hard || (now >= deadline && i >= MIN_FILES_PER_SEARCH) {
                            return;
                        }
                        let d = Arc::new(build(&e.path));
                        built.lock().unwrap_or_else(|x| x.into_inner()).push((e.path.clone(), e.sig, d));
                    }
                });
            }
        });
        let built = built.into_inner().unwrap_or_else(|x| x.into_inner());
        let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let cache = g.get_or_insert_with(HashMap::new);
        for (p, sig, d) in built {
            cache.insert(p.clone(), (sig, d.clone()));
            docs.insert(p, d);
        }
    }
    docs
}

/// 예산을 넘긴 뒤에도 최소 파일 수를 만들 때 더 쓸 수 있는 시간(그 너머는 멈춘다 — 전체 시간 상한)
const GRACE: Duration = Duration::from_millis(250);

/// `root` 폴더에서 `query` 를 찾는다. 만드는 시간은 `budget` 안에서 쓰되, 훑기(walk)가 예산을 다 먹어도 찾기 한 번에 최소 [`MIN_FILES_PER_SEARCH`] 개(최대 [`GRACE`] 더)는 만든다 — 그래야 폴더가 커도 찾을 때마다 색인이 자란다(결함 찾기 1회차 7).
pub fn search(root: &Path, query: &str, limit: usize, budget: Duration) -> Found {
    let deadline = Instant::now() + budget;
    let hard = deadline + GRACE;
    let terms = terms(query);
    let entries = walk(root);
    let mut found = Found { files: entries.len(), ..Found::default() };
    if terms.is_empty() {
        found.indexed = entries.len();
        return found;
    }
    let docs = load(root, &entries, deadline, hard);
    found.indexed = docs.len();
    // 3) 찾기
    let mut hits: Vec<(usize, Hit)> = vec![];
    for e in &entries {
        let Some(doc) = docs.get(&e.path) else { continue };
        let Ok(rel) = e.path.strip_prefix(root) else { continue };
        let rel_s = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        let when = (e.sig.0 / 1_000_000_000) as i64;
        // 이름 쪽 글: 파일 이름·문서 제목 + 폴더 경로 — 낱말마다 이름·본문 어디든 맞으면 맞는다(결함 찾기 1회차 8)
        let name_low = format!("{} {}", doc.name_low, lower(&rel_s));
        let name_hits = terms.iter().filter(|t| name_low.contains(t.as_str())).count();
        let mut file_hits: Vec<(usize, Hit)> = vec![];
        for u in &doc.units {
            // 낱말이 모두 이 영역의 글이나 파일 이름·제목 가운데 어디엔가 있어야 한다
            if !terms.iter().all(|t| u.low.contains(t.as_str()) || name_low.contains(t.as_str())) {
                continue;
            }
            let in_unit = terms.iter().filter(|t| u.low.contains(t.as_str())).count();
            if in_unit == 0 {
                continue;
            }
            file_hits.push((10 * in_unit + 50 * name_hits, Hit { path: rel_s.clone(), region: u.region.clone(), title: doc.title.clone(), snippet: snippet(&u.text, &terms), when }));
        }
        if file_hits.is_empty() && name_hits == terms.len() {
            file_hits.push((50 * name_hits, Hit { path: rel_s.clone(), region: None, title: doc.title.clone(), snippet: String::new(), when }));
        }
        file_hits.sort_by_key(|a| std::cmp::Reverse(a.0));
        file_hits.truncate(PER_FILE);
        hits.extend(file_hits);
    }
    hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.when.cmp(&a.1.when)).then_with(|| a.1.path.cmp(&b.1.path)).then_with(|| a.1.region.cmp(&b.1.region)));
    found.hits = hits.into_iter().map(|(_, h)| h).take(limit.min(MAX_HITS)).collect();
    found
}

/// 뜻으로 찾기(ErgoDesigner `embed.rs`, R0740)가 읽는 문서 하나 — 찾기와 같은 캐시의 '찾을 글'이다.
#[derive(Clone)]
pub struct TextDoc {
    /// 패드 폴더 기준 경로(`/` 구분) — 찾기 결과의 `path` 와 같다
    pub path: String,
    /// 바뀜 표지 — 파일 서명(수정 시각·크기·바뀐 표지)을 줄인 값. 같으면 글도 같다
    pub stamp: u64,
    /// 파일 수정 시각(유닉스 초)
    pub when: i64,
    doc: Arc<Doc>,
}

impl TextDoc {
    pub fn title(&self) -> &str {
        &self.doc.title
    }
    /// 영역 단위 글: (영역 id, 글). 구역 이름은 그 구역 첫 영역에 붙는다
    pub fn units(&self) -> impl Iterator<Item = (Option<&str>, &str)> {
        self.doc.units.iter().map(|u| (u.region.as_deref(), u.text.as_str()))
    }
}

#[derive(Clone, Default)]
pub struct Texts {
    pub docs: Vec<TextDoc>,
    /// 폴더에서 본 `.odboard` 수와 그 가운데 글이 만들어진 수(찾기의 `Found` 와 같은 뜻)
    pub files: usize,
    pub indexed: usize,
}

fn stamp_of(sig: &Sig) -> u64 {
    // FNV-1a 로 세 칸을 한 값으로
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in [sig.0, sig.1 as u128, sig.2] {
        for b in v.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// `root` 폴더의 판(`.odboard`) 글을 모두 꺼낸다(찾기와 같은 캐시·같은 시간 규칙 — `budget` 안에서 만들고 넘으면 만든 데까지, 한 번에 최소 [`MIN_FILES_PER_SEARCH`] 개는 더 만든다).
pub fn texts(root: &Path, budget: Duration) -> Texts {
    let deadline = Instant::now() + budget;
    let hard = deadline + GRACE;
    let entries = walk(root);
    let docs = load(root, &entries, deadline, hard);
    let mut out = Texts { files: entries.len(), indexed: docs.len(), docs: Vec::with_capacity(docs.len()) };
    for e in &entries {
        let (Some(doc), Ok(rel)) = (docs.get(&e.path), e.path.strip_prefix(root)) else { continue };
        let path = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        out.docs.push(TextDoc { path, stamp: stamp_of(&e.sig), when: (e.sig.0 / 1_000_000_000) as i64, doc: doc.clone() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_core::{Document, Region, RegionBody, Section};

    /// 캐시가 프로세스 하나에 하나라 찾기를 부르는 시험은 한 번에 하나씩만 돈다(다른 폴더를 찾으면 옛 폴더 캐시를 비우므로 섞이면 색인 수를 세는 시험이 흔들린다)
    static SERIAL: Mutex<()> = Mutex::new(());
    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn doc(title: &str, sections: Vec<Section>) -> Document {
        let mut d = Document::default();
        d.meta.title = title.into();
        d.sections = sections;
        d
    }

    fn math(id: &str, src: &str) -> Region {
        Region { id: id.into(), body: RegionBody::Math { source: src.into() }, ..Region::default() }
    }

    fn prose(id: &str, text: &str) -> Region {
        let json = serde_json::json!({"type": "doc", "content": [{"type": "paragraph", "content": [{"type": "text", "text": text}]}]});
        Region { id: id.into(), body: RegionBody::Text(json.to_string()), ..Region::default() }
    }

    fn sec(name: &str, regions: Vec<Region>) -> Section {
        Section { id: format!("s-{name}"), name: Some(name.into()), regions, ..Section::default() }
    }

    fn put(dir: &Path, rel: &str, d: &Document) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        pad_file::write(&p, d).unwrap();
    }

    const BUDGET: Duration = Duration::from_secs(10);

    #[test]
    fn finds_math_text_section_and_file_names_and_gives_region_ids() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "축/축지름.odboard", &doc("축 지름 계산", vec![sec("굽힘", vec![math("r1", "d = 42.3 mm"), prose("r2", "허용 응력은 안전율 1.5 로 나눈다")])]));
        put(t.path(), "베어링.odboard", &doc("", vec![sec("수명", vec![math("r9", "L10 = (C / P)^3")])]));
        let f = search(t.path(), "안전율", 20, BUDGET);
        assert_eq!((f.hits.len(), f.hits[0].path.as_str(), f.hits[0].region.as_deref()), (1, "축/축지름.odboard", Some("r2")), "{f:?}");
        assert!(f.hits[0].snippet.contains("안전율") && f.hits[0].title == "축 지름 계산");
        let f = search(t.path(), "42.3", 20, BUDGET);
        assert_eq!(f.hits[0].region.as_deref(), Some("r1"), "수식 원문");
        let f = search(t.path(), "굽힘", 20, BUDGET);
        assert_eq!(f.hits[0].region.as_deref(), Some("r1"), "구역 이름 = 그 구역 첫 영역");
        let f = search(t.path(), "베어링", 20, BUDGET);
        assert_eq!((f.hits.len(), f.hits[0].region.clone()), (1, None), "파일 이름만 맞으면 문서로: {f:?}");
        assert!(f.complete() && f.files == 2);
        assert!(search(t.path(), "없는낱말", 20, BUDGET).hits.is_empty());
        assert!(search(t.path(), "   ", 20, BUDGET).hits.is_empty());
    }

    /// 뜻으로 찾기(R0740)가 읽는 글: 찾기와 같은 캐시·같은 영역 글, 바뀌면 stamp 가 달라진다
    #[test]
    fn texts_give_region_units_and_a_stamp_that_changes_with_the_file() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "축/축지름.odboard", &doc("축 지름 계산", vec![sec("굽힘", vec![math("r1", "d = 42.3 mm"), prose("r2", "허용 응력은 안전율 1.5 로 나눈다")])]));
        put(t.path(), "베어링.odboard", &doc("", vec![]));
        let a = texts(t.path(), BUDGET);
        assert_eq!((a.files, a.indexed, a.docs.len()), (2, 2, 2));
        let d = a.docs.iter().find(|d| d.path == "축/축지름.odboard").unwrap();
        assert_eq!(d.title(), "축 지름 계산");
        let units: Vec<(Option<&str>, &str)> = d.units().collect();
        assert!(units.contains(&(Some("r1"), "d = 42.3 mm")) && units.iter().any(|(r, t)| *r == Some("r2") && t.contains("안전율")), "{units:?}");
        assert!(units.iter().any(|(r, t)| *r == Some("r1") && *t == "굽힘"), "구역 이름은 첫 영역에: {units:?}");
        // 그대로면 같은 stamp, 파일을 바꾸면 달라진다(찾기와 같은 서명)
        let again = texts(t.path(), BUDGET);
        assert_eq!(again.docs.iter().find(|x| x.path == d.path).unwrap().stamp, d.stamp);
        std::thread::sleep(Duration::from_millis(20));
        put(t.path(), "축/축지름.odboard", &doc("축 지름 계산", vec![sec("굽힘", vec![prose("r2", "새 글")])]));
        let changed = texts(t.path(), BUDGET);
        assert_ne!(changed.docs.iter().find(|x| x.path == d.path).unwrap().stamp, d.stamp);
        // 예산 0 이어도 최소 파일 수는 만든다 · 폴더 밖 경로는 없다
        assert!(texts(t.path(), Duration::ZERO).indexed >= 2);
        assert!(changed.docs.iter().all(|x| !x.path.starts_with('/') && !x.path.contains("..")));
    }

    #[test]
    fn every_term_is_needed_and_a_file_name_can_supply_one() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "축.odboard", &doc("축", vec![sec("", vec![math("a", "d = 1"), prose("b", "베어링 수명")])]));
        assert_eq!(search(t.path(), "축 베어링", 20, BUDGET).hits.len(), 1, "축 은 파일 이름, 베어링 은 글");
        assert!(search(t.path(), "축 없는낱말", 20, BUDGET).hits.is_empty());
    }

    #[test]
    fn changed_files_are_read_again_and_removed_files_leave() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "a.odboard", &doc("a", vec![sec("", vec![math("r1", "x = 1")])]));
        assert!(search(t.path(), "첫째값", 20, BUDGET).hits.is_empty());
        put(t.path(), "a.odboard", &doc("a", vec![sec("", vec![math("r1", "첫째값 = 1"), prose("r2", "다른 글 더 길게 써서 크기도 달라지게 한다")])]));
        assert_eq!(search(t.path(), "첫째값", 20, BUDGET).hits.len(), 1, "크기·시각이 달라 다시 읽는다");
        fs::remove_file(t.path().join("a.odboard")).unwrap();
        let f = search(t.path(), "첫째값", 20, BUDGET);
        assert!(f.hits.is_empty() && f.files == 0);
    }

    #[test]
    fn hidden_folders_symlinks_and_other_extensions_are_skipped() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        let d = doc("d", vec![sec("", vec![math("r1", "표적 = 1")])]);
        put(t.path(), ".trash/지운.odboard", &d);
        put(t.path(), "보임/ok.odboard", &d);
        fs::write(t.path().join("메모.txt"), "표적").unwrap();
        let outside = tempfile::tempdir().unwrap();
        put(outside.path(), "밖.odboard", &d);
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), t.path().join("바깥링크")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path().join("밖.odboard"), t.path().join("밖링크.odboard")).unwrap();
        let f = search(t.path(), "표적", 20, BUDGET);
        let paths: Vec<&str> = f.hits.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(paths, vec!["보임/ok.odboard"], "{f:?}");
        assert_eq!(f.files, 1);
    }

    /// 프로젝트 보드(`.odboard`)도 훑는다 — 판 파일은 계산서와 같은 문서 형식이라 같은 색인이 읽는다(카드 글 색인은 다음 단계)
    #[test]
    fn project_boards_are_scanned_like_documents() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        let d = doc("판", vec![sec("", vec![math("r1", "표적 = 1")])]);
        put(t.path(), "프로젝트/판.odboard", &d);
        put(t.path(), "프로젝트/판.odboard.journal", &d);
        let f = search(t.path(), "표적", 20, BUDGET);
        let paths: Vec<&str> = f.hits.iter().map(|h| h.path.as_str()).collect();
        assert_eq!(paths, vec!["프로젝트/판.odboard"], "{f:?}");
        assert_eq!(f.files, 1, "저널은 문서가 아니다");
    }

    #[test]
    fn a_broken_file_is_found_by_name_only_and_the_budget_stops_building_without_losing_results() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join("깨진계산서.odboard"), "{ 이건 JSON 이 아니다").unwrap();
        put(t.path(), "정상.odboard", &doc("정상", vec![sec("", vec![math("r1", "표적 = 1")])]));
        assert_eq!(search(t.path(), "깨진계산서", 20, BUDGET).hits.len(), 1, "이름은 찾는다");
        assert_eq!(search(t.path(), "표적", 20, BUDGET).hits.len(), 1);
        // 시간 0: 훑기가 예산을 다 먹어도 찾기 한 번에 최소 MIN_FILES_PER_SEARCH 개는 만든다 — 나머지는 비워 두고 complete=false, 다음 찾기가 이어서 만든다
        let t2 = tempfile::tempdir().unwrap();
        for i in 0..(MIN_FILES_PER_SEARCH + 10) {
            put(t2.path(), &format!("새{i:02}.odboard"), &doc("새", vec![sec("", vec![math("r1", "표적 = 1")])]));
        }
        let f = search(t2.path(), "표적", 100, Duration::ZERO);
        assert!(!f.complete() && f.indexed == MIN_FILES_PER_SEARCH && f.hits.len() == MIN_FILES_PER_SEARCH, "{} {}", f.indexed, f.hits.len());
        let f = search(t2.path(), "표적", 100, BUDGET);
        assert!(f.complete() && f.hits.len() == MIN_FILES_PER_SEARCH + 10, "다음 찾기가 이어서 만든다");
    }

    #[test]
    fn one_file_gives_at_most_three_regions_and_the_limit_applies() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        let regions = (0..10).map(|i| math(&format!("r{i}"), &format!("공통어 = {i}"))).collect();
        put(t.path(), "많음.odboard", &doc("많음", vec![sec("", regions)]));
        put(t.path(), "다른.odboard", &doc("다른", vec![sec("", vec![math("z", "공통어 = 9")])]));
        let f = search(t.path(), "공통어", 20, BUDGET);
        assert_eq!(f.hits.iter().filter(|h| h.path == "많음.odboard").count(), PER_FILE);
        assert_eq!(search(t.path(), "공통어", 2, BUDGET).hits.len(), 2);
    }

    /// 합성 계산서 1,000개로 찾기 속도를 잰다(`cargo test --release -p ergo-pad-plugin search::tests::bench -- --ignored --nocapture`).
    /// 한 계산서 = 구역 3·수식 영역 30·글 영역 10 쯤(문서 크기 약 10 KB). 처음(캐시 만들기)과 그 뒤(stat 만)를 따로 잰다.
    #[test]
    #[ignore]
    fn bench_one_thousand_documents() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        for i in 0..1000 {
            let mut secs = vec![];
            for s in 0..3 {
                let mut rs = vec![];
                for r in 0..10 {
                    rs.push(math(&format!("m{s}{r}"), &format!("F_{i}_{s}_{r} = ({r} + 3) * {i} N / (A_{s} * 2.5) + sqrt(d_{r}^2 + 7) kN")));
                }
                rs.push(prose(&format!("t{s}"), &format!("{i}번 계산서 {s}구역: 허용 응력은 안전율로 나누고 베어링 수명 L10 을 확인한다. 기준 문헌과 식 번호를 적는다.")));
                secs.push(sec(&format!("구역{s}"), rs));
            }
            put(t.path(), &format!("프로젝트{:02}/계산서{i:04}.odboard", i % 20), &doc(&format!("계산서 {i}"), secs));
        }
        let bytes: u64 = walk(t.path()).iter().map(|e| e.sig.1).sum();
        let cold = Instant::now();
        let f = search(t.path(), "안전율", 50, Duration::from_secs(120));
        let cold_ms = cold.elapsed().as_secs_f64() * 1000.0;
        assert!(f.complete() && !f.hits.is_empty(), "{} {}", f.files, f.indexed);
        let mut ms = vec![];
        let queries = ["안전율", "베어링 수명", "F_500", "sqrt", "계산서 77", "없는낱말", "구역1 허용", "L10", "N / (A", "kN"];
        for round in 0..30 {
            for q in queries {
                let s = Instant::now();
                let f = search(t.path(), q, 50, Duration::from_secs(5));
                ms.push(s.elapsed().as_secs_f64() * 1000.0);
                assert!(f.complete(), "round {round} {q}");
            }
        }
        ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let pct = |p: f64| ms[((ms.len() as f64 * p).ceil() as usize).clamp(1, ms.len()) - 1];
        // 윈도 쪽 바뀐 표지(앞·뒤 4 KiB 해시)의 비용 — 1,000 파일을 한 번 훑는 시간(결함 찾기 1회차 10)
        let hs = Instant::now();
        let n = walk(t.path()).iter().map(|e| sample_hash(&e.path, e.sig.1)).filter(|h| *h != 0).count();
        println!("PAD_SAMPLE_HASH files={n} total_ms={:.1}", hs.elapsed().as_secs_f64() * 1000.0);
        println!("PAD_SEARCH_BENCH docs=1000 bytes={bytes} files={} cold_build_ms={cold_ms:.0} warm_n={} p50_ms={:.1} p95_ms={:.1} max_ms={:.1}", f.files, ms.len(), pct(0.5), pct(0.95), ms[ms.len() - 1]);
    }

    /// 거대한 제목은 만들 때 자르고 캐시도 잘린 것만 쥔다(결함 찾기 1회차 4)
    #[test]
    fn a_giant_title_is_clipped_in_hits_and_in_the_cache() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        let giant = format!("거대제목낱말 {}", "가".repeat(2_000_000));
        put(t.path(), "큼.odboard", &doc(&giant, vec![sec(&"나".repeat(500_000), vec![math("r1", "표적 = 1")])]));
        let f = search(t.path(), "표적", 20, BUDGET);
        assert_eq!(f.hits.len(), 1);
        assert!(f.hits[0].title.chars().count() <= MAX_TITLE_CHARS + 1, "{}", f.hits[0].title.chars().count());
        let g = CACHE.lock().unwrap();
        let (_, d) = g.as_ref().unwrap().get(&t.path().join("큼.odboard")).unwrap();
        assert!(d.title.chars().count() <= MAX_TITLE_CHARS + 1 && d.name_low.chars().count() < 2 * MAX_TITLE_CHARS + 100, "{} {}", d.title.chars().count(), d.name_low.chars().count());
        assert!(d.units.iter().all(|u| u.text.chars().count() <= UNIT_CHARS + 1), "구역 이름도 자른다");
        drop(g);
        assert_eq!(search(t.path(), "거대제목낱말", 20, BUDGET).hits.len(), 1, "자른 앞부분 안의 낱말은 찾는다");
    }

    /// 폴더를 바꾸면 옛 폴더의 캐시는 비운다(결함 찾기 1회차 6)
    #[test]
    fn switching_folders_drops_the_old_folders_cache() {
        let _g = serial();
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        put(a.path(), "a.odboard", &doc("a", vec![sec("", vec![math("r1", "표적 = 1")])]));
        put(b.path(), "b.odboard", &doc("b", vec![sec("", vec![math("r1", "표적 = 1")])]));
        search(a.path(), "표적", 20, BUDGET);
        assert!(CACHE.lock().unwrap().as_ref().unwrap().keys().any(|p| p.starts_with(a.path())));
        search(b.path(), "표적", 20, BUDGET);
        assert!(!CACHE.lock().unwrap().as_ref().unwrap().keys().any(|p| p.starts_with(a.path())), "옛 폴더 캐시가 남았다");
    }

    /// 폴더를 훑는 것만으로 예산이 다 가도 찾기마다 조금씩은 색인이 는다 — 여러 번 찾으면 끝까지 간다(결함 찾기 1회차 7)
    #[test]
    fn a_budget_eaten_by_the_walk_still_makes_progress_each_search() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        for i in 0..90 {
            put(t.path(), &format!("d{i:03}.odboard"), &doc(&format!("문서{i}"), vec![sec("", vec![math("r1", &format!("표적 = {i}"))])]));
        }
        let mut seen = vec![];
        for _ in 0..20 {
            let f = search(t.path(), "표적", 5, Duration::ZERO);
            seen.push(f.indexed);
            if f.complete() {
                break;
            }
        }
        assert!(seen[0] >= MIN_FILES_PER_SEARCH.min(90), "첫 찾기부터 조금은 만든다: {seen:?}");
        assert!(*seen.last().unwrap() == 90 && seen.windows(2).all(|w| w[1] >= w[0]), "여러 번 찾으면 끝까지 만든다: {seen:?}");
        assert!(seen.len() >= 2, "예산 0 이면 한 번에 다 만들지는 않는다: {seen:?}");
    }

    /// 폴더 이름의 낱말 + 본문의 낱말을 섞어 써도 맞는다(결함 찾기 1회차 8)
    #[test]
    fn a_folder_name_term_and_a_body_term_can_be_mixed() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "프로젝트에이/계산서.odboard", &doc("계산서", vec![sec("", vec![prose("r1", "허용 안전율 1.5")])]));
        put(t.path(), "프로젝트비/다른.odboard", &doc("다른", vec![sec("", vec![prose("r1", "허용 안전율 2.0")])]));
        let f = search(t.path(), "프로젝트에이 안전율", 20, BUDGET);
        assert_eq!((f.hits.len(), f.hits[0].path.as_str(), f.hits[0].region.as_deref()), (1, "프로젝트에이/계산서.odboard", Some("r1")), "{f:?}");
    }

    /// 소문자로 길이가 달라지는 글자('İ')가 앞에 있어도 발췌가 안 빈다(결함 찾기 1회차 9)
    #[test]
    fn a_char_whose_lowercase_is_longer_does_not_break_the_snippet() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "i.odboard", &doc("i", vec![sec("", vec![prose("r1", &format!("{} 앞쪽 글자들 뒤에 표적낱말 이 있다", "İ".repeat(80)))])]));
        let f = search(t.path(), "표적낱말", 20, BUDGET);
        assert_eq!(f.hits.len(), 1);
        assert!(f.hits[0].snippet.contains("표적낱말"), "발췌가 비었다: {:?}", f.hits[0].snippet);
        assert_eq!(search(t.path(), "İİİ", 20, BUDGET).hits.len(), 1, "대문자 İ 로도 찾는다");
    }

    /// 크기가 같고 수정 시각이 옛값으로 되돌려진 파일도 새 내용으로 찾는다(결함 찾기 1회차 10)
    #[cfg(unix)]
    #[test]
    fn same_size_and_restored_mtime_is_still_read_again() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.odboard");
        pad_file::write(&p, &doc("a", vec![sec("", vec![math("r1", "표적 = 낱말AA")])])).unwrap();
        let before = fs::metadata(&p).unwrap();
        assert_eq!(search(t.path(), "낱말AA", 20, BUDGET).hits.len(), 1);
        pad_file::write(&p, &doc("a", vec![sec("", vec![math("r1", "표적 = 낱말BB")])])).unwrap();
        let f = fs::File::options().write(true).open(&p).unwrap();
        f.set_modified(before.modified().unwrap()).unwrap(); // 같은 크기, 되돌린 시각
        drop(f);
        assert_eq!(fs::metadata(&p).unwrap().len(), before.len());
        assert_eq!(search(t.path(), "낱말BB", 20, BUDGET).hits.len(), 1, "묵은 결과가 남았다");
        assert!(search(t.path(), "낱말AA", 20, BUDGET).hits.is_empty());
    }

    /// 윈도처럼 바뀐 시각(ctime)을 못 얻는 곳의 표지: 앞·뒤 조각의 해시가 내용에 따라 달라진다
    #[test]
    fn sample_hash_follows_head_and_tail_bytes() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("f");
        let mut data = vec![7u8; 30_000];
        fs::write(&p, &data).unwrap();
        let h0 = sample_hash(&p, 30_000);
        assert_eq!(h0, sample_hash(&p, 30_000));
        data[10] = 8;
        fs::write(&p, &data).unwrap();
        let h1 = sample_hash(&p, 30_000);
        data[29_990] = 9;
        fs::write(&p, &data).unwrap();
        let h2 = sample_hash(&p, 30_000);
        assert!(h0 != h1 && h1 != h2 && h0 != h2);
    }
    /// 판 5단계(보드 설계서 15.4): 카드 제목이 그 카드의 첫 영역으로 찾아지고, 옛 `.odpad` 는 색인에서 빠진다.
    #[test]
    fn card_titles_are_found_at_the_first_region_and_old_odpad_files_are_not_indexed() {
        let _g = serial();
        let t = tempfile::tempdir().unwrap();
        let mut d = doc("", vec![sec("", vec![math("r1", "x = 1"), prose("r2", "본문")])]);
        d.board = r#"{"v":1,"nodes":[{"id":"c1","type":"card","kind":"calc","x":0,"y":0,"width":300,"height":180,"title":"이송 유닛 검토","regions":["r1","r2"]},{"id":"c2","type":"card","kind":"memo","x":0,"y":300,"width":260,"height":160,"regions":["r2"]}],"edges":[],"imported":[]}"#.into();
        put(t.path(), "판.odboard", &d);
        put(t.path(), "옛.odpad", &doc("옛 계산서", vec![sec("", vec![prose("r1", "이송 유닛 검토")])]));
        let f = search(t.path(), "이송 유닛", 20, BUDGET);
        assert_eq!((f.hits.len(), f.hits[0].path.as_str(), f.hits[0].region.as_deref()), (1, "판.odboard", Some("r1")), "{f:?}");
        assert_eq!(f.files, 1, "옛 .odpad 는 파일 수에도 안 든다");
    }
}
