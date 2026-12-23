//! Port order: waves over the strongly connected components of the graph.

use super::UnitNode;

/// Fill in `wave`, `tangled` and `certain` of every unit, and return the cycles, longest first.
pub(super) fn assign(units: &mut [UnitNode]) -> Vec<Vec<usize>> {
    let adj: Vec<Vec<usize>> = units.iter().map(|u| u.deps.clone()).collect();
    let sccs = tarjan(&adj);
    let mut scc_of = vec![0usize; units.len()];
    for (s, comp) in sccs.iter().enumerate() {
        for &n in comp {
            scc_of[n] = s;
        }
    }
    // Tarjan emits SCCs after everything they depend on, so dependencies already have waves.
    let mut scc_wave = vec![0usize; sccs.len()];
    let mut scc_certain = vec![true; sccs.len()];
    for (s, comp) in sccs.iter().enumerate() {
        let mut wave = 0;
        let mut certain = true;
        for &n in comp {
            certain &= units[n].unresolved.is_empty();
            for &d in &adj[n] {
                let ds = scc_of[d];
                if ds != s {
                    wave = wave.max(scc_wave[ds] + 1);
                    certain &= scc_certain[ds];
                }
            }
        }
        scc_wave[s] = wave;
        scc_certain[s] = certain;
    }
    let mut cycles = Vec::new();
    for (s, comp) in sccs.iter().enumerate() {
        if comp.len() > 1 {
            let mut c = comp.clone();
            c.sort_unstable();
            cycles.push(c);
        }
        for &n in comp {
            units[n].wave = scc_wave[s];
            units[n].tangled = comp.len() > 1;
            units[n].certain = scc_certain[s];
        }
    }
    cycles.sort_by_key(|c| std::cmp::Reverse(c.len()));
    cycles
}

/// Iterative Tarjan SCC. Components come out in reverse topological order
/// (a component is emitted after every component it can reach).
pub(super) fn tarjan(adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const UNVISITED: usize = usize::MAX;
    let n = adj.len();
    let mut next_index = 0;
    let mut index = vec![UNVISITED; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut sccs = Vec::new();
    let mut call: Vec<(usize, usize)> = Vec::new();

    for start in 0..n {
        if index[start] != UNVISITED {
            continue;
        }
        index[start] = next_index;
        low[start] = next_index;
        next_index += 1;
        stack.push(start);
        on_stack[start] = true;
        call.push((start, 0));

        while let Some(top) = call.last_mut() {
            let v = top.0;
            if top.1 < adj[v].len() {
                let w = adj[v][top.1];
                top.1 += 1;
                if index[w] == UNVISITED {
                    index[w] = next_index;
                    low[w] = next_index;
                    next_index += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    call.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                call.pop();
                if let Some(&(parent, _)) = call.last() {
                    low[parent] = low[parent].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut comp = Vec::new();
                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(comp);
                }
            }
        }
    }
    sccs
}
