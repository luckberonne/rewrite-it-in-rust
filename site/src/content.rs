//! Every string on the site, in English, Spanish and Simplified Chinese.
//!
//! Terminal transcripts are real `cargo riir` output and stay in English on all
//! three pages: they are the product, not the marketing. Everything authored
//! here is trusted HTML, so it is inserted as-is; only terminal text and
//! `data-copy` values are escaped by the renderer.

pub const GITHUB: &str = "https://github.com/luckberonne/rewrite-it-in-rust";
pub const RELEASES: &str = "https://github.com/luckberonne/rewrite-it-in-rust/releases/latest";
pub const CHANGELOG: &str =
    "https://github.com/luckberonne/rewrite-it-in-rust/blob/main/CHANGELOG.md";
pub const CRATE_MAP: &str = "https://github.com/luckberonne/rewrite-it-in-rust/blob/main/skills/rust-crate-equivalents/references/crate-map.md";
pub const LLMS: &str = "https://github.com/luckberonne/rewrite-it-in-rust/blob/main/llms.txt";
pub const LICENSE: &str = "https://github.com/luckberonne/rewrite-it-in-rust/blob/main/LICENSE";
pub const TRIBUNAL_REPO: &str = "https://github.com/ansuz/RIIR";
pub const SKILLS_SH: &str = "https://skills.sh";
pub const AGENT_SKILLS: &str = "https://agentskills.io";
pub const INSTALL_CMD: &str = "npx skills add luckberonne/rewrite-it-in-rust";
pub const PLUGIN_CMD: &str =
    "/plugin marketplace add luckberonne/rewrite-it-in-rust\n/plugin install riir@riir";
pub const NPM_CMD: &str = "npm install -g cargo-riir";
pub const CLI_CMD: &str =
    "npm install -g cargo-riir\ncargo binstall cargo-riir\ncargo install --locked cargo-riir";

pub struct Page {
    pub code: &'static str,
    pub html_lang: &'static str,
    pub dir: &'static str,
    pub name: &'static str,
    pub short: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub nav: Nav,
    pub hero: Hero,
    pub try_it: Try,
    pub stats: &'static [Stat],
    pub meme: Meme,
    pub tour: Tour,
    pub verdicts: Verdicts,
    pub tribunal: Tribunal,
    pub method: Method,
    pub install: Install,
    pub languages: Languages,
    pub faq: Faq,
    pub footer: Footer,
    pub labels: Labels,
}

pub struct Nav {
    pub method: &'static str,
    pub tour: &'static str,
    pub tribunal: &'static str,
    pub install: &'static str,
    pub github: &'static str,
    pub menu: &'static str,
    pub close_menu: &'static str,
    pub main_nav: &'static str,
    pub skip: &'static str,
    pub language: &'static str,
    pub top: &'static str,
}

pub struct Hero {
    pub kicker: &'static str,
    pub title_a: &'static str,
    pub title_b: &'static str,
    pub lede: &'static str,
    pub body: &'static str,
    pub cta_primary: &'static str,
    pub github: &'static str,
    pub copy: &'static str,
    pub copied: &'static str,
    pub card_alt: &'static str,
    pub card_caption: &'static str,
}

/// The scan in the browser.
pub struct Try {
    pub nav: &'static str,
    pub cta: &'static str,
    pub title: &'static str,
    pub intro: &'static str,
    pub label: &'static str,
    pub button: &'static str,
    pub examples: &'static str,
    pub folder: &'static str,
    pub folder_note: &'static str,
    pub zip: &'static str,
    pub zip_note: &'static str,
    pub no_script: &'static str,
    pub note: &'static str,
    /// What `try.js` says, by key.
    pub words: &'static [(&'static str, &'static str)],
}

pub const TRY_EXAMPLES: [&str; 4] = [
    "expressjs/express",
    "jqlang/jq",
    "pallets/flask",
    "BurntSushi/ripgrep",
];

pub struct Stat {
    pub value: &'static str,
    pub label: &'static str,
}

pub struct Meme {
    pub title: &'static str,
    pub intro: &'static str,
    pub col_meme: &'static str,
    pub col_real: &'static str,
    pub rows: &'static [(&'static str, &'static str)],
}

pub struct Tour {
    pub title: &'static str,
    pub intro: &'static str,
    pub tabs: &'static [Tab],
    pub footnote: &'static str,
}

pub struct Tab {
    pub id: &'static str,
    pub label: &'static str,
    pub caption: &'static str,
    pub lines: &'static [&'static str],
}

pub struct Verdicts {
    pub title: &'static str,
    pub intro: &'static str,
    pub tiers: &'static [Tier],
    pub note: &'static str,
}

pub struct Tier {
    pub range: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub tone: &'static str,
}

pub struct Tribunal {
    pub title: &'static str,
    pub intro: &'static str,
    pub defendant: &'static str,
    pub charge: &'static str,
    pub code: &'static str,
    pub verdict: &'static str,
    pub findings_title: &'static str,
    pub findings: &'static [&'static str],
    pub outro: &'static str,
}

pub struct Method {
    pub title: &'static str,
    pub intro: &'static str,
    pub flow: &'static [&'static str],
    pub flow_title: &'static str,
    pub rules_title: &'static str,
    pub rules: &'static [(&'static str, &'static str)],
}

pub struct Install {
    pub title: &'static str,
    pub intro: &'static str,
    pub cards: &'static [Card],
}

pub struct Card {
    pub tag: &'static str,
    pub title: &'static str,
    pub body: &'static str,
    pub code: &'static str,
    pub note: &'static str,
}

pub struct Languages {
    pub title: &'static str,
    pub intro: &'static str,
    pub from: &'static str,
    pub bridge: &'static str,
    pub skill: &'static str,
    pub rows: &'static [LangRow],
}

pub struct LangRow {
    pub from: &'static str,
    pub bridge: &'static str,
    pub skill: &'static str,
}

pub struct Faq {
    pub title: &'static str,
    pub intro: &'static str,
    pub items: &'static [(&'static str, &'static str)],
}

pub struct Footer {
    pub tagline: &'static str,
    pub built: &'static str,
    pub project: &'static str,
    pub resources: &'static str,
    pub disclaimer: &'static str,
}

pub struct Labels {
    pub pitch: &'static str,
    pub tour: &'static str,
    pub verdicts: &'static str,
    pub tribunal: &'static str,
    pub method: &'static str,
    pub install: &'static str,
    pub languages: &'static str,
    pub faq: &'static str,
}

pub struct Row {
    pub name: &'static str,
    pub issue: &'static str,
    pub code: &'static str,
    pub verdict: &'static str,
    pub score: &'static str,
    pub tone: &'static str,
}

/// Content shared by all three languages: CLI output and product names.
pub mod shared {
    use super::{LangRow, Row};

    pub const SCAN: &[&str] = &[
        "$ cargo riir scan ./jq",
        "🦀 cargo riir scan — ./jq",
        "",
        "  Language         Files       Code      Tests",
        "  C                   45     15,866        719",
        "  Shell               14        110      1,184",
        "  C++                  2          0        319",
        "  Python               1         20          0",
        "  ! Not counted, language unknown: 1 .prebuilt file (130 kB), 7 .test files (92 kB), 8 .m4 files (34 kB), 1 .y file (23…",
        "",
        "  Build:  Autotools, Pipenv",
        "  Deps:   0 runtime, 0 with known Rust equivalents (0%) · 6 dev-only, 2 seen in imports",
        "  Route:  C → bindgen, cbindgen, cc, corrosion (CMake), c2rust (first draft only)",
        "",
        "  Crab score: 95/100 🦀🦀🦀 BLAZINGLY JUSTIFIED",
        "  Strong case for Rust. Go incremental anyway: seam first, leaf modules, parity at every step.",
        "   + 99% of the code is C/C++/Objective-C: memory-safety bugs are the textbook reason to rewrite it in Rust",
        "   + Tests are 12% of all lines: you already have a parity oracle",
        "   + Medium (15,996 lines): a few incremental iterations",
        "",
        "  Original licence: MIT (COPYING). A port may count as a derivative work of the original: settle which licence the new…",
        "",
        "  First targets (leaf-first):",
        "    1. src/iso8601 wave 0 · 239 lines · used by 1",
        "       leaf: depends on nothing internal",
        "    2. src/inject_errors wave 0 · 97 lines · used by 0",
        "       leaf: depends on nothing internal",
        "    3. src/jv_unicode wave 1 · 137 lines · used by 6",
        "       small enough for one reviewable PR",
        "    …",
        "",
        "  ! 1 dependency cycle(s) to break first, e.g. src/jq ↔ src/jv ↔ src/jv_alloc ↔ src/jv_dtoa ↔ src/jv_dtoa_tsd ↔ src/util",
        "",
        "  ! 3 imports in 3 modules are missing from the graph: the modules above them may depend on more than it shows.",
        "    `cargo riir plan` lists them, and `--json` has them for every module.",
        "",
        "  4 generated files left out (--all-dirs counts them); port src/lexer.l, src/parser.y instead.",
        "  329 lines in docs/ not counted: documentation, examples or benchmarks (--all-dirs counts them).",
        "  Next: cargo riir plan -o RIIR_PLAN.md  · the /riir:plan command does this inside Claude Code",
    ];

    pub const DIFF_OK: &[&str] = &[
        "$ cargo riir diff --old 'python3 legacy/wordfreq.py {}' \\",
        "    --new './target/release/wordfreq {}' --inputs tests/parity/",
        "🦀 cargo riir diff — 45 inputs",
        "",
        "  ✓ 45 match   ✗ 0 differ",
        "  ≈ locale and time zone: LC_ALL=unset LANG=C.UTF-8 TZ=UTC (from this machine)",
        "  compared: exit code and stdout, byte for byte",
        "",
        "  ⏱  old 0.77s · new 0.11s → 🚀 6.7x faster",
        "  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)",
        "",
        "  ran 45 case(s) · largest input 49 KiB",
        "  → every input is under 64 KiB (largest: 49 KiB): a port that reads only part of a big file passes. Add one big input.",
        "  → `--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.",
        "",
        "  Parity holds on every input. Ship the PR, keep the corpus. 🦀",
    ];

    pub const DIFF_BAD: &[&str] = &[
        "$ cargo riir diff --old 'python3 legacy/wordfreq.py {}' \\",
        "    --new './target/release/wordfreq-naive {}' --inputs tests/parity/",
        "🦀 cargo riir diff — 45 inputs",
        "",
        "  ✓ 10 match   ✗ 35 differ, in 2 ways",
        "  ≈ locale and time zone: LC_ALL=unset LANG=C.UTF-8 TZ=UTC (from this machine)",
        "  compared: exit code and stdout, byte for byte",
        "",
        "  ✗ tests/parity/sigma-marks.txt",
        "     24 cases like this · d79e2069 · stdout: a number",
        "     stdout differs at line 1",
        "       old:       1 a",
        "       new:       2 a",
        "",
        "  ✗ tests/parity/gen-19-ja.txt",
        "     11 cases like this · 5fb9c59a · stdout: a symbol became text",
        "     stdout differs at line 1",
        "       old:      16 錆",
        "       new: total: 0 words, 0 unique",
        "",
        "  …",
        "",
        "  ⏱  old 0.80s · new 0.11s → 🚀 7.3x faster",
        "  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)",
        "",
        "  ran 45 case(s) · largest input 49 KiB",
        "",
        "  Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.",
    ];

