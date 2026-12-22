//! Comparing the files the programs write.
#![cfg(unix)]

use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A project with one input, and commands that see it as `{}`.
pub(super) struct Project {
    pub(super) dir: PathBuf,
    pub(super) opts: DiffOptions,
}

impl Project {
    pub(super) fn new(name: &str, old: &str, new: &str) -> Self {
        // Tests run at the same time, and some make many projects.
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = scratch(&format!("files-{name}-{n}"));
        std::fs::create_dir(dir.join("corpus")).unwrap();
        std::fs::write(dir.join("corpus/a.txt"), "one\ntwo\nthree\n").unwrap();
        let opts = DiffOptions {
            old: old.into(),
            new: new.into(),
            inputs: vec!["corpus".into()],
            dir: Some(dir.clone()),
            runs: 1,
            timeout: Duration::from_secs(5),
            ..DiffOptions::default()
        };
        Project { dir, opts }
    }

    fn compare(mut self, paths: &[&str]) -> Self {
        self.opts.files.compare = paths.iter().map(PathBuf::from).collect();
        self
    }

    pub(super) fn ignore(mut self, patterns: &[&str]) -> Self {
        self.opts.files.ignore = patterns.iter().map(|p| Ignore::new(p).unwrap()).collect();
        self
    }

    pub(super) fn report(&self) -> DiffReport {
        run(&self.opts).unwrap()
    }

    fn error(&self) -> String {
        format!("{:#}", run(&self.opts).unwrap_err())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = tree::remove(&self.dir);
    }
}

/// The problems of the only case.
fn problems(old: &str, new: &str) -> Vec<String> {
    let r = Project::new("problems", old, new).report();
    assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
    r.cases[0].problems.clone()
}

#[test]
fn a_wrong_file_is_a_difference_even_when_the_output_is_right() {
    let p = Project::new(
        "wrong",
        "cat {} > {out}/out.json; echo done",
        "sed s/two/2/ {} > {out}/out.json; echo done",
    );
    let r = p.report();
    assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
    let case = &r.cases[0];
    assert_eq!(case.problems, ["`{out}/out.json` differs at line 2"]);
    let first = case.first_diff.as_ref().unwrap();
    assert_eq!((first.old.as_str(), first.new.as_str()), ("two", "2"));
    assert_eq!(first.stream, "file {out}/out.json");
    assert_eq!(case.files[0].problem, FileProblem::Content);
    for report in [markdown(&r, 5), junit(&r)] {
        assert!(
            report.contains("`{out}/out.json` differs at line 2"),
            "{report}"
        );
        assert!(report.contains("old: two\n"), "{report}");
    }

    let same = Project::new("right", "cat {} > {out}/o", "cat < {} > {out}/o").report();
    assert_eq!((same.matched, same.only_exit_codes), (1, false), "{same:?}");
    let files = same.files.as_ref().unwrap();
    assert_eq!((files.compared, files.cases, files.ignored), (1, 1, 0));
    assert_eq!(
        same.comparison.text(),
        "exit code, stdout and files, byte for byte"
    );
    assert!(markdown(&same, 5).contains("✅"));
}

#[test]
fn says_what_is_missing_extra_or_of_another_kind() {
    let nothing = "true {out}";
    assert_eq!(
        problems("echo x > {out}/a", nothing),
        ["`{out}/a` is missing in new (a file in old)"]
    );
    assert_eq!(
        problems(nothing, "echo x > {out}/a"),
        ["`{out}/a` is only in new (a file)"]
    );
    // One line for a whole directory; empty ones count.
    assert_eq!(
        problems("mkdir {out}/d; touch {out}/d/a {out}/d/b", nothing),
        ["`{out}/d` is missing in new (a directory in old)"]
    );
    assert_eq!(
        problems("mkdir -p {out}/d/empty", "mkdir {out}/d"),
        ["`{out}/d/empty` is missing in new (a directory in old)"]
    );
    assert_eq!(
        problems("mkdir {out}/a; touch {out}/a/b", "echo x > {out}/a"),
        ["`{out}/a` is a directory in old, a file in new"]
    );
    // Names that differ only in case are two files, whatever the file system thinks.
    assert_eq!(problems("echo x > {out}/A", "echo x > {out}/a").len(), 2);
}

