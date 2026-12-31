//! Command-line interface for `cargo riir`.

use crate::audit::{self, AuditReport};
use crate::card::{self, Card};
use crate::contract;
use crate::cratemap::{self, ECOSYSTEMS};
use crate::diff;
use crate::plan::{self, PlanOptions};
use crate::scan::{self, ScanOptions, ScanReport};
use crate::status::{self, Record};
use crate::ui::{self, bold, cyan, dim, green, orange, pct, red, thousands, yellow};
use crate::verdict::Tier;
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "cargo-riir",
    bin_name = "cargo riir",
    version,
    about = "🦀 Have you considered rewriting it in Rust? Scan, plan, map crates, diff and audit a migration to Rust.",
    after_help = "By what they are for:\n  look at a codebase    scan, plan, crates\n  compare two programs  init, diff, status, options, coverage, http, driver\n  port with an agent    next, unit, gate, guard, hooks, ported, audit\n  connect the agent     setup, mcp\n\nExamples:\n  cargo riir scan ./legacy-app      (start here: is it worth it, and where to begin)\n  cargo riir plan ./legacy-app -o RIIR_PLAN.md\n  cargo riir init tool.py           (writes riir.toml: what to compare)\n  cargo riir diff                   (reads riir.toml)\n  cargo riir diff --self-check      (the original against itself)\n  cargo riir diff --fuzz 200        (plus 200 mutated inputs)\n  cargo riir diff --record          (and `cargo riir status` shows the runs)\n  cargo riir diff --old 'python3 old.py {}' --new './target/release/new {}' --inputs tests/parity\n  cargo riir crates requests numpy express\n  cargo riir audit --fail-under 75\n\nWithout `cargo` on this machine, write `cargo-riir` instead of `cargo riir`."
)]
pub struct Cli {
    /// Disable colored output (also honours NO_COLOR).
    #[arg(long, global = true)]
    pub no_color: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Inventory a codebase: languages, dependencies, leaf-first targets and a crab score.
    Scan {
        /// Project root.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
        /// How many first targets to show.
        #[arg(long, default_value_t = 8)]
        top: usize,
        /// Write a shareable SVG card of the verdict.
        #[arg(long, value_name = "FILE.svg")]
        card: Option<PathBuf>,
        /// Write a small SVG badge and print the Markdown to embed it.
        #[arg(long, value_name = "FILE.svg")]
        badge: Option<PathBuf>,
        /// Also count vendored and generated code (node_modules, vendor, build, dist…), copied
        /// libraries in deps/, documentation and examples, the
        /// amalgamations and JavaScript bundles that are left out by their contents, and the
        /// scripts and tests that only serve the crates of a port in progress.
        #[arg(long)]
        all_dirs: bool,
        /// Where the program spends its time: `file,function,seconds` rows, or collapsed stacks
        /// (py-spy `--format raw`; a cProfile table exported to CSV works as rows). Adds the
        /// most a port of each module could speed the program up, as a ceiling.
        #[arg(long, value_name = "FILE")]
        profile: Option<PathBuf>,
    },
    /// Write a leaf-first migration plan in Markdown.
    Plan {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Write to a file instead of stdout (e.g. RIIR_PLAN.md).
        /// A plan that is already there is updated: ticked boxes, notes and edits are kept.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Replace the output file instead of keeping its ticked boxes and notes.
        #[arg(long, requires = "output")]
        force: bool,
        /// Max modules listed per wave (0 = all).
        #[arg(long, default_value_t = 15)]
        per_wave: usize,
        #[arg(long)]
        all_dirs: bool,
        /// Where the program spends its time: `file,function,seconds` rows, or collapsed stacks
        /// (py-spy `--format raw`; a cProfile table exported to CSV works as rows). Adds the
        /// most a port of each module could speed the program up, as a ceiling.
        #[arg(long, value_name = "FILE")]
        profile: Option<PathBuf>,
        /// Add which files change most and which change together without importing each other,
        /// counted from the local git history (read-only; at most 20,000 commits, 15 seconds).
        #[arg(long)]
        history: bool,
    },
    /// Find Rust equivalents for libraries or concepts (requests, express, libcurl, fuzzing…).
    Crates {
        /// Library or concept names.
        names: Vec<String>,
        /// Restrict to one ecosystem: python, npm, go, maven, nuget, ruby, php, c, concept.
        #[arg(long)]
        from: Option<String>,
        /// Print the whole table.
        #[arg(long)]
        all: bool,
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Write a first riir.toml for a program: the command of the original, the port's binary and where the cases go.
    #[command(
        after_help = "  cargo riir init report.py\n  cargo riir init src/tool.c --old './build/tool {}'\n\nThe command of the original is told from the file for Python, JavaScript, Ruby, Perl, PHP, Lua and shell;\nfor the rest give --old. Also adds target/ and .riir/ to .gitignore. It never replaces a riir.toml."
    )]
    Init {
        /// The original program's file, or its folder with --old. From the project's folder.
        original: PathBuf,
        /// The command that runs the original; `{}` = input file path.
        #[arg(long)]
        old: Option<String>,
        /// Project folder, where riir.toml is written.
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Differential testing: run old and new on the same inputs and compare the outputs.
    #[command(
        after_help = "Exit status:\n  0  every case ran, and none differs (accepted differences and known failures aside)\n  1  a case differs\n  2  the comparison could not run\n  3  no case that ran differs, but --case or --failed left some out\n  4  no new failure, but the list of known failures has cases that no longer fail\n\nThe first day of a port, when most cases fail:\n  cargo riir diff --update-known --allow-new   (writes riir-known.toml: commit it)\n  cargo riir diff                              (fails on anything that is not on the list)\n  cargo riir diff --update-known               (takes out what you fixed; the list only shrinks)"
    )]
    Diff {
        /// Original program. `{}` = input file path; without `{}` the file is piped to stdin.
        /// `{out}` = a new, empty directory: the files written there are compared too.
        #[arg(long)]
        old: Option<String>,
        /// Rust port, same convention.
        #[arg(long)]
        new: Option<String>,
        /// Run only the original, and write what it answers to every case in FILE. Commit it to
        /// compare the port where the original can't run (see --old-recorded).
        #[arg(long, value_name = "FILE",
              conflicts_with_all = ["old_recorded", "cases", "failed", "fail_fast", "json", "markdown", "record", "fuzz", "junit", "known", "update_known"])]
        save_old: Option<PathBuf>,
        /// Run the original against itself: every case at least twice, more than a second apart, and then
        /// generated inputs (200, or --fuzz N). Do it before pinning the cases: what differs is the
        /// original or its driver, and no port could match it. Exit 1 when it is not steady, or when it
        /// dies (a signal, or a traceback in a stderr that is compared) instead of answering;
        /// `expected_crashes` in [diff] names the traces that are how it answers.
        #[arg(long,
              conflicts_with_all = ["new", "save_old", "old_recorded", "cases", "failed", "fail_fast", "markdown", "record", "junit", "known", "update_known"])]
        self_check: bool,
        /// Run both programs on inputs that get longer, up to 512 KiB: under the arguments of every case,
        /// the longest input it has, repeated, with and without line ends, and the signs found in all
        /// inputs. For SECONDS at most, more or less, after running every case once [default: 120].
        /// Exit 1 when the time of the port grows clearly faster than the input and than that of the
        /// original, when only the port goes over the time limit, or when the answers differ; 3 when
        /// something was not compared or the time ran out. Use a release build, and an idle machine.
        #[arg(long, value_name = "SECONDS", num_args = 0..=1, default_missing_value = diff::GROW_BUDGET,
              conflicts_with_all = ["save_old", "self_check", "old_recorded", "failed", "fail_fast", "runs", "jobs", "markdown", "record", "fuzz", "junit", "known", "update_known"])]
        grow: Option<u64>,
        /// Also run both programs on one case with an output that nobody reads, as before `| head`, and
        /// on a full disk (Linux). It fails when the port panics there, complains where the original
        /// ends quietly, or says that all went well where the original fails. Not on Windows, nor with
        /// --case or --failed. Also `broken_output = ["closed", "full"]` in [diff].
        #[arg(long, conflicts_with_all = ["save_old", "self_check", "grow", "old_recorded"])]
        broken_output: bool,
        /// Compare with the answers in FILE, made by --save-old, instead of running the original.
        /// Also `old_recorded` in the contract.
        #[arg(long, value_name = "FILE")]
        old_recorded: Option<PathBuf>,
        /// Run the original even if the contract says `old_recorded`.
        #[arg(long, conflicts_with_all = ["old_recorded", "save_old"])]
        run_old: bool,
        /// Input files or directories (walked recursively). Replaces the contract's inputs.
        #[arg(long, num_args = 1..)]
        inputs: Vec<PathBuf>,
        /// Parity contract to read. Default: ./riir.toml, when --old or --new is missing.
        #[arg(long, value_name = "FILE")]
        config: Option<PathBuf>,
        /// Also require identical stderr. Without this, a difference in stderr is only reported.
        #[arg(long)]
        compare_stderr: bool,
        /// Ignore trailing whitespace, CRLF and trailing blank lines.
        #[arg(long)]
        ignore_trailing_whitespace: bool,
        /// Treat CRLF and LF as the same line ending, and nothing else.
        #[arg(long)]
        ignore_crlf: bool,
        /// Per-run timeout in seconds [default: 10].
        #[arg(long)]
        timeout: Option<f64>,
        /// Runs per input, to measure speed and catch programs that change their answer (1 = neither) [default: 3].
        #[arg(long)]
        runs: Option<usize>,
        /// Run only the cases with this name; `*` is any text and `?` one character. Repeatable.
        #[arg(long = "case", value_name = "GLOB")]
        cases: Vec<String>,
        /// Run only the cases that failed last time, or all of them if none did.
        #[arg(long)]
        failed: bool,
        /// Stop at the first difference.
        #[arg(long)]
        fail_fast: bool,
        /// Run N cases at the same time [default: 1]. The report, the exit code and the history are
        /// those of a run in order; times are not: no speed is claimed from cases that ran together,
        /// and a timeout or an unstable answer seen under load is confirmed by running the case
        /// alone. Cases that share an input file never run together; `serial = true` in riir.toml
        /// (for the contract or a case) keeps the ones that share something else apart. With
        /// --fail-fast the cases run in order.
        #[arg(long, value_name = "N")]
        jobs: Option<usize>,
        /// How many failing cases to print. First comes the shortest example of each way to fail.
        #[arg(long, default_value_t = 5)]
        show: usize,
        /// Machine-readable output for agents and scripts.
        #[arg(long, conflicts_with = "markdown")]
        json: bool,
        /// Print a Markdown summary to paste into a pull request.
        #[arg(long)]
        markdown: bool,
        /// Append the result to .riir/history.jsonl, for `cargo riir status`.
        #[arg(long)]
        record: bool,
        /// Also run N inputs made by mutating the corpus. For each kind of failure, an example is
        /// shrunk to the few bytes that matter and saved in .riir/findings. With `[diff.fuzz] args`
        /// in riir.toml they also get combinations of those options (`{input_word}` takes a word of the
        /// input), shrunk to the fewest. With
        /// `[diff.fuzz] generator`, half of the N inputs come from that program.
        #[arg(long, value_name = "N", default_value_t = 0)]
        fuzz: usize,
        /// Seed for --fuzz, to replay the same inputs [default: a new one, printed in the report].
        #[arg(long, requires = "fuzz")]
        seed: Option<u64>,
        /// Save every failing input of --fuzz as it was generated.
        #[arg(long, requires = "fuzz")]
        no_shrink: bool,
        /// List of cases that fail for now: they don't fail the run, and any other failure does.
        /// Default: the contract's `known`, or riir-known.toml next to riir.toml, if it is there.
        #[arg(long, value_name = "FILE")]
        known: Option<PathBuf>,
        /// Take the cases that no longer fail out of the list of known failures. Adds nothing.
        #[arg(long)]
        update_known: bool,
        /// Let --update-known also add the new failures.
        #[arg(long, requires = "update_known")]
        allow_new: bool,
        /// Also write a JUnit XML report, for CI test views (GitHub, GitLab, Jenkins…).
        #[arg(long, value_name = "FILE.xml")]
        junit: Option<PathBuf>,
        /// Run CASE, and add a `[[diff.accept]]` entry for how it differs to the contract. Needs
        /// --reason. Writes only to the end of the file.
        #[arg(long, value_name = "CASE", requires = "reason",
              conflicts_with_all = ["old", "new", "save_old", "self_check", "old_recorded", "run_old", "inputs", "compare_stderr", "ignore_trailing_whitespace", "ignore_crlf", "timeout", "runs", "cases", "failed", "fail_fast", "json", "markdown", "record", "fuzz", "seed", "no_shrink", "known", "update_known", "junit", "grow", "broken_output"])]
        accept: Option<String>,
        /// Why the difference of --accept is fine. It goes in the contract, and is shown with the case.
        #[arg(long, value_name = "TEXT", requires = "accept")]
        reason: Option<String>,
    },
    /// Parity over time, from the runs saved by `cargo riir diff --record`.
    #[command(
        after_help = "Exit status of --check-old:\n  0  the recording says what the original does\n  1  the original changed\n  2  the check could not run\n\nExit status of --drift:\n  0  every ported original is as it was\n  1  one changed or is gone, or its Rust side is\n  2  nothing registered, or the file cannot be read"
    )]
    Status {
        /// Project directory (with .riir/history.jsonl) or a history file. A `│` in the trend and a
        /// `↳` line mark where the locale, the time zone or the replaced inputs and commands changed.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// How many recent runs to list.
        #[arg(long, default_value_t = 10)]
        last: usize,
        /// Run the original, and tell whether it still answers what its recording says
        /// (`old_recorded` in PATH/riir.toml).
        #[arg(long, conflicts_with = "last")]
        check_old: bool,
        /// Instead of the history: fail (exit 1) when an original registered with `cargo riir ported
        /// add` changed since it was ported, and say which Rust side to review. Exit 2 when
        /// nothing is registered.
        #[arg(long, conflicts_with_all = ["last", "check_old"])]
        drift: bool,
        /// Instead of the history: write a small SVG with how many units are ported and how the last
        /// recorded run went, and print the Markdown to embed it. Draw it again when that changes.
        #[arg(long, value_name = "FILE.svg", conflicts_with_all = ["last", "check_old", "drift", "json"])]
        badge: Option<PathBuf>,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
    },
    /// Remember which original files each Rust unit was ported from, to tell when they change.
    Ported {
        /// Project directory, where riir.ported.toml lives.
        #[arg(long, default_value = ".", global = true)]
        dir: PathBuf,
        #[command(subcommand)]
        action: crate::ported::Action,
    },
    /// The next unit to port, with what an agent needs to port it; `--resume` says where the work stands.
    #[command(
        after_help = "Picks the unit with nothing internal missing: certain leaves first (imports all followed), then the order of\nRIIR_PLAN.md (rows you moved or ticked count), skipping what is ported or parked. A cycle is one unit, ported whole\nif small. A unit that is pinned or being ported comes first. The state is riir.migrate.toml, written only by:\n  cargo riir unit pin <id>               fix the cases at a commit, before the port\n  cargo riir gate --unit <id>            judge it and record the attempt; the only way to `passed`\n  cargo riir unit park <id> --reason …   set it aside; `unpark`, `forget` undo it\n  cargo riir unit reopen <id>… --reason …  take pins back, also of passed units, to correct their cases: a person's step\n  cargo riir unit ask \"…\"                keep a question for the person; `unit answer <number> \"…\"` closes it\nA language the scan does not read: write its units in RIIR_PLAN.md (`cargo riir plan` leaves a table for them).\nWorks without RIIR_PLAN.md and riir.toml, and says what is missing. Reads the project, writes nothing."
    )]
    Next {
        /// Project folder.
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
        /// Also print where the work stands and the rules that hold, for a context that starts fresh.
        #[arg(long)]
        resume: bool,
        /// The plan to follow. Default: RIIR_PLAN.md in the project.
        #[arg(long, value_name = "FILE")]
        plan: Option<PathBuf>,
        #[arg(long)]
        all_dirs: bool,
    },
    /// Print the settings of your agent that keep the rules while a unit is being ported. Writes nothing.
    #[command(
        after_help = "Prints JSON for .claude/settings.json: hooks that refuse writes to riir.toml, the cases, riir-known.toml,\nriir.migrate.toml, riir.ported.toml and the original's files, and `git stash`, `reset --hard`, `clean`, `push`, `--no-verify`;\nthat run `gate --unit` once before the agent stops; and that print `next --resume` in a new or compacted context.\nThe hooks act only while a unit is pinned or being ported; the permission rules printed with them hold always, so keep them in the settings of the project being migrated. With --plugin: the hooks/hooks.json form the plugin ships (hooks only).\nWith --for codex, gemini-cli or opencode: the same for that agent, in its own format; it says in which file it goes.\nThey are a fence; the gate is the judge: it compares with the pinned commit whether the hooks ran or not."
    )]
    Hooks {
        /// Print the file the plugin ships (hooks only), instead of settings with permission rules.
        #[arg(long)]
        plugin: bool,
        /// The agent they are for.
        #[arg(long = "for", value_enum, default_value_t, value_name = "AGENT")]
        agent: crate::hooks::Agent,
        #[command(subcommand)]
        action: Option<crate::hooks::Action>,
    },
    /// Print a program that calls one function of a library, to use as `old` and `new` in riir.toml.
    #[command(
        after_help = "For a port that is imported from the original's language, such as a PyO3 module or a Node.js addon:\n  cargo riir driver python > drivers/riir_call.py\n  cargo riir driver javascript > drivers/riir_call.mjs\nFor a port that only Rust programs use, one of those for the original, and for the port:\n  cargo riir driver rust > drivers/riir_call.rs\n\nThe first two run both sides, with the input on stdin. It prints the value with its types, or the\nexception, and any change to the arguments. A value of a kind it does not know stops it with a crash,\nwhich `diff` never takes for a match. Its --help lists how to pass arguments."
    )]
    Driver {
        #[arg(value_enum)]
        language: crate::driver::Language,
    },
    /// Start a web server, send it the requests of a file and print its answers, for `old` and `new`.
    #[command(
        after_help = "In riir.toml, the same requests for both servers:\n  [diff]\n  old = \"cargo-riir http -- python3 server.py {port}\"\n  new = \"cargo-riir http -- target/release/server {port}\"\n  inputs = [\"requests\"]\n\nThe port is a free one of this machine, in `{port}` and in the variable PORT; nothing else is contacted.\nThe requests are as in the .http files of the editors:\n  POST /items?all=1\n  Content-Type: application/json\n\n  {\"a\": 1}\n  ###\n  GET /items\n\nThe server lives for one file, so each starts from the same state. Status, headers and body are\nprinted, without Date, Server and the headers that say how the message is sent. A server that does not\nstart, answers nothing, cuts an answer or is late ends it with exit status 126, which `diff` never takes for a match."
    )]
    Http {
        /// The requests [default: stdin].
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
        /// Seconds to wait for the server to listen, and for each answer.
        #[arg(long, default_value_t = 8.0, value_name = "SECONDS")]
        timeout: f64,
        /// Send back the cookies that the server sets, as a browser does.
        #[arg(long)]
        cookies: bool,
        /// Leave a header out of what is printed. Can be repeated.
        #[arg(long, value_name = "HEADER")]
        without: Vec<String>,
        /// Print JSON bodies in one layout: keys in order, a line for each value, and `1.50` as `1.5`.
        #[arg(long)]
        json: bool,
        /// Print what the server printed, to stderr.
        #[arg(long)]
        log: bool,
        /// The command that starts the server, in the foreground.
        #[arg(last = true, required = true, value_name = "COMMAND")]
        command: Vec<String>,
    },
    /// Move a unit between states: pin its cases, park it, unpark it. Refuses what cannot happen.
    Unit {
        /// Project folder, where riir.migrate.toml lives.
        #[arg(long, default_value = ".", global = true)]
        dir: PathBuf,
        #[command(subcommand)]
        action: crate::next::Action,
    },
    /// Fail when a change makes the parity contract weaker than a base version of it.
    #[command(
        after_help = "Compares riir.toml (and the known failures) with the base: wider or new replace, higher tolerance,\nnew accept/ignore/unordered/compare entries, lower stderr level, fewer inputs or files, a longer list of\nknown failures, a changed original or recording. Tightening passes; what it cannot judge is reported\nas \"changed, review it\" and fails.\n\nExit status:\n  0  no weaker than the base\n  1  loosened, or changed in a way to review\n  2  could not compare: no such ref, shallow clone, base without a contract"
    )]
    Guard {
        /// Contract to check, or the directory that has it.
        #[arg(default_value = "riir.toml")]
        path: PathBuf,
        /// A branch, tag or commit, such as origin/main. The base is where this branch left it.
        #[arg(
            long,
            value_name = "REF",
            required_unless_present = "base_file",
            conflicts_with = "base_file"
        )]
        base: Option<String>,
        /// A copy of the base contract (its riir-known.toml is read from beside it).
        #[arg(long, value_name = "FILE")]
        base_file: Option<PathBuf>,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
    },
    /// One verdict on a ported unit: pass, fail, or could not judge. For an agent in a loop and for CI.
    #[command(
        after_help = "Compares with BASE, the commit where the cases were pinned before the port, and not with the working\ntree alone: an agent that wants green can edit the rules. Every check runs, even when one fails:\n  sources   the original's files (no new file beside them), riir.ported.toml, the build's rules and what decides the tests in Cargo.toml are as at the base\n  guard     the contract, cases, corpus and known failures are no weaker than at the base\n  build     `cargo build` (`--release` when the contract runs target/release)\n  diff      the whole contract with --fuzz, nothing known to fail\n  compared  that run was complete and compared real output\n  inputs    with --unit only: no --seed and at least 100 --fuzz, so the inputs are not known before the port\n  in_use    with --unit only: since the pin, the unit's files are gone, their code names the port\n            (itself or through a new module), nothing imports them any more or no build file names them, or the unit\n            is the whole program the contract runs; an edit is no sign. When none, a\n            NOT IN USE line, and a failure with `connect = \"each\"` in [gate]. It runs nothing: no proof\n  audit     no code of the original, no copied answers, no runtimes or processes the base lacked\n            (programs the original starts too: `runs = [\"git\"]` in [gate], pinned with the cases)\n  gaps      no todo!(), no panic that says \"not implemented\", no empty body where the original works; doubts are listed\n  clippy    `cargo clippy -- -D warnings`\n            (Cargo features besides the default ones, for build, clippy and tests: `features` in [gate]; diff then\ncompares the default build too)\n  tests     `cargo test` passes, no fewer tests run than at the base, none newly ignored\n  assertions  the text of the base's tests: nothing removed or loosened, nothing newly ignored, hidden or emptied; no file the base had under\n            tests/, testdata/ or snapshots/ (Rust sources apart) edited or gone\n  original_tests  with `original_tests` in [gate]: the original's own suite passes against the port, none skipped\n                  (`original_tests_expected_failures`: how many it marks as expected to fail)\nA check that could not look is not a pass. One that does not apply is declared in riir.toml:\n  [[gate.skip]]\n  check = \"audit\"\n  reason = \"…\"\nand `guard` fails a skip that the base did not have. Nothing is written, except with --record.\n\nExit status:\n  0  every check passed\n  1  one failed, or could not look\n  2  could not judge: no such base, not in the history of HEAD, no contract, no git"
    )]
    Gate {
        /// Project folder: the one with riir.toml and Cargo.toml (or one of those two files).
        #[arg(default_value = ".")]
        path: PathBuf,
        /// The commit where the cases were pinned, before the port. It must be in the history of HEAD.
        #[arg(long, value_name = "COMMIT", required_unless_present = "unit")]
        base: Option<String>,
        /// A unit of `cargo riir next`: compare with the commit it was pinned at (`cargo riir unit pin`),
        /// and record the run in riir.migrate.toml. A passing run is the only way a unit becomes `passed`.
        #[arg(long, value_name = "ID")]
        unit: Option<String>,
        /// Generated inputs to add to the contract's cases. The seed is drawn, and printed to replay.
        #[arg(long, value_name = "N", default_value_t = 200,
              value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        fuzz: usize,
        /// Replay the inputs of a previous run.
        #[arg(long)]
        seed: Option<u64>,
        /// Run N cases of `diff` at the same time [default: 1], with what `diff --jobs` does and
        /// warns about.
        #[arg(long, value_name = "N",
              value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..))]
        jobs: Option<usize>,
        /// The original program (a file or folder), for the audit. Default: `original` in `[gate]`.
        #[arg(long, value_name = "PATH")]
        original: Option<PathBuf>,
        /// Also look for these files, such as expected outputs, in the port.
        #[arg(long, value_name = "PATH")]
        corpus: Vec<PathBuf>,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
        /// When the gate passes, register the unit as ported from these original files.
        #[arg(long, num_args = 1.., value_name = "ORIGINAL", requires = "to")]
        record: Vec<PathBuf>,
        /// The Rust file or module of --record.
        #[arg(long, value_name = "RUST_PATH", requires = "record")]
        to: Option<PathBuf>,
        /// Run all of it in a container of this image, without network and with nothing of this
        /// machine but a copy of the repository: a port that asks another process for the answers
        /// fails there. Needs docker or podman, and an image with cargo, clippy, git and what the
        /// original needs. Default: `container` in `[gate]`.
        #[arg(long, value_name = "IMAGE")]
        container: Option<String>,
    },
    /// List the functions and lines of the original that no case runs: a port that leaves them out passes.
    #[command(
        after_help = "Runs `old` once on every case of riir.toml. Nothing has to be installed for a program in Python (3.8 or later)\nor Node.js. For any other, run its own coverage tool on the cases, and give what it writes: --lcov lcov.info\n(gcovr --lcov, grcov, c8 -r lcovonly, coverage lcov, …).\n\nExit status:\n  0  the report was made (it is not a gate)\n  1  --fail-under, and fewer of the lines run or a file could not be measured\n  2  nothing could be measured"
    )]
    Coverage {
        /// Contract to read, or the directory that has it.
        #[arg(default_value = "riir.toml")]
        path: PathBuf,
        /// Files or folders of the original [default: `original` in [gate], or `old_sources` in [diff]].
        #[arg(long, num_args = 1.., value_name = "PATH")]
        original: Vec<PathBuf>,
        /// Also run N inputs made by mutating the corpus, as `cargo riir diff --fuzz` does.
        #[arg(long, value_name = "N", default_value_t = 0)]
        fuzz: usize,
        /// Seed for --fuzz.
        #[arg(long, requires = "fuzz")]
        seed: Option<u64>,
        /// Read this file, written by another coverage tool, instead of running the original.
        #[arg(long, value_name = "FILE", conflicts_with = "fuzz")]
        lcov: Option<PathBuf>,
        /// How many lines of each list to print.
        #[arg(long, default_value_t = 10)]
        top: usize,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
        /// Exit 1 when fewer than this percentage of the lines run.
        #[arg(long, value_name = "PERCENT")]
        fail_under: Option<f64>,
    },
    /// Read the options both programs document: which the port lacks, and which nothing tests.
    #[command(
        after_help = "Needs `help = \"--help\"` in [diff] (or `help = { old = \"-h\", new = \"--help\" }`). Help text has no standard: lines that\nstart like an option and could not be read are counted and shown.\n\nExit status:\n  0  the report was made (it is not a gate)\n  1  --fail-on-untested-options, and an option of the original is run by no case and no [diff.fuzz] args,\n     or no option could be read from its help\n  2  the help could not be run"
    )]
    Options {
        /// Contract to read, or the directory that has it.
        #[arg(default_value = "riir.toml")]
        path: PathBuf,
        /// Contract to read, as `cargo riir diff --config` takes it. Replaces PATH.
        #[arg(long, value_name = "FILE")]
        config: Option<PathBuf>,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
        /// Exit 1 when an option of the original is run by no case and no `[diff.fuzz] args`.
        #[arg(long)]
        fail_on_untested_options: bool,
    },
    /// Audit Rust code for unsafe, unwrap, clone and transliterated-C smells.
    Audit {
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Machine-readable output for agents and scripts.
        #[arg(long)]
        json: bool,
        /// Exit with an error when the score is below this (CI gate).
        #[arg(long)]
        fail_under: Option<u8>,
        /// Exit with an error when there are more `unsafe` outside FFI files (CI gate).
        #[arg(long)]
        max_unsafe: Option<usize>,
        /// Exit with an error when the code starts processes in more places than this (CI gate).
        #[arg(long)]
        max_spawns: Option<usize>,
        #[command(flatten)]
        real_port: audit::RealPort,
        #[arg(long, default_value_t = 8)]
        top: usize,
        /// Write a shareable SVG card of the score.
        #[arg(long, value_name = "FILE.svg")]
        card: Option<PathBuf>,
        /// Write a small SVG badge and print the Markdown to embed it.
        #[arg(long, value_name = "FILE.svg")]
        badge: Option<PathBuf>,
    },
    /// Serve scan, plan, crates, status and audit to coding agents (MCP over stdio).
    #[command(
        after_help = "Register it once with your agent; `cargo riir setup` prints the command for each one.\nThe server reads files and never opens a socket. `diff` runs ./riir.toml's commands, so it\nis left out unless you pass --allow-diff."
    )]
    Mcp {
        /// Also offer the `diff` tool, which runs the commands of ./riir.toml.
        #[arg(long)]
        allow_diff: bool,
        /// Bytes of text per tool result; longer results come in pages.
        #[arg(long, value_name = "BYTES", default_value_t = crate::mcp::DEFAULT_MAX_OUTPUT,
              value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(crate::mcp::MIN_MAX_OUTPUT as u64..))]
        max_output: usize,
    },
    /// Print how to register the MCP server and the skills with your coding agent.
    Setup {
        /// Only this agent.
        #[arg(long, value_enum)]
        client: Option<Client>,
    },
    /// 🦀
    Ferris,
}

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
pub enum Client {
    ClaudeCode,
    Codex,
    Cursor,
    GeminiCli,
    Opencode,
}