    pub const AUDIT: &[&str] = &[
        "$ cargo riir audit --fail-under 90",
        "🦀 cargo riir audit — 263 files, 59,304 lines",
        "",
        "  Crab purity: 95/100 🦀 CERTIFIED CRAB",
        "",
        "  unsafe                      0",
        "    … outside FFI files       0",
        "  static mut                  0",
        "  transmute                   0",
        "  raw pointers                0",
        "  libc::                      0",
        "  unwrap/expect              42",
        "  .clone()                  444",
        "  `as` casts                100",
        "  panic!/todo!                0",
        "  Rc<RefCell<…>>              3",
        "  process spawns             38",
        "  other runtimes              0",
        "",
        "  Hotspots:",
        "   src/cover/mod.rs        unsafe 0 · unwrap 0 · clone 13 · as 3 · raw ptr 0",
        "   src/diff/grow.rs        unsafe 0 · unwrap 0 · clone 14 · as 0 · raw ptr 0",
        "   src/scan/mod.rs         unsafe 0 · unwrap 0 · clone 11 · as 0 · raw ptr 0",
        "   src/next/mod.rs         unsafe 0 · unwrap 0 · clone 12 · as 0 · raw ptr 0",
        "   src/diff/by_name.rs     unsafe 0 · unwrap 1 · clone 9 · as 0 · raw ptr 0",
        "   src/mcp.rs              unsafe 0 · unwrap 0 · clone 11 · as 1 · raw ptr 0",
        "   src/driver/riir_call.rs unsafe 0 · unwrap 0 · clone 6 · as 8 · raw ptr 0",
        "   src/diff/run.rs         unsafe 0 · unwrap 0 · clone 11 · as 0 · raw ptr 0",
        "",
        "  Gaps: 0 certain, 10 to read (they do not lower the score)",
        "",
        "  • 38 place(s) start another process (src/cover/mod.rs:494, src/diff/exec.rs:142, src/diff/exec.rs:159, src/diff/process.rs:29, src/diff/process.rs:9, 33 more). In a po…",
        "  • Next: `cargo clippy --all-targets -- -W clippy::pedantic`, `cargo +nightly miri test` for FFI code, `cargo fuzz` for parsers.",
        "  (101 files that only build for tests, benches or examples skipped)",
    ];

    pub const CONTRACT: &[&str] = &[
        "$ cat riir.toml",
        "# Parity contract for this port. `cargo riir diff` run from this directory reads it.",
        "[diff]",
        "old = \"python3 legacy/wordfreq.py {}\"",
        "new = \"./target/release/wordfreq {}\"",
        "inputs = [\"tests/parity\"]",
        "clean_env = true               # same time zone, language and width on every machine",
        "stderr = \"ignore\"              # the original prints a traceback on errors, the port a message",
        "",
        "# Cases that are not a corpus file. Without an input, `{}` is dropped and `args` follow the command.",
        "[[diff.case]]",
        "name = \"no arguments\"",
        "",
        "[[diff.case]]",
        "name = \"missing file\"",
        "args = \"does-not-exist.txt\"",
        "",
        "# A difference you choose to keep goes here, with the reason. It stops failing the run,",
        "# and `cargo riir diff` warns as soon as it no longer differs.",
        "# [[diff.accept]]",
        "# case = \"tests/parity/gen-06-ja.txt\"",
        "# reason = \"…\"",
        "$ cargo riir diff --record",
        "🦀 cargo riir diff — 47 inputs",
        "",
        "  ✓ 47 match   ✗ 0 differ",
        "  ≈ 2 of 47 matches compare only the exit code: both programs fail without output",
        "  ≈ stderr is not compared, e.g. no arguments: exit 1, old: IndexError: list index out of range, new: usage: wordfreq <file>",
        "  compared: exit code and stdout, byte for byte",
        "  stderr differs in 2 of 47 case(s), ignored by the contract",
        "",
        "  ⏱  old 0.84s · new 0.12s → 🚀 6.8x faster",
        "  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)",
        "",
        "  ran 47 case(s) · largest input 49 KiB",
        "  clean_env fixed LANG=C TZ=UTC: a port that depends on them passes",
        "  → every input is under 64 KiB (largest: 49 KiB): a port that reads only part of a big file passes. Add one big input.",
        "  → one time zone only: add a case with `env = { TZ = \"America/Argentina/Buenos_Aires\" }` if the program reads the zone.",
        "  → `--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.",
        "",
        "  Parity holds on every input. Ship the PR, keep the corpus. 🦀",
        "recorded in .riir/history.jsonl",
    ];

    pub const STATUS: &[&str] = &[
        "$ cargo riir status",
        "🦀 cargo riir status — 4 recorded run(s)",
        "",
        "  ██▄▃  47/47 → 12/47 match",
        "",
        "  When (UTC)        Commit              Match  Accepted  Differ  Speed",
        "  2026-12-17 12:26  a7edb41             47/47         0       0  6.2x faster",
        "  2026-12-17 12:27  63d83c1             47/47         0       0  5.8x faster",
        "  2026-12-17 12:28  d8e7eb4             21/47         0      26  6.6x faster",
        "  2026-12-17 12:29  69bd9e2             12/47         0      35  6.8x faster",
        "",
        "  Parity broke at d8e7eb4 (2026-12-17 12:28), and 35 input(s) still differ.",
    ];

    pub const CRATES: &[&str] = &[
        "$ cargo riir crates requests express github.com/spf13/cobra libcurl",
        "✓ requests (Python (PyPI))",
        "  → reqwest, ureq",
        "  reqwest for async/full-featured clients, ureq for simple blocking calls",
        "✓ express (JavaScript / TypeScript (npm))",
        "  → axum, actix-web",
        "✓ github.com/spf13/cobra (Go)",
        "  → clap",
        "✓ libcurl (C / C++ libraries)",
        "  → reqwest, ureq, curl",
        "  curl crate if you must keep libcurl behaviour",
    ];

    pub const STEPS: &[&str] = &[
        "$ cat riir.toml",
        "[diff]",
        "old = \"{root}/old.sh\"",
        "new = \"{root}/new.sh\"",
        "cwd = \"fresh\"      # every run starts in its own empty directory",
        "help = \"--help\"",
        "",
        "[[diff.case]]",
        "name = \"done removes the item\"",
        "steps = [\"add milk\", \"add bread\", \"add tea\", \"done 2\", \"list\"]",
        "",
        "$ cargo riir diff",
        "",
        "  ✓ 2 match   ✗ 1 differ",
        "  ≈ locale and time zone: LC_ALL=unset LANG=C.UTF-8 TZ=UTC (from this machine)",
        "  ≈ 1 of 2 matches compare only the exit code: both programs fail without output",
        "  ≈ stderr is not compared, e.g. no command: exit 2, old: usage: todo COMMAND, new: usage: todo COMMAND",
        "  compared: exit code, stdout and files, byte for byte",
        "  · files: 2 compared, in 2 of 3 cases",
        "",
        "  ✗ done removes the item",
        "     17569c8e · stdout: text; files: contents, text",
        "     step 5 `list` stdout differs at line 1",
        "     `{out}/items.txt` differs at line 1",
        "       old: 1. milk",
        "       new: 1. bread",
        "",
        "  ⏱  old 0.03s · new 0.03s → inconclusive: the difference is within the noise",
        "  (median of 3 run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)",
        "",
        "  ! Only 3 inputs. Parity over a handful of cases proves very little: add edge cases, real-world samples, and generated inputs (--fuzz 200).",
        "",
        "  ran 3 case(s) · 0 of 1 options run",
        "",
        "  Not a port yet: fix the diffs (or mark intended quirks with // PARITY:).",
    ];

    pub const OPTIONS: &[&str] = &[
        "$ cargo riir options",
        "options: 2 documented by the original, 1 by the port",
        "documented by the original and not by the port (is it implemented?):",
        "    --reverse",
        "1 option(s) of the original that no case and no `[diff.fuzz] args` runs:",
        "    --reverse  list newest first",
        "left out: --help (their text differs on purpose)",
        "",
        "to run them with `--fuzz`, add to the `[diff.fuzz] args` you have (a case is stronger: it always runs):",
        "",
        "[diff.fuzz]",
        "args = [",
        "  [\"--reverse\"],",
        "]",
    ];

    pub const GUARD: &[&str] = &[
        "# a pull request raises float_tolerance in riir.toml, from 0 to 0.5",
        "$ cargo riir guard --base origin/main",
        "loosened  [diff]: float_tolerance raised from 0 to 0.5",
        "1 change to the contract since `origin/main`: it may check less than it did.",
        "$ echo $?",
        "1",
    ];

    pub const JSON: &[&str] = &[
        "$ cargo riir diff --jobs 4 --json | head -9",
        "{",
        "  \"old\": \"python3 legacy/wordfreq.py {}\",",
        "  \"new\": \"./target/release/wordfreq {}\",",
        "  \"total\": 45,",
        "  \"matched\": 45,",
        "  \"accepted\": 0,",
        "  \"known\": 0,",
        "  \"failed\": 0,",
        "  \"groups\": [],",
    ];

    pub const MCP: &[&str] = &[
        "$ cargo riir setup --client claude-code",
        "🦀 cargo riir setup — register the MCP server",
        "",
        "The server gives your agent scan, plan, crates, status and audit as tools. Add",
        "--allow-diff to the command to also offer diff, which runs your riir.toml commands.",
        "",
        "Claude Code",
        "  claude mcp add --scope user riir -- cargo-riir mcp",
        "  # or install the plugin, which brings the skills, commands and agents:",
        "  /plugin marketplace add luckberonne/rewrite-it-in-rust",
        "  /plugin install riir@riir",
        "",
    ];

    pub const TRIBUNAL: &[Row] = &[
        Row {
            name: "GNU coreutils",
            issue: "156",
            code: "74k lines · C 98%",
            verdict: "🦀🦀🦀 BLAZINGLY JUSTIFIED",
            score: "89",
            tone: "great",
        },
        Row {
            name: "xz",
            issue: "123",
            code: "31k · C 97%",
            verdict: "🦀🦀🦀 BLAZINGLY JUSTIFIED",
            score: "89",
            tone: "great",
        },
        Row {
            name: "atop",
            issue: "155",
            code: "39k · C 99%, no test suite found",
            verdict: "🦀🦀 STRIKE FORCE APPROVED",
            score: "65",
            tone: "good",
        },
        Row {
            name: "Linux",
            issue: "51",
            code: "28.3M · C 99%, 116k lines of Rust",
            verdict: "🦀🦀 STRIKE FORCE APPROVED",
            score: "65",
            tone: "good",
        },
        Row {
            name: "CPython",
            issue: "178",
            code: "1.06M · C 70%, Python 29%",
            verdict: "🦀🦀 STRIKE FORCE APPROVED",
            score: "61",
            tone: "good",
        },
        Row {
            name: "Git",
            issue: "174",
            code: "375k · C 81%",
            verdict: "🦀 HOT PATHS ONLY",
            score: "59",
            tone: "meh",
        },
        Row {
            name: "Neovim",
            issue: "173",
            code: "367k · C 76%, Lua 23%",
            verdict: "🦀 HOT PATHS ONLY",
            score: "58",
            tone: "meh",
        },
        Row {
            name: "Bitcoin Core",
            issue: "23",
            code: "221k · C++ 80%, C 16%",
            verdict: "🦀 HOT PATHS ONLY",
            score: "54",
            tone: "meh",
        },
        Row {
            name: "Blender",
            issue: "29",
            code: "3.26M · C++ 85%, Python 11%",
            verdict: "🦀 HOT PATHS ONLY",
            score: "52",
            tone: "meh",
        },
        Row {
            name: "pytest",
            issue: "176",
            code: "33k · Python 100%",
            verdict: "🦀 HOT PATHS ONLY",
            score: "50",
            tone: "meh",
        },
        Row {
            name: "Homebrew",
            issue: "157",
            code: "137k · Ruby 96%",
            verdict: "🦀 HOT PATHS ONLY",
            score: "40",
            tone: "meh",
        },
        Row {
            name: "Kubernetes",
            issue: "168",
            code: "680k · Go 97%",
            verdict: "🛑 PLEASE DON'T (yet)",
            score: "30",
            tone: "no",
        },
        Row {
            name: "TypeScript",
            issue: "150",
            code: "282k · Go 83%, TypeScript 16%",
            verdict: "🛑 PLEASE DON'T (yet)",
            score: "30",
            tone: "no",
        },
        Row {
            name: "Bun",
            issue: "187",
            code: "2.61M · mostly Rust",
            verdict: "✅ ALREADY RUST",
            score: "—",
            tone: "rust",
        },
        Row {
            name: "mold",
            issue: "192",
            code: "72k · mostly Rust",
            verdict: "✅ ALREADY RUST",
            score: "—",
            tone: "rust",
        },
        Row {
            name: "pnpm",
            issue: "191",
            code: "853k · mostly Rust",
            verdict: "✅ ALREADY RUST",
            score: "—",
            tone: "rust",
        },
        Row {
            name: "Codex CLI",
            issue: "166",
            code: "1.29M · mostly Rust",
            verdict: "✅ ALREADY RUST",
            score: "—",
            tone: "rust",
        },
        Row {
            name: "librsvg",
            issue: "146",
            code: "40k · mostly Rust",
            verdict: "✅ ALREADY RUST",
            score: "—",
            tone: "rust",
        },
        Row {
            name: "fish",
            issue: "94",
            code: "86k · mostly Rust",
            verdict: "✅ ALREADY RUST",
            score: "—",
            tone: "rust",
        },
        Row {
            name: "ansuz/RIIR itself",
            issue: "165",
            code: "a README and a PNG",
            verdict: "🤷 NOTHING TO OXIDIZE",
            score: "—",
            tone: "none",
        },
    ];