#[test]
fn compares_permissions_unless_told_not_to() {
    let mut p = Project::new(
        "mode",
        "cat {} > {out}/key; chmod 600 {out}/key",
        "cat {} > {out}/key; chmod 644 {out}/key",
    );
    let r = p.report();
    assert_eq!(
        r.cases[0].problems,
        ["`{out}/key` has permissions 600 in old, 644 in new"]
    );
    p.opts.files.ignore_permissions = true;
    let r = p.report();
    assert_eq!((r.matched, r.comparison.inexact), (1, 1));
    assert!(
        r.comparison.text().contains("ignore_permissions (1)"),
        "{r:?}"
    );
}

#[test]
fn links_are_compared_and_never_followed() {
    assert_eq!(
        problems("ln -s /etc/passwd {out}/l", "ln -s /etc/group {out}/l"),
        ["`{out}/l` points to `/etc/passwd` in old, `/etc/group` in new"]
    );
    assert_eq!(
        problems(
            "echo x > {out}/a",
            "echo x > a-copy; ln -s \"$PWD/a-copy\" {out}/a"
        ),
        ["`{out}/a` is a file in old, a symbolic link in new"]
    );
    // A link to a directory full of files, and one that goes around in circles.
    let cmd = "ln -s / {out}/root; ln -s . {out}/loop";
    let r = Project::new("links", cmd, cmd).report();
    assert_eq!((r.matched, r.files.unwrap().compared), (1, 2));

    // A program that puts a link where `{out}` was must not get what it points to deleted.
    let p = Project::new("escape", "", "");
    let precious = p.dir.join("precious");
    std::fs::create_dir(&precious).unwrap();
    std::fs::write(precious.join("a"), "x").unwrap();
    let cmd = format!("rmdir {{out}}; ln -s '{}' {{out}}", precious.display());
    let r = run(&DiffOptions {
        old: cmd.clone(),
        new: cmd,
        ..p.opts.clone()
    })
    .unwrap();
    assert_eq!((r.matched, r.files.unwrap().compared), (1, 1));
    assert!(precious.join("a").is_file());
}

#[test]
fn a_pipe_is_not_opened() {
    let r = Project::new("pipe", "mkfifo {out}/p", "mkfifo {out}/p").report();
    assert_eq!(r.matched, 1, "{r:?}");
    assert_eq!(
        problems("mkfifo {out}/p", "touch {out}/p"),
        ["`{out}/p` is a pipe in old, a file in new"]
    );
}

#[test]
fn what_cannot_be_read_is_never_a_match() {
    let cmd = "echo x > {out}/a; chmod 0 {out}/a";
    let p = Project::new("unreadable", cmd, cmd);
    let probe = p.dir.join("probe");
    std::fs::write(&probe, "x").unwrap();
    std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&probe).is_ok() {
        return; // Running as root: permissions don't apply, nothing to test.
    }
    let r = p.report();
    assert_eq!(r.failed, 1, "{r:?}");
    assert!(
        r.cases[0].problems[0].contains("can't be read in old"),
        "{r:?}"
    );
    let cmd = "mkdir {out}/d; touch {out}/d/a; chmod 0 {out}/d";
    let r = Project::new("unlistable", cmd, cmd).report();
    assert_eq!(r.failed, 1, "{r:?}");
    assert_eq!(r.cases[0].files[0].problem, FileProblem::Unreadable);
}

