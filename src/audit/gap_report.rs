//! The gaps of a port in the audit: what is left undone, listed with file and line.

use super::AuditReport;
use crate::ui::{bold, dim, red, yellow};

pub(super) fn gate(r: &AuditReport, max: usize) -> Option<String> {
    let certain: Vec<_> = r.gaps.iter().filter(|g| g.certain).collect();
    if certain.len() <= max {
        return None;
    }
    Some(format!(
        "{} certain gap(s) in the port (max {max}): {}: {}",
        certain.len(),
        certain[0].place(),
        certain[0].what
    ))
}

pub(super) fn print(r: &AuditReport, top: usize) {
    if r.gaps.is_empty() {
        return;
    }
    let certain = r.gaps.iter().filter(|g| g.certain).count();
    println!();
    println!(
        "  {} {}",
        bold("Gaps:"),
        dim(&format!(
            "{certain} certain, {} to read (they do not lower the score)",
            r.gaps.len() - certain
        ))
    );
    for g in r.gaps.iter().take(top) {
        let place = if g.certain {
            red(&g.place())
        } else {
            yellow(&g.place())
        };
        println!("   {place} {}", g.what);
    }
    if r.gaps.len() > top {
        println!(
            "     {}",
            dim(&format!(
                "… {} more, see --top and --json",
                r.gaps.len() - top
            ))
        );
    }
}
