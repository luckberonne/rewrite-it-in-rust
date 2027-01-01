//! `cargo riir plan`: turn a scan into a leaf-first migration plan (Markdown).

mod by_hand;
mod changes;
mod graph;
mod insight;
mod merge;
mod rows;
mod time;
mod write;

pub use by_hand::{
    ByHand, UNKNOWN, example, example_apart, is_by_hand, list as file_list, units as units_by_hand,
    unread,
};
pub use rows::{Row, rows};
pub use write::write;

use crate::scan::{License, ScanReport, Unit, describe_folders, describe_uncounted};
use crate::ui::{pct, thousands};
use crate::verdict::Tier;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

pub struct PlanOptions<'a> {
    /// Max units listed per wave (0 = all).
    pub per_wave: usize,
    /// What was scanned, as the user wrote it: the plan suggests commands that repeat it.
    pub path: &'a Path,
    pub all_dirs: bool,
}

/// A Markdown code span that survives backticks and line breaks in a file name.
pub(crate) fn code(text: &str) -> String {
    let text = text.replace(['\r', '\n'], " ");
    let mut fence = "`".to_string();
    while text.contains(&fence) {
        fence.push('`');
    }
    let pad = if text.starts_with('`') || text.ends_with('`') {
        " "
    } else {
        ""
    };
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// [`code`] inside a table, where a `|` would end the cell.
pub(crate) fn cell(text: &str) -> String {
    code(text).replace('|', "\\|")
}

/// `cargo riir plan` with the path and flags that select what is planned.
fn plan_command(opts: &PlanOptions) -> String {
    let mut command = "cargo riir plan".to_string();
    let path = opts.path.to_string_lossy();
    if path != "." {
        let plain = path
            .chars()
            .all(|c| c.is_alphanumeric() || "/._-~:\\".contains(c));
        if plain {
            let _ = write!(command, " {path}");
        } else {
            let _ = write!(command, " '{}'", path.replace('\'', "'\\''"));
        }
    }
    if opts.all_dirs {
        command.push_str(" --all-dirs");
    }
    command
}

fn list_all_command(opts: &PlanOptions) -> String {
    plan_command(opts) + " --per-wave 0"
}

/// Every file of the unit is an original that `riir.ported.toml` has ported and that is unchanged.
fn is_ported(u: &Unit, ported: &HashSet<String>) -> bool {
    !u.files.is_empty() && u.files.iter().all(|f| ported.contains(f))
}

fn files_cell(u: &Unit) -> String {
    u.files
        .iter()
        .map(|f| cell(f))
        .collect::<Vec<_>>()
        .join("<br>")
}

/// Units that passed the gate and that the program was not seen to use.
fn unused(md: &mut String, opts: &PlanOptions) {
    let plan = std::fs::read_to_string(opts.path.join(crate::next::PLAN_FILE)).ok();
    let units = crate::next::unused_in(opts.path, plan.as_deref());
    if units.is_empty() {
        return;
    }
    let _ = writeln!(md, "Passed, not in use yet ({}):\n", units.len());
    for u in &units {
        let _ = writeln!(md, "- {}: {}.", cell(&u.unit), u.why);
    }
    md.push('\n');
}

/// What the inventory and the waves do not cover.
fn left_out(md: &mut String, r: &ScanReport) {
    let mut notes = Vec::new();
    if !r.not_counted.is_empty() {
        let kinds = describe_uncounted(&r.not_counted);
        notes.push(format!("Not counted, language unknown: {kinds}."));
    }
    notes.extend(r.unread_manifests());
    for s in &r.skipped {
        notes.push(format!("Skipped `{}`: {}.", s.file, s.reason));
    }
    if r.generated_files > 0 {
        notes.push(format!(
            "{} files written by a generator.",
            r.generated_files
        ));
    }
    notes.extend(describe_folders(&r.folders_left_out));
    for f in &r.left_out {
        notes.push(format!("Left out `{}`: {}.", f.file, f.reason));
    }
    for grammar in &r.generated_from {
        notes.push(format!(
            "Port the grammar `{grammar}`, not the code made from it."
        ));
    }
    if r.rust_side.files > 0 {
        notes.push(format!(
            "{} files that only serve the Rust code in `{}`.",
            r.rust_side.files,
            r.rust_side.dirs.join("`, `")
        ));
    }
    if notes.is_empty() {
        return;
    }
    const SHOWN: usize = 12;
    md.push_str("Left out of this plan:\n\n");
    for note in notes.iter().take(SHOWN) {
        let _ = writeln!(md, "- {note}");
    }
    if notes.len() > SHOWN {
        let _ = writeln!(md, "- …and {} more", notes.len() - SHOWN);
    }
    md.push('\n');
}

/// Every import that could not be followed, for a person to look at.
fn unresolved_section(md: &mut String, r: &ScanReport, opts: &PlanOptions) {
    const SHOWN: usize = 20;
    if r.unresolved.imports == 0 {
        return;
    }
    let limit = if opts.per_wave == 0 {
        usize::MAX
    } else {
        SHOWN
    };
    let _ = writeln!(md, "### Imports missing from the graph\n");
    let _ = writeln!(md, "| File | Import | Why |\n|---|---|---|");
    for i in r.units.iter().flat_map(|u| &u.unresolved).take(limit) {
        let _ = writeln!(
            md,
            "| {} | {} | {} |",
            cell(&i.file),
            cell(&i.import),
            i.reason
        );
    }
    if r.unresolved.imports > limit {
        let _ = writeln!(
            md,
            "\n…and {} more. Run {} to list everything.",
            r.unresolved.imports - limit,
            code(&list_all_command(opts))
        );
    }
    md.push('\n');
}

pub fn render(r: &ScanReport, opts: &PlanOptions) -> String {
    render_keeping(r, opts, &Keep::default())
}

/// What a plan that was there says must be in the new one.
#[derive(Default)]
struct Keep {
    /// Modules (as code spans) to list even beyond `per_wave`.
    listed: HashSet<String>,
    /// Units written by hand: their name, as a code span, and their row.
    by_hand: Vec<(String, String)>,
}

/// [`render`], with what a person did to the previous plan.
fn render_keeping(r: &ScanReport, opts: &PlanOptions, keep: &Keep) -> String {
    let mut md = String::new();
    let ported = crate::ported::finished(opts.path);
    let v = &r.verdict;
    let _ = writeln!(md, "# 🦀 RIIR plan: {}\n", r.project);
    let _ = writeln!(
        md,
        "> Generated by `{}`. It is a heuristic starting point: read it, argue with it, then edit it. \
Keep this file in the repo and tick the boxes as you go.\n",
        r.tool
    );

    // ── Verdict ──
    let _ = writeln!(md, "## Verdict\n");
    let _ = writeln!(md, "**Crab score: {}/100 — {}**\n", v.score, v.title);
    let _ = writeln!(md, "{}\n", v.summary);
    for p in &v.pros {
        let _ = writeln!(md, "- ✅ {p}");
    }
    for c in &v.cons {
        let _ = writeln!(md, "- ⚠️ {c}");
    }
    md.push('\n');

    if !matches!(v.tier, Tier::AlreadyRust) {
        let _ = writeln!(md, "{}\n", License::sentence(r.license.as_ref()));
    }

    // ── Inventory ──
    let _ = writeln!(md, "## Inventory\n");
    let _ = writeln!(
        md,
        "| Language | Files | Code lines | Test lines | Share |\n|---|---:|---:|---:|---:|"
    );
    for l in &r.languages {
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} |",
            l.language,
            l.files,
            thousands(l.code),
            thousands(l.test_code),
            pct(l.code, r.total_code)
        );
    }
    md.push('\n');
    unused(&mut md, opts);
    left_out(&mut md, r);
    if !r.build_systems.is_empty() {
        let _ = writeln!(md, "Build systems: {}\n", r.build_systems.join(", "));
    }

    // A Rust project with a few scripts or examples left around needs no migration plan.
    if matches!(v.tier, Tier::AlreadyRust) {
        let rest: Vec<&str> = r
            .languages
            .iter()
            .filter(|l| l.lang != crate::lang::Lang::Rust && l.code > 0)
            .map(|l| l.language.as_str())
            .collect();
        let _ = writeln!(md, "## Strategy\n");
        let _ = writeln!(
            md,
            "Already Rust: there is nothing to migrate.{}\n",
            if rest.is_empty() {
                String::new()
            } else {
                format!(
                    " The rest ({}) is small: port it only if it ships with the product, not if it \
is examples, scripts or tooling.",
                    rest.join(", ")
                )
            }
        );
        let _ = writeln!(md, "## Checklist\n");
        let _ = writeln!(
            md,
            "- [ ] `cargo riir audit --fail-under 75` in CI: `unsafe`, `unwrap` and transliterated-C smells"
        );
        let _ = writeln!(
            md,
            "- [ ] `cargo clippy --all-targets -- -D warnings` (consider `-W clippy::pedantic`)"
        );
        let _ = writeln!(
            md,
            "- [ ] If this was a port, keep the parity check: a `riir.toml` and `cargo riir diff` in CI\n"
        );
        let _ = writeln!(
            md,
            "---\n\nPlan generated with [rewrite-it-in-rust](https://github.com/luckberonne/rewrite-it-in-rust). \
Already Rust. Go touch grass. 🦀"
        );
        return md;
    }

    insight::resume(&mut md, r, opts);

    // ── Strategy ──
    let _ = writeln!(md, "## Strategy\n");
    for l in r
        .languages
        .iter()
        .filter(|l| l.lang != crate::lang::Lang::Rust && l.code > 0)
        .take(3)
    {
        let i = l.lang.interop();
        let _ = writeln!(
            md,
            "- **{}** — {} Tools: {}. Skill: `{}`.",
            l.language,
            i.strategy,
            i.tools
                .iter()
                .map(|t| format!("`{t}`"))
                .collect::<Vec<_>>()
                .join(", "),
            i.skill
        );
    }
    let _ = writeln!(
        md,
        "\nGround rules (from teams that shipped this):\n\n\
- One boundary, few crossings: keep the FFI/IPC surface narrow and coarse-grained.\n\
- Behaviour changes and code improvements go in separate PRs. A port PR is bug-for-bug.\n\
- Every PR keeps `main` green and shippable. No long-lived rewrite branch.\n\
- Tag the last pre-Rust commit (`git tag last-before-rust`) so you can tell old bugs from new ones.\n"
    );

    // ── Waves ──
    let _ = writeln!(md, "## Migration waves (leaf-first)\n");
    if r.units.is_empty() {
        let _ = writeln!(
            md,
            "No import graph could be built for these languages. Order the work by hand: start with \
self-contained modules that parse or transform data, finish with entry points and UI.\n"
        );
    } else {
        let _ = writeln!(
            md,
            "Wave 0 modules need no other module of this project to run: port them first. Each later wave only depends \
on earlier waves. Within a wave, rows are sorted by how good a first target they are.\n"
        );
        if let Some(warning) = r.unresolved_warning() {
            let _ = writeln!(
                md,
                "⚠️ {warning} They are marked and go last in their wave: check them by hand, because \
they and the modules above them may belong to a later one. [The list](#imports-missing-from-the-graph) \
is below.\n"
            );
        }
        let mut waves: BTreeMap<usize, Vec<&Unit>> = BTreeMap::new();
        for u in &r.units {
            waves.entry(u.wave).or_default().push(u);
        }
        for (wave, units) in &waves {
            let tangled = units.iter().filter(|u| u.tangled).count();
            let _ = writeln!(
                md,
                "### Wave {wave} — {} module{}{}\n",
                units.len(),
                if units.len() == 1 { "" } else { "s" },
                if tangled > 0 {
                    format!(" ({tangled} in cycles)")
                } else {
                    String::new()
                }
            );
            let _ = writeln!(
                md,
                "| | Module | Files | Lines | Used by | Why |\n|---|---|---|---:|---:|---|"
            );
            let limit = if opts.per_wave == 0 {
                units.len()
            } else {
                opts.per_wave
            };
            let listed: Vec<&&Unit> = units
                .iter()
                .enumerate()
                .filter(|(i, u)| *i < limit || keep.listed.contains(&cell(&u.id)))
                .map(|(_, u)| u)
                .collect();
            for u in &listed {
                let _ = writeln!(
                    md,
                    "| {} | {} | {} | {} | {} | {} |",
                    if is_ported(u, &ported) { "[x]" } else { "[ ]" },
                    cell(&u.id),
                    files_cell(u),
                    thousands(u.code),
                    u.used_by,
                    insight::why(u)
                );
            }
            if units.len() > listed.len() {
                let _ = writeln!(
                    md,
                    "\n…and {} more. Run {} to list everything.",
                    units.len() - listed.len(),
                    code(&list_all_command(opts))
                );
            }
            md.push('\n');
        }
        graph::section(&mut md, &r.units);
        insight::cycles(&mut md, r);
        unresolved_section(&mut md, r, opts);
    }
    by_hand::section(&mut md, r, &keep.by_hand);
    if !r.not_analyzed.is_empty() {
        let list: Vec<String> = r
            .not_analyzed
            .iter()
            .map(|n| {
                format!(
                    "{} ({} files, {} lines)",
                    n.language,
                    n.files,
                    thousands(n.code)
                )
            })
            .collect();
        let _ = writeln!(
            md,
            "Not graph-analyzed (order by hand): {}.\n",
            list.join(", ")
        );
    }

    time::section(&mut md, r, opts);
    changes::section(&mut md, r);

    // ── Dependencies ──
    let _ = writeln!(md, "## Dependencies → crates\n");
    if r.dependencies.is_empty() {
        let _ = writeln!(md, "No third-party dependencies detected.\n");
    } else {
        let _ = writeln!(
            md,
            "| Dependency | Ecosystem | Found in | Rust | Notes |\n|---|---|---|---|---|"
        );
        for d in &r.dependencies {
            let crates = if d.crates.is_empty() {
                if d.mapped {
                    "—".to_string()
                } else {
                    "❓ no mapping yet".to_string()
                }
            } else {
                d.crates
                    .iter()
                    .map(|c| format!("`{c}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let note = if d.mapped {
                d.note.clone()
            } else {
                format!(
                    "search https://lib.rs/search?q={}",
                    d.name.replace(' ', "+")
                )
            };
            let _ = writeln!(
                md,
                "| {} | {} | {} | {} | {} |",
                cell(&d.name),
                d.ecosystem,
                if d.dev {
                    format!("{} (dev)", d.source.replace('|', "\\|"))
                } else {
                    d.source.replace('|', "\\|")
                },
                crates,
                note.replace('|', "\\|")
            );
        }
        md.push('\n');
    }

    // ── Checklist ──
    let has_tests = r.test_code > 0;
    let first: Vec<String> = r.first_targets(3).iter().map(|u| code(&u.id)).collect();
    let _ = writeln!(md, "## Checklist\n");
    let _ = writeln!(md, "### Phase 0 — Before any Rust");
    let _ = writeln!(
        md,
        "- [ ] Existing build and tests are green on every supported platform"
    );
    if has_tests {
        let _ = writeln!(
            md,
            "- [ ] Turn the existing tests into a parity oracle; add characterization tests where coverage is thin"
        );
    } else {
        let _ = writeln!(
            md,
            "- [ ] **Write characterization tests** (golden outputs for real inputs). No tests = no port."
        );
    }
    let _ = writeln!(
        md,
        "- [ ] Collect a corpus of real inputs for differential testing (`tests/parity/`)"
    );
    let _ = writeln!(md, "- [ ] Delete dead code (it's free to not port)");
    let _ = writeln!(md, "- [ ] `git tag last-before-rust`\n");
    let _ = writeln!(md, "### Phase 1 — Rust in the build");
    let _ = writeln!(
        md,
        "- [ ] Add a Cargo crate next to the existing code; build it from the existing build system"
    );
    let _ = writeln!(
        md,
        "- [ ] CI builds and tests both languages on every platform"
    );
    let _ = writeln!(
        md,
        "- [ ] A trivial Rust function is called from the old code in production builds\n"
    );
    let _ = writeln!(md, "### Phase 2 — Port, leaf-first");
    if first.is_empty() {
        let _ = writeln!(md, "- [ ] Pick the first self-contained module");
    } else {
        let _ = writeln!(md, "- [ ] First targets: {}", first.join(", "));
    }
    let _ = writeln!(
        md,
        "- [ ] One module per PR: port the tests with it, bug-for-bug behaviour"
    );
    let _ = writeln!(
        md,
        "- [ ] Parity: a `riir.toml` with the old and new commands and the corpus, then `cargo riir diff` in CI \
(or `cargo riir diff --old \"<old cmd> {{}}\" --new \"<new cmd> {{}}\" --inputs tests/parity/`)"
    );
    let _ = writeln!(
        md,
        "- [ ] Fuzz every parser you port (`cargo fuzz`), seed it with the parity corpus\n"
    );
    let _ = writeln!(md, "### Phase 3 — Make it Rust, not C-in-Rust");
    let _ = writeln!(md, "- [ ] `cargo riir audit --fail-under 75` in CI");
    let _ = writeln!(
        md,
        "- [ ] `cargo clippy --all-targets -- -D warnings` (consider `-W clippy::pedantic`)"
    );
    let _ = writeln!(
        md,
        "- [ ] FFI tests under Miri (`cargo +nightly miri test`) and sanitizers"
    );
    let _ = writeln!(
        md,
        "- [ ] Every `unsafe` block has a `// SAFETY:` comment\n"
    );
    let _ = writeln!(md, "### Phase 4 — Cut over");
    let _ = writeln!(
        md,
        "- [ ] Switch callers behind a flag, run both in shadow mode if you can"
    );
    let _ = writeln!(
        md,
        "- [ ] Benchmark old vs new (`hyperfine`, `criterion`) and record the numbers"
    );
    let _ = writeln!(
        md,
        "- [ ] Delete the old implementation. Enjoy the most satisfying commit of the project.\n"
    );
    let _ = writeln!(
        md,
        "---\n\nPlan generated with [rewrite-it-in-rust](https://github.com/luckberonne/rewrite-it-in-rust). \
Have you considered rewriting it in Rust? Now you have a plan. 🦀"
    );
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{ScanOptions, scan};

    fn options(path: &str) -> PlanOptions<'_> {
        PlanOptions {
            per_wave: 1,
            path: Path::new(path),
            all_dirs: false,
        }
    }

    #[test]
    fn code_spans_survive_backticks_and_pipes() {
        assert_eq!(code("src/a"), "`src/a`");
        assert_eq!(code("a`b"), "``a`b``");
        assert_eq!(code("`a"), "`` `a ``");
        assert_eq!(cell("a|b"), "`a\\|b`");
    }

    #[test]
    fn suggested_command_repeats_the_path() {
        assert_eq!(
            list_all_command(&options(".")),
            "cargo riir plan --per-wave 0"
        );
        assert_eq!(
            list_all_command(&options("../old app")),
            "cargo riir plan '../old app' --per-wave 0"
        );
        let all = PlanOptions {
            all_dirs: true,
            ..options("legacy")
        };
        assert_eq!(
            list_all_command(&all),
            "cargo riir plan legacy --all-dirs --per-wave 0"
        );
    }

    #[test]
    fn renders_hostile_names_without_breaking_the_tables() {
        let dir = std::env::temp_dir().join(format!("riir-plan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // `|` is not a legal file name on Windows.
        let name = if cfg!(windows) { "a`b" } else { "a|b`c" };
        std::fs::write(dir.join(format!("{name}.py")), "x = 1\n").unwrap();
        std::fs::write(dir.join("other.py"), "y = 2\n").unwrap();
        let report = scan(&dir, &ScanOptions { all_dirs: false }).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let md = render(&report, &options("some/dir"));
        assert!(
            md.contains("`cargo riir plan some/dir --per-wave 0`"),
            "{md}"
        );
        let escaped = if cfg!(windows) {
            "``a`b``"
        } else {
            "``a\\|b`c``"
        };
        assert!(md.contains(escaped), "{md}");
    }
}
