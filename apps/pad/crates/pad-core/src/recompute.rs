//! B1 위상 순서의 읽기 의미를 보존하며 독립 계층을 병렬 평가한다.

use crate::{
    DependencyGraph, DocDiagnostic, Document, Environment, Evaluation, KindJob, ResolvedDocument,
    UserFunction, Value, build_graph, evaluate, resolve_document, value::error,
};
use pad_parse::Name;
use pad_units::UnitTable;
use petgraph::{Direction::Incoming, graph::NodeIndex};
use rayon::prelude::*;
use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

/// 문서 밖 입력·함수·취소만 제공한다. 문서 정의는 문서 환경이 우선한다.
pub trait DocEnv: Environment {}
impl<T: Environment + ?Sized> DocEnv for T {}

#[derive(Clone, Debug, Default)]
pub struct DocResults {
    /// calc_on인 Math만 포함한다. Text·Unknown·계산 끈 영역은 항목이 없다.
    pub regions: BTreeMap<String, Evaluation>,
    pub diagnostics: Vec<DocDiagnostic>,
}

impl DocResults {
    /// hidden_if 조건 결과(섹션 id → 참이면 숨김). 숨김·접힘은 계산에 영향을 주지 않는다.
    /// 증분 Engine::results() 에도 같은 함수를 쓴다. 저장된 표시 캐시가 없으므로 undo 뒤에도 묵지 않는다.
    /// 조건 오류는 그 섹션의 오류 값으로 반환하며 본문 결과를 덮지 않는다.
    pub fn hidden_if_results(
        &self,
        doc: &Document,
        env: &dyn DocEnv,
        units: &UnitTable,
    ) -> BTreeMap<String, Evaluation> {
        let resolved = resolve_document(doc, units);
        let values: Vec<_> = resolved
            .regions
            .iter()
            .map(|r| self.regions.get(&r.id).cloned())
            .collect();
        resolved
            .hidden_if
            .iter()
            .map(|condition| {
                let region_env = RegionEnv {
                    base: env,
                    resolved: &resolved,
                    scope: condition.scope,
                    position: condition.position,
                    values: &values,
                    units,
                };
                let value = catch_unwind(AssertUnwindSafe(|| match &condition.source {
                    Ok(source) => match evaluate(source, &region_env, units).value.truth() {
                        Ok(hidden) => Value::Bool(hidden),
                        Err(value) => value,
                    },
                    Err(e) => error("parse_error", e.to_string()),
                }))
                .unwrap_or_else(|_| {
                    error("evaluation_panic", "숨김 조건 평가 중 패닉이 발생했습니다")
                });
                (
                    condition.section.clone(),
                    with_origin(value.into(), &condition.section),
                )
            })
            .collect()
    }
}

const CODE_BLOCKED: &str = "신뢰하지 않은 문서의 코드 영역은 실행하지 않습니다";

struct RegionEnv<'a> {
    base: &'a dyn Environment,
    resolved: &'a ResolvedDocument,
    scope: usize,
    position: usize,
    values: &'a [Option<Evaluation>],
    units: &'a UnitTable,
}

/// 영역 `index` 의 평가 환경으로 `f` 를 돈다 — 문서 밖에서(그래프 프레임 등) 영역 식을 그 영역의 이름 범위로 평가할 때 쓴다.
/// `values` 는 영역 순서의 직전 결과다.
pub(crate) fn with_region_env<T>(
    resolved: &ResolvedDocument,
    index: usize,
    values: &[Option<Evaluation>],
    env: &dyn Environment,
    units: &UnitTable,
    f: impl FnOnce(&dyn Environment) -> T,
) -> T {
    f(&RegionEnv { base: env, resolved, scope: resolved.regions[index].scope, position: index, values, units })
}