    pub const LANG_ROWS: &[LangRow] = &[
        LangRow {
            from: "C",
            bridge: "Rust `staticlib` behind the C header, cbindgen/bindgen, corrosion, c2rust as a first draft",
            skill: "c-to-rust",
        },
        LangRow {
            from: "C++",
            bridge: "cxx, corrosion, cxx-qt for Qt",
            skill: "cpp-to-rust",
        },
        LangRow {
            from: "Python",
            bridge: "PyO3 + maturin native extension",
            skill: "python-to-rust",
        },
        LangRow {
            from: "JavaScript / TypeScript",
            bridge: "napi-rs addon, wasm-bindgen",
            skill: "js-ts-to-rust",
        },
        LangRow {
            from: "Go",
            bridge: "gRPC/HTTP strangler fig (tonic, axum), cgo",
            skill: "go-to-rust",
        },
        LangRow {
            from: "Java / Kotlin",
            bridge: "UniFFI, Panama FFM + jextract, JNI",
            skill: "java-kotlin-to-rust",
        },
        LangRow {
            from: "C#, Ruby, PHP, Elixir, Swift, Dart, Lua, R, Fortran, Zig, shell, COBOL…",
            bridge: "csbindgen, magnus, ext-php-rs, rustler, UniFFI, flutter_rust_bridge, mlua, extendr, C ABI, process boundary",
            skill: "other-languages-to-rust",
        },
    ];
}

use shared::{
    AUDIT, CONTRACT, CRATES, DIFF_BAD, DIFF_OK, GUARD, JSON, LANG_ROWS, MCP, OPTIONS, SCAN, STATUS,
    STEPS,
};

