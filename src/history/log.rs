//! The commits, read through the `git` program. Read-only: `git log` changes nothing.

use std::fmt;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// More than this many commits are not read: the newest are the ones that tell what is alive.
pub const MAX_COMMITS: usize = 20_000;
/// A huge history is cut here, however few commits were read.
pub const MAX_TIME: Duration = Duration::from_secs(15);

pub struct Commit {
    /// Seconds since the Unix epoch.
    pub time: u64,
    /// Paths under the scanned folder, relative to it.
    pub files: Vec<String>,
}

pub struct Log {
    /// Newest first.
    pub commits: Vec<Commit>,
    pub shallow: bool,
    pub capped: bool,
    pub timed_out: bool,
    /// The limits this log was read under.
    pub max_commits: usize,
    pub max_time: Duration,
}

/// Why there is no history to read.
pub enum Missing {
    NoGit(String),
    NotARepository(String),
    NoCommits,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoGit(why) => write!(
                f,
                "`git` could not be run ({why}), so there is no history to read"
            ),
            Self::NotARepository(why) => write!(
                f,
                "this folder is not in a git repository that can be read ({why}), so there is no history to read"
            ),
            Self::NoCommits => write!(f, "the repository has no commits yet"),
        }
    }
}

fn git(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    c
}

/// One line of what `git` printed, or why it could not run.
fn ask(dir: &Path, args: &[&str]) -> Result<Result<String, String>, Missing> {
    let out = git(dir)
        .args(args)
        .output()
        .map_err(|e| Missing::NoGit(e.to_string()))?;
    if out.status.success() {
        Ok(Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()))
    } else {
        let said = String::from_utf8_lossy(&out.stderr);
        Ok(Err(said
            .lines()
            .next()
            .unwrap_or("git failed")
            .trim()
            .to_string()))
    }
}

/// A name `git` had to quote (it holds a quote, a backslash, a newline or another control
/// character) is written back as the name it is.
fn unquote(text: &str) -> String {
    let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else {
        return text.to_string();
    };
    let b = inner.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'\\' || i + 1 >= b.len() {
            out.push(b[i]);
            i += 1;
            continue;
        }
        i += 1;
        let c = b[i];
        i += 1;
        match c {
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'v' => out.push(11),
            b'0'..=b'3' => {
                let mut v = u32::from(c - b'0');
                let mut n = 1;
                while n < 3 && i < b.len() && (b'0'..=b'7').contains(&b[i]) {
                    v = v * 8 + u32::from(b[i] - b'0');
                    i += 1;
                    n += 1;
                }
                out.push(u8::try_from(v).unwrap_or(b'?'));
            }
            other => out.push(other),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn read(dir: &Path) -> Result<Log, Missing> {
    read_within(dir, MAX_COMMITS, MAX_TIME)
}

/// [`read`] with other limits, so that they can be tried.
pub fn read_within(dir: &Path, max_commits: usize, max_time: Duration) -> Result<Log, Missing> {
    if let Err(why) = ask(dir, &["rev-parse", "--is-inside-work-tree"])? {
        return Err(Missing::NotARepository(why));
    }
    if ask(dir, &["rev-parse", "--verify", "--quiet", "HEAD"])?.is_err() {
        return Err(Missing::NoCommits);
    }
    let shallow = ask(dir, &["rev-parse", "--is-shallow-repository"])?.is_ok_and(|s| s == "true");
    let limit = (max_commits + 1).to_string();
    let mut child = git(dir)
        .args([
            "-c",
            "core.quotepath=off",
            "log",
            "--no-merges",
            "--no-renames",
            "--no-color",
            "--no-show-signature",
            "--name-only",
            "--relative",
            "--format=%x01%ct",
            "-n",
            &limit,
            "--",
            ".",
        ])
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| Missing::NoGit(e.to_string()))?;
    let Some(stdout) = child.stdout.take() else {
        return Err(Missing::NoGit("no output".to_string()));
    };
    let started = Instant::now();
    let mut log = Log {
        commits: Vec::new(),
        shallow,
        capped: false,
        timed_out: false,
        max_commits,
        max_time,
    };
    let mut reader = BufReader::new(stdout);
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\n', '\r']);
        if let Some(time) = text.strip_prefix('\u{1}') {
            log.commits.push(Commit {
                time: time.trim().parse().unwrap_or(0),
                files: Vec::new(),
            });
        } else if let Some(c) = log.commits.last_mut().filter(|_| !text.is_empty()) {
            c.files.push(unquote(text));
        }
        if started.elapsed() >= max_time {
            log.timed_out = true;
            break;
        }
    }
    if log.timed_out {
        let _ = child.kill();
        // The commit being read is cut in the middle.
        log.commits.pop();
    }
    let _ = child.wait();
    if log.commits.len() > max_commits {
        log.commits.truncate(max_commits);
        log.capped = true;
    }
    Ok(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(commits: usize) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("riir-log-{commits}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap();
            assert!(out.status.success());
        };
        git(&["init", "-q"]);
        for i in 0..commits {
            std::fs::write(dir.join("a.py"), format!("x = {i}\n")).unwrap();
            git(&["add", "-A"]);
            git(&["commit", "-q", "-m", "c"]);
        }
        dir
    }

    #[test]
    fn a_quoted_name_is_read_back_as_the_name() {
        assert_eq!(unquote("plain.py"), "plain.py");
        assert_eq!(unquote(r#""a\"b.py""#), "a\"b.py");
        assert_eq!(unquote(r#""a\\b.py""#), "a\\b.py");
        assert_eq!(unquote(r#""a\nb.py""#), "a\nb.py");
        assert_eq!(unquote(r#""caf\303\251.py""#), "café.py");
    }

    #[test]
    #[cfg(unix)]
    fn a_file_with_a_quote_in_its_name_is_listed_by_that_name() {
        let dir = repo(1);
        std::fs::write(dir.join("we\"ird.py"), "x = 1\n").unwrap();
        for args in [["add", "-A"], ["commit", "-qm"]] {
            let mut c = Command::new("git");
            c.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args);
            if args[0] == "commit" {
                c.arg("two");
            }
            assert!(c.current_dir(&dir).output().unwrap().status.success());
        }
        let log = read_within(&dir, 10, MAX_TIME).ok().unwrap();
        assert!(log.commits[0].files.contains(&"we\"ird.py".to_string()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stops_at_the_commit_cap_and_says_so() {
        let dir = repo(5);
        let log = read_within(&dir, 3, MAX_TIME).ok().unwrap();
        assert_eq!((log.commits.len(), log.capped), (3, true));
        let all = read_within(&dir, 5, MAX_TIME).ok().unwrap();
        assert_eq!((all.commits.len(), all.capped), (5, false));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stops_when_the_time_is_up() {
        let dir = repo(3);
        let log = read_within(&dir, 100, Duration::ZERO).ok().unwrap();
        assert!(log.timed_out && log.commits.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
