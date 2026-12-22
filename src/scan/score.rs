//! Which unit to port first, and why.

use crate::graph;
use crate::lang::Family;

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

pub(super) fn score_unit(u: &graph::UnitNode) -> (i32, Vec<String>) {
    let mut score = 100 - 10 * u.wave as i32;
    let mut reasons = Vec::new();
    if u.tangled {
        score -= 40;
        reasons.push("in a dependency cycle: cut the cycle before porting".to_string());
    } else if u.wave == 0 {
        reasons.push("leaf: depends on nothing internal".to_string());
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
    let header_only = u.files.iter().all(|f| {
        matches!(
            f.rsplit('.').next(),
            Some("h" | "hpp" | "hh" | "hxx" | "inl")
        )
    });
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
