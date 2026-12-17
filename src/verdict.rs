//! "Should you rewrite it in Rust?" — an honest, explainable heuristic.
//!
//! The Rust Evangelism Strike Force, but with a conscience: the score can and
//! will tell you not to do it.

use crate::lang::{Family, Lang};
use crate::ui::{pct, thousands};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    AlreadyRust,
    BlazinglyJustified,
    Approved,
    HotPathsOnly,
    PleaseDont,
    NothingToScan,
}

#[derive(Debug, Clone, Serialize)]
pub struct Verdict {
    /// 0–100 "crab score". Higher = stronger case for Rust.
    pub score: u8,
    pub tier: Tier,
    pub title: String,
    pub summary: String,
    pub pros: Vec<String>,
    pub cons: Vec<String>,
}

pub struct Inputs<'a> {
    /// (language, non-test code lines)
    pub languages: &'a [(Lang, usize)],
    pub total_code: usize,
    pub test_code: usize,
    pub declared_deps: usize,
    pub mapped_deps: usize,
    pub gui: &'a [String],
    pub ui_files: usize,
    pub units: usize,
    pub tangled_units: usize,
}

fn share(langs: &[(Lang, usize)], total: usize, f: impl Fn(Lang) -> bool) -> f64 {
    if total == 0 {
        return 0.0;
    }
    langs
        .iter()
        .filter(|(l, _)| f(*l))
        .map(|(_, c)| *c)
        .sum::<usize>() as f64
        / total as f64
}

pub fn tier_for(score: u8) -> Tier {
    match score {
        80..=100 => Tier::BlazinglyJustified,
        60..=79 => Tier::Approved,
        40..=59 => Tier::HotPathsOnly,
        _ => Tier::PleaseDont,
    }
}

pub fn title(tier: Tier) -> (&'static str, &'static str) {
    match tier {
        Tier::BlazinglyJustified => (
            "🦀🦀🦀 BLAZINGLY JUSTIFIED",
            "Strong case for Rust. Go incremental anyway: seam first, leaf modules, parity at every step.",
        ),
        Tier::Approved => (
            "🦀🦀 STRIKE FORCE APPROVED (incrementally)",
            "Worth it with a plan: fix the cons below, then port leaf-first behind a stable boundary.",
        ),
        Tier::HotPathsOnly => (
            "🦀 HOT PATHS ONLY",
            "Don't rewrite everything. Profile, then move the hot or risky parts into Rust behind a binding.",
        ),
        Tier::PleaseDont => (
            "🛑 PLEASE DON'T (yet)",
            "The Strike Force has a conscience. Fix the blockers below first, or keep this codebase as it is.",
        ),
        Tier::AlreadyRust => (
            "✅ ALREADY RUST",
            "It's already Rust. Run `cargo riir audit`, then go touch grass.",
        ),
        Tier::NothingToScan => ("🤷 NOTHING TO OXIDIZE", "No source files found here."),
    }
}

fn verdict(score: u8, tier: Tier, pros: Vec<String>, cons: Vec<String>) -> Verdict {
    let (title, summary) = title(tier);
    Verdict {
        score,
        tier,
        title: title.to_string(),
        summary: summary.to_string(),
        pros,
        cons,
    }
}

/// From this share on, the rewrite has happened; what is left is detail.
const ALREADY_RUST: f64 = 0.8;

/// What the memory-unsafe share is made of. The C family goes by its usual name; with Zig or
/// Pascal in it, the languages actually present are listed, biggest first.
fn unsafe_names(langs: &[(Lang, usize)]) -> String {
    let mut found: Vec<(Lang, usize)> = langs
        .iter()
        .copied()
        .filter(|(l, code)| l.family() == Family::MemoryUnsafe && *code > 0)
        .collect();
    if found
        .iter()
        .all(|(l, _)| matches!(l, Lang::C | Lang::Cpp | Lang::ObjectiveC))
    {
        return "C/C++/Objective-C".to_string();
    }
    found.sort_by_key(|a| std::cmp::Reverse(a.1));
    let names: Vec<&str> = found.iter().map(|(l, _)| l.name()).collect();
    names.join("/")
}

