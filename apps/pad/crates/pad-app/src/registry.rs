//! include 영역(P2-X12b): 다른 `.odpad` 의 정의(defs)나 값(values)을 끌어온다 — 읽는 쪽 보안이 이 파일의 일이다.
//! 경계(바깥 파일을 여는 곳은 여기 하나): ① 영역 경로는 `pad_core::regions::include::check_path` 글자 검사, ② 문서 폴더에 붙인 경로를 **한 번만 열고**
//! 그 핸들의 최종 경로(링크·정션·8.3·대소문자 정규화, `GetFinalPathNameByHandleW`)가 문서 폴더·최상위 문서 폴더 접두 아래 `.odpad` 일반 파일인지 핸들로 확인,
//! ③ 크기·읽기도 같은 핸들로(경로를 다시 열지 않는다), ④ 포함 문서는 코드 없이 계산(셀렉터·프로그램·해석 영역은 돌리지 않는다).
//! 보장의 범위: 읽은 내용은 '② 때 그 경로 아래에 있던 바로 그 파일 객체'의 것이다 — 검증 뒤 경로를 바꿔치기해도 읽은 것은 바뀌지 않고, 열 때 바깥으로 풀렸으면 핸들 경로가 바깥이라 거절된다.
//! shortcut: 핸들 최종 경로는 Windows 만 얻는다(다른 OS 는 열기 전 경로를 `canonicalize` 로 풀어 비교 — 경합 보장 없음, 이 앱은 Windows 전용 배포라 그대로 둔다).
//! 순환: 지금 읽는 중인 문서들의 열쇠(실제 경로 소문자 또는 파일 식별자) 목록(`Walk.chain`)에 다시 들어오면 오류 — 자기 자신·A→B→A·대소문자만 다른 같은 파일·하드 링크 별칭 모두 같은 파일이다. 마름모(A→B,C→D)는 순환이 아니다.
//! 신뢰: 명령은 `kind_doc("include")` 를 거치므로(include 는 `trust::code_kind`) 신뢰하지 않은 문서는 아무것도 읽지 못한다.
//! 노드 편집기 문서 노드(`pad:doc`, W8-4 P5-NF4)도 이 파일의 읽기 길(`Walk`·`open_checked`)을 그대로 쓴다 — `ProjectDocs`(아래). 그래프(`.mdproj`)를 사슬의 뿌리 열쇠로 두므로
//! 문서 사이 include 순환·같은 파일 별칭은 include 영역과 같은 규칙으로 노드 하나의 오류가 된다. 지금 문서(`.odpad`)에서 그래프(`.mdproj`)를 부르는 길은 없어(include 는 .odpad 만) 그래프↔문서 순환은 만들어질 수 없다 — 생기면(문서→프로젝트 참조) 같은 사슬이 막는다.
//! 오류는 응답의 `status: "error"` 로 돌려 그 영역만 오류로 보이게 한다 — 문서는 그대로 열려 있다.
//! 잠금: 읽기·values 계산은 `IncludeJob`/`IncludeOpen` 이 `Docs` 를 빌리지 않고 돈다(`include_begin`·`include_end` 만 잠금 안). `kind_call`/`include_open` 은 세 단계를 이어 부르므로 잠금을 쥔 채다 —
//! pad-plugin 이 begin(잠금) → run(잠금 밖) → end(잠금) 로 부르도록 잇는 일은 통합 때(공유 파일).
use crate::{AppEnv, Docs, Shown, held::Held, lex_key, not_open, on_pool, simplified, watch::Target};
use pad_core::{
    Document, Engine, Environment, NameReferences, RawSpec, Region, RegionBody, Section, SectionKind, Validity, Value,
    nodeflow::{DocHost, DocPins},
    regions::include as core,
    resolve_document,
};
use pad_parse::{Name, Rhs, Source, Stmt, Target as DefTarget};
use pad_units::{Axis, Meta, UnitTable};
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

/// 포함 문서 한 개 크기 상한 `[AI 제안]`.
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// 중첩 깊이·한 번에 읽는 문서 수 상한 `[AI 제안]` — 마름모 겹침이 지수로 불어나지 않게.
/// 깊이 8 은 최상위 문서를 포함해 문서 8개가 겹친 사슬이다(`Walk.chain` 이 최상위부터 시작) — 포함 간선으로는 7단계까지 된다 `[AI 제안]`, 시험이 7 ok·8·9 오류로 고정한다.
const MAX_DEPTH: usize = 8;
const MAX_DOCS: usize = 64;

pub(crate) fn canon(p: &Path) -> Result<PathBuf, String> {
    fs::canonicalize(p).map(simplified).map_err(|e| format!("{}: {e}", p.display()))
}

pub(crate) fn below(path: &Path, base: &Path) -> bool {
    path != base && path.starts_with(base)
}

/// 열어 둔 파일 하나: 핸들, 그 핸들이 가리키는 실제 경로, 파일 식별자.
pub(crate) struct Opened {
    file: File,
    pub(crate) real: PathBuf,
    id: Option<String>,
}

/// 같은 파일 판정 열쇠: 실제 경로(소문자)가 같거나 파일 식별자가 같으면 같은 파일(하드 링크 별칭도).
struct Key {
    path: String,
    id: Option<String>,
}

impl Key {
    fn new(real: &Path, id: Option<String>) -> Self {
        Key { path: lex_key(real).to_lowercase(), id }
    }

    fn same(&self, other: &Key) -> bool {
        self.path == other.path || self.id.as_ref().is_some_and(|id| other.id.as_ref() == Some(id))
    }
}

