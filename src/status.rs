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
    /// `LC_ALL=unset LANG=C TZ=UTC`: the locale and time zone the run used. Lines from older versions
    /// have none, and `status` then says nothing about them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditions: Option<String>,
    /// What the command line replaced of the contract: a run over other inputs or commands is no run
    /// of the contract.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced: Vec<String>,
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
        conditions: Some(r.conditions.key()),
        replaced: r.conditions.replaced.clone(),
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

/// One bar per run: how much of the corpus matched. Where the conditions of the run changed, a `│`
/// ends the trend: the bars on both sides were not measured the same way.
pub fn sparkline(records: &[Record]) -> String {
    const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let mut text = String::new();
    for (i, r) in records.iter().enumerate() {
        if i > 0 && changed(&records[i - 1], r).is_some() {
            text.push('│');
        }
        let share = r.matched as f64 / r.total.max(1) as f64;
        text.push(BARS[((share * 7.0).round() as usize).min(7)]);
    }
    text
}

/// How the conditions of `now` differ from those of the run `before`, if they do. Lines from older
/// versions did not record them: nothing is said about those.
pub fn changed(before: &Record, now: &Record) -> Option<String> {
    let mut parts = Vec::new();
    if let (Some(a), Some(b)) = (&before.conditions, &now.conditions)
        && a != b
    {
        parts.push(format!("{a} → {b}"));
    }
    if before.replaced != now.replaced {
        parts.push(match now.replaced.as_slice() {
            [] => "back to the contract's own inputs and commands".to_string(),
            what => format!("{} replaced on the command line", what.join(", ")),
        });
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// Without the runs that had other commands, inputs or rules: those say nothing of this port.
pub fn of_the_contract(records: &[Record]) -> Vec<&Record> {
    records.iter().filter(|r| r.replaced.is_empty()).collect()
}

/// The first failing run after the last passing one, when the latest run fails.
pub fn broken_since(records: &[Record]) -> Option<&Record> {
    let records = of_the_contract(records);
    let last_pass = records.iter().rposition(|r| r.differing() == 0);
    match last_pass {
        Some(i) if i + 1 == records.len() => None,
        Some(i) => records.get(i + 1).copied(),
        None => records.first().copied(),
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
    let own = of_the_contract(records);
    let Some(latest) = own.last() else {
        return match records {
            [] => Standing::Holds,
            _ => Standing::Unverified(
                "No recorded run is one of the contract as written: `cargo riir diff --record`."
                    .to_string(),
            ),
        };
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
    let last_pass = own.iter().rev().find(|r| r.differing() == 0);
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

/// What `status --badge` draws: how much is ported, and how the last recorded run went.
pub struct Progress {
    pub value: String,
    /// Which commit and which run it speaks of: the image does not change by itself.
    pub about: String,
    pub color: &'static str,
}

/// `counts` are those of `next`; `None` when the project has no units to count.
pub fn progress(dir: &Path, counts: Option<&crate::next::Counts>) -> Result<Progress> {
    let mut value = Vec::new();
    let mut about = vec![format!("Drawn by cargo riir on {}", &utc(now())[..10])];
    if let Some(commit) = git(dir, &["rev-parse", "--short", "HEAD"]) {
        about.push(format!("at {commit}"));
    }
    let mut finished = true;
    if let Some(c) = counts.filter(|c| c.total > 0) {
        // One that the program does not use yet still runs the original.
        let ported = (c.passed + c.done_elsewhere).saturating_sub(c.not_in_use);
        value.push(format!("{ported}/{} ported", c.total));
        finished = ported == c.total;
    }
    let mut differs = false;
    if dir.join(HISTORY).is_file() {
        let runs = load(&dir.join(HISTORY))?;
        if let Some(run) = of_the_contract(&runs).last() {
            value.push(match standing(&runs) {
                // An accepted difference breaks no parity, and it is no match either: say both.
                Standing::Holds => {
                    let fine = format!("parity {}/{}", run.matched + run.accepted, run.total);
                    match run.accepted {
                        0 => fine,
                        n => format!("{fine}, {n} accepted"),
                    }
                }
                Standing::Unverified(_) => "parity unverified".to_string(),
                Standing::Differs(_) => {
                    differs = true;
                    format!("{} of {} differ", run.differing(), run.total)
                }
            });
            finished &= standing(&runs) == Standing::Holds;
            let commit = run.commit.as_deref().unwrap_or("an unknown commit");
            about.push(format!(
                "with the comparison of {} at {commit}",
                &utc(run.time)[..10]
            ));
        }
    }
    if value.is_empty() {
        bail!(
            "nothing to draw: no units found in {} and no recorded run (`cargo riir diff --record`)",
            dir.display()
        );
    }
    Ok(Progress {
        value: value.join(" · "),
        about: about.join(", "),
        color: match (differs, finished) {
            (true, _) => "#d29922",
            (_, true) => "#2ea043",
            _ => "#1f6feb",
        },
    })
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
            conditions: None,
            replaced: Vec::new(),
        }
    }

    #[test]
    fn formats_dates_in_utc() {
        assert_eq!(utc(0), "1970-01-01 00:00");
        assert_eq!(utc(951_782_400 + 3_660), "2000-02-29 01:01");
    }

    #[test]
    fn a_change_of_conditions_ends_the_trend() {
        let mut runs = [rec(4, 0), rec(4, 0), rec(2, 2)];
        assert_eq!(sparkline(&runs), "██▅");
        // Old lines say nothing about their conditions.
        runs[1].conditions = Some("LC_ALL=unset LANG=C TZ=UTC".into());
        assert_eq!(sparkline(&runs), "██▅");
        runs[2].conditions = Some("LC_ALL=unset LANG=es_ES.UTF-8 TZ=unset".into());
        assert_eq!(sparkline(&runs), "██│▅");
        assert!(changed(&runs[1], &runs[2]).is_some_and(|c| c.contains("→ LC_ALL=unset LANG=es")));
        runs[2].replaced = vec!["inputs".into()];
        assert!(changed(&runs[1], &runs[2]).is_some_and(|c| c.contains("inputs replaced")));
    }

    #[test]
    fn old_lines_still_load() {
        let old = r#"{"time":1,"commit":null,"total":3,"matched":3,"accepted":0,"failed":0,"speedup":null,"speed":null}"#;
        let r: Record = serde_json::from_str(old).unwrap();
        assert!(r.conditions.is_none() && r.replaced.is_empty());
        assert!(!serde_json::to_string(&r).unwrap().contains("conditions"));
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