pub static EN: Page = Page {
    code: "en",
    html_lang: "en",
    dir: "",
    name: "English",
    short: "EN",
    title: "rewrite-it-in-rust — have you considered rewriting it in Rust?",
    description: "A CLI, Agent Skills and a Claude Code plugin to decide whether to move a codebase to Rust, plan it one module at a time and check the port against the original on the inputs you run. It does not translate code.",
    nav: Nav {
        method: "Method",
        tour: "Tour",
        tribunal: "Tribunal",
        install: "Install",
        github: "GitHub",
        menu: "Menu",
        close_menu: "Close menu",
        main_nav: "Main navigation",
        skip: "Skip to content",
        language: "Language",
        top: "Back to top",
    },
    hero: Hero {
        kicker: r##"<code>cargo riir</code> CLI · Agent Skills · Claude Code plugin"##,
        title_a: "Have you considered",
        title_b: "rewriting it in Rust?",
        lede: "It does not translate your code. It tells you whether a rewrite is worth it, plans it one module at a time, and checks the Rust port against the original on the inputs you run.",
        body: "Point <code>cargo riir</code> at a codebase in C, C++, Python, JavaScript/TypeScript, Go, Java/Kotlin, C#, Ruby, PHP, Elixir, shell or COBOL. It scores the case for Rust and picks the first modules to port. Then it runs the old and the new program on the same inputs and fails the build when they differ. You, or your coding agent, write the Rust. And it tells you when not to.",
        cta_primary: "Install in 60 seconds",
        github: "Star on GitHub",
        copy: "Copy",
        copied: "Copied",
        card_alt: "Crab score card for jq: 95 out of 100, blazingly justified",
        card_caption: r##"<code>cargo riir scan ./jq --card crab.svg</code> — drawn on your machine, no image service."##,
    },
    try_it: Try {
        nav: "Try it",
        cta: "Try it on a repository",
        title: "Try it on a repository",
        intro: "Paste a public GitHub repository and get its crab score. Nothing to install.",
        label: "GitHub repository",
        button: "Scan",
        examples: "Or try:",
        folder: "Scan a folder of this computer",
        folder_note: "For private code: nothing is uploaded, whatever the browser calls it.",
        zip: "Open a ZIP of the code",
        zip_note: "The one of \"Download ZIP\" on GitHub works, on a phone too. It is not uploaded.",
        no_script: "This needs JavaScript. In a terminal: <code>npx cargo-riir scan FOLDER</code>",
        note: "The same <code>cargo riir scan</code>, running in your browser. The code comes straight from GitHub and is not sent anywhere else.",
        words: &[
            (
                "zip",
                "That ZIP cannot be read: it has to be one without a password, such as the one that GitHub gives.",
            ),
            (
                "big_zip",
                "That ZIP is too big for the browser. Unzip it and scan the folder in a terminal:",
            ),
            (
                "limit_until",
                "GitHub allows a limited number of requests per connection, and this one has used them until {time}. Try again then, or scan it in a terminal:",
            ),
            (
                "zip_instead",
                "Or download the ZIP of the repository and open it here: that does not count against the limit.",
            ),
            (
                "ready_note",
                "This example's list of files was prepared on {date}: later commits are not in it. Press Scan for the latest.",
            ),
            ("zip_get", "Download the ZIP"),
            ("zip_open", "Open the ZIP"),
            (
                "zip_note",
                "A ZIP from GitHub leaves out what the repository marks export-ignore, so the result can differ from the one of a clone.",
            ),
            (
                "aside",
                "Not counted: {count} lines of documentation, examples, playgrounds or copied libraries, in {where}",
            ),
            ("share", "Share"),
            ("badge", "Copy the badge for the README"),
            ("languages", "Languages"),
            ("others", "others"),
            ("crates", "Its libraries, in Rust"),
            ("unknown", "no known equivalent"),
            ("none", "not needed"),
            ("more", "and {count} more, in the plan"),
            ("plan", "The whole plan"),
            (
                "plan_intro",
                "Which modules go in each wave, which crates to use and what to check, in Markdown.",
            ),
            ("plan_save", "Download the plan"),
            ("plan_open", "Read it here"),
            (
                "big_folder",
                "That folder is too big for the browser. It can be scanned in a terminal:",
            ),
            ("reading", "Reading {total} files…"),
            ("share_text", "{repo}: {score}/100 on the crab scale 🦀"),
            ("listing", "Asking GitHub for the list of files…"),
            ("loading", "Downloading {done} of {total} files…"),
            ("scanning", "Scanning…"),
            ("started", "Scanning {repo}…"),
            (
                "bad",
                "That does not look like a GitHub repository. Use a link such as https://github.com/owner/repo",
            ),
            ("missing", "GitHub has no public repository called {repo}."),
            (
                "limit",
                "GitHub allows a limited number of requests per connection. Try again in a while, or scan it in a terminal:",
            ),
            (
                "big",
                "{repo} is too big for the browser. It can be scanned in a terminal:",
            ),
            ("failed", "It could not be scanned: {error}. In a terminal:"),
            (
                "lines",
                "{code} lines of code, {tests} of tests, {files} files",
            ),
            ("why", "Why"),
            ("first", "Where to start"),
            ("unit", "{lines} lines"),
            ("leaf", "{lines} lines, depends on no other module"),
            (
                "later",
                "{lines} lines, once the modules it uses are ported",
            ),
            ("card", "Download the card"),
            ("link", "Copy a link to this result"),
            ("copy", "Copy"),
            ("copied", "Copied"),
            ("star", "Star it on GitHub"),
            ("alt", "Crab score of {repo}: {score} out of 100"),
            ("at", "commit {sha}"),
            (
                "blazingly_justified",
                "Strong case for Rust. Go one module at a time anyway.",
            ),
            (
                "approved",
                "Worth it with a plan: fix the cons first, then start with the modules that depend on nothing.",
            ),
            (
                "hot_paths_only",
                "Do not rewrite everything. Profile, then move the slow or risky parts.",
            ),
            ("please_dont", "A rewrite would cost more than it fixes."),
            ("already_rust", "It is already in Rust."),
            (
                "nothing_to_scan",
                "There is no source code here that it can judge.",
            ),
        ],
    },
    stats: &[
        Stat {
            value: "14",
            label: "agent skills",
        },
        Stat {
            value: "11",
            label: "slash commands",
        },
        Stat {
            value: "1,200+",
            label: "library → crate mappings",
        },
        Stat {
            value: "0",
            label: "unsafe, audited by itself",
        },
    ],
    meme: Meme {
        title: "The meme vs. the method",
        intro: "It is a meme on the outside and a migration playbook on the inside.",
        col_meme: "The meme",
        col_real: "What this repo actually does",
        rows: &[
            (
                "“Auto-convert my codebase”",
                "Nothing here translates code. It decides, plans and checks; you or your coding agent write the Rust.",
            ),
            (
                "“Rewrite it in Rust” 🦀",
                "Rewrite <em>the right parts</em>, leaf-first, behind the existing interface.",
            ),
            (
                "“Just rewrite everything this weekend”",
                "Waves. Each one ships, each one can be rolled back.",
            ),
            (
                "“Blazingly fast” 🚀",
                "<code>cargo riir diff</code> runs old and new on the same inputs: identical output first, speed second.",
            ),
            (
                "“Fearless concurrency”",
                "<em>Fearful</em> parity testing: golden files, property tests, differential fuzzing.",
            ),
            (
                "“Memory safe by default”",
                "<code>cargo riir audit</code> counts the <code>unsafe</code> you smuggled in.",
            ),
            (
                "“Rust is always the answer”",
                "<code>/riir:should-i</code> says <strong>no</strong> when the answer is no.",
            ),
            (
                "“Convince your boss”",
                "<code>/riir:convince-my-boss</code> writes a sober business case — with sources, no memes.",
            ),
        ],
    },
    tour: Tour {
        title: "60-second tour",
        intro: "Point it at a codebase. This one is jq: 16k lines of C, 2k lines of tests, a dependency cycle to cut.",
        tabs: &[
            Tab {
                id: "scan",
                label: "scan",
                caption: "Languages, dependencies, licence, a verdict and the first leaf modules worth porting. It writes the plan, not the Rust: the port is yours.",
                lines: SCAN,
            },
            Tab {
                id: "diff",
                label: "diff ✓",
                caption: "Differential testing: the Python original and the Rust port on the same 45 inputs, output first, speed second.",
                lines: DIFF_OK,
            },
            Tab {
                id: "caught",
                label: "diff ✗",
                caption: "The naive port assumed ASCII. It passed the author's manual test in English and failed on the first accented word. That is the whole point.",
                lines: DIFF_BAD,
            },
            Tab {
                id: "contract",
                label: "riir.toml",
                caption: "The check, written down once: commands, corpus, cases that are not files, differences you accept with a reason and failures you already know (<code>--known</code>). CI, the PR and every laptop run the same thing; <code>--markdown</code> writes the PR summary and <code>--record</code> keeps the run.",
                lines: CONTRACT,
            },
            Tab {
                id: "steps",
                label: "steps",
                caption: "A program that remembers state: each case runs in its own empty directory, every step is compared, and the report names the step that differs. Files the programs write are compared too.",
                lines: STEPS,
            },
            Tab {
                id: "options",
                label: "options",
                caption: "Reads both programs' help: the options the port lacks, and the ones no case runs, with the <code>[diff.fuzz] args</code> to paste. A port that accepts a flag and ignores it is what a list of cases misses.",
                lines: OPTIONS,
            },
            Tab {
                id: "guard",
                label: "guard",
                caption: "A pull request that makes the check easier (a higher tolerance, fewer inputs, a wider mask, a new accepted difference) fails <code>cargo riir guard</code>. A green run keeps the meaning it had yesterday.",
                lines: GUARD,
            },
            Tab {
                id: "json",
                label: "json",
                caption: "For CI: <code>--json</code> (fields are added, never renamed), <code>--markdown</code>, <code>--junit FILE</code>, <code>--jobs N</code> to run cases in parallel with the same report, and <code>--save-old</code> to record an original that cannot run in CI.",
                lines: JSON,
            },
            Tab {
                id: "status",
                label: "status",
                caption: "Each <code>diff --record</code> adds a line to <code>.riir/history.jsonl</code>. This history comes from a scratch copy of the example, where two “speed-ups” brought the ASCII bug back. <code>status</code> names the commit. <code>status --drift</code> also says when an original changed after its unit was ported (<code>ported add</code>).",
                lines: STATUS,
            },
            Tab {
                id: "audit",
                label: "audit",
                caption: "Crab purity score, unsafe hotspots, the code that starts other processes (a port that runs the original passes every test) and a CI gate. We ran it on ourselves: 95/100, zero unsafe.",
                lines: AUDIT,
            },
            Tab {
                id: "crates",
                label: "crates",
                caption: "More than 1,200 library names from pip, npm, Go, Maven, NuGet, gems, Composer and C/C++ mapped to crates.",
                lines: CRATES,
            },
            Tab {
                id: "mcp",
                label: "mcp",
                caption: "The same commands as MCP tools for your agent: JSON for <code>scan</code>, <code>crates</code>, <code>status</code> and <code>audit</code>, and Markdown for <code>plan</code>. Without <code>--allow-diff</code> it reads files and opens no socket; <code>diff</code> runs <code>./riir.toml</code>, so it needs <code>--allow-diff</code>.",
                lines: MCP,
            },
        ],
        footnote: "Every verdict is a heuristic over languages, tests, size, dependencies and the import graph: a conversation starter, not legal advice.",
    },
    verdicts: Verdicts {
        title: "It says no",
        intro: "Verdicts range from BLAZINGLY JUSTIFIED to PLEASE DON'T. A tidy, well-tested Go service does not get a green light just because it is not Rust.",
        tiers: &[
            Tier {
                range: "80–100",
                name: "🦀🦀🦀 BLAZINGLY JUSTIFIED",
                desc: "Memory-unsafe code, thin test suite, real risk. Strong case — go incremental anyway.",
                tone: "great",
            },
            Tier {
                range: "60–79",
                name: "🦀🦀 STRIKE FORCE APPROVED",
                desc: "Worth it with a plan: fix the cons, then port leaf-first behind a stable boundary.",
                tone: "good",
            },
            Tier {
                range: "40–59",
                name: "🦀 HOT PATHS ONLY",
                desc: "Do not rewrite everything. Profile, then move the hot or risky parts behind a binding.",
                tone: "meh",
            },
            Tier {
                range: "0–39",
                name: "🛑 PLEASE DON'T (yet)",
                desc: "A rewrite would cost more than it fixes. Write tests, or leave it alone.",
                tone: "no",
            },
            Tier {
                range: "—",
                name: "✅ ALREADY RUST",
                desc: "Nothing to port. Enjoy your compile times.",
                tone: "rust",
            },
            Tier {
                range: "—",
                name: "🤷 NOTHING TO OXIDIZE",
                desc: "No code worth scanning. A README is not a codebase.",
                tone: "none",
            },
        ],
        note: "The score is explainable: every point comes with a reason, pros and cons, and the first targets to touch.",
    },
    tribunal: Tribunal {
        title: "The RIIR Tribunal",
        intro: r##"Since 2016, <a href="https://github.com/ansuz/RIIR">ansuz/RIIR</a> has collected reports from victims of the “RIIR agenda”: about 190 issues, most titled <em>Rewrite X in Rust</em>. We took the defendants to court: a shallow clone of each default branch, one <code>cargo riir scan</code>, no appeals."##,
        defendant: "Defendant",
        charge: "Charges filed",
        code: "Code",
        verdict: "Verdict",
        findings_title: "Findings of the court",
        findings: &[
            "Being written in C is not a crime, but it is a motive. coreutils and xz share the strongest case (89), and uutils is already rewriting it.",
            "Git did not wait for the verdict: there is Rust in its tree, and gitoxide reimplements it separately.",
            "A 39k-line C program with no test suite should start by writing tests, not Rust.",
            "xz is small, tested C. Its 2024 backdoor hid in build scripts and test files, though, and no rewrite would have caught that.",
            "Linux has 28 million lines of C and already 116k of Rust: the Strike Force is inside the building.",
            "A well-tested Go monolith with 112 declared runtime dependencies is not improved by a rewrite. Case dismissed.",
            "TypeScript was rewritten after all: in Go. The court has no jurisdiction over Go.",
            "Six defendants had already confessed, Bun, fish and pnpm among them. ansuz/RIIR itself could not be tried: there is nothing to oxidize.",
        ],
        outro: r##"Scanned on 2026-12-22 with cargo-riir 0.6.1: it leaves out amalgamations and bundled scripts. Reproduce any verdict: <code>git clone --depth 1 https://github.com/git/git &amp;&amp; cargo riir scan git</code>. Know another defendant? Send a PR."##,
    },
    method: Method {
        title: "The method",
        intro: "Eight rules the skills and the CLI enforce, and the loop every port follows.",
        flow: &[
            "Should I?",
            "Scan &amp; plan waves",
            "Pin behaviour",
            "Seam / boundary",
            "Port one leaf unit",
            "Parity?",
            "Guard the contract",
            "Ship behind a switch",
            "Clean up &amp; audit",
        ],
        flow_title: "One unit at a time",
        rules_title: "Ground rules",
        rules: &[
            (
                "Never a big-bang rewrite",
                "The old system keeps running until each piece has been checked.",
            ),
            (
                "Leaf-first",
                "Port modules nothing else depends on, so every step is small and reversible.",
            ),
            (
                "Behaviour first, idioms later",
                "Port bugs too; mark them <code>// PARITY:</code> and fix them in a separate change.",
            ),
            (
                "Evidence, not vibes",
                "Every PR carries parity numbers. “It compiles” is not a test.",
            ),
            (
                "Narrow boundaries",
                "One owner per allocation, no panics across FFI, generated headers.",
            ),
            (
                "Know when to stop",
                "“Hot paths only” and “don't” are valid outcomes.",
            ),
            (
                "A weaker check is a failure",
                "<code>cargo riir guard</code> fails a pull request that makes the parity contract easier to pass.",
            ),
            (
                "Say what was not compared",
                "Every report states what the run covered. A green one never hides a hole.",
            ),
        ],
    },
    install: Install {
        title: "Install",
        intro: "Start with the CLI: it needs no agent. The skills and the plugin teach your coding agent to use it, and they work without it.",
        cards: &[
            Card {
                tag: "CLI",
                title: "cargo riir",
                body: "Scans, plans, maps crates, diffs behaviour, guards the contract and grades <code>unsafe</code>. No network, no telemetry. A prebuilt binary: no Rust toolchain needed.",
                code: CLI_CMD,
                note: r##"Or grab a prebuilt binary for Linux, macOS or Windows from <a href="https://github.com/luckberonne/rewrite-it-in-rust/releases/latest">Releases</a>."##,
            },
            Card {
                tag: "Claude Code",
                title: "Plugin: skills, commands and agents",
                body: "14 skills, 11 <code>/riir:*</code> commands and 4 subagents. Start with <code>/riir:scan</code>.",
                code: PLUGIN_CMD,
                note: "Inside a Claude Code session.",
            },
            Card {
                tag: "Any agent",
                title: "skills.sh",
                body: "Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode, Windsurf and anything that reads <code>SKILL.md</code>. Skills only.",
                code: INSTALL_CMD,
                note: "Installs the 14 skills where your agent looks for them.",
            },
        ],
    },
    languages: Languages {
        title: "Languages",
        intro: "If it can call C or talk over stdin/HTTP, there is a route.",
        from: "From",
        bridge: "Usual bridge",
        skill: "Skill",
        rows: LANG_ROWS,
    },
    faq: Faq {
        title: "FAQ",
        intro: "The honest answers.",
        items: &[
            (
                "Is this a joke?",
                "The README is. The skills are not: they cover incremental replacement, FFI ownership rules, differential testing and cleanup of machine-translated Rust — and they tell you when not to migrate.",
            ),
            (
                "Does it translate my code?",
                "No. It decides, plans and checks. <code>cargo riir diff</code> runs the old and the new program on the same inputs and shows where they differ; the skills guide you or your coding agent while you write the Rust. For C, the skill points to tools that write a first draft, and the same check applies to it.",
            ),
            (
                "Will it rewrite my whole project automatically?",
                "No, and you should not want that. It helps you and your agent decide, plan, port one unit at a time and check each step.",
            ),
            (
                "What is it for, then?",
                "Deciding <em>whether</em> to move a codebase to Rust, and <em>how</em>. <code>cargo riir scan</code> reads 36 languages and their manifests, maps more than 1,200 library names to crates, finds the leaf modules to start with and gives a go/no-go verdict; <code>/riir:should-i</code> and <code>/riir:convince-my-boss</code> turn it into a decision and a business case. The parity tools then check each step on the inputs you give them, and say exactly that much.",
            ),
            (
                "When should I not use it?",
                "When you want a translator (for C there are tools that write a first draft). When you need proof for every input: <code>diff</code> compares exit codes and output on the inputs it runs, generated ones included, and that is evidence, not a proof. When what matters is a side effect (HTTP, a database, a GUI) that never reaches the output. When the slowness is the algorithm or the I/O: profile first. When nobody will maintain the Rust. And when you want the crab score to decide for you: it is a heuristic that starts the conversation.",
            ),
            (
                "Does <code>cargo riir</code> send my code anywhere?",
                "No. No network access, no telemetry. It reads files locally and prints text. This site is generated offline by a Rust binary in <code>site/</code>.",
            ),
            (
                "Is <code>cargo riir</code> written in Rust?",
                "Obviously. <code>#![forbid(unsafe_code)]</code>, and it audits itself.",
            ),
            (
                "My language is not listed.",
                "If it can call C or talk over stdin/HTTP, there is a route — see <code>other-languages-to-rust</code>, and open an issue or PR.",
            ),
            (
                "My tests pass. Are they good enough?",
                "Run <code>cargo mutants</code>: it plants small bugs and checks that a test fails for each. Then read the score with care. In our example, the naive ASCII-only port, tested on an English sample only, scores 7 of 7 caught and still fails 37 of 47 parity cases. Mutants change your code, not your inputs: you need a varied corpus too.",
            ),
            (
                "Is this affiliated with the Rust project?",
                "No. This is an independent community project. “Rust” is a trademark of the Rust Foundation. The crab is our own drawing.",
            ),
        ],
    },
    footer: Footer {
        tagline: "Have you considered rewriting it in Rust?",
        built: r##"This site is generated by a dependency-free Rust binary (<code>site/</code>) and deployed to GitHub Pages by Actions. The whole repo is Rust: skills, plugin, CLI and site."##,
        project: "Project",
        resources: "Resources",
        disclaimer: "Not affiliated with the Rust project or the Rust Foundation. “Rust” is a trademark of the Rust Foundation. The crab is our own drawing.",
    },
    labels: Labels {
        pitch: "the pitch",
        tour: "60 seconds",
        verdicts: "verdicts",
        tribunal: "the tribunal",
        method: "the method",
        install: "install",
        languages: "languages",
        faq: "questions",
    },
};