#[test]
fn binary_files_have_to_be_identical() {
    let mut p = Project::new(
        "binary",
        r"printf '\000\001 1.0000001 x' > {out}/a.bin",
        r"printf '\000\001 1.0000002 xy' > {out}/a.bin",
    );
    // Rules are for text: a tolerance must not hide a changed byte in an image.
    p.opts.float_tolerance = Some(1e-3);
    let r = p.report();
    assert_eq!(
        r.cases[0].problems,
        [
            "`{out}/a.bin` differs at offset 11: `31 20 78` in old, `32 20 78 79` in new (binary, 14 and 15 bytes)"
        ]
    );
    assert_eq!(
        problems(r"printf '\000a' > {out}/a", r"printf '\000' > {out}/a"),
        [
            "`{out}/a` differs at offset 1: `61` in old, `<end of file>` in new (binary, 2 and 1 bytes)"
        ]
    );
}

#[test]
fn text_files_follow_the_rules_of_the_contract() {
    let mut p = Project::new(
        "rules",
        "echo at 10:30 pi 3.14159 > {out}/a; echo ok",
        "echo at 10:31 pi 3.14160 > {out}/a; echo ok",
    );
    assert_eq!(p.report().failed, 1);
    p.opts.replace = vec![(Regex::new(r"\d+:\d+").unwrap(), "<time>".into())];
    p.opts.float_tolerance = Some(1e-3);
    let r = p.report();
    assert_eq!((r.matched, r.comparison.inexact), (1, 1), "{r:?}");
    let needed: Vec<usize> = r.comparison.rules.iter().map(|r| r.needed_by).collect();
    assert_eq!(needed, [1, 1]);
    let planted = r.comparison.planted_files.as_ref().unwrap();
    assert!(planted.cases == 1 && planted.noticed > 0, "{planted:?}");

    // Stdout is still compared, but the mask hides the whole file.
    p.opts.replace = vec![(Regex::new(".*:.*").unwrap(), "<masked>".into())];
    let r = p.report();
    assert_eq!(r.matched, 1);
    assert!(r.comparison.all_blind(), "{r:?}");
    assert_eq!(
        r.comparison.planted_files.as_ref().unwrap().blind,
        ["corpus/a.txt (`{out}/a`)"]
    );
    assert!(markdown(&r, 5).contains("⚠️"));
}

#[test]
fn large_files_are_compared_in_pieces() {
    let size = exec::MAX_OUTPUT + 100;
    let write =
        |last: &str| format!("head -c {size} /dev/zero > {{out}}/a; printf '{last}' >> {{out}}/a");
    let r = Project::new("large", &write("x"), &write("x")).report();
    assert_eq!(r.matched, 1, "{r:?}");
    let text = &problems(&write("x"), &write("y"))[0];
    assert!(
        text.contains(&format!("differs at offset {size}, line 1")),
        "{text}"
    );
    assert!(text.contains("byte for byte"), "{text}");
}

#[test]
fn ignored_files_are_counted() {
    let p = Project::new(
        "ignore",
        "cat {} > {out}/a; echo 1 > {out}/x.log; mkdir {out}/tmp; echo 1 > {out}/tmp/t",
        "cat {} > {out}/a; echo 2 > {out}/x.log",
    )
    .ignore(&["*.log", "tmp/", "unused"]);
    let r = p.report();
    assert_eq!((r.matched, r.comparison.inexact), (1, 1), "{r:?}");
    let files = r.files.as_ref().unwrap();
    assert_eq!((files.compared, files.ignored), (1, 2));
    let needed: Vec<usize> = r.comparison.rules.iter().map(|r| r.needed_by).collect();
    assert_eq!(needed, [1, 1, 0], "{:?}", r.comparison.rules);
    assert!(markdown(&r, 5).contains("ignore `*.log` (1)"));

    // Ignoring everything compares nothing.
    let r = Project::new("ignore-all", "echo 1 > {out}/a", "echo 2 > {out}/a")
        .ignore(&["*"])
        .report();
    assert_eq!(r.failed, 1, "{r:?}");
    let failing = r.cases.iter().find(|c| !c.ok).unwrap();
    assert!(failing.problems[0].contains("no case wrote anything to compare"));
    assert!(Ignore::new("").is_err() && Ignore::new("# x").is_err() && Ignore::new("!x").is_err());
}