/// `rel`(영역 경로, 글자 검사를 먼저 한다)을 `base` 폴더 기준으로 **한 번만 연** 핸들. 결과는 `base` 와 `root`(최상위 문서 폴더) 둘 다의 아래 `.odpad` 일반 파일이어야 한다.
fn open_checked(base: &Path, root: &Path, rel: &str) -> Result<Opened, String> {
    open_as(base, root, rel, &["odpad"], "include")
}

/// [`open_checked`] 의 검사를 확장자 목록만 바꿔 다시 쓴다 — 파일 읽기 함수(W7-6)와 csv 를 표로 열기가 같은 경로 규칙을 거친다. `what` 은 오류 글 머리말.
pub(crate) fn open_as(base: &Path, root: &Path, rel: &str, exts: &[&str], what: &str) -> Result<Opened, String> {
    core::check_rel(rel, exts, what)?;
    let base = canon(base)?;
    let path = base.join(rel);
    let file = File::open(&path).map_err(|e| format!("{what} 파일을 찾을 수 없습니다: {}: {e}", path.display()))?;
    vet_as(file, &path, &base, root, rel, exts, what)
}

/// 이미 연 핸들을 검증한다 — 핸들의 최종 경로·종류·크기를 핸들로 본다(`path` 는 최종 경로를 못 얻는 OS 의 대비용).
fn vet_as(file: File, path: &Path, base: &Path, root: &Path, rel: &str, exts: &[&str], what: &str) -> Result<Opened, String> {
    let real = Held::final_path_of(&file).map(simplified).or_else(|_| canon(path))?;
    if !below(&real, base) || !below(&real, root) {
        return Err(format!("{what} 경로 '{rel}' 가 문서 폴더 밖을 가리킵니다"));
    }
    let meta = file.metadata().map_err(|e| format!("{}: {e}", real.display()))?;
    if !meta.is_file() || !real.extension().is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x))) {
        return Err(format!("{what} 경로 '{rel}' 는 .{} 파일이 아닙니다", exts.join("/.")));
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("{}: 파일이 너무 큽니다", real.display()));
    }
    Ok(Opened { id: Held::id_of(&file), file, real })
}

/// 검증한 핸들에서 바이트를 읽는다(상한은 `read_text` 와 같다).
pub(crate) fn read_bytes(o: &Opened) -> Result<Vec<u8>, String> {
    read_bytes_upto(o, MAX_BYTES)
}

/// [`read_bytes`] 의 상한을 `cap` 으로 — 핸들의 지금 크기가 `cap` 을 넘으면 읽기 전에 거절하고, 읽는 동안 커져도 `cap` + 1 바이트에서 끊는다(`.wasm` 의 1 MiB 상한).
pub(crate) fn read_bytes_upto(o: &Opened, cap: u64) -> Result<Vec<u8>, String> {
    if o.file.metadata().is_ok_and(|m| m.len() > cap) {
        return Err(format!("{}: 파일이 너무 큽니다", o.real.display()));
    }
    let mut bytes = Vec::new();
    (&o.file).take(cap + 1).read_to_end(&mut bytes).map_err(|e| format!("{}: {e}", o.real.display()))?;
    if bytes.len() as u64 > cap {
        return Err(format!("{}: 파일이 너무 큽니다", o.real.display()));
    }
    Ok(bytes)
}

/// 검증한 핸들에서 글을 읽는다(크기는 열 때 이미 거절했고, 읽는 동안 커지는 것도 상한 + 1 바이트에서 끊는다).
fn read_text(o: &Opened) -> Result<String, String> {
    crate::hook("include_read", &o.real);
    let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", o.real.display());
    let mut text = String::new();
    (&o.file).take(MAX_BYTES + 1).read_to_string(&mut text).map_err(|e| fail(&e))?;
    if text.len() as u64 > MAX_BYTES {
        return Err(fail(&"파일이 너무 큽니다"));
    }
    Ok(text)
}

/// 계산하는 구역인가 — 본래 엔진(`pad-core resolve.rs`)과 같은 규칙: 상위 구역이 계산 중이고, 이 구역이 계산을 끄지 않았고, 지원하는 종류.
fn calculates(parent_on: bool, s: &Section) -> bool {
    parent_on && !s.area.calc_off && matches!(s.kind, SectionKind::Flow | SectionKind::Canvas | SectionKind::Sequential | SectionKind::HiddenIf(_))
}

/// 문서 순서(구역 영역 → 자손 구역)의 정의 글. 계산하지 않는 구역·영역은 건너뛴다.
fn lines_of(sections: &[Section], parent_on: bool, out: &mut Vec<String>) {
    for s in sections.iter().filter(|s| calculates(parent_on, s)) {
        for r in s.regions.iter().filter(|r| r.calc_on) {
            if let RegionBody::Math { source } = &r.body
                && !source.trim().is_empty()
            {
                out.push(source.clone());
            }
        }
        lines_of(&s.children, true, out);
    }
}

struct Walk {
    root: PathBuf,
    chain: Vec<Key>,
    docs: usize,
    /// 첫 번째로 읽은 원본(영역 경로의 파일) 글의 sha256 — 외부 참조 지문(`xref.cache.hash`, W7-11).
    top_hash: Option<String>,
}

impl Walk {
    /// 열어 둔 문서를 읽고 그 안의 include 를 제자리에서 수식 영역으로 풀어 돌려준다. 읽는 중 목록에 다시 들어오면 순환 오류.
    fn read(&mut self, o: Opened) -> Result<Document, String> {
        let key = Key::new(&o.real, o.id.clone());
        let name = o.real.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if self.chain.iter().any(|k| k.same(&key)) {
            return Err(format!("include 순환: '{name}' 이(가) 이미 포함되는 중입니다"));
        }
        self.docs += 1;
        if self.chain.len() >= MAX_DEPTH || self.docs > MAX_DOCS {
            return Err(format!("include 가 너무 깊거나 많습니다(깊이 {MAX_DEPTH}, 문서 {MAX_DOCS} 까지)"));
        }
        let text = read_text(&o)?;
        if self.chain.len() == 1 {
            self.top_hash = Some(pad_file::assets::id_of(text.as_bytes()));
        }
        let mut doc = pad_file::from_str(&text).map(|(doc, _)| doc).map_err(|e| format!("{}: {e}", o.real.display()))?;
        self.chain.push(key);
        let expanded = self.expand(&mut doc.sections, o.real.parent().unwrap_or(&o.real), true);
        self.chain.pop();
        expanded.map(|()| doc)
    }

