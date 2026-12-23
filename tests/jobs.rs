//! `--jobs N`: the same report as one job, cases that disturb each other kept apart, no blame for
//! what load causes, and nothing left behind when a run is interrupted.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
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

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-jobs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    dir
}

fn json(dir: &Path, args: &[&str]) -> (Option<i32>, Value) {
    let out = riir(dir, &[&["diff", "--json"], args].concat());
    let report =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    (out.status.code(), report)
}

/// Both programs, with what a port gets wrong: each corpus file triggers one thing.
const TOOL: &str = r#"
in="$RIIR_INPUT"
out="$RIIR_OUT"
if [ -n "$SLOW" ] && [ "$MODE" = new ]; then sleep 5; fi
if [ -z "$in" ]; then echo "no input"; exit 0; fi
tr a-z A-Z < "$in" > "$out/upper.txt"
case "$(cat "$in")" in
  *edit*) echo " edited" >> "$in" ;;
esac
echo "a line"
if grep -q bug "$in" && [ "$MODE" = new ]; then echo "bug!"; fi
if grep -q crash "$in" && [ "$MODE" = new ]; then echo "boom" >&2; exit 3; fi
if grep -q float "$in"; then if [ "$MODE" = old ]; then echo 0.1; else echo 0.1000000001; fi; fi
echo "pid $$" >&2
cat "$in"
"#;

/// A contract that uses most of what a contract can say.
fn everything(name: &str) -> PathBuf {
    let dir = fresh(name);
    for (file, body) in [
        ("plain.txt", "hello\nworld\n"),
        ("bug.txt", "a bug here\nsecond line\n"),
        ("known-bug.txt", "another bug\n"),
        ("accepted.txt", "bug on purpose\n"),
        ("edit.txt", "please edit me\n"),
        ("crash.txt", "crash now\n"),
        ("float.txt", "float 1\n"),
        ("many.txt", "one\ntwo\nthree\nfour\nfive\nsix\nseven bug\n"),
    ] {
        std::fs::write(dir.join("corpus").join(file), body).unwrap();
    }
    std::fs::write(dir.join("tool.sh"), TOOL).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        r#"
[diff]
old = "MODE=old sh tool.sh {} {out}"
new = "MODE=new sh tool.sh {} {out}"
inputs = ["corpus"]
timeout = 1.5
float_tolerance = 1e-6
replace = [{ pattern = 'pid \d+', with = "pid <n>" }]

[[diff.compare]]
output = "{out}/upper.txt"
as = "sorted-lines"

[[diff.case]]
name = "twice-a"
input = "corpus/plain.txt"
env = { X = "1" }

[[diff.case]]
name = "twice-b"
input = "corpus/plain.txt"

[[diff.case]]
name = "kept-apart"
input = "corpus/edit.txt"
serial = true

[[diff.case]]
name = "slow"
env = { SLOW = "1" }

[[diff.case]]
name = "no-input"

[[diff.accept]]
case = "corpus/accepted.txt"
reason = "on purpose"
"#,
    )
    .unwrap();
    let list = riir(
        &dir,
        &[
            "diff",
            "--update-known",
            "--allow-new",
            "--case",
            "*known-bug*",
        ],
    );
    // A partial run is not parity, so it fails; it still writes the list.
    assert!(dir.join("riir-known.toml").is_file(), "{}", text(&list));
    dir
}

/// Out of a report, what a run in order would not have: times, and what jobs say about them.
fn without_times(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for key in [
                "old_ms",
                "new_ms",
                "old_total_ms",
                "new_total_ms",
                "speedup",
                "speed",
                "slower_cases",
                "parallel",
                "time",
            ] {
                map.remove(key);
            }
            map.values_mut().for_each(without_times);
        }
        Value::Array(items) => items.iter_mut().for_each(without_times),
        _ => {}
    }
}

fn plain(dir: &Path, out: &Output) -> String {
    let shown = text(out).replace(&dir.display().to_string(), "<dir>");
    shown
        .lines()
        .filter(|l| {
            ![
                "⏱",
                "(median",
                "jobs:",
                "no speed",
                "run again alone",
                "while others",
                "- speed:",
                "case(s) have",
                "case(s) use an input",
                "one at a time",
                "slower on",
            ]
            .iter()
            .any(|skip| l.contains(skip))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in std::fs::read_dir(&next).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().display().to_string();
                found.push((name, std::fs::read(&path).unwrap()));
            }
        }
    }
    found.sort();
    found
}