pub static ES: Page = Page {
    code: "es",
    html_lang: "es",
    dir: "es/",
    name: "Español",
    short: "ES",
    title: "rewrite-it-in-rust — ¿has considerado reescribirlo en Rust?",
    description: "Un CLI, Agent Skills y un plugin de Claude Code para decidir si conviene llevar un código a Rust, planificarlo módulo a módulo y comprobar el port contra el original con las entradas que corrés. No traduce código.",
    nav: Nav {
        method: "Método",
        tour: "Tour",
        tribunal: "Tribunal",
        install: "Instalar",
        github: "GitHub",
        menu: "Menú",
        close_menu: "Cerrar menú",
        main_nav: "Navegación principal",
        skip: "Saltar al contenido",
        language: "Idioma",
        top: "Volver arriba",
    },
    hero: Hero {
        kicker: r##"CLI <code>cargo riir</code> · Agent Skills · plugin de Claude Code"##,
        title_a: "¿Has considerado",
        title_b: "reescribirlo en Rust?",
        lede: "No traduce tu código. Te dice si vale la pena reescribirlo, lo planifica módulo a módulo y compara el port en Rust con el original con las entradas que corrés.",
        body: "Apuntá <code>cargo riir</code> a un código en C, C++, Python, JavaScript/TypeScript, Go, Java/Kotlin, C#, Ruby, PHP, Elixir, shell o COBOL. Puntúa el caso para Rust y elige los primeros módulos a portar. Después corre el programa viejo y el nuevo con las mismas entradas y rompe el build si difieren. El Rust lo escribís vos, o tu agente de código. Y te dice cuándo no hacerlo.",
        cta_primary: "Instalar en 60 segundos",
        github: "Estrella en GitHub",
        copy: "Copiar",
        copied: "Copiado",
        card_alt: "Tarjeta de puntaje para jq: 95 sobre 100, blazingly justified",
        card_caption: r##"<code>cargo riir scan ./jq --card crab.svg</code> — se dibuja en tu máquina, sin servicios de imágenes."##,
    },
    try_it: Try {
        nav: "Probar",
        cta: "Probarlo con un repo",
        title: "Probalo con un repo",
        intro: "Pegá un repositorio público de GitHub y mirá su puntaje de cangrejos. No hay que instalar nada.",
        label: "Repositorio de GitHub",
        button: "Analizar",
        examples: "O probá con:",
        folder: "Analizar una carpeta de esta compu",
        folder_note: "Para código privado: no se sube nada, aunque el navegador lo llame así.",
        zip: "Abrir un ZIP del código",
        zip_note: "Sirve el de «Download ZIP» de GitHub, también desde el teléfono. No se sube.",
        no_script: "Hace falta JavaScript. En una terminal: <code>npx cargo-riir scan CARPETA</code>",
        note: "Es el mismo <code>cargo riir scan</code>, corriendo en tu navegador. El código llega directo de GitHub y no se manda a ningún otro lado.",
        words: &[
            (
                "zip",
                "No se puede leer ese ZIP: tiene que ser uno sin contraseña, como el que da GitHub.",
            ),
            (
                "big_zip",
                "Ese ZIP es demasiado grande para el navegador. Descomprimilo y analizá la carpeta en una terminal:",
            ),
            (
                "limit_until",
                "GitHub permite una cantidad limitada de pedidos por conexión, y esta los usó hasta las {time}. Probá de nuevo a esa hora, o analizalo en una terminal:",
            ),
            (
                "zip_instead",
                "O bajá el ZIP del repositorio y abrilo acá: eso no cuenta para el límite.",
            ),
            (
                "ready_note",
                "La lista de archivos de este ejemplo se preparó el {date}: los commits posteriores no están. Tocá «Analizar» para ver lo último.",
            ),
            ("zip_get", "Bajar el ZIP"),
            ("zip_open", "Abrir el ZIP"),
            (
                "zip_note",
                "El ZIP de GitHub deja afuera lo que el repositorio marca como export-ignore, así que el resultado puede diferir del de un clon.",
            ),
            (
                "aside",
                "Sin contar: {count} líneas de documentación, ejemplos, proyectos de prueba o librerías copiadas, en {where}",
            ),
            ("share", "Compartir"),
            ("badge", "Copiar la insignia para el README"),
            ("languages", "Lenguajes"),
            ("others", "otros"),
            ("crates", "Sus librerías, en Rust"),
            ("unknown", "sin equivalente conocido"),
            ("none", "no hace falta"),
            ("more", "y {count} más, en el plan"),
            ("plan", "El plan completo"),
            (
                "plan_intro",
                "Qué módulos van en cada etapa, qué crates usar y qué comprobar, en Markdown y en inglés.",
            ),
            ("plan_save", "Descargar el plan"),
            ("plan_open", "Leerlo acá"),
            (
                "big_folder",
                "Esa carpeta es demasiado grande para el navegador. Se puede analizar en una terminal:",
            ),
            ("reading", "Leyendo {total} archivos…"),
            (
                "share_text",
                "{repo}: {score}/100 en la escala de cangrejos 🦀",
            ),
            ("listing", "Pidiendo a GitHub la lista de archivos…"),
            ("loading", "Bajando {done} de {total} archivos…"),
            ("scanning", "Analizando…"),
            ("started", "Analizando {repo}…"),
            (
                "bad",
                "Eso no parece un repositorio de GitHub. Usá un enlace como https://github.com/owner/repo",
            ),
            (
                "missing",
                "GitHub no tiene un repositorio público llamado {repo}.",
            ),
            (
                "limit",
                "GitHub permite una cantidad limitada de pedidos por conexión. Probá de nuevo en un rato, o analizalo en una terminal:",
            ),
            (
                "big",
                "{repo} es demasiado grande para el navegador. Se puede analizar en una terminal:",
            ),
            ("failed", "No se pudo analizar: {error}. En una terminal:"),
            (
                "lines",
                "{code} líneas de código, {tests} de tests, {files} archivos",
            ),
            ("why", "Por qué"),
            ("first", "Por dónde empezar"),
            ("unit", "{lines} líneas"),
            ("leaf", "{lines} líneas, no depende de otro módulo"),
            (
                "later",
                "{lines} líneas, cuando estén portados los módulos que usa",
            ),
            ("card", "Descargar la tarjeta"),
            ("link", "Copiar enlace al resultado"),
            ("copy", "Copiar"),
            ("copied", "Copiado"),
            ("star", "Estrella en GitHub"),
            ("alt", "Puntaje de {repo}: {score} de 100"),
            ("at", "commit {sha}"),
            (
                "blazingly_justified",
                "Hay buenos motivos para pasarlo a Rust. Igual, de a un módulo por vez.",
            ),
            (
                "approved",
                "Vale la pena con un plan: primero resolvé los contras y después empezá por los módulos que no dependen de nada.",
            ),
            (
                "hot_paths_only",
                "No reescribas todo. Medí primero y pasá a Rust solo las partes lentas o riesgosas.",
            ),
            (
                "please_dont",
                "Reescribirlo costaría más de lo que arregla.",
            ),
            ("already_rust", "Ya está en Rust."),
            (
                "nothing_to_scan",
                "Acá no hay código fuente que pueda evaluar.",
            ),
        ],
    },
    stats: &[
        Stat {
            value: "14",
            label: "agent skills",
        },
        Stat {
            value: "11",
            label: "comandos slash",
        },
        Stat {
            value: "1.200+",
            label: "mapeos librería → crate",
        },
        Stat {
            value: "0",
            label: "unsafe, auditado por sí mismo",
        },
    ],
    meme: Meme {
        title: "El meme vs. el método",
        intro: "Por fuera es un meme; por dentro, un manual de migración.",
        col_meme: "El meme",
        col_real: "Lo que este repo hace de verdad",
        rows: &[
            (
                "“Convertí mi código automáticamente”",
                "Nada acá traduce código. Decide, planifica y verifica; el Rust lo escribís vos o tu agente de código.",
            ),
            (
                "“Reescríbelo en Rust” 🦀",
                "Reescribe <em>las partes correctas</em>, hoja primero, detrás de la interfaz existente.",
            ),
            (
                "“Reescribamos todo este fin de semana”",
                "Olas. Cada una se publica y se puede revertir.",
            ),
            (
                "“Blazingly fast” 🚀",
                "<code>cargo riir diff</code> corre lo viejo y lo nuevo con las mismas entradas: primero salida idéntica, después velocidad.",
            ),
            (
                "“Concurrencia sin miedo”",
                "Pruebas de paridad <em>con miedo</em>: golden files, property tests, fuzzing diferencial.",
            ),
            (
                "“Seguro por defecto”",
                "<code>cargo riir audit</code> cuenta el <code>unsafe</code> que colaste.",
            ),
            (
                "“Rust es siempre la respuesta”",
                "<code>/riir:should-i</code> dice <strong>no</strong> cuando la respuesta es no.",
            ),
            (
                "“Convence a tu jefe”",
                "<code>/riir:convince-my-boss</code> escribe un caso de negocio sobrio — con fuentes, sin memes.",
            ),
        ],
    },
    tour: Tour {
        title: "Tour de 60 segundos",
        intro: "Apunta la herramienta a un codebase. Este es jq: 16k líneas de C, 2k líneas de tests, un ciclo de dependencias que cortar.",
        tabs: &[
            Tab {
                id: "scan",
                label: "scan",
                caption: "Lenguajes, dependencias, licencia, un veredicto y los primeros módulos hoja que vale la pena portar. Escribe el plan, no el Rust: el port es tuyo.",
                lines: SCAN,
            },
            Tab {
                id: "diff",
                label: "diff ✓",
                caption: "Pruebas diferenciales: el Python original y el port en Rust con las mismas 45 entradas, primero la salida, después la velocidad.",
                lines: DIFF_OK,
            },
            Tab {
                id: "caught",
                label: "diff ✗",
                caption: "El port ingenuo asumió ASCII. Pasó la prueba manual del autor en inglés y falló en la primera palabra con acento. De eso se trata.",
                lines: DIFF_BAD,
            },
            Tab {
                id: "contract",
                label: "riir.toml",
                caption: "El chequeo, escrito una vez: comandos, corpus, casos que no son archivos, diferencias que aceptás con su motivo y fallas que ya conocés (<code>--known</code>). CI, el PR y cada máquina corren lo mismo; <code>--markdown</code> arma el resumen para el PR y <code>--record</code> guarda la corrida.",
                lines: CONTRACT,
            },
            Tab {
                id: "steps",
                label: "steps",
                caption: "Un programa que recuerda estado: cada caso corre en su propio directorio vacío, se compara cada paso y el reporte nombra el paso que difiere. También se comparan los archivos que escriben los programas.",
                lines: STEPS,
            },
            Tab {
                id: "options",
                label: "options",
                caption: "Lee la ayuda de ambos programas: las opciones que le faltan al port y las que ningún caso corre, con el <code>[diff.fuzz] args</code> para pegar. Un port que acepta un flag y lo ignora es lo que se le escapa a una lista de casos.",
                lines: OPTIONS,
            },
            Tab {
                id: "guard",
                label: "guard",
                caption: "Un PR que vuelve más fácil el chequeo (más tolerancia, menos entradas, una máscara más ancha, una diferencia aceptada nueva) falla en <code>cargo riir guard</code>. Un verde sigue significando lo que significaba ayer.",
                lines: GUARD,
            },
            Tab {
                id: "json",
                label: "json",
                caption: "Para CI: <code>--json</code> (se agregan campos, nunca se renombran), <code>--markdown</code>, <code>--junit ARCHIVO</code>, <code>--jobs N</code> para correr casos en paralelo con el mismo reporte y <code>--save-old</code> para grabar un original que no puede correr en CI.",
                lines: JSON,
            },
            Tab {
                id: "status",
                label: "status",
                caption: "Cada <code>diff --record</code> agrega una línea a <code>.riir/history.jsonl</code>. Este historial sale de una copia de prueba del ejemplo, donde dos “optimizaciones” trajeron de vuelta el bug de ASCII. <code>status</code> señala el commit. <code>status --drift</code> también avisa cuando un original cambió después de portarlo (<code>ported add</code>).",
                lines: STATUS,
            },
            Tab {
                id: "audit",
                label: "audit",
                caption: "Puntaje de pureza, hotspots de unsafe, el código que lanza otros procesos (un port que corre el original pasa todos los tests) y un gate para CI. Lo corrimos sobre nosotros: 95/100, cero unsafe.",
                lines: AUDIT,
            },
            Tab {
                id: "crates",
                label: "crates",
                caption: "Más de 1.200 librerías de pip, npm, Go, Maven, NuGet, gems, Composer y C/C++ mapeadas a crates.",
                lines: CRATES,
            },
            Tab {
                id: "mcp",
                label: "mcp",
                caption: "Los mismos comandos como herramientas MCP para tu agente: JSON para <code>scan</code>, <code>crates</code>, <code>status</code> y <code>audit</code>, y Markdown para <code>plan</code>. Sin <code>--allow-diff</code> lee archivos y no abre ningún socket; <code>diff</code> ejecuta <code>./riir.toml</code>, así que necesita <code>--allow-diff</code>.",
                lines: MCP,
            },
        ],
        footnote: "Cada veredicto es una heurística sobre lenguajes, tests, tamaño, dependencias y el grafo de imports: para abrir la conversación, no es asesoría legal.",
    },
    verdicts: Verdicts {
        title: "También dice que no",
        intro: "Los veredictos van de BLAZINGLY JUSTIFIED a PLEASE DON'T. Un servicio Go ordenado y bien testeado no recibe luz verde solo por no ser Rust.",
        tiers: &[
            Tier {
                range: "80–100",
                name: "🦀🦀🦀 BLAZINGLY JUSTIFIED",
                desc: "Código con memoria insegura, pocos tests, riesgo real. Hay caso — igual hacelo incremental.",
                tone: "great",
            },
            Tier {
                range: "60–79",
                name: "🦀🦀 STRIKE FORCE APPROVED",
                desc: "Vale la pena con un plan: resolvé los contras y portá hoja primero detrás de un límite estable.",
                tone: "good",
            },
            Tier {
                range: "40–59",
                name: "🦀 HOT PATHS ONLY",
                desc: "No reescribas todo. Perfilá y mové a Rust solo las partes calientes o riesgosas, detrás de un binding.",
                tone: "meh",
            },
            Tier {
                range: "0–39",
                name: "🛑 PLEASE DON'T (yet)",
                desc: "La reescritura costaría más de lo que arregla. Escribí tests, o dejalo así.",
                tone: "no",
            },
            Tier {
                range: "—",
                name: "✅ ALREADY RUST",
                desc: "No hay nada que portar. Disfrutá los tiempos de compilación.",
                tone: "rust",
            },
            Tier {
                range: "—",
                name: "🤷 NOTHING TO OXIDIZE",
                desc: "No hay código que valga la pena escanear. Un README no es un codebase.",
                tone: "none",
            },
        ],
        note: "El puntaje se explica: cada punto viene con un motivo, pros y contras, y los primeros objetivos a tocar.",
    },
    tribunal: Tribunal {
        title: "El Tribunal RIIR",
        intro: r##"Desde 2016, <a href="https://github.com/ansuz/RIIR">ansuz/RIIR</a> junta denuncias de víctimas de la “agenda RIIR”: unos 190 issues, casi todos titulados <em>Rewrite X in Rust</em>. Llevamos a los acusados a juicio: clon superficial de cada rama por defecto, un <code>cargo riir scan</code>, sin apelaciones."##,
        defendant: "Acusado",
        charge: "Denuncias",
        code: "Código",
        verdict: "Veredicto",
        findings_title: "Lo que dictaminó el tribunal",
        findings: &[
            "Estar escrito en C no es un delito, pero es un motivo. coreutils y xz comparten el caso más fuerte (89), y uutils ya está reescribiendo coreutils.",
            "Git no esperó el veredicto: hay Rust en su árbol, y gitoxide lo reimplementa por separado.",
            "Un programa C de 39k líneas sin suite de tests debería empezar escribiendo tests, no Rust.",
            "xz es C chico y con tests. Pero su puerta trasera de 2024 se escondía en scripts de build y archivos de test, y ninguna reescritura la habría atrapado.",
            "Linux tiene 28 millones de líneas de C y ya 116k de Rust: la Strike Force está adentro del edificio.",
            "Un monolito Go bien testeado con 112 dependencias de ejecución declaradas no mejora con una reescritura. Causa desestimada.",
            "TypeScript sí se reescribió: en Go. El tribunal no tiene jurisdicción sobre Go.",
            "Seis acusados ya se habían confesado, entre ellos Bun, fish y pnpm. ansuz/RIIR no pudo ser juzgado: no hay nada que oxidar.",
        ],
        outro: r##"Escaneado el 2026-12-22 con cargo-riir 0.6.1: deja fuera amalgamas y scripts empaquetados. Reproducí cualquier veredicto: <code>git clone --depth 1 https://github.com/git/git &amp;&amp; cargo riir scan git</code>. ¿Conocés otro acusado? Mandá un PR."##,
    },
    method: Method {
        title: "El método",
        intro: "Ocho reglas que aplican las skills y el CLI, y el ciclo que sigue cada port.",
        flow: &[
            "¿Debería?",
            "Escanear y planificar olas",
            "Fijar comportamiento",
            "Costura / límite",
            "Portar una unidad hoja",
            "¿Paridad?",
            "Proteger el contrato",
            "Publicar detrás de un switch",
            "Limpiar y auditar",
        ],
        flow_title: "Una unidad a la vez",
        rules_title: "Reglas de juego",
        rules: &[
            (
                "Nunca una reescritura big-bang",
                "El sistema viejo sigue corriendo hasta que cada pieza esté comprobada.",
            ),
            (
                "Hoja primero",
                "Portá módulos de los que nada más depende: cada paso es chico y reversible.",
            ),
            (
                "Primero comportamiento, después idiomas",
                "Portá también los bugs; marcalos <code>// PARITY:</code> y arreglalos en otro cambio.",
            ),
            (
                "Evidencia, no intuición",
                "Cada PR lleva números de paridad. “Compila” no es un test.",
            ),
            (
                "Límites angostos",
                "Un dueño por asignación, sin panics cruzando FFI, headers generados.",
            ),
            (
                "Saber cuándo parar",
                "“Solo hot paths” y “no” son resultados válidos.",
            ),
            (
                "Un chequeo más flojo es una falla",
                "<code>cargo riir guard</code> falla un PR que vuelve más fácil pasar el contrato de paridad.",
            ),
            (
                "Decir qué no se comparó",
                "Cada reporte dice qué cubrió la corrida. Un verde nunca esconde un hueco.",
            ),
        ],
    },
    install: Install {
        title: "Instalar",
        intro: "Empezá por el CLI: no necesita ningún agente. Las skills y el plugin le enseñan a tu agente de código a usarlo, y funcionan sin él.",
        cards: &[
            Card {
                tag: "CLI",
                title: "cargo riir",
                body: "Escanea, planifica, mapea crates, compara comportamiento, cuida el contrato y puntúa el <code>unsafe</code>. Sin red, sin telemetría. Binario ya compilado: no hace falta Rust.",
                code: CLI_CMD,
                note: r##"O bajá un binario ya compilado para Linux, macOS o Windows desde <a href="https://github.com/luckberonne/rewrite-it-in-rust/releases/latest">Releases</a>."##,
            },
            Card {
                tag: "Claude Code",
                title: "Plugin: skills, comandos y agentes",
                body: "14 skills, 11 comandos <code>/riir:*</code> y 4 subagentes. Empezá con <code>/riir:scan</code>.",
                code: PLUGIN_CMD,
                note: "Dentro de una sesión de Claude Code.",
            },
            Card {
                tag: "Cualquier agente",
                title: "skills.sh",
                body: "Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode, Windsurf y todo lo que lea <code>SKILL.md</code>. Solo las skills.",
                code: INSTALL_CMD,
                note: "Instala las 14 skills donde tu agente las busca.",
            },
        ],
    },
    languages: Languages {
        title: "Lenguajes",
        intro: "Si puede llamar a C o hablar por stdin/HTTP, hay un camino.",
        from: "Desde",
        bridge: "Puente habitual",
        skill: "Skill",
        rows: LANG_ROWS,
    },
    faq: Faq {
        title: "Preguntas frecuentes",
        intro: "Las respuestas honestas.",
        items: &[
            (
                "¿Es un chiste?",
                "El README sí. Las skills no: cubren reemplazo incremental, reglas de ownership en FFI, pruebas diferenciales y limpieza de Rust traducido a máquina — y te dicen cuándo no migrar.",
            ),
            (
                "¿Traduce mi código?",
                "No. Decide, planifica y verifica. <code>cargo riir diff</code> corre el programa viejo y el nuevo con las mismas entradas y muestra dónde difieren; las skills te guían a vos o a tu agente de código mientras escribís el Rust. Para C, la skill señala herramientas que escriben un primer borrador, y el mismo chequeo se les aplica.",
            ),
            (
                "¿Reescribe todo mi proyecto automáticamente?",
                "No, y no deberías quererlo. Te ayuda a vos y a tu agente a decidir, planificar, portar una unidad a la vez y comprobar cada paso.",
            ),
            (
                "Entonces, ¿para qué sirve?",
                "Para decidir <em>si</em> conviene llevar un código a Rust, y <em>cómo</em>. <code>cargo riir scan</code> lee 36 lenguajes y sus manifiestos, mapea más de 1.200 librerías a crates, encuentra los módulos hoja por donde empezar y da un veredicto de sí o no; <code>/riir:should-i</code> y <code>/riir:convince-my-boss</code> lo convierten en una decisión y un caso de negocio. Después, las herramientas de paridad verifican cada paso con las entradas que les des, y dicen exactamente eso.",
            ),
            (
                "¿Cuándo no conviene usarlo?",
                "Cuando querés un traductor (para C hay herramientas que escriben un primer borrador). Cuando necesitás una prueba para toda entrada posible: <code>diff</code> compara códigos de salida y salidas en las entradas que corre, generadas incluidas, y eso es evidencia, no una demostración. Cuando lo que importa es un efecto (HTTP, una base de datos, una interfaz gráfica) que nunca llega a la salida. Cuando la lentitud es del algoritmo o de la E/S: perfilá primero. Cuando nadie va a mantener el Rust. Y cuando querés que el crab score decida por vos: es una heurística que abre la conversación.",
            ),
            (
                "¿<code>cargo riir</code> manda mi código a algún lado?",
                "No. Sin acceso a red, sin telemetría. Lee archivos locales e imprime texto. Este sitio lo genera offline un binario Rust en <code>site/</code>.",
            ),
            (
                "¿<code>cargo riir</code> está escrito en Rust?",
                "Obvio. <code>#![forbid(unsafe_code)]</code>, y se audita a sí mismo.",
            ),
            (
                "Mi lenguaje no está en la lista.",
                "Si puede llamar a C o hablar por stdin/HTTP, hay un camino — mirá <code>other-languages-to-rust</code> y abrí un issue o un PR.",
            ),
            (
                "Mis tests pasan. ¿Alcanzan?",
                "Corré <code>cargo mutants</code>: siembra errores chicos y mira que algún test falle con cada uno. Después leé el puntaje con cuidado. En nuestro ejemplo, el port ingenuo que solo entiende ASCII, probado con una muestra en inglés, atrapa 7 de 7 y aun así falla en 37 de 47 casos de paridad. Los mutantes cambian el código, no las entradas: también hace falta un corpus variado.",
            ),
            (
                "¿Tiene relación con el proyecto Rust?",
                "No. Es un proyecto comunitario independiente. “Rust” es una marca de la Rust Foundation. El cangrejo es un dibujo propio.",
            ),
        ],
    },
    footer: Footer {
        tagline: "¿Has considerado reescribirlo en Rust?",
        built: r##"Este sitio lo genera un binario Rust sin dependencias (<code>site/</code>) y lo despliega GitHub Pages con Actions. Todo el repo es Rust: skills, plugin, CLI y sitio."##,
        project: "Proyecto",
        resources: "Recursos",
        disclaimer: "Sin relación con el proyecto Rust ni con la Rust Foundation. “Rust” es una marca de la Rust Foundation. El cangrejo es un dibujo propio.",
    },
    labels: Labels {
        pitch: "el pitch",
        tour: "60 segundos",
        verdicts: "veredictos",
        tribunal: "el tribunal",
        method: "el método",
        install: "instalar",
        languages: "lenguajes",
        faq: "preguntas",
    },
};