#[test]
fn files_that_nobody_writes_fail() {
    let r = Project::new("nobody", "cat {}; true {out}", "cat {}; true {out}").report();
    assert_eq!((r.matched, r.failed, r.total), (1, 1, 2), "{r:?}");
    let p = Project::new("typo", "cat {} > out.json", "cat {} > out.json").compare(&["out.jsn"]);
    let r = p.report();
    assert_eq!(r.failed, 1, "{r:?}");
    let failing = r.cases.iter().find(|c| !c.ok).unwrap();
    assert!(
        failing.problems[0].contains("no case wrote `out.jsn`"),
        "{r:?}"
    );
    assert_eq!(r.uncompared_files, ["out.json"]);
    assert!(junit(&r).contains("failures=\"1\""));

    // A run of some of the cases can't tell, and is never a full one.
    let mut some = p.opts.clone();
    some.cases = vec![CaseSpec {
        name: "other".into(),
        ..CaseSpec::default()
    }];
    some.select.cases = vec!["other".into()];
    let r = run(&some).unwrap();
    assert!(r.failed == 0 && !r.passed(), "{r:?}");

    // An empty file proves as much as an empty stdout.
    let r = Project::new("empty", "touch {out}/a", "touch {out}/a").report();
    assert!(r.only_exit_codes && r.failed == 0, "{r:?}");
    let cmd = "nope {} > {out}/a 2> /dev/null; exit 3";
    let r = Project::new("fail", cmd, cmd).report();
    assert!(r.nothing_compared && r.failed == 1, "{r:?}");
}

#[test]
fn listed_files_are_compared_where_the_commands_run() {
    let p = Project::new(
        "listed",
        "cat {} > out.json; mkdir report; echo x > report/a",
        "cat {} > out.json; mkdir report; echo y > report/a",
    )
    .compare(&["out.json", "report"]);
    let r = p.report();
    assert_eq!(r.cases[0].problems, ["`report/a` differs at line 1"]);
    // Every run started without them, and nothing is left behind.
    let mut left: Vec<_> = std::fs::read_dir(&p.dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["corpus"]);
    assert!(r.uncompared_files.is_empty(), "{r:?}");

    // A port that only works because the original ran first.
    let r = Project::new("order", "cat {} > o", "test -e o || true")
        .compare(&["./o"])
        .report();
    assert_eq!(
        r.cases[0].problems,
        ["`o` is missing in new (a file in old)"]
    );
}

#[test]
fn listed_paths_are_checked_first() {
    let p = |paths: &[&str]| Project::new("check", "true", "true").compare(paths);
    assert!(p(&["corpus"]).error().contains("already there"));
    assert!(p(&["dist/a"]).error().contains("list `dist`"));
    for outside in ["../a", "/tmp/a", ".", ""] {
        let e = p(&[outside]).error();
        assert!(e.contains("inside the directory"), "{outside}: {e}");
    }
    assert!(p(&["a", "a/b"]).error().contains("inside the other"));
    let e = Project::new("one-sided", "tool {} {out}/a", "tool {}").error();
    assert!(e.contains("both programs need it"), "{e}");
    let e = Project::new("quoted", "tool '{out}/a'", "tool {out}/a").error();
    assert!(e.contains("don't put quotes around {out}"), "{e}");
}

#[test]
fn both_programs_get_the_same_path() {
    // The path is in the output, in a text file and in a binary one, and it is no difference.
    let cmd = r"echo {out}/a; echo {out} > {out}/a; printf '\000%s' {out} > {out}/b";
    let mut p = Project::new("path", cmd, cmd);
    p.opts.runs = 3;
    let r = p.report();
    assert_eq!((r.matched, r.comparison.inexact), (1, 0), "{r:?}");
    let r = Project::new(
        "path-diff",
        "echo at {out}/a; touch {out}/a",
        "echo in {out}/a; touch {out}/a",
    )
    .report();
    assert_eq!(r.cases[0].first_diff.as_ref().unwrap().old, "at {out}/a");
}

