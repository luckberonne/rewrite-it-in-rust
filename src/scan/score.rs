//! Which unit to port first, and why.

use crate::graph;
use crate::lang::{Family, Lang};

const PARSER_WORDS: &[&str] = &[
    "pars", "decod", "encod", "codec", "lexer", "token", "serial", "protocol", "json", "xml",
    "csv", "yaml", "image", "png", "jpeg", "compress", "zip", "inflate", "base64", "utf8",
    "unicode", "packet", "crypto", "hash", "checksum", "crc", "url",
];

const UI_WORDS: &[&str] = &[
    "view",
    "widget",
    "dialog",
    "window",
    "screen",
    "page",
    "component",
    "layout",
];

const ENTRY_STEMS: &[&str] = &[
    "main",
    "app",
    "index",
    "__main__",
    "cli",
    "server",
    "program",
    "application",
    "manage",
    "wsgi",
    "asgi",
];

/// `a`, `b` and 3 more
fn a_few<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    const SHOWN: usize = 2;
    let more = names.len().saturating_sub(SHOWN);
    let shown: Vec<String> = names.take(SHOWN).map(|n| format!("`{n}`")).collect();
    match (more, shown.as_slice()) {
        (0, [a, b]) => format!("{a} and {b}"),
        (0, _) => shown.join(", "),
        _ => format!("{} and {more} more", shown.join(", ")),
    }
}

/// Why a unit is where it is in the port order.
fn position(u: &graph::UnitNode, units: &[graph::UnitNode]) -> Option<String> {
    if u.tangled {
        return Some("in a dependency cycle: cut the cycle before porting".to_string());
    }
    if let Some(first) = u.unresolved.first() {
        let imports = a_few(u.unresolved.iter().map(|i| i.import.as_str()));
        if u.unresolved.iter().all(|i| i.reason == graph::INSIDE) {
            return Some(if u.wave == 0 {
                format!("loads alone, but its functions import {imports}")
            } else {
                format!("its functions also import {imports}")
            });
        }
        let doubt = if u.wave == 0 {
            "not certain to be a leaf"
        } else {
            "may depend on more than the plan shows"
        };
        let same = u.unresolved.iter().all(|i| i.reason == first.reason);
        let reason = if same {
            first.reason
        } else {
            "could not be followed"
        };
        return Some(format!("{doubt}: {imports} ({reason})"));
    }
    if u.wave > 0 {
        return None;
    }
    let types = a_few(u.types.iter().map(|&t| units[t].id.as_str()));
    let vendored = a_few(u.vendored.iter().map(String::as_str));
    Some(match (u.types.is_empty(), u.vendored.is_empty()) {
        // A Ruby mixin calls methods that nothing in its file says where to find.
        (true, true) if u.lang == Lang::Ruby => {
            "leaf: names nothing internal (methods from other files are not checked)".to_string()
        }
        (true, true) => "leaf: depends on nothing internal".to_string(),
        (false, true) => format!("leaf at run time: only uses types of {types}"),
        (true, false) => format!("leaf, but it uses vendored code: {vendored}"),
        (false, false) => {
            format!("leaf at run time: uses types of {types}, and vendored code: {vendored}")
        }
    })
}

pub(super) fn score_unit(u: &graph::UnitNode, units: &[graph::UnitNode]) -> (i32, Vec<String>) {
    let mut score = 100 - 10 * u.wave as i32;
    let mut reasons = Vec::from_iter(position(u, units));
    if u.tangled {
        score -= 40;
    }
    match u.code {
        0..=29 => reasons.push("tiny: perfect to wire Rust into the build".to_string()),
        30..=600 => {
            score += 10;
            reasons.push("small enough for one reviewable PR".to_string());
        }
        601..=1500 => {}
        _ => {
            score -= 15;
            reasons.push("large: port it function by function".to_string());
        }
    }
    if u.used_by > 0 {
        score += (u.used_by.min(10) * 2) as i32;
        reasons.push(format!(
            "used by {} module{}",
            u.used_by,
            if u.used_by == 1 { "" } else { "s" }
        ));
    }
    let header_only = header_only(&u.files);
    if header_only {
        score -= 40;
        reasons.insert(0, "header only: little to port on its own".to_string());
    }
    let id = u.id.to_lowercase();
    // Go units are packages ("pkg/parser/*.go"): use the package directory name.
    let base = id.strip_suffix("/*.go").unwrap_or(&id);
    let stem = base.rsplit('/').next().unwrap_or(base);
    if PARSER_WORDS.iter().any(|w| stem.contains(w)) {
        if u.lang.family() == Family::MemoryUnsafe {
            score += 15;
            reasons.push("parses or decodes input: where memory safety pays most".to_string());
        } else {
            score += 5;
            reasons.push("parsing/encoding logic: usually pure and easy to test".to_string());
        }
    }
    let ui_ext = u.files.iter().any(|f| {
        f.rsplit('.')
            .next()
            .is_some_and(|e| matches!(e, "tsx" | "jsx" | "vue" | "svelte"))
    });
    let ui_dir = id.split('/').any(|seg| {
        matches!(
            seg,
            "ui" | "gui" | "views" | "widgets" | "components" | "screens" | "pages" | "frontend"
        )
    });
    if ui_ext || ui_dir || UI_WORDS.iter().any(|w| stem.contains(w)) {
        score -= 20;
        reasons.push("UI code: port it last (or never)".to_string());
    }
    if ENTRY_STEMS.contains(&stem) {
        score -= 10;
        reasons.push("entry point: cut it over last".to_string());
    }
    (score, reasons)
}

/// Every file is a header: the unit holds declarations, and the code that uses them is somewhere else.
pub(super) fn header_only(files: &[String]) -> bool {
    files.iter().all(|f| {
        matches!(
            f.rsplit('.').next(),
            Some("h" | "hpp" | "hh" | "hxx" | "inl")
        )
    })
}
