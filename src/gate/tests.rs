use super::project::message;
use super::tests_check::{Counts, count};
use super::*;

#[test]
fn counts_every_test_binary_and_doc_test() {
    let text = "running 2 tests\ntest result: ok. 2 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s\n\
                test result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s\n";
    let c = count(text);
    assert_eq!(
        c,
        Counts {
            passed: 5,
            failed: 1,
            ignored: 1
        }
    );
    assert_eq!(c.run(), 6, "an ignored test did not run");
}

#[test]
fn counts_nothing_from_a_build_that_failed() {
    assert_eq!(
        count("error[E0425]: cannot find value `x`"),
        Counts::default()
    );
}

#[test]
fn a_problem_keeps_its_text_when_the_line_moves() {
    let a = message("src/main.rs:12:5: error[E0425]: cannot find value `x` in this scope");
    let b = message("src/main.rs:40:9: error[E0425]: cannot find value `x` in this scope");
    assert_eq!(a, b);
    assert_eq!(message("error: linking failed"), "error: linking failed");
}

fn check(id: &'static str, status: Status, facts: &[&str]) -> Check {
    let mut c = Check::pass(id, "reason");
    c.status = status;
    c.facts = facts.iter().map(|f| f.to_string()).collect();
    c
}

#[test]
fn the_fingerprint_is_the_problem_not_the_attempt() {
    let one = [check("diff", Status::Fail, &["failure a", "failure b"])];
    let again = [
        check("guard", Status::Pass, &[]),
        check("diff", Status::Fail, &["failure b", "failure a"]),
    ];
    assert_eq!(fingerprint::of(&one), fingerprint::of(&again));
    let other = [check("diff", Status::Fail, &["failure c"])];
    assert_ne!(fingerprint::of(&one), fingerprint::of(&other));
}

#[test]
fn only_a_pass_or_a_declared_skip_lets_the_gate_through() {
    assert!(Status::Fail.blocks());
    assert!(
        Status::NotChecked.blocks(),
        "a check that did not look is no pass"
    );
    assert!(!Status::Pass.blocks());
    assert!(!Status::NotApplicable.blocks());
}

#[test]
fn look_first_names_at_most_three_failing_checks_with_what_to_do() {
    let mut a = check("guard", Status::Fail, &[]);
    a.fix = Some("undo it".into());
    let checks = [
        check("sources", Status::Pass, &[]),
        a,
        check("build", Status::Fail, &[]),
        check("diff", Status::NotChecked, &[]),
        check("audit", Status::Fail, &[]),
    ];
    let first = look_first(&checks);
    assert_eq!(first.len(), 3);
    assert_eq!(first[0], "guard: undo it");
    assert_eq!(first[1], "build: reason");
}

#[test]
fn the_report_stays_short_when_details_are_long() {
    let long = "x".repeat(400);
    let c = Check::fail("diff", long.clone()).details((0..20).map(|i| format!("{i} {long}")));
    assert_eq!(c.details.len(), 4);
    let r = Report {
        passed: false,
        exit: 1,
        base: "main".into(),
        checks: vec![c],
        fingerprint: "abc".into(),
        look_first: vec![],
        seed: None,
        replay: String::new(),
        caveats: vec![],
        container: None,
        recorded: None,
        not_in_use: None,
        unit: None,
    };
    assert!(text(&r).lines().all(|l| l.chars().count() < 200));
}

#[test]
fn a_difference_far_into_a_line_stays_in_view() {
    let line = |at: usize, c: char| format!("{}{c}{}", "a".repeat(at), "b".repeat(300));
    for at in [0, 79, 80, 145, 1000] {
        let example = Example {
            case: "corpus/long.txt".into(),
            args: Some("-x".repeat(300)),
            problems: vec!["stdout differs at line 1".into()],
            first_diff: Some(crate::diff::FirstDiff {
                stream: "stdout".into(),
                line: 1,
                offset: None,
                path: None,
                why: None,
                old: line(at, 'O'),
                new: line(at, 'N'),
            }),
            ..Example::default()
        };
        let mut report = failing(None);
        report.checks = vec![
            Check::fail("diff", "1 of 1 cases differ")
                .details(["stdout: text".to_string()])
                .examples([example]),
        ];
        let shown = text(&report);
        let side = |who: &str, c: char| shown.lines().any(|l| l.contains(who) && l.contains(c));
        assert!(side("old: ", 'O') && side("new: ", 'N'), "{at}: {shown}");
        assert!(shown.lines().all(|l| l.chars().count() < 200), "{shown}");
    }
}

fn failing(unit: Option<crate::next::Note>) -> Report {
    Report {
        passed: false,
        exit: 1,
        base: "main".into(),
        checks: vec![check("diff", Status::Fail, &[])],
        fingerprint: "abc".into(),
        look_first: vec![],
        seed: None,
        replay: String::new(),
        caveats: vec![],
        container: None,
        recorded: None,
        not_in_use: None,
        unit,
    }
}

fn note(repeats: u32) -> crate::next::Note {
    crate::next::Note {
        unit: "a".into(),
        status: crate::next::Status::Porting,
        attempts: repeats,
        repeats,
        advice: String::new(),
    }
}

#[test]
fn the_same_fingerprint_is_mentioned_only_when_it_repeated() {
    assert!(!text(&failing(None)).contains("same fingerprint"));
    assert!(!text(&failing(Some(note(1)))).contains("same fingerprint"));
    assert!(text(&failing(Some(note(2)))).contains("same fingerprint"));
}

#[test]
fn zero_tests_at_both_ends_pass_but_say_nothing_was_protected() {
    use super::tests_check::compare;
    let none = Counts::default();
    let c = compare(&none, &none);
    assert_eq!(c.status, Status::Pass);
    assert!(c.reason.contains("NOTHING WAS PROTECTED") && c.reason.contains("no test ran"));
    let some = Counts {
        passed: 2,
        failed: 0,
        ignored: 0,
    };
    assert!(compare(&some, &some).reason.contains("2 test(s) run"));
}