pub static ZH: Page = Page {
    code: "zh-CN",
    html_lang: "zh-CN",
    dir: "zh-CN/",
    name: "中文",
    short: "中文",
    title: "rewrite-it-in-rust — 你有没有考虑过用 Rust 重写它？",
    description: "命令行工具、Agent Skills 和 Claude Code 插件：判断是否该迁移到 Rust，一次一个模块地规划，并在你运行的输入上对照检查移植版与原版。它不翻译代码。",
    nav: Nav {
        method: "方法",
        tour: "导览",
        tribunal: "审判庭",
        install: "安装",
        github: "GitHub",
        menu: "菜单",
        close_menu: "关闭菜单",
        main_nav: "主导航",
        skip: "跳到正文",
        language: "语言",
        top: "回到顶部",
    },
    hero: Hero {
        kicker: r##"<code>cargo riir</code> 命令行 · Agent Skills · Claude Code 插件"##,
        title_a: "你有没有考虑过",
        title_b: "用 Rust 重写它？",
        lede: "它不翻译你的代码。它判断重写是否值得，一次一个模块地做计划，并在你运行的输入上对照检查 Rust 版本与原版。",
        body: "把 <code>cargo riir</code> 指向 C、C++、Python、JavaScript/TypeScript、Go、Java/Kotlin、C#、Ruby、PHP、Elixir、shell 或 COBOL 的代码库。它评估用 Rust 重写的理由，并挑出最先该移植的模块；然后用相同的输入运行旧程序和新程序，输出不一致就让构建失败。Rust 由你或你的编码代理来写。它也会告诉你什么时候不该做。",
        cta_primary: "60 秒安装",
        github: "在 GitHub 上加星",
        copy: "复制",
        copied: "已复制",
        card_alt: "jq 的评分卡：95 分（满分 100），blazingly justified",
        card_caption: r##"<code>cargo riir scan ./jq --card crab.svg</code> —— 在你自己的机器上绘制，不依赖图片服务。"##,
    },
    try_it: Try {
        nav: "试一试",
        cta: "用一个仓库试试",
        title: "用一个仓库试试",
        intro: "粘贴一个公开的 GitHub 仓库，查看它的螃蟹评分。无需安装。",
        label: "GitHub 仓库",
        button: "扫描",
        examples: "或者试试：",
        folder: "扫描本机的文件夹",
        folder_note: "适用于私有代码：不会上传任何内容，即使浏览器这样提示。",
        zip: "打开代码的 ZIP 文件",
        zip_note: "GitHub 的 “Download ZIP” 下载的文件即可，手机上也能用。文件不会被上传。",
        no_script: "此功能需要 JavaScript。在终端中：<code>npx cargo-riir scan 文件夹</code>",
        note: "与 <code>cargo riir scan</code> 相同，在你的浏览器中运行。代码直接来自 GitHub，不会发送到其他任何地方。",
        words: &[
            (
                "zip",
                "无法读取这个 ZIP：它必须没有密码，例如 GitHub 提供的那种。",
            ),
            (
                "big_zip",
                "这个 ZIP 对浏览器来说太大了。请解压后在终端中扫描该文件夹：",
            ),
            (
                "limit_until",
                "GitHub 限制每个连接的请求次数，本连接的次数已用完，{time} 恢复。请届时再试，或在终端中扫描：",
            ),
            (
                "zip_instead",
                "或者下载该仓库的 ZIP 文件并在此打开：这不计入限制。",
            ),
            (
                "ready_note",
                "这个示例的文件列表生成于 {date}，之后的提交不包含在内。点击“扫描”可查看最新结果。",
            ),
            ("zip_get", "下载 ZIP"),
            ("zip_open", "打开 ZIP"),
            (
                "zip_note",
                "GitHub 的 ZIP 不包含仓库标记为 export-ignore 的内容，因此结果可能与克隆仓库的不同。",
            ),
            (
                "aside",
                "未计入：{where} 中的 {count} 行文档、示例、演练场或复制的库",
            ),
            ("share", "分享"),
            ("badge", "复制 README 徽章"),
            ("languages", "语言"),
            ("others", "其他"),
            ("crates", "它的库，在 Rust 中"),
            ("unknown", "没有已知的对应库"),
            ("none", "不需要"),
            ("more", "还有 {count} 个，见计划"),
            ("plan", "完整计划"),
            (
                "plan_intro",
                "每一波迁移哪些模块、使用哪些 crate、检查什么（Markdown，英文）。",
            ),
            ("plan_save", "下载计划"),
            ("plan_open", "在此阅读"),
            (
                "big_folder",
                "该文件夹对浏览器来说太大了。可以在终端中扫描：",
            ),
            ("reading", "正在读取 {total} 个文件…"),
            ("share_text", "{repo}：螃蟹评分 {score}/100 🦀"),
            ("listing", "正在向 GitHub 获取文件列表…"),
            ("loading", "正在下载文件：{done} / {total}…"),
            ("scanning", "正在扫描…"),
            ("started", "正在扫描 {repo}…"),
            (
                "bad",
                "这不像是 GitHub 仓库。请使用类似 https://github.com/owner/repo 的链接",
            ),
            ("missing", "GitHub 上没有名为 {repo} 的公开仓库。"),
            (
                "limit",
                "GitHub 限制每个连接的请求次数。请稍后再试，或在终端中扫描：",
            ),
            ("big", "{repo} 对浏览器来说太大了。可以在终端中扫描："),
            ("failed", "无法扫描：{error}。在终端中："),
            ("lines", "{code} 行代码，{tests} 行测试，{files} 个文件"),
            ("why", "理由"),
            ("first", "从哪里开始"),
            ("unit", "{lines} 行"),
            ("leaf", "{lines} 行，不依赖其他模块"),
            ("later", "{lines} 行，需先迁移它所用的模块"),
            ("card", "下载评分卡"),
            ("link", "复制结果链接"),
            ("copy", "复制"),
            ("copied", "已复制"),
            ("star", "在 GitHub 上加星"),
            ("alt", "{repo} 的评分：{score}（满分 100）"),
            ("at", "提交 {sha}"),
            (
                "blazingly_justified",
                "有充分的理由使用 Rust。但仍要一次迁移一个模块。",
            ),
            (
                "approved",
                "有计划的迁移值得做：先解决缺点，再从不依赖其他模块的部分开始。",
            ),
            (
                "hot_paths_only",
                "不要全部重写。先做性能分析，再迁移缓慢或高风险的部分。",
            ),
            ("please_dont", "重写的代价高于收益。"),
            ("already_rust", "它已经是 Rust 了。"),
            ("nothing_to_scan", "这里没有可以评估的源代码。"),
        ],
    },
    stats: &[
        Stat {
            value: "14",
            label: "个 agent skills",
        },
        Stat {
            value: "11",
            label: "个斜杠命令",
        },
        Stat {
            value: "1,200+",
            label: "个库 → crate 映射",
        },
        Stat {
            value: "0",
            label: "处 unsafe（自我审计）",
        },
    ],
    meme: Meme {
        title: "梗 vs. 方法",
        intro: "外面是个梗，里面是迁移手册。",
        col_meme: "梗",
        col_real: "这个仓库实际做的事",
        rows: &[
            (
                "“自动转换我的代码库”",
                "这里没有任何东西会翻译代码。它负责判断、规划和检查；Rust 由你或你的编码代理来写。",
            ),
            (
                "“用 Rust 重写它” 🦀",
                "只重写<em>该重写的部分</em>，从叶子模块开始，藏在现有接口后面。",
            ),
            (
                "“这个周末全部重写”",
                "分波次。每一波都能发布，每一波都能回滚。",
            ),
            (
                "“Blazingly fast” 🚀",
                "<code>cargo riir diff</code> 用同一批输入跑旧代码和新代码：先求输出一致，再谈速度。",
            ),
            (
                "“无惧并发”",
                "<em>提心吊胆</em>的一致性测试：黄金文件、属性测试、差分模糊测试。",
            ),
            (
                "“默认内存安全”",
                "<code>cargo riir audit</code> 数出你夹带进来的 <code>unsafe</code>。",
            ),
            (
                "“Rust 永远是答案”",
                "当答案是“不”时，<code>/riir:should-i</code> 会说 <strong>不</strong>。",
            ),
            (
                "“说服你的老板”",
                "<code>/riir:convince-my-boss</code> 写一份冷静的商业论证 —— 有出处，没有梗。",
            ),
        ],
    },
    tour: Tour {
        title: "60 秒导览",
        intro: "把它指向一个代码库。这是 jq：1.6 万行 C，2 千行测试，还有一个要切开的依赖环。",
        tabs: &[
            Tab {
                id: "scan",
                label: "scan",
                caption: "语言、依赖、许可证、结论，以及最先值得移植的叶子模块。它写计划，不写 Rust：移植由你来做。",
                lines: SCAN,
            },
            Tab {
                id: "diff",
                label: "diff ✓",
                caption: "差分测试：Python 原版和 Rust 移植版跑同样的 45 个输入，先看输出，再看速度。",
                lines: DIFF_OK,
            },
            Tab {
                id: "caught",
                label: "diff ✗",
                caption: "天真的移植假设了 ASCII。它通过了作者用英文做的手动测试，却在第一个带重音的单词上失败。这就是重点。",
                lines: DIFF_BAD,
            },
            Tab {
                id: "contract",
                label: "riir.toml",
                caption: "把检查一次写下来：命令、语料、不是文件的用例、带理由接受的差异，以及已知的失败（<code>--known</code>）。CI、PR 和每台电脑运行的是同一件事；<code>--markdown</code> 生成 PR 摘要，<code>--record</code> 保存这次运行。",
                lines: CONTRACT,
            },
            Tab {
                id: "steps",
                label: "steps",
                caption: "会记住状态的程序：每个用例在自己的空目录里运行，每一步都会比较，报告会指出是哪一步不同。程序写出的文件也会比较。",
                lines: STEPS,
            },
            Tab {
                id: "options",
                label: "options",
                caption: "读取两个程序的帮助：移植版缺少的选项，以及没有任何用例运行过的选项，并给出可直接粘贴的 <code>[diff.fuzz] args</code>。接受某个参数却忽略它的移植，正是用例列表会漏掉的。",
                lines: OPTIONS,
            },
            Tab {
                id: "guard",
                label: "guard",
                caption: "让检查变宽松的 PR（更高的容差、更少的输入、更宽的掩码、新增的已接受差异）会让 <code>cargo riir guard</code> 失败。绿色的含义不会悄悄改变。",
                lines: GUARD,
            },
            Tab {
                id: "json",
                label: "json",
                caption: "给 CI 用：<code>--json</code>（只增加字段，不改名）、<code>--markdown</code>、<code>--junit FILE</code>、<code>--jobs N</code>（并行运行用例，报告不变），以及 <code>--save-old</code>（录下无法在 CI 里运行的原程序）。",
                lines: JSON,
            },
            Tab {
                id: "status",
                label: "status",
                caption: "每次 <code>diff --record</code> 都会在 <code>.riir/history.jsonl</code> 里追加一行。这段历史来自示例的一个测试副本：两次“提速”把 ASCII 错误又带了回来，<code>status</code> 指出是哪个提交。 <code>status --drift</code> 还会指出某个原文件在被移植之后又改动了（<code>ported add</code>）。",
                lines: STATUS,
            },
            Tab {
                id: "audit",
                label: "audit",
                caption: "纯度评分、unsafe 热点、启动其他进程的代码（直接运行原程序的“移植”能通过所有测试）和 CI 关卡。我们对自己跑了一遍：95/100，零 unsafe。",
                lines: AUDIT,
            },
            Tab {
                id: "crates",
                label: "crates",
                caption: "来自 pip、npm、Go、Maven、NuGet、gems、Composer 和 C/C++ 的 1,200 多个库名映射到 crate。",
                lines: CRATES,
            },
            Tab {
                id: "mcp",
                label: "mcp",
                caption: "同样的命令，以 MCP 工具的形式交给你的 Agent：<code>scan</code>、<code>crates</code>、<code>status</code>、<code>audit</code> 返回 JSON，<code>plan</code> 返回 Markdown。未启用 <code>--allow-diff</code> 时只读取文件，不打开网络端口；<code>diff</code> 会执行 <code>./riir.toml</code>，所以需要 <code>--allow-diff</code>。",
                lines: MCP,
            },
        ],
        footnote: "每个结论都是基于语言、测试、规模、依赖和导入图的启发式判断：用来开启对话，不是法律意见。",
    },
    verdicts: Verdicts {
        title: "它也会说不",
        intro: "结论从 BLAZINGLY JUSTIFIED 到 PLEASE DON'T。一个整洁、测试良好的 Go 服务不会仅仅因为不是 Rust 就拿到绿灯。",
        tiers: &[
            Tier {
                range: "80–100",
                name: "🦀🦀🦀 BLAZINGLY JUSTIFIED",
                desc: "内存不安全的代码、薄弱的测试、真实的风险。理由充分 —— 但仍然要增量进行。",
                tone: "great",
            },
            Tier {
                range: "60–79",
                name: "🦀🦀 STRIKE FORCE APPROVED",
                desc: "有计划的迁移值得做：先解决缺点，再从叶子模块开始，藏在稳定的边界后面。",
                tone: "good",
            },
            Tier {
                range: "40–59",
                name: "🦀 HOT PATHS ONLY",
                desc: "不要全部重写。先做性能分析，再把热点或高风险部分移到绑定后面的 Rust。",
                tone: "meh",
            },
            Tier {
                range: "0–39",
                name: "🛑 PLEASE DON'T (yet)",
                desc: "重写的代价高于收益。先写测试，或者放着别动。",
                tone: "no",
            },
            Tier {
                range: "—",
                name: "✅ ALREADY RUST",
                desc: "没什么可移植的。享受编译时间吧。",
                tone: "rust",
            },
            Tier {
                range: "—",
                name: "🤷 NOTHING TO OXIDIZE",
                desc: "没有值得扫描的代码。一个 README 不算代码库。",
                tone: "none",
            },
        ],
        note: "评分是可解释的：每一分都附带理由、优缺点，以及第一批该动手的目标。",
    },
    tribunal: Tribunal {
        title: "RIIR 审判庭",
        intro: r##"自 2016 年以来，<a href="https://github.com/ansuz/RIIR">ansuz/RIIR</a> 收集了“RIIR 议程”受害者的控诉：大约 190 个 issue，大多标题是 <em>Rewrite X in Rust</em>。我们把被告带上法庭：浅克隆每个默认分支，跑一次 <code>cargo riir scan</code>，不接受上诉。"##,
        defendant: "被告",
        charge: "指控",
        code: "代码",
        verdict: "判决",
        findings_title: "法庭认定",
        findings: &[
            "用 C 写不是罪，但它是动机。coreutils 和 xz 的案子并列最有力（89 分），而 uutils 已经在重写 coreutils 了。",
            "Git 没有等判决：它的树里已经有 Rust，gitoxide 还另外重新实现了它。",
            "一个 3.9 万行、没有测试套件的 C 程序，应该先写测试，而不是先写 Rust。",
            "xz 是小而有测试的 C。不过它 2024 年的后门藏在构建脚本和测试文件里，任何重写都抓不到。",
            "Linux 有 2800 万行 C，而且已经有 11.6 万行 Rust：突击队已经进了大楼。",
            "一个有 112 个声明的运行时依赖、测试良好的 Go 单体，不会因为重写而变好。驳回起诉。",
            "TypeScript 确实被重写了：用的是 Go。本庭对 Go 没有管辖权。",
            "六名被告早已认罪，其中包括 Bun、fish 和 pnpm。ansuz/RIIR 本身无法受审：没有任何东西可以氧化。",
        ],
        outro: r##"扫描于 2026-12-22（使用 cargo-riir 0.6.1：它不计入合并源文件和打包脚本）。任何判决都可以复现：<code>git clone --depth 1 https://github.com/git/git &amp;&amp; cargo riir scan git</code>。还知道别的被告？发个 PR。"##,
    },
    method: Method {
        title: "方法",
        intro: "技能和命令行强制执行的八条规则，以及每次移植遵循的循环。",
        flow: &[
            "该不该？",
            "扫描并规划波次",
            "固定行为",
            "接缝 / 边界",
            "移植一个叶子单元",
            "一致吗？",
            "守住检查约定",
            "藏在开关后发布",
            "清理与审计",
        ],
        flow_title: "一次一个单元",
        rules_title: "基本规则",
        rules: &[
            (
                "绝不搞大爆炸式重写",
                "旧系统一直运行，直到每一块都经过检查。",
            ),
            (
                "叶子优先",
                "先移植没有别人依赖的模块，让每一步都小且可回滚。",
            ),
            (
                "先行为，后风格",
                "连 bug 一起移植；标上 <code>// PARITY:</code>，在另一个改动里修。",
            ),
            (
                "证据，而不是感觉",
                "每个 PR 都带上一致性数字。“能编译”不是测试。",
            ),
            (
                "狭窄的边界",
                "每块分配只有一个所有者，跨 FFI 不 panic，头文件生成。",
            ),
            ("知道何时停下", "“只做热点路径”和“不做”都是有效结果。"),
            (
                "检查变宽松就是失败",
                "<code>cargo riir guard</code> 会让把一致性约定放宽的 PR 失败。",
            ),
            (
                "说明没比较什么",
                "每份报告都会写明这次运行覆盖了什么。绿色不会掩盖漏洞。",
            ),
        ],
    },
    install: Install {
        title: "安装",
        intro: "先装命令行：它不需要任何代理。技能和插件教你的编码代理使用它，没有它也能用。",
        cards: &[
            Card {
                tag: "CLI",
                title: "cargo riir",
                body: "扫描、规划、映射 crate、比较行为、守住检查约定，并给 <code>unsafe</code> 打分。不联网，无遥测。预编译二进制，无需 Rust 工具链。",
                code: CLI_CMD,
                note: r##"或者从 <a href="https://github.com/luckberonne/rewrite-it-in-rust/releases/latest">Releases</a> 下载 Linux、macOS 或 Windows 的预编译二进制。"##,
            },
            Card {
                tag: "Claude Code",
                title: "插件：技能、命令和代理",
                body: "14 个技能、11 个 <code>/riir:*</code> 命令和 4 个子代理。从 <code>/riir:scan</code> 开始。",
                code: PLUGIN_CMD,
                note: "在 Claude Code 会话里执行。",
            },
            Card {
                tag: "任何代理",
                title: "skills.sh",
                body: "Claude Code、Codex、Cursor、Gemini CLI、Copilot、OpenCode、Windsurf，以及任何能读 <code>SKILL.md</code> 的工具。只安装技能。",
                code: INSTALL_CMD,
                note: "把 14 个技能安装到你的代理查找它们的位置。",
            },
        ],
    },
    languages: Languages {
        title: "语言",
        intro: "只要能调用 C 或通过 stdin/HTTP 通信，就有路可走。",
        from: "从",
        bridge: "常用桥接",
        skill: "技能",
        rows: LANG_ROWS,
    },
    faq: Faq {
        title: "常见问题",
        intro: "诚实的回答。",
        items: &[
            (
                "这是个玩笑吗？",
                "README 是。技能不是：它们涵盖增量替换、FFI 所有权规则、差分测试和 机器翻译所得 Rust 的清理 —— 并且会告诉你什么时候不该迁移。",
            ),
            (
                "它会翻译我的代码吗？",
                "不会。它负责判断、规划和检查。<code>cargo riir diff</code> 用相同的输入运行旧程序和新程序，并指出差异所在；技能在你或你的编码代理编写 Rust 时给予指导。对于 C，技能会指向能生成初稿的工具，同样的检查也适用于它们。",
            ),
            (
                "它会自动重写我的整个项目吗？",
                "不会，你也不该希望如此。它帮你和你的代理做决定、做计划、一次移植一个单元，并检查每一步。",
            ),
            (
                "那它到底是做什么用的？",
                "判断一个代码库<em>是否</em>值得迁移到 Rust，以及<em>怎么</em>迁移。<code>cargo riir scan</code> 能识别 36 种语言及其依赖清单，把 1,200 多个库名映射到 crate，找出应该先迁移的叶子模块，并给出做或不做的结论；<code>/riir:should-i</code> 和 <code>/riir:convince-my-boss</code> 把它变成一个决定和一份商业论证。之后，一致性工具用你提供的输入验证每一步，并且只说它验证过的东西。",
            ),
            (
                "什么时候不该用它？",
                "当你想要一个翻译器时（C 项目有工具可以生成初稿）。当你需要对所有输入的证明时：<code>diff</code> 只比较它运行过的输入（包括生成的输入）上的退出码和输出，这是证据，不是证明。当你关心的是到不了输出的副作用时（HTTP、数据库、图形界面）。当慢是因为算法或 I/O 时：先做性能分析。当没人会维护这份 Rust 时。还有，当你想让螃蟹分数替你做决定时：它只是开启讨论的启发式判断。",
            ),
            (
                "<code>cargo riir</code> 会把我的代码发到哪里吗？",
                "不会。不联网，无遥测。它只在本地读文件并打印文本。这个网站也是由 <code>site/</code> 里一个 Rust 二进制离线生成的。",
            ),
            (
                "<code>cargo riir</code> 是用 Rust 写的吗？",
                "当然。<code>#![forbid(unsafe_code)]</code>，而且它会审计自己。",
            ),
            (
                "我的语言不在列表里。",
                "只要能调用 C 或通过 stdin/HTTP 通信，就有路 —— 看 <code>other-languages-to-rust</code>，然后开 issue 或 PR。",
            ),
            (
                "我的测试都通过了，够了吗？",
                "运行 <code>cargo mutants</code>：它会植入小错误，检查每个错误是否都有测试失败。然后谨慎看待分数。在我们的示例里，只认 ASCII 的草率版本只用一份英文样本测试，7 个变异全部被捕获，却仍在 47 个一致性用例中错了 37 个。变异测试改的是代码，不是输入：你还需要一份多样的语料。",
            ),
            (
                "这和 Rust 官方有关吗？",
                "没有。这是一个独立的社区项目。“Rust” 是 Rust Foundation 的商标。螃蟹是我们自己画的。",
            ),
        ],
    },
    footer: Footer {
        tagline: "你有没有考虑过用 Rust 重写它？",
        built: r##"这个网站由一个无依赖的 Rust 二进制（<code>site/</code>）生成，并由 Actions 部署到 GitHub Pages。整个仓库都是 Rust：技能、插件、CLI 和网站。"##,
        project: "项目",
        resources: "资源",
        disclaimer: "与 Rust 项目或 Rust Foundation 无关。“Rust” 是 Rust Foundation 的商标。螃蟹是我们自己画的。",
    },
    labels: Labels {
        pitch: "开场",
        tour: "60 秒",
        verdicts: "结论",
        tribunal: "审判庭",
        method: "方法",
        install: "安装",
        languages: "语言",
        faq: "问题",
    },
};

pub static PAGES: [&Page; 3] = [&EN, &ES, &ZH];
