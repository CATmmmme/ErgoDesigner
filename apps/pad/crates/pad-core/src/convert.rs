//! '의존성 순서로 바꾸기'(W8-5 P5-MC2, 규칙서 docs/mcdx-import.md §3.2): `.mcdx` 에서 가져온 단계 섹션(위→아래로 읽는 계산)을
//! 흐름 섹션(의존 순서로 푸는 계산)으로 바꾸되, 같은 이름을 다시 정의한 구간만 단계 섹션으로 남긴다.
//!
//! - 미리보기와 적용이 갈린다: [`plan_reorder`] 는 문서를 바꾸지 않고 `EditOp::Batch` 하나와 '값이 달라지는 영역' 목록을 돌려준다.
//!   적용은 호출자가 그 op 를 보통 편집 길(undo 한 번·저널 한 줄)로 넣는다 — 이 파일은 `pad-core` 의 resolve·recompute·edit 를 고치지 않는다.
//! - 바꾸기 전·후 문서를 둘 다 평가해 영역별 값을 견준다. 달라지는 것이 있어도 조용히 바꾸지 않는다(보고가 먼저).
//! - 단계 구간 = 정의가 둘 이상인 이름마다 `[첫 정의·첫 사용 중 앞, 마지막 정의·마지막 사용 중 뒤]` 를 잡아 겹치는 것끼리 합친 영역 묶음(규칙서 §3.2 (1)).
//!   구간 밖 영역은 흐름 섹션 본문으로 간다. 흐름 섹션은 직접 영역 뒤에 자손 섹션을 두는 모델이라, 구간은 화면에서 구간 밖 영역들 뒤로 간다.
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
};

use pad_units::UnitTable;
use petgraph::{Direction::Outgoing, graph::NodeIndex};

use crate::{
    DocEnv, Document, EditError, EditOp, Evaluation, ResolvedDocument, Section, SectionKind, Value, apply_op, build_graph, evaluate_document, files::is_file_function, number_text, resolve_document,
};

/// 값(또는 오류)이 달라지는 영역 하나. `before`·`after` 는 화면에 보일 한 줄 글.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub region: String,
    pub before: String,
    pub after: String,
}

/// 앞에는 정의가 없고 뒤에만 정의된 이름을 쓰는 영역 — 가져온 원문에서는 '참조 미해소'였고 흐름으로 빼면 뒤 정의를 쓴다(규칙서 §3.2 (2)).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forward {
    pub region: String,
    pub name: String,
    pub defined_in: String,
}

/// 단계 섹션으로 남는 구간: 새 섹션 id·그 안 영역 id·구간 안에서 다시 정의되는 이름.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub section: String,
    pub regions: Vec<String>,
    pub names: Vec<String>,
}

/// 바꾸기 전·후 값을 견줄 수 없는 영역: 같은 입력에도 값이 달라지거나(`time()`), 미리보기가 갖지 못한 상태(읽어 둔 파일)를 읽는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uncomparable {
    pub region: String,
    /// 화면에 보일 이유 글.
    pub reason: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// 적용할 편집(`EditOp::Batch`). 바꿀 것이 없으면 None.
    pub op: Option<EditOp>,
    pub kept: Vec<Kept>,
    /// 흐름 섹션으로 나온 영역 id.
    pub moved: Vec<String>,
    pub forward: Vec<Forward>,
    pub changes: Vec<Change>,
    pub uncomparable: Vec<Uncomparable>,
    /// 자손 섹션이 있어 이 기능이 바꾸지 못하고 건너뛴 단계 섹션 id.
    pub skipped: Vec<String>,
    /// 계획을 만든 문서 전체(id·내용)의 지문. 평가값은 넣지 않는다 — `time()` 같은 값은 평가마다 달라진다.
    stamp: u64,
}

