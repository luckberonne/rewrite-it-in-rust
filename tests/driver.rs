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
        (
            "constant",
            "class A: n = 1\ndef f(t): return A()\n",
            "class A: n = 2\ndef f(t): return A()\n",
        ),
        (
            "lazy",
            "class L:\n    def __get__(s, o, c): return 1\nclass A:\n    m = 1\n    n = L()\ndef f(t): return A()\n",
            "class L:\n    def __get__(s, o, c): return 2\nclass A:\n    m = 1\n    n = L()\ndef f(t): return A()\n",
        ),
        (
            "iterator",
            "class I:\n    n = 1\n    def __iter__(s): return s\n    def __next__(s): raise StopIteration\ndef f(t): return I()\n",
            "class I:\n    n = 2\n    def __iter__(s): return s\n    def __next__(s): raise StopIteration\ndef f(t): return I()\n",
        ),
        (
            "obj",
            "def f(t):\n    e = ValueError('m')\n    e.obj = 1\n    raise e\n",
            "def f(t):\n    e = ValueError('m')\n    e.obj = 2\n    raise e\n",
        ),
        (
            "type",
            "class A:\n    n = 1\n    dtype = int\ndef f(t): return A()\n",
            "class A:\n    n = 1\n    dtype = float\ndef f(t): return A()\n",
        ),
        (
            "label",
            "import enum\nclass E(enum.Enum):\n    A = 1\n    @property\n    def label(s): return 'x'\ndef f(t): return E.A\n",
            "import enum\nclass E(enum.Enum):\n    A = 1\n    @property\n    def label(s): return 'y'\ndef f(t): return E.A\n",
        ),
        (
            "note",
            "def f(t):\n    e = ValueError('m')\n    e.__notes__ = ['a']\n    raise e\n",
            "def f(t):\n    e = ValueError('m')\n    e.__notes__ = ['b']\n    raise e\n",
        ),
        (
            "array",
            "import array\ndef f(t): return array.array('i', [1])\n",
            "import array\ndef f(t): return array.array('i', [2])\n",
        ),
        (
            "subclass",
            "class D(dict): pass\ndef f(t): d = D(); d.errors = [1]; return d\n",
            "class D(dict): pass\ndef f(t): d = D(); d.errors = [2]; return d\n",
        ),
        (
            "factory",
            "import collections\ndef f(t): return collections.defaultdict(int)\n",
            "import collections\ndef f(t): return collections.defaultdict(list)\n",
        ),
        (
            "enum",
            "import enum\nclass E(enum.IntEnum): A = 1\ndef f(t): return E.A\n",
            "import enum\nclass E(enum.IntEnum): A = 2\ndef f(t): return E.A\n",
        ),
        (
            "base",
            "class X(ValueError): pass\ndef f(t): raise X('x')\n",
            "class X(Exception): pass\ndef f(t): raise X('x')\n",
        ),
        (
            "line",
            "class X(ValueError): pass\ndef f(t): e = X('x'); e.line = 1; raise e\n",
            "class X(ValueError): pass\ndef f(t): e = X('x'); e.line = 2; raise e\n",
        ),
        (
            "args",
            "def f(t): raise ValueError(1, 2)\n",
            "def f(t): raise ValueError('(1, 2)')\n",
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
    let holds =
        "class A:\n    n = 1\n    def __iter__(s): return iter([1])\ndef f(t): return A()\n";
    let (code, shown) = compare("holds", holds, holds, "");
    assert_eq!(code, Some(1), "{shown}");
    let (code, shown) = compare("attributes", holds, holds, "--attributes");
    assert_eq!(code, Some(0), "{shown}");
    let text = "def f(t): return t\n";
    let (code, shown) = compare("then", text, text, "--then .uppr");
    assert_eq!(code, Some(1), "{shown}");
    let (code, shown) = compare("value", "f = '1'\n", "f = '2'\n", "");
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
        (
            "importlib",
            "import importlib\ndef f(t): return importlib.import_module('slug').f(t)\n",
        ),
        (
            "thread",
            "import threading\ndef f(t):\n    def g():\n        try:\n            import slug\n        except BaseException: pass\n    h = threading.Thread(target=g)\n    h.start()\n    h.join()\n    return t\n",
        ),
        (
            "stdout",
            "import sys\ndef f(t):\n    try:\n        sys.stdout.close()\n        import slug\n    except BaseException: pass\n    return t\n",
        ),
        (
            "pool",
            "import multiprocessing as m\ndef g(t): return t\ndef f(t):\n    with m.get_context('fork').Pool(1) as p: return p.map(g, [t])[0]\n",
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

#[test]
fn values_that_a_library_gives_are_shown() {
    let all = "import collections, datetime, decimal, enum, fractions, functools, pathlib, uuid\nclass F(enum.Flag):\n    A = 1\n    B = 2\nclass C:\n    @functools.cached_property\n    def n(s): return 3\ndef f(t):\n    return [decimal.Decimal('1.10'), fractions.Fraction(1, 3), F(0), F.A | F.B, C(), datetime.date(2020, 1, 2), pathlib.PurePosixPath('a'), uuid.UUID(int=1), range(3), collections.deque([1]), collections.OrderedDict(a=1), ValueError(1, 2), int]\n";
    let (code, shown) = compare("known", all, all, "");
    assert_eq!(code, Some(0), "{shown}");
    // A getter where the original has a cached property: what a class made in Rust has.
    let old = "import functools\nclass C:\n    @functools.cached_property\n    def n(s): return 3\ndef f(t): return C()\n";
    let new = "class C:\n    @property\n    def n(s): return 3\ndef f(t): return C()\n";
    let (code, shown) = compare("getter", old, new, "");
    assert_eq!(code, Some(0), "{shown}");
}

#[test]
fn a_path_and_an_exception_made_in_rust_match() {
    let path =
        "import pathlib, types\ndef f(t): return [pathlib.Path('a'), types.SimpleNamespace(a=1)]\n";
    let (code, shown) = compare("path", path, path, "");
    assert_eq!(code, Some(0), "{shown}");
    // What a class made in Rust gives as its module.
    let old = "class E(ValueError): pass\ndef f(t): raise E('m')\n";
    let new = "class E(ValueError): pass\nE.__module__ = 'builtins'\ndef f(t): raise E('m')\n";
    let (code, shown) = compare("module", old, new, "");
    assert_eq!(code, Some(0), "{shown}");
}

#[test]
fn a_module_to_keep_out_has_to_exist() {
    let same = "def f(t): return t\n";
    let dir = project("typo", same, same, "--without slugg");
    let (code, shown) = riir(&dir, &["diff", "--runs", "1"]);
    assert_eq!(code, Some(1), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}
