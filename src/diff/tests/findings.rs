//! Shrinking real programs: what is saved, what is not, and that it fails for the same reason.

use super::{run, scratch};
use crate::diff::*;
use std::path::Path;
use std::time::Instant;

fn options(dir: &Path, old: &str, new: &str, fuzz: usize) -> DiffOptions {
    DiffOptions {
        old: old.into(),
        new: new.into(),
        inputs: vec!["corpus".into()],
        dir: Some(dir.to_path_buf()),
        runs: 1,
        fuzz,
        seed: Some(3),
        ..DiffOptions::default()
    }
}

/// A project with a 40 KB corpus file that has `needle` in the middle.
fn project(name: &str, needle: &str) -> PathBuf {
    let dir = scratch(name);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    let line = |i: usize| format!("{i:04} the quick brown fox, jumps over {} dogs\n", i * 7);
    let mut text: String = (0..500).map(line).collect();
    text.push_str(needle);
    text.extend((500..1000).map(line));
    assert!(text.len() > 40_000);
    std::fs::write(dir.join("corpus/big.txt"), text).unwrap();
    dir
}

fn fuzzed(r: &DiffReport) -> Vec<&CaseResult> {
    let failing = r.failing();
    failing.into_iter().filter(|c| c.fuzz.is_some()).collect()
}

fn saved(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut all: Vec<_> = std::fs::read_dir(dir.join(FINDINGS))
        .map(|d| d.flatten().collect())
        .unwrap_or_default();
    all.sort_by_key(std::fs::DirEntry::path);
    all.iter()
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name, std::fs::read(e.path()).unwrap())
        })
        .collect()
}

