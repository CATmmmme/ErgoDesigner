//! undo/redo 스택과 증분 재계산(design-plan §3.1·§3.2).
//!
//! 정의 이름·범위가 유지되는 source 편집은 해소 결과와 그래프를 재사용한다.
//! 구조 편집은 전체 해소로 폴백하며 B3 지문·더티 하류·rayon 평가 의미를 유지한다.
//! 그 source 편집이 함수 정의를 건드리지 않고 평가 순서·진단이 그대로면 다른 영역의 지문도 그대로이므로
//! 편집한 영역의 지문만 새로 만들고 결과도 제자리에서 바꾼다(`recompute` 의 `reuse`).
//! 결과는 같은 문서의 `evaluate_document` 와 같다(`tests/engine.rs` 가 확인).

use crate::{
    DependencyGraph, DocEnv, DocResults, Document, EditError, EditOp, Evaluation, Region,
    KindJob, ResolvedDocument, ResolvedName, ResolvedRegion, Section, Value, build_graph,
    edit::{apply_op, replay_op},
    graph::{referenced_names, update_region},
    recompute::{collect_results, diagnostics_of, evaluate_dirty, preset_values},
    resolve::resolve_source_edit,
    resolve_document_with,
    regions::include::{Loaded, Loads},
};
use crate::Validity;
use pad_parse::{Expr, Name, Piece, Rhs, Source, Stmt, Target};
use pad_units::{Affine, Period, UnitTable};
use petgraph::{
    Direction::{Incoming, Outgoing},
    graph::NodeIndex,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use crate::files::{FileKey, FileRequest, FileSet, LoadedFile, PendingWrite, requests_of};

type ImplicitRead = (Name, bool, Vec<(String, bool)>);

/// 한 영역의 평가 입력 전부(환경 밖). 지문이 같으면 직전 값이 그대로 유효하다.
#[derive(Clone, Debug, PartialEq)]
struct Signature {
    calc_on: bool,
    show_steps: bool,
    supported: bool,
    source: String,
    /// 읽는 이름 → (모호 여부, 정의 영역 id). 인덱스가 아니라 id 로 비교한다.
    visible: Vec<(Name, bool, Vec<String>)>,
    /// 그래프 변에 없는 암묵 읽기(아래 `implicit_reads`): 이름 → (모호 여부, (정의 영역 id,
    /// 이 영역보다 먼저 평가되는가)). 먼저 평가되는지도 값이 보이는지를 정하므로 지문에 든다.
    implicit: Vec<ImplicitRead>,
    /// 진단이 평가 없이 정한 오류 값.
    preset: Option<Evaluation>,
    /// 이 영역의 식이 가리키는 파일의 상태 지문(읽은 내용·끝낸 쓰기). 파일이 바뀌면 그 영역만 다시 계산된다.
    files: Vec<u64>,
    /// 문서 계산 옵션(TOL·CTOL·환율표): 영역이 읽는 이름이 아니라 평가기·수치 함수가 환경에서 읽으므로 모든 영역의 입력이다.
    options: crate::CalcOptions,
}

/// 평가기가 이름 조회로 읽는 시스템 변수(eval.rs `name`·Index 의 ORIGIN 등). 문서에 정의가 있으면
/// 사용처 deps 에 안 잡혀도 그 값을 읽는다.
/// 두 번째 칸은 문서에 정의가 없을 때 평가기가 쓰는 기본값(eval.rs `name`, PTC Mathcad Prime 12 System Variables). PRNCOLWIDTH 는 평가기에 기본값이 없다.
const SYSTEM_VARIABLES: [(&str, Option<f64>); 4] = [("TOL", Some(0.001)), ("CTOL", Some(0.001)), ("ORIGIN", Some(0.0)), ("PRNCOLWIDTH", None)];

fn is_function_def(region: &ResolvedRegion) -> bool {
    // program·solve 는 값이 함수일 수 있어(머리 `f(x)`) 함수 정의처럼 본문 자유변수를 호출처가 따라간다(값 프로그램이면 더티가 넓어질 뿐).
    matches!(
        &region.source,
        Some(Ok(Source::Statement(Stmt::Def {
            target: Target::Func(..),
            ..
        })))
    ) || matches!(&region.kind, Some(KindJob::Program(_) | KindJob::Solve { .. }))
}

/// 그래프 변이 없지만 `region` 의 값에 영향을 주는 이름(호출 영역 범위에서 해소).
/// (a) 호출하는 사용자 함수(추이적)의 본문 자유변수 — 평가기는 호출처 범위에서 푼다.
/// (b) 문서에 정의된 시스템 변수. 전체 평가·그래프는 이 의존을 변으로 두지 않으므로
/// 엔진이 더티 전파와 지문에만 쓴다.
pub(crate) fn implicit_reads(
    resolved: &ResolvedDocument,
    index: usize,
    region: &ResolvedRegion,
) -> Vec<ResolvedName> {
    let mut found: Vec<ResolvedName> = SYSTEM_VARIABLES
        .iter()
        .flat_map(|(text, _)| resolved.visible_text(region.scope, index, text))
        .collect();
    // 옛 visible 의 Name 등장 순서를 지켜 지문 순서를 같게 한다.
    found.sort_by_cached_key(|b| resolved.rank(&b.name));
    let mut wanted: Vec<&Name> = region.deps.calls.iter().collect();
    let mut seen: Vec<&Name> = Vec::new();
    while let Some(name) = wanted.pop() {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        let Some(binding) = resolved.visible(region.scope, index, name) else {
            continue;
        };
        for definition in binding
            .definitions
            .iter()
            .filter_map(|&d| resolved.regions.get(d))
            .filter(|d| is_function_def(d))
        {
            wanted.extend(definition.deps.uses.iter().chain(&definition.deps.calls));
        }
        found.push(binding);
    }
    found
}

#[derive(Debug, Default)]
pub struct Engine {
    doc: Document,
    results: DocResults,
    /// None 이면 아직 평가 전이거나 캐시를 믿을 수 없다 — 다음 재계산은 전체다.
    signatures: Option<BTreeMap<String, Signature>>,
    /// 암묵 읽기의 정의 영역 → 읽는 영역. `signatures` 와 같은 패스에서 만든 것만 믿는다.
    implicit_out: Vec<Vec<usize>>,
    resolved: Option<ResolvedDocument>,
    graph: Option<DependencyGraph>,
    undo: Vec<EditOp>,
    redo: Vec<EditOp>,
    last_dirty: usize,
    /// 자동 계산 끔(Mathcad 수동 계산): 편집은 문서에만 적용하고 계산은 `calculate_now`·`recompute_all` 이 한다.
    manual: bool,
    /// 편집이 쌓여 결과가 문서보다 낡았다. 이 동안 재계산은 편집 op 없이(전체 해소) 한다.
    stale: bool,
    /// 호스트가 읽어 둔 include 정의(defs 방식, 영역 id → 읽은 것). 문서에 저장되지 않는 창 상태다.
    loads: Loads,
    /// 호스트가 읽어 둔 파일·끝낸 쓰기(파일 함수, W7-6). 문서에 저장되지 않는 창 상태다.
    files: Arc<FileSet>,
}

/// 시스템 변수 한 줄(시스템 변수 화면): 문서에 `NAME := …` 정의가 있으면 그 영역.
#[derive(Clone, Debug, PartialEq)]
pub struct SystemVariable {
    pub name: &'static str,
    pub default: Option<f64>,
    pub region: Option<String>,
}

/// 영역의 지문 글: 종류 모듈이 정한다(`regions::signature` — 수식은 source, 셀렉터·새 종류는 저장 필드 전체).
fn signature_text(region: &Region) -> Option<Cow<'_, str>> {
    crate::regions::signature(&region.body)
}

