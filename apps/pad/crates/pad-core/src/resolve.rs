//! 섹션 경로 범위·단계 섹션의 정의 버전·이름 역색인.

use crate::regions::block::{self, BlockJob};
use crate::regions::include::{self, Loads};
use crate::{Document, RawSpec, Region, RegionBody, Section, SectionKind, SelectorJob};
use std::borrow::Cow;
use pad_parse::{Deps, Expr, Kind, Name, Piece, Source, Stmt, deps, parse};
use pad_units::UnitTable;
use std::collections::{BTreeMap, BTreeSet};

pub type SectionPath = Vec<String>;

#[derive(Clone, Debug, PartialEq)]
pub enum DocDiagnostic {
    DuplicateName {
        scope: SectionPath,
        name: Name,
        regions: Vec<String>,
    },
    AmbiguousName {
        name: Name,
        definitions: Vec<String>,
        /// 모호한 이름을 실제로 사용하는 영역만 오류로 표시한다.
        regions: Vec<String>,
    },
    Cycle {
        regions: Vec<String>,
    },
}

#[derive(Clone, Debug)]
pub struct Definition {
    pub name: Name,
    /// ResolvedDocument::regions의 인덱스. 내보낸 이름도 원 정의를 가리킨다.
    pub region: usize,
    /// 단계 섹션이 부모에 내보낸 별칭. 자기 안으로 되돌아가 보이지 않는다.
    pub exported_from: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct Scope {
    pub path: SectionPath,
    pub parent: Option<usize>,
    pub sequential: bool,
    pub definitions: Vec<Definition>,
    /// `Name::to_string()` → `definitions` 안 인덱스(정의 순서). 이름 해소가 범위를 통째로 훑지 않게 한다.
    /// 완전 일치(조각 비교)는 후보에서 다시 거른다.
    pub index: BTreeMap<String, Vec<usize>>,
}

#[derive(Clone, Debug)]
pub struct ResolvedName {
    pub name: Name,
    /// 중복 정의는 하나를 임의로 선택하지 않고 모두 유지한다.
    pub definitions: Vec<usize>,
    /// 형제 Sequential 내보냄 후보를 하나로 해소할 수 없는 이름.
    pub ambiguous: bool,
}

#[derive(Clone, Debug)]
pub struct ResolvedRegion {
    pub id: String,
    pub scope: usize,
    pub calc_on: bool,
    pub show_steps: bool,
    pub supported: bool,
    pub source: Option<Result<Source, pad_parse::Error>>,
    pub deps: Deps,
    pub global: bool,
    /// 셀렉터 영역이면 평가 작업. `source` 는 의존 추출용 합성 문장이고 평가는 이 작업이 한다.
    pub selector: Option<SelectorJob>,
    /// program·solve·mechanism 영역이면 평가 작업(`source` 는 없고 `deps` 는 종류 모듈의 defines·reads 에서 온다).
    pub kind: Option<KindJob>,
    /// block 영역(계산 켠 것)이면 평가 작업(W6-1 P2-B1). `source`·`kind` 는 없고 `deps` 는 `block_deps` 에서 온다.
    pub block: Option<BlockJob>,
}

/// 식이 아닌 영역 종류의 평가 작업(P3 통합).
#[derive(Clone, Debug)]
pub enum KindJob {
    Program(RawSpec),
    Mechanism(RawSpec),
    /// 그림 영역: 선택식(`select`)이 있으면 평가해 자산 id 글을 값으로 낸다(`regions::image::evaluate_image`). 선택식이 읽는 이름이 의존이다.
    Image(RawSpec),
    /// 검증 블록: 비교 대상·기준값·허용치 식을 평가해 통과/실패/미지원 레코드를 낸다(`regions::verify::evaluate_verify`). 식이 읽는 이름이 의존이다.
    Verify(RawSpec),
    /// 도면 영역(P3 구속 드래프팅): 식 평가 + 구속 풀이. `exports` 의 키가 정의하는 이름이고 값은 `regions::drawing::results` 가 꺼내는 Record 다.
    Drawing(RawSpec),
    /// `lines` 는 연결된 solve 구역의 수식 글. 구역을 못 찾았으면 None(평가는 오류 값).
    Solve { spec: RawSpec, lines: Option<Vec<String>> },
    /// include 영역(W6 통합 2단계). 가져온 정의는 이 영역 바로 뒤에 `<id>#<i>` 수식 영역으로 풀려 있다(`lines` 개). `problem` 은 그 영역의 오류(읽기·순환·깊이·본문).
    Include { problem: Option<String>, lines: usize },
    /// 배포용 사본의 정적 영역: 저장된 값이 정의한 이름을 아래 영역이 읽는다.
    Frozen(RawSpec),
    /// 시트 영역(W8-1): `names` 의 키가 정의하는 이름이고, 값은 칸별 결과를 담은 Record(`regions::sheet::results`)다.
    Sheet(RawSpec),
    /// 표 영역(W8 표 연결): 열 노드 `columns`(영역 인덱스)의 결과를 모은다. 칸 계산은 열 노드가 하고 이 영역은 그 뒤에 온다. `rows` 는 칸별 결과가 없는 열(진단 오류)을 채울 행 수.
    Table { id: String, columns: Vec<usize>, rows: usize },
    /// 표 열 노드: 표 영역 뒤에 `<표 id>#<순번>` 가상 영역으로 풀려 열 이름 하나를 정의한다(D1·D7 — 열마다 마디라 열끼리·문서 영역과 의존 순서로 풀리고 순환은 그 열만 오류).
    TableColumn(Box<crate::regions::table::Job>),
}

/// 풀린 include 정의 영역의 id(`<영역 id>#<순번>`) — 문서에는 없고 해소 때만 생긴다.
pub fn include_line_id(region: &str, index: usize) -> String {
    format!("{region}#{index}")
}

fn names_of(texts: Vec<String>) -> Vec<Name> {
    texts
        .iter()
        .filter_map(|t| match parse(t, Kind::Fragment) {
            Ok(Source::Fragment(Expr::Ident(n))) => Some(n),
            _ => None,
        })
        .collect()
}

fn kind_job(region: &Region, section: &Section, by_id: &BTreeMap<&str, &Section>, include_lines: &Result<Vec<String>, String>) -> Option<KindJob> {
    Some(match &region.body {
        RegionBody::Frozen(s) => KindJob::Frozen(s.clone()),
        RegionBody::Sheet(s) => KindJob::Sheet(s.clone()),
        RegionBody::Table(s) => KindJob::Table { id: region.id.clone(), columns: Vec::new(), rows: s.cells.len() },
        RegionBody::Include(_) => match include_lines {
            Ok(lines) => KindJob::Include { problem: None, lines: lines.len() },
            Err(e) => KindJob::Include { problem: Some(e.clone()), lines: 0 },
        },
        RegionBody::Program(s) => KindJob::Program(s.clone()),
        RegionBody::Mechanism(s) => KindJob::Mechanism(s.clone()),
        RegionBody::Image(s) => KindJob::Image(s.clone()),
        RegionBody::Verify(s) => KindJob::Verify(s.clone()),
        RegionBody::Drawing(s) => KindJob::Drawing(s.clone()),
        RegionBody::Solve(s) => {
            let target = match s.get("section").and_then(|v| serde_json::from_str::<String>(v).ok()) {
                Some(id) => by_id.get(id.as_str()).copied(),
                None => Some(section),
            };
            KindJob::Solve { spec: s.clone(), lines: target.map(crate::regions::solve::section_lines) }
        }
        _ => return None,
    })
}

/// 종류 모듈의 defines·reads 로 만든 의존. 읽는 이름은 `uses` 와 `calls` 에 모두 둔다 — 함수 호출인지 알 수 없어,
/// 호출한 함수의 자유변수를 따라가는 암묵 읽기(engine.rs)가 놓치지 않게 하려는 것이다(더티가 넓어질 뿐 값은 같다).
/// solve 는 구역 줄이 읽는 이름도 더하되 구역 안에서 정의한 이름(가정값·구역 함수)은 뺀다.
// shortcut: 구역 줄 순서를 보지 않고 구역 안 정의를 통째로 뺀다(정의 앞에서 읽은 같은 이름의 바깥 값은 놓침).
fn kind_deps(job: &KindJob, is_unit: &dyn Fn(&str) -> bool) -> Deps {
    use crate::regions::{math, mechanism, program, solve};
    let (defines, mut reads) = match job {
        KindJob::Program(s) => (program::defines(s), program::reads(s)),
        KindJob::Mechanism(s) => (Vec::new(), mechanism::reads(s)),
        KindJob::Image(s) => (Vec::new(), crate::regions::image::reads(s)),
        KindJob::Verify(s) => (Vec::new(), crate::regions::verify::reads(s, is_unit)),
        KindJob::Drawing(s) => (crate::regions::drawing::defines(s), crate::regions::drawing::reads(s, is_unit)),
        KindJob::Include { .. } => (Vec::new(), Vec::new()),
        KindJob::Frozen(s) => (crate::regions::frozen::defines(s), Vec::new()),
        KindJob::Sheet(s) => (crate::regions::sheet::defines(s), crate::regions::sheet::reads(s, is_unit)),
        KindJob::TableColumn(job) => {
            return job.dependencies(&|n| is_unit(&n.to_string()));
        }
        KindJob::Table { id, columns, .. } => {
            let uses = (0..columns.len()).map(|c| crate::regions::table::node_name(id, c)).collect();
            return Deps { uses, ..Deps::default() };
        }
        KindJob::Solve { spec, lines } => {
            let mut reads = solve::reads(spec, is_unit);
            let mut local = Vec::new();
            for line in lines.iter().flatten() {
                let (d, r) = math::names(line, is_unit);
                local.extend(d);
                reads.extend(r);
            }
            reads.retain(|n| !local.contains(n));
            (solve::defines(spec, is_unit), reads)
        }
    };
    let mut seen: Vec<String> = Vec::new();
    reads.retain(|n| {
        let fresh = !seen.contains(n);
        seen.push(n.clone());
        fresh
    });
    let reads = names_of(reads);
    Deps { defines: names_of(defines), uses: reads.clone(), calls: reads, ..Deps::default() }
}

/// 블록 인스턴스의 평가 작업. 정의 구역·입력 이름·영역 id 검사는 여기서(순환은 모든 영역을 모은 뒤 `mark_block_cycles`).
fn block_job(id: &str, spec: &RawSpec, by_id: &BTreeMap<&str, &Section>) -> BlockJob {
    let failed = |def: String, inputs, lines, code, msg: String| BlockJob { def, inputs, lines, problem: Some((code, msg)) };
    let parsed = match block::parse_spec(spec) {
        Ok(p) => p,
        Err(msg) => return failed(String::new(), Vec::new(), Vec::new(), "block_spec", msg),
    };
    let Some(section) = by_id.get(parsed.def.as_str()) else {
        let msg = format!("블록 정의 구역 '{}' 이 문서에 없습니다", parsed.def);
        return failed(parsed.def, parsed.inputs, Vec::new(), "block_def_missing", msg);
    };
    let lines = crate::regions::solve::section_lines(section);
    let defined = block::value_names(&lines);
    let problem = if names_of(vec![id.to_owned()]).first().is_none_or(|n| n.to_string() != id) {
        Some(("invalid_name", format!("영역 id '{id}' 는 결과 이름(식별자)이 될 수 없습니다")))
    } else {
        parsed
            .inputs
            .iter()
            .find(|(name, _)| !defined.iter().any(|d| d.to_string() == *name))
            .map(|(name, _)| ("block_input_name", format!("정의 구역 '{}' 에 값으로 정의된 이름 '{name}' 이 없습니다 — 입력 이름을 확인하세요", parsed.def)))
    };
    BlockJob { def: parsed.def, inputs: parsed.inputs, lines, problem }
}

/// 인스턴스 의존: 정의하는 이름 = 영역 id, 읽는 이름 = 입력 식이 읽는 이름(인스턴스 자리 범위) + 정의 줄이 읽는 이름에서 정의 줄 안 이름을 뺀 것.
// shortcut: 정의 줄 순서를 보지 않고 줄 안 정의를 통째로 뺀다(정의 앞에서 읽은 같은 이름의 바깥 값은 놓침, solve 구역과 같은 한계).
fn block_deps(id: &str, job: &BlockJob, is_unit: &dyn Fn(&str) -> bool) -> Deps {
    use crate::regions::math;
    let mut reads: Vec<String> = Vec::new();
    for (_, text) in &job.inputs {
        reads.extend(math::names(text, is_unit).1);
    }
    let (mut local, mut line_reads) = (Vec::new(), Vec::new());
    for line in &job.lines {
        let (d, r) = math::names(line, is_unit);
        local.extend(d);
        line_reads.extend(r);
    }
    line_reads.retain(|n| !local.contains(n));
    reads.extend(line_reads);
    let mut seen: Vec<String> = Vec::new();
    reads.retain(|n| {
        let fresh = !seen.contains(n);
        seen.push(n.clone());
        fresh
    });
    let defines = if job.problem.as_ref().is_some_and(|(code, _)| *code == "invalid_name") { Vec::new() } else { names_of(vec![id.to_owned()]) };
    let reads = names_of(reads);
    Deps { defines, uses: reads.clone(), calls: reads, ..Deps::default() }
}

/// 정의 구역의 수식 영역 하나를 가리키는 가짜 이름. 인스턴스가 이 이름들을 읽으면 정의 줄이 바뀔 때(값·지문) 변을 타고 인스턴스가 다시 계산된다.
/// 문서의 루트 범위 정의로만 쓰고 `deps.defines` 에는 넣지 않는다(이름 목록·중복 진단에 나타나지 않음). `:` 가 있어 사용자 이름과 겹치지 않는다.
fn member_name(def: &str, region: &str) -> Name {
    Name(vec![Piece { sub: false, text: format!("block:{def}:{region}") }])
}

/// 순환: 인스턴스가 놓인 구역(또는 그 조상)이 곧 자기 정의이거나, 정의들이 서로의 구역 안에 인스턴스를 두어 되돌아오는 경우.
/// 정의 구역 A 아래에 정의 D 의 인스턴스가 있으면 A → D 변을 긋고, D 에서 인스턴스 자리(조상 포함) 중 하나로 닿으면 순환이다.
fn mark_block_cycles(scopes: &[Scope], regions: &mut [ResolvedRegion]) {
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for r in regions.iter() {
        if let Some(job) = r.block.as_ref().filter(|j| j.problem.as_ref().is_none_or(|(c, _)| *c != "block_spec" && *c != "block_def_missing")) {
            for section in &scopes[r.scope].path {
                edges.entry(section.clone()).or_default().insert(job.def.clone());
            }
        }
    }
    let reaches = |from: &str, targets: &[String]| {
        let (mut seen, mut stack) = (BTreeSet::new(), vec![from.to_owned()]);
        while let Some(at) = stack.pop() {
            if targets.contains(&at) {
                return true;
            }
            if seen.insert(at.clone()) {
                stack.extend(edges.get(&at).into_iter().flatten().cloned());
            }
        }
        false
    };
    for r in regions.iter_mut() {
        let Some(job) = r.block.as_mut().filter(|j| j.problem.as_ref().is_none_or(|(c, _)| *c != "block_spec" && *c != "block_def_missing")) else { continue };
        if reaches(&job.def, &scopes[r.scope].path) {
            job.problem = Some(("block_cycle", format!("블록 '{}' 의 인스턴스가 자기 정의 구역 안에 있습니다(순환)", job.def)));
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct NameReferences {
    pub definitions: Vec<String>,
    /// 함수 호출도 사용처에 포함한다. 미해소 이름도 보존한다.
    pub uses: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ResolvedDocument {
    /// 0번은 문서 루트, 나머지는 섹션 경로의 범위다.
    pub scopes: Vec<Scope>,
    /// Math 영역만 문서 순서(섹션 영역, 이어서 자손 섹션)로 둔다.
    pub regions: Vec<ResolvedRegion>,
    /// 키는 Name 전체의 정본 텍스트다. 해소 자체는 Name 조각 전체로 비교한다.
    pub names: BTreeMap<String, NameReferences>,
    pub diagnostics: Vec<DocDiagnostic>,
    /// 전체 정의의 고유 Name 등장 순서(범위 순, 정의 순). 키는 Name 텍스트이고 같은 텍스트의 서로 다른 Name 은 한 칸에 둔다.
    pub name_rank: BTreeMap<String, Vec<(Name, usize)>>,
    /// 조건부 숨김은 계산을 끄지 않는다. 조건은 섹션 입구의 어휘 범위에서 읽는다.
    pub hidden_if: Vec<HiddenCondition>,
    /// 호스트가 읽어 둔 파일(W7-6 파일 함수). 해소는 비워 두고, 엔진이 해소 직후 채운다.
    pub files: std::sync::Arc<crate::files::FileSet>,
    /// 문서 계산 옵션(`meta.calc_options` 의 TOL·CTOL). 환경 조회(`TOL`·`CTOL`)와 수치 함수 허용오차가 문서에 정의가 없을 때 이 값을 쓴다.
    pub options: crate::CalcOptions,
}

#[derive(Clone, Debug)]
pub struct HiddenCondition {
    pub section: String,
    pub scope: usize,
    pub position: usize,
    pub source: Result<Source, pad_parse::Error>,
    pub deps: Deps,
}

fn rank_of(name_rank: &BTreeMap<String, Vec<(Name, usize)>>, name: &Name) -> usize {
    name_rank
        .get(&name.to_string())
        .and_then(|bucket| bucket.iter().find(|(n, _)| n == name))
        .map_or(usize::MAX, |&(_, rank)| rank)
}

/// 이름이 단위인가: 단위 표에 있고 문서의 어느 범위도 정의하지 않은 이름만 단위다(문서가 정의한 `F`·`N` 은 단위 이름과 같아도 변수).
/// 표·검증·그래프 같은 영역 종류의 읽는 이름과 영역 보기(콘솔·앱)의 `reads` 가 같은 판정을 쓴다.
pub fn is_unit_name(units: &UnitTable, scopes: &[Scope], text: &str) -> bool {
    units.is_unit(text) && !scopes.iter().any(|s| s.index.contains_key(text))
}

impl ResolvedDocument {
    /// `position` 번 영역에서 `scope` 기준으로 `name` 이 가리키는 정의. 요청 시 해소한다.
    pub fn visible(&self, scope: usize, position: usize, name: &Name) -> Option<ResolvedName> {
        resolve_visible(&self.scopes, scope, position, name)
    }

    /// 문서 전체 Name 등장 순서.
    pub fn rank(&self, name: &Name) -> usize {
        rank_of(&self.name_rank, name)
    }

    /// 텍스트가 같은 이름(시스템 변수 등)의 보이는 바인딩. 등장 순서로 돌려준다.
    pub fn visible_text(&self, scope: usize, position: usize, text: &str) -> Vec<ResolvedName> {
        let mut names: Vec<&Name> = Vec::new();
        let mut at = Some(scope);
        while let Some(current) = at.and_then(|s| self.scopes.get(s)) {
            for definition in current
                .index
                .get(text)
                .into_iter()
                .flatten()
                .filter_map(|&i| current.definitions.get(i))
            {
                if !names.iter().any(|n| **n == definition.name) {
                    names.push(&definition.name);
                }
            }
            at = current.parent;
        }
        names.sort_by_cached_key(|n| self.rank(n));
        names
            .into_iter()
            .filter_map(|name| self.visible(scope, position, name))
            .collect()
    }
}

fn distinct_names(definitions: &[Definition]) -> Vec<Name> {
    let mut names = Vec::new();
    for def in definitions {
        if !names.contains(&def.name) {
            names.push(def.name.clone());
        }
    }
    names
}

fn resolve_visible(
    scopes: &[Scope],
    mut scope: usize,
    position: usize,
    name: &Name,
) -> Option<ResolvedName> {
    let original_scope = scope;
    let key = name.to_string();
    loop {
        let current = &scopes[scope];
        let candidates = current.index.get(&key).map_or(&[][..], Vec::as_slice);
        let usable = |d: &&Definition| {
            &d.name == name
                && !d
                    .exported_from
                    .is_some_and(|exporter| within(scopes, original_scope, exporter))
        };
        let mut matches: Vec<&Definition>;
        if current.sequential {
            // 단계 섹션의 색인은 region 순(resolve_document)이다. 위치 앞 후보를 거꾸로 훑은 첫 일치가 최대 region 이다.
            let before = candidates.partition_point(|&i| current.definitions[i].region < position);
            matches = candidates[..before]
                .iter()
                .rev()
                .filter_map(|&i| current.definitions.get(i))
                .find(usable)
                .into_iter()
                .collect();
        } else {
            matches = candidates
                .iter()
                .filter_map(|&i| current.definitions.get(i))
                .filter(usable)
                .collect();
            // B-ii: 부모 자신의 사용은 직접 정의, 자손의 사용은 내보냄 우선.
            let prefer_exports = original_scope != scope;
            if matches
                .iter()
                .any(|d| d.exported_from.is_some() == prefer_exports)
            {
                matches.retain(|d| d.exported_from.is_some() == prefer_exports);
            }
        }
        if !matches.is_empty() {
            return Some(ResolvedName {
                name: name.clone(),
                ambiguous: matches.len() > 1 && matches.iter().all(|d| d.exported_from.is_some()),
                definitions: matches.into_iter().map(|d| d.region).collect(),
            });
        }
        scope = current.parent?;
    }
}

/// 영역이 참조하는 이름 중 모호하게 해소되는 바인딩. Name 등장 순서로 돌려준다.
fn ambiguous_bindings(
    scopes: &[Scope],
    name_rank: &BTreeMap<String, Vec<(Name, usize)>>,
    region: &ResolvedRegion,
    position: usize,
) -> Vec<ResolvedName> {
    let mut seen: Vec<&Name> = Vec::new();
    let mut found = Vec::new();
    for name in region.deps.uses.iter().chain(&region.deps.calls) {
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        if let Some(binding) = resolve_visible(scopes, region.scope, position, name)
            && binding.ambiguous
        {
            found.push(binding);
        }
    }
    found.sort_by_cached_key(|b| rank_of(name_rank, &b.name));
    found
}

fn within(scopes: &[Scope], mut scope: usize, ancestor: usize) -> bool {
    loop {
        if scope == ancestor {
            return true;
        }
        match scopes[scope].parent {
            Some(parent) => scope = parent,
            None => return false,
        }
    }
}

/// 정의 이름·전역 여부·위치가 같으면 모든 범위의 바인딩은 불변이다.
/// 이 경우 편집 영역만 파싱·deps 재추출하고 기존 visible을 재사용한다.
/// 이름 추가/제거·전역 전환은 호출자가 전체 해소로 폴백한다.
pub(crate) fn resolve_source_edit(
    resolved: &mut ResolvedDocument,
    id: &str,
    text: &str,
    units: &UnitTable,
) -> Option<usize> {
    // 조건 사용처도 역색인에 있으므로 조건이 있는 문서는 전체 해소로 함께 갱신한다.
    if !resolved.hidden_if.is_empty() {
        return None;
    }
    let index = resolved.regions.iter().position(|r| r.id == id)?;
    let region = &resolved.regions[index];
    // 풀지 않는 구역(solve)의 수식은 solve 영역의 입력이다 — 증분으로 고치지 않고 전체 해소한다.
    if !region.supported {
        return None;
    }
    // 블록 정의 구역 안 수식은 그 구역을 정의로 삼는 인스턴스의 작업(`BlockJob.lines`)에 글로 들어 있다 — 증분으로 고치지 않고 전체 해소한다.
    let section = resolved.scopes[region.scope].path.last();
    if resolved.regions.iter().any(|r| r.block.as_ref().is_some_and(|b| Some(&b.def) == section)) {
        return None;
    }
    let source = (region.calc_on && region.supported).then(|| {
        parse(text, Kind::Statement)
            .or_else(|statement_error| parse(text, Kind::Fragment).map_err(|_| statement_error))
    });
    let global = matches!(source, Some(Ok(Source::Statement(Stmt::Global { .. }))));
    let extracted = source
        .as_ref()
        .and_then(|p| p.as_ref().ok())
        .map(|p| {
            deps(p, &|name| {
                units.is_unit(name) && resolved.visible(region.scope, index, name).is_none()
            })
        })
        .unwrap_or_default();
    if global != region.global || extracted.defines != region.deps.defines {
        return None;
    }
    if extracted.uses == region.deps.uses && extracted.calls == region.deps.calls {
        let region = &mut resolved.regions[index];
        region.source = source;
        region.deps = extracted;
        return Some(index);
    }
    let mut affected = Vec::new();
    for name in region
        .deps
        .uses
        .iter()
        .chain(&region.deps.calls)
        .chain(&extracted.uses)
        .chain(&extracted.calls)
    {
        if !affected.contains(name) {
            affected.push(name.clone());
        }
    }
    let region = &mut resolved.regions[index];
    region.source = source;
    region.deps = extracted;

    // 역색인의 문서 순서와 비어 있는 항목 제거도 전체 해소와 같게 유지한다.
    for name in affected {
        let key = name.to_string();
        let uses = resolved
            .regions
            .iter()
            .filter(|r| r.deps.uses.contains(&name) || r.deps.calls.contains(&name))
            .map(|r| r.id.clone())
            .collect();
        let entry = resolved.names.entry(key.clone()).or_default();
        entry.uses = uses;
        if entry.definitions.is_empty() && entry.uses.is_empty() {
            resolved.names.remove(&key);
        }
    }
    // 중복 정의 진단은 불변. 사용 이름이 달라지면 모호성 진단만 문서 순서로 갱신한다.
    resolved
        .diagnostics
        .retain(|d| !matches!(d, DocDiagnostic::AmbiguousName { .. }));
    let mut ambiguous = Vec::new();
    for (position, region) in resolved.regions.iter().enumerate() {
        for binding in ambiguous_bindings(&resolved.scopes, &resolved.name_rank, region, position) {
            ambiguous.push(DocDiagnostic::AmbiguousName {
                name: binding.name,
                definitions: binding
                    .definitions
                    .iter()
                    .map(|&d| resolved.regions[d].id.clone())
                    .collect(),
                regions: vec![region.id.clone()],
            });
        }
    }
    resolved.diagnostics.extend(ambiguous);
    Some(index)
}

/// parse → deps를 두 단계로 호출한다. 정의 수집 후 단위 가림을 반영한다.
pub fn resolve_document(doc: &Document, units: &UnitTable) -> ResolvedDocument {
    resolve_document_with(doc, units, &Loads::new())
}

/// `resolve_document` 인데 호스트가 읽어 둔 include 정의(`loads`)를 함께 푼다 — 계산하는 구역의 include 영역은 가져온 정의 글마다 `include_line_id` 수식 영역이 뒤따른다.
pub fn resolve_document_with(doc: &Document, units: &UnitTable, loads: &Loads) -> ResolvedDocument {
    let mut out = ResolvedDocument {
        scopes: vec![Scope {
            path: Vec::new(),
            parent: None,
            sequential: false,
            definitions: Vec::new(),
            index: BTreeMap::new(),
        }],
        regions: Vec::new(),
        names: BTreeMap::new(),
        diagnostics: Vec::new(),
        name_rank: BTreeMap::new(),
        hidden_if: Vec::new(),
        files: Default::default(),
        options: crate::CalcOptions::parse(&doc.meta.calc_options),
    };
    let mut by_id: BTreeMap<&str, &Section> = BTreeMap::new();
    // 문서의 실제 영역 id — 풀린 include 정의 줄의 id 가 이와 겹치면 결과 캐시를 나눠 쓰므로 겹치지 않게 비킨다.
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut walk: Vec<&Section> = doc.sections.iter().collect();
    while let Some(section) = walk.pop() {
        taken.extend(section.regions.iter().map(|r| r.id.clone()));
        by_id.entry(section.id.as_str()).or_insert(section);
        walk.extend(&section.children);
    }
    // `out.regions` 와 같은 순서: 수식 영역(블록 정의 줄 후보)인가.
    let mut is_math: Vec<bool> = Vec::new();
    let mut is_control: Vec<bool> = Vec::new();
    let mut pending: Vec<_> = doc
        .sections
        .iter()
        .rev()
        .map(|s| (s, 0, true, true))
        .collect();
    while let Some((section, parent, supported_parent, calc_parent)) = pending.pop() {
        let scope = out.scopes.len();
        let mut path = out.scopes[parent].path.clone();
        path.push(section.id.clone());
        out.scopes.push(Scope {
            path,
            parent: Some(parent),
            sequential: section.kind == SectionKind::Sequential,
            definitions: Vec::new(),
            index: BTreeMap::new(),
        });
        let supported = supported_parent
            && matches!(
                section.kind,
                SectionKind::Flow
                    | SectionKind::Canvas
                    | SectionKind::Sequential
                    | SectionKind::HiddenIf(_)
            );
        let calc_on = calc_parent && !section.area.calc_off;
        if calc_on
            && supported
            && let SectionKind::HiddenIf(text) = &section.kind
        {
            let source = parse(text, Kind::Fragment);
            let extracted = source
                .as_ref()
                .map(|s| deps(s, &|_| false))
                .unwrap_or_default();
            out.hidden_if.push(HiddenCondition {
                section: section.id.clone(),
                scope,
                position: out.regions.len(),
                source,
                deps: extracted,
            });
        }
        // 가져온 정의가 있는 include 영역(계산 켠 것)은 그 정의 글마다 수식 영역이 바로 뒤따른다.
        type Listed<'a> = (Cow<'a, Region>, Result<Vec<String>, String>, Option<crate::regions::table::Job>);
        let mut listed: Vec<Listed> = Vec::with_capacity(section.regions.len());
        // 겹치지 않는 가상 영역 id(`<영역 id>#<순번>`): 겹치면 '#' 를 덧붙인다 — 결정적이고, 새 id 도 taken 에 들어가 가상 줄끼리도 겹치지 않는다.
        let mut fresh_id = |region: &str, i: usize| {
            let mut id = include_line_id(region, i);
            while !taken.insert(id.clone()) {
                id.push('#');
            }
            id
        };
        for region in &section.regions {
            let lines = match &region.body {
                RegionBody::Include(spec) => include::lines(&region.id, spec, loads),
                _ => Ok(Vec::new()),
            };
            let expand = calc_on && region.calc_on && supported;
            let follow: Vec<String> = if expand { lines.clone().unwrap_or_default() } else { Vec::new() };
            listed.push((Cow::Borrowed(region), lines, None));
            for (i, source) in follow.into_iter().enumerate() {
                let id = fresh_id(&region.id, i);
                listed.push((Cow::Owned(Region { id, body: RegionBody::Math { source }, ..Region::default() }), Ok(Vec::new()), None));
            }
            // 표 영역(계산 켠 것)은 열마다 노드 하나가 바로 뒤따른다.
            if let (true, RegionBody::Table(spec)) = (expand, &region.body) {
                for c in 0..spec.columns.len() {
                    let id = fresh_id(&region.id, c);
                    let node = Region { id, body: RegionBody::Table(Default::default()), ..Region::default() };
                    listed.push((Cow::Owned(node), Ok(Vec::new()), Some(crate::regions::table::Job::new(&region.id, spec, c))));
                }
            }
        }
        for (region, include_lines, column) in &listed {
            let virtual_line = matches!(region, Cow::Owned(_));
            let (parsed, selector) = match &region.body {
                RegionBody::Math { source } => (
                    (calc_on && region.calc_on && supported).then(|| {
                        parse(source, Kind::Statement).or_else(|statement_error| {
                            parse(source, Kind::Fragment).map_err(|_| statement_error)
                        })
                    }),
                    None,
                ),
                RegionBody::Selector(spec) => {
                    let job = SelectorJob::new(&region.id, spec);
                    (
                        (calc_on && region.calc_on && supported).then(|| Ok(job.source.clone())),
                        Some(job),
                    )
                }
                // 컨트롤은 바인딩 이름을 값 정의 하나(`control::source`)로 내보낸다 — 일반 정의·사용 경로를 그대로 탄다.
                RegionBody::Control(spec) => (
                    (calc_on && region.calc_on && supported).then(|| {
                        crate::regions::control::source(spec).map_err(|msg| pad_parse::Error { msg, span: (0, 0) })
                    }),
                    None,
                ),
                // P2 새 종류는 식이 없는 영역으로 넣는다 → 평가는 unsupported(오류 아님). 글·모르는 영역은 건너뜀.
                body if crate::regions::is_p2(body) => (None, None),
                _ => continue,
            };
            let mut kind = match column {
                Some(job) => Some(KindJob::TableColumn(Box::new(job.clone()))),
                None => (calc_on && region.calc_on)
                    .then(|| kind_job(region, section, &by_id, include_lines))
                    .flatten(),
            };
            // 표 영역의 열 노드는 바로 뒤 영역들이다(`listed` 순서). 지원 안 되는 구역이면 노드가 없다.
            if let (Some(KindJob::Table { columns, .. }), RegionBody::Table(spec)) = (&mut kind, &region.body) {
                let at = out.regions.len() + 1;
                *columns = if supported { (at..at + spec.columns.len()).collect() } else { Vec::new() };
            }
            // solve 영역은 solve 구역 안에 있어도 평가한다(구역의 수식은 supported 가 아니라서 일반 수식으로는 풀지 않는다).
            let region_supported = supported
                || (supported_parent && section.kind == SectionKind::Solve && matches!(kind, Some(KindJob::Solve { .. })));
            let block = match &region.body {
                RegionBody::Block(spec) if calc_on && region.calc_on => Some(block_job(&region.id, spec, &by_id)),
                _ => None,
            };
            let extracted = match (&kind, &parsed) {
                (Some(job), _) => kind_deps(job, &|_| false),
                _ if block.is_some() => block.as_ref().map(|job| block_deps(&region.id, job, &|_| false)).unwrap_or_default(),
                (None, p) => p
                    .as_ref()
                    .and_then(|p| p.as_ref().ok())
                    .map(|p| deps(p, &|_| false))
                    .unwrap_or_default(),
            };
            let global = matches!(parsed, Some(Ok(Source::Statement(Stmt::Global { .. }))));
            let index = out.regions.len();
            is_math.push(!virtual_line && matches!(region.body, RegionBody::Math { .. }));
            is_control.push(matches!(region.body, RegionBody::Control(_)));
            for name in &extracted.defines {
                out.scopes[if global { 0 } else { scope }]
                    .definitions
                    .push(Definition {
                        name: name.clone(),
                        region: index,
                        exported_from: None,
                    });
            }
            out.regions.push(ResolvedRegion {
                id: region.id.clone(),
                scope,
                calc_on: calc_on && region.calc_on,
                show_steps: region.show_steps,
                supported: region_supported,
                source: parsed,
                deps: extracted,
                global,
                selector,
                kind,
                block,
            });
        }
        pending.extend(
            section
                .children
                .iter()
                .rev()
                .map(|s| (s, scope, supported, calc_on)),
        );
    }
    // 같은 범위에서 다른 영역이 같은 이름을 정의하면 그쪽이 이기고(컨트롤이 생기기 전 문서와 같은 결과) 컨트롤은 정의를 내지 않는다.
    // 컨트롤끼리 겹치면 정의가 남아 아래 DuplicateName 이 된다.
    let mut shadowed: Vec<usize> = Vec::new();
    // 단계 범위는 원래 순서대로 다시 정의할 수 있으니 컨트롤도 그 순서의 정의 하나일 뿐이다 — 물러나지 않는다.
    for scope in out.scopes.iter_mut().filter(|s| !s.sequential) {
        let defs = scope.definitions.clone();
        scope.definitions.retain(|d| {
            let lost = is_control[d.region] && defs.iter().any(|o| o.name == d.name && !is_control[o.region]);
            if lost {
                shadowed.push(d.region);
            }
            !lost
        });
    }
    for index in shadowed {
        let region = &mut out.regions[index];
        let msg = "같은 이름을 식이 정의해 컨트롤 값은 계산에 들어가지 않습니다".to_string();
        region.source = Some(Err(pad_parse::Error { msg, span: (0, 0) }));
        region.deps = Deps::default();
    }
    mark_block_cycles(&out.scopes, &mut out.regions);
    // 블록 정의 구역의 수식 영역마다 가짜 정의를 루트 범위에 둔다(`member_name`) — 인스턴스가 읽는 변이 된다.
    let mut members: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let wanted: BTreeSet<String> = out.regions.iter().filter_map(|r| r.block.as_ref()).filter(|j| j.problem.is_none()).map(|j| j.def.clone()).collect();
    for (index, region) in out.regions.iter().enumerate() {
        if let Some(section) = out.scopes[region.scope].path.last()
            && is_math[index]
            && region.calc_on
            && wanted.contains(section)
        {
            members.entry(section.clone()).or_default().push(index);
        }
    }
    for (def, indexes) in &members {
        for &index in indexes {
            let name = member_name(def, &out.regions[index].id);
            out.scopes[0].definitions.push(Definition { name, region: index, exported_from: None });
        }
    }
    // 표 열 노드마다 가짜 정의를 루트 범위에 둔다(`table::node_name`) — 표 영역이 읽는 변이 된다.
    for (index, region) in out.regions.iter().enumerate() {
        if let Some(KindJob::TableColumn(job)) = &region.kind {
            let name = crate::regions::table::node_name(&job.region, job.column);
            out.scopes[0].definitions.push(Definition { name, region: index, exported_from: None });
        }
    }
    // 자손부터 처리해 단계 섹션의 마지막 정의만 부모 범위에 내보낸다.
    for scope in (1..out.scopes.len()).rev() {
        if !out.scopes[scope].sequential {
            continue;
        }
        let exports: Vec<_> = distinct_names(&out.scopes[scope].definitions)
            .into_iter()
            .filter_map(|name| {
                out.scopes[scope]
                    .definitions
                    .iter()
                    .filter(|d| d.name == name)
                    .max_by_key(|d| d.region)
                    .cloned()
                    .map(|mut d| {
                        d.exported_from = Some(scope);
                        d
                    })
            })
            .collect();
        if let Some(parent) = out.scopes[scope].parent {
            out.scopes[parent].definitions.extend(exports);
        }
    }
    for scope in &out.scopes {
        if scope.sequential {
            continue;
        }
        for name in distinct_names(&scope.definitions) {
            let definitions: Vec<_> = scope
                .definitions
                .iter()
                .filter(|d| d.name == name && d.exported_from.is_none())
                .map(|d| out.regions[d.region].id.clone())
                .collect();
            if definitions.len() > 1 {
                out.diagnostics.push(DocDiagnostic::DuplicateName {
                    scope: scope.path.clone(),
                    name,
                    regions: definitions,
                });
            }
        }
    }
    // 정의가 확정된 뒤 범위 색인과 Name 등장 순서(범위 순, 정의 순)를 한 번에 만든다.
    let mut next_rank = 0;
    for scope in &mut out.scopes {
        for (i, definition) in scope.definitions.iter().enumerate() {
            let key = definition.name.to_string();
            scope.index.entry(key.clone()).or_default().push(i);
            let bucket = out.name_rank.entry(key).or_default();
            if !bucket.iter().any(|(n, _)| *n == definition.name) {
                bucket.push((definition.name.clone(), next_rank));
                next_rank += 1;
            }
        }
    }
    for scope in out.scopes.iter_mut().filter(|s| s.sequential) {
        for bucket in scope.index.values_mut() {
            bucket.sort_by_key(|&i| scope.definitions[i].region);
        }
    }
    let region_ids: Vec<_> = out.regions.iter().map(|r| r.id.clone()).collect();
    let ResolvedDocument {
        scopes,
        regions,
        names,
        diagnostics,
        name_rank,
        hidden_if,
        ..
    } = &mut out;
    for (index, region) in regions.iter_mut().enumerate() {
        if let Some(job) = &region.kind {
            // 사용자 정의가 단위 이름과 같으면 단위가 아니다(글로 비교 — 이름 조각 분해 없이).
            region.deps = kind_deps(job, &|text| is_unit_name(units, scopes, text));
        } else if let Some(job) = &region.block {
            region.deps = block_deps(&region.id, job, &|text| is_unit_name(units, scopes, text));
            if job.problem.is_none() {
                for &member in members.get(&job.def).into_iter().flatten() {
                    region.deps.uses.push(member_name(&job.def, &region_ids[member]));
                }
            }
        } else if let Some(Ok(source)) = &region.source {
            region.deps = deps(source, &|name| {
                units.is_unit(name) && resolve_visible(scopes, region.scope, index, name).is_none()
            });
        }
        for binding in ambiguous_bindings(scopes, name_rank, region, index) {
            diagnostics.push(DocDiagnostic::AmbiguousName {
                name: binding.name,
                definitions: binding
                    .definitions
                    .iter()
                    .map(|&d| region_ids[d].clone())
                    .collect(),
                regions: vec![region.id.clone()],
            });
        }
        for name in &region.deps.defines {
            names
                .entry(name.to_string())
                .or_default()
                .definitions
                .push(region.id.clone());
        }
        for name in region.deps.uses.iter().chain(&region.deps.calls) {
            let uses = &mut names.entry(name.to_string()).or_default().uses;
            if !uses.contains(&region.id) {
                uses.push(region.id.clone());
            }
        }
    }
    for condition in hidden_if {
        if let Ok(source) = &condition.source {
            condition.deps = deps(source, &|name| {
                units.is_unit(name)
                    && resolve_visible(scopes, condition.scope, condition.position, name).is_none()
            });
        }
        for name in condition.deps.uses.iter().chain(&condition.deps.calls) {
            let uses = &mut names.entry(name.to_string()).or_default().uses;
            if !uses.contains(&condition.section) {
                uses.push(condition.section.clone());
            }
        }
    }
    out
}

#[cfg(test)]
mod incremental_tests {
    use super::*;
    use crate::{EditOp, Region, Section, apply_op, build_graph};
    use petgraph::visit::EdgeRef;
    use std::collections::BTreeSet;

    #[test]
    fn stable_binding_cache_matches_full_resolver_and_graph()
    -> Result<(), Box<dyn std::error::Error>> {
        let units = UnitTable::builtin();
        let mut doc = Document {
            sections: vec![Section {
                id: "flow".into(),
                kind: SectionKind::Flow,
                regions: [
                    ("a", "a := 1"),
                    ("b", "b := 2"),
                    ("x", "x := a + b"),
                    ("y", "y := x"),
                ]
                .into_iter()
                .map(|(id, text)| Region {
                    id: id.into(),
                    calc_on: true,
                    show_steps: false,
                    body: RegionBody::Math {
                        source: text.into(),
                    },
                    extra: String::new(),
                    ..Default::default()
                })
                .collect(),
                ..Section::default()
            }],
            ..Document::default()
        };
        let mut resolved = resolve_document(&doc, &units);
        let mut graph = build_graph(&resolved);
        for text in [
            "x := 9",
            "x := a",
            "x := y + a",
            "x := x",
            "x := missing + a",
            "x := a + b",
        ] {
            apply_op(
                &mut doc,
                EditOp::SetSource {
                    region: "x".into(),
                    source: text.into(),
                },
            )?;
            let index = resolve_source_edit(&mut resolved, "x", text, &units);
            assert_eq!(index, Some(2), "증분 해소 경로를 사용해야 한다");
            let Some(index) = index else { return Ok(()) };
            crate::graph::update_region(&mut graph, &resolved, index);
            let expected = resolve_document(&doc, &units);
            assert_eq!(format!("{resolved:?}"), format!("{expected:?}"), "{text}");
            let expected_graph = build_graph(&expected);
            let edges = |g: &crate::DependencyGraph| {
                g.graph
                    .edge_references()
                    .map(|e| (g.graph[e.source()], g.graph[e.target()]))
                    .collect::<BTreeSet<_>>()
            };
            assert_eq!(edges(&graph), edges(&expected_graph));
            assert_eq!(graph.cycles, expected_graph.cycles);
            assert_eq!(graph.order, expected_graph.order);
        }
        // 정의 이름 변경은 캐시를 바꾸지 않고 전체 해소를 요구한다.
        let before = format!("{resolved:?}");
        assert_eq!(
            resolve_source_edit(&mut resolved, "x", "z := 5", &units),
            None
        );
        assert_eq!(format!("{resolved:?}"), before);
        Ok(())
    }
}