impl RegionEnv<'_> {
    /// 이 영역의 식에 글 상수 경로로 적힌 파일 요청인가(영역 서명·호스트 읽기 목록과 같은 `requests_of`). 식으로 만든 경로는 읽지도 쓰지도 않는다.
    fn declares(&self, request: &crate::files::FileRequest) -> bool {
        let source = self.resolved.regions.get(self.position).and_then(|r| r.source.as_ref()?.as_ref().ok());
        source.is_some_and(|s| crate::files::requests_of(s).contains(request))
    }

    /// `program:` 이름 공간의 함수 값을 부른다: `program:solve:F` → solve 블록, `program:f` → program 영역.
    /// 같은 이름이 여럿이면 이 영역에서 보이는 정의를 먼저 고른다.
    fn call_hosted(&self, name: &str, args: &[Value]) -> Option<Value> {
        use crate::{KindJob, regions::{program, solve}};
        if !self.code_allowed() {
            return name.starts_with(program::HOST_PREFIX).then(|| error("unsupported", CODE_BLOCKED));
        }
        let (is_solve, fname) = match name.strip_prefix(solve::HOST_PREFIX) {
            Some(n) => (true, n),
            None => (false, name.strip_prefix(program::HOST_PREFIX)?),
        };
        let defines = |r: &crate::ResolvedRegion| {
            let kind_ok = matches!((&r.kind, is_solve), (Some(KindJob::Solve { .. }), true) | (Some(KindJob::Program(_)), false));
            kind_ok.then(|| r.deps.defines.iter().filter(|d| d.to_string() == fname).cloned().collect::<Vec<_>>())
        };
        let visible = |i: usize, names: &[Name]| names.iter().any(|n| self.resolved.visible(self.scope, self.position, n).is_some_and(|b| b.definitions.contains(&i)));
        let all: Vec<_> = (self.resolved.regions.iter().enumerate())
            .filter_map(|(i, r)| Some((i, r, defines(r)?)))
            .filter(|(_, _, n)| !n.is_empty())
            .collect();
        let (_, region, _) = all.iter().find(|(i, _, n)| visible(*i, n)).or_else(|| all.first())?;
        Some(match region.kind.as_ref()? {
            KindJob::Program(spec) => program::call(spec, args, self, self.units),
            KindJob::Solve { spec, lines: Some(lines) } => solve::call(spec, lines, args, self, self.units),
            KindJob::Solve { .. } => error("section_not_found", "연결된 solve 구역이 없습니다"),
            KindJob::Mechanism(_) | KindJob::Image(_) | KindJob::Verify(_) | KindJob::Drawing(_) | KindJob::Include { .. } | KindJob::Frozen(_) | KindJob::Sheet(_) | KindJob::Table { .. } | KindJob::TableColumn(_) => return None,
        })
    }
}

impl Environment for RegionEnv<'_> {
    fn code_allowed(&self) -> bool {
        self.base.code_allowed()
    }

    fn host_call(&self, name: &str, args: &[Value]) -> Option<Value> {
        self.call_hosted(name, args).or_else(|| self.base.host_call(name, args))
    }

    fn cancelled(&self) -> bool {
        self.base.cancelled()
    }

    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        self.base.selector()
    }

    fn symbolic(&self) -> Option<&dyn crate::SymbolicEngine> {
        self.base.symbolic()
    }

    fn userfunc(&self) -> Option<&dyn crate::UserFuncEngine> {
        self.base.userfunc()
    }

    fn file(&self, kind: crate::files::FileKind, path: &str) -> Option<Arc<crate::files::LoadedFile>> {
        self.declares(&crate::files::FileRequest::Read(crate::files::FileKey { kind, path: path.to_owned() }))
            .then(|| self.resolved.files.get(kind, path))
            .flatten()
    }

    fn file_write(&self, kind: crate::files::FileKind, path: &str, data: crate::files::FileValue) -> Result<(), String> {
        let key = crate::files::FileKey { kind, path: path.to_owned() };
        if !self.declares(&crate::files::FileRequest::Write(key.clone())) {
            return Err("파일 쓰기 함수는 이 식 영역에 직접, 경로를 글 상수로 적어야 합니다(사용자 함수·프로그램 안에서는 쓰지 않습니다)".into());
        }
        let region = self.resolved.regions.get(self.position).map_or("", |r| r.id.as_str());
        self.resolved.files.write(region, key, data)
    }

    fn lookup(&self, name: &Name) -> Option<Value> {
        if let Some(binding) = self.resolved.visible(self.scope, self.position, name) {
            if binding.ambiguous {
                return Some(error(
                    "ambiguous_name",
                    format!("형제 단계 섹션의 내보냄이 모호합니다: {name}"),
                ));
            }
            return Some(
                binding
                    .definitions
                    .iter()
                    .find_map(|&d| {
                        self.values[d].as_ref().map(|e| match self.resolved.regions[d].kind {
                            // 시트 영역 하나가 이름 여러 개를 정의한다 — 영역 값에서 이 이름의 범위 값을 꺼낸다.
                            Some(KindJob::Sheet(_)) => crate::regions::sheet::name_value(&e.value, &name.to_string()),
                            // 도면 영역 하나가 이름 여러 개(exports)를 정의한다 — 영역 값에서 이 이름의 측정값을 꺼낸다.
                            Some(KindJob::Drawing(_)) => crate::regions::drawing::name_value(&e.value, &name.to_string()),
                            _ => e.value.clone(),
                        })
                    })
                    .unwrap_or_else(|| {
                        error("undefined_name", format!("아직 계산되지 않은 정의: {name}"))
                    }),
            );
        }
        if self.resolved.options != crate::CalcOptions::default()
            && let Some(v) = self.resolved.options.system_value(&name.to_string())
        {
            return Some(Value::number(v));
        }
        self.base.lookup(name)
    }

    fn function(&self, name: &Name) -> Option<Arc<UserFunction>> {
        if self
            .resolved
            .visible(self.scope, self.position, name)
            .is_some()
        {
            return None;
        }
        self.base.function(name)
    }
}