/// 영역별 지문 글.
fn math_sources(doc: &Document) -> BTreeMap<&str, Cow<'_, str>> {
    let mut out = BTreeMap::new();
    let mut pending: Vec<_> = doc.sections.iter().collect();
    while let Some(section) = pending.pop() {
        out.extend(
            section
                .regions
                .iter()
                .filter_map(|region| Some((region.id.as_str(), signature_text(region)?))),
        );
        pending.extend(&section.children);
    }
    out
}

/// 영역 하나의 지문 글. 전체 맵을 만들지 않는다.
fn math_source(doc: &Document, id: &str) -> String {
    let mut pending: Vec<&Section> = doc.sections.iter().collect();
    while let Some(section) = pending.pop() {
        if let Some(region) = section.regions.iter().find(|r| r.id == id) {
            return signature_text(region)
                .map(Cow::into_owned)
                .unwrap_or_default();
        }
        pending.extend(&section.children);
    }
    String::new()
}

/// 평가 순서 위치. 순환 노드는 order 에 없다.
fn order_positions(graph: &DependencyGraph, count: usize) -> Vec<usize> {
    let mut position = vec![usize::MAX; count];
    for (at, &index) in graph.order.iter().enumerate() {
        position[index] = at;
    }
    position
}

/// 영역 `index` 의 지문. 암묵 읽기의 정의 영역마다 `implicit_out` 에 이 영역을 더한다.
/// `values` 는 진단이 정한 오류 값(preset)이다.
fn region_signature(
    resolved: &ResolvedDocument,
    graph: &DependencyGraph,
    position: &[usize],
    values: &[Option<Evaluation>],
    implicit_out: &mut [Vec<usize>],
    index: usize,
    source: String,
) -> Signature {
    let region = &resolved.regions[index];
    // 컨트롤이 같은 이름 식에 밀려난 상태(resolve 가 source 를 오류로 바꿈)도 입력이다 — 글은 그대로여도 식을 지우면 지문이 달라져야 한다.
    let source = match &region.source {
        Some(Err(e)) => format!("{source}\u{0}{}", e.msg),
        _ => source,
    };
    // solve 영역의 입력은 구역 줄이기도 하다 — 줄이 바뀌면 지문이 달라야 한다.
    let source = match &region.kind {
        Some(KindJob::Solve { lines, .. }) => format!("{source}\u{0}{lines:?}"),
        // include 영역의 결과 글(정의 줄 수·오류)도 가져온 것에서 온다.
        Some(KindJob::Include { problem, lines }) => format!("{source}\u{0}{problem:?}{lines}"),
        // 표 열 노드는 문서에 없어 지문 글이 없다 — 그 열의 머리·칸·머리 오류가 입력이다.
        Some(KindJob::TableColumn(job)) => format!("{source}\u{0}{}", job.signature),
        // 표 영역의 결과는 열 노드 구성(개수·행 수)에서도 온다.
        Some(KindJob::Table { columns, rows, .. }) => format!("{source}\u{0}{columns:?}{rows}"),
        _ => source,
    };
    let implicit = implicit_reads(resolved, index, region)
        .into_iter()
        .map(|binding| {
            let ids = binding
                .definitions
                .iter()
                .filter_map(|&d| {
                    implicit_out[d].push(index);
                    let early = values[d].is_some() || position[d] < position[index];
                    resolved.regions.get(d).map(|r| (r.id.clone(), early))
                })
                .collect();
            (binding.name.clone(), binding.ambiguous, ids)
        })
        .collect();
    // 이 영역이 실제로 읽는(데이터 변이 있는) 정의만 지문에 넣어야
    // 무관한 정의 추가가 전 영역을 더티로 만들지 않는다.
    let incoming: Vec<usize> = graph
        .graph
        .neighbors_directed(NodeIndex::new(index), Incoming)
        .filter_map(|n| graph.graph.node_weight(n).copied())
        .collect();
    Signature {
        calc_on: region.calc_on,
        show_steps: region.show_steps,
        supported: region.supported,
        source,
        visible: {
            let mut read: Vec<ResolvedName> = Vec::new();
            for name in referenced_names(region) {
                if read.iter().any(|v| v.name == name) {
                    continue;
                }
                read.extend(
                    resolved
                        .visible(region.scope, index, &name)
                        .filter(|v| v.definitions.iter().any(|d| incoming.contains(d))),
                );
            }
            read.sort_by_cached_key(|v| resolved.rank(&v.name));
            read.iter()
                .map(|v| {
                    let ids = v
                        .definitions
                        .iter()
                        .filter_map(|&d| resolved.regions.get(d).map(|r| r.id.clone()))
                        .collect();
                    (v.name.clone(), v.ambiguous, ids)
                })
                .collect()
        },
        implicit,
        preset: values[index].clone(),
        files: match &region.source {
            Some(Ok(source)) => requests_of(source).iter().map(|r| resolved.files.state_of(r)).collect(),
            _ => Vec::new(),
        },
        options: resolved.options.clone(),
    }
}

