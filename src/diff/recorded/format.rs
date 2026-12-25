//! The file that holds a recording: JSON lines, to be committed and read in a git diff.
//!
//! ```text
//! {"recording":{"version":1,"date":"2026-12-22 16:20 UTC","platform":"linux x86_64",…,"old":"python3 legacy/tool.py {}"}}
//! {"source":{"path":"legacy/tool.py","sha256":"…"}}
//! {"case":{"name":"tests/parity/a.txt","input":{"path":"tests/parity/a.txt","sha256":"…"},"exit":0}}
//! {"stdout":"the\t12\n"}
//! {"stdout":"a\t3\n"}
//! {"file":{"path":"{out}/total.json","kind":"file"}}
//! {"content":"{\"words\":15}\n"}
//! {"end":{"cases":1,"sha256":"…"}}
//! ```
//!
//! Each line of an output is a line of its own, so a git diff shows the lines that changed. Its line
//! ending is inside the string: git can change those of the file, and the output stays as it was. A
//! line that is not UTF-8 goes under `stdout_bytes`, where each character is one byte (`é` is `E9`).
//!
//! The last line counts the cases and has the SHA-256 of the lines before it, so half a file, a bad
//! merge and an edit by hand don't pass for what the original did.

use crate::sha256::sha256;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Goes up when an older `cargo riir` would misread the file.
pub(super) const VERSION: u32 = 1;

/// What holds for every case.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Header {
    pub(super) version: u32,
    pub(super) date: String,
    pub(super) platform: String,
    /// The version of `cargo riir`.
    pub(super) made_by: String,
    pub(super) old: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) clean_env: bool,
    /// Recorded with `inputs_read_only = true`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) inputs_read_only: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) env: BTreeMap<String, String>,
    /// `[diff.files] compare`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) files: Vec<String>,
    /// `cwd = "fresh"`: the original ran in a directory of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) fresh: bool,
}

/// A file as it was: the input of a case, or part of the original.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Source {
    pub(super) path: String,
    pub(super) sha256: String,
}

/// What a case is and how it ended.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Case {
    pub(super) name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) args: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) input: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) stdin: Option<Source>,
    /// What the directory of each run started with: the SHA-256 of the fixture's files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) fixture: Option<String>,
    /// The command that prepared the directory, and the steps that ran in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) before: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) steps: Vec<String>,
    /// Besides the one of the header.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) env: BTreeMap<String, String>,
    /// Variables it ran without.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) unset: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) exit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) signal: Option<i32>,
}

/// Something the original left on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileEntry {
    /// `{out}/…`, a path from where the commands run, or `{}` for the input edited in place.
    pub(super) path: String,
    pub(super) kind: String,
    /// Left out for the permissions that a new file gets, which depend on the machine (see
    /// [`super::files::Modes`]), and for the ones that the edited input already had.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) mode: Option<String>,
    /// Where a symbolic link points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) target: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct End {
    cases: usize,
    sha256: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Line {
    Recording(Header),
    Source(Source),
    Case(Case),
    Stdout(String),
    StdoutBytes(String),
    Stderr(String),
    StderrBytes(String),
    File(FileEntry),
    Content(String),
    ContentBytes(String),
    End(End),
}

/// A case with everything the original answered.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Recorded {
    pub(super) case: Case,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
    /// With the contents of the ones that are files.
    pub(super) files: Vec<(FileEntry, Vec<u8>)>,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Contents {
    pub(super) header: Header,
    /// The files of `old_sources`.
    pub(super) sources: Vec<Source>,
    pub(super) cases: Vec<Recorded>,
}

impl Contents {
    pub(super) fn write(&self) -> Result<String> {
        let mut out = String::new();
        let mut add = |line: Line| -> Result<()> {
            out.push_str(&serde_json::to_string(&line)?);
            out.push('\n');
            Ok(())
        };
        let cases = self.cases.len();
        add(Line::Recording(self.header.clone()))?;
        for source in &self.sources {
            add(Line::Source(source.clone()))?;
        }
        for case in &self.cases {
            add(Line::Case(case.case.clone()))?;
            for line in lines(&case.stdout) {
                add(line.map_or_else(Line::StdoutBytes, Line::Stdout))?;
            }
            for line in lines(&case.stderr) {
                add(line.map_or_else(Line::StderrBytes, Line::Stderr))?;
            }
            for (file, content) in &case.files {
                add(Line::File(file.clone()))?;
                for line in lines(content) {
                    add(line.map_or_else(Line::ContentBytes, Line::Content))?;
                }
            }
        }
        let sha256 = sha256(out.as_bytes());
        out.push_str(&serde_json::to_string(&Line::End(End { cases, sha256 }))?);
        out.push('\n');
        Ok(out)
    }

