use super::parse::{Opt, parse};
use super::used::shell_words;
use super::{analyze, suggest};
use crate::diff::{CaseSpec, DiffOptions, Help};

fn names(help: &str) -> Vec<String> {
    parse(help)
        .options
        .iter()
        .flat_map(|o| o.names.clone())
        .collect()
}

fn one(help: &str) -> Opt {
    let mut options = parse(help).options;
    assert_eq!(options.len(), 1, "{options:?}");
    options.remove(0)
}

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/help/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

#[test]
fn gnu_short_and_long_with_a_value() {
    let o = one("  -f, --file=FILE        read FILE\n");
    assert_eq!(o.names, ["-f", "--file"]);
    assert_eq!(o.value.as_deref(), Some("FILE"));
    assert!(!o.value_optional);
    assert_eq!(o.text, "read FILE");
}

#[test]
fn optional_values_and_the_no_form() {
    let o = one("      --color[=WHEN]     colorize\n");
    assert_eq!(
        (o.names.as_slice(), o.value_optional),
        (&["--color".to_string()][..], true)
    );
    assert_eq!(
        names("  --[no-]color   use color\n"),
        ["--color", "--no-color"]
    );
    let o = one("  -I[PATTERN]   ignore\n");
    assert_eq!((o.names[0].as_str(), o.value_optional), ("-I", true));
}

#[test]
fn argparse_click_and_clap_spellings() {
    assert_eq!(
        names("  -d DIRECTORY, --directory DIRECTORY\n                        serve this\n"),
        ["-d", "--directory"]
    );
    assert_eq!(names("  --fast / --safe   which\n"), ["--fast", "--safe"]);
    assert_eq!(
        names("  -c, --compress [options]   x\n"),
        ["-c", "--compress"]
    );
    assert_eq!(
        names("  -o, --output <FILE>\n          Write there\n"),
        ["-o", "--output"]
    );
    assert_eq!(
        names("  -h --help     Show this (docopt)\n"),
        ["-h", "--help"]
    );
    assert_eq!(
        names("  -a,  --all    two spaces after the comma\n"),
        ["-a", "--all"]
    );
}

#[test]
fn go_flags_have_one_dash_and_a_type_on_the_next_word() {
    let help = "usage: gofmt [flags]\n  -cpuprofile string\n    \twrite cpu profile to this file\n  -d\tdisplay diffs\n";
    let parsed = parse(help);
    assert_eq!(parsed.options.len(), 2);
    assert_eq!(parsed.options[0].names, ["-cpuprofile"]);
    assert_eq!(parsed.options[0].value.as_deref(), Some("string"));
    assert_eq!(parsed.options[0].text, "write cpu profile to this file");
    assert_eq!(parsed.options[1].value, None);
}

#[test]
fn a_description_that_starts_with_a_dash_is_not_an_option() {
    let help = "  -n, --lines=N   print N lines;\n                  --lines=-5 prints all but the last 5\n  -q   quiet\n";
    let parsed = parse(help);
    assert_eq!(names(help), ["-n", "--lines", "-q"]);
    assert_eq!(parsed.unread, ["--lines=-5 prints all but the last 5"]);
}

#[test]
fn bullets_and_prose_are_left_alone() {
    let help =
        "Usage: tool FILE\n\n- a bullet\n-- \nSome text - with a dash\n  - another\n  -x  real\n";
    let parsed = parse(help);
    assert_eq!(names(help), ["-x"]);
    assert!(parsed.unread.is_empty(), "{:?}", parsed.unread);
}

#[test]
fn what_cannot_be_read_is_counted() {
    let parsed = parse("  -x  fine\n  -[0-7][lmh]  odd\n  --a=  broken\n");
    assert_eq!(parsed.options.len(), 1);
    assert_eq!(parsed.unread.len(), 2);
}

