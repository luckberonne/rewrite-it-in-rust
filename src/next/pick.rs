//! Which unit comes next: nothing internal missing, certain leaves first, then the plan's order.
//!
//! A cycle is one unit, because its modules cannot be ported one by one: each needs the others
//! to compile. It is offered only when it is small enough to port whole; otherwise the plan's
//! cuts come first, and `next` says so.

use crate::graph::CycleAdvice;
use crate::scan::{ScanReport, Unit};
use std::collections::{BTreeMap, HashMap, HashSet};

/// What is already done or set aside, from every place that can say so.
#[derive(Default)]
pub struct Progress {
    /// Passed the gate, ported (`riir.ported.toml`), or ticked in the plan.
    pub done: HashSet<String>,
    /// Ticked by hand in the plan, to say so in the report.
    pub ticked: HashSet<String>,
    /// Id (a cycle's modules too) and why.
    pub parked: BTreeMap<String, String>,
    /// The plan's rows in file order: a person's order wins over the scan's.
    pub order: Vec<String>,
}

/// One unit, or a cycle that is ported whole.
pub struct Group<'a> {
    /// The id the state file uses: the unit, or the first module of a cycle.
    pub lead: String,
    pub members: Vec<&'a Unit>,
    pub advice: Option<&'a CycleAdvice>,
}

impl Group<'_> {
    pub fn code(&self) -> usize {
        self.members.iter().map(|u| u.code).sum()
    }

    pub fn certain(&self) -> bool {
        self.members.iter().all(|u| u.certain)
    }

    /// An `__init__.py` with nothing in it: no code to port, so nothing waits for it.
    pub fn has_no_code(&self) -> bool {
        self.members.iter().all(|u| has_no_code(u))
    }

    pub fn ids(&self) -> Vec<String> {
        self.members.iter().map(|u| u.id.clone()).collect()
    }

    pub fn includes(&self, id: &str) -> bool {
        self.members.iter().any(|u| u.id == id)
    }
}

pub fn has_no_code(u: &Unit) -> bool {
    u.code == 0 && !crate::plan::is_by_hand(u)
}

/// Every unit of the scan, with the modules of each cycle together.
pub fn groups(r: &ScanReport) -> Vec<Group<'_>> {
    let by_id: HashMap<&str, &Unit> = r.units.iter().map(|u| (u.id.as_str(), u)).collect();
    let mut in_cycle: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for (i, cycle) in r.cycles.iter().enumerate() {
        let mut members: Vec<&Unit> = cycle
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).copied())
            .collect();
        members.sort_by(|a, b| a.id.cmp(&b.id));
        let Some(first) = members.first() else {
            continue;
        };
        in_cycle.extend(members.iter().map(|u| u.id.as_str()));
        out.push(Group {
            lead: first.id.clone(),
            members,
            advice: r.cycle_advice.get(i),
        });
    }
    for u in r.units.iter().filter(|u| !in_cycle.contains(u.id.as_str())) {
        out.push(Group {
            lead: u.id.clone(),
            members: vec![u],
            advice: None,
        });
    }
    out
}

/// Why a unit cannot be ported yet.
#[derive(Debug, Clone)]
pub enum Block {
    /// It imports these, which are not ported.
    Waits(Vec<String>),
    /// It imports a parked unit.
    Parked(String, String),
    /// A cycle too big to port whole.
    BigCycle(String),
}

pub enum Pick<'a> {
    Ready {
        group: Group<'a>,
        /// The next ones after it, for the "after this" line.
        then: Vec<String>,
    },
    Nothing {
        done: usize,
        total: usize,
        blocks: Vec<(String, Block)>,
    },
}

fn is_done(g: &Group, p: &Progress) -> bool {
    g.members.iter().all(|u| p.done.contains(&u.id))
}

fn blocked(g: &Group, all: &[Group], p: &Progress) -> Option<Block> {
    if let Some(a) = g.advice.filter(|a| !a.port_whole) {
        let cut = a.cuts.first().map_or_else(String::new, |c| {
            format!("; cheapest cut: {} stops importing {}", c.from, c.to)
        });
        return Some(Block::BigCycle(format!(
            "is a cycle of {} modules ({} lines), too big to port whole{cut}",
            g.members.len(),
            a.code
        )));
    }
    let mut waits = Vec::new();
    for dep in g.members.iter().flat_map(|u| &u.depends_on) {
        if g.includes(dep) || p.done.contains(dep) {
            continue;
        }
        if let Some(why) = p.parked.get(dep) {
            return Some(Block::Parked(dep.clone(), why.clone()));
        }
        let group = all.iter().find(|o| o.includes(dep));
        if group.is_some_and(Group::has_no_code) {
            continue;
        }
        let lead = group.map_or(dep.as_str(), |o| o.lead.as_str());
        if !waits.iter().any(|w| w == lead) {
            waits.push(lead.to_string());
        }
    }
    (!waits.is_empty()).then_some(Block::Waits(waits))
}

/// The plan's position of the group: the earliest row of any of its modules.
fn position(g: &Group, p: &Progress) -> usize {
    g.members
        .iter()
        .filter_map(|u| p.order.iter().position(|id| *id == u.id))
        .min()
        .unwrap_or(usize::MAX)
}

pub fn pick<'a>(all: Vec<Group<'a>>, p: &Progress) -> Pick<'a> {
    let total = all.len();
    let done = all.iter().filter(|g| is_done(g, p)).count();
    let mut ready = Vec::new();
    let mut blocks = Vec::new();
    for (scan_order, g) in all.iter().enumerate() {
        if is_done(g, p) || g.members.iter().any(|u| p.parked.contains_key(&u.id)) {
            continue;
        }
        match blocked(g, &all, p) {
            Some(b) => blocks.push((g.lead.clone(), b)),
            None => ready.push((!g.certain(), position(g, p), scan_order)),
        }
    }
    ready.sort_unstable();
    let leads: Vec<String> = ready.iter().map(|&(_, _, i)| all[i].lead.clone()).collect();
    let Some(&(_, _, first)) = ready.first() else {
        return Pick::Nothing {
            done,
            total,
            blocks,
        };
    };
    let mut all = all;
    let group = all.swap_remove(first);
    Pick::Ready {
        group,
        then: leads.into_iter().skip(1).take(3).collect(),
    }
}

/// Why the group cannot be ported now, in words for "it …", or `None` when it can.
pub fn why_blocked(g: &Group, all: &[Group], p: &Progress) -> Option<String> {
    blocked(g, all, p).map(|b| super::describe(&b))
}
