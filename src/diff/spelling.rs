//! The path of a run's own directory, as programs write it in their outputs.
//!
//! Both programs get the same path, so it can't make two equal outputs differ. But it changes from
//! one `diff` to the next, and on Windows a port may print `\\?\C:\…` where the original prints
//! `C:\…`. Reports, `replace` patterns and the comparison see `{out}` instead.

use regex::bytes::{Captures, Regex};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Default)]
pub(super) struct Spelling {
    find: Option<Regex>,
    /// Each way to write a path, and the placeholder it stands for.
    forms: Vec<(String, &'static str)>,
    /// See [`Spelling::recorded`].
    recorded: bool,
}

impl Spelling {
    pub(super) fn new(path: &Path, placeholder: &'static str) -> Self {
        // A path that is not text is the same for both programs, and stays as it is.
        let Some(plain) = path.to_str() else {
            return Self::default();
        };
        Self::with_forms(forms(plain, cfg!(windows)), placeholder)
    }

    fn with_forms(mut forms: Vec<String>, placeholder: &'static str) -> Self {
        // The longest first: one form can be the start or the end of another.
        forms.sort_by_key(|f| std::cmp::Reverse(f.len()));
        let any: Vec<String> = forms.iter().map(|f| regex::escape(f)).collect();
        Spelling {
            find: Regex::new(&any.join("|")).ok(),
            forms: forms.into_iter().map(|f| (f, placeholder)).collect(),
            recorded: false,
        }
    }

    /// For what comes out of a recording, which already has the placeholder.
    pub(super) fn recorded() -> Self {
        Spelling {
            recorded: true,
            ..Self::default()
        }
    }

    /// Whether two outputs write the path in the same form. `seen` is what [`Spelling::apply`]
    /// found in each.
    pub(super) fn same_form(&self, other: &Self, seen: [&BTreeSet<usize>; 2]) -> bool {
        if self.recorded {
            // A recording doesn't say which form it was, and that only matters if there are several.
            other.forms.len() < 2 || seen[1].is_empty()
        } else {
            seen[0] == seen[1]
        }
    }

    /// Write the placeholder instead of the path. Adds the forms it found to `seen`.
    pub(super) fn apply<'a>(&self, bytes: &'a [u8], seen: &mut BTreeSet<usize>) -> Cow<'a, [u8]> {
        let Some(find) = &self.find else {
            return Cow::Borrowed(bytes);
        };
        find.replace_all(bytes, |found: &Captures<'_>| {
            let at = self
                .forms
                .iter()
                .position(|(form, _)| form.as_bytes() == &found[0]);
            seen.extend(at);
            at.map_or(&found[0], |i| self.forms[i].1.as_bytes())
                .to_vec()
        })
    }
}

/// Windows has more than one way to write a path, and JSON doubles its backslashes.
fn forms(plain: &str, windows: bool) -> Vec<String> {
    if !windows {
        return vec![plain.to_string()];
    }
    [plain.to_string(), format!(r"\\?\{plain}")]
        .into_iter()
        .flat_map(|p| [p.replace('\\', r"\\"), p.replace('\\', "/"), p])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(spelling: &Spelling, text: &str) -> (String, BTreeSet<usize>) {
        let mut seen = BTreeSet::new();
        let out = spelling.apply(text.as_bytes(), &mut seen).into_owned();
        (String::from_utf8(out).unwrap(), seen)
    }

    #[test]
    fn every_form_of_a_windows_path_reads_the_same() {
        let s = Spelling::with_forms(forms(r"C:\tmp\0\out", true), "{out}");
        let (plain, seen) = apply(&s, r"wrote C:\tmp\0\out\a.json");
        assert_eq!(plain, r"wrote {out}\a.json");
        let (verbatim, other) = apply(&s, r"wrote \\?\C:\tmp\0\out\a.json");
        assert_eq!(verbatim, plain);
        // The same text, and still known to be written in another way.
        assert_ne!(seen, other);
        assert_eq!(
            apply(&s, r#"{"path":"C:\\tmp\\0\\out"}"#).0,
            r#"{"path":"{out}"}"#
        );
        assert_eq!(apply(&s, "C:/tmp/0/out/a").0, "{out}/a");
        assert_eq!(apply(&s, "nothing here").1.len(), 0);
    }

    #[test]
    fn a_path_is_text_not_a_pattern() {
        let s = Spelling::with_forms(forms("/tmp/a.b/$1", false), "{out}");
        assert_eq!(
            apply(&s, "/tmp/a.b/$1/x /tmp/aXb/$1").0,
            "{out}/x /tmp/aXb/$1"
        );
        assert_eq!(apply(&Spelling::default(), "/tmp").0, "/tmp");
    }
}