#[test]
fn a_big_input_ends_as_the_bytes_that_matter() {
    let dir = project("shrink-big", "a naïve line\n");
    let opts = options(&dir, "cat {}", "LC_ALL=C sed s/ï/i/ {}", 12);
    let r = run(&opts).unwrap();
    let f = r.fuzz.as_ref().unwrap();
    assert!(f.failed >= 8 && f.kinds < f.failed, "{f:?}");
    let first = fuzzed(&r)[0];
    let z = first.fuzz.as_ref().unwrap();
    let s = z.shrunk.as_ref().expect("shrunk");
    assert_eq!(s.input.as_deref(), Some("\"ï\""), "{s:?}");
    assert!(s.from_bytes > 20_000 && s.to_bytes == 2 && s.stopped.is_none());
    assert!(s.runs < 100, "{} runs", s.runs);
    assert_eq!(s.first_diff.as_ref().unwrap().new, "i");
    let path = z.saved.as_ref().unwrap();
    assert_eq!(std::fs::read(dir.join(path)).unwrap(), "ï".as_bytes());
    // The rest of the kind is counted, not saved.
    let findings = saved(&dir);
    assert!(findings.len() < f.failed, "{findings:?}");
    assert!(findings.iter().all(|(name, _)| !name.ends_with(".part")));
    assert!(fuzzed(&r).iter().all(|c| {
        c.fuzz
            .as_ref()
            .is_some_and(|z| z.saved.is_some() || z.same_as.is_some())
    }));
    for report in [markdown(&r, 5), junit(&r)] {
        assert!(report.contains("to 2 bytes"), "{report}");
        assert!(report.contains("input: "), "{report}");
    }

    // The same seed gives the same result.
    let again = run(&opts).unwrap();
    assert_eq!(saved(&dir), findings);
    let runs = |r: &DiffReport| -> Vec<Option<usize>> {
        fuzzed(r)
            .iter()
            .map(|c| c.fuzz.as_ref()?.shrunk.as_ref().map(|s| s.runs))
            .collect()
    };
    assert_eq!(runs(&r), runs(&again));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn never_shrinks_into_another_failure() {
    // The port panics on `!`. It also fails, elsewhere in the code, on short inputs, the empty one
    // included, and prints something else for `?`.
    let dir = project("shrink-slide", "wow!\n");
    let new = "s=$(cat {}); case \"$s\" in \
        *'!'*) if [ ${#s} -gt 20 ]; then echo 'panicked at src/a.rs:1:1:' >&2; exit 101; fi;; esac; \
        [ ${#s} -gt 20 ] || { echo 'panicked at src/b.rs:2:2:' >&2; exit 101; }; cat {}";
    let r = run(&options(&dir, "cat {}", new, 12)).unwrap();
    let mut places = Vec::new();
    for c in fuzzed(&r) {
        let z = c.fuzz.as_ref().unwrap();
        let Some(s) = z.shrunk.as_ref().filter(|_| z.same_as.is_none()) else {
            continue;
        };
        let signature = z.signature.as_ref().unwrap();
        let data = std::fs::read(dir.join(z.saved.as_ref().unwrap())).unwrap();
        if signature.contains("src/a.rs:1:1") {
            assert_eq!(s.to_bytes, 21, "{s:?}");
            assert!(data.contains(&b'!'), "{s:?}");
            places.push('a');
        } else {
            assert!(signature.contains("src/b.rs:2:2"), "{signature}");
            assert_eq!(s.to_bytes, 0, "{s:?}");
            places.push('b');
        }
    }
    places.sort_unstable();
    assert_eq!(places, ['a', 'b'], "{r:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn no_shrink_saves_every_input_as_it_was() {
    let dir = project("shrink-off", "é\n");
    let mut opts = options(&dir, "cat {}", "LC_ALL=C sed s/é/e/ {}", 8);
    opts.shrink = false;
    let r = run(&opts).unwrap();
    let failing = fuzzed(&r);
    let findings = saved(&dir);
    assert_eq!(findings.len(), failing.len());
    for c in &failing {
        let z = c.fuzz.as_ref().unwrap();
        assert!(z.shrunk.is_none() && z.saved.is_some(), "{z:?}");
    }
    assert!(findings.iter().any(|(_, data)| data.len() > 20_000));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unstable_programs_are_not_shrunk() {
    let dir = project("shrink-unstable", "");
    // Fails once per input, the first time.
    let new =
        "k=seen-$(cksum < {} | tr ' ' -); if [ -e $k ]; then cat {}; else touch $k; echo no; fi";
    let mut opts = options(&dir, "cat {}", new, 3);
    opts.runs = 2;
    let r = run(&opts).unwrap();
    let failing = fuzzed(&r);
    assert!(!failing.is_empty() && r.has_unstable(), "{r:?}");
    let z = failing[0].fuzz.as_ref().unwrap();
    assert!(failing[0].unstable && z.shrunk.is_none(), "{z:?}");
    assert!(z.not_shrunk.as_ref().unwrap().contains("ran again"));
    assert!(
        saved(&dir).iter().any(|(_, data)| data.len() > 20_000),
        "saved as it was made"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_hang_is_found_without_waiting_for_the_whole_timeout() {
    let dir = project("shrink-hang", "/* never closed\n");
    let new = "if grep -q '/\\*' {}; then sleep 30; else cat {}; fi";
    // The empty input goes first, so take two.
    let mut opts = options(&dir, "cat {}", new, 2);
    opts.timeout = Duration::from_secs(2);
    let start = Instant::now();
    let r = run(&opts).unwrap();
    let failing = fuzzed(&r);
    let s = failing[0].fuzz.as_ref().unwrap().shrunk.as_ref();
    let s = s.unwrap_or_else(|| panic!("not shrunk: {r:?}"));
    assert_eq!(s.input.as_deref(), Some("\"/*\""), "{s:?}");
    assert!(s.problems[0].contains("timed out after 2.0s"), "{s:?}");
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn slow_is_not_a_hang() {
    // Slower than the short timeout for any input with an `x`; hangs only with `y` too.
    let dir = scratch("shrink-slow");
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "xy").unwrap();
    let new = "grep -q x {} && sleep 0.6; grep -q x {} && grep -q y {} && sleep 30; cat {}";
    let mut opts = options(&dir, "cat {}", new, 2);
    opts.timeout = Duration::from_secs(1);
    let r = run(&opts).unwrap();
    let hang = fuzzed(&r)
        .into_iter()
        .find_map(|c| c.fuzz.as_ref()?.shrunk.as_ref())
        .unwrap_or_else(|| panic!("not shrunk: {r:?}"));
    let input = hang.input.as_ref().unwrap();
    assert!(input.contains('x') && input.contains('y'), "{hang:?}");
    assert_eq!(hang.to_bytes, 2, "{hang:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn piped_inputs_and_missing_programs() {
    let dir = scratch("shrink-stdin");
    std::fs::write(dir.join("in.txt"), "one two three #four\nfive\n").unwrap();
    let mut opts = options(&dir, "sh -c cat --", "sh -c \"tr '#' '+'\" --", 20);
    opts.inputs = Vec::new();
    opts.cases = vec![CaseSpec {
        name: "piped".into(),
        args: "-x".into(),
        stdin: Some("in.txt".into()),
        ..CaseSpec::default()
    }];
    let r = run(&opts).unwrap();
    let z = fuzzed(&r)[0].fuzz.as_ref().unwrap();
    assert_eq!(z.shrunk.as_ref().unwrap().input.as_deref(), Some("\"#\""));

    // Nothing to learn from smaller inputs when the program isn't there.
    opts.new = "riir-no-such-program".into();
    let r = run(&opts).unwrap();
    let f = r.fuzz.as_ref().unwrap();
    assert_eq!((f.matched, f.kinds), (0, 1), "{f:?}");
    let z = fuzzed(&r)[0].fuzz.as_ref().unwrap();
    assert!(z.saved.is_none() && z.shrunk.is_none(), "{z:?}");
    assert!(f.findings.is_none(), "{f:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn shrinks_by_the_files_that_the_programs_write() {
    let dir = project("shrink-files", "a naïve line\n");
    let new = "LC_ALL=C sed s/ï/i/ {} > {out}/copy; echo done";
    let r = run(&options(&dir, "cp {} {out}/copy; echo done", new, 8)).unwrap();
    let z = fuzzed(&r)[0].fuzz.as_ref().unwrap();
    assert_eq!(
        z.signature.as_deref(),
        Some("both: exit 0; files: contents, non-ASCII text became text")
    );
    let s = z.shrunk.as_ref().expect("shrunk");
    assert_eq!(s.input.as_deref(), Some("\"ï\""), "{s:?}");
    assert!(s.problems[0].contains("{out}/copy"), "{s:?}");
    // Nothing of the hundreds of runs stays behind.
    let left: Vec<_> = std::fs::read_dir(dir.join(".riir"))
        .unwrap()
        .flatten()
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_signature_exists_exactly_when_a_case_fails() {
    let dir = scratch("shrink-signature");
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "a 1\nb 2\n").unwrap();
    let programs = [
        "cat {}",
        "tac {}",
        "true",
        "false",
        "kill -SEGV $$",
        "riir-no-such-program",
        "printf 'a 1\\nb 2'",
        "cat {}; echo oops >&2",
        "cat {}; exit 4",
        "cat {} > {out}/a",
        "tac {} > {out}/a",
        "cp {} {out}/b",
    ];
    for old in programs {
        for new in programs {
            if old.contains("{out}") != new.contains("{out}") {
                continue;
            }
            for compare_stderr in [false, true] {
                let mut opts = options(&dir, old, new, 0);
                opts.compare_stderr = compare_stderr;
                let case = CaseSpec {
                    name: "a".into(),
                    input: Some("corpus/a.txt".into()),
                    ..CaseSpec::default()
                };
                let files = Files::new(&opts, std::slice::from_ref(&case)).unwrap();
                let ran = run_case(&case, 0, 1, &opts, &files, None);
                let written = files.judge(&ran, &opts);
                let (problems, _) = compare::problems(&ran, &written, &opts);
                let signature = Signature::of(&ran, &written, &opts);
                assert_eq!(
                    problems.is_empty(),
                    signature.is_none(),
                    "{old} vs {new}: {problems:?} {signature:?}"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Interrupting a long run must not lose what it found. The port looks at what is saved each time
/// it runs: from the first failing input on, there is something, and shrinking has not started.
#[test]
fn a_failing_input_is_saved_before_the_next_one_runs() {
    for shrink in [true, false] {
        let dir = project(&format!("shrink-early-{shrink}"), "");
        std::fs::write(dir.join("corpus/big.txt"), "a line\nand another\n").unwrap();
        let look = "ls .riir/findings 2> /dev/null | wc -l >> seen; echo wrong; cat {}";
        let mut opts = options(&dir, "cat {}", look, 6);
        opts.shrink = shrink;
        let r = run(&opts).unwrap();
        assert_eq!(r.fuzz.as_ref().unwrap().failed, 6, "{r:?}");
        let seen = std::fs::read_to_string(dir.join("seen")).unwrap();
        let seen: Vec<usize> = seen.lines().map(|n| n.trim().parse().unwrap()).collect();
        // The corpus file, then the six generated ones.
        assert_eq!(seen[..2], [0, 0]);
        assert!(seen[2..7].iter().all(|n| *n > 0), "{seen:?}");
        if !shrink {
            assert_eq!(seen[1..7], [0, 1, 2, 3, 4, 5]);
        }
        // What is left is what the report names, and nothing else.
        let named = fuzzed(&r)
            .iter()
            .filter(|c| c.fuzz.as_ref().unwrap().saved.is_some())
            .count();
        assert_eq!(saved(&dir).len(), named);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