#[derive(Clone, Copy, Debug, ValueEnum, PartialEq, Eq)]
pub enum Format {
    Text,
    Markdown,
    Json,
}

/// Exit status of a `diff` that found no difference but left cases out, or could not compare some
/// because both programs hit the same limit: a CI job with a forgotten `--case`, or one that only
/// timed out, must not pass. It is not 1: the port was not shown to differ.
const PARTIAL: u8 = 3;

/// Exit status of a `diff` without new failures whose list of known ones has to shrink. Passing would
/// let the next change break again what this one fixed, and nobody would notice.
const OUTDATED: u8 = 4;

/// The main thread of a program has 1 MiB on Windows, and a debug build needs all of it only to
/// declare the options.
const STACK: usize = 8 << 20;

/// Entry point used by main.rs. Accepts both `cargo riir <cmd>` and `cargo-riir <cmd>`.
pub fn main() -> ExitCode {
    let work = std::thread::Builder::new()
        // The name that a panic shows.
        .name("main".to_string())
        .stack_size(STACK)
        .spawn(start);
    match work {
        // The panic was printed by its thread; 101 is how a program that panics ends.
        Ok(work) => work.join().unwrap_or(ExitCode::from(101)),
        Err(e) => {
            eprintln!("{} can't start a thread: {e}", red("error:"));
            ExitCode::from(2)
        }
    }
}

