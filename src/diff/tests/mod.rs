mod files;
mod inputs;

use super::compare::{first_diff, normalize, same_line};
use super::speed::{judge, median};
use super::*;
#[cfg(unix)]
use regex::bytes::Regex;

#[cfg(unix)]
mod findings;
#[cfg(unix)]
use std::time::Instant;

#[test]
fn finds_first_difference() {
    let a = vec![b"x".to_vec(), b"y".to_vec()];
    let b = vec![b"x".to_vec()];
    let d = first_diff("stdout", &a, &b, None).unwrap();
    assert_eq!(d.line, 2);
    assert_eq!(d.new, "<end of output>");
    assert!(first_diff("stdout", &a, &a, None).is_none());
}

#[test]
fn trims_trailing_whitespace_when_asked() {
    assert_eq!(
        normalize(b"a  \r\nb\n\n", true),
        vec![b"a".to_vec(), b"b".to_vec()]
    );
    assert_eq!(normalize(b"a\n", false), vec![b"a".to_vec(), Vec::new()]);
}

#[cfg(unix)]
#[test]
fn detects_matches_and_mismatches() {
    let dir = std::env::temp_dir().join(format!("riir-diff-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
    std::fs::write(dir.join("b.txt"), "HELLO\n").unwrap();
    let opts = DiffOptions {
        old: "cat".into(),
        new: "tr 'A-Z' 'a-z' < {}".into(),
        inputs: vec![dir.clone()],
        compare_stderr: true,
        runs: 1,
        ..DiffOptions::default()
    };
    let r = run(&opts).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(r.total, 2);
    assert_eq!(r.matched, 1);
    let bad = r.cases.iter().find(|c| !c.ok).unwrap();
    assert!(bad.input.ends_with("b.txt"));
    assert_eq!(bad.first_diff.as_ref().unwrap().old, "HELLO");
}

#[cfg(unix)]
fn one_case(name: &str, file: &str, old: &str, new: &str, secs: u64) -> Result<DiffReport> {
    let dir = std::env::temp_dir().join(format!("riir-diff-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(file), "hello\n").unwrap();
    let report = run(&DiffOptions {
        old: old.into(),
        new: new.into(),
        inputs: vec![dir.clone()],
        timeout: Duration::from_secs(secs),
        ..DiffOptions::default()
    });
    std::fs::remove_dir_all(&dir).ok();
    report
}

#[cfg(unix)]
#[test]
fn never_reports_parity_for_broken_comparisons() {
    for (old, new) in [
        ("riir-no-such-program", "riir-no-such-other"),
        (r"printf '\377'", r"printf '\376'"),
        ("kill -SEGV $$", "kill -ABRT $$"),
        ("kill -SEGV $$", "kill -SEGV $$"),
    ] {
        let r = one_case("broken", "a.txt", old, new, 10).unwrap();
        assert_eq!(r.matched, 0, "{old} vs {new}");
        assert!(r.speedup.is_none());
    }
}

#[cfg(unix)]
#[test]
fn hostile_file_names_are_not_executed() {
    let marker = std::env::temp_dir().join(format!("riir-pwned-{}", std::process::id()));
    let name = format!("$(touch riir-pwned-{}).txt", std::process::id());
    let cmd = format!("cd {} && cat {{}}", std::env::temp_dir().display());
    let r = one_case("inject", &name, &cmd, &cmd, 10).unwrap();
    assert_eq!(r.matched, 1);
    assert!(!marker.exists());
    assert!(one_case("quoted", "a.txt", "cat \"{}\"", "cat {}", 10).is_err());
    assert!(one_case("quoted1", "a.txt", "cat {}", "cat '{}'", 10).is_err());
}

#[cfg(unix)]
#[test]
fn timeout_covers_background_children() {
    let start = Instant::now();
    let r = one_case("hang", "a.txt", "sleep 20 & echo hi", "sleep 20; true", 1).unwrap();
    assert_eq!(r.matched, 0);
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn claims_speed_only_beyond_the_noise() {
    let ms = Duration::from_millis;
    assert_eq!(judge(&[(ms(100), ms(20)); 3], 2), Speed::Faster);
    assert_eq!(judge(&[(ms(20), ms(100)); 3], 2), Speed::Slower);
    // One run proves nothing, rounds that disagree neither, nor do microseconds.
    assert_eq!(judge(&[(ms(100), ms(20))], 2), Speed::Inconclusive);
    let mixed = [(ms(100), ms(20)), (ms(90), ms(100))];
    assert_eq!(judge(&mixed, 2), Speed::Inconclusive);
    assert_eq!(judge(&[(ms(3), ms(2)); 3], 10), Speed::Inconclusive);
    assert_eq!(median(vec![ms(9), ms(1), ms(2)]), ms(2));
}

/// The claim: the same program twice is never called faster or slower. `judge` is where it is made,
/// and it does not depend on the machine: noise that the rounds do not share cannot decide.
#[test]
fn identical_programs_are_never_faster() {
    let ms = Duration::from_millis;
    for inputs in [1, 10, 100] {
        assert_eq!(judge(&[(ms(50), ms(50)); 3], inputs), Speed::Inconclusive);
    }
    // Noise that favours one side now and the other next time.
    let jitter = [(ms(90), ms(50)), (ms(50), ms(90)), (ms(60), ms(50))];
    assert_eq!(judge(&jitter, 10), Speed::Inconclusive);
}

/// The same through the whole run. A busy machine can slow one of two identical programs in every
/// round, so one quiet attempt out of many is all that is asked: it does not make the test flaky,
/// and a `judge` that called equal programs faster would fail it on every attempt.
#[cfg(unix)]
#[test]
fn identical_programs_run_end_to_end_are_not_faster() {
    let inconclusive = (0..20).any(|_| {
        let r = one_case("same", "a.txt", "cat", "cat", 10).unwrap();
        assert_eq!(r.runs, 3);
        r.speed == Some(Speed::Inconclusive)
    });
    assert!(inconclusive);
}

#[test]
fn tolerates_float_noise_only_when_asked() {
    assert!(same_line(b"pi = 3.14159", b"pi = 3.14160", Some(1e-5)));
    assert!(!same_line(b"pi = 3.14159", b"pi = 3.14160", None));
    assert!(!same_line(b"pi = 3.1", b"pi = 3.2", Some(1e-3)));
    // Absolute below 1, relative above.
    assert!(same_line(b"0.0000001", b"0", Some(1e-6)));
    assert!(same_line(b"1000000.0", b"1000000.5", Some(1e-6)));
    assert!(same_line(b"NaN inf", b"NaN inf", Some(0.1)));
    assert!(!same_line(b"total 3", b"count 3", Some(0.1)));
}

#[test]
fn float_tolerance_is_not_whitespace_tolerance() {
    let same = |a: &str, b: &str| same_line(a.as_bytes(), b.as_bytes(), Some(1e-3));
    // Without a number that changed, whitespace is part of the output.
    assert!(!same("    child: a  b", "child: a b"));
    assert!(!same("  x 1", "x 1"));
    assert!(!same("x 1 ", "x 1"));
    // Not even next to one, unless the columns explain it.
    assert!(!same("      - 0.1", "- 0.10001"));
    assert!(!same("        0.1", "0.10001"));
    assert!(!same("x 0.1\r", "x 0.10001"));
    // Right-aligned, left-aligned, and free-form text around a number that got longer.
    assert!(same("a     0.1 |", "a 0.10001 |"));
    assert!(same("0.1     | b", "0.10001 | b"));
    assert!(same("x=0.1 y=2", "x=0.10001 y=2"));
    assert!(!same("x=0.1  y=2", "x=0.10001 y=3"));
}

#[test]
fn float_tolerance_is_for_decimals() {
    let same = |a: &str, b: &str| same_line(a.as_bytes(), b.as_bytes(), Some(1e-6));
    assert!(!same("id=1000000001", "id=1000000002"));
    // Equal once parsed as f64.
    assert!(!same("9007199254740993", "9007199254740992"));
    assert!(!same("2024-01-02 0.5", "2024-01-03 0.5"));
    assert!(same("total 3", "total 3.0"));
    assert!(same("1e+16", "10000000000000000"));
    assert!(same("7 0.1", "7 0.10000001"));
}

#[test]
fn a_version_or_the_number_of_a_file_is_no_decimal() {
    let same = |a: &str, b: &str| same_line(a.as_bytes(), b.as_bytes(), Some(1e-6));
    assert!(!same("dump.202612310000", "dump.202612310001"));
    assert!(!same("1.2.3000001", "1.2.3000002"));
    assert!(!same("v1.10.0", "v1.1.0"));
    assert!(!same("1.20.3", "1.2.3"));
    assert!(!same("10.50.0.1", "10.5.0.1"));
    assert!(same("it is 0.50000001.", "it is 0.50000002."));
    assert!(same("0.5..0.70000001", "0.5..0.70000002"));
    assert!(same("x .50000001", "x .50000002"));
    assert!(same("(.50000001)", "(.50000002)"));
    for (a, b) in [
        ("0.50000001-0.70000001", "0.50000002-0.70000002"),
        ("0.5+0.70000001", "0.5+0.70000002"),
        ("Rs.1.50000001", "Rs.1.50000002"),
        ("approx.0.33333333", "approx.0.33333334"),
        ("wait...0.50000001...", "wait...0.50000002..."),
        ("2024-01-02 0.50000001", "2024-01-02 0.50000002"),
        ("1.50000001e-3", "1.50000002e-3"),
        ("0.50000001ms,0.70000001ms", "0.50000002ms,0.70000002ms"),
    ] {
        assert!(same(a, b), "{a}");
    }
    for (a, b) in [
        ("1.10.0..1.11.0", "1.1.0..1.11.0"),
        ("version.......1.10.0", "version.......1.1.0"),
        ("1.2.3-1.10.0", "1.2.3-1.1.0"),
        ("libz.so.1.10", "libz.so.1.1"),
        ("libz.1.10.dylib", "libz.1.1.dylib"),
        ("1.2.3-1.10", "1.2.3-1.1"),
    ] {
        assert!(!same(a, b), "{a}");
    }
}

#[test]
fn float_tolerance_ends_where_f64_does() {
    let same = |a: &str, b: &str| same_line(a.as_bytes(), b.as_bytes(), Some(1e-9));
    assert!(!same("total 5.25", "total 1e999"));
    assert!(!same("1.7976931348623157e+308", "1e309"));
    assert!(!same("id 5e999ab", "id 5250ab"));
    assert!(!same("1e999", "-1e999"));
    // Not the same number, so not the same infinity.
    assert!(!same("1e400", "1e4000"));
    assert!(same("1e999 0.1", "1e999 0.10000000001"));
}

/// The numbers `--fuzz` plants, and others at the edges, each against each.
#[test]
fn float_tolerance_on_edge_numbers() {
    let long = "9".repeat(400);
    let mut numbers = crate::fuzz::NUMBERS.to_vec();
    numbers.extend([
        "5.25",
        "0.0",
        "7.0",
        "1e-400",
        "-1e309",
        "1e310",
        "1.7976931348623157e+308",
        "-1.7976931348623157e+308",
        "2147483648.0",
        "2147483649.0",
        "1e+23",
        "NaN.0",
        &long,
    ]);
    let same = |a: &str, b: &str, tolerance: f64| {
        let line = |n: &str| format!("total {n} units").into_bytes();
        same_line(&line(a), &line(b), Some(tolerance))
    };
    let mut matches = Vec::new();
    for (i, a) in numbers.iter().enumerate() {
        for (j, b) in numbers.iter().enumerate() {
            let mut wider = false;
            for tolerance in [0.0, 1e-12, 1e-9, 1e-3, 1.0] {
                let found = same(a, b, tolerance);
                assert_eq!(found, same(b, a, tolerance), "{a} {b} {tolerance}");
                assert!(found || i != j, "{a} is not itself");
                assert!(found || !wider, "{a} {b}: {tolerance} accepts less");
                wider = found;
                // Whatever the tolerance, only numbers with a value are close to another.
                let finite = |n: &str| n.parse::<f64>().is_ok_and(f64::is_finite);
                assert!(!found || i == j || (finite(a) && finite(b)), "{a} {b}");
            }
            if i < j && same(a, b, 1e-9) {
                matches.push((*a, *b));
            }
        }
    }
    assert_eq!(
        matches,
        [
            ("0", "-1e-320"),
            ("0", "0.0"),
            ("0", "1e-400"),
            ("-0", "-1e-320"),
            ("-0", "0.0"),
            ("-0", "1e-400"),
            ("007", "7.0"),
            ("2147483648", "2147483648.0"),
            ("2147483648", "2147483649.0"),
            ("-1e-320", "0.0"),
            ("-1e-320", "1e-400"),
            ("99999999999999999999999", "1e+23"),
            ("0.0", "1e-400"),
            ("2147483648.0", "2147483649.0"),
        ]
    );
}

#[cfg(unix)]
#[test]
fn a_port_that_is_right_only_sometimes_is_not_parity() {
    let dir = scratch("unstable");
    std::fs::write(dir.join("a.txt"), "x\n").unwrap();
    // Right the first time, wrong from then on.
    let flaky = |then: &str| format!("if [ -e seen ]; then {then}; else touch seen; cat {{}}; fi");
    let run_with = |new: String, runs: usize, replace: &[(&str, &str)]| {
        let _ = std::fs::remove_file(dir.join("seen"));
        run(&DiffOptions {
            old: "cat {}".into(),
            new,
            inputs: vec!["a.txt".into()],
            dir: Some(dir.clone()),
            runs,
            timeout: Duration::from_secs(1),
            replace: replace
                .iter()
                .map(|(p, w)| (Regex::new(p).unwrap(), (*w).to_string()).into())
                .collect(),
            ..DiffOptions::default()
        })
        .unwrap()
    };
    let r = run_with(flaky("echo y"), 3, &[]);
    assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
    assert!(r.cases[0].unstable && r.has_unstable());
    assert_eq!(
        r.cases[0].problems,
        ["new changes between runs: stdout line 1 is `x` on run 1, `y` on run 2"]
    );
    assert!(markdown(&r, 5).contains(UNSTABLE));

    let r = run_with(flaky("cat {}; exit 3"), 2, &[]);
    assert!(
        r.cases[0].problems[0].contains("exit 0 on run 1, 3 on run 2"),
        "{r:?}"
    );
    let r = run_with(flaky("sleep 5"), 2, &[]);
    assert!(r.cases[0].problems[0].contains("timed out"), "{r:?}");
    assert!(r.cases[0].problems[0].contains("not on run 1"), "{r:?}");

    // Masked, or run once because the command keeps state: nothing to report.
    assert_eq!(run_with(flaky("echo y"), 3, &[("[xy]", "_")]).matched, 1);
    assert_eq!(run_with(flaky("echo y"), 1, &[]).matched, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn says_when_only_exit_codes_were_compared() {
    let r = one_case("quiet", "a.txt", "cat {} > /dev/null", "true", 10).unwrap();
    assert_eq!((r.matched, r.failed), (1, 0), "{r:?}");
    assert!(r.only_exit_codes);
    let md = markdown(&r, 5);
    assert!(md.contains("⚠️") && md.contains(ONLY_EXIT_CODES), "{md}");
    assert!(junit(&r).contains("Only exit codes were compared"));

    let r = one_case("loud", "a.txt", "cat", "cat", 10).unwrap();
    assert!(!r.only_exit_codes);
    let r = one_case("quiet-diff", "a.txt", "true", "false", 10).unwrap();
    assert!(!r.only_exit_codes && r.failed == 1);

    // The output of an accepted difference is no evidence for the rest.
    let case = |name: &str, args: &str| CaseSpec {
        name: name.into(),
        args: args.into(),
        ..CaseSpec::default()
    };
    let r = run(&DiffOptions {
        old: "true".into(),
        new: "printf".into(),
        cases: vec![case("quiet", "''"), case("kept", "x")],
        accept: vec![Accept {
            case: "kept".into(),
            reason: "known".into(),
            difference: None,
        }],
        runs: 1,
        ..DiffOptions::default()
    })
    .unwrap();
    assert_eq!((r.matched, r.accepted, r.failed), (1, 1, 0), "{r:?}");
    assert!(r.only_exit_codes && markdown(&r, 5).contains(ONLY_EXIT_CODES));
}

#[cfg(unix)]
#[test]
fn says_what_a_match_means() {
    let dir = scratch("loose");
    std::fs::write(dir.join("a.txt"), "x\n").unwrap();
    let mut opts = DiffOptions {
        old: "echo result 1 at 10:30".into(),
        new: "echo result 2 at 10:31".into(),
        inputs: vec!["a.txt".into()],
        dir: Some(dir.clone()),
        replace: vec![(Regex::new(r"\d+:\d+").unwrap(), "<time>".into()).into()],
        runs: 1,
        ..DiffOptions::default()
    };
    assert_eq!(run(&opts).unwrap().failed, 1);
    // The wrong port passes once the mask is wide enough, and the report tells.
    opts.replace = vec![(Regex::new(".+").unwrap(), "<masked>".into()).into()];
    let r = run(&opts).unwrap();
    assert_eq!((r.matched, r.comparison.inexact), (1, 1));
    assert!(r.comparison.all_blind());
    let md = markdown(&r, 5);
    assert!(md.contains("⚠️") && md.contains(ALL_BLIND), "{md}");
    assert!(md.contains("replace `.+` (1)"), "{md}");
    assert!(junit(&r).contains("replace `.+` (1)"));

    opts.new = opts.old.clone();
    opts.replace.clear();
    let md = markdown(&run(&opts).unwrap(), 5);
    assert!(
        md.contains("- compared: exit code and stdout, byte for byte"),
        "{md}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn agreeing_on_nothing_is_not_parity() {
    let fail = |who: &str| format!("echo '{who}: bad flag' >&2; exit 2");
    let r = one_case("silent", "a.txt", &fail("old"), &fail("new"), 10).unwrap();
    assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
    assert!(r.nothing_compared && r.speedup.is_none());
    let problems = r.cases[0].problems.join("\n");
    assert!(problems.contains("both exit 2"), "{problems}");
    assert!(problems.contains("old stderr: old: bad flag"), "{problems}");
    assert!(markdown(&r, 5).contains(NOTHING_COMPARED));
    assert!(junit(&r).contains("nothing compared"));

    // An error is fine evidence next to a case that works…
    let dir = scratch("silent");
    std::fs::write(dir.join("a.txt"), "x\n").unwrap();
    let mut opts = DiffOptions {
        old: "cat".into(),
        new: "cat".into(),
        inputs: vec!["a.txt".into()],
        cases: vec![CaseSpec {
            name: "missing file".into(),
            args: "nope.txt".into(),
            ..CaseSpec::default()
        }],
        dir: Some(dir.clone()),
        runs: 1,
        ..DiffOptions::default()
    };
    let r = run(&opts).unwrap();
    assert_eq!((r.matched, r.nothing_compared), (2, false), "{r:?}");
    // …or when its text is compared, or when the contract says why it is enough.
    opts.inputs.clear();
    assert!(run(&opts).unwrap().nothing_compared);
    opts.compare_stderr = true;
    assert_eq!(run(&opts).unwrap().matched, 1);
    opts.compare_stderr = false;
    opts.accept = vec![Accept {
        case: "missing file".into(),
        reason: "only the exit code matters".into(),
        difference: None,
    }];
    let r = run(&opts).unwrap();
    assert_eq!((r.accepted, r.failed), (1, 0), "{r:?}");
    assert!(r.stale_accepts.is_empty(), "{r:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn accepted_cases_do_not_seed_the_fuzzer() {
    let dir = scratch("fuzz-accept");
    std::fs::write(dir.join("bug.txt"), "#\n").unwrap();
    std::fs::write(dir.join("fine.txt"), "words here\n").unwrap();
    let mut opts = DiffOptions {
        old: "cat".into(),
        new: "tr '#' '+'".into(),
        inputs: vec!["bug.txt".into(), "fine.txt".into()],
        accept: vec![Accept {
            case: "./bug.txt".into(),
            reason: "known".into(),
            difference: None,
        }],
        dir: Some(dir.clone()),
        runs: 1,
        fuzz: 30,
        seed: Some(1),
        ..DiffOptions::default()
    };
    let r = run(&opts).unwrap();
    let fuzz = r.fuzz.as_ref().unwrap();
    assert_eq!((fuzz.seeds, fuzz.accepted_skipped), (1, 1));
    assert!(
        r.cases
            .iter()
            .filter_map(|c| c.fuzz.as_ref())
            .all(|f| f.from == "fine.txt")
    );
    assert!(markdown(&r, 5).contains("1 accepted case(s) not mutated"));

    opts.inputs = vec!["bug.txt".into()];
    let err = run(&opts).unwrap_err().to_string();
    assert!(err.contains("[[diff.accept]]"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-contract-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
#[test]
fn cases_carry_args_env_and_stdin() {
    let dir = scratch("cases");
    std::fs::write(dir.join("in.txt"), "piped\n").unwrap();
    let opts = DiffOptions {
        old: "sh -c 'echo \"$0 $GREETING\"; cat'".into(),
        new: "sh -c 'echo \"$0 $GREETING\"; cat'".into(),
        cases: vec![CaseSpec {
            name: "greets".into(),
            args: "--loud".into(),
            stdin: Some("in.txt".into()),
            env: vec![("GREETING".into(), "hola".into())],
            ..CaseSpec::default()
        }],
        dir: Some(dir.clone()),
        runs: 1,
        ..DiffOptions::default()
    };
    let r = run(&opts).unwrap();
    assert_eq!((r.matched, r.total), (1, 1), "{r:?}");

    // The new side ignores the environment: the case must catch it.
    let opts = DiffOptions {
        new: "sh -c 'echo \"$0 hello\"; cat'".into(),
        ..opts
    };
    let r = run(&opts).unwrap();
    assert_eq!(r.failed, 1);
    assert_eq!(r.cases[0].first_diff.as_ref().unwrap().old, "--loud hola");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn replace_and_accept_settle_known_differences() {
    let dir = scratch("accept");
    std::fs::write(dir.join("a.txt"), "x\n").unwrap();
    std::fs::write(dir.join("b.txt"), "y\n").unwrap();
    let mut opts = DiffOptions {
        old: "echo \"run $$\"; cat".into(),
        new: "echo \"run $$\"; tr x X".into(),
        inputs: vec!["a.txt".into(), "b.txt".into()],
        replace: vec![(Regex::new(r"run \d+").unwrap(), "run PID".into()).into()],
        dir: Some(dir.clone()),
        runs: 1,
        ..DiffOptions::default()
    };
    let r = run(&opts).unwrap();
    assert_eq!((r.matched, r.failed), (1, 1), "{r:?}");

    opts.accept = vec![
        Accept {
            case: "a.txt".into(),
            reason: "the port shouts on purpose".into(),
            difference: None,
        },
        Accept {
            case: "./b.txt".into(),
            reason: "fixed long ago".into(),
            difference: None,
        },
        Accept {
            case: "gone.txt".into(),
            reason: "removed".into(),
            difference: None,
        },
    ];
    let r = run(&opts).unwrap();
    assert_eq!((r.matched, r.accepted, r.failed), (1, 1, 0), "{r:?}");
    assert_eq!(r.stale_accepts.len(), 2, "{:?}", r.stale_accepts);
    assert!(r.stale_accepts[0].contains("no longer differs"));
    assert!(r.stale_accepts[1].contains("no case"));
    let md = markdown(&r, 5);
    assert!(md.contains("1/2 match · 1 accepted · 0 differ"), "{md}");
    assert!(md.contains("the port shouts on purpose"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn unreadable_input_is_never_parity() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch("unreadable");
    let file = dir.join("secret.txt");
    std::fs::write(&file, "x\n").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&file).is_ok() {
        // Running as root: permissions don't apply, nothing to test.
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let opts = DiffOptions {
        old: "cat".into(),
        new: "cat".into(),
        inputs: vec![file],
        runs: 1,
        ..DiffOptions::default()
    };
    let r = run(&opts).unwrap();
    assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
    assert!(r.cases[0].problems[0].contains("cannot read"), "{r:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn symlinked_and_overlapping_inputs_count_once() {
    let dir = scratch("links");
    std::fs::create_dir_all(dir.join("corpus/sub")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "a\n").unwrap();
    std::fs::write(dir.join("corpus/sub/b.txt"), "b\n").unwrap();
    // A loop back up the tree, and a second name for the same directory.
    std::os::unix::fs::symlink(dir.join("corpus"), dir.join("corpus/sub/loop")).unwrap();
    std::os::unix::fs::symlink(dir.join("corpus/sub"), dir.join("corpus/again")).unwrap();
    let files = collect_inputs(&[dir.join("corpus"), dir.join("corpus/a.txt")]).unwrap();
    let names: Vec<_> = files
        .iter()
        .map(|f| f.strip_prefix(&dir).unwrap().display().to_string())
        .collect();
    assert_eq!(names, ["corpus/a.txt", "corpus/again/b.txt"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn rejects_broken_case_lists() {
    let dir = scratch("broken");
    let base = DiffOptions {
        old: "cat".into(),
        new: "cat".into(),
        dir: Some(dir.clone()),
        ..DiffOptions::default()
    };
    let case = |name: &str, args: &str| CaseSpec {
        name: name.into(),
        args: args.into(),
        ..CaseSpec::default()
    };
    let err = |opts: DiffOptions| run(&opts).unwrap_err().to_string();
    assert!(err(base.clone()).contains("nothing to compare"));
    let twice = DiffOptions {
        cases: vec![case("a", ""), case("a", "-n")],
        ..base.clone()
    };
    assert!(err(twice).contains("two cases"));
    let placeholder = DiffOptions {
        cases: vec![case("a", "{}")],
        ..base.clone()
    };
    assert!(err(placeholder).contains("no input"));
    let missing = DiffOptions {
        cases: vec![CaseSpec {
            stdin: Some("nope.txt".into()),
            ..case("a", "")
        }],
        ..base
    };
    assert!(err(missing).contains("file not found"));
    let _ = std::fs::remove_dir_all(&dir);
}

fn case(input: &str, ok: bool, accepted: Option<&str>) -> CaseResult {
    CaseResult {
        input: input.into(),
        ok,
        accepted: accepted.map(Into::into),
        difference: None,
        pinned: false,
        failure: None,
        known: None,
        limit: None,
        problems: if ok {
            vec![]
        } else {
            vec!["stdout differs at line 1".into()]
        },
        unstable: false,
        only_exit_code: false,
        first_diff: (!ok).then(|| FirstDiff {
            stream: "stdout".into(),
            line: 1,
            offset: None,
            path: None,
            why: None,
            old: "a<b & \"c\"".into(),
            new: "nul\u{0}here".into(),
        }),
        files: Vec::new(),
        stderr_diff: None,
        by_name: None,
        old_ms: 1.0,
        new_ms: 2.0,
        fuzz: None,
        crash: None,
        own_path: None,
        warned: None,
        limit_args: None,
    }
}

#[test]
fn junit_counts_escapes_and_splits_fuzz() {
    let mut fuzzed = case("fuzz:9:0", false, None);
    fuzzed.fuzz = Some(FuzzCase {
        from: "corpus/a.txt".into(),
        mutations: vec!["insert unicode".into()],
        saved: Some(".riir/findings/fuzz-9-0.txt".into()),
        ..FuzzCase::default()
    });
    let r = DiffReport {
        old: "python3 old.py {}".into(),
        old_recorded: None,
        new: "./new {}".into(),
        total: 4,
        matched: 1,
        accepted: 1,
        known: 0,
        limited: 0,
        failed: 2,
        groups: Vec::new(),
        partial: None,
        nothing_compared: false,
        only_exit_codes: false,
        exit_code_only: ExitCodeOnly::default(),
        comparison: Comparison::default(),
        files: None,
        uncompared_files: Vec::new(),
        new_beside_inputs: Vec::new(),
        changed_inputs: Vec::new(),
        stderr_differs: 0,
        by_name: None,
        stderr_ignored: false,
        suggested_replace: Vec::new(),
        stale_accepts: vec!["`gone`: no case has this name".into()],
        compare_notes: None,
        known_failures: None,
        unused_replace: vec![],
        old_total_ms: 0.0,
        new_total_ms: 0.0,
        speedup: None,
        speed: None,
        slower_cases: vec![],
        runs: 1,
        conditions: Conditions::default(),
        coverage: Coverage::default(),
        speed_note: None,
        cases: vec![
            case("a.txt", true, None),
            case("b.txt", false, Some("kept <on purpose>")),
            case("c.txt", false, None),
            fuzzed,
        ],
        fuzz: Some(FuzzSummary {
            seed: 9,
            requested: 1,
            generated: 1,
            seeds: 3,
            accepted_skipped: 0,
            steps_skipped: 0,
            matched: 0,
            limited: 0,
            only_exit_code: 0,
            both_reject: 0,
            failed: 1,
            known: 0,
            kinds: 1,
            not_run: 0,
            replay: "--fuzz 1 --seed 9".into(),
            findings: Some(FINDINGS.into()),
            args: None,
            generator: None,
        }),
        never_ran: Vec::new(),
        broken_output: None,
        parallel: None,
    };
    let x = junit(&r);
    assert!(x.starts_with("<?xml"));
    assert!(x.contains("<testsuites name=\"cargo riir diff\" tests=\"4\" failures=\"2\" errors=\"0\" skipped=\"1\""), "{x}");
    assert!(
        x.contains("<testsuite name=\"parity\" tests=\"3\" failures=\"1\""),
        "{x}"
    );
    assert!(
        x.contains("<testsuite name=\"fuzz (seed 9)\" tests=\"1\" failures=\"1\""),
        "{x}"
    );
    assert!(
        x.contains(
            "<skipped message=\"accepted in riir.toml: kept &lt;on purpose&gt;\">now: stdout differs at line 1"
        ),
        "{x}"
    );
    assert!(x.contains("old: a&lt;b &amp; &quot;c&quot;"), "{x}");
    assert!(x.contains("nul\\u{0}here"), "{x}");
    assert!(!x.contains('\u{0}'));
    assert!(x.contains("from corpus/a.txt: insert unicode"), "{x}");
    assert!(
        x.contains("<system-out>out-of-date accept entry `gone`"),
        "{x}"
    );
    assert_eq!(x.matches("<testcase ").count(), 4);
    assert_eq!(x.matches("</testcase>").count(), 3);
}
