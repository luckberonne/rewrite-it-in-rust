//! What the port leaves undone: `todo!()`, panics that say "not implemented", bodies that are
//! empty where the original does work, comments that admit it. Certain gaps fail the gate;
//! suspicious ones are listed with file and line, to be read.

use super::Check;
use super::context::Context;
use crate::gaps::{self, Gap, Originals};

fn line(g: &Gap) -> String {
    format!(
        "{} {}: {}",
        if g.certain { "GAP" } else { "read" },
        g.place(),
        g.what
    )
}

pub(super) fn gaps(ctx: &Context) -> Check {
    let original = ctx
        .req
        .original
        .clone()
        .or_else(|| ctx.keys.original.clone())
        .map(|o| ctx.dir.join(o));
    let originals = original.as_deref().map(Originals::read);
    let scan = gaps::scan(&ctx.dir, originals.as_ref());
    // Said in every answer: without the original, a body that is empty is not known to be a gap.
    let compared = match &originals {
        Some(o) if !o.is_empty() => {
            "bodies compared with the original's functions of the same name"
        }
        Some(_) => {
            "the original has no functions that could be read: bodies were not compared with it"
        }
        None => "no original given: bodies were not compared with it",
    };
    let certain: Vec<&Gap> = scan.certain().collect();
    let read = scan.suspicious().count();
    let listed: Vec<String> = scan.gaps.iter().map(line).collect();
    if let Some(first) = certain.first() {
        return Check::fail(
            "gaps",
            format!(
                "{} gap(s) the port leaves undone, {read} more to read; first: {} {}",
                certain.len(),
                first.place(),
                first.what
            ),
        )
        .fix("write what is missing: no todo!(), no panic that says \"not implemented\", no empty or constant body where the original works")
        .facts(certain.iter().map(|g| g.key.clone()))
        .details(certain.iter().map(|g| line(g)))
        .listed(listed);
    }
    if let Some(first) = scan.unreadable.first() {
        return Check::not_checked(
            "gaps",
            format!("could not read {first}: a gap may be in it"),
        );
    }
    let reason = if read == 0 {
        format!("no gaps found in {} file(s); {compared}", scan.files)
    } else {
        format!("no certain gap, {read} to read below; {compared}")
    };
    Check::pass("gaps", reason).listed(listed)
}