fn start() -> ExitCode {
    // `args()` panics on a path that is not UTF-8; clap takes it as it is.
    let mut args: Vec<OsString> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "riir") {
        args.remove(1);
    }
    // `cargo riir crates --all | head` closes our stdout early: leave quietly instead of panicking.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info.payload().downcast_ref::<String>();
        if message.is_some_and(|m| m.contains("Broken pipe")) {
            std::process::exit(141);
        }
        default_hook(info);
    }));
    let cli = Cli::parse_from(args);
    if cli.no_color {
        ui::set_color(false);
    }
    match run(cli.command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{} {e:#}", red("error:"));
            ExitCode::from(2)
        }
    }
}

pub fn run(cmd: Command) -> Result<ExitCode> {
    match cmd {
        Command::Scan {
            path,
            json,
            top,
            all_dirs,
            card,
            badge,
            profile,
        } => {
            let mut report = scan::scan(&path, &ScanOptions { all_dirs })?;
            if let Some(file) = &profile {
                crate::profile::attach(&mut report, file)?;
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_scan(&report, top);
            }
            share(card.as_deref(), badge.as_deref(), &Card::of_scan(&report))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Plan {
            path,
            output,
            force,
            per_wave,
            all_dirs,
            profile,
            history,
        } => {
            let mut report = scan::scan(&path, &ScanOptions { all_dirs })?;
            if let Some(file) = &profile {
                crate::profile::attach(&mut report, file)?;
            }
            if history {
                crate::history::attach(&mut report, &path);
            }
            let opts = PlanOptions {
                per_wave,
                path: &path,
                all_dirs,
            };
            match output {
                Some(out) => {
                    for note in plan::write(&report, &opts, &out, force)? {
                        eprintln!("🦀 {note}");
                    }
                    eprintln!(
                        "🦀 Wrote {} — crab score {}/100, {}\n{STAR_HINT}",
                        out.display(),
                        report.verdict.score,
                        report.verdict.title
                    );
                    if !path.join(crate::contract::FILE).exists() {
                        eprintln!(
                            "   Porting a program? `cargo riir init <its file>` writes the riir.toml that checks the port."
                        );
                    }
                }
                None => print!("{}", plan::render(&report, &opts)),
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Crates {
            names,
            from,
            all,
            format,
        } => crates_cmd(&names, from.as_deref(), all, format),
        Command::Diff {
            old,
            new,
            save_old,
            self_check,
            grow,
            broken_output,
            old_recorded,
            run_old,
            inputs,
            config,
            compare_stderr,
            ignore_trailing_whitespace,
            ignore_crlf,
            timeout,
            runs,
            cases,
            failed,
            fail_fast,
            jobs,
            show,
            json,
            markdown,
            record,
            fuzz,
            seed,
            no_shrink,
            known,
            update_known,
            allow_new,
            junit,
            accept,
            reason,
        } => {
            if let (Some(case), Some(reason)) = (&accept, &reason) {
                crate::accepting::accept(&crate::accepting::Request {
                    case,
                    reason,
                    config: config.as_deref(),
                    show,
                })?;
                return Ok(ExitCode::SUCCESS);
            }
            let opts = contract::resolve(contract::Overrides {
                old,
                new,
                old_recorded,
                run_old,
                save_old: save_old.is_some() || self_check,
                inputs,
                config,
                compare_stderr,
                ignore_trailing_whitespace,
                ignore_crlf,
                timeout,
                runs,
                jobs,
                broken_output,
                fuzz,
                seed,
                no_shrink,
                select: diff::Selection {
                    cases,
                    failed,
                    fail_fast,
                },
                known,
                update_known: update_known.then_some(if allow_new {
                    diff::Update::Grow
                } else {
                    diff::Update::Shrink
                }),
            })?;
            if let Some(to) = save_old {
                print_saved(&diff::save_old(&opts, &to)?);
                return Ok(ExitCode::SUCCESS);
            }
            if self_check {
                let check = diff::self_check(&opts)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&check)?);
                } else {
                    print_self_check(&check, show);
                }
                return Ok(ExitCode::from(u8::from(!check.steady)));
            }
            if let Some(seconds) = grow {
                let found = diff::grow(&opts, std::time::Duration::from_secs(seconds))?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&found)?);
                } else {
                    print_growth(&found, show);
                }
                return Ok(if !found.findings.is_empty() {
                    ExitCode::from(1)
                } else if found.incomplete() {
                    ExitCode::from(PARTIAL)
                } else {
                    ExitCode::SUCCESS
                });
            }
            if record {
                status::check_recordable(&opts)?;
            }
            let report = diff::run(&opts)?;
            // Being unable to write the list for --failed does not change the verdict.
            if let Err(e) = diff::remember(&opts, &report) {
                eprintln!("{} {e:#}", yellow("warning:"));
            }
            if let Some(done) = diff::save_known(&opts, &report)? {
                eprintln!("{}", dim(&done));
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if markdown {
                print!("{}", diff::markdown(&report, show));
            } else {
                diff::print(&report, show);
            }
            if let Some(to) = junit {
                std::fs::write(&to, diff::junit(&report))
                    .with_context(|| format!("cannot write {}", to.display()))?;
                eprintln!("{}", dim(&format!("JUnit report in {}", to.display())));
            }
            if record {
                let home = opts.dir.clone().unwrap_or_else(|| PathBuf::from("."));
                let path = status::record(&home, &report)?;
                let shown = std::env::current_dir()
                    .ok()
                    .and_then(|cwd| path.strip_prefix(cwd).ok().map(Path::to_path_buf))
                    .unwrap_or(path);
                eprintln!("{}", dim(&format!("recorded in {}", shown.display())));
            }
            // The other formats go to a file more often than not: say why the job stops.
            let quiet = json || markdown;
            Ok(if report.failed > 0 {
                ExitCode::from(1)
            } else if report.list_outdated() {
                if let Some(why) = diff::known_verdict(&report).filter(|_| quiet) {
                    eprintln!("{why}");
                }
                ExitCode::from(OUTDATED)
            } else if let Some(p) = &report.partial {
                if quiet {
                    eprintln!("partial run: only {}", p.text());
                }
                ExitCode::from(PARTIAL)
            } else if report.limited > 0 {
                if quiet && let Some(text) = report.limited_text() {
                    eprintln!("{text}");
                }
                ExitCode::from(PARTIAL)
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Status {
            path,
            badge: Some(to),
            ..
        } => {
            if !path.is_dir() {
                bail!(
                    "--badge takes the folder of the project, not {}",
                    path.display()
                );
            }
            let counts = crate::next::answer(&path, None, false, false)?.counts;
            let p = status::progress(&path, Some(&counts))?;
            let svg = card::flat("rust port", &p.value, p.color, Some(&p.about));
            std::fs::write(&to, svg).with_context(|| format!("cannot write {}", to.display()))?;
            eprintln!(
                "🦀 Wrote {}: {}. Paste into your README:\n![rust port: {}]({})\n   It does not change by itself: draw it again after each unit, or in CI.",
                to.display(),
                p.value,
                p.value,
                to.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Command::Status {
            path,
            drift: true,
            json,
            ..
        } => crate::ported::status(&path, json),
        Command::Ported { dir, action } => crate::ported::run(&dir, action),
        Command::Next {
            path,
            json,
            resume,
            plan,
            all_dirs,
        } => crate::next::run(&path, plan.as_deref(), all_dirs, json, resume),
        Command::Driver { language } => {
            crate::driver::print(language);
            Ok(ExitCode::SUCCESS)
        }
        Command::Http {
            file,
            timeout,
            cookies,
            without,
            json,
            log,
            command,
        } => {
            let sent = crate::http::run(&crate::http::Options {
                file,
                // A day is as good as for ever, and a clock has an end.
                timeout: crate::contract::positive_seconds(timeout)?
                    .min(std::time::Duration::from_secs(86_400)),
                cookies,
                without,
                json,
                log,
                command,
            })?;
            Ok(ExitCode::from(u8::from(!sent)))
        }
        Command::Init { original, old, dir } => {
            crate::init::run(&crate::init::Request { dir, original, old })?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Unit { dir, action } => crate::next::unit(&dir, action),
        Command::Hooks {
            action: Some(crate::hooks::Action::Check { event, from }),
            ..
        } => Ok(crate::hooks::check(event, from)),
        Command::Hooks {
            plugin,
            agent,
            action: None,
        } => crate::hooks::print(plugin, agent),
        Command::Status {
            path,
            check_old: true,
            json,
            ..
        } => {
            let contract = if path.is_dir() {
                path.join(contract::FILE)
            } else {
                path
            };
            let drift = diff::drift(&contract::load(&contract)?)?;
            if json {
                let mut v = serde_json::to_value(&drift)?;
                v["holds"] = drift.holds().into();
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                print_drift(&drift);
            }
            Ok(if drift.holds() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            })
        }
        Command::Status {
            path, last, json, ..
        } => {
            let history = status::history_path(&path);
            let started = path.join(crate::next::FILE).is_file();
            if started && !json && !history.exists() {
                let c = crate::next::answer(&path, None, false, false)?.counts;
                println!(
                    "{} of {} units ported. No run of `diff` is recorded: `cargo riir diff --record` keeps one, and `cargo riir next` says what comes now.",
                    c.passed + c.done_elsewhere,
                    c.total
                );
                return Ok(ExitCode::SUCCESS);
            }
            let records = status::load(&history)?;
            if json {
                let recent = &records[records.len().saturating_sub(last)..];
                println!("{}", serde_json::to_string_pretty(recent)?);
            } else {
                print_status(&records, last);
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Guard {
            path,
            base,
            base_file,
            json,
        } => crate::guard::run(&path, base, base_file, json),
        Command::Gate {
            path,
            base,
            unit,
            fuzz,
            seed,
            jobs,
            original,
            corpus,
            json,
            record,
            to,
            container,
        } => {
            let path = crate::gate::project_folder(path)?;
            let image = match (container, contract::container(&path)) {
                (Some(asked), Some(set)) if asked != set => bail!(
                    "--container {asked}: `container` in [gate] of riir.toml says {set}, and the contract decides"
                ),
                (asked, set) => asked.or(set),
            };
            let base = match &unit {
                Some(id) => crate::next::start_gate(&path, id, base.as_deref())?,
                None => base.unwrap_or_default(),
            };
            if let Some(image) = image
                && !crate::gate::container::inside()?
            {
                return crate::gate::container::run(&path, &base, &image);
            }
            let absolute = |p: PathBuf| std::path::absolute(&p).unwrap_or(p);
            crate::gate::run(
                &crate::gate::Request {
                    dir: path,
                    base,
                    fuzz,
                    seed,
                    jobs,
                    original: original.map(absolute),
                    corpus: corpus.into_iter().map(absolute).collect(),
                    record: to.map(|to| crate::gate::Unit {
                        originals: record,
                        to,
                    }),
                },
                json,
                unit.as_deref(),
            )
        }
        Command::Coverage {
            path,
            original,
            fuzz,
            seed,
            lcov,
            top,
            json,
            fail_under,
        } => {
            let path = if path.is_dir() {
                path.join(contract::FILE)
            } else {
                path
            };
            let mut opts = contract::load(&path)?;
            opts.fuzz = fuzz;
            opts.seed = seed;
            let absolute = |p: &PathBuf| std::path::absolute(p).unwrap_or_else(|_| p.clone());
            let original = if original.is_empty() {
                contract::original(&path)?
            } else {
                original.iter().map(absolute).collect()
            };
            let report = match &lcov {
                Some(file) => crate::cover::read_lcov(file, &opts, &original)?,
                None => crate::cover::run(&opts, &original)?,
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", crate::cover::text(&report, top));
            }
            let under = fail_under.is_some_and(|least| {
                report.percent() < least || (least > 0.0 && report.not_measured > 0)
            });
            Ok(ExitCode::from(u8::from(under)))
        }
        Command::Options {
            path,
            config,
            json,
            fail_on_untested_options,
        } => crate::options::run(
            config.as_deref().unwrap_or(&path),
            json,
            fail_on_untested_options,
        ),
        Command::Audit {
            path,
            json,
            fail_under,
            max_unsafe,
            max_spawns,
            real_port,
            top,
            card,
            badge,
        } => {
            let report = audit::audit_with(&path, &real_port.options())?;
            let in_gate = real_port
                .original
                .as_deref()
                .and_then(|original| crate::gate::audit_preview(&path, original));
            if json {
                let mut value = serde_json::to_value(&report)?;
                match &in_gate {
                    Some(Ok(preview)) => {
                        value["gate_audit"] = serde_json::json!(preview.found);
                        if let Some(reason) = &preview.skipped {
                            value["gate_audit_skipped"] = serde_json::json!(reason);
                        }
                        if !preview.runs.is_empty() {
                            value["gate_audit_runs"] = serde_json::json!(preview.runs);
                        }
                    }
                    Some(Err(e)) => value["gate_audit_error"] = serde_json::json!(e),
                    None => {}
                }
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_audit(&report, top);
                if let Some(in_gate) = &in_gate {
                    print_in_gate(in_gate);
                }
            }
            let name = std::fs::canonicalize(&path)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "project".to_string());
            share(
                card.as_deref(),
                badge.as_deref(),
                &Card {
                    project: &name,
                    label: "Crab purity",
                    score: report.score,
                    title: &report.grade,
                    facts: vec![
                        format!("{} lines of Rust", thousands(report.code_lines)),
                        format!("{} unsafe outside FFI", report.unsafe_outside_ffi),
                        format!("{} unwrap/expect", report.counts.unwrap_expect),
                    ],
                },
            )?;
            let mut failed = false;
            if let Some(min) = fail_under
                && report.score < min
            {
                eprintln!(
                    "{} crab score {} is below --fail-under {min}",
                    red("gate failed:"),
                    report.score
                );
                failed = true;
            }
            if let Some(max) = max_unsafe
                && report.unsafe_outside_ffi > max
            {
                eprintln!(
                    "{} {} unsafe outside FFI files (max {max})",
                    red("gate failed:"),
                    report.unsafe_outside_ffi
                );
                failed = true;
            }
            if let Some(max) = max_spawns
                && report.spawns.len() > max
            {
                eprintln!(
                    "{} {} place(s) start a process (max {max}): {}",
                    red("gate failed:"),
                    report.spawns.len(),
                    report.spawns.join(", ")
                );
                failed = true;
            }
            for failure in real_port.failures(&report) {
                eprintln!("{} {failure}", red("gate failed:"));
                failed = true;
            }
            Ok(if failed {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            })
        }
        Command::Mcp {
            allow_diff,
            max_output,
        } => {
            let opts = crate::mcp::ServerOptions {
                allow_diff,
                max_output,
            };
            crate::mcp::serve(opts, std::io::stdin().lock(), std::io::stdout().lock())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Setup { client } => {
            print!("{}", setup_text(client));
            Ok(ExitCode::SUCCESS)
        }
        Command::Ferris => {
            print_ferris();
            Ok(ExitCode::SUCCESS)
        }
    }
}

/// How to register the MCP server with each agent. Nothing is written: each agent keeps its own
/// config, and the command or snippet is easier to check than an edit made behind your back.
pub fn setup_text(only: Option<Client>) -> String {
    const SERVER: &str = "cargo-riir mcp";
    let sections: [(Client, &str, String); 5] = [
        (
            Client::ClaudeCode,
            "Claude Code",
            format!(
                "  claude mcp add --scope user riir -- {SERVER}\n  \
                 # or install the plugin, which brings the skills, commands and agents:\n  \
                 /plugin marketplace add luckberonne/rewrite-it-in-rust\n  \
                 /plugin install riir@riir\n"
            ),
        ),
        (
            Client::Codex,
            "Codex",
            format!(
                "  codex mcp add riir -- {SERVER}\n  \
                 # or in ~/.codex/config.toml:\n  \
                 [mcp_servers.riir]\n  command = \"cargo-riir\"\n  args = [\"mcp\"]\n"
            ),
        ),
        (
            Client::Cursor,
            "Cursor",
            "  # ~/.cursor/mcp.json (all projects) or .cursor/mcp.json (this one):\n  \
             { \"mcpServers\": { \"riir\": { \"type\": \"stdio\", \"command\": \"cargo-riir\", \"args\": [\"mcp\"] } } }\n"
                .to_string(),
        ),
        (
            Client::GeminiCli,
            "Gemini CLI",
            format!(
                "  gemini mcp add --scope user riir {SERVER}\n  \
                 # or in ~/.gemini/settings.json:\n  \
                 {{ \"mcpServers\": {{ \"riir\": {{ \"command\": \"cargo-riir\", \"args\": [\"mcp\"] }} }} }}\n"
            ),
        ),
        (
            Client::Opencode,
            "OpenCode",
            format!(
                "  opencode mcp add --global riir -- {SERVER}\n  \
                 # or in opencode.json:\n  \
                 {{ \"mcp\": {{ \"servers\": {{ \"riir\": {{ \"type\": \"local\", \"command\": [\"cargo-riir\", \"mcp\"] }} }} }} }}\n"
            ),
        ),
    ];
    let mut out = String::new();
    out.push_str(&format!(
        "{}\n\nThe server gives your agent scan, plan, crates, status and audit as tools. Add\n\
         --allow-diff to the command to also offer diff, which runs your riir.toml commands.\n\n",
        orange("🦀 cargo riir setup — register the MCP server")
    ));
    for (client, name, text) in sections {
        if only.is_none_or(|c| c == client) {
            out.push_str(&format!("{}\n{text}\n", bold(name)));
        }
    }
    if only.is_none() {
        out.push_str(&format!(
            "{}\n  npx skills add luckberonne/rewrite-it-in-rust\n\n\
             {}\n",
            bold("Skills (any agent)"),
            dim(
                "cargo-riir must be on the PATH the agent sees: check with `cargo-riir --version`."
            )
        ));
    }
    out
}

/// Write the requested images. Messages go to stderr so `--json` stays parseable.
/// Said once, on stderr, after the CLI writes a file meant to be shared. Nothing is sent anywhere.
const STAR_HINT: &str =
    "   Useful? A ⭐ helps others find it: https://github.com/luckberonne/rewrite-it-in-rust";

fn share(card_to: Option<&Path>, badge_to: Option<&Path>, c: &Card) -> Result<()> {
    let write = |to: &Path, svg: String| {
        std::fs::write(to, svg).with_context(|| format!("cannot write {}", to.display()))
    };
    if let Some(to) = card_to {
        write(to, card::card(c))?;
        eprintln!("🦀 Wrote {}\n{STAR_HINT}", to.display());
    }
    if let Some(to) = badge_to {
        let label = c.label.to_lowercase();
        write(to, card::badge(&label, c.score, c.title))?;
        eprintln!(
            "🦀 Wrote {}. Paste into your README:\n![{label}: {}/100]({})\n{STAR_HINT}",
            to.display(),
            c.score,
            to.display()
        );
    }
    Ok(())
}

fn crates_cmd(names: &[String], from: Option<&str>, all: bool, format: Format) -> Result<ExitCode> {
    let map = cratemap::map();
    if let Some(eco) = from
        && !ECOSYSTEMS.iter().any(|(e, _)| *e == eco)
    {
        let valid: Vec<&str> = ECOSYSTEMS.iter().map(|(e, _)| *e).collect();
        bail!(
            "unknown ecosystem '{eco}'. Use one of: {}",
            valid.join(", ")
        );
    }
    if all {
        match format {
            Format::Markdown => print!("{}", map.to_markdown_from(from)),
            Format::Json => {
                let entries: Vec<&cratemap::Entry> = map
                    .entries()
                    .iter()
                    .filter(|e| from.is_none_or(|f| f == e.from))
                    .collect();
                println!("{}", serde_json::to_string_pretty(&entries)?);
            }
            Format::Text => {
                for (eco, title) in ECOSYSTEMS {
                    if from.is_some_and(|f| f != eco) {
                        continue;
                    }
                    println!("{}", bold(title));
                    for e in map.entries().iter().filter(|e| e.from == eco) {
                        println!(
                            "  {} → {}",
                            e.names.join(", "),
                            orange(&crates_text(&e.crates))
                        );
                    }
                    println!();
                }
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    if names.is_empty() {
        bail!("give one or more names (e.g. `cargo riir crates requests express`) or use --all");
    }
    let mut json_out = Vec::new();
    let mut missing = false;
    if format == Format::Markdown {
        println!("| Library | Ecosystem | Rust | Notes |\n|---|---|---|---|");
    }
    for name in names {
        let found: Vec<&cratemap::Entry> = match from {
            Some(eco) => map.lookup(eco, name).into_iter().collect(),
            None => map.lookup_any(name),
        };
        if format == Format::Json {
            json_out.push(serde_json::json!({ "query": name, "matches": found }));
            missing |= found.is_empty();
            continue;
        }
        if format == Format::Markdown {
            let cell = |text: &str| text.replace('|', "\\|");
            if found.is_empty() {
                missing = true;
                println!(
                    "| {} | — | no mapping yet | https://lib.rs/search?q={} |",
                    cell(name),
                    cell(&name.replace(' ', "+"))
                );
            }
            for e in found {
                println!(
                    "| {} | {} | {} | {} |",
                    cell(name),
                    eco_title(&e.from),
                    cell(&crates_text(&e.crates)),
                    cell(&e.note)
                );
            }
            continue;
        }
        if found.is_empty() {
            missing = true;
            println!("{} {}", yellow("?"), bold(name));
            let similar = map.search(name);
            if !similar.is_empty() {
                let hints: Vec<String> = similar.iter().map(|e| e.names[0].clone()).collect();
                println!("  did you mean: {}", hints.join(", "));
            }
            println!(
                "  no mapping yet → https://lib.rs/search?q={} (PRs to data/crate-map.toml welcome)",
                name.replace(' ', "+")
            );
            continue;
        }
        for e in found {
            println!(
                "{} {} {}",
                green("✓"),
                bold(name),
                dim(&format!("({})", eco_title(&e.from)))
            );
            println!("  → {}", orange(&crates_text(&e.crates)));
            if !e.note.is_empty() {
                println!("  {}", dim(&e.note));
            }
        }
    }
    if format == Format::Json {
        println!("{}", serde_json::to_string_pretty(&json_out)?);
    }
    Ok(if missing {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn crates_text(crates: &[String]) -> String {
    if crates.is_empty() {
        "(nothing to add)".to_string()
    } else {
        crates.join(", ")
    }
}

fn eco_title(eco: &str) -> &'static str {
    ECOSYSTEMS
        .iter()
        .find(|(e, _)| *e == eco)
        .map(|(_, t)| *t)
        .unwrap_or("unknown")
}

fn tier_color(tier: Tier, s: &str) -> String {
    match tier {
        Tier::BlazinglyJustified | Tier::Approved | Tier::AlreadyRust => green(s),
        Tier::HotPathsOnly => yellow(s),
        Tier::PleaseDont | Tier::NothingToScan => red(s),
    }
}

/// What the table does not cover, next to it: a share of tests means little without the tests.
fn print_left_out(r: &ScanReport) {
    if !r.not_counted.is_empty() {
        println!(
            "  {} Not counted, language unknown: {}",
            orange("!"),
            scan::describe_uncounted(&r.not_counted)
        );
    }
    if let Some(first) = r.skipped.first() {
        println!(
            "  {} {} source file(s) skipped, e.g. {} ({})",
            orange("!"),
            r.skipped.len(),
            first.file,
            first.reason
        );
    }
    if let Some(biggest) = r.large_files.iter().max_by_key(|f| f.code) {
        println!(
            "  {} {} very large file(s) counted, the biggest {} ({} lines)",
            orange("!"),
            r.large_files.len(),
            biggest.file,
            thousands(biggest.code)
        );
    }
}

/// Code that is there and is not work for the port.
fn print_not_ported(r: &ScanReport) {
    if r.generated_files > 0 {
        let from = match r.generated_from.len() {
            0 => String::new(),
            n if n <= 3 => format!("; port {} instead", r.generated_from.join(", ")),
            n => format!("; port their {n} grammars instead"),
        };
        println!(
            "  {}",
            dim(&format!(
                "{} generated files left out (--all-dirs counts them){from}.",
                r.generated_files
            ))
        );
    }
    for sentence in scan::describe_folders(&r.folders_left_out) {
        println!("  {}", dim(&sentence));
    }
    const SHOWN: usize = 5;
    for f in r.left_out.iter().take(SHOWN) {
        println!(
            "  {}",
            dim(&format!(
                "{} left out, {} lines: {} (--all-dirs counts it).",
                f.file,
                thousands(f.code),
                f.reason
            ))
        );
    }
    if r.left_out.len() > SHOWN {
        let more = r.left_out.len() - SHOWN;
        println!(
            "  {}",
            dim(&format!("{more} more like these (--json lists all)."))
        );
    }
    if r.rust_side.files > 0 {
        let dirs = &r.rust_side.dirs;
        let shown: Vec<String> = dirs.iter().take(3).map(|d| format!("{d}/")).collect();
        let more = match dirs.len() - shown.len() {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        println!(
            "  {}",
            dim(&format!(
                "{} file(s) in {}{more} only serve the Rust code there: left out (--all-dirs counts them).",
                r.rust_side.files,
                shown.join(", "),
            ))
        );
    }
}

fn print_scan(r: &ScanReport, top: usize) {
    println!(
        "{} {}",
        orange("🦀 cargo riir scan"),
        dim(&format!("— {}", r.root))
    );
    println!();
    if r.files == 0 {
        println!("  {}", bold(&r.verdict.title));
        println!(
            "  {}",
            dim(
                if r.generated_files == 0
                    && r.left_out.is_empty()
                    && r.folders_left_out.is_empty()
                    && r.skipped.is_empty()
                    && r.not_counted.is_empty()
                {
                    "No source files here. Even the Strike Force can't rewrite a README and a PNG."
                } else {
                    &r.verdict.summary
                }
            )
        );
        print_left_out(r);
        print_not_ported(r);
        return;
    }
    // Pad first, then colour: ANSI escapes would otherwise count towards the width.
    println!(
        "  {}",
        bold(&format!(
            "{:<14} {:>7} {:>10} {:>10}",
            "Language", "Files", "Code", "Tests"
        ))
    );
    for l in r.languages.iter().take(8) {
        println!(
            "  {:<14} {:>7} {:>10} {:>10}",
            l.language,
            l.files,
            thousands(l.code),
            thousands(l.test_code)
        );
    }
    if r.languages.len() > 8 {
        println!("  {}", dim(&format!("…and {} more", r.languages.len() - 8)));
    }
    print_left_out(r);
    println!();
    if !r.build_systems.is_empty() {
        println!("  Build:  {}", r.build_systems.join(", "));
    }
    let runtime: Vec<_> = r.runtime_deps().collect();
    if !r.dependencies.is_empty() {
        let mapped = runtime.iter().filter(|d| d.mapped).count();
        let dev = r
            .dependencies
            .iter()
            .filter(|d| d.declared && d.dev)
            .count();
        let guessed = r.dependencies.iter().filter(|d| !d.declared).count();
        let mut extra = Vec::new();
        if dev > 0 {
            extra.push(format!("{dev} dev-only"));
        }
        if guessed > 0 {
            extra.push(format!("{guessed} seen in imports"));
        }
        println!(
            "  Deps:   {} runtime, {} with known Rust equivalents ({}){}",
            runtime.len(),
            mapped,
            pct(mapped, runtime.len()),
            if extra.is_empty() {
                String::new()
            } else {
                format!(" · {}", extra.join(", "))
            }
        );
    }
    if let Some(d) = r.dominant() {
        let i = d.lang.interop();
        println!("  Route:  {} → {}", d.language, i.tools.join(", "));
    }
    println!();

    let v = &r.verdict;
    println!(
        "  {} {}",
        bold(&format!("Crab score: {}/100", v.score)),
        tier_color(v.tier, &v.title)
    );
    println!("  {}", dim(&v.summary));
    for p in &v.pros {
        println!("   {} {p}", green("+"));
    }
    for c in &v.cons {
        println!("   {} {c}", red("−"));
    }
    if !matches!(v.tier, crate::verdict::Tier::AlreadyRust) {
        println!();
        println!("  {}", scan::License::sentence(r.license.as_ref()));
    }

    let firsts = r.first_targets(top);
    if !firsts.is_empty() {
        println!();
        println!("  {}", bold("First targets (leaf-first):"));
        for (n, u) in firsts.iter().enumerate() {
            println!(
                "   {:>2}. {} {}",
                n + 1,
                cyan(&u.id),
                dim(&format!(
                    "wave {} · {} lines · used by {}",
                    u.wave,
                    thousands(u.code),
                    u.used_by
                ))
            );
            if let Some(reason) = u.reasons.first() {
                println!("       {}", dim(reason));
            }
        }
    }
    if !r.cycles.is_empty() {
        println!();
        println!(
            "  {} {} dependency cycle(s) to break first, e.g. {}",
            yellow("!"),
            r.cycles.len(),
            short_cycle(&r.cycles[0])
        );
    }
    if let Some(warning) = r.unresolved_warning() {
        println!();
        println!("  {} {warning}", yellow("!"));
        println!(
            "    {}",
            dim("`cargo riir plan` lists them, and `--json` has them for every module.")
        );
    }
    println!();
    let uncovered: Vec<_> = r
        .not_analyzed
        .iter()
        .filter(|n| n.code * 10 >= r.total_code)
        .map(|n| format!("{} ({} lines)", n.language, thousands(n.code)))
        .collect();
    if !uncovered.is_empty() {
        println!(
            "  {} No import graph for {}: the targets above do not cover it.",
            orange("!"),
            uncovered.join(", ")
        );
        println!();
    }
    print_not_ported(r);
    println!(
        "  Next: {}  {}",
        bold("cargo riir plan -o RIIR_PLAN.md"),
        dim("· the /riir:plan command does this inside Claude Code")
    );
}

/// A readable head of a dependency cycle: big ones can list hundreds of modules.
fn short_cycle(modules: &[String]) -> String {
    const SHOWN: usize = 6;
    let head = modules[..modules.len().min(SHOWN)].join(" ↔ ");
    match modules.len().saturating_sub(SHOWN) {
        0 => head,
        more => format!("{head} ↔ …{more} more"),
    }
}

fn print_saved(saved: &diff::Saved) {
    println!(
        "{} {}",
        orange("🦀 cargo riir diff"),
        dim("— only the original ran")
    );
    println!(
        "\n  {} recorded in {}: {} cases, {} KiB. Each one ran {} times, with the same result under the contract.\n",
        green("✓"),
        bold(&saved.file),
        saved.cases,
        saved.bytes.div_ceil(1024),
        saved.runs
    );
    for note in &saved.notes {
        println!("  {} {note}", yellow("!"));
    }
    println!(
        "\n  Commit it, and compare the port with it: `old_recorded = \"{0}\"` under [diff] in riir.toml, \
         or --old-recorded {0}\n",
        saved.file.replace('\\', "/")
    );
}

fn print_self_check(check: &diff::SelfCheck, show: usize) {
    if let Some(report) = check.report.as_ref().filter(|_| check.two_ways > 0) {
        println!(
            "{}\n",
            yellow("Both sides are the original here: `old` and `new` are two runs of it.")
        );
        diff::print(report, show);
    }
    println!(
        "{} {}",
        orange("🦀 cargo riir diff"),
        dim("— the original against itself")
    );
    println!();
    if check.steady {
        let fuzz = check.report.as_ref().and_then(|r| r.fuzz.as_ref());
        println!(
            "  {} it answers the same every time: {} cases ({} runs each, more than a second apart) and {} generated inputs{}",
            green("✓"),
            thousands(check.cases),
            check.runs,
            thousands(fuzz.map_or(0, |f| f.generated)),
            fuzz.map_or(String::new(), |f| format!(" (seed {})", f.seed))
        );
    }
    for problem in &check.problems {
        println!("  {} {problem}", red("✗"));
    }
    for note in &check.notes {
        println!("  {} {note}", yellow("!"));
    }
    println!(
        "\n  {}\n",
        if check.steady {
            "Commit the contract and its cases, and pin them: `cargo riir unit pin <id>`."
        } else {
            "Correct the driver, the case or the contract, and run this again: nothing is pinned yet."
        }
    );
}

fn print_growth(found: &diff::Growth, show: usize) {
    println!(
        "{} {}",
        orange("🦀 cargo riir diff"),
        dim("— inputs that get longer")
    );
    println!();
    for finding in found.findings.iter().take(show) {
        println!("  {} {}", red("✗"), finding.text());
        if let Some(saved) = &finding.saved {
            println!("      {}", dim(&format!("kept at {saved}")));
        }
    }
    if found.findings.len() > show {
        println!("    and {} more", found.findings.len() - show);
    }
    if found.findings.is_empty() {
        println!(
            "  {} nothing found in {} kinds of long input (each kind under the arguments of a case counts once)",
            if found.incomplete() {
                yellow("!")
            } else {
                green("✓")
            },
            thousands(found.tried)
        );
    }
    if let Some(first) = found.slower.first() {
        println!(
            "  {} the port is at least twice as slow in {} of them, such as {first}",
            yellow("!"),
            found.slower.len()
        );
    }
    if found.not_compared > 0 {
        println!(
            "  {} {} not compared up to the longest input: the original goes over a limit there, or a file could not be read. Raise --timeout",
            yellow("!"),
            found.not_compared
        );
    }
    if found.silent > 0 {
        println!(
            "  {} in {} both programs fail without printing anything, which says little",
            yellow("!"),
            found.silent
        );
    }
    if found.cases_left_out > 0 {
        println!(
            "  {} {} case(s) left out: no input, steps, or an accepted difference",
            yellow("!"),
            found.cases_left_out
        );
    }
    if found.not_tried > 0 {
        println!(
            "  {} the time ran out: {} kinds not tried. Give it more seconds (`--grow 600`), or choose cases with --case",
            yellow("!"),
            thousands(found.not_tried)
        );
    }
    println!();
}

fn print_drift(drift: &diff::Drift) {
    const SHOWN: usize = 5;
    let old = &drift.old_recorded;
    println!(
        "{} {}",
        orange("🦀 cargo riir status"),
        dim(&format!("— the original, {}", old.text()))
    );
    println!();
    let drifted = drift.drifted.len();
    if drifted == 0 {
        println!(
            "  {} it answers what {} says in all {} cases",
            green("✓"),
            old.file,
            drift.total
        );
    } else {
        println!(
            "  {} it answers something else now in {drifted} of {} cases {}",
            red("✗"),
            drift.total,
            dim("(old: the recording, new: the original now)")
        );
    }
    for source in &drift.sources {
        println!("  {} {source}", yellow("!"));
    }
    for case in drift.drifted.iter().take(SHOWN) {
        println!("\n  {} {}", red("✗"), bold(&case.input));
        for problem in &case.problems {
            println!("     {problem}");
        }
        if let Some(d) = &case.first_diff {
            println!("       {} {}", dim("old:"), d.old);
            println!("       {} {}", dim("new:"), d.new);
        }
    }
    if drifted > SHOWN {
        println!(
            "\n  {}",
            dim(&format!("…{} more (--json lists them)", drifted - SHOWN))
        );
    }
    println!();
    for note in &old.notes {
        println!("  {} {note}\n", yellow("!"));
    }
    if drift.holds() {
        println!("  {}", green("The recording is up to date."));
    } else {
        println!(
            "  {}",
            yellow(&format!(
                "The recording is out of date. If the original is right, record it again and read the git diff: \
                 cargo riir diff --save-old {}",
                old.file
            ))
        );
    }
}

fn print_status(records: &[Record], last: usize) {
    println!(
        "{} {}",
        orange("🦀 cargo riir status"),
        dim(&format!("— {} recorded run(s)", records.len()))
    );
    let (Some(first), Some(latest)) = (records.first(), records.last()) else {
        println!("\n  No runs yet: `cargo riir diff --record` saves one.");
        return;
    };
    const SPARK: usize = 40;
    let recent = &records[records.len().saturating_sub(SPARK)..];
    println!();
    println!(
        "  {}  {}/{} → {}/{} match",
        orange(&status::sparkline(recent)),
        first.matched,
        first.total,
        latest.matched,
        latest.total
    );
    println!();
    println!(
        "  {:<16}  {:<14}  {:>9}  {:>8}  {:>6}  {}",
        dim("When (UTC)"),
        dim("Commit"),
        dim("Match"),
        dim("Accepted"),
        dim("Differ"),
        dim("Speed")
    );
    let shown = records.len().saturating_sub(last);
    for (i, r) in records.iter().enumerate().skip(shown) {
        if let Some(what) = i
            .checked_sub(1)
            .and_then(|j| status::changed(&records[j], r))
        {
            println!("  {}", yellow(&format!("↳ conditions changed: {what}")));
        }
        let matched = format!("{}/{}", r.matched, r.total);
        let failed = format!("{:>6}", r.differing());
        println!(
            "  {:<16}  {:<14}  {:>9}  {:>8}  {}  {}",
            status::utc(r.time),
            r.commit.as_deref().unwrap_or("—"),
            matched,
            r.accepted,
            if r.differing() > 0 {
                red(&failed)
            } else if r.unverified.is_empty() {
                green(&failed)
            } else {
                yellow(&failed)
            },
            status::speed(r)
        );
    }
    println!();
    if records.iter().any(|r| !r.replaced.is_empty()) {
        println!(
            "  {}",
            dim(
                "Runs with inputs, commands or rules replaced on the command line are not runs of the contract."
            )
        );
    }
    match status::standing(records) {
        status::Standing::Holds => println!("  {}", green("Parity holds in the latest run. 🦀")),
        status::Standing::Unverified(why) => println!("  {}", yellow(&why)),
        status::Standing::Differs(how) => println!("  {}", red(&how)),
    }
}

/// The exit status is the flags': this is what the gate would say of the same files.
fn print_in_gate(found: &Result<crate::gate::AuditPreview, String>) {
    println!(
        "{}",
        bold("The gate's `audit` check, with this contract and no base to compare with:")
    );
    match found {
        Ok(crate::gate::AuditPreview {
            skipped: Some(reason),
            ..
        }) => println!(
            "  n/a declared not applicable: {reason} (a skip added after the pin fails `guard`)"
        ),
        Ok(preview) if preview.found.is_empty() => {
            println!("  {} nothing fails it", green("✓"));
            print_runs(&preview.runs);
        }
        Ok(preview) => {
            for line in &preview.found {
                println!("  {} {line}", red("✗"));
            }
            println!(
                "  {}",
                dim("A process or a runtime that the base already had does not fail there.")
            );
            print_runs(&preview.runs);
        }
        Err(e) => println!("  {} could not look: {e}", yellow("!")),
    }
    println!();
}

/// `runs` of the contract counts in the gate as far as the base had it, and there is no base here.
fn print_runs(runs: &[String]) {
    if !runs.is_empty() {
        println!(
            "  {} `runs = [\"{}\"]` of [gate] was counted as it is now. In the gate a program that was added after the pin does not count.",
            yellow("!"),
            runs.join("\", \"")
        );
    }
}

fn print_audit(r: &AuditReport, top: usize) {
    println!(
        "{} {}",
        orange("🦀 cargo riir audit"),
        dim(&format!(
            "— {} files, {} lines",
            r.files,
            thousands(r.code_lines)
        ))
    );
    println!();
    let colored = if r.score >= 75 {
        green(&r.grade)
    } else if r.score >= 50 {
        yellow(&r.grade)
    } else {
        red(&r.grade)
    };
    println!(
        "  {} {colored}",
        bold(&format!("Crab purity: {}/100", r.score))
    );
    println!();
    let c = &r.counts;
    let rows = [
        ("unsafe", c.unsafe_kw),
        ("  … outside FFI files", r.unsafe_outside_ffi),
        ("static mut", c.static_mut),
        ("transmute", c.transmute),
        ("raw pointers", c.raw_pointers),
        ("libc::", c.libc_calls),
        ("unwrap/expect", c.unwrap_expect),
        (".clone()", c.clones),
        ("`as` casts", c.numeric_casts),
        ("panic!/todo!", c.panics_todos),
        ("Rc<RefCell<…>>", c.rc_refcell),
        ("process spawns", r.spawns.len()),
        ("other runtimes", r.runtimes.len()),
    ];
    for (name, n) in rows {
        let value = if n == 0 { dim("0") } else { n.to_string() };
        println!("  {name:<22} {value:>6}");
    }
    if !r.worst.is_empty() {
        println!();
        println!("  {}", bold("Hotspots:"));
        let shown: Vec<_> = r.worst.iter().take(top).collect();
        let width = shown
            .iter()
            .map(|f| f.path.chars().count())
            .max()
            .unwrap_or(0);
        for f in shown {
            println!(
                "   {} {}",
                cyan(&format!("{:<width$}", f.path)),
                dim(&format!(
                    "{}unsafe {} · unwrap {} · clone {} · as {} · raw ptr {}",
                    if f.ffi_boundary { "FFI · " } else { "" },
                    f.counts.unsafe_kw,
                    f.counts.unwrap_expect,
                    f.counts.clones,
                    f.counts.numeric_casts,
                    f.counts.raw_pointers
                ))
            );
        }
    }
    audit::print(r, top);
    println!();
    for a in &r.advice {
        println!("  • {a}");
    }
    if r.test_files_skipped > 0 {
        println!(
            "  {}",
            dim(&format!(
                "({} files that only build for tests, benches or examples skipped)",
                r.test_files_skipped
            ))
        );
    }
}

const QUOTES: &[&str] = &[
    "Have you considered rewriting it in Rust?",
    "Blazingly fast™ — once it compiles.",
    "Fearless concurrency. Fearful borrow checker.",
    "It compiles, therefore it ships. (Run the parity tests anyway.)",
    "unsafe { trust_me_bro() }",
    "Zero-cost abstractions. Non-zero-cost rewrites.",
    "The best time to rewrite it in Rust was 2015. The second best time is one leaf module at a time.",
    "We don't do big-bang rewrites here. We do small, parity-tested PRs.",
    "Segfaults are a skill issue. Rust removed the skill.",
    "Memory safety without garbage collection. Opinions not included.",
    "Fighting the borrow checker is just pair programming with a very strict senior.",
];

fn print_ferris() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    let quote = QUOTES[nanos % QUOTES.len()];
    let bubble = "─".repeat(quote.chars().count() + 2);
    println!("  ╭{bubble}╮");
    println!("  │ {quote} │");
    println!("  ╰{bubble}╯");
    println!(
        "{}",
        orange(
            r"       \
        \   _~^~^~_
         \) /  o o  \ (/
           '_   -   _'
           / '-----' \"
        )
    );
}