#[test]
fn colors_are_ignored() {
    assert_eq!(
        names("  \u{1b}[1m-v\u{1b}[0m, \u{1b}[32m--verbose\u{1b}[0m   chatty\n"),
        ["-v", "--verbose"]
    );
}

#[test]
fn terminal_links_are_ignored() {
    let help =
        "  \u{1b}]8;;https://x.org/#a\u{1b}\\\u{1b}[1m-a, --all\u{1b}[0m\u{1b}]8;;\u{1b}\\   all\n";
    assert_eq!(names(help), ["-a", "--all"]);
}

#[test]
fn a_help_without_options_gives_none() {
    let parsed = parse("This program has no options.\n");
    assert!(parsed.options.is_empty() && parsed.unread.is_empty());
}

/// How many options and unread lines each real help text gives. A change to the parser that moves
/// one of these has to be looked at: compare with `grep -cE '^\s+-' tests/fixtures/help/<tool>.txt`.
#[test]
fn real_help_texts_of_famous_tools() {
    let expected = [
        ("ls", 60, 0),
        ("grep", 49, 0),
        ("sort", 31, 0),
        ("tar", 158, 3),
        ("curl", 274, 0),
        ("jq", 29, 0),
        ("rg", 108, 0),
        ("black", 31, 2),
        ("gofmt", 7, 0),
        ("http-server", 5, 0),
        ("venv", 10, 0),
        ("pip", 26, 0),
        ("pip-install", 75, 5),
        ("terser", 26, 0),
        ("cargo-riir-diff", 30, 0),
    ];
    for (tool, options, unread) in expected {
        let parsed = parse(&fixture(tool));
        assert_eq!(
            (parsed.options.len(), parsed.unread.len()),
            (options, unread),
            "{tool}: {:?}",
            parsed.unread
        );
    }
}

#[test]
fn real_help_texts_give_the_options_people_know() {
    let has = |tool: &str, name: &str| names(&fixture(tool)).contains(&name.to_string());
    for (tool, name) in [
        ("ls", "--all"),
        ("ls", "-l"),
        ("grep", "--ignore-case"),
        ("grep", "-E"),
        ("sort", "--reverse"),
        ("tar", "--extract"),
        ("tar", "-z"),
        ("curl", "--output"),
        ("curl", "-L"),
        ("jq", "--arg"),
        ("rg", "--hidden"),
        ("rg", "-."),
        ("black", "--line-length"),
        ("gofmt", "-cpuprofile"),
        ("venv", "--clear"),
        ("pip-install", "--no-deps"),
        ("terser", "--mangle"),
        ("cargo-riir-diff", "--fuzz"),
    ] {
        assert!(has(tool, name), "{tool} {name}");
    }
    let curl = parse(&fixture("curl"));
    let output = curl
        .options
        .iter()
        .find(|o| o.names.contains(&"--output".into()))
        .expect("--output");
    assert_eq!(output.names, ["-o", "--output"]);
    assert_eq!(output.value.as_deref(), Some("<file>"));
}

fn contract(old: &str, new: &str, cases: &[&str], fuzz: &[&[&str]]) -> DiffOptions {
    DiffOptions {
        old: old.into(),
        new: new.into(),
        help: Some(Help {
            old: "--help".into(),
            new: "--help".into(),
        }),
        cases: cases
            .iter()
            .map(|a| CaseSpec {
                name: (*a).into(),
                args: (*a).into(),
                ..CaseSpec::default()
            })
            .collect(),
        fuzz_args: fuzz
            .iter()
            .map(|o| o.iter().map(|w| (*w).to_string()).collect())
            .collect(),
        ..DiffOptions::default()
    }
}

const OLD: &str = "Usage: tool [OPTION]\n  -a, --all        everything\n  -b               b\n  -c               c\n  -n, --lines=N    count\n  -o, --output=F   write a file\n  -r, --remove     delete files\n  -h, --help       help\n      --version    version\n";

