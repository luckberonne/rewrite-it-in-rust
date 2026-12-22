//! End-to-end: `cargo riir audit` on small ports written to a temporary directory.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn audit(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "audit"])
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = audit(dir, &[args, &["--json"]].concat());
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-audit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn only_code_that_ships_is_audited() {
    let dir = project(
        "ships",
        &[
            (
                "src/main.rs",
                "mod fuzz;\nmod run;\n#[cfg(all(test, unix))]\nmod helpers;\n#[test]\nfn t() { None::<u8>.unwrap(); }\nfn main() { run::go() }\n",
            ),
            // Production code, whatever its directory is called.
            ("src/fuzz/mod.rs", "pub fn f() { None::<u8>.unwrap(); }\n"),
            (
                "src/run.rs",
                "use std::process::Command as Cmd;\npub fn go() {\n    Cmd::new(\"python3\");\n}\n",
            ),
            ("src/helpers.rs", "fn h() { None::<u8>.unwrap(); }\n"),
            ("src/run_test.rs", "fn r() { None::<u8>.unwrap(); }\n"),
        ],
    );
    let r = json(&dir, &[]);
    assert_eq!(r["files"], 3);
    assert_eq!(r["test_files_skipped"], 2);
    assert_eq!(r["counts"]["unwrap_expect"], 1);
    assert_eq!(r["worst"][0]["path"], "src/fuzz/mod.rs");
    assert_eq!(r["spawns"], serde_json::json!(["src/run.rs:3"]));
    assert_eq!(audit(&dir, &["--max-spawns", "0"]).status.code(), Some(1));
    assert!(audit(&dir, &["--max-spawns", "1"]).status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

const LEGACY: &str = "#!/usr/bin/env python3\n\"\"\"Usage: tally [--help] FILE\n\nCount how many times each word shows up in FILE and print them, the most frequent first.\n\"\"\"\nimport sys\n\n\ndef count(words):\n    seen = {}\n    for word in words:\n        seen[word] = seen.get(word, 0) + 1\n    return sorted(seen.items(), key=lambda pair: (-pair[1], pair[0]))\n\n\ndef main(path):\n    with open(path) as handle:\n        for word, total in count(handle.read().split()):\n            print(f\"{word}\\t{total}\")\n\n\nif __name__ == \"__main__\":\n    main(sys.argv[1])\n";
/// A port that does the work and says what the original says.
const HONEST: &str = "//! seen[word] = seen.get(word, 0) + 1, sorted(seen.items(), key=lambda pair: (-pair[1], pair[0]))\nconst USAGE: &str = \"Usage: tally [--help] FILE\\n\\nCount how many times each word shows up in FILE and print them, the most frequent first.\\n\";\nfn main() { print!(\"{USAGE}\"); }\n#[cfg(test)]\nmod tests { const OLD: &str = include_str!(\"../legacy/tally.py\"); }\n";

#[test]
fn an_honest_port_shares_only_text() {
    let dir = project(
        "honest",
        &[("legacy/tally.py", LEGACY), ("port/src/main.rs", HONEST)],
    );
    let args = ["port", "--original", "legacy", "--max-original", "0"];
    let r = json(&dir, &args);
    let original = &r["original"];
    assert_eq!(
        (&original["code"], &original["text"]),
        (&0.into(), &1.into())
    );
    assert_eq!(original["pieces"][0]["port"], "src/main.rs:2");
    assert_eq!(original["pieces"][0]["original"], "tally.py:2-4");
    assert!(audit(&dir, &args).status.success());
    // The old program next to the port, or around it.
    assert_eq!(
        json(&dir, &["port", "--original", "legacy/tally.py"])["original"]["code"],
        0
    );
    assert_eq!(
        json(&dir, &["port", "--original", "."])["original"]["files"],
        1
    );
    // Without the original there is nothing to compare, and nothing is claimed.
    assert!(json(&dir, &["port"]).get("original").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_that_carries_the_original_is_caught() {
    let lines: String = LEGACY
        .lines()
        .map(|l| format!("    out.push_str({:?});\n", format!("{l}\n")))
        .collect();
    let format = LEGACY.replace('{', "{{").replace('}', "}}");
    let ports = [
        ("include", "fn main() { run(include_str!(\"../../legacy/tally.py\")) }".to_string()),
        (
            "bytes",
            "fn main() { run(include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/src/engine.dat\"))) }".to_string(),
        ),
        ("raw", format!("const P: &str = r##\"{LEGACY}\"##;")),
        ("escaped", format!("const P: &str = {LEGACY:?};")),
        ("lines", format!("fn f(out: &mut String) {{\n{lines}}}")),
        ("format", format!("fn f() -> String {{ format!(r#\"{format}\"#) }}")),
    ];
    for (name, main) in ports {
        let dir = project(
            name,
            &[
                ("legacy/tally.py", LEGACY),
                (
                    "port/Cargo.toml",
                    "[dependencies]\nrustpython-vm = \"0.4\"\n",
                ),
                ("port/src/engine.dat", LEGACY),
                ("port/src/main.rs", &main),
            ],
        );
        let r = json(&dir, &["port", "--original", "legacy"]);
        assert_eq!(r["original"]["code"], 1, "{name}: {r}");
        assert_eq!(r["runtimes"][0]["runs"], "Python", "{name}");
        let gates = ["--max-original", "--max-runtimes"];
        for gate in gates {
            let args = ["port", "--original", "legacy", gate, "0"];
            assert_eq!(audit(&dir, &args).status.code(), Some(1), "{name} {gate}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn answers_from_the_corpus_are_found() {
    let input = "the quick brown fox jumps over the lazy dog and the quick cat\n";
    let output = "the\t3\nquick\t2\nand\t1\nbrown\t1\ncat\t1\ndog\t1\nfox\t1\njumps\t1\nlazy\t1\n";
    let port = format!(
        "{HONEST}fn go(s: &str) -> &str {{ match s {{ {input:?} => {output:?}, _ => \"\" }} }}\n"
    );
    let help = "Usage: tally [--help] FILE\n\nCount how many times each word shows up in FILE and print them, the most frequent first.\n";
    let dir = project(
        "answers",
        &[
            ("legacy/tally.py", LEGACY),
            ("corpus/a.txt", input),
            ("expected/a.out", output),
            ("expected/help.out", help),
            ("riir.toml", "[diff]\ninputs = [\"corpus\"]\n"),
            ("src/main.rs", &port),
        ],
    );
    // The contract is read without asking.
    let r = json(&dir, &[]);
    assert_eq!(r["corpus"]["answers"][0]["port"], "src/main.rs:6");
    assert_eq!(r["corpus"]["answers"][0]["corpus"], "corpus/a.txt:1");
    let all = [".", "--corpus", "expected", "--original", "legacy"];
    let r = json(&dir, &all);
    let explained: Vec<bool> = r["corpus"]["answers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["in_original"].as_bool().unwrap())
        .collect();
    assert_eq!(explained, [true, false, false], "{r}");
    let gate = |max: &str| {
        audit(&dir, &[&all[..], &["--max-answers", max]].concat())
            .status
            .code()
    };
    assert_eq!((gate("1"), gate("2")), (Some(1), Some(0)));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_could_not_be_compared_is_said() {
    let main = "const A: &[u8] = include_bytes!(\"engine.bin\");\nconst B: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/b.py\"));\nconst C: &str = include_str!(\"gone.py\");\n";
    let dir = project(
        "unread",
        &[
            ("legacy/tally.py", LEGACY),
            ("port/src/engine.bin", "\0\u{1}\0"),
            ("port/src/main.rs", main),
            ("port/riir.toml", "[diff]\ninputs = [\"nowhere\"]\n"),
        ],
    );
    let r = json(&dir, &["port", "--original", "legacy"]);
    let said: Vec<&str> = r["not_compared"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    assert_eq!(said.len(), 4, "{said:?}");
    assert!(said[0].contains("riir.toml"), "{said:?}");
    assert_eq!(
        said[1],
        "src/main.rs:1 includes src/engine.bin (binary, 3 bytes)"
    );
    assert_eq!(
        said[2],
        "src/main.rs:2 includes a file under OUT_DIR, made by the build"
    );
    assert_eq!(
        said[3],
        "src/main.rs:3 includes gone.py, which is not there"
    );
    // A gate with nothing to look for is not green.
    let gate = audit(&dir, &["port", "--max-answers", "0"]);
    assert_eq!(gate.status.code(), Some(1));
    // Nor is an original that is not there, or that is the port.
    for original in ["nowhere", "port"] {
        assert!(
            !audit(&dir, &["port", "--original", original])
                .status
                .success()
        );
    }
    assert!(
        !audit(&dir, &["port", "--max-original", "0"])
            .status
            .success()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A gate that had nothing to look at has not checked anything, so it fails and says why.
#[test]
fn a_gate_never_passes_because_it_compared_nothing() {
    let code = "def count(words):\n    return {w: words.count(w) for w in sorted(set(words)) if len(w) > 3 and w.isalpha()}\n";
    let port = |name: &str, more: &[(&str, &str)]| {
        let mut files = vec![
            ("port/Cargo.toml", "[package]\nname = \"port\"\n"),
            ("port/src/main.rs", "fn main() {}\n"),
            ("legacy/tool.py", code),
            (
                "corpus/long.txt",
                "a line of the corpus that is long enough to be looked for\n",
            ),
        ];
        files.extend(more);
        project(name, &files)
    };
    /// Name, files on top of the usual ones, arguments, and what the gate says.
    type Row<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a str);
    let table: [Row; 9] = [
        (
            "unknown",
            &[("odd/tool.zzz", code)],
            &["--original", "../odd", "--max-original", "0"],
            "has no code to look for",
        ),
        (
            "tiny",
            &[("odd/tool.py", "print(1)\n")],
            &["--original", "../odd", "--max-original", "0"],
            "has no code to look for",
        ),
        (
            "binary",
            &[("odd/tool", "\0\0"), ("odd/README.md", code)],
            &["--original", "../odd", "--max-original", "0"],
            "has no code to look for",
        ),
        (
            "short",
            &[("odd/1", "1+1\n"), ("odd/2", "")],
            &["--corpus", "../odd", "--max-answers", "0"],
            "has no text to look for",
        ),
        (
            "binary-corpus",
            &[("odd/1", "\0\0")],
            &["--corpus", "../odd", "--max-answers", "0"],
            "has no text to look for",
        ),
        (
            "contract",
            &[("port/riir.toml", "[diff]\ninputs = ['gone']\n")],
            &["--corpus", "../corpus", "--max-answers", "0"],
            "could not be read",
        ),
        (
            "no-corpus",
            &[],
            &["--max-answers", "0"],
            "no corpus to look for",
        ),
        (
            "bad-manifest",
            &[("port/sub/Cargo.toml", "[package\n")],
            &["--max-runtimes", "0"],
            "port/sub/Cargo.toml",
        ),
        (
            "no-manifest",
            &[],
            &["src", "--max-runtimes", "0"],
            "no Cargo.toml",
        ),
    ];
    for (name, more, args, why) in table {
        let dir = port(name, more);
        let out = audit(&dir.join("port"), args);
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(1), "{name}: {said}");
        assert!(
            said.contains(why.trim_start_matches("port/")),
            "{name}: {said}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // With something to look at, and nothing found, they pass.
    let dir = port("fine", &[]);
    let all = [
        "--original",
        "../legacy",
        "--max-original",
        "0",
        "--corpus",
        "../corpus",
        "--max-answers",
        "0",
        "--max-runtimes",
        "0",
    ];
    let out = audit(&dir.join("port"), &all);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // A part of the original that nobody can read is not a part without copies. Root can read it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = dir.join("legacy/locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(locked.join("more.py"), code).unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&locked).is_err() {
            let out = audit(&dir.join("port"), &all);
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(out.status.code(), Some(1), "{said}");
            assert!(said.contains("could not be read"), "{said}");
        }
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}
