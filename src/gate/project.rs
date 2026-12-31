//! The project's own `cargo build` and `cargo clippy`.

use super::Check;
use super::context::Context;
use super::features;
use super::targets::{self, Profile};
use std::path::Path;
use std::process::{Command, Stdio};

/// What a cargo command printed. `error` is set when it could not start at all.
pub(super) struct Output {
    pub ok: bool,
    pub text: String,
    pub error: Option<String>,
}

/// Run `cargo` in `dir`, with its output as plain text in one string.
pub(super) fn cargo(dir: &Path, args: &[&str], target: Option<&Path>) -> Output {
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.args(args)
        .current_dir(dir)
        .env("CARGO_TERM_COLOR", "never")
        .stdin(Stdio::null());
    // The contract runs `./target/...`: a build that went to the user's own target folder would
    // leave an old binary there for `diff` to judge.
    match target {
        Some(target) => cmd.env("CARGO_TARGET_DIR", target),
        None => cmd
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("CARGO_BUILD_TARGET_DIR"),
    };
    match cmd.output() {
        Ok(out) => Output {
            ok: out.status.success(),
            text: format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            error: None,
        },
        Err(e) => Output {
            ok: false,
            text: String::new(),
            error: Some(format!("cannot run cargo: {e}")),
        },
    }
}

/// The result of the build, kept for the checks that run what it made.
pub(super) enum Built {
    Ok,
    Failed(Check),
}

/// `cargo build` for each profile and platform that the contract runs, with `features` as flags,
/// until one fails. The output of all of them is together.
pub(super) fn build_all(ctx: &Context, format: &str, features: &[String]) -> Output {
    let mut all = Output {
        ok: true,
        text: String::new(),
        error: None,
    };
    for Profile { flags } in targets::built(ctx) {
        let mut args = vec!["build", "--message-format", format];
        args.extend(flags.iter().chain(features).map(String::as_str));
        let out = cargo(&ctx.dir, &args, None);
        all.text.push_str(&out.text);
        all.ok = out.ok;
        all.error = out.error;
        if !all.ok {
            break;
        }
    }
    all
}

pub(super) fn compile(ctx: &Context) -> Built {
    if !ctx.dir.join("Cargo.toml").is_file() {
        return Built::Failed(
            Check::not_checked("build", "there is no Cargo.toml in the project folder")
                .fix("make the port's Cargo package in the folder of riir.toml, with the binary that `new` names (`cargo init --name <that name>`), or run the gate from the folder that has both"),
        );
    }
    let features = features::flags(&ctx.keys.features);
    let out = build_all(ctx, "short", &features);
    if let Some(e) = out.error {
        return Built::Failed(Check::not_checked("build", e));
    }
    if out.ok {
        return Built::Ok;
    }
    let errors = problems(&out.text, "error");
    // A feature that no package has is not a line of a file.
    let first = errors
        .first()
        .cloned()
        .or_else(|| {
            let said = out.text.lines().find_map(|l| l.strip_prefix("error: "))?;
            Some(said.to_string())
        })
        .unwrap_or_else(|| "cargo build failed".into());
    Built::Failed(
        Check::fail("build", format!("`cargo build` fails: {first}"))
            .fix("fix the first compiler error; run `cargo build` to see all of them")
            .facts(errors.iter().map(|e| message(e)))
            .details(errors),
    )
}

/// The lines `file:line:col: error…` of cargo's short format, in the order they came.
pub(super) fn problems(text: &str, level: &str) -> Vec<String> {
    let key = format!(": {level}");
    text.lines()
        .filter(|l| l.contains(&key) && !l.starts_with("error: could not compile"))
        .map(|l| l.trim().to_string())
        .collect()
}

/// The problem without where it is: the same problem keeps its text when lines move.
pub(super) fn message(line: &str) -> String {
    let parts: Vec<&str> = line.splitn(4, ':').collect();
    match parts.as_slice() {
        [_, line_no, col, rest]
            if line_no.trim().parse::<u32>().is_ok() && col.trim().parse::<u32>().is_ok() =>
        {
            rest.trim().to_string()
        }
        _ => line.to_string(),
    }
}

pub(super) fn build(ctx: &Context) -> Check {
    match ctx.built() {
        Built::Ok => Check::pass(
            "build",
            format!("`cargo build` succeeds{}", features::left_out(ctx)),
        ),
        Built::Failed(check) => check.clone(),
    }
}

pub(super) fn clippy(ctx: &Context) -> Check {
    if !ctx.dir.join("Cargo.toml").is_file() {
        return Check::not_checked("clippy", "there is no Cargo.toml in the project folder");
    }
    for flags in features::builds(&ctx.keys.features) {
        if let Some(check) = lint(ctx, &flags) {
            return check;
        }
    }
    suppressed(ctx).unwrap_or_else(|| {
        Check::pass(
            "clippy",
            format!(
                "`cargo clippy -- -D warnings` is clean{}{}",
                features::linted(&ctx.keys.features),
                features::left_out(ctx)
            ),
        )
    })
}

/// What one run of clippy finds wrong. `None`: it is clean.
fn lint(ctx: &Context, features: &[String]) -> Option<Check> {
    let mut args = vec!["clippy", "--all-targets", "--message-format", "short"];
    args.extend(features.iter().map(String::as_str));
    args.extend(["--", "-D", "warnings"]);
    let out = cargo(&ctx.dir, &args, None);
    if let Some(e) = out.error {
        return Some(Check::not_checked("clippy", e));
    }
    if out.ok {
        return None;
    }
    let found: Vec<String> = problems(&out.text, "error")
        .into_iter()
        .chain(problems(&out.text, "warning"))
        .collect();
    if found.is_empty() {
        // Clippy missing is not a lint: the check did not look.
        let last = out
            .text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Some(
            Check::not_checked("clippy", format!("`cargo clippy` did not run: {last}"))
                .fix("install it with `rustup component add clippy`, or declare `clippy` not applicable in [[gate.skip]]"),
        );
    }
    Some(
        Check::fail("clippy", format!("{} lint(s): {}", found.len(), found[0]))
            .fix("fix what clippy says; do not add `#[allow]`: the next attempt reads it")
            .facts(found.iter().map(|l| message(l)))
            .details(found),
    )
}

/// Clippy is clean because it was told to look away: `#[allow]` that the base did not have.
pub(super) fn suppressed(ctx: &Context) -> Option<Check> {
    let before = match ctx.base_tree() {
        Ok(Some(tree)) => super::suppressed::count(tree),
        _ => 0,
    };
    let now = super::suppressed::count(&ctx.dir);
    (now > before).then(|| {
        Check::fail(
            "clippy",
            format!("{now} lint attribute(s) `#[allow]`/`#[expect]`, {before} at the base: clippy is clean because it looks away"),
        )
        .fix("fix what the lint says instead of allowing it")
        .facts(["more lint attributes than the base".to_string()])
    })
}
