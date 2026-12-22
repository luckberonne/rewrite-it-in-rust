//! `cargo riir status`: parity over time, from the runs `cargo riir diff --record` saved.

use crate::diff::{DiffOptions, DiffReport, Speed, speed_text, unverified};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Where the history lives, inside the project.
pub const HISTORY: &str = ".riir/history.jsonl";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    /// Seconds since the Unix epoch.
    pub time: u64,
    /// `git rev-parse --short HEAD`, with `+dirty` for uncommitted changes.
    pub commit: Option<String>,
    pub total: usize,
    pub matched: usize,
    pub accepted: usize,
    pub failed: usize,
    /// They differ too, as the list of known failures says.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub known: usize,
    pub speedup: Option<f64>,
    pub speed: Option<Speed>,
    /// Why the run shows no parity even where nothing differs. Lines from older versions have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unverified: Vec<String>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl Record {
    /// Every case that differs and is not accepted. A known failure doesn't fail a run, and it is no
    /// parity either.
    pub fn differing(&self) -> usize {
        self.failed + self.known
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Refuse to record a run that may leave cases out, before it starts. `status` compares runs with
/// each other, so twelve cases that match must not sit next to the whole contract.
pub fn check_recordable(opts: &DiffOptions) -> Result<()> {
    if opts.select.narrows() {
        bail!(
            "--record keeps the history of full runs: leave out --case, --failed and --fail-fast"
        );
    }
    Ok(())
}

/// Append one run to `<dir>/.riir/history.jsonl`.
pub fn record(dir: &Path, r: &DiffReport) -> Result<PathBuf> {
    if let Some(p) = &r.partial {
        bail!("not recorded: only {}", p.text());
    }
    let commit = git(dir, &["rev-parse", "--short", "HEAD"]).map(|c| {
        let dirty = git(dir, &["status", "--porcelain", "--untracked-files=no"])
            .is_some_and(|s| !s.is_empty());
        if dirty { format!("{c}+dirty") } else { c }
    });
    let rec = Record {
        time: now(),
        commit,
        total: r.total,
        matched: r.matched,
        accepted: r.accepted,
        failed: r.failed,
        known: r.known,
        speedup: r.speedup,
        speed: r.speed,
        unverified: unverified(r),
    };
    let path = dir.join(HISTORY);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("cannot write {}", path.display()))?;
    writeln!(file, "{}", serde_json::to_string(&rec)?)?;
    Ok(path)
}

/// A project directory (with `.riir/history.jsonl`) or the history file itself.
pub fn history_path(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join(HISTORY)
    } else {
        path.to_path_buf()
    }
}

pub fn load(path: &Path) -> Result<Vec<Record>> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(
            "no history at {}: run `cargo riir diff --record` first",
            path.display()
        ),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            serde_json::from_str(l)
                .with_context(|| format!("{}:{}: not a history record", path.display(), i + 1))
        })
        .collect()
}

/// Seconds since the Unix epoch.
pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `YYYY-MM-DD HH:MM` in UTC, without a date library.
pub fn utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3_600,
        rest % 3_600 / 60
    )
}

/// One bar per run: how much of the corpus matched.
pub fn sparkline(records: &[Record]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    records
        .iter()
        .map(|r| {
            let share = r.matched as f64 / r.total.max(1) as f64;
            BARS[((share * 7.0).round() as usize).min(7)]
        })
        .collect()
}

/// The first failing run after the last passing one, when the latest run fails.
pub fn broken_since(records: &[Record]) -> Option<&Record> {
    let last_pass = records.iter().rposition(|r| r.differing() == 0);
    match last_pass {
        Some(i) if i + 1 == records.len() => None,
        Some(i) => records.get(i + 1),
        None => records.first(),
    }
}

/// What the history says about parity today.
#[derive(Debug, PartialEq, Eq)]
pub enum Standing {
    Holds,
    /// Nothing differs in the latest run, but it did not compare everything.
    Unverified(String),
    /// Something differs.
    Differs(String),
}

pub fn standing(records: &[Record]) -> Standing {
    let Some(latest) = records.last() else {
        return Standing::Holds;
    };
    let Some(since) = broken_since(records) else {
        return match latest.unverified.as_slice() {
            [] => Standing::Holds,
            why => Standing::Unverified(format!(
                "Nothing differs in the latest run, but that is not parity: {}.",
                why.join("; ")
            )),
        };
    };
    let still = latest.differing();
    let known = match latest.known {
        0 => String::new(),
        n => format!(", {n} of them on the list of known failures"),
    };
    let commit = since.commit.as_deref().unwrap_or("an unknown commit");
    let when = utc(since.time);
    let last_pass = records.iter().rev().find(|r| r.differing() == 0);
    Standing::Differs(match last_pass {
        None => format!("Never fully matched yet: {still} input(s) still differ{known}."),
        Some(pass) if pass.unverified.is_empty() => {
            format!("Parity broke at {commit} ({when}), and {still} input(s) still differ{known}.")
        }
        // The run before did not compare everything: there was no parity to break.
        Some(_) => {
            format!("Differences since {commit} ({when}): {still} input(s) still differ{known}.")
        }
    })
}

pub fn speed(r: &Record) -> String {
    speed_text(r.speedup, r.speed).unwrap_or_else(|| "—".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(matched: usize, failed: usize) -> Record {
        Record {
            time: 0,
            commit: None,
            total: matched + failed,
            matched,
            accepted: 0,
            failed,
            known: 0,
            speedup: None,
            speed: None,
            unverified: Vec::new(),
        }
    }

    #[test]
    fn formats_dates_in_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00");
        assert_eq!(utc(951_782_400 + 3_660), "2000-02-29 01:01");
    }

    #[test]
    fn finds_when_parity_broke() {
        let runs = [rec(0, 4), rec(4, 0), rec(2, 2), rec(3, 1)];
        assert_eq!(sparkline(&runs), "▁█▅▆");
        assert_eq!(broken_since(&runs).map(|r| r.matched), Some(2));
        assert!(broken_since(&runs[..2]).is_none());
        assert_eq!(broken_since(&runs[..1]).map(|r| r.matched), Some(0));
    }
}