/// 전 영역 지문과 암묵 읽기 역색인.
fn build_signatures(
    doc: &Document,
    resolved: &ResolvedDocument,
    graph: &DependencyGraph,
    position: &[usize],
    values: &[Option<Evaluation>],
) -> (BTreeMap<String, Signature>, Vec<Vec<usize>>) {
    let sources = math_sources(doc);
    let mut implicit_out: Vec<Vec<usize>> = vec![Vec::new(); resolved.regions.len()];
    let signatures = resolved
        .regions
        .iter()
        .enumerate()
        .map(|(index, region)| {
            // 문서에 없는 영역(include 가 풀어 낸 정의 줄)은 해소한 식 자체가 지문 글이다.
            let source = sources
                .get(region.id.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{:?}", region.source));
            let signature = region_signature(
                resolved,
                graph,
                position,
                values,
                &mut implicit_out,
                index,
                source,
            );
            (region.id.clone(), signature)
        })
        .collect();
    (signatures, implicit_out)
}

impl Engine {
    pub fn new(doc: Document) -> Engine {
        Engine {
            doc,
            ..Engine::default()
        }
    }

    pub fn document(&self) -> &Document {
        &self.doc
    }

    /// 이름이 단위인가(`resolve::is_unit_name`): 해소한 문서가 정의한 이름은 단위 이름과 같아도 변수다. 해소 전이면 단위 표만 본다.
    /// `units` 는 [`Engine::units`] 로 얻은 이 문서의 단위 표를 넘긴다(이름마다 부르므로 여기서 표를 만들지 않는다).
    pub fn is_unit_name(&self, units: &UnitTable, text: &str) -> bool {
        crate::resolve::is_unit_name(units, self.resolved.as_ref().map_or(&[], |r| &r.scopes), text)
    }

    /// 이 문서의 단위 표: 기본 표 `base` 에 문서 환율표(`calc_options.currency`)를 얹은 것. 환율표가 없으면 `base` 그대로.
    /// 호스트가 표시·보조 계산(`Looks::displayed`·`is_unit_name`)에 `base` 대신 쓴다 — 엔진의 계산은 안에서 스스로 이 표를 쓴다.
    pub fn units<'a>(&self, base: &'a UnitTable) -> std::borrow::Cow<'a, UnitTable> {
        crate::settings::units_with_rates(base, crate::CalcOptions::parse(&self.doc.meta.calc_options).rates.as_ref())
    }

    /// 화폐 축의 기본 단위 글: 문서 환율표가 있으면 기준 화폐 이름, 없으면 `$`(`UnitTable::currency_symbol` 과 같다). 값을 SI 로 보관하는 곳이 단위 글을 낼 때 쓴다.
    pub fn currency_symbol(&self) -> String {
        crate::CalcOptions::parse(&self.doc.meta.calc_options).rates.map_or_else(|| "$".to_owned(), |r| r.base().to_owned())
    }

    /// 영역 `region`(include)의 읽어 둔 정의를 바꾼다(None 이면 지움). 바뀌었으면 true — 호출자가 `recompute_all` 로 다시 계산한다.
    pub fn set_include(&mut self, region: &str, loaded: Option<Loaded>) -> bool {
        if self.loads.get(region) == loaded.as_ref() {
            return false;
        }
        match loaded {
            Some(l) => self.loads.insert(region.to_owned(), l),
            None => self.loads.remove(region),
        };
        true
    }

    /// 영역 `region` 에 지금 쥔 읽어 둔 정의.
    pub fn include_loaded(&self, region: &str) -> Option<&Loaded> {
        self.loads.get(region)
    }

    /// 이 문서(계산하는 수식 영역)의 식이 읽거나 쓰려는 파일: 경로가 글 상수인 파일 함수 호출만. 해소 전이면 비어 있다.
    pub fn file_requests(&self) -> Vec<FileRequest> {
        let Some(resolved) = &self.resolved else { return Vec::new() };
        let mut out: Vec<FileRequest> = resolved
            .regions
            .iter()
            .filter(|r| r.calc_on)
            .filter_map(|r| r.source.as_ref()?.as_ref().ok().map(requests_of))
            .flatten()
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// 호스트가 읽은 파일 전체를 바꾼다(요청에 없던 것은 버린다). 바뀌었으면 true — 호출자가 `calculate_now` 로 다시 계산한다(지문이 바뀐 영역만 다시 평가된다).
    /// 해소한 뒤에는 식이 가리키지 않는 파일은 받지 않는다(경로가 글 상수여야 한다는 규칙 — 식으로 만든 경로는 읽어 주지 않는다).
    pub fn set_files(&mut self, mut loaded: BTreeMap<FileKey, LoadedFile>) -> bool {
        if self.resolved.is_some() {
            let wanted = self.file_requests();
            loaded.retain(|k, _| wanted.contains(&FileRequest::Read(k.clone())));
        }
        Arc::make_mut(&mut self.files).set_loaded(loaded)
    }

    /// 호스트가 `digest` 내용을 `path` 에 썼다고 알린다. `file_fingerprint` 는 실제로 쓴 파일 바이트의 지문(`files::fingerprint`) —
    /// 나중에 그 경로에 이미 있는 파일이 우리가 쓴 것인지 가리는 데 쓴다. 바뀌었으면 true — 그 쓰기 영역의 '승인 필요'를 풀려면 `calculate_now`.
    pub fn mark_written(&mut self, path: &str, digest: u64, file_fingerprint: u64) -> bool {
        Arc::make_mut(&mut self.files).mark_written(path, digest, file_fingerprint)
    }

    /// 호스트가 이미 쓴 경로인가.
    pub fn was_written(&self, path: &str) -> bool {
        self.files.was_written(path)
    }

    /// 호스트가 `path` 에 마지막으로 쓴 파일 바이트의 지문(쓴 적 없으면 None).
    pub fn written_fingerprint(&self, path: &str) -> Option<u64> {
        self.files.written_fingerprint(path)
    }

    /// 읽은 파일·쓴 기록·쓸 것을 모두 비운다(문서 폴더가 바뀌어 옛 폴더의 상태가 이 문서와 무관해질 때). 호출자가 `recompute_all` 로 다시 계산한다.
    pub fn clear_files(&mut self) {
        self.files = Arc::default();
    }

    /// 평가가 남긴 '쓸 것' 중 지금 식이 아직 가리키고 아직 쓰이지 않은 것. 호스트가 쓰기 승인을 확인한 뒤에만 쓴다.
    pub fn pending_writes(&self) -> Vec<PendingWrite> {
        let wanted = self.file_requests();
        self.files
            .pending()
            .into_iter()
            .filter(|p| {
                let request = FileRequest::Write(p.key.clone());
                wanted.contains(&request) && self.files.state_of(&request) != p.digest
            })
            .collect()
    }

    pub fn results(&self) -> &DocResults {
        &self.results
    }

    /// 영역 `region` 의 평가 환경(그 영역의 이름 범위, 직전 결과)으로 `f` 를 돈다 — 그래프 프레임처럼 결과 값을 만들지 않는
    /// 영역 식을 문서 안 정의로 평가할 때 쓴다. 해소 전이거나 영역이 없으면 None.
    pub fn with_region_env<T>(&self, region: &str, env: &dyn DocEnv, units: &UnitTable, f: impl FnOnce(&dyn crate::Environment) -> T) -> Option<T> {
        let resolved = self.resolved.as_ref()?;
        let index = resolved.regions.iter().position(|r| r.id == region)?;
        let values: Vec<_> = resolved.regions.iter().map(|r| self.results.regions.get(&r.id).cloned()).collect();
        Some(crate::recompute::with_region_env(resolved, index, &values, env, &self.units(units), f))
    }

    /// 직전 재계산에서 다시 평가 대상이 된 영역 수(진단·시험용).
    pub fn last_dirty(&self) -> usize {
        self.last_dirty
    }

    pub fn manual(&self) -> bool {
        self.manual
    }

    /// 편집이 계산 안 된 채 쌓였는가(자동 계산 끔 상태에서만 참이 된다).
    pub fn stale(&self) -> bool {
        self.stale
    }

    /// 자동 계산 켜기·끄기. 켜는 순간 쌓인 편집을 계산한다.
    pub fn set_manual(&mut self, manual: bool, env: &dyn DocEnv, units: &UnitTable) {
        self.manual = manual;
        if !manual && self.stale {
            self.recompute(env, units, None);
        }
    }

    /// 지금 계산(F9): 쌓인 편집으로 바뀐 영역과 그 하류만 다시 평가한다. 휘발 영역은 다시 평가하지 않는다.
    pub fn calculate_now(&mut self, env: &dyn DocEnv, units: &UnitTable) -> &DocResults {
        self.recompute(env, units, None);
        &self.results
    }

    /// 전체 평가가 아니면 값이 바뀌지 않는 영역: 휘발 함수(`time` 등)를 직접 부르는 영역. 사용자 함수 본문 안의 호출은 잡지 않는다.
    pub fn volatile_regions(&self) -> Vec<String> {
        let Some(resolved) = &self.resolved else { return Vec::new() };
        resolved
            .regions
            .iter()
            .enumerate()
            .filter(|(index, region)| {
                region.deps.calls.iter().any(|name| {
                    crate::builtin::volatile(&name.to_string()) && resolved.visible(region.scope, *index, name).is_none()
                })
            })
            // 표 열 마디의 휘발은 문서에 있는 표 영역의 것이다(가상 영역 id 를 내보내지 않는다).
            .map(|(_, region)| match &region.kind {
                Some(KindJob::TableColumn(job)) => job.region.clone(),
                _ => region.id.clone(),
            })
            .fold(Vec::new(), |mut ids, id| {
                if !ids.contains(&id) {
                    ids.push(id);
                }
                ids
            })
    }

    /// 시스템 변수 화면: 네 변수의 기본값과 문서 안 정의 영역.
    pub fn system_variables(&self) -> Vec<SystemVariable> {
        // 문서 계산 옵션(TOL·CTOL)이 있으면 그 값이 '문서에 정의가 없을 때의 값'이다.
        let options = crate::CalcOptions::parse(&self.doc.meta.calc_options);
        SYSTEM_VARIABLES
            .iter()
            .map(|&(name, default)| {
                let default = options.system_value(name).or(default);
                let region = self.resolved.as_ref().and_then(|resolved| {
                    resolved.regions.iter().find(|r| matches!(&r.source, Some(Ok(Source::Statement(Stmt::Def { target: Target::Name(n), .. } | Stmt::Global { name: n, .. }))) if n.to_string() == name))
                });
                SystemVariable { name, default, region: region.map(|r| r.id.clone()) }
            })
            .collect()
    }

    /// 값 고정(Capture Values): 정의 영역의 현재 결과(차원이 있어도 되는 실수 스칼라)를 숫자 리터럴로 바꾸는 편집.
    /// 고정을 풀면 의존이 다시 살아난다 — 적용 뒤 undo 가 곧 고정 풀기다. 단위는 SI 기본 단위 글로 적힌다.
    pub fn capture_op(&self, region: &str) -> Result<EditOp, String> {
        if self.stale {
            return Err("계산하지 않은 편집이 있습니다. 먼저 계산하세요".into());
        }
        let resolved = self.resolved.as_ref().ok_or("아직 계산하지 않았습니다")?;
        let found = resolved.regions.iter().find(|r| r.id == region).ok_or_else(|| format!("영역 {region}이 없습니다"))?;
        // 컨트롤 등 수식이 아닌 영역은 정의 문장이 만들어져도 SetSource 가 적용되지 않는다.
        if !matches!(crate::edit::region_ref(&self.doc.sections, region).map(|r| &r.body), Some(crate::RegionBody::Math { .. })) {
            return Err(EditError::NotMath(region.into()).to_string());
        }
        let Some(Ok(Source::Statement(stmt))) = &found.source else { return Err("값을 고정할 수 있는 정의가 아닙니다".into()) };
        let Some(Evaluation { value: Value::Quantity { v, meta, validity: Validity::Complete }, .. }) = self.results.regions.get(region) else {
            return Err("실수 스칼라 결과만 고정할 수 있습니다".into());
        };
        if !v.is_finite() || meta.period != Period::None || meta.affine != Affine::None {
            return Err("각도·섭씨 표지가 있거나 유한하지 않은 값은 고정하지 않습니다".into());
        }
        let number = if *v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-6) { format!("{v:e}") } else { v.to_string() };
        let literal = match pad_units::si_unit_text(&meta.dim, &self.currency_symbol()) {
            _ if meta.dim.is_dimensionless() => number,
            unit if unit.starts_with("1/") => format!("{number}*({unit})"),
            unit => format!("{number} {unit}"),
        };
        let literal = Rhs::Expr(Expr::Ident(Name(vec![Piece { sub: false, text: literal }])));
        let fixed = match stmt {
            Stmt::Def { target: target @ Target::Name(_), show, .. } => Stmt::Def { target: target.clone(), rhs: literal, show: show.clone() },
            Stmt::Global { name, show, .. } => Stmt::Global { name: name.clone(), rhs: literal, show: show.clone() },
            _ => return Err("변수 정의(이름 := 식)만 고정할 수 있습니다".into()),
        };
        Ok(EditOp::SetSource { region: region.into(), source: pad_parse::print(&Source::Statement(fixed)) })
    }

    /// 편집 뒤 재계산. 자동 계산 끔이면 쌓아 두기만 한다(글·용지 편집은 계산에 들지 않아 그대로 처리).
    fn after_edit(&mut self, op: &EditOp, env: &dyn DocEnv, units: &UnitTable) {
        if self.manual && !op.leaves_results(self.resolved.as_ref().map(|r| &r.options)) {
            self.stale = true;
        } else if self.manual && self.stale && self.resolved.is_some() {
            // 표시 편집은 보류 중인 수식을 계산하지 않는다 — F9(`calculate_now`)에서만 계산하고 낡음을 지운다.
        } else {
            self.recompute(env, units, Some(op));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// undo·redo 이력이 품은 그림 자산 id. 저장 뒤 자산 정리의 `protected` 로 넘겨 되돌리기로 살아날 그림을 지키게 한다.
    pub fn history_asset_ids(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        self.undo.iter().chain(&self.redo).for_each(|op| op.asset_ids(&mut out));
        out
    }

    /// 전체 평가. 환경(외부 입력·함수·단위 표)이 바뀌었으면 이것을 부른다.
    pub fn recompute_all(&mut self, env: &dyn DocEnv, units: &UnitTable) -> &DocResults {
        self.signatures = None;
        self.recompute(env, units, None);
        &self.results
    }

    pub fn apply(
        &mut self,
        op: EditOp,
        env: &dyn DocEnv,
        units: &UnitTable,
    ) -> Result<&DocResults, EditError> {
        let inverse = apply_op(&mut self.doc, op.clone())?;
        self.undo.push(inverse);
        self.redo.clear();
        self.after_edit(&op, env, units);
        Ok(&self.results)
    }

    /// 되돌린다. 실제로 문서에 적용한 op(곧 역 op)를 돌려준다 — 저널에 그대로 덧붙이기 위함.
    /// 되돌릴 것이 없거나 실패하면 `None`.
    pub fn undo(&mut self, env: &dyn DocEnv, units: &UnitTable) -> Option<EditOp> {
        let inverse = self.undo.pop()?;
        // 역 op 는 검증 없이 직전 상태를 복원하므로 실패하지 않는다. 실패하면 문서는 그대로이고 남은 undo 는 믿을 수
        // 없어 버리지만, redo 는 지금 문서에서 이어지는 것이라 남긴다.
        let Ok(again) = replay_op(&mut self.doc, inverse.clone()) else {
            self.undo.clear();
            return None;
        };
        self.redo.push(again);
        self.after_edit(&inverse, env, units);
        Some(inverse)
    }

    /// 다시 한다. 실제로 문서에 적용한 op 를 돌려준다. 할 것이 없거나 실패하면 `None`.
    pub fn redo(&mut self, env: &dyn DocEnv, units: &UnitTable) -> Option<EditOp> {
        let op = self.redo.pop()?;
        let Ok(inverse) = replay_op(&mut self.doc, op.clone()) else {
            self.redo.clear(); // 실패한 redo 와 그 뒤 것만 버리고, 지금 문서에서 이어지는 undo 는 남긴다.
            return None;
        };
        self.undo.push(inverse);
        self.after_edit(&op, env, units);
        Some(op)
    }

    /// 직전 `apply` 를 없던 일로 한다(undo·redo 어디에도 남기지 않는다). 그 편집을 저널에 못 남겨 거둘 때 쓴다.
    pub fn revert_apply(&mut self, env: &dyn DocEnv, units: &UnitTable) -> bool {
        let reverted = self.undo(env, units).is_some();
        self.redo.clear();
        reverted
    }

    /// 지금의 redo 이력 복사 — `rollback_applies` 에 돌려줘 실패한 묶음이 redo 를 지우지 않게 한다.
    pub fn redo_history(&self) -> Vec<EditOp> {
        self.redo.clone()
    }

    /// 직전 `apply` 를 `applied` 번 모두 없던 일로 하고 redo 이력을 `redo`(실행 전 `redo_history`)로 되돌린다. undo 이력은 실행 전 그대로다.
    pub fn rollback_applies(&mut self, applied: usize, redo: Vec<EditOp>, env: &dyn DocEnv, units: &UnitTable) {
        for _ in 0..applied {
            self.undo(env, units);
        }
        self.redo = redo;
    }

    fn recompute(&mut self, env: &dyn DocEnv, units: &UnitTable, edit: Option<&EditOp>) {
        // shortcut: 환율표가 있으면 단위 표를 재계산마다 복제한다(수백 항목), 느려지면 표를 엔진에 캐시한다.
        let with_rates = self.units(units);
        let units = &*with_rates;
        // 쌓인 편집이 있으면 해소·그래프가 문서보다 낡아 편집 하나로 고쳐 쓸 수 없다 — 전체 해소.
        let edit = if self.stale { None } else { edit };
        if env.cancelled() {
            self.signatures = None;
        }
        // 글 body·용지 방향·태그·메모는 계산에 들지 않는다 — 풀이·그래프·결과를 그대로 둔다.
        if edit.is_some_and(|e| e.leaves_results(self.resolved.as_ref().map(|r| &r.options)))
            && !env.cancelled()
            && self.resolved.is_some()
            && self.graph.is_some()
        {
            return;
        }
        self.stale = false;
        let cached = self.resolved.take().zip(self.graph.take());
        // edited = Some(index): 해소·그래프를 그 영역만 고쳐 재사용했다. stable: 다른 영역의 지문이 그대로임이 보장된다.
        let (mut edited, mut stable) = (None, false);
        let refreshed = cached.and_then(|(mut resolved, mut graph)| {
            let EditOp::SetSource { region, source } = edit? else {
                return None;
            };
            let was_function = resolved
                .regions
                .iter()
                .any(|r| r.id == *region && is_function_def(r));
            let old_order = graph.order.clone();
            let index = resolve_source_edit(&mut resolved, region, source, units)?;
            update_region(&mut graph, &resolved, index);
            // 정의 이름·범위가 불변이라 visible·incoming 은 그대로다. 함수 정의가 아니면 이 영역의 deps 는
            // 다른 영역의 암묵 읽기에 들지 않고, 평가 순서가 같으면 암묵 읽기의 먼저/나중 표지도 그대로다.
            stable = !was_function
                && !is_function_def(&resolved.regions[index])
                && graph.order == old_order;
            edited = Some(index);
            Some((resolved, graph))
        });
        let (mut resolved, graph) = refreshed.unwrap_or_else(|| {
            let resolved = resolve_document_with(&self.doc, units, &self.loads);
            let graph = build_graph(&resolved);
            (resolved, graph)
        });
        resolved.files = Arc::clone(&self.files);
        let diagnostics = diagnostics_of(&resolved, &graph);
        let mut values = preset_values(&resolved, &diagnostics);
        let count = resolved.regions.len();
        let position = order_positions(&graph, count);
        let old = self.signatures.take();

        // 시드: 지문이 달라졌거나 재사용할 직전 값이 없는 영역. 첫 계산이면 전부.
        let mut dirty = vec![old.is_none(); count];
        let mut stack = Vec::new();
        let reuse = edited.filter(|_| {
            old.is_some()
                && stable
                && self.implicit_out.len() == count
                && self.results.diagnostics == diagnostics
        });
        let (signatures, implicit_out) = match (old, reuse) {
            (Some(mut signatures), Some(index)) => {
                // 편집한 영역만 새로 만든다. 지문이 있다는 것은 직전 패스가 취소 없이 끝났다는 뜻이고,
                // 그 패스는 모든 계산 영역에 결과를 남기므로 다른 영역은 결과 유무 검사도 통과한다.
                let mut implicit_out = std::mem::take(&mut self.implicit_out);
                implicit_out
                    .iter_mut()
                    .for_each(|readers| readers.retain(|&r| r != index));
                let region = &resolved.regions[index];
                let source = math_source(&self.doc, &region.id);
                let signature = region_signature(
                    &resolved,
                    &graph,
                    &position,
                    &values,
                    &mut implicit_out,
                    index,
                    source,
                );
                let reusable = signatures.get(&region.id) == Some(&signature)
                    && (!region.calc_on
                        || values[index].is_some()
                        || self.results.regions.contains_key(&region.id));
                signatures.insert(region.id.clone(), signature);
                if !reusable {
                    dirty[index] = true;
                    stack.push(index);
                }
                #[cfg(debug_assertions)]
                {
                    let (full, mut full_out) =
                        build_signatures(&self.doc, &resolved, &graph, &position, &values);
                    debug_assert!(full == signatures, "지문 재사용이 전체 계산과 다르다");
                    let mut kept = implicit_out.clone();
                    for list in kept.iter_mut().chain(&mut full_out) {
                        list.sort_unstable();
                    }
                    debug_assert!(
                        kept == full_out,
                        "암묵 읽기 역색인 재사용이 전체 계산과 다르다"
                    );
                }
                (signatures, implicit_out)
            }
            (old, _) => {
                let (signatures, implicit_out) =
                    build_signatures(&self.doc, &resolved, &graph, &position, &values);
                if let Some(old) = &old {
                    for (index, region) in resolved.regions.iter().enumerate() {
                        let reusable = old.get(&region.id) == signatures.get(&region.id)
                            && (!region.calc_on
                                || values[index].is_some()
                                || self.results.regions.contains_key(&region.id));
                        if !reusable {
                            dirty[index] = true;
                            stack.push(index);
                        }
                    }
                }
                (signatures, implicit_out)
            }
        };
        // 데이터 변 + 암묵 읽기 방향의 추이적 하류. 순환 노드의 변도 따라간다(평가기가 오류를 전파한다).
        while let Some(index) = stack.pop() {
            let data = graph
                .graph
                .neighbors_directed(NodeIndex::new(index), Outgoing)
                .filter_map(|next| graph.graph.node_weight(next).copied());
            for target in data.chain(implicit_out[index].iter().copied()) {
                if !dirty[target] {
                    dirty[target] = true;
                    stack.push(target);
                }
            }
        }

        // 비더티 값은 evaluate_dirty 가 graph.order 위치에서 채운다(전체 평가와 같은 "아직 미계산").
        let mut cached: Vec<Option<Evaluation>> = resolved
            .regions
            .iter()
            .zip(&dirty)
            .map(|(region, &d)| {
                (!d).then(|| self.results.regions.get(&region.id).cloned())
                    .flatten()
            })
            .collect();
        self.last_dirty = dirty.iter().filter(|&&d| d).count();
        evaluate_dirty(
            &resolved,
            &graph,
            &mut values,
            &dirty,
            &mut cached,
            env,
            units,
        );
        // 취소·패닉 오류는 다음 패스에서 재사용하지 않는다.
        let transient_error = values.iter().flatten().any(|evaluation| {
            matches!(&evaluation.value, Value::Error { code, .. } if code == "evaluation_panic" || code == "cancelled" || code == "selector_failed")
        });
        if reuse.is_some() {
            // 진단과 그것이 정한 값, 비더티 결과는 그대로다 — 다시 평가한 영역만 제자리에서 바꾼다.
            for (index, _) in dirty.iter().enumerate().filter(|&(_, &d)| d) {
                let id = &resolved.regions[index].id;
                match (values[index].take(), self.results.regions.get_mut(id)) {
                    (Some(evaluation), Some(slot)) => *slot = evaluation,
                    (Some(evaluation), None) => {
                        self.results.regions.insert(id.clone(), evaluation);
                    }
                    (None, Some(_)) => {
                        self.results.regions.remove(id);
                    }
                    (None, None) => {}
                }
            }
        } else {
            self.results = collect_results(&resolved, values, diagnostics);
        }
        self.implicit_out = implicit_out;
        self.resolved = Some(resolved);
        self.graph = Some(graph);
        self.signatures = (!env.cancelled() && !transient_error).then_some(signatures);
    }
}