    /// The errors go after the name of the file, and say what to do with it.
    pub(super) fn read(text: &str) -> Result<Self> {
        check_version(text)?;
        let mut lines: Vec<&str> = text.lines().collect();
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        let Some(Ok(Line::End(end))) = lines.pop().map(serde_json::from_str::<Line>) else {
            bail!(
                "is cut short, or a merge left it half done: the line that ends a recording is not \
                 there. Bring back the committed file, or record again"
            );
        };
        // As it was written, whatever git did to the line endings.
        let mut body = lines.join("\n");
        body.push('\n');
        let found = Self::parse(&lines)?;
        let cases = found.cases.len();
        if cases != end.cases {
            bail!(
                "was changed after it was made: it has {cases} case(s), and {} when it was made. Bring \
                 back the committed file, or record again",
                end.cases
            );
        }
        if sha256(body.as_bytes()) != end.sha256 {
            bail!(
                "was changed after it was made, by hand or by a merge, so it is not what the original \
                 answered. Bring back the committed file, or record again"
            );
        }
        for case in &found.cases {
            case.check()?;
        }
        Ok(found)
    }

    fn parse(lines: &[&str]) -> Result<Self> {
        let mut header = None;
        let mut sources = Vec::new();
        let mut cases: Vec<Recorded> = Vec::new();
        for (i, text) in lines.iter().enumerate() {
            let line = serde_json::from_str(text).ok().and_then(|line| {
                if let Line::Recording(found) = line {
                    // Only the first line, and `check_version` read it already.
                    (i == 0).then(|| header = Some(found))
                } else if let Line::Source(source) = line {
                    cases.is_empty().then(|| sources.push(source))
                } else if let Line::Case(case) = line {
                    cases.push(Recorded {
                        case,
                        ..Recorded::default()
                    });
                    Some(())
                } else {
                    cases.last_mut()?.add(line)
                }
            });
            if line.is_none() {
                bail!(
                    "is damaged: line {} is not part of a recording. Bring back the committed file, or \
                     record again",
                    i + 1
                );
            }
        }
        let header = header.context("is empty: record again")?;
        Ok(Contents {
            header,
            sources,
            cases,
        })
    }
}

impl Recorded {
    /// One more line of what the case answered. `None` if it can't go there.
    fn add(&mut self, line: Line) -> Option<()> {
        let content = |case: &mut Self, bytes: &[u8]| {
            case.files.last_mut()?.1.extend_from_slice(bytes);
            Some(())
        };
        match line {
            Line::Stdout(text) => self.stdout.extend_from_slice(text.as_bytes()),
            Line::StdoutBytes(text) => self.stdout.extend(bytes(&text)?),
            Line::Stderr(text) => self.stderr.extend_from_slice(text.as_bytes()),
            Line::StderrBytes(text) => self.stderr.extend(bytes(&text)?),
            Line::File(file) => self.files.push((file, Vec::new())),
            Line::Content(text) => content(self, text.as_bytes())?,
            Line::ContentBytes(text) => content(self, &bytes(&text)?)?,
            Line::Recording(_) | Line::Source(_) | Line::Case(_) | Line::End(_) => return None,
        }
        Some(())
    }

    fn check(&self) -> Result<()> {
        if self.case.exit.is_some() == self.case.signal.is_some() {
            bail!("does not say how `{}` ended: record again", self.case.name);
        }
        Ok(())
    }
}

/// Before anything else: a newer format can have lines that this version does not know.
pub(super) fn check_version(text: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct First {
        recording: Version,
    }
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    let first = text.lines().next().unwrap_or_default();
    let Ok(First { recording }) = serde_json::from_str(first) else {
        bail!("is not a recording: `cargo riir diff --save-old FILE` makes one");
    };
    if recording.version > VERSION {
        bail!(
            "was made by a newer cargo-riir (format {}, and this one reads up to {VERSION}): update \
             it with `cargo install cargo-riir`",
            recording.version
        );
    }
    if recording.version == 0 {
        bail!("has no valid version: record again");
    }
    Ok(())
}