    /// 계산하는 구역의 include 영역을 그 정의 글 수식 영역들로 바꾼다(같은 구역·같은 자리 — 구역 깊이가 값 범위를 정하므로 모양을 지킨다).
    fn expand(&mut self, sections: &mut [Section], dir: &Path, parent_on: bool) -> Result<(), String> {
        for s in sections.iter_mut().filter(|s| calculates(parent_on, s)) {
            let mut out = Vec::with_capacity(s.regions.len());
            for r in std::mem::take(&mut s.regions) {
                if let RegionBody::Include(spec) = &r.body
                    && r.calc_on
                {
                    let lines = self.include_lines(spec, dir)?;
                    out.extend(lines.into_iter().enumerate().map(|(i, source)| Region { id: format!("{}#{i}", r.id), body: RegionBody::Math { source }, ..Region::default() }));
                } else {
                    out.push(r);
                }
            }
            s.regions = out;
            self.expand(&mut s.children, dir, true)?;
        }
        Ok(())
    }

    fn include_lines(&mut self, spec: &RawSpec, dir: &Path) -> Result<Vec<String>, String> {
        let inner = core::parse(spec)?;
        match inner.mode {
            core::Mode::Defs => {
                let opened = open_checked(dir, &self.root, &inner.path)?;
                let nested = self.read(opened).map_err(|e| format!("{}: {e}", inner.path))?;
                let mut lines = Vec::new();
                lines_of(&nested.sections, true, &mut lines);
                Ok(lines)
            }
            // 값 포함은 저장값만 쓴다(디스크를 다시 읽지 않으므로 순환이 생길 수 없다).
            core::Mode::Values => Ok(inner.cache.into_iter().flat_map(|c| c.values).map(|(n, v)| format!("{n} := {v}")).collect()),
        }
    }
}

/// 포함 문서의 값: 최상위·최상위 구역에서 정의한 이름(중첩 include 로 들어온 정의 포함) 중 저장값 글로 담을 수 있는 것, 못 담은 이름. 코드 없이 계산한다.
type Pairs = Vec<(String, String)>;

fn values_of(doc: Document, units: &UnitTable, cancel: &AtomicBool) -> Result<(Pairs, Vec<String>), String> {
    let mut engine = Engine::new(doc);
    let env = AppEnv(None, None, cancel, false);
    on_pool(|| {
        engine.recompute_all(&env, units);
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err("계산이 중지되었습니다".into());
    }
    let resolved = resolve_document(engine.document(), &engine.units(units)); // 문서 환율표를 얹은 표: `USD` 같은 화폐 이름이 읽는 이름으로 잡히지 않게
    // 화폐 값은 이 문서의 기준 화폐 이름을 달고 넘긴다 — 받는 문서가 자기 환율표로 환산한다(M3).
    let currency = engine.currency_symbol();
    let (mut values, mut skipped): (Pairs, Vec<String>) = (Vec::new(), Vec::new());
    for scope in resolved.scopes.iter().filter(|s| s.path.len() <= 1) {
        for def in &scope.definitions {
            let name = def.name.to_string();
            let text = resolved.regions.get(def.region).and_then(|r| engine.results().regions.get(&r.id)).and_then(|e| core::cache_text(&e.value, &currency));
            match text {
                Some(t) => match values.iter_mut().find(|(n, _)| *n == name) {
                    Some(slot) => slot.1 = t,
                    None => values.push((name, t)),
                },
                None if !skipped.contains(&name) => skipped.push(name),
                None => {}
            }
        }
    }
    Ok((values, skipped))
}

pub(crate) struct Loaded {
    pub lines: Vec<String>,
    pub values: Vec<(String, String)>,
    pub skipped: Vec<String>,
    pub hash: String,
}

/// `doc_path` 문서의 include `rel` 을 읽는다(디스크). `want_values` 면 값도 계산한다.
pub(crate) fn load(doc_path: &Path, rel: &str, want_values: bool, units: &UnitTable, cancel: &AtomicBool) -> Result<Loaded, String> {
    let me = canon(doc_path)?;
    let root = canon(me.parent().ok_or("문서 폴더를 알 수 없습니다")?)?;
    let first = open_checked(&root, &root, rel)?;
    let top = Key::new(&me, File::open(&me).ok().and_then(|f| Held::id_of(&f)));
    let mut walk = Walk { root, chain: vec![top], docs: 0, top_hash: None };
    let doc = walk.read(first)?;
    let mut lines = Vec::new();
    lines_of(&doc.sections, true, &mut lines);
    let (values, skipped) = if want_values { values_of(doc, units, cancel)? } else { (Vec::new(), Vec::new()) };
    Ok(Loaded { lines, values, skipped, hash: walk.top_hash.unwrap_or_default() })
}

/// 노드 편집기 문서 노드가 읽는 문서의 최상위 정의 하나: 이름·정의 영역 id·값(SI 수치와 차원 표지)·입력 핀이 될 수 있는가.
/// 입력 핀 = 덮어쓸 수 있는 정의 = 다른 이름을 읽지 않는 `이름 := 식` 한 문장(상수·매개변수; 다른 정의에서 계산되는 값을 덮으면 문서 속 관계가 깨진다) `[AI 제안]`.
struct TopDef {
    name: String,
    region: String,
    v: f64,
    meta: Meta,
    input: bool,
}

/// 문서 밖에서 받은 값을 이름으로 내어 주는 환경: 문서 정의가 없는 이름만 여기서 풀린다(`RegionEnv::lookup` 이 문서를 먼저 본다).
/// 입력 핀 덮어쓰기는 값을 글로 다시 쓰지 않고 이 길로 넣는다 — 글로 쓰면 문서가 단위 이름(`m := 2`)을 변수로 가릴 때 값·차원이 바뀐다.
struct GivenEnv<'a> {
    base: AppEnv<'a>,
    given: &'a [(String, Value)],
}