pub fn evaluate(i: &Inputs) -> Verdict {
    let total = i.total_code;
    if total == 0 {
        return verdict(0, Tier::NothingToScan, Vec::new(), Vec::new());
    }
    let langs = i.languages;
    let fam = |f: Family| share(langs, total, move |l| l.family() == f);
    let rust = fam(Family::Rust);
    if rust >= ALREADY_RUST {
        let mut left = Vec::new();
        if rust < 0.99 {
            left.push(format!(
                "{} is still another language (bindings, scripts, UI): port it only if it earns its place",
                pct(((1.0 - rust) * 100.0).round() as usize, 100)
            ));
        }
        return verdict(
            100,
            Tier::AlreadyRust,
            vec![format!(
                "{} of the code is already Rust",
                pct((rust * 100.0) as usize, 100)
            )],
            left,
        );
    }

    let dominant = langs
        .iter()
        .filter(|(l, _)| *l != Lang::Rust)
        .max_by_key(|(_, c)| *c)
        .map(|(l, _)| *l)
        .unwrap_or(Lang::C);
    let mut score: f64 = 50.0;
    let mut pros = Vec::new();
    let mut cons = Vec::new();
    let p = |x: f64| pct((x * 1000.0) as usize, 1000);

    let unsafe_share = fam(Family::MemoryUnsafe);
    if unsafe_share >= 0.1 {
        score += 30.0 * unsafe_share;
        pros.push(format!(
            "{} of the code is {}: memory-safety bugs are the textbook reason to rewrite it in Rust",
            p(unsafe_share),
            unsafe_names(langs)
        ));
    }
    if rust >= 0.1 {
        score += 5.0;
        pros.push(format!(
            "{} is already Rust: the migration has started",
            p(rust)
        ));
    }
    if fam(Family::ManagedFast) >= 0.5 {
        score -= 10.0;
        cons.push(format!(
            "Mostly {}: already memory-safe and fast. Rust pays off in hot paths, latency-critical services and shared libraries, not as a blanket rewrite",
            dominant.name()
        ));
    }
    if fam(Family::Dynamic) >= 0.5 {
        score -= 10.0;
        pros.push(format!(
            "Mostly {}: Rust extensions ({}) give big wins on CPU-bound hot paths",
            dominant.name(),
            dominant.interop().tools.first().copied().unwrap_or("FFI")
        ));
        cons.push(format!(
            "A full rewrite trades {}'s iteration speed for performance you may not need: profile first",
            dominant.name()
        ));
    }
    if fam(Family::Script) >= 0.3 {
        score += 15.0;
        pros.push(
            "Shell scripts → a typed CLI with real error handling is a classic, low-risk RIIR"
                .to_string(),
        );
    }
    if langs.iter().any(|(l, c)| *l == Lang::Cobol && *c > 0) {
        score -= 5.0;
        cons.push(
            "COBOL detected. The Strike Force salutes your courage: go batch job by batch job and diff every output record"
                .to_string(),
        );
    }
    if langs.iter().any(|(l, c)| *l == Lang::Fortran && *c > 0) {
        pros.push(
            "Fortran kernels: bind(C) makes an incremental port straightforward (use tolerance-based parity for floats)"
                .to_string(),
        );
    }

    let all_lines = total + i.test_code;
    let test_ratio = i.test_code as f64 / all_lines as f64;
    if test_ratio >= 0.10 {
        score += 10.0;
        pros.push(format!(
            "Tests are {} of all lines: you already have a parity oracle",
            p(test_ratio)
        ));
    } else if i.test_code > 0 {
        score += 5.0;
        pros.push(format!(
            "Some tests ({}): grow them into characterization tests before porting",
            if test_ratio < 0.01 {
                "under 1%".to_string()
            } else {
                p(test_ratio)
            }
        ));
    } else {
        score -= 15.0;
        cons.push(
            "No tests found: write characterization tests BEFORE porting a single line".to_string(),
        );
    }

    match total {
        0..2_000 => {
            score += 10.0;
            pros.push(format!(
                "Small ({} lines): a focused rewrite is realistic",
                thousands(total)
            ));
        }
        2_000..20_000 => {
            score += 5.0;
            pros.push(format!(
                "Medium ({} lines): a few incremental iterations",
                thousands(total)
            ));
        }
        20_000..200_000 => cons.push(format!(
            "Large ({} lines): incremental only, no big-bang rewrite",
            thousands(total)
        )),
        _ => {
            score -= 10.0;
            cons.push(format!(
                "Huge ({} lines): strangler pattern over a long time; port the riskiest component and re-evaluate",
                thousands(total)
            ));
        }
    }

    if i.declared_deps >= 3 {
        let ratio = i.mapped_deps as f64 / i.declared_deps as f64;
        if ratio >= 0.8 {
            score += 5.0;
            pros.push(format!(
                "{}/{} runtime dependencies have known Rust equivalents",
                i.mapped_deps, i.declared_deps
            ));
        } else if ratio < 0.5 {
            score -= 10.0;
            cons.push(format!(
                "Only {}/{} runtime dependencies have known Rust equivalents: budget for wrappers or rewrites (`cargo riir crates <name>`)",
                i.mapped_deps, i.declared_deps
            ));
        }
    }

    if !i.gui.is_empty() || i.ui_files >= 5 {
        score -= 10.0;
        let what = if i.gui.is_empty() {
            format!("{} UI files", i.ui_files)
        } else {
            i.gui.join(", ")
        };
        cons.push(format!(
            "GUI/frontend code detected ({what}): port the core, keep the UI (or redo it last)"
        ));
    }

    if i.units >= 5 {
        let tangled = i.tangled_units as f64 / i.units as f64;
        if tangled > 0.3 {
            score -= 5.0;
            cons.push(format!(
                "{} of modules sit in dependency cycles: carve seams before porting",
                p(tangled)
            ));
        }
    }

    let score = score.round().clamp(0.0, 100.0) as u8;
    verdict(score, tier_for(score), pros, cons)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(langs: &[(Lang, usize)], tests: usize) -> Verdict {
        let total = langs.iter().map(|(_, c)| c).sum();
        evaluate(&Inputs {
            languages: langs,
            total_code: total,
            test_code: tests,
            declared_deps: 0,
            mapped_deps: 0,
            gui: &[],
            ui_files: 0,
            units: 0,
            tangled_units: 0,
        })
    }

    #[test]
    fn tested_c_library_is_a_strong_case() {
        let v = eval(&[(Lang::C, 15_000)], 3_000);
        assert!(matches!(v.tier, Tier::BlazinglyJustified), "{v:?}");
    }

    #[test]
    fn untested_go_service_is_not() {
        let v = eval(&[(Lang::Go, 50_000)], 0);
        assert!(matches!(v.tier, Tier::PleaseDont), "{v:?}");
    }

    #[test]
    fn python_is_hot_paths_only() {
        let v = eval(&[(Lang::Python, 8_000)], 1_500);
        assert!(matches!(v.tier, Tier::HotPathsOnly), "{v:?}");
    }

    #[test]
    fn rust_is_already_rust() {
        let v = eval(&[(Lang::Rust, 5_000), (Lang::Shell, 100)], 0);
        assert!(matches!(v.tier, Tier::AlreadyRust));
    }

    #[test]
    fn empty_is_nothing() {
        let v = eval(&[], 0);
        assert!(matches!(v.tier, Tier::NothingToScan));
    }
}
