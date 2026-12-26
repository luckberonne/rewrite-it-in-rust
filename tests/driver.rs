//! End to end: `cargo riir driver python` on both sides of a comparison of two modules.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

/// `slug.py` and `fast.py` each define `f`, which is called with `extra` after the text.
fn project(name: &str, old: &str, new: &str, extra: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-driver-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("drivers")).unwrap();
    let write = |file: &str, content: &str| std::fs::write(dir.join(file), content).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "driver", "python"])
        .output()
        .unwrap();
    std::fs::write(dir.join("drivers/riir_call.py"), out.stdout).unwrap();
    write("slug.py", old);
    write("fast.py", new);
    write("a.txt", "Ñandú 1\n");
    write(
        "riir.toml",
        &format!(
            "[diff]\nold = 'python3 drivers/riir_call.py slug'\nnew = 'python3 drivers/riir_call.py fast --without slug'\n[[diff.case]]\nname = 'f'\nstdin = 'a.txt'\nargs = '''f {extra}'''\n"
        ),
    );
    dir
}

/// The exit status of `diff`, and what it printed.
fn compare(name: &str, old: &str, new: &str, extra: &str) -> (Option<i32>, String) {
    let dir = project(name, old, new, extra);
    let ran = riir(&dir, &["diff", "--runs", "1"]);
    // The original's folder is watched by the gate.
    assert!(!dir.join("__pycache__").exists());
    let _ = std::fs::remove_dir_all(&dir);
    ran
}

#[test]
fn the_same_answers_match_also_generated_ones() {
    let old = "def f(t, sep='-'): return {'n': [len(t), 1.5], 's': sep.join(t.lower().split())}\n";
    let new = "def f(t, sep='-'):\n    s = sep.join(t.lower().split())\n    return dict(n=[len(t), 1.5], s=s)\n";
    let dir = project("same", old, new, "--kwargs '{\"sep\": \"_\"}'");
    let (code, shown) = riir(&dir, &["diff", "--fuzz", "20", "--seed", "3"]);
    assert_eq!(code, Some(0), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_looks_alike_is_told_apart() {
    for (name, old, new) in [
        ("float", "def f(t): return 1\n", "def f(t): return 1.0\n"),
        ("bool", "def f(t): return 1\n", "def f(t): return True\n"),
        (
            "tuple",
            "def f(t): return (1, 2)\n",
            "def f(t): return [1, 2]\n",
        ),
        ("bytes", "def f(t): return 'a'\n", "def f(t): return b'a'\n"),
        (
            "none",
            "def f(t): return None\n",
            "def f(t): return 'None'\n",
        ),
        (
            "order",
            "def f(t): return {'a': 1, 'b': 2}\n",
            "def f(t): return {'b': 2, 'a': 1}\n",
        ),
        (
            "error",
            "def f(t): raise ValueError('x')\n",
            "def f(t): raise TypeError('x')\n",
        ),
        (
            "message",
            "def f(t): raise ValueError('x')\n",
            "def f(t): raise ValueError('y')\n",
        ),
        (
            "attribute",
            "class A:\n    def __init__(s): s.n = 1\ndef f(t): return A()\n",
            "class A:\n    def __init__(s): s.n = 2\ndef f(t): return A()\n",
        ),
    ] {
        let (code, shown) = compare(name, old, new, "");
        assert_eq!(code, Some(1), "{name}: {shown}");
    }
}

#[test]
fn a_changed_argument_is_part_of_the_answer() {
    let old = "def f(t, l): l.append(1); return 0\n";
    let new = "def f(t, l): return 0\n";
    let (code, shown) = compare("argument", old, new, "--args '[[]]'");
    assert_eq!(code, Some(1), "{shown}");
}

#[test]
fn what_cannot_be_compared_never_matches() {
    let opaque = "class A: pass\ndef f(t): return [A()]\n";
    let (code, shown) = compare("opaque", opaque, opaque, "");
    assert_eq!(code, Some(1), "{shown}");
    // The same function that is on neither side.
    let (code, shown) = compare("missing", "g = 1\n", "g = 1\n", "");
    assert_eq!(code, Some(1), "{shown}");
    // A port that is the original.
    let old = "def f(t): return t\n";
    for (name, new) in [
        ("wrapper", "from slug import f\n"),
        (
            "hidden",
            "import sys\ndef f(t):\n    import slug\n    del sys.modules['slug']\n    return slug.f(t)\n",
        ),
        (
            "caught",
            "def f(t):\n    try:\n        import slug\n    except BaseException: pass\n    return t\n",
        ),
        (
            "read",
            "def f(t):\n    d = {}\n    exec(open('slug.py').read(), d)\n    return d['f'](t)\n",
        ),
        (
            "program",
            "import os\ndef f(t):\n    os.system('true')\n    return t\n",
        ),
    ] {
        let (code, shown) = compare(name, old, new, "");
        assert_eq!(code, Some(1), "{name}: {shown}");
        assert!(shown.contains("signal 6"), "{name}: {shown}");
    }
}

#[test]
fn an_input_that_is_no_call_is_refused_by_both() {
    let dir = project(
        "json",
        "def f(a, b): return a + b\n",
        "def f(a, b): return b + a\n",
        "--json",
    );
    std::fs::write(dir.join("a.txt"), "[1, 2]").unwrap();
    let (code, shown) = riir(&dir, &["diff", "--fuzz", "20", "--seed", "3"]);
    assert_eq!(code, Some(0), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}