fn with_origin(mut result: Evaluation, region_id: &str) -> Evaluation {
    if let Value::Error { origin, .. } = &mut result.value {
        origin.get_or_insert_with(|| region_id.to_owned());
    }
    result
}

/// 해소 진단에 순환 진단을 더한 문서 진단. 증분 엔진과 전체 평가가 같은 목록을 쓴다.
pub(crate) fn diagnostics_of(
    resolved: &ResolvedDocument,
    graph: &DependencyGraph,
) -> Vec<DocDiagnostic> {
    let mut diagnostics = resolved.diagnostics.clone();
    diagnostics.extend(graph.cycles.iter().map(|cycle| {
        DocDiagnostic::Cycle {
            regions: cycle
                .iter()
                .map(|&i| resolved.regions[i].id.clone())
                .collect(),
        }
    }));
    diagnostics
}

/// 진단 때문에 평가 없이 정해지는 오류 값. 뒤의 진단이 앞의 것을 덮는다.
pub(crate) fn preset_values(
    resolved: &ResolvedDocument,
    diagnostics: &[DocDiagnostic],
) -> Vec<Option<Evaluation>> {
    let mut values: Vec<Option<Evaluation>> = vec![None; resolved.regions.len()];
    for diagnostic in diagnostics {
        let (regions, code, msg) = match diagnostic {
            DocDiagnostic::DuplicateName { name, regions, .. } => (
                regions,
                "duplicate_name",
                format!(
                    "같은 범위에 이름 {name}이 중복됩니다: {}",
                    regions.join(", ")
                ),
            ),
            DocDiagnostic::Cycle { regions } => (
                regions,
                "cycle",
                format!("순환 의존 영역: {}", regions.join(", ")),
            ),
            DocDiagnostic::AmbiguousName {
                name,
                definitions,
                regions,
            } => (
                regions,
                "ambiguous_name",
                format!(
                    "형제 단계 섹션의 이름 {name}이 모호합니다: {}",
                    definitions.join(", ")
                ),
            ),
        };
        for (index, region) in resolved.regions.iter().enumerate() {
            if regions.contains(&region.id) {
                values[index] = Some(with_origin(error(code, &msg).into(), &region.id));
            }
        }
    }
    values
}