impl Plan {
    /// 미리본 계획의 지문: 적용 때 문서에서 다시 만든 계획과 같아야 한다(미리본 뒤 문서가 바뀌었거나 다른 문서면 거절하는 데 쓴다).
    /// 문서 상태(`stamp`)와 편집 op 로만 만들고 평가값에는 기대지 않는다.
    pub fn token(&self) -> String {
        let mut h = DefaultHasher::new();
        (self.stamp, format!("{:?}", self.op)).hash(&mut h);
        format!("{:016x}", h.finish())
    }
}

/// 단계 섹션 하나를 나눈 결과: 구간(영역 인덱스 닫힌 범위)과 구간별 이름.
struct Split {
    spans: Vec<(usize, usize)>,
    names: Vec<BTreeSet<String>>,
}

/// 영역별 정의·읽기 이름(수식 영역만, 계산 끈 영역·전역 정의는 비어 있다). 인덱스는 섹션 안 영역 순서.
struct Usage {
    defs: Vec<Vec<String>>,
    reads: Vec<Vec<String>>,
}

fn split(usage: &Usage) -> Split {
    let n = usage.defs.len();
    let mut seen: BTreeMap<&str, (Vec<usize>, usize, usize)> = BTreeMap::new(); // 이름 → (정의 위치들, 첫 접촉, 마지막 접촉)
    for i in 0..n {
        for name in usage.defs[i].iter().chain(&usage.reads[i]) {
            let e = seen.entry(name.as_str()).or_insert((Vec::new(), i, i));
            e.2 = i;
        }
        for name in &usage.defs[i] {
            if let Some(e) = seen.get_mut(name.as_str()) {
                e.0.push(i);
            }
        }
    }
    let mut ranges: Vec<(usize, usize, &str)> = seen.iter().filter(|(_, e)| e.0.len() >= 2).map(|(name, e)| (e.1, e.2, *name)).collect();
    ranges.sort_unstable();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut names: Vec<BTreeSet<String>> = Vec::new();
    for (lo, hi, name) in ranges {
        match spans.last_mut() {
            Some(last) if lo <= last.1 => {
                last.1 = last.1.max(hi);
                if let Some(set) = names.last_mut() {
                    set.insert(name.to_owned());
                }
            }
            _ => {
                spans.push((lo, hi));
                names.push(BTreeSet::from([name.to_owned()]));
            }
        }
    }
    Split { spans, names }
}

/// 값 한 칸을 화면 글로. 오류는 코드만, 숫자는 표시 단위가 있으면 그것으로.
fn brief(e: Option<&Evaluation>) -> String {
    let Some(e) = e else { return "계산 안 함".into() };
    match (&e.display, &e.value) {
        (_, Value::Error { code, .. }) => format!("오류 {code}"),
        (Some(d), _) => match &d.numeric {
            Value::Quantity { v, .. } if d.unit_text.is_empty() => number_text(*v),
            Value::Quantity { v, .. } => format!("{} {}", number_text(*v), d.unit_text),
            _ => "값".into(),
        },
        (None, Value::Quantity { v, .. }) => number_text(*v),
        (None, Value::Bool(b)) => if *b { "참" } else { "거짓" }.into(),
        (None, Value::Matrix { rows, cols, .. } | Value::Array { rows, cols, .. }) => format!("행렬 {rows}x{cols}"),
        _ => "값".into(),
    }
}

/// 같은 값인가. 오류끼리는 코드만 본다(메시지 문구 차이는 값 차이로 세지 않는다), NaN 은 같은 값으로 본다.
fn same(a: Option<&Evaluation>, b: Option<&Evaluation>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => match (&a.value, &b.value) {
            (Value::Error { code: x, .. }, Value::Error { code: y, .. }) => x == y,
            // 표시 단위 환산값(`1 m = mm` 의 1000 mm)은 내부 SI 값이 같아도 사람이 보는 결과가 다르면 변경이다.
            (x, y) => (x == y && a.display == b.display) || (format!("{x:?}") == format!("{y:?}") && format!("{:?}", a.display) == format!("{:?}", b.display)),
        },
        _ => false,
    }
}

