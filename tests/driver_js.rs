//! End to end: `cargo riir driver javascript` on both sides of a comparison of two modules.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// Node.js is not needed to work on this project, but CI has to run these.
fn no_node() -> bool {
    let has = Command::new("node")
        .args([
            "-e",
            "process.exit(require('module').registerHooks ? 0 : 1)",
        ])
        .status()
        .is_ok_and(|s| s.success());
    assert!(
        has || std::env::var_os("CI").is_none(),
        "CI needs Node.js 22.15 or later"
    );
    if !has {
        eprintln!("skipped: no Node.js 22.15 or later here");
    }
    !has
}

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

/// `slug.js` and `fast.js` each export `f`, which is called with `extra` after the text.
fn project(name: &str, old: &str, new: &str, extra: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-driver-js-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("drivers")).unwrap();
    let write = |file: &str, content: &str| std::fs::write(dir.join(file), content).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "driver", "javascript"])
        .output()
        .unwrap();
    std::fs::write(dir.join("drivers/riir_call.mjs"), out.stdout).unwrap();
    write("slug.js", old);
    write("fast.js", new);
    write("a.txt", "Ñandú 1\n");
    write(
        "riir.toml",
        &format!(
            "[diff]\nold = 'node drivers/riir_call.mjs slug.js'\nnew = 'node drivers/riir_call.mjs fast.js --without slug.js'\n[[diff.case]]\nname = 'f'\nstdin = 'a.txt'\nargs = '''f {extra}'''\n"
        ),
    );
    dir
}

/// The exit status of `diff`, and what it printed.
fn compare(name: &str, old: &str, new: &str, extra: &str) -> (Option<i32>, String) {
    let dir = project(name, old, new, extra);
    let ran = riir(&dir, &["diff", "--runs", "1"]);
    let _ = std::fs::remove_dir_all(&dir);
    ran
}

