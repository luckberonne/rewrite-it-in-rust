//! What to do about a dependency cycle: port it whole when it is small, else cut the cheapest edges.
//!
//! "Cheapest" counts imports: an edge that one `import` line makes is easier to remove than one
//! that thirty call sites depend on. It is a heuristic over the graph, not a refactoring.

use super::UnitNode;
use super::waves::tarjan;
use serde::Serialize;
use std::collections::HashSet;

/// A cycle of at most this many modules and lines is ported as one unit.
const SMALL_UNITS: usize = 3;
const SMALL_LINES: usize = 1000;
/// Edges tried as a single cut that ends the cycle: bounds the work on a huge tangle.
const TRIED: usize = 200;
/// Cuts listed before giving up: past this the advice is "this is not a cycle, it is the design".
const MAX_CUTS: usize = 20;

/// `from` stops importing `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cut {
    pub from: String,
    pub to: String,
    /// Imports in `from` that lead to `to`: what has to change.
    pub references: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CycleAdvice {
    pub units: usize,
    /// Code lines of every module in the cycle.
    pub code: usize,
    /// Small enough to be ported as one unit: no cut needed.
    pub port_whole: bool,
    /// The cheapest edges whose removal ends the cycle. Empty when `port_whole`.
    pub cuts: Vec<Cut>,
    /// With `cuts` applied no cycle is left. False when the list was cut short.
    pub complete: bool,
}

type Edge = (usize, usize, usize);

/// Advice for each cycle (groups of unit indices), in the same order.
pub(super) fn advise(units: &[UnitNode], cycles: &[Vec<usize>]) -> Vec<CycleAdvice> {
    cycles.iter().map(|c| one(units, c)).collect()
}

fn one(units: &[UnitNode], members: &[usize]) -> CycleAdvice {
    let code = members.iter().map(|&m| units[m].code).sum();
    let mut advice = CycleAdvice {
        units: members.len(),
        code,
        port_whole: members.len() <= SMALL_UNITS && code <= SMALL_LINES,
        cuts: Vec::new(),
        complete: true,
    };
    if advice.port_whole {
        return advice;
    }
    let set: HashSet<usize> = members.iter().copied().collect();
    let mut edges: Vec<Edge> = Vec::new();
    for &m in members {
        for (&d, &r) in units[m].deps.iter().zip(&units[m].refs) {
            if set.contains(&d) {
                edges.push((m, d, r));
            }
        }
    }
    edges.sort_by(|a, b| {
        a.2.cmp(&b.2)
            .then_with(|| units[a.0].id.cmp(&units[b.0].id))
            .then_with(|| units[a.1].id.cmp(&units[b.1].id))
    });
    let (cuts, complete) = cheapest(members, &edges);
    advice.complete = complete;
    advice.cuts = cuts
        .iter()
        .map(|&(f, t, r)| Cut {
            from: units[f].id.clone(),
            to: units[t].id.clone(),
            references: r,
        })
        .collect();
    advice
}

fn total(cuts: &[Edge]) -> usize {
    cuts.iter().map(|c| c.2).sum()
}

/// The cheaper of one edge that ends the cycle alone, and the cheapest edges taken one by one.
fn cheapest(members: &[usize], edges: &[Edge]) -> (Vec<Edge>, bool) {
    let (greedy, complete) = greedy(members, edges);
    let single = edges
        .iter()
        .take(TRIED)
        .find(|e| acyclic(members, edges, &[**e]));
    match single {
        Some(&e) if total(&[e]) <= total(&greedy) || !complete => (vec![e], true),
        _ => (greedy, complete),
    }
}

/// Removes the cheapest edge of what is still a cycle, until none is left.
fn greedy(members: &[usize], edges: &[Edge]) -> (Vec<Edge>, bool) {
    let mut cut: Vec<Edge> = Vec::new();
    while cut.len() < MAX_CUTS {
        match cheapest_on_cycle(members, edges, &cut) {
            Some(e) => cut.push(e),
            None => return (cut, true),
        }
    }
    let done = cheapest_on_cycle(members, edges, &cut).is_none();
    (cut, done)
}

/// The cheapest edge that is still inside a cycle once `cut` is gone.
fn cheapest_on_cycle(members: &[usize], edges: &[Edge], cut: &[Edge]) -> Option<Edge> {
    let comps = components(members, edges, cut);
    let mut comp_of = std::collections::HashMap::new();
    for (i, c) in comps.iter().enumerate().filter(|(_, c)| c.len() > 1) {
        for &n in c {
            comp_of.insert(n, i);
        }
    }
    edges
        .iter()
        .find(|e| {
            !cut.contains(e)
                && comp_of
                    .get(&e.0)
                    .is_some_and(|c| comp_of.get(&e.1) == Some(c))
        })
        .copied()
}

fn acyclic(members: &[usize], edges: &[Edge], cut: &[Edge]) -> bool {
    components(members, edges, cut).iter().all(|c| c.len() == 1)
}

/// Strongly connected components of the cycle's modules, without the edges in `cut`.
/// Their numbers are local to `members`, then translated back.
fn components(members: &[usize], edges: &[Edge], cut: &[Edge]) -> Vec<Vec<usize>> {
    let pos: std::collections::HashMap<usize, usize> =
        members.iter().enumerate().map(|(i, &m)| (m, i)).collect();
    let mut adj = vec![Vec::new(); members.len()];
    for e in edges.iter().filter(|e| !cut.contains(e)) {
        if let (Some(a), Some(b)) = (pos.get(&e.0), pos.get(&e.1)) {
            adj[*a].push(*b);
        }
    }
    tarjan(&adj)
        .into_iter()
        .map(|c| c.into_iter().map(|i| members[i]).collect())
        .collect()
}