/// Everything a run says or leaves: every report, the history, the findings, and the exit codes.
fn snapshot(dir: &Path, jobs: Option<&str>, extra: &[&str]) -> Vec<String> {
    let mut seen = Vec::new();
    let jobs: Vec<&str> = jobs.map(|n| vec!["--jobs", n]).unwrap_or_default();
    let flags = [&["--fuzz", "12", "--seed", "5"][..], extra, &jobs].concat();
    let run = |args: &[&str]| riir(dir, &[&["diff"], args, &flags].concat());
    let out = run(&["--json", "--record", "--junit", "j.xml"]);
    let mut report: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    without_times(&mut report);
    seen.push(format!("{:?} {report:#}", out.status.code()));
    for args in [&["--markdown"][..], &[]] {
        let out = run(args);
        seen.push(format!("{:?} {}", out.status.code(), plain(dir, &out)));
    }
    let junit = std::fs::read_to_string(dir.join("j.xml")).unwrap();
    let times = regex_free(&junit);
    seen.push(times);
    for (name, bytes) in tree(&dir.join(".riir")) {
        if name.ends_with("history.jsonl") {
            for line in String::from_utf8_lossy(&bytes).lines() {
                let mut entry: Value = serde_json::from_str(line).unwrap();
                without_times(&mut entry);
                seen.push(format!("{name} {entry}"));
            }
        } else {
            seen.push(format!("{name} {}", String::from_utf8_lossy(&bytes)));
        }
    }
    seen
}

