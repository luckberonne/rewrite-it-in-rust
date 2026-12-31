//! `next --resume` and the text of every answer: where the work stands, and what must not change.

use super::pick::{Group, Progress};
use super::state::{State, Status};
use super::{Answer, Counts, FILE, brief};
use serde::Serialize;

/// What holds whatever the agent remembers. Short, because it is read at the start of every context.
pub const INVARIANTS: &[&str] = &[
    "Do not edit what judges the port: riir.toml, its cases, corpus and known failures, the original's files, riir.ported.toml. `gate` compares with the pinned commit and fails if they changed. Do not edit riir.migrate.toml either: the gate does not compare it, only the tool may write it.",
    "Only `cargo riir gate --unit <id>` decides a unit is done. Do not mark it done, tick it, or run `ported add` yourself.",
    "A difference is never accepted, and the contract never loosened, by the agent: stop and ask the person. Keep the question with `cargo riir unit ask` first: the session may not be there for the answer.",
    "Port what the original does, bugs included. Cleaner Rust is a later pass with the same gate.",
    "One unit at a time. Commit after each step; never `git stash` or `git reset --hard`.",
];

#[derive(Debug, Serialize)]
pub struct Where {
    pub unit: String,
    pub status: Status,
    pub attempts: u32,
    pub repeats: u32,
    pub pin: Option<String>,
    pub last_fingerprint: Option<String>,
}

/// A question to the person, and what they said.
#[derive(Debug, Clone, Serialize)]
pub struct Asked {
    /// For `cargo riir unit answer`.
    pub number: usize,
    pub unit: Option<String>,
    pub question: String,
    pub answer: Option<String>,
}

/// The questions that wait, and with `all` also the answers that still matter: the ones about a
/// unit that has not passed, or about none.
pub fn asked(st: &State, all: bool) -> Vec<Asked> {
    let matters = |unit: Option<&str>| unit.is_none_or(|u| st.status(u) != Status::Passed);
    st.question
        .iter()
        .enumerate()
        .filter(|(_, q)| q.answer.is_none() || all && matters(q.unit.as_deref()))
        .map(|(n, q)| Asked {
            number: n + 1,
            unit: q.unit.clone(),
            question: q.text.clone(),
            answer: q.answer.clone(),
        })
        .collect()
}