/// The lines of an output, each with its line ending. The error holds one that is not UTF-8.
fn lines(output: &[u8]) -> impl Iterator<Item = Result<String, String>> {
    output.split_inclusive(|b| *b == b'\n').map(|line| {
        std::str::from_utf8(line)
            .map(str::to_string)
            .map_err(|_| line.iter().map(|b| char::from(*b)).collect())
    })
}

/// The bytes behind a line that is not UTF-8.
fn bytes(text: &str) -> Option<Vec<u8>> {
    text.chars().map(|c| u8::try_from(c).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Contents {
        let every_byte: Vec<u8> = (0..=255).collect();
        Contents {
            header: Header {
                version: VERSION,
                old: "old {}".to_string(),
                ..Header::default()
            },
            sources: vec![Source {
                path: "old.py".to_string(),
                sha256: "00".to_string(),
            }],
            cases: vec![
                Recorded {
                    case: Case {
                        name: "a\nb".to_string(),
                        exit: Some(0),
                        ..Case::default()
                    },
                    stdout: "uno\r\ndós\t\u{1b}[0m\n\nsin fin".as_bytes().to_vec(),
                    stderr: every_byte.clone(),
                    files: vec![(
                        FileEntry {
                            path: "{out}/a".to_string(),
                            kind: "file".to_string(),
                            mode: None,
                            target: None,
                        },
                        every_byte.repeat(3),
                    )],
                },
                Recorded {
                    case: Case {
                        name: "c".to_string(),
                        signal: Some(11),
                        ..Case::default()
                    },
                    ..Recorded::default()
                },
            ],
        }
    }

    fn written() -> String {
        sample().write().unwrap()
    }

    fn error(text: &str) -> String {
        Contents::read(text).unwrap_err().to_string()
    }

    #[test]
    fn every_byte_comes_back() {
        assert_eq!(Contents::read(&written()).unwrap(), sample());
        // What git does to the file on Windows.
        let crlf = written().replace('\n', "\r\n");
        assert_eq!(Contents::read(&crlf).unwrap(), sample());
    }

    #[test]
    fn text_reads_as_text() {
        let text = written();
        for line in [r#"{"stdout":"uno\r\n"}"#, r#"{"stdout":"sin fin"}"#] {
            assert!(text.lines().any(|l| l == line), "{text}");
        }
        let mut latin1 = sample();
        latin1.cases[0].stdout = b"caf\xe9\n".to_vec();
        let text = latin1.write().unwrap();
        assert!(text.contains(r#"{"stdout_bytes":"café\n"}"#), "{text}");
    }

    #[test]
    fn half_a_file_is_not_a_recording() {
        let text = written();
        let lines: Vec<&str> = text.lines().collect();
        for kept in 1..lines.len() {
            let half = lines[..kept].join("\n");
            assert!(error(&half).starts_with("is cut short"), "{kept}");
        }
        for kept in 0..text.len() - 1 {
            if let Some(half) = text.get(..kept) {
                assert!(Contents::read(half).is_err(), "{kept}");
            }
        }
        assert!(error("").starts_with("is not a recording"));
    }

    #[test]
    fn a_change_by_hand_does_not_pass() {
        let text = written();
        assert!(error(&text.replace("uno", "dos")).starts_with("was changed"));
        let mut lines: Vec<&str> = text.lines().collect();
        lines.remove(3);
        assert!(error(&lines.join("\n")).starts_with("was changed"));
        lines.insert(3, "<<<<<<< HEAD");
        assert!(error(&lines.join("\n")).starts_with("is damaged: line 4"));
    }

    #[test]
    fn a_newer_format_asks_for_an_update() {
        let newer = r#"{"recording":{"version":2,"something":"new"}}"#;
        assert!(error(newer).contains("newer cargo-riir (format 2"));
        assert!(error("[diff]\nold = 'a'\n").starts_with("is not a recording"));
        assert!(error(r#"{"recording":{"version":0}}"#).contains("version"));
    }
}