/// build_graph의 incoming 변 전체(uses·calls·implicit_range_reads)를 그대로 전개한다.
/// 암묵 읽기는 B1 관측 순서를 보존하는 추가 제약이다. 뒤 정의의 암묵 읽기는
/// 읽는 영역 → 뒤 정의의 반의존으로 둬야 앞 계층에서 뒤 값이 미리 채워지지 않는다.
fn evaluation_layers(resolved: &ResolvedDocument, graph: &DependencyGraph) -> Vec<Vec<usize>> {
    let mut positions = vec![None; resolved.regions.len()];
    for (position, &index) in graph.order.iter().enumerate() {
        positions[index] = Some(position);
    }
    let mut predecessors = vec![Vec::new(); resolved.regions.len()];
    for &index in &graph.order {
        predecessors[index].extend(
            graph
                .graph
                .neighbors_directed(NodeIndex::new(index), Incoming)
                .filter_map(|node| graph.graph.node_weight(node).copied())
                .filter(|&from| positions[from].is_some()),
        );
        for binding in crate::engine::implicit_reads(resolved, index, &resolved.regions[index]) {
            for &definition in &binding.definitions {
                match (positions[definition], positions[index]) {
                    (Some(a), Some(b)) if a < b => predecessors[index].push(definition),
                    (Some(a), Some(b)) if a > b => predecessors[definition].push(index),
                    _ => {}
                }
            }
        }
    }
    let mut depths = vec![0; resolved.regions.len()];
    let mut layers: Vec<Vec<usize>> = Vec::new();
    for &index in &graph.order {
        let depth = predecessors[index]
            .iter()
            .map(|&p| depths[p] + 1)
            .max()
            .unwrap_or(0);
        depths[index] = depth;
        if layers.len() <= depth {
            layers.resize_with(depth + 1, Vec::new);
        }
        layers[depth].push(index);
    }
    layers
}

fn evaluate_region(
    resolved: &ResolvedDocument,
    index: usize,
    values: &[Option<Evaluation>],
    env: &dyn Environment,
    units: &UnitTable,
) -> Evaluation {
    let region = &resolved.regions[index];
    resolved.files.clear_region(&region.id);
    let result = catch_unwind(AssertUnwindSafe(|| {
        if !region.supported {
            error("unsupported", "Solve 구역의 수식은 solve 영역이 읽습니다(일반 수식으로는 평가하지 않음)").into()
        } else {
            let region_env = RegionEnv {
                base: env,
                resolved,
                scope: region.scope,
                position: index,
                values,
                units,
            };
            if let Some(job) = &region.block {
                return crate::regions::block::evaluate_block(job, &region_env, units);
            }
            match (&region.selector, &region.kind, &region.source) {
                (Some(job), _, _) => crate::selector::evaluate_selector(job, &region_env, units),
                (None, Some(KindJob::Program(_)), _) if !env.code_allowed() => error("unsupported", CODE_BLOCKED).into(),
                (None, Some(KindJob::Program(spec)), _) => crate::regions::program::evaluate_program(spec, &region_env, units),
                (None, Some(KindJob::Mechanism(spec)), _) => crate::regions::mechanism::evaluate_mechanism(spec, &region_env, units),
                (None, Some(KindJob::Image(spec)), _) => crate::regions::image::evaluate_image(spec, &region_env, units),
                (None, Some(KindJob::Verify(spec)), _) => crate::regions::verify::evaluate_verify(spec, &region_env, units),
                (None, Some(KindJob::Drawing(spec)), _) => crate::regions::drawing::evaluate_drawing(spec, &region_env, units),
                (None, Some(KindJob::Include { problem: Some(msg), .. }), _) => error("include", msg).into(),
                (None, Some(KindJob::Include { lines, .. }), _) => Value::Str(crate::SharedString::from(format!("정의 {lines}줄을 가져왔습니다"))).into(),
                (None, Some(KindJob::Frozen(spec)), _) => crate::regions::frozen::evaluate(spec, units),
                (None, Some(KindJob::Sheet(spec)), _) => crate::regions::sheet::evaluate(spec, &region_env, units),
                (None, Some(KindJob::TableColumn(job)), _) => crate::regions::table::evaluate_table_column(job, &region_env, units),
                // 열 노드는 그래프 변으로 이 영역보다 먼저 계산돼 있다(`table::node_name`).
                (None, Some(KindJob::Table { columns, rows, .. }), _) => {
                    let columns = columns.iter().map(|&i| values[i].clone().unwrap_or_else(|| error("undefined_name", "아직 계산되지 않은 열입니다").into())).collect();
                    crate::regions::table::evaluate_table(columns, *rows)
                }
                (None, Some(KindJob::Solve { spec, lines: Some(lines) }), _) => {
                    crate::regions::solve::evaluate_solve(spec, lines, &region_env, units)
                }
                (None, Some(KindJob::Solve { .. }), _) => error("section_not_found", "section 키가 가리키는 구역이 문서에 없습니다").into(),
                (None, None, Some(Ok(source))) => {
                    let mut result = evaluate(source, &region_env, units);
                    if region.show_steps && !result.value.is_error() {
                        result.steps = crate::steps::steps_text(source, &region_env, units);
                    }
                    result
                }
                (None, None, Some(Err(e))) => error("parse_error", e.to_string()).into(),
                (None, None, None) => error("unsupported", "계산할 수식이 없습니다").into(),
            }
        }
    }))
    .unwrap_or_else(|_| error("evaluation_panic", "영역 평가 중 패닉이 발생했습니다").into());
    with_origin(result, &region.id)
}

