//! End to end: `diff --save-old` runs the original once, and later runs compare with what it wrote.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    run(dir, &[&["diff"], args].concat())
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = riir(dir, &[&["--json"], args].concat());
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)))
}

fn write(dir: &Path, file: &str, content: impl AsRef<[u8]>) {
    std::fs::write(dir.join(file), content).unwrap();
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-recorded-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    write(&dir, "corpus/a.txt", "uno\ndos\n");
    write(&dir, "corpus/b.txt", "tres\n");
    write(&dir, "riir.toml", contract);
    dir
}

const FILE: &str = "tests/original.jsonl";

#[cfg(unix)]
fn save(dir: &Path) {
    let out = riir(dir, &["--save-old", FILE]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

/// The same contract and the same recording on Linux, macOS and Windows.
#[test]
fn a_recording_replaces_the_original() {
    // `&` runs one command after the other only in `cmd`: in `sh` they would race.
    let (print, copy, then) = if cfg!(windows) {
        ("type {}", "type {} > {out}/copy.txt", "&")
    } else {
        ("cat {}", "cat {} > {out}/copy.txt", ";")
    };
    let dir = project(
        "replaces",
        &format!(
            "[diff]\nold = 'original {{}}'\nnew = '{copy}{then} {print}{then} echo {{out}}'\n\
             inputs = ['corpus']\nold_recorded = '{FILE}'\nclean_env = true\n"
        ),
    );
    let old = format!("{copy}{then} {print}{then} echo {{out}}");
    let out = riir(&dir, &["--save-old", FILE, "--old", &old]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("2 cases"), "{}", text(&out));
    let recording = read(&dir, FILE);
    assert!(
        recording.contains(r#""name":"corpus/a.txt""#),
        "{recording}"
    );
    assert!(recording.contains(r#"{"file":{"path":"{out}/copy.txt","kind":"file"}}"#));

    // The contract asks for another command than the recorded one.
    let out = riir(&dir, &[]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("and is now `original {}`"),
        "{}",
        text(&out)
    );

    // Without a command there is nothing to run, only the recording.
    let contract = read(&dir, "riir.toml").replace("old = 'original {}'\n", "");
    write(&dir, "riir.toml", contract);
    let report = json(&dir, &[]);
    assert_eq!(report["matched"], 2, "{report}");
    assert_eq!(report["old"], old.as_str());
    assert_eq!(report["files"]["compared"], 2, "{report}");
    assert_eq!(report["old_recorded"]["file"], FILE);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
mod unix {
    use super::*;

    const CONTRACT: &str = r#"[diff]
old = "sh legacy.sh {}"
new = "tr a-z A-Z < {}"
inputs = ["corpus"]
old_recorded = "tests/original.jsonl"
clean_env = true
runs = 2

[diff.env]
MODE = "x"

[[diff.case]]
name = "two words"
args = "extra"
stdin = "words.txt"
"#;

    /// Recorded, and the original is gone.
    fn recorded(name: &str) -> PathBuf {
        let dir = project(name, CONTRACT);
        write(&dir, "words.txt", "a b\n");
        // With `args`, the case has no input, and the program reads its stdin.
        write(
            &dir,
            "legacy.sh",
            "[ -f \"$1\" ] && exec tr a-z A-Z < \"$1\"\ncat\n",
        );
        write(
            &dir,
            "port.sh",
            "[ -f \"$1\" ] && exec tr a-z A-Z < \"$1\"\ncat\n",
        );
        let contract = CONTRACT.replace("tr a-z A-Z < {}", "sh port.sh {}");
        write(&dir, "riir.toml", contract);
        save(&dir);
        std::fs::remove_file(dir.join("legacy.sh")).unwrap();
        dir
    }

    #[test]
    fn a_case_added_since_does_not_stop_the_ones_asked_for() {
        let dir = recorded("added-case");
        write(&dir, "corpus/c.txt", "new\n");
        let out = riir(&dir, &["--case", "corpus/b.txt"]);
        // A part of the contract passed, which is not a pass of it.
        assert_eq!(out.status.code(), Some(3), "{}", text(&out));
        for args in [&[][..], &["--case", "corpus/c.txt"]] {
            let out = riir(&dir, args);
            assert_eq!(out.status.code(), Some(2), "{}", text(&out));
            assert!(text(&out).contains("`corpus/c.txt`"), "{}", text(&out));
        }
    }

    #[test]
    fn every_report_says_that_the_original_did_not_run() {
        let dir = recorded("reports");
        let out = riir(&dir, &[]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        for says in [
            "3 match",
            "old: recorded on 20",
            "it did not run now",
            "no speed",
            "Parity holds on every input, against the original as recorded on 20",
        ] {
            assert!(text(&out).contains(says), "{says}: {}", text(&out));
        }
        let junit = dir.join("junit.xml");
        let out = riir(&dir, &["--markdown", "--junit", junit.to_str().unwrap()]);
        assert!(
            text(&out).contains("- old: `sh legacy.sh {}`, recorded on 20"),
            "{}",
            text(&out)
        );
        assert!(!text(&out).contains("- speed"), "{}", text(&out));
        let junit = std::fs::read_to_string(junit).unwrap();
        assert!(junit.contains("<property name=\"old_recorded\" value=\"recorded on 20"));
        assert!(junit.contains("it did not run now"), "{junit}");

        let report = json(&dir, &[]);
        assert!(report["speedup"].is_null() && report["speed"].is_null());
        assert_eq!(report["slower_cases"], serde_json::json!([]));
        assert_eq!(
            report["old_recorded"]["platform"]
                .as_str()
                .map(|p| p.contains(' ')),
            Some(true)
        );

        // A port that is wrong, or that changes its answer, still fails.
        let out = riir(&dir, &["--new", "cat {}"]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        assert!(text(&out).contains("old: UNO"), "{}", text(&out));
        let out = riir(&dir, &["--new", "sh port.sh {}; date +%N"]);
        assert!(
            text(&out).contains("new changes between runs"),
            "{}",
            text(&out)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every way in which a recording stops standing for the original stops the comparison.
    #[test]
    fn a_recording_for_something_else_is_not_compared() {
        let dir = recorded("stale");
        let recording = read(&dir, FILE);
        let contract = read(&dir, "riir.toml");
        let change = |from: &str, to: &str| {
            assert!(contract.contains(from));
            write(&dir, "riir.toml", contract.replace(from, to));
        };
        let fails = |with: &str| {
            for args in [&[][..], &["--json"], &["--case", "corpus/b.txt"]] {
                let out = riir(&dir, args);
                assert_eq!(out.status.code(), Some(2), "{with}: {}", text(&out));
                assert!(out.stdout.is_empty(), "{with}: {}", text(&out));
                assert!(text(&out).contains(with), "{with}: {}", text(&out));
                assert!(text(&out).contains("record again"), "{}", text(&out));
            }
            write(&dir, "riir.toml", &contract);
            write(&dir, FILE, &recording);
            write(&dir, "corpus/a.txt", "uno\ndos\n");
            write(&dir, "words.txt", "a b\n");
            // Nothing is recorded because it was missing or out of date.
            assert_eq!(read(&dir, FILE), recording);
        };

        write(&dir, "corpus/a.txt", "uno\ndos\ntres\n");
        fails(
            "the contents of the input file changed (restore it if nobody meant to): `corpus/a.txt`",
        );
        write(&dir, "corpus/a.txt", "uno\r\ndos\r\n");
        fails("only the line endings of the input file changed");
        write(&dir, "words.txt", "a c\n");
        fails(
            "the contents of the stdin file changed (restore it if nobody meant to): `two words`",
        );
        std::fs::rename(dir.join("corpus/a.txt"), dir.join("corpus/c.txt")).unwrap();
        fails("not in the recording, so nobody knows what the original answers: `corpus/c.txt`");
        std::fs::remove_file(dir.join("corpus/a.txt")).unwrap();
        fails("recorded, and no longer in the contract");
        std::fs::remove_file(dir.join("corpus/c.txt")).unwrap();
        change("legacy.sh", "other.sh");
        fails("`old` was `sh legacy.sh {}` and is now `sh other.sh {}`");
        change("extra", "more");
        fails("the args were `extra` and are now `more`: `two words`");
        change("MODE = \"x\"", "MODE = \"y\"");
        fails("MODE was `x` and is now `y`: `corpus/a.txt`, `corpus/b.txt`, `two words`");
        change("MODE = \"x\"", "");
        fails("MODE was `x` and is now not set");
        change("clean_env = true", "");
        fails("`clean_env` was true and is now false");
        change("runs = 2", "files = { compare = ['x.json'] }");
        fails("[diff.files] compare was empty and is now `x.json`");

        let lines: Vec<&str> = recording.lines().collect();
        write(&dir, FILE, lines[..lines.len() - 2].join("\n"));
        fails("tests/original.jsonl is cut short");
        write(&dir, FILE, recording.replace("UNO", "ONE"));
        fails("was changed after it was made");
        std::fs::remove_file(dir.join(FILE)).unwrap();
        let out = riir(&dir, &[]);
        assert!(
            text(&out).contains("there is no recording"),
            "{}",
            text(&out)
        );
        assert!(!dir.join(FILE).exists());

        // The rules of the comparison and the time that a port gets are not the original's business.
        write(&dir, FILE, &recording);
        change(
            "runs = 2",
            "timeout = 5\nstderr = 'strict'\nignore_crlf = true",
        );
        assert_eq!(riir(&dir, &[]).status.code(), Some(0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The outputs in the file are the ones of the program: a mask can change without the original.
    #[test]
    fn masks_apply_when_comparing() {
        let dir = project(
            "masks",
            "[diff]\nold = \"cat {}; printf 'took 12 ms \\\\351\\\\n'\"\n\
             new = \"cat {}; printf 'took 9 ms \\\\351\\\\n'\"\n\
             inputs = ['corpus']\nold_recorded = 'tests/original.jsonl'\n",
        );
        save(&dir);
        let recording = read(&dir, FILE);
        assert!(
            recording.contains("{\"stdout\":\"dos\\n\"}\n"),
            "{recording}"
        );
        assert!(
            recording.contains(r#"{"stdout_bytes":"took 12 ms é\n"}"#),
            "{recording}"
        );
        assert_eq!(json(&dir, &[])["failed"], 2);
        let masked =
            read(&dir, "riir.toml") + "replace = [{ pattern = '\\d+ ms', with = '<ms>' }]\n";
        write(&dir, "riir.toml", masked);
        let report = json(&dir, &[]);
        assert_eq!(report["matched"], 2, "{report}");
        assert_eq!(report["comparison"]["inexact"], 2, "{report}");
        // Without `clean_env`, the machine can matter.
        assert!(
            report["old_recorded"]["notes"][0]
                .as_str()
                .unwrap()
                .contains("clean_env")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_original_that_cant_be_trusted_is_not_recorded() {
        let dir = project("refused", "[diff]\nold = 'cat {}'\ninputs = ['corpus']\n");
        // The port does not exist yet.
        save(&dir);
        let before = read(&dir, FILE);
        for (old, args, why) in [
            // The three runs of a case take less than a second.
            (
                "date +%s; cat {}",
                &[][..],
                "changes between runs: stdout line 1",
            ),
            ("date +%s; cat {}", &["--runs", "1"], "changes between runs"),
            ("date +%s; cat {}", &[], "[[diff.replace]]"),
            (
                "date +%N >&2; cat {}",
                &["--compare-stderr"],
                "stderr line 1",
            ),
            (
                "basename $(dirname $(dirname {out})); cat {}; echo > {out}/x",
                &[],
                "its own {out}",
            ),
            ("riir-no-such-program {}", &[], "command not found"),
            ("sleep 5; cat {}", &["--timeout", "0.2"], "timed out"),
            (
                "kill -SEGV $$; cat {}",
                &[],
                "the original crashes (signal 11)",
            ),
            ("cat {}; exit 137", &[], "the original crashes (137)"),
            ("cat {}/nope", &[], "fails without output on every case"),
            (
                "cat {}; true {out}",
                &[],
                "no case wrote anything to compare in {out}",
            ),
            (
                "cat {}; echo x >> corpus/a.txt",
                &[],
                "changes between runs",
            ),
            (
                "echo hi; [ {} = corpus/b.txt ] && echo x >> corpus/a.txt; true",
                &[],
                "changes `corpus/a.txt`, which other runs read",
            ),
        ] {
            let out = riir(&dir, &[&["--save-old", FILE, "--old", old], args].concat());
            assert_eq!(out.status.code(), Some(2), "{old}: {}", text(&out));
            assert!(text(&out).contains("not recorded"), "{old}: {}", text(&out));
            assert!(text(&out).contains(why), "{old}: {}", text(&out));
            assert_eq!(read(&dir, FILE), before, "{old}");
            write(&dir, "corpus/a.txt", "uno\ndos\n");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The original answers its input, so the date it prints is there on any other day.
    #[test]
    fn todays_date_is_only_a_worry_when_the_case_does_not_give_it() {
        let today = Command::new("date").arg("+%Y-%m-%d").output().unwrap();
        let today = String::from_utf8(today.stdout).unwrap().trim().to_string();
        let contract = "[diff]\nold = 'cat {}'\ninputs = ['corpus']\n";
        let dir = project("date", contract);
        write(&dir, "corpus/a.txt", format!("on {today}\n"));
        let out = riir(&dir, &["--save-old", FILE]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        assert!(!text(&out).contains("today's date"), "{}", text(&out));
        write(&dir, "corpus/a.txt", "on some day\n");
        let old = "cat {}; date +%Y-%m-%d";
        let out = riir(&dir, &["--save-old", FILE, "--old", old]);
        assert!(text(&out).contains("today's date"), "{}", text(&out));
        // The date of its own time zone is today's too: one of these is not the date of UTC.
        for zone in ["AAA-14", "AAA12"] {
            let old = format!("cat {{}}; TZ={zone} date +%Y-%m-%d");
            let out = riir(&dir, &["--save-old", FILE, "--old", &old]);
            assert!(
                text(&out).contains("today's date"),
                "{zone}: {}",
                text(&out)
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_very_large_recording_says_which_cases_make_it_large() {
        let dir = project("large", "[diff]\nold = 'cat {}'\ninputs = ['corpus']\n");
        write(&dir, "corpus/big.txt", "0123456789abcde\n".repeat(400_000));
        let out = riir(&dir, &["--save-old", FILE]);
        let shown = text(&out);
        assert_eq!(out.status.code(), Some(0), "{shown}");
        assert!(shown.contains("git keeps every version"), "{shown}");
        assert!(shown.contains("big.txt` (6.4 MB)"), "{shown}");
        write(&dir, "corpus/big.txt", "small\n");
        assert!(!text(&riir(&dir, &["--save-old", FILE])).contains("git keeps"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_variable_the_case_drops_is_part_of_the_recording() {
        let contract = |unset: &str| {
            format!(
                "[diff]\nold = 'echo \"${{MODE-none}}\"'\nnew = 'echo none'\nold_recorded = '{FILE}'\n[[diff.case]]\nname = 'bare'\n{unset}\n"
            )
        };
        let dir = project("unset", &contract("unset = ['MODE']"));
        save(&dir);
        assert_eq!(json(&dir, &[])["matched"], 1);
        write(&dir, "riir.toml", contract(""));
        let out = riir(&dir, &[]);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(
            text(&out).contains("`unset` was MODE and is now none"),
            "{}",
            text(&out)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_original_is_checked_against_itself() {
        let dir = project(
            "self",
            "[diff]\nold = 'sort {}'\nnew = 'target/release/port {}'\ninputs = ['corpus']\n",
        );
        let check = |old: &str, args: &[&str]| {
            let out = riir(&dir, &[&["--self-check", "--old", old], args].concat());
            (out.status.code(), text(&out))
        };
        // The port does not exist, and nothing is written.
        let (code, shown) = check("sort {}", &[]);
        assert_eq!(code, Some(0), "{shown}");
        assert!(
            shown.contains("2 cases") && shown.contains("200 generated"),
            "{shown}"
        );
        assert!(!dir.join("tests").exists());
        // What `--save-old` refuses is refused here, without its words.
        let (code, shown) = check("date +%N; cat {}", &[]);
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("changes between runs"), "{shown}");
        assert!(!shown.contains("not recorded"), "{shown}");
        // Steady on the cases, and not on what the gate will try.
        let odd = "grep -q uno {} || grep -q tres {} || date +%N; cat {}";
        let (code, shown) = check(odd, &["--fuzz", "60"]);
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("in two ways"), "{shown}");
        assert!(shown.contains("Both sides are the original"), "{shown}");
        let v = json(&dir, &["--self-check", "--fuzz", "20"]);
        assert_eq!(
            (&v["steady"], &v["cases"]),
            (&true.into(), &2.into()),
            "{v}"
        );
        // A program that does not start is not an unsteady one.
        let (code, shown) = check("", &[]);
        assert_eq!(code, Some(2), "{shown}");
        // A crash that the contract accepts is no reason to say that it is not steady.
        let contract = "[diff]\nold = 'case {} in *b.txt) kill -SEGV $$;; esac; cat {}'\nnew = 'cat {}'\ninputs = ['corpus']\n";
        write(&dir, "riir.toml", contract);
        assert!(dir.join("corpus/b.txt").is_file());
        let live = json(&dir, &[]);
        let mut cases = live["cases"].as_array().unwrap().iter();
        let crash = cases.find(|c| c["input"] == "corpus/b.txt");
        let accept = format!(
            "{contract}[[diff.accept]]\ncase = 'corpus/b.txt'\nreason = 'the original crashes'\ndifference = {}\n",
            crash.unwrap()["difference"]
        );
        write(&dir, "riir.toml", accept);
        let v = json(&dir, &["--self-check", "--fuzz", "20"]);
        assert_eq!(v["steady"], true, "{v}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A recording has no room for it. Without a word about it, a port that doesn't write it matches.
    #[test]
    fn an_ignored_file_that_was_not_recorded_can_not_be_compared_later() {
        let old = "cat {}; echo x > {out}/a; head -c 17000000 /dev/zero > {out}/big.log";
        let contract = format!(
            "[diff]\nold = '{old}'\nnew = 'cat {{}}; echo x > {{out}}/a'\ninputs = ['corpus']\n\
             old_recorded = '{FILE}'\nclean_env = true\n"
        );
        let ignore = "[diff.files]\nignore = ['*.log']\n";
        let dir = project("left-out", &format!("{contract}{ignore}"));
        save(&dir);
        let r = json(&dir, &[]);
        assert_eq!((&r["matched"], &r["failed"]), (&2.into(), &0.into()), "{r}");
        write(&dir, "riir.toml", &contract);
        let out = riir(&dir, &[]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        let why =
            "`{out}/big.log` can't be read in old: the contract ignored it when it was recorded";
        assert!(text(&out).contains(why), "{}", text(&out));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A list that watches nothing would say that the original never changes.
    #[test]
    fn sources_named_in_a_cache_count_and_an_empty_list_of_them_is_an_error() {
        let contract = format!(
            "[diff]\nold = 'sh target/release/old {{}}'\nnew = 'cat {{}}'\ninputs = ['corpus']\n\
             old_recorded = '{FILE}'\nclean_env = true\nold_sources = ['target/release']\n"
        );
        let dir = project("cache", &contract);
        std::fs::create_dir_all(dir.join("target/release")).unwrap();
        write(&dir, "target/release/old", "cat \"$1\"\n");
        save(&dir);
        assert_eq!(riir(&dir, &[]).status.code(), Some(0));
        write(&dir, "target/release/old", "cat \"$1\"; echo more\n");
        let out = riir(&dir, &[]);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(text(&out).contains("changed after it was recorded"));
        std::fs::remove_file(dir.join("target/release/old")).unwrap();
        let out = riir(&dir, &[]);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(
            text(&out).contains("old_sources: `target/release`: no input files"),
            "{}",
            text(&out)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `[[diff.compare]]` applies to what was recorded, when it is recorded and when it is checked.
    #[test]
    fn a_recording_is_compared_as_the_contract_says() {
        let contract = format!(
            "[diff]\nold = 'sh old.sh {{}}'\nnew = 'sh new.sh {{}}'\ninputs = ['corpus']\n\
             old_recorded = '{FILE}'\nclean_env = true\n\
             [[diff.compare]]\ncase = 'corpus/a.txt'\nas = 'json'\nignore = ['$.pid']\n"
        );
        let dir = project("json", &contract);
        let old = r#"case $1 in *a.txt) echo "{\"pid\": $$, \"n\": 1, \"m\": null}";; *) echo '{"x": 1}';; esac"#;
        let new =
            r#"case $1 in *a.txt) echo '{"m":null,"n":1,"pid":0}';; *) echo '{"x": 1}';; esac"#;
        write(&dir, "old.sh", old);
        write(&dir, "new.sh", new);
        save(&dir);
        let r = json(&dir, &[]);
        assert_eq!((&r["matched"], &r["failed"]), (&2.into(), &0.into()), "{r}");
        let check = || {
            Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
                .args(["riir", "status", "--check-old"])
                .current_dir(&dir)
                .output()
                .unwrap()
        };
        assert_eq!(check().status.code(), Some(0), "{}", text(&check()));

        // The value counts, and the entry is for one case only.
        write(&dir, "new.sh", new.replace(r#""n":1"#, r#""n":2"#));
        let out = riir(&dir, &[]);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out));
        assert!(text(&out).contains("differs at $.n"), "{}", text(&out));
        write(&dir, "new.sh", new.replace(r#""x": 1"#, r#""x":1"#));
        let r = json(&dir, &[]);
        assert_eq!((&r["matched"], &r["failed"]), (&1.into(), &1.into()), "{r}");
        write(&dir, "old.sh", old.replace("null", "0"));
        assert_eq!(check().status.code(), Some(1), "{}", text(&check()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_recording_is_written_over() {
        let dir = project("target", "[diff]\nold = 'cat {}'\ninputs = ['corpus']\n");
        for (to, why) in [
            ("riir.toml", "is already there and is not a recording"),
            ("corpus/original.jsonl", "would be one more input"),
            ("corpus", "is a directory"),
        ] {
            let out = riir(&dir, &["--save-old", to]);
            assert_eq!(out.status.code(), Some(2), "{to}: {}", text(&out));
            assert!(text(&out).contains(why), "{to}: {}", text(&out));
        }
        assert!(read(&dir, "riir.toml").starts_with("[diff]"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn generated_inputs_need_the_original() {
        let dir = project(
            "fuzz",
            "[diff]\nold = 'cat {}'\nnew = 'cat {}'\ninputs = ['corpus']\nold_recorded = 'o.jsonl'\n",
        );
        let out = riir(&dir, &["--fuzz", "5"]);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(text(&out).contains("--run-old"), "{}", text(&out));
        for args in [&["--run-old"][..], &["--old", "cat {}"]] {
            let report = json(&dir, &[&["--fuzz", "5"], args].concat());
            assert_eq!(report["fuzz"]["failed"], 0, "{report}");
            assert!(report["old_recorded"].is_null(), "{report}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Files, links, permissions, an input edited in place and an accepted crash: a recording gives
    /// the same verdict as the original, down to the fingerprint of each difference.
    #[test]
    fn the_verdict_is_the_one_of_a_live_run() {
        let script = r#"cat "$1"; echo "wrote $2/a.txt"; echo "in $2" >&2
mkdir -p "$2/deep/er" "$2/void"
printf 'to %s\nsum 0.1000001\n' "$2/a.txt" > "$2/a.txt"
head -c 300 "$1" > "$2/deep/er/copy.bin"; printf '\000\377' >> "$2/deep/er/copy.bin"
echo log > "$2.log"
ln -s a.txt "$2/link"
echo run > "$2/run"; chmod +x "$2/run"
echo secret > "$2/secret"; chmod 600 "$2/secret"
cat "$1" > listed.dat
echo edited >> "$1"
case "$1" in *b.txt) kill -SEGV $$;; esac
"#;
        let accept = "[[diff.accept]]\ncase = 'corpus/b.txt'\nreason = 'the original crashes'\n";
        let contract = "[diff]\nold = 'sh old.sh {} {out}'\nnew = 'sh new.sh {} {out}'\n\
            inputs = ['corpus']\nstderr = 'strict'\nfloat_tolerance = 1e-3\nruns = 2\nclean_env = true\n\
            [diff.files]\ncompare = ['listed.dat']\n";
        let dir = project("live", contract);
        write(&dir, "corpus/latin.txt", b"caf\xe9\r\nfin");
        write(&dir, "corpus/empty.txt", "");
        write(&dir, "old.sh", script);
        let good = script
            .replace("0.1000001", "0.1000002")
            .replace("kill -SEGV $$", "true");
        write(&dir, "new.sh", good);
        let bad = script
            .replace("0.1000001", "0.9")
            .replace("chmod 600", "chmod 640")
            .replace("ln -s a.txt", "ln -s b.txt")
            .replace("\\377", "\\376")
            .replace("echo edited", "echo changed")
            .replace("> listed.dat", "> other.dat");
        write(&dir, "bad.sh", bad);

        // The crash has to be accepted first, and that takes a live run.
        let out = riir(&dir, &["--save-old", FILE]);
        assert!(
            text(&out).contains("`corpus/b.txt`: the original crashes"),
            "{}",
            text(&out)
        );
        let live = json(&dir, &[]);
        let crash = live["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["input"] == "corpus/b.txt");
        let pinned = format!("{accept}difference = {}\n", crash.unwrap()["difference"]);
        write(&dir, "riir.toml", format!("{contract}{pinned}"));
        save(&dir);

        let verdict = |args: &[&str]| {
            let mut report = json(&dir, args);
            let fields = report.as_object_mut().unwrap();
            fields.retain(|name, _| !name.contains("speed") && !name.ends_with("_ms"));
            fields.remove("slower_cases");
            fields.remove("old_recorded");
            // How it was asked is not part of the verdict.
            fields.remove("conditions");
            for case in report["cases"].as_array_mut().unwrap() {
                case.as_object_mut()
                    .unwrap()
                    .retain(|name, _| !name.ends_with("_ms"));
            }
            report
        };
        for (new, matched, accepted) in [("new.sh", 3, 1), ("bad.sh", 0, 0)] {
            let new = format!("sh {new} {{}} {{out}}");
            let live = verdict(&["--new", &new]);
            let _ = std::fs::remove_file(dir.join("other.dat"));
            let recorded = verdict(&["--new", &new, "--old-recorded", FILE]);
            let _ = std::fs::remove_file(dir.join("other.dat"));
            assert_eq!(live["matched"], matched, "{live}");
            assert_eq!(live["accepted"], accepted, "{live}");
            assert_eq!(live, recorded);
        }

        // The original against its own recording: also the crash is the same as then.
        let named = format!("[diff]\nold_recorded = '{FILE}'\n");
        let named = format!("{contract}{pinned}").replace("[diff]\n", &named);
        write(&dir, "riir.toml", named);
        let out = run(&dir, &["status", "--check-old"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Without a contract, the names of the cases must not depend on where the project is.
    #[test]
    fn works_without_a_contract_and_from_another_directory() {
        let dir = project("moves", "");
        std::fs::remove_file(dir.join("riir.toml")).unwrap();
        let inputs = ["--inputs", "corpus"];
        let out = riir(
            &dir,
            &[&["--old", "cat {}", "--save-old", "o.jsonl"][..], &inputs].concat(),
        );
        assert_eq!(out.status.code(), Some(0), "{}", text(&out));
        let moved = dir.with_extension("moved");
        let _ = std::fs::remove_dir_all(&moved);
        std::fs::rename(&dir, &moved).unwrap();
        let args = ["--new", "cat {}", "--old-recorded", "o.jsonl"];
        let report = json(&moved, &[&args[..], &inputs].concat());
        assert_eq!(report["matched"], 2, "{report}");
        let _ = std::fs::remove_dir_all(&moved);
    }

    /// The original gets a fix after it was recorded. The port still matches the recording.
    #[test]
    fn an_original_that_changed_is_noticed() {
        let contract = CONTRACT
            .replace(
                "clean_env = true",
                "clean_env = true\nold_sources = ['old']",
            )
            .replace("sh legacy.sh", "old/legacy.sh");
        let dir = project("drift", &contract);
        write(&dir, "words.txt", "a b\n");
        std::fs::create_dir_all(dir.join("old/__pycache__")).unwrap();
        // The second case has no input: it reads its stdin.
        let script = "#!/bin/sh\n[ -f \"$1\" ] && exec tr a-z A-Z < \"$1\"\ntr a-z A-Z\n";
        write(&dir, "old/legacy.sh", script);
        write(&dir, "old/table.txt", "x\n");
        let new = ["--new", "sh old/legacy.sh {}"];
        let mode = |mode: u32| {
            use std::os::unix::fs::PermissionsExt;
            let script = dir.join("old/legacy.sh");
            std::fs::set_permissions(script, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o755);
        save(&dir);
        let check = |status: i32, says: &[&str]| {
            let out = run(&dir, &["status", "--check-old"]);
            assert_eq!(out.status.code(), Some(status), "{}", text(&out));
            for says in says {
                assert!(text(&out).contains(says), "{says}: {}", text(&out));
            }
        };
        let stale = |why: &str| {
            let out = riir(&dir, &new);
            assert_eq!(out.status.code(), Some(2), "{}", text(&out));
            assert!(text(&out).contains(why), "{why}: {}", text(&out));
            assert!(text(&out).contains("status --check-old"), "{}", text(&out));
        };
        assert_eq!(riir(&dir, &new).status.code(), Some(0));
        // Left by running it.
        write(&dir, "old/__pycache__/legacy.pyc", "x");
        assert_eq!(riir(&dir, &new).status.code(), Some(0));
        check(0, &["in all 3 cases", "up to date"]);

        // Other source, same answers.
        write(&dir, "old/table.txt", "y\n");
        write(&dir, "old/more.txt", "");
        stale("the original changed after it was recorded: `old/table.txt`");
        stale("the original has a new file: `old/more.txt`");
        check(
            1,
            &[
                "in all 3 cases",
                "`old/table.txt`",
                "--save-old tests/original.jsonl",
            ],
        );
        write(&dir, "old/table.txt", "x\r\n");
        stale("only the line endings of the original file changed");
        write(&dir, "old/table.txt", "x\n");
        std::fs::rename(dir.join("old/more.txt"), dir.join("more.txt")).unwrap();

        // Other answers.
        write(
            &dir,
            "old/legacy.sh",
            script.replace("a-z A-Z <", "a-n A-N <"),
        );
        check(
            1,
            &[
                "something else now in 2 of 3 cases",
                "`old/legacy.sh`",
                "old: UNO",
                "new: uNo",
            ],
        );
        let out = run(&dir, &["status", "--check-old", "--json"]);
        let drift: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(drift["holds"], false, "{drift}");
        assert_eq!(drift["drifted"][1]["input"], "corpus/b.txt", "{drift}");
        write(&dir, "old/legacy.sh", script);

        // An original that can't run has not changed.
        mode(0o644);
        check(2, &["the original does not run here", "not executable"]);

        // It is gone: whoever takes it out of the contract says so.
        std::fs::remove_dir_all(dir.join("old")).unwrap();
        let gone = ["--new", "tr a-z A-Z"];
        let out = riir(&dir, &gone);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(
            text(&out).contains("take `old_sources` out"),
            "{}",
            text(&out)
        );
        write(
            &dir,
            "riir.toml",
            contract.replace("old_sources = ['old']", ""),
        );
        let out = riir(&dir, &gone);
        // `extra` is an argument that `tr` doesn't take.
        assert!(text(&out).contains("2 match"), "{}", text(&out));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
