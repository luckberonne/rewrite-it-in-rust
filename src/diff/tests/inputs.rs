//! Programs that edit their input in place.
#![cfg(unix)]

use super::files::Project;
use super::*;
use regex::bytes::Regex;
use std::os::unix::fs::{PermissionsExt, symlink};

const INPUT: &str = "one\ntwo\nthree\n";

/// `sed -i`, which macOS spells in another way: it puts a new file in the place of the old one.
fn in_place(script: &str) -> String {
    format!("sed {script} {{}} > {{}}.new; mv -f {{}}.new {{}}")
}

/// The corpus is the same file it was, with the same date.
fn assert_intact(p: &Project, before: &std::fs::Metadata) {
    let path = p.dir.join("corpus/a.txt");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), INPUT);
    let now = std::fs::metadata(&path).unwrap();
    assert_eq!(now.modified().unwrap(), before.modified().unwrap());
    assert_eq!(now.permissions(), before.permissions());
}

fn metadata(p: &Project) -> std::fs::Metadata {
    std::fs::metadata(p.dir.join("corpus/a.txt")).unwrap()
}

#[test]
fn every_run_starts_from_the_original_input() {
    // Not idempotent: on an input already edited, the same command gives another answer.
    let cmd = &(in_place("s/o/oo/") + "; cat {}");
    let mut p = Project::new("inplace", cmd, cmd);
    p.opts.runs = 3;
    let before = metadata(&p);
    let r = p.report();
    assert_eq!((r.matched, r.comparison.inexact), (1, 0), "{r:?}");
    let files = r.files.as_ref().unwrap();
    assert_eq!((files.compared, files.edited_inputs), (1, 1));
    assert_eq!(
        r.comparison.text(),
        "exit code, stdout and files, byte for byte"
    );
    assert!(markdown(&r, 5).contains("in 1 the programs edit the input"));
    assert!(r.changed_inputs.is_empty() && r.uncompared_files.is_empty());
    assert_intact(&p, &before);
}

#[test]
fn an_edited_input_is_an_output() {
    // Idempotent: the port finds the work done if it reads what the original left.
    for (new, problem) in [
        ("true {}", "differs at line 1"),
        (&in_place("s/one/2/")[..], "differs at line 1"),
        ("rm {}", "is missing in new (a file in old)"),
        (
            &(in_place("s/one/1/") + "; chmod 600 {}")[..],
            "has permissions",
        ),
        (
            "rm {}; mkdir {}; touch {}/x",
            "is a file in old, a directory in new",
        ),
        (
            "rm {}; ln -s /etc/passwd {}",
            "is a file in old, a symbolic link in new",
        ),
    ] {
        let p = Project::new("edited", &in_place("s/one/1/"), new);
        let before = metadata(&p);
        let r = p.report();
        assert_eq!(r.failed, 1, "{new}: {r:?}");
        assert_eq!(r.comparison.streams, ["stdout", "files"]);
        let text = &r.cases[0].problems[0];
        assert!(
            text.starts_with("`{}` (the input, edited in place)"),
            "{text}"
        );
        assert!(text.contains(problem), "{new}: {text}");
        assert_intact(&p, &before);
    }
}

#[test]
fn edits_follow_the_rules_of_the_contract() {
    let mut p = Project::new("rules", "echo at 1 >> {}", "echo at 2 >> {}");
    assert_eq!(p.report().failed, 1);
    p.opts.replace = vec![(Regex::new(r"at \d").unwrap(), "<at>".into()).into()];
    let r = p.report();
    assert_eq!((r.matched, r.comparison.inexact), (1, 1), "{r:?}");
    assert_eq!(r.comparison.planted_files.as_ref().unwrap().cases, 1);
    p.opts.replace.clear();
    let r = p.ignore(&["*.txt"]).report();
    assert_eq!(r.matched, 1);
    assert!(r.comparison.text().contains("ignore `*.txt` (1)"), "{r:?}");
}

#[test]
fn inputs_behind_a_link_or_read_only_are_put_back() {
    let edit = in_place("s/one/1/");
    let p = Project::new("link", &edit, &edit);
    let link = p.dir.join("corpus/a.txt");
    let real = p.dir.join("real.txt");
    std::fs::rename(&link, &real).unwrap();
    symlink("../real.txt", &link).unwrap();
    std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o444)).unwrap();
    let before = metadata(&p);
    // `mv` replaces the link by a file; a redirection writes through it.
    assert_eq!(p.report().matched, 1);
    assert_eq!(
        std::fs::read_link(&link).unwrap(),
        PathBuf::from("../real.txt")
    );
    assert_intact(&p, &before);
    let through = "chmod 644 {}; echo x >> {}";
    let r = run(&DiffOptions {
        old: through.into(),
        new: through.into(),
        ..p.opts.clone()
    })
    .unwrap();
    assert_eq!(r.matched, 1, "{r:?}");
    assert_intact(&p, &before);
}