/// 자손 없는 단계 섹션은 `out` 으로, 자손이 있어 이 기능이 바꾸지 못하는(직접 영역이 있는) 단계 섹션은 `skipped` 로.
fn leaf_sequential<'a>(sections: &'a [Section], out: &mut Vec<&'a Section>, skipped: &mut Vec<String>) {
    for s in sections {
        if s.kind == SectionKind::Sequential {
            if s.children.is_empty() {
                out.push(s);
            } else if !s.regions.is_empty() {
                skipped.push(s.id.clone());
            }
        }
        leaf_sequential(&s.children, out, skipped);
    }
}

/// 값을 전후로 견줄 수 없는 영역(id → 이유): `time()` 같은 휘발 함수·파일 함수를 직접 부르는 영역과 그 값을 (의존 그래프로) 이어받는 영역.
/// 파일 함수는 미리보기 평가가 열린 문서의 읽어 둔 파일을 갖지 못해 양쪽이 같은 `file_unread` 로 보이기 때문에 견줄 수 없다.
fn uncomparable_regions(resolved: &ResolvedDocument) -> BTreeMap<String, &'static str> {
    const TIME: &str = "time() 처럼 평가할 때마다 값이 달라지는 함수";
    const FILE: &str = "파일 읽기(미리보기는 읽어 둔 파일을 쓰지 못함)";
    let graph = build_graph(resolved);
    let mut reason: Vec<Option<&'static str>> = resolved
        .regions
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let calls = |test: &dyn Fn(&str) -> bool| r.deps.calls.iter().any(|name| test(&name.to_string()) && resolved.visible(r.scope, i, name).is_none());
            if calls(&crate::builtin::volatile) {
                Some(TIME)
            } else if calls(&is_file_function) {
                Some(FILE)
            } else {
                None
            }
        })
        .collect();
    let mut stack: Vec<usize> = (0..reason.len()).filter(|&i| reason[i].is_some()).collect();
    while let Some(i) = stack.pop() {
        let why = reason[i];
        for next in graph.graph.neighbors_directed(NodeIndex::new(i), Outgoing).filter_map(|n| graph.graph.node_weight(n).copied()) {
            if reason[next].is_none() {
                reason[next] = why;
                stack.push(next);
            }
        }
    }
    resolved.regions.iter().zip(reason).filter_map(|(r, why)| Some((r.id.clone(), why?))).collect()
}

fn section_ids(sections: &[Section], out: &mut BTreeSet<String>) {
    for s in sections {
        out.insert(s.id.clone());
        section_ids(&s.children, out);
    }
}

