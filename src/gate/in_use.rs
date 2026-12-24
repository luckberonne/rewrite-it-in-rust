//! `gate --unit`: does the program reach the port that is being judged? The other checks cannot
//! tell: the cases run it through a driver, and the original's tests run the original.

use super::context::Context;
use super::{Check, Status};
use crate::contract::{self, Connect};
use crate::next::{Reach, UNUSED};
use std::path::Path;

const HOW: &str = "connect it: change the unit's file or what imports it so that they call the port, or the build so that it links the port; keep what the original did. Two honest cases give no sign: a leaf of a program that is rewritten whole (a person sets `connect = \"end\"` in [gate] before the pin) and a C file that forwards to the port and stays in the build (a person adds `[[gate.skip]] check = \"in_use\"` with the reason)";

/// `each`, when the contract on disk or the pinned one says so.
fn each(ctx: &Context) -> bool {
    let pinned = match ctx.base.read(Path::new(contract::FILE)) {
        Ok(Some(bytes)) => contract::raw(&String::from_utf8_lossy(&bytes))
            .ok()
            .and_then(|f| f.gate.connect),
        _ => None,
    };
    pinned == Some(Connect::Each) || contract::connect(&ctx.dir) == Some(Connect::Each)
}

fn not_applicable(reason: String) -> Check {
    let mut c = Check::pass("in_use", reason);
    c.status = Status::NotApplicable;
    c
}

/// The check, unless the contract skips it, and the words for the line of its own.
fn judge(ctx: &Context, id: &str) -> (Check, Option<String>) {
    let reach = match crate::next::reach_of(&ctx.dir, id) {
        Ok(r) => r,
        Err(e) => Reach::Unknown(format!("{e:#}")),
    };
    let (why, unknown) = match reach {
        Reach::Used(how) => {
            let text = format!(
                "{how}. That the program runs the port is not checked: code that never runs looks the same"
            );
            return (Check::pass("in_use", text), None);
        }
        Reach::Whole => {
            let text = format!(
                "nothing uses {id} and the command for the original runs it: the port is the program"
            );
            return (not_applicable(text), None);
        }
        Reach::Unused => (
            format!("the program was not seen to use the port of {id}: {UNUSED}"),
            false,
        ),
        Reach::Unknown(why) => (
            format!("nothing can tell whether {id} is used: {why}"),
            true,
        ),
    };
    let check = match (each(ctx), unknown) {
        (false, _) => not_applicable(format!("not in use yet: {why}")),
        (true, false) => Check::fail("in_use", why.clone()).fix(HOW),
        (true, true) => Check::not_checked("in_use", why.clone()).fix(HOW),
    };
    (check, Some(why))
}

/// Add the check to `checks`, and keep the original's tests from reading as proof of a unit they
/// may never run.
pub(super) fn check(ctx: &Context, id: &str, checks: &mut Vec<Check>) -> Option<String> {
    if let Some(reason) = ctx.skipped("in_use") {
        checks.push(not_applicable(format!("declared not applicable: {reason}")));
        return None;
    }
    let (check, not_in_use) = judge(ctx, id);
    if not_in_use.is_some() {
        for c in checks.iter_mut().filter(|c| c.id == "original_tests") {
            if c.status == Status::Pass {
                c.reason = format!(
                    "they say nothing of {id}, which may not be used: {}",
                    c.reason
                );
            }
        }
    }
    checks.push(check);
    not_in_use
}