#[test]
fn a_file_that_changes_between_runs_is_reported() {
    let mut p = Project::new(
        "unstable",
        "cat {} > {out}/a",
        "cat {} > {out}/a; if [ -e .seen ]; then echo more >> {out}/a; fi; touch .seen",
    );
    p.opts.runs = 3;
    let r = p.report();
    assert!(r.has_unstable() && r.failed == 1, "{r:?}");
    assert_eq!(
        r.cases[0].problems,
        ["new changes between runs: `{out}/a` line 4 is `` on run 1, `more` on run 2"]
    );
}

#[test]
fn waits_for_the_processes_a_program_leaves_behind() {
    // They write after the program has exited, with nothing open that would tell.
    let late = |text: &str| {
        format!(
            "(sleep 0.3; echo {text} > {{out}}/late) > /dev/null 2>&1 < /dev/null & echo hi > {{out}}/now"
        )
    };
    let r = Project::new("late", &late("x"), &late("y")).report();
    assert_eq!(r.cases[0].problems, ["`{out}/late` differs at line 1"]);
    let mut p = Project::new(
        "never",
        &late("x"),
        "sleep 30 > /dev/null 2>&1 & echo hi > {out}/now",
    );
    p.opts.timeout = Duration::from_secs(1);
    let start = Instant::now();
    let r = p.report();
    assert!(
        r.cases[0].problems[0].contains("new left a process running"),
        "{r:?}"
    );
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn cleans_up_what_programs_lock() {
    let before = leftovers();
    let cmd = "mkdir -p {out}/d/e; touch {out}/d/e/f; chmod 500 {out}/d/e {out}/d {out}";
    let r = Project::new("locked", cmd, cmd).report();
    assert_eq!((r.failed, r.files.unwrap().compared), (0, 1));
    let cmd = "rm -r {out}; echo x > {out}";
    let r = Project::new("replaced", cmd, cmd).report();
    assert_eq!((r.failed, r.files.unwrap().compared), (0, 1));
    assert_eq!(
        problems("echo x > {out}/a", "rm -r {out}"),
        ["`{out}` is missing in new (a directory in old)"]
    );
    // Other tests run at the same time, but theirs go away too.
    let ours = |all: &[PathBuf]| all.iter().filter(|p| !before.contains(p)).count();
    let start = Instant::now();
    while ours(&leftovers()) > 0 && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(50));
    }
    let left: Vec<_> = leftovers()
        .into_iter()
        .filter(|p| !before.contains(p))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

/// The directories this process keeps in the temporary directory.
fn leftovers() -> Vec<PathBuf> {
    let prefix = format!("riir-files-{}-", std::process::id());
    std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&prefix))
        .map(|e| e.path())
        .collect()
}

#[test]
fn odd_names_are_shown_without_breaking_the_report() {
    use std::os::unix::ffi::OsStrExt;
    let show = |bytes: &[u8]| tree::show_path(Path::new(std::ffi::OsStr::from_bytes(bytes)));
    assert_eq!(show(b"a/b c"), "a/b c");
    assert_eq!(show(b"a\n\x1b[31m"), r"a\n\u{1b}[31m");
    assert_eq!(show(b"caf\xe9"), r"caf\xe9");
    if cfg!(target_os = "macos") {
        // Its file system only takes names that are valid UTF-8.
        return;
    }
    // Different names that would look the same after a lossy conversion.
    let r = Project::new(
        "names",
        r#"cat {} > {out}/"$(printf 'a\351')""#,
        r#"cat {} > {out}/"$(printf 'a\352')""#,
    )
    .report();
    assert_eq!(r.cases[0].files.len(), 2, "{r:?}");
}