/// 문서의 단계 섹션(자손 없는 것)을 의존성 순서로 바꾸는 계획. 문서는 바꾸지 않는다.
/// 바꾼 뒤 문서가 편집 검사(보호·깊이·id)를 못 지나가면 그 오류를 돌려준다.
pub fn plan_reorder(doc: &Document, env: &dyn DocEnv, units: &UnitTable) -> Result<Plan, EditError> {
    let resolved = resolve_document(doc, units);
    let by_id: HashMap<&str, &crate::ResolvedRegion> = resolved.regions.iter().map(|r| (r.id.as_str(), r)).collect();
    let global_defs: BTreeSet<String> = resolved.regions.iter().filter(|r| r.global).flat_map(|r| r.deps.defines.iter().map(ToString::to_string)).collect();
    let mut taken = BTreeSet::new();
    section_ids(&doc.sections, &mut taken);
    let mut leaves = Vec::new();
    let mut plan = Plan::default();
    leaf_sequential(&doc.sections, &mut leaves, &mut plan.skipped);

    let mut ops = Vec::new();
    for s in leaves {
        let usage = Usage {
            defs: s.regions.iter().map(|r| by_id.get(r.id.as_str()).filter(|x| !x.global).map_or_else(Vec::new, |x| x.deps.defines.iter().map(ToString::to_string).collect())).collect(),
            reads: s
                .regions
                .iter()
                .map(|r| by_id.get(r.id.as_str()).map_or_else(Vec::new, |x| x.deps.uses.iter().chain(&x.deps.calls).map(ToString::to_string).collect()))
                .collect(),
        };
        let Split { spans, names } = split(&usage);
        if s.regions.is_empty() || (spans.len() == 1 && spans[0] == (0, s.regions.len() - 1)) {
            continue; // 영역 전체가 재정의 구간 하나 — 바꿀 것이 없다
        }
        let in_span = |i: usize| spans.iter().position(|&(lo, hi)| (lo..=hi).contains(&i));
        // 뒤에서만 정의된 이름을 쓰는 영역(구간 밖): 가져온 원문에서는 읽는 이름이 아직 없어 '참조 미해소'였다.
        for (i, region) in s.regions.iter().enumerate().filter(|(i, _)| in_span(*i).is_none()) {
            for name in &usage.reads[i] {
                let later = usage.defs.iter().position(|d| d.contains(name));
                if let Some(at) = later
                    && at > i
                    && !global_defs.contains(name)
                    && !plan.forward.iter().any(|f| f.region == region.id && f.name == *name)
                {
                    plan.forward.push(Forward { region: region.id.clone(), name: name.clone(), defined_in: s.regions[at].id.clone() });
                }
            }
        }
        if spans.is_empty() {
            ops.push(EditOp::SetSectionKind { section: s.id.clone(), kind: SectionKind::Flow });
            plan.moved.extend(s.regions.iter().map(|r| r.id.clone()));
            continue;
        }
        let mut flow = Section { id: s.id.clone(), name: s.name.clone(), kind: SectionKind::Flow, area: s.area, extra: s.extra.clone(), ..Section::default() };
        let mut counter = 0;
        let mut children: Vec<Section> = spans
            .iter()
            .zip(&names)
            .enumerate()
            .map(|(k, (&(lo, hi), set))| {
                let id = loop {
                    counter += 1;
                    let id = format!("{}-seq{counter}", s.id);
                    if taken.insert(id.clone()) {
                        break id;
                    }
                };
                plan.kept.push(Kept { section: id.clone(), regions: s.regions[lo..=hi].iter().map(|r| r.id.clone()).collect(), names: set.iter().cloned().collect() });
                // shortcut: 새 구간 섹션 이름은 `[AI 제안]` 고정 글. 사람이 정할 값이 되면 보고서 칸으로 올린다.
                Section { id, name: Some(format!("단계 구간 {}", k + 1)), kind: SectionKind::Sequential, regions: s.regions[lo..=hi].to_vec(), ..Section::default() }
            })
            .collect();
        for (i, region) in s.regions.iter().enumerate() {
            if in_span(i).is_none() {
                flow.regions.push(region.clone());
                plan.moved.push(region.id.clone());
            }
        }
        flow.children.append(&mut children);
        ops.push(EditOp::ReplaceSection { section: s.id.clone(), replacement: flow });
    }
    if ops.is_empty() {
        return Ok(plan);
    }
    let op = EditOp::Batch { ops };
    let mut after = doc.clone();
    apply_op(&mut after, op.clone())?;
    let before_values = evaluate_document(doc, env, units);
    let after_values = evaluate_document(&after, env, units);
    let mut unstable = uncomparable_regions(&resolved);
    for (id, why) in uncomparable_regions(&resolve_document(&after, units)) {
        unstable.entry(id).or_insert(why);
    }
    for r in &resolved.regions {
        if let Some(why) = unstable.get(&r.id) {
            plan.uncomparable.push(Uncomparable { region: r.id.clone(), reason: (*why).to_owned() });
            continue;
        }
        let (a, b) = (before_values.regions.get(&r.id), after_values.regions.get(&r.id));
        if !same(a, b) {
            plan.changes.push(Change { region: r.id.clone(), before: brief(a), after: brief(b) });
        }
    }
    let mut h = DefaultHasher::new();
    format!("{doc:?}").hash(&mut h);
    plan.stamp = h.finish();
    plan.op = Some(op);
    Ok(plan)
}

