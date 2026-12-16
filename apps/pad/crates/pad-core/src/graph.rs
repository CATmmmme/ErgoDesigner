//! 정의 → 사용 방향의 정적 의존 그래프와 순환을 제외한 위상 순서.

use crate::{ResolvedDocument, ResolvedRegion};
use pad_parse::{Binder, Expr, Name, Rhs, Source, Stmt, Target};
use petgraph::{
    Direction::{Incoming, Outgoing},
    algo::tarjan_scc,
    graph::{DiGraph, NodeIndex},
};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub struct DependencyGraph {
    /// 노드 가중치는 ResolvedDocument::regions의 인덱스다.
    pub graph: DiGraph<usize, ()>,
    pub cycles: Vec<Vec<usize>>,
    pub order: Vec<usize>,
}

// deps 계약에서 바인더 변수는 locals다. 단, 평가기의 두 인자 합·곱은
// 그 이름의 바깥 범위 값을 먼저 읽는다(eval.rs의 Expr::Binder 분기).
// uses/calls를 재추출하지 않고 이 암묵적 범위 읽기만 데이터 변에 보완한다.
fn range_reads(expr: &Expr, bound: &mut Vec<Name>, reads: &mut Vec<Name>) {
    match expr {
        Expr::Binder(Binder::Sum | Binder::Product, args) => {
            if let [body, Expr::Ident(name), bounds @ ..] = args.as_slice() {
                if bounds.is_empty() && !bound.contains(name) && !reads.contains(name) {
                    reads.push(name.clone());
                }
                bound.push(name.clone());
                range_reads(body, bound, reads);
                bound.pop();
                for expr in bounds {
                    range_reads(expr, bound, reads);
                }
            }
        }
        Expr::Paren(expr)
        | Expr::Unary(_, expr)
        | Expr::Fact(expr)
        | Expr::Field(expr, _)
        | Expr::Conv(expr, _) => range_reads(expr, bound, reads),
        Expr::Binary(_, a, b) => {
            range_reads(a, bound, reads);
            range_reads(b, bound, reads);
        }
        Expr::Call(expr, args) | Expr::Index(expr, args) => {
            range_reads(expr, bound, reads);
            for expr in args {
                range_reads(expr, bound, reads);
            }
        }
        Expr::Matrix(rows) => {
            for expr in rows.iter().flatten() {
                range_reads(expr, bound, reads);
            }
        }
        _ => {}
    }
}

fn implicit_range_reads(source: &Source) -> Vec<Name> {
    let mut reads = Vec::new();
    let mut bound = Vec::new();
    match source {
        Source::Fragment(expr) | Source::Statement(Stmt::Eval { expr, .. }) => {
            range_reads(expr, &mut bound, &mut reads);
        }
        Source::Statement(Stmt::Def { rhs, .. }) | Source::Statement(Stmt::Global { rhs, .. }) => {
            if let Source::Statement(Stmt::Def {
                target: Target::Func(_, params),
                ..
            }) = source
            {
                bound.clone_from(params);
            }
            match rhs {
                Rhs::Expr(expr) => range_reads(expr, &mut bound, &mut reads),
                Rhs::Range { start, next, end } => {
                    for expr in [Some(start), next.as_ref(), Some(end)]
                        .into_iter()
                        .flatten()
                    {
                        range_reads(expr, &mut bound, &mut reads);
                    }
                }
            }
        }
        _ => {}
    }
    reads
}

pub fn build_graph(resolved: &ResolvedDocument) -> DependencyGraph {
    let mut graph = DiGraph::new();
    let nodes: Vec<_> = (0..resolved.regions.len())
        .map(|i| graph.add_node(i))
        .collect();
    for use_region in 0..resolved.regions.len() {
        for definition in incoming_definitions(resolved, use_region) {
            graph.update_edge(nodes[definition], nodes[use_region], ());
        }
    }
    ordered_graph(graph)
}