/// One program edits the file behind the link and the other leaves it alone: the contents differ,
/// not the kind of file.
#[test]
fn an_input_behind_a_link_is_the_file() {
    let p = Project::new("behind", "echo x >> {}", "true {}");
    let link = p.dir.join("corpus/a.txt");
    std::fs::rename(&link, p.dir.join("real.txt")).unwrap();
    symlink("../real.txt", &link).unwrap();
    let text = &p.report().cases[0].problems[0];
    assert!(text.ends_with("differs at line 4"), "{text}");
}

#[test]
fn an_input_that_cannot_be_put_back_fails() {
    let p = Project::new("large", "echo x >> {}", "echo x >> {}");
    let file = std::fs::File::create(p.dir.join("corpus/a.txt")).unwrap();
    file.set_len(65 * 1024 * 1024).unwrap();
    let r = p.report();
    assert_eq!(r.failed, 1);
    let text = &r.cases[0].problems[0];
    assert!(
        text.contains("it can't be put back (it is over 64 MiB)"),
        "{text}"
    );
}

#[test]
fn programs_still_see_the_files_next_to_their_input() {
    let p = Project::new(
        "next",
        "cat $(dirname {})/b.h",
        "cat $(dirname {})/b.h | tr a-z A-Z",
    );
    std::fs::write(p.dir.join("corpus/b.h"), "define\n").unwrap();
    let r = p.report();
    assert_eq!(r.failed, 2, "{r:?}");
    assert_eq!(r.cases[0].first_diff.as_ref().unwrap().old, "define");
}

#[test]
fn says_when_a_program_changes_the_input_of_another_case() {
    let cmd = "cat {}; echo more >> corpus/b.txt";
    let mut p = Project::new("other", cmd, cmd);
    std::fs::write(p.dir.join("corpus/b.txt"), "x\n").unwrap();
    p.opts.inputs = vec!["corpus/a.txt".into()];
    p.opts.cases = vec![CaseSpec {
        name: "piped".into(),
        stdin: Some("corpus/b.txt".into()),
        ..CaseSpec::default()
    }];
    let r = p.report();
    assert_eq!(r.changed_inputs, ["corpus/b.txt"], "{r:?}");
    assert!(markdown(&r, 5).contains("changed files that other runs read: `corpus/b.txt`"));
}

#[test]
fn generated_inputs_are_put_back_too() {
    let cmd = &(in_place("s/o/oo/") + "; cat {}");
    let mut p = Project::new("fuzz-inplace", cmd, cmd);
    p.opts.fuzz = 20;
    p.opts.seed = Some(3);
    let r = p.report();
    assert_eq!(r.failed, 0, "{r:?}");
}

/// The advice the report gave before files could be compared.
#[test]
fn a_file_shared_by_both_programs_is_no_proof() {
    let p = Project::new(
        "shared",
        "cp {} out.txt && cat out.txt",
        "true {} out.txt && cat out.txt",
    );
    let r = p.report();
    let md = markdown(&r, 5);
    assert!(
        md.contains("⚠️") && md.contains("see what the one before it left"),
        "{md}"
    );
    assert!(!ONLY_EXIT_CODES.contains("cat ") && ONLY_EXIT_CODES.contains("{out}"));
    let r = Project::new(
        "own",
        "cp {} {out}/o && cat {out}/o",
        "true {} && cat {out}/o",
    )
    .report();
    assert_eq!(r.failed, 1, "{r:?}");
}

/// The directory is gone too, so there is nowhere to put the input back.
#[test]
fn an_input_that_cannot_be_written_is_kept_elsewhere() {
    let p = Project::new("gone", "rm -r $(dirname {})", "true {}");
    let r = p.report();
    assert_eq!(r.failed, 1);
    let problems = r.cases[0].problems.join("\n");
    let copy = problems.split("the original is in ").nth(1).unwrap();
    let copy = PathBuf::from(copy.split("): let").next().unwrap());
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), INPUT);
    std::fs::remove_dir_all(copy.parent().unwrap()).unwrap();
}
