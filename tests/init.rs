//! `cargo riir init`: the first contract of a program, and what a new user meets before the gate.

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) -> (i32, String) {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn riir(dir: &Path, args: &[&str]) -> (i32, String) {
    let all = [&["riir"], args].concat();
    run(dir, env!("CARGO_BIN_EXE_cargo-riir"), &all)
}

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-init-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// A program of some length, which a port does not contain.
const ORIGINAL: &str = "import sys\n\n\ndef show(path):\n    with open(path) as handle:\n        for number, line in enumerate(handle):\n            sys.stdout.write(line)\n\n\nshow(sys.argv[1])\n";

#[test]
fn writes_a_contract_and_the_lines_of_gitignore() {
    let dir = project(
        "writes",
        &[
            ("word-count.py", ORIGINAL),
            (".gitignore", "/target\nnotes"),
        ],
    );
    let (code, out) = riir(&dir, &["init", "./word-count.py"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cargo riir unit pin word-count"), "{out}");
    let contract = dir.join("riir.toml");
    let loaded = cargo_riir::contract::load(&contract).unwrap();
    let python = if cfg!(windows) { "python" } else { "python3" };
    assert_eq!(loaded.old, format!("{python} word-count.py {{}}"));
    assert_eq!(loaded.new, "./target/release/word-count {}");
    assert!(read(&dir, "riir.toml").contains("original = \"word-count.py\""));
    assert_eq!(
        read(&dir, ".gitignore"),
        "/target\nnotes\n.riir/\n__pycache__/\n"
    );

    // A second run changes nothing.
    let before = read(&dir, "riir.toml");
    let (code, out) = riir(&dir, &["init", "word-count.py", "--old", "cat {}"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("never replaces"), "{out}");
    assert_eq!(read(&dir, "riir.toml"), before);
}

#[test]
fn takes_the_binary_from_cargo_toml_and_the_command_from_old() {
    let dir = project(
        "old",
        &[
            ("legacy/tool.c", "int main(void) { return 0; }\n"),
            (
                "Cargo.toml",
                "[package]\nname = \"fresh\"\nversion = \"0.1.0\"\n",
            ),
        ],
    );
    let (code, out) = riir(&dir, &["init", "legacy/tool.c"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("--old"), "{out}");
    assert!(!dir.join("riir.toml").exists());

    let (code, out) = riir(&dir, &["init", "legacy", "--old", "./legacy/tool \"{}\""]);
    assert_eq!(code, 0, "{out}");
    let loaded = cargo_riir::contract::load(&dir.join("riir.toml")).unwrap();
    assert_eq!(loaded.old, "./legacy/tool \"{}\"");
    assert_eq!(loaded.new, "./target/release/fresh {}");
}

#[test]
fn refuses_what_is_not_in_the_project() {
    let dir = project("outside", &[("in/a.py", ORIGINAL), ("b.py", ORIGINAL)]);
    let inner = dir.join("in");
    for original in ["../b.py", "none.py", "."] {
        let (code, out) = riir(&inner, &["init", original]);
        assert_eq!(code, 2, "{original}: {out}");
        assert!(!inner.join("riir.toml").exists(), "{original}");
    }
}

#[test]
fn says_that_init_writes_the_contract() {
    let dir = project("hints", &[("a.py", ORIGINAL)]);
    for args in [&["diff"][..], &["diff", "--self-check"], &["next"]] {
        let (_, out) = riir(&dir, args);
        assert!(out.contains("cargo riir init"), "{args:?}: {out}");
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"python3 a.py {}\"\nnew = \"./target/release/a {}\"\n",
    )
    .unwrap();
    let (_, out) = riir(&dir, &["next"]);
    assert!(out.contains("no `original` in [gate]"), "{out}");
}

#[cfg(unix)]
fn commit(dir: &Path) {
    for args in [
        &["add", "-A"][..],
        &["commit", "-q", "--allow-empty", "-m", "c"],
    ] {
        let identity = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ];
        let (code, out) = run(dir, "git", &[&identity[..], args].concat());
        assert_eq!(code, 0, "{out}");
    }
}

/// From `init` to a pass, with nothing written by hand but the cases and the port.
#[cfg(unix)]
#[test]
fn the_contract_it_writes_passes_the_gate_with_a_right_port() {
    let text = "a line long enough to be looked for in the port\nand a second one\n";
    let dir = project("gate", &[("show.py", ORIGINAL), ("tests/parity/a", text)]);
    assert_eq!(run(&dir, "git", &["init", "-q"]).0, 0);
    let (code, out) = riir(&dir, &["init", "show.py", "--old", "cat {}"]);
    assert_eq!(code, 0, "{out}");
    commit(&dir);
    let (code, out) = riir(&dir, &["unit", "pin", "show"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Warning"), "{out}");

    std::fs::create_dir(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"show\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("src/main.rs"),
        "use std::io::Write;\n\nfn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    match std::fs::read(path) {\n        Ok(bytes) => std::io::stdout().write_all(&bytes).unwrap(),\n        Err(_) => std::process::exit(1),\n    }\n}\n",
    )
    .unwrap();
    let (code, out) = riir(&dir, &["gate", "--unit", "show", "--fuzz", "100"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("commit the port with riir.migrate.toml"),
        "{out}"
    );

    // What the runs left in `.riir/` is not work to commit.
    std::fs::create_dir_all(dir.join(".riir")).unwrap();
    std::fs::write(dir.join(".riir/failed.json"), "{}").unwrap();
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    let (_, out) = riir(&dir, &["next", "--resume", "--json"]);
    assert!(out.contains("src/main.rs"), "{out}");
    assert!(!out.contains(".riir/"), "{out}");
}

#[cfg(unix)]
#[test]
fn pin_warns_of_a_contract_that_the_gate_cannot_pass() {
    let dir = project(
        "warns",
        &[
            ("show.py", ORIGINAL),
            ("tests/parity/a", "x\n"),
            (
                "riir.toml",
                "[diff]\nold = \"cat {}\"\nnew = \"./target/release/show {}\"\ninputs = [\"tests/parity\"]\n",
            ),
        ],
    );
    assert_eq!(run(&dir, "git", &["init", "-q"]).0, 0);
    commit(&dir);
    let (code, out) = riir(&dir, &["unit", "pin", "show"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Warning") && out.contains("[gate]"), "{out}");
}

#[test]
fn a_new_user_is_told_what_comes_next() {
    let dir = project("next-steps", &[("tool.py", ORIGINAL)]);
    let (code, out) = riir(&dir, &["plan", ".", "-o", "RIIR_PLAN.md"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("cargo riir init <its file>"), "{out}");

    let (code, out) = riir(&dir, &["init", "tool.py"]);
    assert_eq!(code, 0, "{out}");
    // The example of a case that the contract shows is a case once uncommented.
    let contract = dir.join("riir.toml");
    let text = read(&dir, "riir.toml");
    let example: String = text
        .lines()
        .filter_map(|l| l.strip_prefix("#   "))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(example.starts_with("[[diff.case]]\n"), "{text}");
    std::fs::write(&contract, format!("{text}\n{example}")).unwrap();
    cargo_riir::contract::load(&contract).unwrap();
    let table: toml::Table = toml::from_str(&read(&dir, "riir.toml")).unwrap();
    assert_eq!(table["diff"]["case"].as_array().unwrap().len(), 1);

    let (code, out) = riir(&dir, &["plan", ".", "-o", "RIIR_PLAN.md"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("cargo riir init"), "{out}");

    let (code, out) = riir(&dir, &["next"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains(": 1 unit, "), "{out}");
    assert!(out.contains("cargo init --name"), "{out}");
}

fn git(dir: &Path, args: &[&str]) {
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let out = Command::new("git")
        .args(who)
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The steps that `init` prints can be followed as they are, in a program of several modules.
#[test]
fn a_program_of_several_modules_is_pinned_whole() {
    let main = format!("import words\n{ORIGINAL}");
    let dir = project(
        "modules",
        &[
            ("tool.py", &main),
            ("words.py", "def first(text):\n    return text.split()[0]\n"),
        ],
    );
    let (code, out) = riir(&dir, &["init", "tool.py"]);
    assert_eq!(code, 0, "{out}");
    // `tool` is a unit, and the whole has a name of its own.
    let command = "cargo riir unit pin tool-program --whole";
    assert!(out.contains(command), "{out}");
    git(&dir, &["init", "-q", "-b", "main"]);
    let contract = read(&dir, "riir.toml");
    let steps = "\n[[diff.case]]\nname = \"steps\"\nsteps = [\"a\", \"b\"]\n";
    let only_steps = contract
        .replace("inputs = [\"tests/parity\"]\n", "")
        .replace("\n[gate]", "\ncwd = \"fresh\"\n[gate]");
    std::fs::write(dir.join("riir.toml"), format!("{only_steps}{steps}")).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "cases"]);
    let pin = ["unit", "pin", "tool-program", "--whole"];
    let (code, out) = riir(&dir, &pin);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("nothing that `--fuzz` can change"), "{out}");

    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    std::fs::create_dir_all(dir.join("tests/parity")).unwrap();
    std::fs::write(dir.join("tests/parity/a.txt"), "one two\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "inputs"]);
    let (code, out) = riir(&dir, &["next"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("runs tool, not words"), "{out}");
    let (code, out) = riir(&dir, &pin);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Warning"), "{out}");
    let (code, out) = riir(&dir, &["status"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("0 of 1 units ported"), "{out}");
}

/// The contract runs one program: another one of the folder would pass without having run.
#[test]
fn another_program_of_the_folder_stays_out_of_the_pin() {
    let other = ("other.py", "print(1)\n");
    let dir = project("two", &[("tool.py", ORIGINAL), other]);
    let (code, out) = riir(&dir, &["init", "tool.py"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("unit pin tool  "), "{out}");

    let main = format!("import words\n{ORIGINAL}");
    let words = ("words.py", "def first(text):\n    return text.split()[0]\n");
    let dir = project(
        "three",
        &[
            ("tool.py", &main),
            words,
            other,
            ("tests/parity/a.txt", "one two\n"),
        ],
    );
    let (code, out) = riir(&dir, &["init", "tool.py"]);
    assert_eq!(code, 0, "{out}");
    let pin = "unit pin tool-program --whole tool.py words.py";
    assert!(out.contains(pin), "{out}");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "cases"]);
    let (code, out) = riir(&dir, &pin.split(' ').collect::<Vec<_>>());
    assert_eq!(code, 0, "{out}");
    let (_, out) = riir(&dir, &["status"]);
    assert!(out.contains("0 of 2 units ported"), "{out}");
}

#[test]
fn a_driver_that_calls_the_unit_is_no_warning() {
    let call = "import sys\nsys.path.insert(0, 'lib')\nimport words\nprint(words.first(open(sys.argv[1]).read()))\n";
    let dir = project(
        "called",
        &[
            ("call_words.py", call),
            (
                "lib/words.py",
                "def first(text):\n    return text.split()[0]\n",
            ),
            ("tests/parity/a.txt", "one two\n"),
            (
                "riir.toml",
                "[diff]\nold = \"python3 call_words.py {}\"\nnew = \"target/debug/port {}\"\ninputs = [\"tests/parity\"]\n[gate]\noriginal = \"lib\"\n",
            ),
        ],
    );
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "cases"]);
    let (code, out) = riir(&dir, &["unit", "pin", "lib/words"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Warning"), "{out}");
}

#[test]
fn a_contract_that_compares_nothing_can_be_pinned() {
    let skip = |check: &str| format!("[[gate.skip]]\ncheck = \"{check}\"\nreason = \"r\"\n");
    let contract = format!(
        "[diff]\nold = \"python3 tool.py\"\nnew = \"target/debug/port\"\n[[diff.case]]\nname = \"a\"\nargs = \"x\"\n{}{}",
        skip("diff"),
        skip("compared")
    );
    let dir = project("skips", &[("tool.py", ORIGINAL), ("riir.toml", &contract)]);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "cases"]);
    let (code, out) = riir(&dir, &["unit", "pin", "tool"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_unit_that_the_commands_do_not_call_is_said() {
    let main = format!("import words\n{ORIGINAL}");
    let words = "def first(text):\n    return text.split()[0]\n";
    let dir = project(
        "alone",
        &[
            ("tool.py", &main),
            ("words.py", words),
            ("tests/parity/a.txt", "one two\n"),
        ],
    );
    let (code, out) = riir(&dir, &["init", "tool.py"]);
    assert_eq!(code, 0, "{out}");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "cases"]);
    let (code, out) = riir(&dir, &["unit", "pin", "words"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Warning: `old` in riir.toml runs tool, not words"),
        "{out}"
    );
}

#[test]
fn a_contract_with_cases_and_no_inputs_yet_says_what_to_do() {
    let dir = project("no-inputs", &[("tool.py", ORIGINAL)]);
    let (code, out) = riir(&dir, &["init", "tool.py"]);
    assert_eq!(code, 0, "{out}");
    let text = read(&dir, "riir.toml");
    let case = "\n[[diff.case]]\nname = \"none\"\nargs = \"\"\n";
    std::fs::write(dir.join("riir.toml"), format!("{text}{case}")).unwrap();
    let (code, out) = riir(&dir, &["diff"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("take `inputs` out"), "{out}");
}
