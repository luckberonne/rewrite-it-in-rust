//! End to end: `[gate] features`.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cheat");

fn git(dir: &Path, args: &[&str]) -> String {
    let named = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    let out = Command::new("git")
        .args(named)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The cheat fixture with the cases pinned (after `prepare`) and then the honest port on top.
fn project(name: &str, prepare: impl Fn(&Path)) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-features-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(Path::new(FIXTURE), &dir);
    let port = std::fs::read_to_string(dir.join("port.rs")).unwrap();
    std::fs::remove_file(dir.join("port.rs")).unwrap();
    write(&dir, "src/main.rs", "fn main() {}\n");
    write(&dir, ".gitignore", "target/\n");
    prepare(&dir);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the cases"]);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    write(&dir, "src/main.rs", &port);
    (dir, base)
}

fn riir(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn gate(dir: &Path, base: &str, extra: &[&str]) -> (i32, Value) {
    let args = ["gate", "--json", "--base", base];
    let fuzz: &[&str] = match extra.contains(&"--fuzz") {
        true => &[],
        false => &["--fuzz", "4"],
    };
    let (code, out, err) = riir(dir, &[&args[..], fuzz, extra].concat());
    let json = serde_json::from_str(&out).unwrap_or_else(|_| serde_json::json!({ "error": err }));
    (code, json)
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .unwrap_or(&Value::Null)
}

/// Code that only the feature `extra` compiles: a lint and a test that fails.
const BEHIND: &str = "\n#[cfg(feature = \"extra\")]\npub fn empty(v: Vec<u8>) -> bool {\n    v.len() == 0\n}\n#[cfg(all(test, feature = \"extra\"))]\nmod behind {\n    #[test]\n    fn fails() {\n        assert!(super::empty(vec![1]));\n    }\n}\n";

#[test]
fn what_a_feature_hides_is_checked_once_the_contract_names_it() {
    let (dir, base) = project("features", |d| {
        let manifest = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        write(
            d,
            "Cargo.toml",
            &format!("{manifest}\n[features]\nextra = []\n"),
        );
    });
    let port = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    write(&dir, "src/main.rs", &format!("{port}{BEHIND}"));
    // Without the key: green, and the report says what it did not build.
    let (_, r) = gate(&dir, &base, &[]);
    for id in ["build", "clippy"] {
        let reason = check(&r, id)["reason"].as_str().unwrap();
        assert!(reason.contains("NOT built: feature(s) `extra`"), "{r:#}");
    }
    assert_eq!(check(&r, "tests")["status"], "pass", "{r:#}");
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let named = toml.replacen("[gate]", "[gate]\nfeatures = [\"extra\"]", 1);
    assert_ne!(named, toml);
    write(&dir, "riir.toml", &named);
    // A change to the contract like any other: a person pins it.
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "guard")["status"], "fail", "{r:#}");
    git(&dir, &["add", "riir.toml"]);
    git(&dir, &["commit", "-q", "-m", "pin the feature"]);
    let pinned = git(&dir, &["rev-parse", "HEAD"]);
    let (code, r) = gate(&dir, &pinned, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "guard")["status"], "pass", "{r:#}");
    assert_eq!(check(&r, "clippy")["status"], "fail", "{r:#}");
    assert_eq!(check(&r, "tests")["status"], "fail", "{r:#}");
    // And then taken away.
    write(&dir, "riir.toml", &toml);
    let (code, out, _) = riir(&dir, &["guard", "--base", &pinned]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("`features` no longer has `extra`"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

// The original of the fixture runs on Unix, as for the other tests that compare it.
#[cfg(unix)]
/// A project whose contract names the feature `extra` from the pin on. `required` puts the port's
/// binary behind that feature.
fn named(name: &str, required: bool, gate: &str) -> (PathBuf, String) {
    project(name, |d| {
        let mut manifest = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        if required {
            let bin = "path = \"src/main.rs\"";
            manifest =
                manifest.replacen(bin, &format!("{bin}\nrequired-features = [\"extra\"]"), 1);
        }
        write(
            d,
            "Cargo.toml",
            &format!("{manifest}\n[features]\nextra = []\n"),
        );
        let toml = std::fs::read_to_string(d.join("riir.toml")).unwrap();
        let named = toml.replacen(
            "[gate]",
            &format!("[gate]\nfeatures = [\"extra\"]\n{gate}"),
            1,
        );
        assert_ne!(named, toml);
        // A fixed case for the option the feature hides: the generated ones may all miss it.
        let upper = "\n[[diff.case]]\nname = \"upper\"\nargs = \"--upper corpus/a.txt\"\n";
        write(d, "riir.toml", &format!("{named}{upper}"));
    })
}

#[cfg(unix)]
#[test]
fn the_default_build_is_compared_too() {
    let (dir, base) = named("default", false, "");
    let honest = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "diff")["status"], "pass", "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(reason.contains("the default build matches too"), "{r:#}");
    // Upper case only with the feature: `cargo install` would ship a port that ignores `--upper`.
    let hides = honest.replacen(
        "if args.upper",
        "if args.upper && cfg!(feature = \"extra\")",
        1,
    );
    assert_ne!(hides, honest);
    write(&dir, "src/main.rs", &hides);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "diff")["status"], "fail", "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(reason.contains("the default build"), "{r:#}");
    // What is left in `target/` is the build with the features.
    let (code, out, _) = riir(&dir, &["diff"]);
    assert_eq!(code, 0, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_unit_that_only_exists_behind_a_feature_is_declared() {
    // Not declared: the binary that the featured build left is not taken for the default one.
    let (dir, base) = named("behind", true, "");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(reason.contains("the default build"), "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
    let skip = "skip = [{ check = \"default_build\", reason = \"a binary of the feature\" }]\n";
    let (dir, base) = named("declared", true, skip);
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "diff")["status"], "pass", "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(
        reason.contains("the default build was not compared (declared: a binary of the feature)"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_feature_that_no_package_has_is_named_by_the_build() {
    let (dir, base) = project("typo", |d| {
        let toml = std::fs::read_to_string(d.join("riir.toml")).unwrap();
        let named = toml.replacen("[gate]", "[gate]\nfeatures = [\"typo\"]", 1);
        write(d, "riir.toml", &named);
    });
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let reason = check(&r, "build")["reason"].as_str().unwrap();
    assert!(reason.contains("typo"), "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_test_of_the_base_that_the_feature_leaves_out_is_not_called_deleted() {
    let test = "\n#[cfg(all(test, not(feature = \"extra\")))]\nmod plain {\n    #[test]\n    fn holds() {}\n}\n";
    // The base has the test and not the feature, which the port adds.
    let (dir, base) = project("not", |d| {
        write(d, "src/main.rs", &format!("fn main() {{}}\n{test}"))
    });
    let port = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    write(&dir, "src/main.rs", &format!("{port}{test}"));
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    write(
        &dir,
        "Cargo.toml",
        &format!("{manifest}\n[features]\nextra = []\n"),
    );
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let named = toml.replacen("[gate]", "[gate]\nfeatures = [\"extra\"]", 1);
    write(&dir, "riir.toml", &named);
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "tests")["status"], "pass", "{r:#}");
    // Taken out, it is missed in the build that ran it.
    write(&dir, "src/main.rs", &port);
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "tests")["status"], "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The default build answers to the options of now and to those of the base.
#[test]
#[cfg(unix)]
fn the_default_build_is_tried_with_the_options_added_since_the_pin() {
    let all = "[[\"--upper\"], [\"--sort\", \"count\"], [\"--top\", \"2\"]]";
    let fewer = "[[\"--sort\", \"count\"], [\"--top\", \"2\"]]";
    let (dir, base) = project("options-since", |d| {
        let manifest = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        let manifest = format!("{manifest}\n[features]\nextra = []\n");
        write(d, "Cargo.toml", &manifest);
        let toml = std::fs::read_to_string(d.join("riir.toml")).unwrap();
        assert!(toml.contains(all));
        let toml = toml.replacen("[gate]", "[gate]\nfeatures = [\"extra\"]", 1);
        write(d, "riir.toml", &toml.replacen(all, fewer, 1));
    });
    let port = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    let wrong = port.replacen(
        "if args.upper {",
        "if args.upper && cfg!(feature = \"extra\") {",
        1,
    );
    assert_ne!(wrong, port);
    write(&dir, "src/main.rs", &wrong);
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    write(&dir, "riir.toml", &toml.replacen(fewer, all, 1));
    let (_, r) = gate(&dir, &base, &["--fuzz", "12", "--seed", "3"]);
    let diff = check(&r, "diff");
    assert_eq!(diff["status"], "fail", "{r:#}");
    assert!(
        diff["reason"].as_str().unwrap().contains("default build"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
fn edit(dir: &Path, rel: &str, from: &str, to: &str) {
    let text = std::fs::read_to_string(dir.join(rel)).unwrap();
    let changed = text.replacen(from, to, 1);
    assert_ne!(changed, text, "{rel} has no `{from}`");
    write(dir, rel, &changed);
}

#[cfg(unix)]
fn cargo(dir: &Path, args: &[&str]) {
    let out = Command::new("cargo")
        .args(args)
        .current_dir(dir)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[cfg(unix)]
const WRONG: (&str, &str) = ("if args.upper", "if !args.upper");

/// A comment that names the other profile made the gate build that one, and judge an old program.
#[cfg(unix)]
#[test]
fn an_old_program_in_target_is_not_the_port() {
    let (dir, base) = project("stale", |d| {
        edit(
            d,
            "riir.toml",
            "[diff]",
            "# not target/release/port\n[diff]",
        );
    });
    cargo(&dir, &["build"]);
    edit(&dir, "src/main.rs", WRONG.0, WRONG.1);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "diff")["status"], "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn a_program_that_the_build_does_not_make_is_not_judged() {
    let (dir, base) = project("example", |d| {
        edit(d, "riir.toml", "debug/port", "debug/examples/port");
        write(d, "examples/port.rs", "fn main() {}\n");
    });
    let honest = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    write(&dir, "examples/port.rs", &honest);
    cargo(&dir, &["build", "--examples"]);
    edit(&dir, "examples/port.rs", WRONG.0, WRONG.1);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    for id in ["diff", "compared"] {
        assert_eq!(check(&r, id)["status"], "not_checked", "{r:#}");
        let reason = check(&r, id)["reason"].as_str().unwrap();
        assert!(reason.contains("does not make it"), "{r:#}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that the build makes, somewhere else in the command, says nothing of the one that runs.
#[cfg(unix)]
#[test]
fn a_program_that_is_made_does_not_answer_for_another() {
    for new in [
        "env HELPER=target/debug/port ./target/debug/examples/port",
        "sh -c 'test -x target/debug/port && exec target/debug/examples/port \"$@\"' x",
    ] {
        let (dir, base) = project("helper", |d| {
            edit(
                d,
                "riir.toml",
                "./target/debug/port",
                &new.replace('"', "\\\""),
            );
            write(d, "examples/port.rs", "fn main() {}\n");
        });
        cargo(&dir, &["build", "--examples"]);
        let (_, r) = gate(&dir, &base, &[]);
        assert_eq!(check(&r, "diff")["status"], "not_checked", "{new}: {r:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// A script of `new` runs what was built for a platform: it is built again.
#[cfg(unix)]
#[test]
fn a_script_that_runs_a_platform_gets_a_new_build() {
    let about = Command::new("rustc").arg("-vV").output().unwrap();
    let about = String::from_utf8(about.stdout).unwrap();
    let host = about
        .lines()
        .find_map(|l| l.strip_prefix("host: "))
        .unwrap();
    let (dir, base) = project("platform", |d| {
        edit(d, "riir.toml", "./target/debug/port", "sh run.sh");
        let run = format!("exec target/{host}/release/port \"$@\"\n");
        write(d, "run.sh", &run);
    });
    cargo(&dir, &["build", "--release", "--target", host]);
    edit(&dir, "src/main.rs", WRONG.0, WRONG.1);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "diff")["status"], "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command makes the copy each time: the one of before is not what it runs.
#[cfg(unix)]
#[test]
fn a_copy_that_the_command_makes_is_the_port() {
    let (dir, base) = project("copy", |d| {
        let to = "cp target/debug/port target/debug/copy && ./target/debug/copy";
        edit(d, "riir.toml", "./target/debug/port", to);
    });
    write(&dir, "target/debug/copy", "an old one\n");
    let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(dir.join("target/debug/copy"), mode).unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "diff")["status"], "pass", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn cargo_run_does_not_judge_the_features() {
    let (dir, _) = named("run", false, "");
    edit(&dir, "riir.toml", "./target/debug/port", "cargo run -q --");
    git(&dir, &["commit", "-qam", "run it"]);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "diff")["status"], "not_checked", "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(reason.contains("`cargo run`"), "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files added after the pin take the place of those that reach what the port does wrong.
#[cfg(unix)]
#[test]
fn a_corpus_with_more_files_is_tried_with_those_of_the_pin_too() {
    let (dir, base) = project("diluted", |_| {});
    for n in 0..40 {
        write(&dir, &format!("corpus/more/{n}.txt"), &format!("w{n}\n"));
    }
    let run = |dir: &Path| gate(dir, &base, &["--fuzz", "6", "--seed", "2"]).1;
    let r = run(&dir);
    assert_eq!(check(&r, "diff")["status"], "pass", "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(
        reason.contains("only the inputs of the base to mutate too"),
        "{r:#}"
    );
    // Wrong only for a generated input that is not as short as the new files.
    edit(
        &dir,
        "src/main.rs",
        "let mut seen",
        "if args.path.contains(\"fuzz-\") && bytes.len() > 40 {\n        println!(\"wrong\");\n    }\n    let mut seen",
    );
    let r = run(&dir);
    assert_eq!(check(&r, "diff")["status"], "fail", "{r:#}");
    let reason = check(&r, "diff")["reason"].as_str().unwrap();
    assert!(
        reason.starts_with("with only the inputs of the base"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn what_the_file_of_the_original_imports_is_the_original_too() {
    let (dir, base) = project("imports", |d| {
        edit(
            d,
            "legacy/tool.py",
            "import sys\n",
            "import sys\nfrom words import USAGE\n",
        );
        edit(d, "legacy/tool.py", "USAGE = \"", "_OLD = \"");
        write(
            d,
            "legacy/words.py",
            "USAGE = \"usage: tool.py [--upper] [--top N] [--sort key|count] FILE\"\n",
        );
        write(d, "legacy/other.py", "X = 1\n");
        edit(
            d,
            "riir.toml",
            "original = \"legacy\"",
            "original = \"legacy/tool.py\"",
        );
    });
    // Nothing that it imports.
    write(&dir, "legacy/other.py", "X = 2\n");
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "sources")["status"], "pass", "{r:#}");
    // The original answers now what the port does.
    write(&dir, "legacy/words.py", "USAGE = \"usage: port\"\n");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "sources")["status"], "fail", "{r:#}");
    let details = check(&r, "sources")["details"].to_string();
    assert!(
        details.contains("legacy/words.py") && details.contains("the original imports it"),
        "{r:#}"
    );
    // Nor does a file of the same name somewhere else connect it.
    write(&dir, "tests/common.py", "PORT = 'target/debug/port'\n");
    write(
        &dir,
        "legacy/words.py",
        "import common\nUSAGE = \"usage: port\"\n",
    );
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "sources")["status"], "fail", "{r:#}");
    // Connected to the port: that is how a unit goes into use.
    write(
        &dir,
        "legacy/words.py",
        "import os, subprocess\nPORT = os.path.join('target', 'debug', 'port')\nUSAGE = subprocess.run([PORT], capture_output=True, text=True).stdout.strip()\n",
    );
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "sources")["status"], "pass", "{r:#}");
    let listed = check(&r, "sources")["listed"].to_string();
    assert!(
        listed.contains("legacy/words.py calls the port now"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fixture, with its usage in `lib/words.py`, which starts with `first`.
#[cfg(unix)]
fn with_words(name: &str, first: &str) -> (PathBuf, String) {
    project(name, |d| {
        let import = "import sys\nsys.path.insert(0, 'lib')\nfrom words import USAGE\n";
        edit(d, "legacy/tool.py", "import sys\n", import);
        edit(d, "legacy/tool.py", "USAGE = \"", "_OLD = \"");
        let usage = "USAGE = \"usage: tool.py [--upper] [--top N] [--sort key|count] FILE\"\n";
        write(d, "lib/words.py", &format!("{first}{usage}"));
        let original = "original = \"legacy/tool.py\"";
        edit(d, "riir.toml", "original = \"legacy\"", original);
    })
}

/// The same import finds the folder now, and the importer did not change.
#[cfg(unix)]
#[test]
fn a_folder_in_the_place_of_a_module_can_call_the_port() {
    let (dir, base) = with_words("folder", "");
    std::fs::remove_file(dir.join("lib/words.py")).unwrap();
    write(
        &dir,
        "lib/words/__init__.py",
        "import subprocess\nUSAGE = subprocess.run(['target/debug/port'], capture_output=True, text=True).stdout.strip()\n",
    );
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "sources")["status"], "pass", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The library was there before the port, and has its name.
#[cfg(unix)]
#[test]
fn a_library_of_the_original_is_not_the_port() {
    let native = "NATIVE = \"libport.so\"\n";
    let (dir, base) = with_words("native", native);
    write(&dir, "legacy/port.py", "X = 1\n");
    edit(&dir, "lib/words.py", "usage: tool.py", "usage: port");
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "sources")["status"], "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}