#[test]
fn points_out_the_files_nobody_compares() {
    let p = Project::new(
        "watch",
        "cat {}; cat {} > out.json",
        "cat {}; echo {} > out.json",
    );
    let r = p.report();
    assert_eq!((r.matched, r.failed), (1, 0));
    assert_eq!(r.uncompared_files, ["out.json"]);
    let md = markdown(&r, 5);
    assert!(
        md.contains("⚠️") && md.contains("Not compared: `out.json`"),
        "{md}"
    );
    assert!(md.contains(r#"files = { compare = ["out.json"] }"#), "{md}");
    assert!(junit(&r).contains("Not compared: `out.json`"));

    // It is there the second time, and says so again. Until the contract speaks about it.
    std::fs::write(p.dir.join("out.json"), "older").unwrap();
    assert_eq!(p.report().uncompared_files, ["out.json"]);
    let p = p.ignore(&["/out.json"]);
    assert!(p.report().uncompared_files.is_empty());

    // Next to the input, and a new directory. Not caches, nor files nobody touched.
    let p = Project::new(
        "watch-more",
        "cat {} | tee {}.bak; mkdir -p dist __pycache__",
        "cat {}",
    );
    std::fs::write(p.dir.join("README"), "x").unwrap();
    assert_eq!(p.report().uncompared_files, ["dist", "corpus/a.txt.bak"]);
}

#[test]
fn fuzzed_cases_compare_files_too() {
    let mut p = Project::new("fuzz", "cat {} > {out}/a", "head -c 14 {} > {out}/a");
    p.opts.fuzz = 20;
    p.opts.seed = Some(1);
    let r = p.report();
    assert!(r.cases[0].ok && r.failed > 0, "{r:?}");
    let failing = r.cases.iter().find(|c| !c.ok).unwrap();
    assert!(failing.fuzz.as_ref().unwrap().saved.is_some());
    assert!(failing.problems[0].contains("`{out}/a`"), "{failing:?}");
}

#[test]
fn a_listing_does_not_follow_links_out() {
    let dir = scratch("files-listing");
    std::fs::create_dir(dir.join("t")).unwrap();
    symlink(&dir, dir.join("t/up")).unwrap();
    let mut tree = tree::Tree::default();
    tree.add(tree::Name::Listed("t".into()), dir.join("t"));
    let shown: Vec<String> = tree.entries.keys().map(tree::Name::show).collect();
    assert_eq!(shown, ["t", "t/up"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn files_next_to_out_are_not_lost() {
    assert_eq!(
        problems(
            "touch {out}/a; echo x > {out}.log",
            "touch {out}/a; echo y > {out}.log"
        ),
        ["`{out}.log` differs at line 1"]
    );
    assert_eq!(
        problems("touch {out}/a {out}/../b", "touch {out}/a"),
        ["`{out}/../b` is missing in new (a file in old)"]
    );
    let r = Project::new("beside", "cat {} > {out}.json", "cat {} > {out}.json").report();
    assert_eq!((r.matched, r.failed), (1, 0), "{r:?}");
    let patterns = Project::new(
        "beside-ignore",
        "echo x > {out}/a.log",
        "echo y > {out}/a.log; echo a > {out}/b",
    )
    .ignore(&["/a.log"]);
    assert_eq!(patterns.report().cases[0].files.len(), 1);
}

#[test]
fn a_case_can_send_its_files_to_out() {
    let mut p = Project::new("case", "sh write.sh", "sh write.sh");
    std::fs::write(p.dir.join("write.sh"), "echo \"$2\" > \"${TO:-$1}/a\"\n").unwrap();
    p.opts.inputs.clear();
    let case = |name: &str, args: &str, env: &[(&str, &str)]| CaseSpec {
        name: name.into(),
        args: args.into(),
        env: env
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        ..CaseSpec::default()
    };
    p.opts.cases = vec![
        case("args", "{out} x", &[]),
        case("env", "- y", &[("TO", "{out}")]),
    ];
    // For every case; the case with its own value keeps it.
    let every = DiffOptions {
        env: vec![("TO".into(), "{out}/..".into())],
        clean_env: true,
        ..p.opts.clone()
    };
    let r = run(&every).unwrap();
    assert_eq!(
        (r.matched, r.files.unwrap().compared),
        (2, 2),
        "{:?}",
        r.cases
    );
    let r = p.report();
    assert_eq!(
        (r.matched, r.files.unwrap().compared),
        (2, 2),
        "{:?}",
        r.cases
    );
}

/// A pinned entry is about one difference, and what is in the files is part of it.
#[test]
fn a_pinned_difference_includes_the_files() {
    let write = |text: &str| format!("printf '{text}' > {{out}}/a; echo done");
    let mut p = Project::new("pin", &write("one"), &write("two"));
    let accept = |difference: Option<String>| {
        vec![Accept {
            case: "corpus/a.txt".into(),
            reason: "known".into(),
            difference,
        }]
    };
    p.opts.accept = accept(None);
    let pin = p.report().cases[0].difference.clone();
    p.opts.accept = accept(pin);
    assert_eq!(p.report().accepted, 1);
    // Another text, another kind of file, a binary one, other permissions, and one more file.
    for new in [
        write("three"),
        "mkdir {out}/a; echo done".into(),
        write(r"\000\001"),
        write("two") + "; chmod 600 {out}/a",
        write("two") + "; touch {out}/b",
    ] {
        p.opts.new = new;
        let r = p.report();
        assert_eq!((r.accepted, r.failed), (0, 1), "{r:?}");
        let refused = r.cases[0].problems.last().unwrap();
        assert!(refused.contains("differs in another way"), "{refused}");
    }
    // Two binary files that differ after the same first bytes.
    let binary = |end: &str| write(&format!(r"\000{}{end}", "x".repeat(20)));
    p.opts.accept = accept(None);
    p.opts.new = binary("1");
    let one = p.report().cases[0].difference.clone();
    p.opts.new = binary("2");
    assert_ne!(one, p.report().cases[0].difference);
}

#[test]
fn a_file_nobody_can_read_is_never_accepted() {
    let mut p = Project::new(
        "pin-unreadable",
        "touch {out}/a",
        "touch {out}/a; chmod 0 {out}/a",
    );
    p.opts.accept = vec![Accept {
        case: "corpus/a.txt".into(),
        reason: "known".into(),
        difference: None,
    }];
    let r = p.report();
    // Root reads it anyway, and then only the permissions differ.
    if r.cases[0].files[0].problem == FileProblem::Unreadable {
        assert_eq!((r.accepted, r.failed), (0, 1), "{r:?}");
    }
}

#[test]
fn a_mask_for_the_files_is_not_unused() {
    let mut p = Project::new("mask", "echo at 1 > {out}/a", "echo at 2 > {out}/a");
    p.opts.replace = vec![
        (Regex::new(r"at \d").unwrap(), "<at>".into()),
        (Regex::new("typo").unwrap(), String::new()),
    ];
    let r = p.report();
    assert_eq!((r.matched, r.unused_replace), (1, vec!["typo".to_string()]));
}

/// What no case wrote is one more failure, next to the corpus. The counts of the cases that match
/// on an exit code go by position.
#[test]
fn an_unwritten_file_does_not_disturb_the_other_counts() {
    let cmd = "grep -q nothing {} && echo found";
    let mut p = Project::new("counts", cmd, cmd).compare(&["out.jsn"]);
    p.opts.cases = vec![CaseSpec {
        name: "prints".into(),
        args: "|| echo x".into(),
        input: Some("corpus/a.txt".into()),
        ..CaseSpec::default()
    }];
    (p.opts.fuzz, p.opts.seed) = (6, Some(1));
    let r = p.report();
    let fuzz = r.fuzz.as_ref().unwrap();
    let quiet = r.cases.iter().filter(|c| c.only_exit_code).count();
    assert_eq!((r.failed, r.matched), (1, 2 + fuzz.matched), "{r:?}");
    assert_eq!(r.exit_code_only.matches, quiet);
    assert_eq!(quiet, 1 + fuzz.only_exit_code);
}