fn region_result(
    resolved: &ResolvedDocument,
    index: usize,
    values: &[Option<Evaluation>],
    dirty: &[bool],
    cached: &[Option<Evaluation>],
    env: &dyn Environment,
    units: &UnitTable,
) -> Option<Evaluation> {
    if values[index].is_some() {
        return None;
    }
    if !dirty[index] {
        return cached.get(index).cloned().flatten();
    }
    resolved.regions[index]
        .calc_on
        .then(|| evaluate_region(resolved, index, values, env, units))
}

/// 계층의 입력은 불변 공유하고 결과는 수집 후 영역 인덱스 순으로 반영한다.
/// 비더티 캐시도 해당 계층에서만 채워 B1의 "아직 미계산" 관측을 보존한다.
pub(crate) fn evaluate_dirty(
    resolved: &ResolvedDocument,
    graph: &DependencyGraph,
    values: &mut [Option<Evaluation>],
    dirty: &[bool],
    cached: &mut [Option<Evaluation>],
    env_base: &dyn DocEnv,
    units: &UnitTable,
) {
    if let Some(env) = env_base.parallel_environment() {
        for layer in evaluation_layers(resolved, graph) {
            if !layer.iter().any(|&index| dirty[index]) {
                // 평가할 영역이 없는 계층은 병렬 분배 없이 캐시 값만 옮긴다(region_result 의 비더티 분기와 같다).
                for index in layer {
                    if values[index].is_none() {
                        values[index] = cached.get_mut(index).and_then(Option::take);
                    }
                }
                continue;
            }
            let cached: &[Option<Evaluation>] = cached;
            let mut results: Vec<_> = layer
                .par_iter()
                .filter_map(|&index| {
                    region_result(resolved, index, values, dirty, cached, env, units)
                        .map(|result| (index, result))
                })
                .collect();
            results.sort_unstable_by_key(|(index, _)| *index);
            for (index, result) in results {
                values[index] = Some(result);
            }
        }
    } else {
        // Sync를 약속하지 않은 기존 환경은 B1 순서로 실행한다(관측 가능한 조회 순서 포함).
        for &index in &graph.order {
            if let Some(result) =
                region_result(resolved, index, values, dirty, &*cached, env_base, units)
            {
                values[index] = Some(result);
            }
        }
    }
}

pub(crate) fn collect_results(
    resolved: &ResolvedDocument,
    values: Vec<Option<Evaluation>>,
    diagnostics: Vec<DocDiagnostic>,
) -> DocResults {
    let regions = resolved
        .regions
        .iter()
        .zip(values)
        .filter_map(|(region, result)| result.map(|result| (region.id.clone(), result)))
        .collect();
    DocResults {
        regions,
        diagnostics,
    }
}

/// 모든 활성 Math를 평가한다. 영역 id는 문서 안에서 유일해야 한다.
pub fn evaluate_document(doc: &Document, env_base: &dyn DocEnv, units: &UnitTable) -> DocResults {
    let resolved = resolve_document(doc, units);
    let graph = build_graph(&resolved);
    let diagnostics = diagnostics_of(&resolved, &graph);
    let mut values = preset_values(&resolved, &diagnostics);
    let dirty = vec![true; resolved.regions.len()];
    evaluate_dirty(
        &resolved,
        &graph,
        &mut values,
        &dirty,
        &mut [],
        env_base,
        units,
    );
    collect_results(&resolved, values, diagnostics)
}

#[cfg(test)]
mod section_tests {
    use super::*;
    use crate::{Area, EditOp, Engine, Region, RegionBody, Section, SectionKind};
    struct Empty;
    impl Environment for Empty {
        fn lookup(&self, _: &Name) -> Option<Value> {
            None
        }
    }

