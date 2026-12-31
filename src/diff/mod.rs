//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same cases and compare exit codes, stdout and (optionally) stderr.
//!
//! A case is a corpus file, or an entry of a `riir.toml` contract with its own
//! arguments, environment and stdin (see [`crate::contract`]).

mod about;
mod accept;
mod broken_output;
mod by_name;
mod cases;
mod compare;
mod compare_as;
mod conditions;
mod console;
mod coverage;
mod env;
mod exec;
mod files;
mod findings;
mod fresh;
mod fuzz_args;
mod gaps;
mod generator;
mod groups;
mod grow;
mod help;
mod input;
mod known;
mod limits;
mod mask;
mod masked;
mod never_ran;
#[cfg(any(windows, test))]
mod not_there;
mod notes;
mod options;
mod original;
mod own_path;
mod panics;
mod parallel;
mod process;
mod progress;
mod quiet;
pub(crate) mod reaper;
mod recorded;
mod report;
mod result;
mod run;
mod scope;
mod select;
mod show;
mod signature;
mod speed;
mod spelling;
mod steps;
mod suggest;
#[cfg(test)]
mod tests;
mod time;
mod traceback;
mod tree;
mod unused;
mod watch;
mod written;

pub(crate) use accept::is_fingerprint;
pub use accept::{current_difference, pin_hint};
pub(crate) use broken_output::NAME as BROKEN_OUTPUT;
pub use broken_output::{Broken, BrokenOutput};
pub use by_name::{ByName, NameOnly};
pub(crate) use cases::clean;
pub use cases::{FINDINGS, collect_inputs};
pub use compare::Deviation;
pub(crate) use compare::{difference, largest_deviation};
pub use compare_as::{CompareAs, CompareNotes, Format, JsonPath};
pub(crate) use compare_as::{
    Forgiven, compare_rules, file_output, forgiven, hides_all, json_rules, spots,
};
pub use conditions::{Conditions, Setting};
pub use console::print;
pub use coverage::Coverage;
pub(crate) use files::fresh_temp_dir;
pub use files::{FileRules, Ignore};
pub use findings::Shrunk;
pub use fuzz_args::check_options;
pub use gaps::unverified;
pub use generator::FuzzGenerator;
pub use groups::{Failure, FailureGroup};
pub use grow::{BUDGET as GROW_BUDGET, Growth, grow};
pub use help::{Help, NotThere, Side, run_help};
pub use known::{
    Known, KnownAs, KnownFailures, KnownList, Update, save_known, verdict as known_verdict,
};
pub use mask::Mask;
pub(crate) use masked::fully_masked;
pub use never_ran::NeverRan;
pub(crate) use never_ran::fix as never_ran_fix;
pub use options::{Accept, CaseSpec, DiffOptions};
pub(crate) use original::run_original;
pub use parallel::Parallel;
pub(crate) use process::{group_is_alive, kill_tree, terminate};
pub use quiet::{ExitCodeOnly, QuietMatch};
pub(crate) use recorded::same_but_line_endings;
pub use recorded::{
    Drift, DriftedCase, OldRecorded, Saved, SelfCheck, drift, save_old, self_check,
};
pub use report::{
    ALL_BLIND, MOSTLY_EXIT_CODES, NOTHING_COMPARED, ONLY_EXIT_CODES, UNSTABLE, junit, markdown,
    skipped_seeds, speed_text,
};
pub use result::{
    CaseResult, DiffReport, FilesSummary, FirstDiff, FuzzArgs, FuzzCase, FuzzSummary,
};
pub use run::run;
pub use scope::Scope;
pub use select::{Partial, Selection, remember};
pub use speed::Speed;
pub use suggest::SuggestedReplace;
pub use time::{SlowerCase, slower_text};
pub use unused::unused_text;
pub(crate) use written::Written;
pub use written::{FileDiff, FileProblem};

use crate::evidence::{Collector, Comparison};
use accept::Judged;
use anyhow::{Result, bail};
pub(crate) use cases::mutable;
use cases::{build_cases, fuzz_cases};
use compare::{leaves_nothing, silent_failure};
use compare_as::Notes;
pub(crate) use compare_as::one_form;
use exec::{CaseRun, quoted_placeholder, run_case};
use files::Files;
use findings::Failures;
use groups::Sizes;
use parallel::{Plan, run_ordered};
use serde::{Deserialize, Serialize};
use signature::{Ending, Signature};
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;
use unused::Unused;
use watch::Watch;

/// The command runs a container: `docker run ...`, `podman exec ...`.
pub(crate) fn starts_container(template: &str) -> bool {
    matches!(
        template.split_whitespace().next(),
        Some("docker" | "podman" | "nerdctl")
    )
}
