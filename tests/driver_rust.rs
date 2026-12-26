//! `cargo riir driver rust` writes a value as the driver of the original's language does.
#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn driver(language: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "driver", language])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// The drivers of a language and of Rust, with `functions` as the arms of `call`.
fn build(name: &str, language: &str, functions: &str, more: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-driver-rs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let example = "\"example\" => Answer::returns(input.text()),";
    let mut source = driver("rust");
    assert_eq!(source.matches(example).count(), 1);
    source = source.replace(example, functions) + more;
    if language == "javascript" {
        let style = "const STYLE: Style = Style::Python;";
        assert!(source.contains(style));
        source = source.replace(style, "const STYLE: Style = Style::JavaScript;");
    }
    std::fs::write(dir.join("riir_call.rs"), source).unwrap();
    std::fs::write(dir.join("riir_call"), driver(language)).unwrap();
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let out = Command::new(rustc)
        .args(["--edition", "2021", "-Dwarnings", "riir_call.rs", "-o"])
        .arg("port")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

fn run(dir: &Path, command: &[&str], args: &[&str], input: &[u8]) -> (Option<i32>, String) {
    let mut child = Command::new(command[0])
        .args(&command[1..])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // It may stop before it reads.
    let _ = child.stdin.take().unwrap().write_all(input);
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

fn same(dir: &Path, original: &[&str], args: &[&str], input: &[u8]) {
    let old = run(dir, original, args, input);
    let port = dir.join("port");
    let new = run(dir, &[port.to_str().unwrap()], args, input);
    let input = String::from_utf8_lossy(input);
    assert_eq!(old, new, "{args:?} with {input:?}");
    assert!(matches!(old.0, Some(0 | 2)), "{args:?}: {old:?}");
}

const NUMBERS: &str = "[0.0, 1.5, 100.0, 1e15, 1e16, 1.25e16, 123456789012345680.0, 1e20, 1e21, 1.5e300, 5e-324, 0.1, 0.0001, 0.00012, 0.00001, 0.000001, 0.0000015, 1e-7, 1.7976931348623157e308, 0.30000000000000004, -2.5]";

const TEXTS: &[&[u8]] = &[
    b"",
    b"a\n",
    "Ñandú \u{1F980} \"q\" \\ \t\r\n \u{1} \u{7f} \u{8}\u{c} \u{2028}'".as_bytes(),
    b"\xff\xfe a \xf0\x9f\xa6 b \xc3",
    b"it's",
];

const JSON: &[&[u8]] = &[
    b"[]",
    b"{\"args\": [1, [2.5, -0.0, 1e3], {\"b\": null, \"a\": true, \"b\": \"x\"}]}",
    b" [ \"\\u00f1\\ud83e\\udd80\\n\\/\" , 12345678901234567890, 1E+2, 1.0 ] ",
    b"[1,]",
    b"[01]",
    b"[-]",
    b"[1.]",
    b"[.5]",
    b"[1 2]",
    b"{",
    b"",
    b"3",
    b"[\"a\nb\"]",
    b"[\"\\x\"]",
    b"{\"other\": []}",
    b"{\"args\": 1}",
    b"[tru]",
    b"[1] 2",
];

/// Gives back what it gets.
const ECHO: &str = "
impl Show for Json {
    fn value(&self) -> Value {
        match self {
            Json::Null => Value::None,
            Json::Bool(b) => b.value(),
            Json::Int(n) => n.value(),
            Json::Float(n) => n.value(),
            Json::Text(t) => t.value(),
            Json::List(all) => all.value(),
            Json::Object(all) => Value::Dict(all.iter().map(|(k, v)| (k.value(), v.value())).collect()),
        }
    }
}
fn echo(args: &mut Args) -> Vec<Json> {
    std::iter::from_fn(|| args.next()).collect()
}
";

#[test]
fn a_value_looks_as_in_python() {
    let functions = r#"
        "numbers" => Answer::returns(echo(args)),
        "text" => Answer::returns(input.text()),
        "raw" => Answer::returns(Value::Bytes(input.bytes())),
        "many" => {
            let sep = args.named("sep").map_or("-".to_owned(), Json::text);
            Answer::returns(vec![
                ().value(), true.value(), 'x'.value(), sep.value(), vec![(1_u8, 2.0_f32)].value(),
                Option::<i32>::None.value(), Some("a").value(), [(1, "b")].value(),
                BTreeMap::from([("b", 1), ("a", 2)]).value(), BTreeSet::from([10, 9]).value(),
                Value::Dict(vec![(1.value(), 2.value()), ((1, 2).value(), 3.value()), (().value(), 4.value())]),
                Value::Member("Color.RED".into(), Box::new(1.value())),
                Value::object("Stats", [("words", 1.value()), ("chars", 2.value())]),
                Value::Iterator(vec![1.value()]), Vec::<u8>::new().value(),
            ])
        }
        "fails" => Answer::from_result(Err::<(), _>(Raised::new("SlugError", "ValueError", input.text()).with([("line", 1.value()), ("none", Value::None)]))),
        "key" => Answer::from_result(Err::<(), _>(Raised::new("KeyError", "KeyError", "'k'").with([("args", ("k",).value())]))),
        "changes" => {
            let list = args.next().map_or(Vec::new(), Json::list);
            let mut after = list.clone();
            after.push(Json::Int(1));
            let all = Value::List(vec![(vec![input.text().value(), after.value()]).value(), Value::Dict(vec![])]);
            Answer::returns(()).changed(all)
        }
        "say --then str" => Answer::returns("said"),
"#;
    let dir = build("python", "python", functions, ECHO);
    std::fs::write(
        dir.join("lib.py"),
        r#"
import enum
class Color(enum.Enum): RED = 1
class Stats:
    def __init__(self): self.words = 1; self.chars = 2
class SlugError(ValueError): pass
def numbers(*a): return list(a)
def text(t): return t
def raw(t): return t
def many(t, sep="-"):
    return [None, True, "x", sep, [(1, 2.0)], None, "a", [(1, "b")], {"a": 2, "b": 1}, {9, 10},
            {1: 2, (1, 2): 3, None: 4}, Color.RED, Stats(), iter([1]), []]
def fails(t):
    e = SlugError(t); e.line = 1; e.none = None; raise e
def key(t): raise KeyError("k")
def changes(t, l): l.append(1)
class Said:
    def __str__(self): return "said"
def say(t): return Said()
"#,
    )
    .unwrap();
    let python = ["python3", "riir_call", "lib"];
    let run = |args: &[&str], input: &[u8]| same(&dir, &python, args, input);
    run(&["numbers", "--no-input", "--args", NUMBERS], b"");
    run(&["many", "--kwargs", r#"{"sep": "_"}"#], b"");
    run(&["key"], b"");
    run(&["changes", "--args=[[2]]"], b"x");
    run(&["say", "--then", "str"], b"");
    for text in TEXTS {
        run(&["text"], text);
        run(&["fails"], text);
        run(&["raw", "--bytes"], text);
        run(&["text", "--lines"], text);
    }
    for json in JSON {
        run(&["numbers", "--json"], json);
    }
    run(&["numbers", "--json"], b"[NaN, -Infinity, -0]");
    // What `call` leaves out is not an answer.
    let port = dir.join("port");
    let run_port = |args: &[&str]| crate::run(&dir, &[port.to_str().unwrap()], args, b"x");
    for args in [
        &["text", "--args", "[1]"][..],
        &["text", "--kwargs", "{\"a\": 1}"],
        &["none"],
        &["text", "--then", "str"],
    ] {
        assert_eq!(run_port(args).0, None, "{args:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_value_looks_as_in_javascript() {
    let has = Command::new("node")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !has {
        assert!(std::env::var_os("CI").is_none(), "CI needs Node.js");
        eprintln!("skipped: no Node.js here");
        return;
    }
    let functions = r#"
        "numbers" => Answer::returns(echo(args)),
        "text" => Answer::returns(input.text()),
        "raw" => Answer::returns(Value::Bytes(input.bytes())),
        "many" => {
            args.options();
            let sep = args.named("sep").map_or("-".to_owned(), Json::text);
            Answer::returns(vec![
                ().value(), true.value(), Option::<i32>::None.value(), sep.value(), (1, 2.0).value(), Value::BigInt(5),
                Value::Dict(vec![("b".value(), 1.value()), (10.value(), 2.value()), ("9".value(), 3.value()), ("-1".value(), 4.value())]),
                Value::Map(vec![(1.value(), 2.value()), (vec![1].value(), "x".value())]),
                Value::Set(vec![2.value(), 1.value()]),
                Value::object("Stats", [("words", 1.value()), ("chars", 2.value())]),
                Value::Iterator(vec![1.value()]),
            ])
        }
        "later" => Answer::returns(input.text()).promise(),
        "fails" => Answer::from_result(Err::<(), _>(Raised::new("SlugError", "Error", input.text()).with([("line", 1.value()), ("name", "SlugError".value())]))),
        "never" => Answer::from_result(Err::<(), _>(Raised::new("TypeError", "TypeError", "m"))).promise(),
"#;
    let dir = build("javascript", "javascript", functions, ECHO);
    std::fs::rename(dir.join("riir_call"), dir.join("riir_call.mjs")).unwrap();
    std::fs::write(
        dir.join("lib.js"),
        r#"
class Stats { constructor() { this.words = 1; this.chars = 2; } }
class SlugError extends Error { constructor(m) { super(m); this.name = "SlugError"; this.line = 1; } }
exports.numbers = (...a) => a;
exports.text = (t) => t;
exports.raw = (t) => t;
exports.many = (t, o) => [undefined, true, null, o.sep, [1, 2], 5n, { b: 1, 10: 2, 9: 3, "-1": 4 },
  new Map([[1, 2], [[1], "x"]]), new Set([2, 1]), new Stats(), [1].values()];
exports.later = async (t) => t;
exports.fails = (t) => { throw new SlugError(t); };
exports.never = async () => { throw new TypeError("m"); };
"#,
    )
    .unwrap();
    let node = ["node", "riir_call.mjs", "./lib.js"];
    let run = |args: &[&str], input: &[u8]| same(&dir, &node, args, input);
    run(&["numbers", "--no-input", "--args", NUMBERS], b"");
    run(&["many", "--args", r#"[{"sep": "_"}]"#], b"");
    run(&["never"], b"");
    for text in TEXTS {
        run(&["later"], text);
        run(&["fails"], text);
        run(&["raw", "--bytes"], text);
        run(&["text", "--lines"], text);
    }
    for json in JSON {
        run(&["numbers", "--json"], json);
    }
    run(&["numbers", "--json"], b"{}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// It judges the port, so the port may not change it: not its text, and not the file that Cargo
/// builds under its name.
#[test]
fn a_change_after_the_pin_is_told() {
    let dir = std::env::temp_dir().join(format!("riir-driver-rs-pin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("drivers")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    let manifest = "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[[bin]]\nname = \"riir_call\"\npath = \"drivers/riir_call.rs\"\n";
    write("Cargo.toml", manifest);
    write("src/lib.rs", "");
    write("slug.py", "def f(t): return t\n");
    write(
        "a.txt",
        "a text that is long enough for the audit to look for it\n",
    );
    write("drivers/riir_call.rs", &driver("rust"));
    write("drivers/riir_call.py", &driver("python"));
    write(
        "riir.toml",
        "[diff]\nold = 'python3 drivers/riir_call.py slug'\nnew = 'target/debug/riir_call'\n[[diff.case]]\nname = 'f'\nstdin = 'a.txt'\nargs = 'example'\n[gate]\noriginal = 'slug.py'\n",
    );
    let git = |args: &[&str]| {
        let config = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ];
        let out = Command::new("git")
            .args(config)
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    let riir = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .arg("riir")
            .args(args)
            .current_dir(&dir)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned()
    };
    let guard = || riir(&["guard", "--base", "HEAD"]);
    let said = guard();
    assert!(!said.contains("riir_call.rs"), "{said}");
    write("drivers/riir_call.rs", &(driver("rust") + "// more\n"));
    let said = guard();
    assert!(said.contains("riir_call.rs was edited"), "{said}");
    write("drivers/riir_call.rs", &driver("rust"));
    write("drivers/other.rs", &(driver("rust") + "// more\n"));
    write(
        "Cargo.toml",
        &manifest.replace("drivers/riir_call", "drivers/other"),
    );
    let said = guard();
    assert!(said.contains("drivers/other.rs in Cargo.toml"), "{said}");
    // Another crate with a program of that name.
    write("Cargo.toml", manifest);
    std::fs::create_dir_all(dir.join("more")).unwrap();
    write("more/Cargo.toml", "[package]\nname = \"riir_call\"\n");
    let said = guard();
    assert!(said.contains("the package of more/Cargo.toml"), "{said}");
    write("more/Cargo.toml", "[package]\nname = \"more\"\n");
    assert!(!guard().contains("riir_call"));
    let _ = std::fs::remove_dir_all(&dir);
}