    fn math(id: &str, text: &str) -> Region {
        Region {
            id: id.into(),
            body: RegionBody::Math {
                source: text.into(),
            },
            ..Region::default()
        }
    }
    fn document(condition: &str) -> Document {
        Document {
            sections: vec![Section {
                id: "parent".into(),
                regions: vec![math("input", "x := 2")],
                children: vec![Section {
                    id: "hidden".into(),
                    kind: SectionKind::HiddenIf(condition.into()),
                    regions: vec![math("inside", "x + 3")],
                    ..Section::default()
                }],
                ..Section::default()
            }],
            ..Document::default()
        }
    }
    fn bool_result(results: &BTreeMap<String, Evaluation>, expected: bool) {
        assert!(
            matches!(results.get("hidden").map(|r| &r.value), Some(Value::Bool(v)) if *v == expected)
        );
    }

    #[test]
    fn regression_hidden_if_uses_scope_and_keeps_body_calculating() {
        let doc = document("x > 1");
        let units = UnitTable::builtin();
        let results = evaluate_document(&doc, &Empty, &units);
        assert!(!results.regions["inside"].value.is_error());
        bool_result(&results.hidden_if_results(&doc, &Empty, &units), true);
        let resolved = resolve_document(&doc, &units);
        assert!(resolved.names["x"].uses.contains(&"hidden".to_owned()));
    }

    #[test]
    fn edge_hidden_condition_errors_keep_origin_and_body_results() {
        let units = UnitTable::builtin();
        for (condition, code) in [
            ("(", "parse_error"),
            ("missing", "undefined_name"),
            ("\"text\"", "type_error"),
        ] {
            let doc = document(condition);
            let results = evaluate_document(&doc, &Empty, &units);
            assert!(!results.regions["inside"].value.is_error());
            let hidden = results.hidden_if_results(&doc, &Empty, &units);
            assert!(
                matches!(&hidden["hidden"].value, Value::Error { code:c, origin:Some(origin), .. }
                if c == code && origin == "hidden"),
                "{condition}: {:?}",
                hidden["hidden"]
            );
        }
    }

    #[test]
    fn regression_hidden_condition_tracks_incremental_edits_undo_and_kind()
    -> Result<(), crate::EditError> {
        let units = UnitTable::builtin();
        let mut engine = Engine::new(document("x > 1"));
        engine.recompute_all(&Empty, &units);
        bool_result(
            &engine
                .results()
                .hidden_if_results(engine.document(), &Empty, &units),
            true,
        );
        engine.apply(
            EditOp::SetSource {
                region: "input".into(),
                source: "x := 0".into(),
            },
            &Empty,
            &units,
        )?;
        bool_result(
            &engine
                .results()
                .hidden_if_results(engine.document(), &Empty, &units),
            false,
        );
        assert!(engine.undo(&Empty, &units).is_some());
        bool_result(
            &engine
                .results()
                .hidden_if_results(engine.document(), &Empty, &units),
            true,
        );
        engine.apply(
            EditOp::SetSectionKind {
                section: "hidden".into(),
                kind: SectionKind::Flow,
            },
            &Empty,
            &units,
        )?;
        assert!(
            engine
                .results()
                .hidden_if_results(engine.document(), &Empty, &units)
                .is_empty()
        );
        Ok(())
    }

    #[test]
    fn regression_area_calc_off_excludes_nested_definitions_and_undo_restores()
    -> Result<(), crate::EditError> {
        let units = UnitTable::builtin();
        let mut engine = Engine::new(document("x > 1"));
        engine.recompute_all(&Empty, &units);
        engine.apply(
            EditOp::SetArea {
                section: "parent".into(),
                area: Area {
                    calc_off: true,
                    ..Area::default()
                },
            },
            &Empty,
            &units,
        )?;
        assert!(engine.results().regions.is_empty());
        assert!(resolve_document(engine.document(), &units).names.is_empty());
        assert!(
            engine
                .results()
                .hidden_if_results(engine.document(), &Empty, &units)
                .is_empty()
        );
        assert!(engine.undo(&Empty, &units).is_some());
        assert_eq!(engine.results().regions.len(), 2);
        Ok(())
    }

    #[test]
    fn edge_collapsed_and_protected_sections_still_calculate() {
        let units = UnitTable::builtin();
        let mut doc = document("0");
        doc.sections[0].area = Area {
            collapsed: true,
            protected: true,
            calc_off: false,
        };
        let results = evaluate_document(&doc, &Empty, &units);
        assert_eq!(results.regions.len(), 2);
        bool_result(&results.hidden_if_results(&doc, &Empty, &units), false);
    }
}