#[test]
fn options_missing_and_added_by_the_port() {
    let new =
        "  -a, --all\n  -b\n  -c\n  -n, --lines=N\n  -r, --remove\n  -h, --help\n  -z, --zeta\n";
    let r = analyze(OLD, Some(new), &contract("o", "n", &[], &[]));
    assert_eq!(r.missing_in_port, ["--output", "--version", "-o"]);
    assert_eq!(r.only_in_port, ["--zeta", "-z"]);
}

#[test]
fn grouped_short_options_in_a_case_count() {
    let r = analyze(OLD, Some(OLD), &contract("o", "n", &["-abc"], &[]));
    let left: Vec<&str> = r.untested.iter().map(|o| o.names[0].as_str()).collect();
    assert_eq!(left, ["-n", "-o", "-r"]);
}

#[test]
fn letters_after_an_option_with_a_value_are_its_value() {
    let r = analyze(
        OLD,
        Some(OLD),
        &contract("o", "n", &["-n5 -b", "--output=x --remove"], &[]),
    );
    let left: Vec<&str> = r.untested.iter().map(|o| o.names[0].as_str()).collect();
    assert_eq!(left, ["-a", "-c"]);
}

#[test]
fn the_commands_and_the_help_option_run_theirs() {
    let r = analyze(
        OLD,
        Some(OLD),
        &contract("tool -a", "rtool -a", &["--lines 3 -b -c -o f -r"], &[]),
    );
    assert!(r.untested.is_empty(), "{:?}", r.untested);
    assert_eq!(r.information_skipped, ["-h", "--help", "--version"]);
}

#[test]
fn only_fuzz_is_said() {
    let r = analyze(
        OLD,
        Some(OLD),
        &contract("o", "n", &["-a"], &[&["-b"], &["--lines", "{number}"]]),
    );
    let fuzzed: Vec<&str> = r.only_fuzzed.iter().map(|o| o.names[0].as_str()).collect();
    assert_eq!(fuzzed, ["-b", "-n"]);
    assert!(
        r.untested
            .iter()
            .all(|o| o.names[0] != "-b" && o.names[0] != "-n")
    );
}