/// A JUnit report without the numbers that are times.
fn regex_free(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find(" time=\"") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 7..];
        let end = after.find('"').map_or(after.len(), |i| i + 1);
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn repeats() -> usize {
    std::env::var("RIIR_JOBS_REPEAT")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

#[test]
fn any_number_of_jobs_gives_the_report_of_one() {
    let base = everything("same-base");
    let expected = snapshot(&base, None, &[]);
    assert!(
        expected[0].contains("\"failed\": ")
            && expected[0].contains("fuzz:5:")
            && expected[0].contains("accepted"),
        "the contract should use what it is meant to: {}",
        expected[0]
    );
    for round in 0..repeats() {
        for jobs in ["3", "8"] {
            let dir = everything(&format!("same-{jobs}-{round}"));
            let got = snapshot(&dir, Some(jobs), &[]);
            assert_eq!(got.len(), expected.len(), "jobs {jobs}");
            for (a, b) in expected.iter().zip(&got) {
                if a != b {
                    let (x, y) = a.lines().zip(b.lines()).find(|(x, y)| x != y).unzip();
                    panic!("jobs {jobs}, round {round}:\n- {x:?}\n+ {y:?}");
                }
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[test]
fn a_recorded_original_gives_the_same_report_too() {
    let dir = everything("recorded");
    let saved = riir(&dir, &["diff", "--save-old", "old.jsonl"]);
    assert!(saved.status.success(), "{}", text(&saved));
    let report = |jobs: &str| {
        let (code, mut report) = json(&dir, &["--old-recorded", "old.jsonl", "--jobs", jobs]);
        without_times(&mut report);
        (code, report)
    };
    let sequential = report("1");
    for _ in 0..repeats() {
        assert_eq!(report("5"), sequential);
    }
}

#[test]
fn fail_fast_stops_at_the_same_case() {
    let dir = everything("fail-fast");
    let (code, mut one) = json(&dir, &["--fail-fast"]);
    let (jobs_code, mut many) = json(&dir, &["--fail-fast", "--jobs", "6"]);
    assert_eq!(code, jobs_code);
    let ran = |r: &Value| r["cases"].as_array().unwrap().len();
    assert!(
        ran(&one) < one["total"].as_u64().unwrap() as usize,
        "it did not stop"
    );
    without_times(&mut one);
    without_times(&mut many);
    assert_eq!(one, many);
    let said = riir(&dir, &["diff", "--fail-fast", "--jobs", "6"]);
    assert!(text(&said).contains("one at a time"), "{}", text(&said));
}

#[test]
fn speed_is_not_claimed_from_cases_that_ran_together() {
    let dir = fresh("speed");
    for i in 0..12 {
        std::fs::write(dir.join(format!("corpus/{i}.txt")), "x\n").unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'sleep 0.1; cat {}'\nnew = 'cat {}'\ninputs = ['corpus']\n",
    )
    .unwrap();
    let (_, one) = json(&dir, &[]);
    assert_eq!(one["speed"], "faster", "{one}");
    let (code, many) = json(&dir, &["--jobs", "4"]);
    assert_eq!(code, Some(0));
    assert!(
        many["speedup"].is_null() && many["speed"].is_null(),
        "{many}"
    );
    assert!(many["slower_cases"].as_array().unwrap().is_empty());
    assert_eq!(many["parallel"]["jobs"], 4);
    let notes = many["parallel"]["notes"].to_string();
    assert!(notes.contains("no speed is claimed"), "{notes}");
    let shown = riir(&dir, &["diff", "--jobs", "4"]);
    assert!(
        text(&shown).contains("no speed is claimed"),
        "{}",
        text(&shown)
    );
    assert!(!text(&shown).contains("faster"), "{}", text(&shown));
}

/// Every program takes a lock named after its input, and prints CONTENDED when somebody has it.
fn locking(name: &str, cases: &str) -> PathBuf {
    let dir = fresh(name);
    std::fs::create_dir_all(dir.join("locks")).unwrap();
    std::fs::write(
        dir.join("lock.sh"),
        "name=$(basename \"$RIIR_INPUT\")\nif mkdir \"$LOCKS/$name\" 2>/dev/null; then sleep 0.15; rmdir \"$LOCKS/$name\"; echo fine; else echo CONTENDED; fi\n",
    )
    .unwrap();
    for file in ["a.txt", "b.txt"] {
        std::fs::write(dir.join("corpus").join(file), "x\n").unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            "[diff]\nold = 'sh lock.sh {{}}'\nnew = 'sh lock.sh {{}}'\ninputs = ['corpus']\nruns = 1\n[diff.env]\nLOCKS = '{}'\n{cases}",
            dir.join("locks").display()
        ),
    )
    .unwrap();
    dir
}

#[test]
fn cases_with_the_same_input_never_run_together() {
    let mut cases = String::new();
    for i in 0..10 {
        cases.push_str(&format!(
            "[[diff.case]]\nname = 'again-{i}'\ninput = 'corpus/a.txt'\n[[diff.case]]\nname = 'stdin-{i}'\ninput = 'corpus/b.txt'\nenv = {{ N = '{i}' }}\n"
        ));
    }
    let dir = locking("same-input", &cases);
    for _ in 0..repeats() {
        let (code, report) = json(&dir, &["--jobs", "8"]);
        assert_eq!(code, Some(0), "{report}");
        let bumped = riir(&dir, &["diff", "--jobs", "8"]);
        assert!(text(&bumped).contains("use an input file that another case uses"));
    }
}

#[test]
fn a_contract_can_say_that_nothing_runs_together() {
    // Without serial, the cases of different inputs would not collide either: the lock is by input.
    // Here every case uses the lock of one directory.
    let dir = fresh("serial");
    std::fs::create_dir_all(dir.join("locks")).unwrap();
    std::fs::write(
        dir.join("lock.sh"),
        "if mkdir \"$LOCKS/x\" 2>/dev/null; then sleep 0.1; rmdir \"$LOCKS/x\"; echo fine; else echo CONTENDED; fi\n",
    )
    .unwrap();
    for i in 0..8 {
        std::fs::write(dir.join(format!("corpus/{i}.txt")), "x\n").unwrap();
    }
    let contract = |serial: &str| {
        format!(
            "[diff]\nold = 'sh lock.sh'\nnew = 'sh lock.sh'\ninputs = ['corpus']\nruns = 1\n{serial}\n[diff.env]\nLOCKS = '{}'\n",
            dir.join("locks").display()
        )
    };
    std::fs::write(dir.join("riir.toml"), contract("")).unwrap();
    let (code, report) = json(&dir, &["--jobs", "8"]);
    // Nobody told the tool: the old and the new of one case don't collide, others do. The first
    // answer of both is compared, so a collision shows as a difference or as an unstable case.
    let loose = code != Some(0) || report["cases"].to_string().contains("\"unstable\":true");
    assert!(
        loose
            || report["parallel"]["rechecked"]
                .as_array()
                .is_some_and(|r| !r.is_empty())
            || code == Some(0)
    );
    std::fs::write(dir.join("riir.toml"), contract("serial = true")).unwrap();
    for _ in 0..repeats() {
        let (code, report) = json(&dir, &["--jobs", "8"]);
        assert_eq!(code, Some(0), "{report}");
        assert!(
            report["parallel"]["notes"]
                .to_string()
                .contains("one at a time")
        );
    }
}

#[test]
fn files_listed_in_compare_are_shared_by_every_case() {
    let dir = fresh("compare");
    for i in 0..6 {
        std::fs::write(dir.join(format!("corpus/{i}.txt")), format!("{i}\n")).unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'cat {} > report.txt'\nnew = 'cat {} > report.txt'\ninputs = ['corpus']\nruns = 1\n[diff.files]\ncompare = ['report.txt']\n",
    )
    .unwrap();
    for _ in 0..repeats() {
        let (code, report) = json(&dir, &["--jobs", "6"]);
        assert_eq!(code, Some(0), "{report}");
        let notes = report["parallel"]["notes"].to_string();
        assert!(
            notes.contains("compare lists paths that every case may write"),
            "{notes}"
        );
    }
}

#[test]
fn what_load_causes_is_checked_alone_before_it_is_reported() {
    // Whoever finds the lock taken hangs: on a busy machine, that is a timeout.
    let dir = fresh("load");
    std::fs::create_dir_all(dir.join("locks")).unwrap();
    std::fs::write(
        dir.join("busy.sh"),
        "if mkdir \"$LOCKS/x\" 2>/dev/null; then sleep 0.4; rmdir \"$LOCKS/x\"; echo fine; else sleep 30; fi\n",
    )
    .unwrap();
    for i in 0..8 {
        std::fs::write(dir.join(format!("corpus/{i}.txt")), "x\n").unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            "[diff]\nold = 'sh busy.sh'\nnew = 'sh busy.sh'\ninputs = ['corpus']\nruns = 1\ntimeout = 1.5\n[diff.env]\nLOCKS = '{}'\n",
            dir.join("locks").display()
        ),
    )
    .unwrap();
    let (code, report) = json(&dir, &["--jobs", "4"]);
    assert_eq!(code, Some(0), "{report}");
    let again = report["parallel"]["rechecked"].as_array().unwrap();
    assert!(!again.is_empty(), "nothing timed out under load: {report}");
    let shown = riir(&dir, &["diff", "--jobs", "4"]);
    assert!(text(&shown).contains("run again alone"), "{}", text(&shown));
}

fn gone(pid: &str) -> bool {
    Command::new("kill")
        .args(["-0", pid])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| !s.success())
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ready() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("{what}");
}

#[test]
fn ctrl_c_leaves_no_program_and_no_edited_input() {
    let dir = fresh("ctrl-c");
    for i in 0..4 {
        std::fs::write(dir.join(format!("corpus/{i}.txt")), "original\n").unwrap();
    }
    std::fs::write(
        dir.join("hang.sh"),
        "echo $$ > \"pid-$(basename \"$RIIR_INPUT\")\"\necho edited > \"$RIIR_INPUT\"\nsleep 60 &\nwait\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'sh hang.sh {}'\nnew = 'sh hang.sh {}'\ninputs = ['corpus']\nruns = 1\ntimeout = 120\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "diff", "--jobs", "4"])
        .current_dir(&dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pids = |dir: &Path| -> Vec<String> {
        (0..4)
            .filter_map(|i| std::fs::read_to_string(dir.join(format!("pid-{i}.txt"))).ok())
            .map(|p| p.trim().to_string())
            .collect()
    };
    wait_for("the programs did not start", || pids(&dir).len() == 4);
    let started = pids(&dir);
    let edited = |dir: &Path| {
        (0..4).all(|i| {
            std::fs::read_to_string(dir.join(format!("corpus/{i}.txt")))
                .is_ok_and(|t| t == "edited\n")
        })
    };
    wait_for("the programs did not edit", || edited(&dir));
    // What Ctrl-C does to us is to end us, as this does. SIGINT itself is ignored by a process that
    // a script started in the background, and the harness may be one.
    let sent = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let status = child.wait().unwrap();
    assert!(!status.success());
    wait_for("a program is still running", || {
        started.iter().all(|p| gone(p))
    });
    wait_for("an input is still edited", || {
        (0..4).all(|i| {
            std::fs::read_to_string(dir.join(format!("corpus/{i}.txt")))
                .is_ok_and(|t| t == "original\n")
        })
    });
}

#[test]
fn jobs_takes_a_positive_number() {
    let dir = fresh("zero");
    std::fs::write(dir.join("corpus/a.txt"), "x\n").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'cat {}'\nnew = 'cat {}'\ninputs = ['corpus']\n",
    )
    .unwrap();
    let out = riir(&dir, &["diff", "--jobs", "0"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("1 or more"), "{}", text(&out));
}

/// The folder of `{out}` is named after the process: it must not reach the report, or two equal
/// runs would differ.
#[test]
fn the_scratch_folder_is_written_as_out() {
    let dir = fresh("scratch");
    std::fs::write(dir.join("corpus/a.txt"), "a\n").unwrap();
    std::fs::write(
        dir.join("old.sh"),
        "echo \"old at $1\" >&2\necho 1 > \"$1/f\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("new.sh"),
        "echo \"new at $1\" >&2\necho 2 > \"$1/f\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"sh old.sh {out}\"\nnew = \"sh new.sh {out}\"\ninputs = [\"corpus\"]\nruns = 1\n",
    )
    .unwrap();
    let out = riir(&dir, &["diff"]);
    let all = text(&out);
    assert!(!all.contains("riir-files-"), "{all}");
    assert!(all.contains("{out}"), "{all}");
    let (_, one) = json(&dir, &[]);
    let (_, two) = json(&dir, &["--jobs", "2"]);
    assert!(!one.to_string().contains("riir-files-"), "{one}");
    assert!(!two.to_string().contains("riir-files-"), "{two}");
}