impl Environment for GivenEnv<'_> {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }

    fn selector(&self) -> Option<&dyn pad_core::SelectorEngine> {
        self.base.selector()
    }

    fn symbolic(&self) -> Option<&dyn pad_core::SymbolicEngine> {
        self.base.symbolic()
    }

    fn userfunc(&self) -> Option<&dyn pad_core::UserFuncEngine> {
        self.base.userfunc()
    }

    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }

    fn code_allowed(&self) -> bool {
        self.base.code_allowed()
    }

    fn lookup(&self, name: &Name) -> Option<Value> {
        let name = name.to_string();
        self.given.iter().find(|(k, _)| *k == name).map(|(_, v)| v.clone())
    }
}

/// 문서가 정의하거나 읽는 이름(`taken` = 파서가 정규화한 이름 — `pad_{in_0}` 도 `pad_in_0`; 시트 이름·include 로 들어온 정의 포함)과
/// 이미 고른 이름(`chosen`)에 안 겹치는 입력 이름 `[AI 제안]`(`pad_in_<n>`) — 문서 정의가 환경 값을 가리지 못하게.
fn free_key(taken: &BTreeMap<String, NameReferences>, chosen: &[(String, Value)]) -> String {
    (0..).map(|i| format!("pad_in_{i}")).find(|k| !taken.contains_key(k) && chosen.iter().all(|(c, _)| c != k)).unwrap_or_default()
}