#[test]
fn quoted_words_in_cases() {
    assert_eq!(
        shell_words(r#"-e 'a b' --x="y z" \-q"#),
        ["-e", "a b", "--x=y z", "-q"]
    );
    let r = analyze(
        OLD,
        Some(OLD),
        &contract("o", "n", &[r#"'-a' "-b" -- -c"#], &[]),
    );
    let left: Vec<&str> = r.untested.iter().map(|o| o.names[0].as_str()).collect();
    assert_eq!(left, ["-c", "-n", "-o", "-r"]);
}

#[test]
fn the_suggestion_has_placeholders_and_warns_about_writers() {
    let r = analyze(OLD, Some(OLD), &contract("o", "n", &[], &[]));
    let list = r.suggestion.clone().expect("a list");
    assert!(list.contains(r#"["--all"],"#), "{list}");
    assert!(list.contains(r#"["--lines", "{number}"],"#), "{list}");
    assert!(
        list.contains(r#"["--output", "{word}"],  # may write or delete"#),
        "{list}"
    );
    assert!(
        list.contains(r#"["--remove"],  # may write or delete"#),
        "{list}"
    );
    assert!(!list.contains(r#"["-b"],  #"#), "{list}");
    assert!(r.text().contains("warning"), "{}", r.text());
    // And it is a contract.
    let toml = format!("[diff]\nold = \"o\"\nnew = \"n\"\n{list}");
    let opts = crate::contract::parse(&toml, std::path::PathBuf::from(".")).expect("valid");
    assert_eq!(opts.fuzz_args.len(), r.untested.len());
}

#[test]
fn choices_become_the_first_choice() {
    let help = "  -t, --target [py37|py38]   version\n  -l, --max N   x\n  --mode {fast,slow}   m\n  --color[=WHEN]   c\n";
    let r = analyze(help, Some(help), &contract("o", "n", &[], &[]));
    let list = r.suggestion.expect("a list");
    assert!(list.contains(r#"["--target", "py37"],"#), "{list}");
    assert!(list.contains(r#"["--max", "{number}"],"#), "{list}");
    assert!(list.contains(r#"["--mode", "fast"],"#), "{list}");
    assert!(list.contains(r#"["--color"],"#), "{list}");
}

#[test]
fn no_option_found_is_said_and_nothing_is_compared() {
    let r = analyze("no options here\n", Some(""), &contract("o", "n", &[], &[]));
    assert!(r.nothing_found() && r.untested.is_empty() && r.missing_in_port.is_empty());
    let text = r.text();
    assert!(
        text.contains("no option found: the help of the original has no line"),
        "{text}"
    );
    assert!(
        text.contains("the help of the port printed nothing"),
        "{text}"
    );
}

#[test]
fn suggestions_know_what_writes() {
    let r = analyze(OLD, Some(OLD), &contract("o", "n", &[], &[]));
    let writes: Vec<&str> = r
        .untested
        .iter()
        .filter(|o| suggest::may_write(o))
        .map(|o| o.names[0].as_str())
        .collect();
    assert_eq!(writes, ["-o", "-r"]);
}

/// `sort -h` and `sort -V` are sort modes, not help and version.
#[test]
fn a_dash_h_with_another_long_name_is_an_option() {
    let help = "  -h, --human-numeric-sort  compare human readable numbers\n  -V, --version-sort        natural sort of numbers\n  -n, --numeric-sort        numbers\n      --help     display help\n      --version  output the version\n";
    let r = analyze(help, Some(help), &contract("tool", "rtool", &["-n"], &[]));
    let names: Vec<_> = r.untested.iter().map(|o| o.names[0].as_str()).collect();
    assert_eq!(names, ["-h", "-V"]);
    assert_eq!(r.information_skipped, ["--help", "--version"]);
}

#[test]
fn hints_that_name_a_quantity_take_numbers() {
    let help = "  -w SIZE   window\n  -l BITS   lookahead\n  -L LEVEL  effort\n  -p PORT   port\n  -x FOO    Number of things\n  -f FOO    a name\n";
    let r = analyze(help, Some(help), &contract("o", "n", &[], &[]));
    let list = r.suggestion.expect("a list");
    for flag in ["-w", "-l", "-L", "-p", "-x"] {
        assert!(
            list.contains(&format!(r#"["{flag}", "{{number}}"]"#)),
            "{list}"
        );
    }
    assert!(list.contains(r#"["-f", "{word}"]"#), "{list}");
}

#[test]
fn flags_only_shown_in_use_count() {
    // BSD: letters in order, each one alone. The rest of the page has no list.
    let bsd = "usage: cal [-hjy] [-A num] [[-m month] year]\n       ncal [-Jw] [-H yyyy-mm-dd]\n";
    assert_eq!(names(bsd), ["-h", "-j", "-y", "-A", "-m", "-J", "-w", "-H"]);
    let of = |help: &str, name: &str| {
        let options = parse(help).options;
        options.into_iter().find(|o| o.names[0] == name).unwrap()
    };
    assert_eq!(of(bsd, "-j").value, None);
    let help = "Convert things.\n\nUsage: conv [options] FILE\n\n  -q, --quiet   say nothing\n  -v            say more\n\nExamples:\n  $ conv --to=json a.yml\n  conv -qv --max-depth 3 <in.yml\n  conv --color[=WHEN] a.yml\n\nReport bugs with --verbose output.\n";
    assert_eq!(
        names(help),
        ["-q", "--quiet", "-v", "--to", "--max-depth", "--color"],
        "listed ones once, `-qv` is two of them, and prose is not an example"
    );
    assert_eq!(of(help, "--to").value.as_deref(), Some("json"));
    assert!(of(help, "--color").value_optional);
    // A word in brackets is one option, whatever its letters.
    assert_eq!(
        names("usage: java [-version] [-cp path]\n"),
        ["-version", "-cp"]
    );
}

/// An example can start other programs, and their options are not of this one.
#[test]
fn options_of_other_programs_in_an_example_are_not_its_own() {
    let help = "Usage: conv [-a | -b] FILE\n   or: conv -c | -d DIR\n\nExamples:\n  curl -sL http://x/conv --compressed | conv -q - | grep -v '^#'\n  find . -name '*.yml' -print0 | xargs -0 ./bin/conv --to json; ls -l\n  LANG=C conv -e 'a|b' -z && rm --force x\n  tar -xf x.tgz\n";
    assert_eq!(
        names(help),
        ["-a", "-b", "-c", "-d", "-q", "--to", "-e", "-z"]
    );
    // Nobody says how it is called: a pipeline is not read, and one command is.
    let help = "Examples:\n  curl -sL x | conv -q\n  conv --to json x\n";
    assert_eq!(names(help), ["--to"]);
}

#[test]
fn an_option_only_shown_in_use_needs_a_case_too() {
    let help = "usage: tool [-q] [--max N] FILE\n";
    let r = analyze(help, Some(help), &contract("o", "n", &["-q x"], &[]));
    let untested: Vec<&str> = r.untested.iter().map(|o| o.names[0].as_str()).collect();
    assert_eq!(untested, ["--max"]);
}

#[test]
fn without_a_port_only_the_original_is_judged() {
    let r = analyze(OLD, None, &contract("o", "n", &["-a"], &[]));
    assert!(!r.port_read);
    assert!(r.missing_in_port.is_empty(), "{:?}", r.missing_in_port);
    assert!(!r.untested.is_empty());
    assert!(!r.notes.iter().any(|n| n.contains("port")), "{:?}", r.notes);
}

#[test]
fn a_usage_of_calls_that_is_not_indented_is_read() {
    let help = "\
conv 1.0
Usage:

git log | conv                   # read a log
conv --colors                    # show the colours, as `git add --patch` does
conv --set-defaults
git config --global core.pager \"conv | less -RFX\"

# Set it up:
git config --global alias.c \"conv --patch\"
";
    assert_eq!(names(help), ["--colors", "--set-defaults"]);
    // Only the set-up of another program, and no call of the tool.
    let set_up = "Usage:\ngit config --global core.pager conv\ngit config --global alias.c conv\n";
    assert_eq!(names(set_up), Vec::<String>::new());
    // Two programs as often as each other: nothing says which one the help is of.
    let tie = "Usage:\nconv --one\nconv -q\nother --two\nother -x\n";
    assert_eq!(names(tie), Vec::<String>::new());
    let then = "Usage:\nconv --one\nconv --two\nSee also:\nother --three\n";
    assert_eq!(names(then), ["--one", "--two"]);
}

#[test]
fn a_wrapped_description_line_may_start_with_two_dashes() {
    let help = "usage: codespell [-h] [-S SKIP]\n\noptions:\n  -h, --help            show this help message and exit\n  -S SKIP, --skip SKIP  comma-separated list of files to skip. It takes globs, as\n                        --skip \"*.eps,*.txt\" does. See also\n                        --check-hidden, which is off.\n  -x, --regex REGEX     a pattern, such as the default\n                        --x\n  -w, --write           write the changes\n";
    let parsed = parse(help);
    assert_eq!(parsed.unread, Vec::<String>::new());
    let names: Vec<_> = parsed.options.iter().flat_map(|o| &o.names).collect();
    assert_eq!(
        names,
        [
            "-h", "--help", "-S", "--skip", "-x", "--regex", "-w", "--write"
        ]
    );
    assert!(
        parsed.options[1]
            .text
            .contains("--check-hidden, which is off")
    );
}