/// The questions first: nothing else may matter until they are answered.
fn questions_text(out: &mut String, asked: &[Asked]) {
    let about = |q: &Asked| {
        q.unit
            .as_deref()
            .map_or(String::new(), |u| format!(" [{u}]"))
    };
    let (done, open): (Vec<&Asked>, Vec<&Asked>) = asked.iter().partition(|q| q.answer.is_some());
    if !open.is_empty() {
        out.push_str("\nWaiting for the person (ask again if nobody has; they keep the answer with `cargo riir unit answer <number> \"…\"`, which the agent hooks refuse to an agent):\n");
        for q in open {
            out.push_str(&format!("  {}.{} {}\n", q.number, about(q), q.question));
        }
    }
    if !done.is_empty() {
        out.push_str("\nAnswered by the person:\n");
        for q in done {
            out.push_str(&format!(
                "  {}.{} {}\n     → {}\n",
                q.number,
                about(q),
                q.question,
                q.answer.as_deref().unwrap_or_default()
            ));
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Resume {
    pub current: Option<Where>,
    pub invariants: &'static [&'static str],
}

pub fn build(st: &State, current: Option<&str>) -> Resume {
    let current = current.and_then(|id| {
        let e = st.unit.get(id)?;
        Some(Where {
            unit: id.to_string(),
            status: e.status,
            attempts: e.attempts,
            repeats: e.repeats,
            pin: e.pin.clone(),
            last_fingerprint: e.fingerprint.clone(),
        })
    });
    Resume {
        current,
        invariants: INVARIANTS,
    }
}

/// Counts of the units by state, and the group in progress (porting first, then pinned).
pub fn count(st: &State, groups: &[Group], p: &Progress) -> (Counts, Option<(usize, Status)>) {
    let mut c = Counts {
        total: groups.len(),
        pending: 0,
        pinned: 0,
        porting: 0,
        passed: 0,
        parked: 0,
        done_elsewhere: 0,
        not_in_use: 0,
    };
    let mut current: Option<(usize, Status)> = None;
    for (i, g) in groups.iter().enumerate() {
        let status = st.status(&g.lead);
        let done = g.members.iter().all(|u| p.done.contains(&u.id));
        match status {
            Status::Passed => c.passed += 1,
            _ if done => c.done_elsewhere += 1,
            Status::Parked => c.parked += 1,
            Status::Porting => {
                c.porting += 1;
                current = Some((i, status));
            }
            Status::Pinned => {
                c.pinned += 1;
                if current.is_none_or(|(_, s)| s == Status::Pending) {
                    current = Some((i, status));
                }
            }
            Status::Pending => {
                c.pending += 1;
                // Its pin was taken back to correct the rules: that is not finished.
                if current.is_none() && st.is_reopened(&g.lead) {
                    current = Some((i, status));
                }
            }
        }
    }
    (c, current)
}

fn counts_line(c: &Counts) -> String {
    let plural = if c.total == 1 { "" } else { "s" };
    let mut parts = vec![format!("{} unit{plural}", c.total)];
    for (n, what) in [
        (c.passed, "passed"),
        (c.not_in_use, "of them not in use yet"),
        (c.done_elsewhere, "ported before"),
        (c.porting, "porting"),
        (c.pinned, "pinned"),
        (c.parked, "parked"),
        (c.pending, "pending"),
    ] {
        if n > 0 {
            parts.push(format!("{n} {what}"));
        }
    }
    parts.join(", ")
}

pub fn text(a: &Answer) -> String {
    let mut out = format!("🦀 {}: {}\n", a.project, counts_line(&a.counts));
    for m in &a.missing {
        // A file that is not there is missing; the rest is something to know.
        let what = if m.starts_with("no ") {
            "Missing"
        } else {
            "Note"
        };
        out.push_str(&format!("{what}: {m}\n"));
    }
    if !a.reopened.is_empty() {
        out.push_str(&format!(
            "Reopened, to be pinned and gated again: {}\n",
            a.reopened.join(", ")
        ));
    }
    unused_text(&mut out, a);
    questions_text(&mut out, &a.questions);
    if let Some(r) = &a.resume {
        if let Some(w) = &r.current {
            out.push_str(&format!(
                "\nIn progress: {} [{}], {} attempt(s){}{}\n",
                w.unit,
                w.status,
                w.attempts,
                if w.repeats > 1 {
                    format!(", the same failure {} times in a row", w.repeats)
                } else {
                    String::new()
                },
                w.pin.as_deref().map_or(String::new(), |p| format!(
                    ", cases pinned at {}",
                    p.chars().take(10).collect::<String>()
                )),
            ));
        } else if !a.uncommitted.is_empty() {
            out.push_str(&format!(
                "\nNothing in progress, but a pass is not committed yet ({}): commit it \
                 (with {FILE} and riir.ported.toml) before the next unit.\n",
                a.uncommitted.join(", ")
            ));
        } else {
            out.push_str("\nNothing in progress.\n");
        }
        if !a.not_committed.is_empty() {
            out.push_str(&format!(
                "\nNot committed yet (`git status`): {}\n",
                crate::plan::file_list(&a.not_committed)
            ));
        }
        if !a.weaker.is_empty() {
            out.push_str(
                "\nWeaker than what passed units were judged by: show this to the person.\n",
            );
            for line in &a.weaker {
                out.push_str(&format!("  {line}\n"));
            }
        }
        out.push_str("\nInvariants (they hold whatever the last context remembers):\n");
        for i in r.invariants {
            out.push_str(&format!("  - {i}\n"));
        }
    }
    if !a.parked.is_empty() {
        out.push_str("\nParked:\n");
        for (id, why) in a.parked.iter().take(5) {
            out.push_str(&format!("  {id}: {why}\n"));
        }
    }
    out.push('\n');
    match &a.brief {
        Some(b) => {
            if a.in_progress.is_some() {
                out.push_str(
                    "Pick up where it stopped (`next` always finishes what is started):\n",
                );
            }
            out.push_str(&brief::render(b));
            out.push_str(&steps(b));
        }
        None => {
            for l in &a.nothing {
                out.push_str(l);
                out.push('\n');
            }
        }
    }
    out
}

/// Passed is not the same as used, and whoever reads the counts has to see it.
fn unused_text(out: &mut String, a: &Answer) {
    if a.not_in_use.is_empty() {
        return;
    }
    out.push_str(&format!(
        "\nPassed, not in use yet ({}):\n",
        a.not_in_use.len()
    ));
    // The reason is long, and mostly the same for all.
    let mut left: Vec<&super::NotInUse> = a.not_in_use.iter().collect();
    while let Some(first) = left.first().copied() {
        let (same, others): (Vec<_>, Vec<_>) = left.into_iter().partition(|u| u.why == first.why);
        let units: Vec<&str> = same.iter().map(|u| u.unit.as_str()).collect();
        out.push_str(&format!("  {}: {}\n", units.join(", "), first.why));
        left = others;
    }
    if a.connect.is_none() {
        out.push_str("Ask the person, once for the project: connect each unit as it passes (`connect = \"each\"` in [gate] of riir.toml), or switch at the end (`connect = \"end\"`).\n");
    }
}

/// The commands for the state the unit is in.
fn steps(b: &brief::Brief) -> String {
    let id = &b.unit;
    let mut s = String::from("\nSteps:\n");
    match b.status {
        Status::Pending => {
            s.push_str(&format!("  1. Complete the cases with the original, prove them (`cargo riir diff --self-check`) and commit them, then `cargo riir unit pin {id}`\n"));
            s.push_str("  2. Port it behind the current interface, in a Cargo package in the project folder (`new` of riir.toml names its binary: `cargo init --name <it>`)\n");
            s.push_str(&format!("  3. `cargo riir gate --unit {id}` until it passes (it records each attempt in {FILE})\n"));
        }
        _ => {
            s.push_str("  Port it, then `cargo riir gate --unit ");
            s.push_str(id);
            s.push_str("` (it compares with the pinned cases; the report says what to fix)\n");
        }
    }
    s.push_str(&format!(
        "  Stuck for good: `cargo riir unit park {id} --reason \"…\"`\n"
    ));
    s
}