/// 문서의 최상위·최상위 구역 정의 중 저장값 글로 담을 수 있는 스칼라 수량(`values_of` 와 같은 범위·같은 담기 규칙, 코드 없이 계산 — 프로그램·셀렉터·해석 영역은 돌리지 않는다).
/// 같은 이름을 다시 정의하면 뒤 정의가 앞을 대신한다(뒤 것이 담을 수 없는 값이면 이름이 빠진다).
fn top_defs(doc: Document, units: &UnitTable, cancel: &AtomicBool, given: &[(String, Value)]) -> Result<Vec<TopDef>, String> {
    let mut controls = Vec::new();
    each_control(&doc.sections, &mut controls);
    let mut engine = Engine::new(doc);
    let env = GivenEnv { base: AppEnv(None, None, cancel, false), given };
    on_pool(|| {
        engine.recompute_all(&env, units);
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err("계산이 중지되었습니다".into());
    }
    let resolved = resolve_document(engine.document(), &engine.units(units));
    let mut defs: Vec<TopDef> = Vec::new();
    for scope in resolved.scopes.iter().filter(|s| s.path.len() <= 1) {
        for def in &scope.definitions {
            let Some(region) = resolved.regions.get(def.region) else { continue };
            let name = def.name.to_string();
            defs.retain(|d| d.name != name);
            let Some(Value::Quantity { v, meta, .. }) = engine.results().regions.get(&region.id).map(|e| &e.value).filter(|v| core::cache_text(v, "$").is_some()) else { continue };
            // 컨트롤 값은 입력 핀으로 덮어쓰지 못한다(입력 교체는 수식 영역 본문만 바꾼다) — 출력으로만 읽힌다.
            let input = !controls.contains(&region.id)
                && matches!(&region.source, Some(Ok(Source::Statement(Stmt::Def { target: DefTarget::Name(_), rhs: Rhs::Expr(_), .. }))))
                && region.deps.uses.is_empty()
                && region.deps.calls.is_empty();
            defs.push(TopDef { name, region: region.id.clone(), v: *v, meta: meta.clone(), input });
        }
    }
    Ok(defs)
}

fn set_math_source(sections: &mut [Section], region: &str, source: &str) -> bool {
    sections.iter_mut().any(|s| {
        let hit = s.regions.iter_mut().find(|r| r.id == region).and_then(|r| match &mut r.body {
            RegionBody::Math { source: old } => Some(old),
            _ => None,
        });
        match hit {
            Some(old) => {
                *old = source.to_owned();
                true
            }
            None => set_math_source(&mut s.children, region, source),
        }
    })
}

/// 문서 노드가 읽은 문서 하나: include 를 푼 문서와 그 최상위 정의.
struct Iface {
    doc: Document,
    defs: Vec<TopDef>,
}

/// 노드 편집기 프로젝트의 문서 노드 호스트(`pad_core::nodeflow::DocHost`): 프로젝트 파일 폴더 아래 `.odpad` 만 읽는다(include 와 같은 검사·핸들·상한·순환 사슬).
/// 신뢰하지 않은 위치의 프로젝트는 문서를 읽지 않는다. 한 번의 프로젝트 계산 동안 같은 문서는 한 번만 읽는다(`cache`).
pub(crate) struct ProjectDocs {
    project: PathBuf,
    trusted: bool,
    units: UnitTable,
    pub(crate) cancel: Arc<AtomicBool>,
    cache: HashMap<String, Result<Iface, String>>,
}

const UNTRUSTED: &str = "신뢰하지 않은 위치의 프로젝트는 문서를 읽지 않습니다";

impl ProjectDocs {
    pub(crate) fn new(project: PathBuf, trusted: bool, units: UnitTable, cancel: Arc<AtomicBool>) -> Self {
        ProjectDocs { project, trusted, units, cancel, cache: HashMap::new() }
    }

    fn read(&self, rel: &str) -> Result<Iface, String> {
        if !self.trusted {
            return Err(UNTRUSTED.into());
        }
        let me = canon(&self.project)?;
        let root = canon(me.parent().ok_or("프로젝트 폴더를 알 수 없습니다")?)?;
        let first = open_checked(&root, &root, rel)?;
        let top = Key::new(&me, File::open(&me).ok().and_then(|f| Held::id_of(&f)));
        let doc = Walk { root, chain: vec![top], docs: 0, top_hash: None }.read(first)?;
        Ok(Iface { defs: top_defs(doc.clone(), &self.units, &self.cancel, &[])?, doc })
    }

    fn iface(&mut self, rel: &str) -> Result<&Iface, String> {
        if !self.cache.contains_key(rel) {
            let read = self.read(rel);
            self.cache.insert(rel.to_owned(), read);
        }
        self.cache.get(rel).ok_or("문서를 읽지 못했습니다")?.as_ref().map_err(Clone::clone)
    }
}

impl DocHost for ProjectDocs {
    fn pins(&mut self, path: &str) -> Result<DocPins, String> {
        let i = self.iface(path)?;
        let currency = Axis::Currency as usize;
        Ok(DocPins {
            ins: i.defs.iter().filter(|d| d.input).map(|d| d.name.clone()).collect(),
            outs: i.defs.iter().map(|d| d.name.clone()).collect(),
            base: pad_core::CalcOptions::parse(&i.doc.meta.calc_options).rates.map(|r| r.base().to_owned()),
            money: i.defs.iter().filter(|d| d.meta.dim.exponents()[currency].numer() != &0).map(|d| d.name.clone()).collect(),
        })
    }

    fn run(&mut self, path: &str, given: &[(String, f64)]) -> Result<Vec<(String, f64)>, String> {
        let (units, cancel) = (self.units.clone(), Arc::clone(&self.cancel));
        let i = self.iface(path)?;
        if given.is_empty() {
            return Ok(i.defs.iter().map(|d| (d.name.clone(), d.v)).collect());
        }
        let mut doc = i.doc.clone();
        let taken = resolve_document(&doc, &units).names;
        let mut values = Vec::new();
        for (name, v) in given {
            let def = i.defs.iter().find(|d| d.input && d.name == *name).ok_or_else(|| format!("문서에 덮어쓸 정의 '{name}' 이 없습니다"))?;
            // 원래 정의의 차원 표지를 지킨 채 값만 바꾼다 — 입력 수치는 그 이름의 SI 기본 단위 값이다. 값은 글로 쓰지 않고 환경으로 준다(`GivenEnv`).
            let value = Value::Quantity { v: *v, meta: def.meta.clone(), validity: Validity::default() };
            if core::cache_text(&value, "$").is_none() {
                return Err(format!("'{name}' 값 {v} 을 문서에 넣을 수 없습니다"));
            }
            let key = free_key(&taken, &values);
            if !set_math_source(&mut doc.sections, &def.region, &format!("{name} := {key}")) {
                return Err(format!("정의 '{name}' 의 영역을 찾지 못했습니다"));
            }
            values.push((key, value));
        }
        Ok(top_defs(doc, &units, &cancel, &values)?.into_iter().map(|d| (d.name, d.v)).collect())
    }
}

/// 새로고침 시각: UTC `YYYY-MM-DDTHH:MM:SSZ` `[AI 제안]`. 날짜 계산은 H. Hinnant 'civil_from_days'(공개 알고리즘).
pub(crate) fn utc_stamp(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let z = days as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

fn error(message: impl std::fmt::Display) -> Json {
    json!({ "status": "error", "message": message.to_string() })
}

fn spec_json(spec: &RawSpec) -> Json {
    spec.fields.iter().filter_map(|(k, v)| Some((k.clone(), serde_json::from_str::<Json>(v).ok()?))).collect::<serde_json::Map<_, _>>().into()
}

fn find_include(sections: &[Section], region: &str) -> Option<RawSpec> {
    sections.iter().find_map(|s| {
        s.regions.iter().find_map(|r| match &r.body {
            RegionBody::Include(spec) if r.id == region => Some(spec.clone()),
            _ => None,
        })
        .or_else(|| find_include(&s.children, region))
    })
}

fn each_include<'a>(sections: &'a [Section], out: &mut Vec<(&'a str, &'a RawSpec)>) {
    for s in sections {
        out.extend(s.regions.iter().filter_map(|r| match &r.body {
            RegionBody::Include(spec) => Some((r.id.as_str(), spec)),
            _ => None,
        }));
        each_include(&s.children, out);
    }
}

fn each_control(sections: &[Section], out: &mut Vec<String>) {
    for s in sections {
        out.extend(s.regions.iter().filter(|r| matches!(r.body, RegionBody::Control(_))).map(|r| r.id.clone()));
        each_control(&s.children, out);
    }
}

/// 감시할 include 하나(아직 경로를 풀지 않음): 문서 id·영역 id·문서 폴더·상대 경로.
pub struct XrefSource {
    doc: String,
    region: String,
    dir: PathBuf,
    rel: String,
}

impl XrefSource {
    /// 잠금 밖 단계: 읽기와 같은 검사(`open_checked`)로 실제 경로를 푼다. 못 풀면(없음·밖을 가리킴) 문서 폴더 + 상대 경로.
    pub fn target(self) -> Target {
        let real = canon(&self.dir).ok().and_then(|root| open_checked(&root, &root, &self.rel).ok().map(|o| o.real));
        Target { doc: self.doc, region: self.region, path: real.unwrap_or_else(|| self.dir.join(&self.rel)) }
    }
}

/// `include_begin` 이 잠금 안에서 꺼낸 읽기·새로고침 일감. `Docs` 를 빌리지 않으므로 잠금 밖에서 `run` 한다.
pub struct IncludeJob {
    id: String,
    region: String,
    refresh: bool,
    /// 새로고침이 원본 감시(`xref.watch`)에서 온 것이다(`args.auto`).
    auto: bool,
    spec: RawSpec,
    doc_path: PathBuf,
    path: String,
    mode: core::Mode,
    cached_at: Option<String>,
    units: UnitTable,
    cancel: Arc<AtomicBool>,
}

pub enum IncludeStep {
    /// 디스크를 읽지 않고 끝난 응답(오류·저장값 읽기).
    Done(Json),
    Run(Box<IncludeJob>),
}

impl IncludeJob {
    /// 파일 읽기·values 계산(느릴 수 있다 — 잠금 밖). 계산은 공용 중지 신호(`calc_cancel`)를 본다. 응답을 `Docs::include_end` 에 넘긴다.
    pub fn run(&self) -> Json {
        let loaded = match load(&self.doc_path, &self.path, self.mode == core::Mode::Values, &self.units, &self.cancel) {
            Ok(l) => l,
            Err(e) => return error(e),
        };
        let mut reply = json!({ "status": "ok", "mode": self.mode.name(), "path": self.path, "cached_at": self.cached_at, "lines": loaded.lines,
            "values": loaded.values.iter().map(|(n, t)| json!({ "name": n, "text": t })).collect::<Vec<_>>(), "skipped": loaded.skipped });
        if self.refresh {
            reply["hash"] = json!(loaded.hash);
            // 자동 갱신(원본 수정 시각이 바뀜)은 원본 글이 지난번과 같고 저장값도 이미 있으면 새 본문을 만들지 않는다 — 호스트가 편집을 만들지 않는다(문서가 '수정됨'이 되지 않는다).
            let same = core::xref_of(&self.spec).and_then(|x| x.cache).is_some_and(|c| c.hash == loaded.hash) && self.spec.get("cached_at").is_some();
            if self.auto && same {
                reply["unchanged"] = json!(true);
                return reply;
            }
            let stamp = utc_stamp(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
            match core::refreshed(&self.spec, &stamp, &loaded.values).and_then(|s| core::with_xref_cache(&s, &stamp, &loaded.hash)) {
                Ok(spec) => (reply["cached_at"], reply["spec"]) = (json!(stamp), spec_json(&spec)),
                Err(e) => return error(e),
            }
        }
        reply
    }
}

/// `include_open_begin` 이 꺼낸 '열기' 일감: 검증한 핸들에서 글을 읽는다(잠금 밖).
pub struct IncludeOpen {
    id: String,
    region: String,
    spec: RawSpec,
    doc_path: PathBuf,
}

impl IncludeOpen {
    /// 같은 경로 검사를 거친 파일의 (실제 경로, 그 핸들에서 읽은 글). 크기 상한은 load 와 같다.
    pub fn read(&self) -> Result<(PathBuf, String), String> {
        let parsed = core::parse(&self.spec)?;
        let root = canon(self.doc_path.parent().ok_or("문서 폴더를 알 수 없습니다")?)?;
        let opened = open_checked(&root, &root, &parsed.path)?;
        let text = read_text(&opened)?;
        Ok((opened.real, text))
    }
}

const CHANGED: &str = "읽는 동안 문서나 이 영역이 바뀌어 결과를 버렸습니다 — 다시 시도하세요";

impl Docs {
    /// 신뢰한 문서의 include 영역 본문과 문서 실제 경로. 신뢰하지 않은 문서·저장 안 한 문서·include 가 아닌 영역은 거절한다.
    fn include_spec(&self, id: &str, region: &str) -> Result<(RawSpec, PathBuf), String> {
        let doc = self.kind_doc(id, "include")?;
        let path = self.open.get(id).ok_or_else(|| not_open(id))?.path.clone().ok_or("include 는 문서 폴더 기준이라 먼저 문서를 저장해야 합니다")?;
        Ok((find_include(&doc.sections, region).ok_or_else(|| format!("include 영역이 아닙니다: {region}"))?, path))
    }

    /// `doc_kind("include", name, {region})`: `load` = defs 는 지금 파일에서, values 는 저장값만(디스크를 읽지 않음) / `refresh` = 파일을 다시 읽어 결과와 새 본문(`spec`, 호스트가 편집 하나로 저장).
    /// 세 단계(`include_begin` → `IncludeJob::run` → `include_end`)를 이어 부른다 — 잠금을 쥔 채라 느린 읽기를 피하려면 호출자가 단계를 나눠 부른다.
    pub(crate) fn include_call(&self, id: &str, name: &str, args: &Json) -> Result<Json, String> {
        match self.include_begin(id, name, args)? {
            IncludeStep::Done(reply) => Ok(reply),
            IncludeStep::Run(job) => self.include_end(&job, job.run()),
        }
    }

    /// 1단계(잠금 안): 신뢰·영역·본문을 확인하고 읽기 일감을 꺼낸다. 새로고침은 저장값을 보지 않는다 — 깨진 저장값도 새로 덮을 수 있다.
    pub fn include_begin(&self, id: &str, name: &str, args: &Json) -> Result<IncludeStep, String> {
        let region = args["region"].as_str().ok_or("args.region 이 없습니다")?;
        if !matches!(name, "load" | "refresh") {
            return Err(format!("영역 종류 'include' 에 명령 '{name}' 이 없습니다"));
        }
        let (spec, doc_path) = self.include_spec(id, region)?;
        let refresh = name == "refresh";
        let (path, mode, cache) = if refresh {
            match core::source(&spec) {
                Ok((path, mode)) => (path, mode, None),
                Err(e) => return Ok(IncludeStep::Done(error(e))),
            }
        } else {
            match core::parse(&spec) {
                Ok(p) => (p.path, p.mode, p.cache),
                Err(e) => return Ok(IncludeStep::Done(error(e))),
            }
        };
        if mode == core::Mode::Values && !refresh {
            return Ok(IncludeStep::Done(match cache {
                Some(c) => json!({ "status": "ok", "mode": "values", "path": path, "cached_at": c.at,
                    "values": c.values.iter().map(|(n, t)| json!({ "name": n, "text": t })).collect::<Vec<_>>() }),
                None => json!({ "status": "no_cache", "mode": "values", "path": path, "message": "저장값이 없습니다 — 새로고침하세요" }),
            }));
        }
        self.cancel.store(false, Ordering::Relaxed);
        let cached_at = cache.map(|c| c.at);
        let (id, region) = (id.to_owned(), region.to_owned());
        let auto = refresh && args["auto"].as_bool() == Some(true);
        Ok(IncludeStep::Run(Box::new(IncludeJob { id, region, refresh, auto, spec, doc_path, path, mode, cached_at, units: self.units.clone(), cancel: self.cancel_handle() })))
    }

    /// 3단계(잠금 안): 읽는 동안 문서·영역이 바뀌었으면(저장 경로·본문·신뢰) 결과를 버린다.
    pub fn include_end(&self, job: &IncludeJob, reply: Json) -> Result<Json, String> {
        Ok(if self.include_unchanged(job)? { reply } else { error(CHANGED) })
    }

    fn include_unchanged(&self, job: &IncludeJob) -> Result<bool, String> {
        let (spec, path) = self.include_spec(&job.id, &job.region)?;
        Ok(spec == job.spec && path == job.doc_path)
    }

    /// `include_end` 인데 defs 로 읽은 정의(또는 읽기 오류)를 엔진에 넘기고, 가져온 것이 바뀌었으면 다시 계산해 응답의 `update` 에 싣는다 —
    /// 아래 영역이 가져온 이름으로 계산되고 이 영역에 오류가 보이는 길이다. 같은 것을 또 읽은 응답은 다시 계산하지 않는다(웹이 update 마다 load 를 부른다).
    pub fn include_apply(&mut self, job: &IncludeJob, mut reply: Json) -> Result<Json, String> {
        if !self.include_unchanged(job)? {
            return Ok(error(CHANGED));
        }
        if job.mode != core::Mode::Defs {
            return Ok(reply);
        }
        let lines = match reply["status"].as_str() {
            Some("ok") => Ok(reply["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_owned)).collect()),
            Some("error") => Err(reply["message"].as_str().unwrap_or("읽지 못했습니다").to_owned()),
            _ => return Ok(reply),
        };
        let loaded = core::Loaded { path: job.path.clone(), lines };
        let allowed = self.is_trusted(&job.id)?;
        let open = self.open.get_mut(&job.id).ok_or_else(|| not_open(&job.id))?;
        if open.engine.include_loaded(&job.region) == Some(&loaded) {
            return Ok(reply);
        }
        self.cancel.store(false, Ordering::Relaxed);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*open.view), &self.cancel, allowed);
        let before = Shown::of(&open.engine, &self.units);
        open.engine.set_include(&job.region, Some(loaded));
        on_pool(|| open.engine.recompute_all(&env, &self.units).regions.len())?;
        let update = Self::update(&job.id, open, &before, None, &self.units, &env);
        reply["update"] = self.trust_update(&job.id, update);
        Ok(reply)
    }

    /// 원본 감시 대상(W7-11): 열려 있고 저장된 문서 중 include 를 읽을 수 있는(신뢰한) 문서의 include 영역으로 `xref.watch` 가 켜진 것.
    /// 원본 경로는 읽기와 같은 검사(`open_checked`)로 푼 실제 경로, 못 풀면(없음·밖을 가리킴) 문서 폴더 + 상대 경로 — 감시는 메타만 보고 내용은 읽지 않는다.
    pub fn xref_targets(&self) -> Vec<Target> {
        self.xref_sources().into_iter().map(XrefSource::target).collect()
    }

    /// 감시 대상의 잠금 안 단계: 파일시스템을 부르지 않는다 — 2초마다 도는 감시가 닿지 않는 네트워크 경로 때문에 `Docs` 잠금을 쥔 채 멈추지 않게, 경로 풀기는 잠금 밖 [`XrefSource::target`] 이 한다.
    pub fn xref_sources(&self) -> Vec<XrefSource> {
        let mut out = Vec::new();
        for (id, open) in &self.open {
            let (Ok(doc), Some(dir)) = (self.kind_doc(id, "include"), open.path.as_deref().and_then(Path::parent)) else { continue };
            let mut found = Vec::new();
            each_include(&doc.sections, &mut found);
            for (region, spec) in found {
                let (Some(xref), Ok((rel, _))) = (core::xref_of(spec), core::source(spec)) else { continue };
                if xref.watch {
                    out.push(XrefSource { doc: id.clone(), region: region.to_owned(), dir: dir.to_path_buf(), rel });
                }
            }
        }
        out
    }

    /// 포함 영역의 '열기': 같은 경로 검사를 거친 파일을 새 탭으로 연다. 열린 문서는 이 길로 신뢰가 생기지 않는다(신뢰 목록에 있을 때만).
    /// 검증한 핸들에서 읽은 글로 연다 — 경로를 다시 열지 않는다.
    pub fn include_open(&mut self, id: &str, region: &str) -> Result<Json, String> {
        let job = self.include_open_begin(id, region)?;
        let (real, text) = job.read()?;
        self.include_open_end(&job, &real, &text)
    }

    /// 열기 1단계(잠금 안).
    pub fn include_open_begin(&self, id: &str, region: &str) -> Result<IncludeOpen, String> {
        let (spec, doc_path) = self.include_spec(id, region)?;
        Ok(IncludeOpen { id: id.to_owned(), region: region.to_owned(), spec, doc_path })
    }

    /// 열기 3단계(잠금 안): 읽는 동안 영역이 바뀌었으면 열지 않는다.
    pub fn include_open_end(&mut self, job: &IncludeOpen, real: &Path, text: &str) -> Result<Json, String> {
        let (spec, path) = self.include_spec(&job.id, &job.region)?;
        if spec != job.spec || path != job.doc_path {
            return Err(CHANGED.into());
        }
        self.open_included(real, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HOOK;
    use serde_json::json;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn dir(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let d = std::env::temp_dir().join(format!("pad-app-registry-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d)?;
        Ok(fs::canonicalize(d).map(simplified)?)
    }

    fn doc_with(regions: &Json) -> String {
        json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
            "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]})
        .to_string()
    }

    #[test]
    fn regression_utc_stamp_known_dates() {
        assert_eq!(utc_stamp(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_stamp(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc_stamp(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    /// 검토 pad-uf2-1 ③: 상한을 넘는 파일은 읽기 전에 크기로 거절하고(커서 0), 상한 이하면 그대로 읽는다.
    #[test]
    fn edge_read_upto_checks_size_before_reading() -> TestResult {
        use std::io::Seek;
        let root = dir("upto")?;
        fs::write(root.join("a.wasm"), vec![7u8; 3000])?;
        let open = || open_as(&root, &root, "a.wasm", &["wasm"], "파일");
        let o = open()?;
        assert!(read_bytes_upto(&o, 1000).is_err_and(|e| e.contains("너무 큽니다")));
        assert_eq!((&o.file).stream_position()?, 0, "큰 파일은 한 바이트도 읽기 전에 거절");
        assert_eq!(read_bytes_upto(&open()?, 3000)?.len(), 3000);
        Ok(())
    }

    /// 검토 1: 받은 핸들의 최종 경로가 폴더 밖이면(검증 뒤 바깥 파일로 바꿔치기해 열린 핸들) 거절한다. 안이면 통과.
    #[test]
    fn edge_handle_outside_folder_is_rejected() -> TestResult {
        let root = dir("vet")?;
        let (inside, outside) = (root.join("doc/in.odpad"), root.join("out.odpad"));
        fs::create_dir_all(root.join("doc"))?;
        fs::write(&inside, "{}")?;
        fs::write(&outside, "{}")?;
        let base = root.join("doc");
        let seen = |p: &Path| vet_as(File::open(p)?, p, &base, &base, "in.odpad", &["odpad"], "include").map(|o| o.real).map_err(std::io::Error::other);
        let swapped = seen(&outside).err().map(|e| e.to_string());
        assert!(swapped.is_some_and(|e| e.contains("밖")), "바깥 파일 핸들은 거절");
        assert_eq!(seen(&inside)?, inside);
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    /// 검토 1: '문서 열기'는 검증한 핸들에서 읽는다 — 검증 뒤(읽기 직전) 같은 경로를 다른 파일로 바꿔도 연 문서는 검증한 파일의 내용이다.
    #[test]
    fn edge_open_reads_verified_file_even_if_path_is_swapped_after_check() -> TestResult {
        let root = dir("swap")?;
        fs::write(root.join("b.odpad"), doc_with(&json!([{"id": "r1", "type": "math", "source": "verified := 1"}])))?;
        fs::write(root.join("evil.odpad"), doc_with(&json!([{"id": "r1", "type": "math", "source": "swapped := 2"}])))?;
        fs::write(root.join("a.odpad"), doc_with(&json!([{"id": "n1", "type": "include", "path": "b.odpad", "mode": "defs"}])))?;
        let mut docs = Docs::default();
        let id = docs.open(&root.join("a.odpad"))?["id"].as_str().ok_or("id")?.to_owned();
        let evil = root.join("evil.odpad");
        HOOK.with(|h| {
            *h.borrow_mut() = Some((
                "include_read",
                Box::new(move |p: &Path| {
                    let _ = fs::remove_file(p);
                    let _ = fs::rename(&evil, p);
                }),
            ));
        });
        let tab = docs.include_open(&id, "n1");
        HOOK.with(|h| *h.borrow_mut() = None);
        let tab = tab?;
        assert!(fs::read_to_string(root.join("b.odpad"))?.contains("swapped"), "바꿔치기가 실제로 일어났다");
        let shown = docs.summary_of(tab["id"].as_str().ok_or("id")?)?.to_string();
        assert!(shown.contains("verified := 1") && !shown.contains("swapped"), "{shown}");
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    /// 컨트롤이 정의하는 이름은 문서 노드의 출력 핀으로는 읽히지만 입력 핀(덮어쓰기)으로는 나오지 않는다 — 입력 교체는 수식 영역 본문만 바꾼다.
    #[test]
    fn regression_control_is_an_output_pin_not_an_input_pin() -> TestResult {
        let root = dir("ctlpins")?;
        let regions = json!([
            {"id": "c1", "type": "control", "calc_on": true, "kind": "slider", "bind": "x", "value": 3, "min": 0, "max": 10, "step": 1},
            {"id": "m1", "type": "math", "source": "y := 2"},
        ]);
        fs::write(root.join("a.odpad"), doc_with(&regions))?;
        fs::write(root.join("p.json"), "{}")?;
        let mut docs = ProjectDocs::new(root.join("p.json"), true, UnitTable::builtin(), Arc::new(AtomicBool::new(false)));
        let pins = docs.pins("a.odpad")?;
        assert_eq!((pins.ins, pins.outs), (vec!["y".to_owned()], vec!["x".to_owned(), "y".to_owned()]));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