/// 영역이 읽는 이름: uses·calls·암묵 범위 읽기(중복 가능).
pub(crate) fn referenced_names(region: &ResolvedRegion) -> Vec<Name> {
    let implicit = region
        .source
        .as_ref()
        .and_then(|s| s.as_ref().ok())
        .map(implicit_range_reads)
        .unwrap_or_default();
    region
        .deps
        .uses
        .iter()
        .chain(&region.deps.calls)
        .cloned()
        .chain(implicit)
        .collect()
}

/// 전체 구성과 증분 갱신이 같은 uses·calls·암묵 범위 읽기 계약을 쓴다.
fn incoming_definitions(resolved: &ResolvedDocument, use_region: usize) -> BTreeSet<usize> {
    let region = &resolved.regions[use_region];
    let mut incoming = BTreeSet::new();
    for name in &referenced_names(region) {
        if let Some(binding) = resolved.visible(region.scope, use_region, name) {
            if binding.ambiguous {
                continue;
            }
            for &definition in &binding.definitions {
                incoming.insert(definition);
            }
        }
    }
    incoming
}

/// 정의 위치와 이름이 불변이므로 사용 영역 하나의 incoming 변만 달라진다.
/// 변 집합이 같으면 Kahn 순서와 SCC도 재사용한다.
pub(crate) fn update_region(
    graph: &mut DependencyGraph,
    resolved: &ResolvedDocument,
    index: usize,
) {
    let node = NodeIndex::new(index);
    let incoming = incoming_definitions(resolved, index);
    let old: BTreeSet<_> = graph
        .graph
        .neighbors_directed(node, Incoming)
        .map(|n| graph.graph[n])
        .collect();
    if old == incoming {
        return;
    }
    for definition in old.difference(&incoming) {
        // remove_edge는 마지막 변을 옮기므로 변 번호를 미리 모아 두지 않는다.
        if let Some(edge) = graph.graph.find_edge(NodeIndex::new(*definition), node) {
            graph.graph.remove_edge(edge);
        }
    }
    for definition in incoming.difference(&old) {
        graph
            .graph
            .update_edge(NodeIndex::new(*definition), node, ());
    }
    // 변이 달라졌을 때만 SCC·문서순 Kahn을 전체 재계산한다.
    let updated = ordered_graph(std::mem::take(&mut graph.graph));
    *graph = updated;
}

fn ordered_graph(graph: DiGraph<usize, ()>) -> DependencyGraph {
    let nodes: Vec<_> = graph.node_indices().collect();
    let mut cycles: Vec<Vec<usize>> = tarjan_scc(&graph)
        .into_iter()
        .filter(|scc| scc.len() > 1 || scc.first().is_some_and(|&n| graph.contains_edge(n, n)))
        .map(|scc| {
            let mut ids: Vec<_> = scc.into_iter().map(|n| graph[n]).collect();
            ids.sort_unstable();
            ids
        })
        .collect();
    cycles.sort();
    let cyclic: BTreeSet<_> = cycles.iter().flatten().copied().collect();
    // 순환 노드의 오류 값은 먼저 준비한다. 하류는 남겨 평가기가 오류를 전파한다.
    let mut indegrees: Vec<_> = nodes
        .iter()
        .map(|&node| {
            graph
                .neighbors_directed(node, Incoming)
                .filter(|&from| !cyclic.contains(&graph[from]))
                .count()
        })
        .collect();
    // Kahn: 데이터 의존만 지키고, 동시에 평가 가능하면 문서 순서로 고른다.
    let mut ready: BTreeSet<_> = (0..nodes.len())
        .filter(|i| !cyclic.contains(i) && indegrees[*i] == 0)
        .collect();
    let mut order = Vec::new();
    while let Some(index) = ready.pop_first() {
        order.push(index);
        for next in graph.neighbors_directed(nodes[index], Outgoing) {
            let next = graph[next];
            if cyclic.contains(&next) {
                continue;
            }
            indegrees[next] -= 1;
            if indegrees[next] == 0 {
                ready.insert(next);
            }
        }
    }
    DependencyGraph {
        graph,
        cycles,
        order,
    }
}