#[test]
fn the_same_answers_match_also_generated_ones() {
    if no_node() {
        return;
    }
    let old = "exports.f = (t, o) => ({ n: [t.length, 1.5], s: t.toLowerCase().split(/\\s+/).join(o.sep) });\n";
    let new = "exports.f = (t, { sep }) => {\n  const s = t.toLowerCase().split(/\\s+/).join(sep);\n  return { n: [t.length, 1.5], s };\n};\n";
    let dir = project("same", old, new, "--args '[{\"sep\": \"_\"}]'");
    let (code, shown) = riir(&dir, &["diff", "--fuzz", "10", "--seed", "3"]);
    assert_eq!(code, Some(0), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_looks_alike_is_told_apart() {
    if no_node() {
        return;
    }
    for (name, old, new) in [
        ("zero", "0", "-0"),
        ("null", "null", "undefined"),
        ("text", "1", "'1'"),
        ("bigint", "1", "1n"),
        ("order", "({ a: 1, b: 2 })", "({ b: 2, a: 1 })"),
        ("hole", "[, 1]", "[undefined, 1]"),
        ("absent", "({ a: undefined })", "({})"),
        ("set", "new Set([1, 2])", "new Set([2, 1])"),
        ("map", "new Map([[1, 2]])", "new Map([['1', 2]])"),
        ("buffer", "Buffer.from('a')", "new Uint8Array([97])"),
        ("date", "new Date(0)", "new Date(1)"),
        ("promise", "1", "Promise.resolve(1)"),
        (
            "field",
            "new (class A { n = 1 })()",
            "new (class A { n = 2 })()",
        ),
        (
            "extra",
            "Object.assign([1], { n: 1 })",
            "Object.assign([1], { n: 2 })",
        ),
        (
            "error",
            "(() => { throw new TypeError('m') })()",
            "(() => { throw new Error('m') })()",
        ),
        (
            "cause",
            "(() => { throw new Error('m', { cause: 1 }) })()",
            "(() => { throw new Error('m', { cause: 2 }) })()",
        ),
        ("changed", "1", "(o.x = 1)"),
    ] {
        let module = |value: &str| format!("exports.f = (t, o) => {value};\n");
        let (code, shown) = compare(name, &module(old), &module(new), "--args '[{ }]'");
        assert_eq!(code, Some(1), "{name}: {shown}");
        assert!(!shown.contains("signal 6"), "{name}: {shown}");
        let (code, shown) = compare(name, &module(old), &module(old), "--args '[{ }]'");
        assert_eq!(code, Some(0), "{name}: {shown}");
    }
}

#[test]
fn a_class_made_in_rust_matches_its_original() {
    if no_node() {
        return;
    }
    let old =
        "class A { constructor() { this.n = 1; this._own = 2; } }\nexports.f = () => new A();\n";
    let new = "class A { #n = 1; get n() { return this.#n; } }\nexports.f = () => new A();\n";
    let (code, shown) = compare("getter", old, new, "");
    assert_eq!(code, Some(0), "{shown}");
    let old = "exports.f = () => { throw new Error('m'); };\n";
    let new =
        "exports.f = () => { throw Object.assign(new Error('m'), { code: 'GenericFailure' }); };\n";
    let (code, shown) = compare("napi", old, new, "");
    assert_eq!(code, Some(0), "{shown}");
}

#[test]
fn what_cannot_be_compared_never_matches() {
    if no_node() {
        return;
    }
    for (name, value, extra) in [
        ("function", "() => 1", ""),
        ("proxy", "new Proxy({}, {})", ""),
        ("weak", "new WeakMap()", ""),
        ("blob", "new Blob(['x'])", ""),
        ("nested", "[Promise.resolve(1)]", ""),
        ("private", "new (class A { #n = 1 })()", ""),
        ("never", "new Promise(() => {})", ""),
        ("exit", "process.exit(0)", ""),
        ("then", "t", "--then .uppr"),
        ("nothing", "({ a: 1 })", "--then String"),
    ] {
        let module = format!("exports.f = (t) => {value};\n");
        let (code, shown) = compare(name, &module, &module, extra);
        assert_eq!(code, Some(1), "{name}: {shown}");
        assert!(shown.contains("signal 6"), "{name}: {shown}");
    }
}

#[test]
fn a_port_that_uses_the_original_is_stopped() {
    if no_node() {
        return;
    }
    let old = "exports.f = (t) => t;\n";
    for (name, new) in [
        ("require", "exports.f = require('./slug.js').f;\n"),
        (
            "caught",
            "exports.f = (t) => { try { require('./slug.js') } catch {} return t; };\n",
        ),
        (
            "import",
            "exports.f = async (t) => (await import('./slug.js')).f(t);\n",
        ),
        (
            "read",
            "exports.f = (t) => { require('fs').readFileSync('slug.js'); return t; };\n",
        ),
        (
            "program",
            "exports.f = (t) => { try { require('child_process').execFileSync('true') } catch {} return t; };\n",
        ),
        (
            "worker",
            "exports.f = (t) => { new (require('worker_threads').Worker)('1', { eval: true }); return t; };\n",
        ),
    ] {
        let (code, shown) = compare(name, old, new, "");
        assert_eq!(code, Some(1), "{name}: {shown}");
        assert!(shown.contains("signal 6"), "{name}: {shown}");
    }
    let (code, shown) = compare("typo", old, old, "--without slugg");
    assert_eq!(code, Some(1), "{shown}");
}

#[test]
fn a_function_is_called_as_a_caller_would() {
    if no_node() {
        return;
    }
    // `this` is what the module exports.
    let old =
        "exports.sep = '-';\nexports.f = function (t) { return t.split(' ').join(this.sep); };\n";
    let wrong = "exports.f = (t) => t.split(' ').join(',');\n";
    let right = "exports.f = (t) => t.split(' ').join('-');\n";
    let (code, shown) = compare("this", old, wrong, "");
    assert_eq!(code, Some(1), "{shown}");
    let (code, shown) = compare("this-right", old, right, "");
    assert_eq!(code, Some(0), "{shown}");
    // A class that is called throws the same whatever it does.
    let one = "exports.f = class { constructor(t) { this.v = t; } };\n";
    let two = "exports.f = class { constructor() { this.v = 'other'; } };\n";
    let (code, shown) = compare("class", one, one, "");
    assert_eq!(code, Some(1), "{shown}");
    let (code, shown) = compare("new", one, two, "--new");
    assert_eq!(code, Some(1), "{shown}");
    assert!(!shown.contains("signal 6"), "{shown}");
    let (code, shown) = compare("new-same", one, one, "--new");
    assert_eq!(code, Some(0), "{shown}");
}

#[test]
fn packages_are_found_and_kept_out() {
    if no_node() {
        return;
    }
    let dir = project("packages", "", "", "");
    let write = |file: &str, content: &str| {
        let file = dir.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    };
    let ran = |args: &[&str]| {
        let out = Command::new("node")
            .arg("drivers/riir_call.mjs")
            .args(args)
            .arg("--no-input")
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    write("node_modules/orig/index.js", "exports.f = () => 1;");
    write("port/node_modules/orig/index.js", "exports.f = () => 1;");
    write("port/index.js", "exports.f = () => require('orig').f();");
    write("both/index.js", "exports.f = () => 1;");
    write("node_modules/both/index.js", "exports.f = () => 2;");
    write(
        "ts/index.js",
        "exports.__esModule = true; exports.default = () => 3;",
    );
    write(
        "only/package.json",
        r#"{"type": "module", "exports": "./m.js"}"#,
    );
    write("only/m.js", "export const f = () => 4;");
    write(
        "node_modules/old/package.json",
        r#"{"exports": {"require": "./m.js"}}"#,
    );
    write("node_modules/old/m.js", "exports.f = () => 5;");
    assert_eq!(ran(&["orig", "f"]), (Some(0), "returns 1\n".into()));
    write(
        "node_modules/sp/package.json",
        r#"{"exports": {"./sub": "./lib/s.js"}}"#,
    );
    write("node_modules/sp/lib/s.js", "exports.f = () => 6;");
    assert_eq!(ran(&["sp/sub", "f"]), (Some(0), "returns 6\n".into()));
    write(
        "esm/package.json",
        r#"{"name": "esm", "type": "module", "exports": {".": {"types": "./m.d.ts", "import": "./m.js"}}}"#,
    );
    write("esm/m.js", "export const f = () => 7;");
    assert_eq!(ran(&["./esm", "f"]), (Some(0), "returns 7\n".into()));
    write(
        "es5.js",
        "function S() { this.v = 1; }\nS.prototype.m = () => 1;\nexports.S = S;",
    );
    assert_eq!(ran(&["es5.js", "S"]).0, None);
    assert_eq!(ran(&["es5.js", "S", "--new"]).0, Some(0));
    // Its own copy of the original.
    assert_eq!(ran(&["./port", "f", "--without", "orig"]).0, None);
    assert_eq!(ran(&["both", "f"]).0, None);
    assert_eq!(ran(&["./both", "f"]), (Some(0), "returns 1\n".into()));
    assert_eq!(ran(&["./ts", "default"]), (Some(0), "returns 3\n".into()));
    assert_eq!(ran(&["./only", "f"]), (Some(0), "returns 4\n".into()));
    assert_eq!(ran(&["old", "f"]), (Some(0), "returns 5\n".into()));
    assert_eq!(ran(&["--help"]).0, Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}