#[cfg(test)]
#[allow(clippy::expect_used)] // 시험 도우미: 실패하면 그 자리에서 멈추는 것이 목적이다(다른 시험 모듈의 unwrap_used 허용과 같은 방식)
mod tests {
    use super::*;
    use crate::{Engine, Region, RegionBody};

    fn math(id: &str, source: &str) -> Region {
        Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Region::default() }
    }

    fn doc(sources: &[&str]) -> Document {
        let regions = sources.iter().enumerate().map(|(i, s)| math(&format!("r{i}"), s)).collect();
        Document { sections: vec![Section { id: "s".into(), kind: SectionKind::Sequential, regions, ..Section::default() }], ..Document::default() }
    }

    fn plan(doc: &Document) -> Plan {
        plan_reorder(doc, &(), &UnitTable::builtin()).expect("plan")
    }

    /// 순서에 따라 값이 달라지는 문서: z 는 뒤에 정의된 w 를 먼저 쓴다(원문에서는 미해소 오류).
    fn order_dependent() -> Document {
        doc(&["z := w*2", "a := 2", "b := a*3", "a := 5", "c := a + b", "w := 7", "d := c + w"])
    }

    #[test]
    fn golden_order_dependent_document_reports_the_changed_region() {
        let p = plan(&order_dependent());
        assert_eq!(p.moved, ["r0", "r5", "r6"]);
        assert_eq!(p.kept.len(), 1);
        assert_eq!(p.kept[0].regions, ["r1", "r2", "r3", "r4"]);
        assert_eq!(p.kept[0].names, ["a"]);
        assert_eq!(p.forward, [Forward { region: "r0".into(), name: "w".into(), defined_in: "r5".into() }]);
        // z 는 오류 → 14, 나머지(c = 5+6 = 11, d = 18)는 그대로.
        assert_eq!(p.changes.len(), 1, "{:?}", p.changes);
        assert_eq!(p.changes[0], Change { region: "r0".into(), before: p.changes[0].before.clone(), after: "14".into() });
        assert!(p.changes[0].before.starts_with("오류"), "{}", p.changes[0].before);
        assert!(matches!(p.op, Some(EditOp::Batch { .. })));
    }

    #[test]
    fn golden_document_whose_values_do_not_move_has_no_changes() {
        // 재정의 구간 밖 영역이 앞 정의만 쓰면 흐름으로 빼도 값이 같다.
        let d = doc(&["k := 4", "a := 2", "b := a*k", "a := 5", "c := a + b", "m := c*2"]);
        let p = plan(&d);
        assert!(p.op.is_some());
        assert!(p.changes.is_empty(), "{:?}", p.changes);
        assert!(p.forward.is_empty());
        assert_eq!(p.moved, ["r0", "r5"]);
    }

    #[test]
    fn no_redefinition_makes_the_whole_section_flow() {
        let p = plan(&doc(&["a := 2", "b := a*3"]));
        assert_eq!(p.moved, ["r0", "r1"]);
        assert!(p.kept.is_empty() && p.changes.is_empty());
        let mut d = doc(&["a := 2", "b := a*3"]);
        apply_op(&mut d, p.op.expect("op")).expect("apply");
        assert_eq!(d.sections[0].kind, SectionKind::Flow);
    }

    #[test]
    fn nothing_to_change_when_one_span_covers_everything() {
        let p = plan(&doc(&["a := 2", "b := a*3", "a := 5", "c := a + b"]));
        assert_eq!(p, Plan::default());
    }

    #[test]
    fn apply_is_one_batch_and_one_undo_restores_the_document() {
        let d = order_dependent();
        let units = UnitTable::builtin();
        let mut engine = Engine::new(d.clone());
        engine.recompute_all(&(), &units);
        let p = plan_reorder(engine.document(), &(), &units).expect("plan");
        let op = p.op.clone().expect("op");
        engine.apply(op, &(), &units).expect("apply");
        let after = engine.document().clone();
        assert_eq!(after.sections[0].kind, SectionKind::Flow);
        assert_eq!(after.sections[0].children[0].kind, SectionKind::Sequential);
        assert_eq!(engine.results().regions["r0"].value, Value::number(14.0));
        assert!(engine.undo(&(), &units).is_some(), "되돌리기 한 번");
        assert_eq!(engine.document(), &d, "한 번에 원복");
        assert!(engine.undo(&(), &units).is_none(), "한 번보다 더 쌓이지 않았다");
        assert!(matches!(engine.results().regions["r0"].value, Value::Error { .. }), "원래 값(오류)으로 돌아옴");
    }

    #[test]
    fn token_changes_when_the_document_changes() {
        let a = plan(&order_dependent());
        assert_eq!(a.token(), plan(&order_dependent()).token());
        let mut other = order_dependent();
        other.sections[0].regions[0] = math("r0", "z := w*3");
        assert_ne!(a.token(), plan(&other).token());
    }

    /// 결함 찾기 1회차 2: 같은 편집(SetSectionKind)·빈 changes 여도 문서 내용·문서 id 가 다르면 token 이 다르다.
    #[test]
    fn regression_token_covers_document_content_and_id() {
        let a = plan(&doc(&["a := 1"]));
        assert!(a.op.is_some());
        assert_eq!(a.token(), plan(&doc(&["a := 1"])).token());
        assert_ne!(a.token(), plan(&doc(&["a := 2"])).token(), "수식이 바뀌면 token 도 바뀐다");
        let mut other = doc(&["a := 1"]);
        other.id = "다른 문서".into();
        assert_ne!(a.token(), plan(&other).token(), "문서 id 가 다르면 token 도 다르다");
    }

    /// 결함 찾기 1회차 3: `time()` 이 있어도 문서를 안 고쳤으면 token 이 같고, 시각 값은 변경이 아니라 '견줄 수 없음' 으로 보인다(아래로 이어지는 영역까지).
    #[test]
    fn regression_time_function_keeps_token_stable_and_is_uncomparable() {
        let d = doc(&["t := time(0)", "u := t*2", "k := 3"]);
        let (a, b) = (plan(&d), plan(&d));
        assert_eq!(a.token(), b.token());
        assert!(a.changes.is_empty(), "{:?}", a.changes);
        let ids: Vec<_> = a.uncomparable.iter().map(|u| u.region.as_str()).collect();
        assert_eq!(ids, ["r0", "r1"], "{:?}", a.uncomparable);
        assert!(a.uncomparable[0].reason.contains("time"), "{:?}", a.uncomparable);
    }

    /// 결함 찾기 1회차 1: 파일을 읽는 영역은 미리보기 평가에 파일이 없어 양쪽이 같은 오류로 보인다 — 조용히 빠지지 않고 '견줄 수 없음' 으로 따로 보고한다.
    #[test]
    fn regression_file_reading_region_is_uncomparable_not_silently_unchanged() {
        let d = doc(&[r#"x := readcsv("a.csv")[0,0]*mm"#, "y := x + 1", "mm := 2 cm", "k := 3"]);
        let p = plan(&d);
        assert!(p.changes.iter().all(|c| c.region != "r3"), "{:?}", p.changes);
        let ids: Vec<_> = p.uncomparable.iter().map(|u| u.region.as_str()).collect();
        assert_eq!(ids, ["r0", "r1"], "{:?}", p.uncomparable);
        assert!(p.uncomparable[0].reason.contains("파일"), "{:?}", p.uncomparable);
    }

    /// 결함 찾기 1회차 4: 내부(SI) 값은 같아도 표시 단위로 환산한 값이 달라지면 변경이다(`1 m = mm` 의 mm 가 뒤 정의에 가려질 때).
    #[test]
    fn regression_display_unit_change_is_reported() {
        let p = plan(&doc(&["1 m = mm", "mm := 2 cm"]));
        assert_eq!(p.changes.len(), 1, "{:?}", p.changes);
        assert_eq!(p.changes[0].region, "r0");
        assert_ne!(p.changes[0].before, p.changes[0].after);
    }

    /// 결함 찾기 1회차 5: 자손 섹션이 있는 단계 섹션은 바꾸지 않되, 건너뛴 것을 계획이 밝힌다.
    #[test]
    fn regression_sequential_section_with_children_is_reported_as_skipped() {
        let mut d = doc(&["a := 1"]);
        d.sections[0].children.push(Section { id: "child".into(), kind: SectionKind::Flow, ..Section::default() });
        let p = plan(&d);
        assert!(p.op.is_none());
        assert_eq!(p.skipped, ["s"]);
        let mut leafless = doc(&[]);
        leafless.sections[0].children.push(Section { id: "child".into(), kind: SectionKind::Flow, ..Section::default() });
        assert!(plan(&leafless).skipped.is_empty(), "직접 영역이 없으면 바꿀 것도 건너뛸 것도 없다");
    }

    #[test]
    fn edge_empty_and_text_only_documents_have_nothing_to_do() {
        assert_eq!(plan(&Document::default()), Plan::default());
        assert_eq!(plan(&doc(&[])), Plan::default());
        let text = Region { id: "t".into(), body: RegionBody::Text(String::new()), ..Region::default() };
        let d = Document { sections: vec![Section { id: "s".into(), kind: SectionKind::Sequential, regions: vec![text], ..Section::default() }], ..Document::default() };
        let p = plan(&d);
        assert_eq!(p.moved, ["t"]);
        assert!(p.changes.is_empty());
    }

    #[test]
    fn edge_protected_section_is_an_error_not_a_silent_skip() {
        let mut d = order_dependent();
        d.sections[0].area.protected = true;
        assert!(plan_reorder(&d, &(), &UnitTable::builtin()).is_err());
    }

    #[test]
    fn edge_self_reference_and_global_definition_are_not_forward() {
        let p = plan(&doc(&["x := 1", "x := x + 1", "y := g*2", "g ≡ 10"]));
        assert!(p.forward.is_empty(), "{:?}", p.forward);
        assert!(p.changes.is_empty(), "{:?}", p.changes);
    }

    #[test]
    fn regression_two_overlapping_names_make_one_span() {
        let p = plan(&doc(&["k := 0", "p := 1", "q := 1", "p := p + 1", "q := q + p", "r := q"]));
        assert_eq!(p.kept.len(), 1);
        assert_eq!(p.kept[0].names, ["p", "q"]);
        assert_eq!(p.kept[0].regions, ["r1", "r2", "r3", "r4", "r5"]);
        assert_eq!(p.moved, ["r0"]);
        assert_eq!(plan(&doc(&["p := 1", "q := 1", "p := p + 1", "q := q + p", "r := q"])), Plan::default(), "영역 전체가 한 구간이면 바꿀 것이 없다");
    }

    #[test]
    fn regression_two_separate_spans_each_get_a_section_with_unique_ids() {
        let mut d = doc(&["a := 1", "a := a + 1", "mid := 3", "b := 1", "b := b + mid"]);
        d.sections.push(Section { id: "s-seq1".into(), ..Section::default() }); // 새 id 가 겹치면 건너뛴다
        let p = plan(&d);
        let ids: Vec<_> = p.kept.iter().map(|k| k.section.as_str()).collect();
        assert_eq!(ids, ["s-seq2", "s-seq3"]);
        assert_eq!(p.moved, ["r2"]);
    }
}
