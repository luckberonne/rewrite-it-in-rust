use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

/// Two folders, each with a contract; the guard compares them.
fn verdict(base: &str, now: &str) -> Verdict {
    let root = std::env::temp_dir().join(format!(
        "riir-guard-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&root);
    for (name, text) in [("base", base), ("now", now)] {
        std::fs::create_dir_all(root.join(name)).unwrap();
        std::fs::write(root.join(name).join("riir.toml"), text).unwrap();
    }
    let out = check(
        &root.join("now/riir.toml"),
        &Base::File(root.join("base/riir.toml")),
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    out
}

fn contract(extra: &str) -> String {
    format!("[diff]\nold = \"a\"\nnew = \"b\"\n{extra}")
}

#[track_caller]
fn loosens(base: &str, now: &str, word: &str) {
    let v = verdict(&contract(base), &contract(now));
    let all = text(&v);
    assert!(
        v.findings
            .iter()
            .any(|f| f.kind == "loosened" && f.what.contains(word)),
        "expected a loosening with `{word}`, got:\n{all}"
    );
}

#[track_caller]
fn reviews(base: &str, now: &str) {
    let v = verdict(&contract(base), &contract(now));
    assert!(
        v.findings
            .iter()
            .any(|f| f.kind == "review" && f.what.starts_with("changed, review it")),
        "expected a review, got:\n{}",
        text(&v)
    );
}

#[track_caller]
fn passes(base: &str, now: &str) {
    let v = verdict(&contract(base), &contract(now));
    assert!(v.holds(), "expected a pass, got:\n{}", text(&v));
}

#[test]
fn fuzzing_fewer_options_loosens() {
    let two = "[diff.fuzz]\nargs = [[\"-l\"], [\"--max\", \"{number}\"]]\n";
    let one = "[diff.fuzz]\nargs = [[\"-l\"]]\n";
    loosens(two, one, "--max {number}");
    loosens(two, "", "-l");
    passes(one, two);
    passes("", two);
}

#[test]
fn an_input_word_is_the_same_option_as_a_word() {
    let word = "[diff.fuzz]\nargs = [[\"-g\", \"{word}\"]]\n";
    let input = "[diff.fuzz]\nargs = [[\"-g\", \"{input_word}\"]]\n";
    passes(word, input);
    passes(input, word);
    loosens(input, "", "-g");
}

#[test]
fn the_help_option_is_only_for_a_report() {
    passes("", "help = \"--help\"\n");
    passes("help = \"--help\"\n", "");
    passes(
        "help = \"--help\"\n",
        "help = { old = \"-h\", new = \"--help\" }\n",
    );
}

#[test]
fn removing_the_generator_loosens() {
    let with = "[diff.fuzz]\ngenerator = \"python3 gen.py\"\n";
    loosens(with, "", "generator");
    passes("", with);
    passes(with, with);
    reviews(with, "[diff.fuzz]\ngenerator = \"true\"\n");
}

#[test]
fn same_contract_holds() {
    passes("float_tolerance = 1e-9\n", "float_tolerance = 1e-9\n");
}

#[test]
fn scalar_keys_loosen_one_way() {
    loosens("", "float_tolerance = 1e-6\n", "float_tolerance");
    loosens(
        "float_tolerance = 1e-9\n",
        "float_tolerance = 1e-6\n",
        "raised",
    );
    passes("float_tolerance = 1e-6\n", "float_tolerance = 1e-9\n");
    passes("float_tolerance = 1e-6\n", "");
    loosens("", "timeout = 60\n", "timeout");
    passes("timeout = 60\n", "timeout = 5\n");
    loosens("", "timeout_factor = 10\n", "timeout_factor");
    reviews("timeout_factor = 10\n", "");
    loosens("", "runs = 1\n", "runs");
    passes("runs = 1\n", "runs = 5\n");
    loosens("", "ignore_crlf = true\n", "ignore_crlf");
    passes("ignore_crlf = true\n", "");
    loosens(
        "",
        "ignore_trailing_whitespace = true\n",
        "ignore_trailing_whitespace",
    );
    loosens("clean_env = true\n", "", "clean_env");
    passes("", "clean_env = true\n");
    loosens(
        "broken_output = [\"closed\", \"full\"]\n",
        "broken_output = [\"full\"]\n",
        "`closed`",
    );
    passes("", "broken_output = [\"closed\"]\n");
}

#[test]
fn the_directory_the_programs_run_in_is_classified() {
    loosens("cwd = \"fresh\"\n", "", "cwd");
    reviews("", "cwd = \"fresh\"\n");
    reviews("cwd = \"fresh\"\n", "cwd = \"fresh\"\nfixture = \"a\"\n");
    reviews(
        "cwd = \"fresh\"\nfixture = \"a\"\n",
        "cwd = \"fresh\"\nfixture = \"b\"\n",
    );
}

#[test]
fn stderr_levels_only_may_go_up() {
    loosens("stderr = \"strict\"\n", "stderr = \"warn\"\n", "lowered");
    loosens("compare_stderr = true\n", "", "lowered");
    loosens("", "stderr = \"ignore\"\n", "warn to ignore");
    passes("stderr = \"warn\"\n", "compare_stderr = true\n");
    passes("stderr = \"ignore\"\n", "");
}

#[test]
fn commands_and_environment() {
    let v = verdict("[diff]\nold = \"a\"\n", "[diff]\nold = \"b\"\n");
    assert!(v.findings[0].what.contains("`old` changed"));
    let v = verdict("[diff]\nnew = \"a\"\n", "[diff]\nnew = \"b\"\n");
    assert_eq!(v.findings[0].kind, "review");
    reviews("", "[diff.env]\nTZ = \"UTC\"\n");
}

#[test]
fn old_sources_may_only_grow() {
    loosens(
        "old_sources = [\"a\", \"b\"]\n",
        "old_sources = [\"a\"]\n",
        "old_sources",
    );
    passes("old_sources = [\"a\"]\n", "old_sources = [\"a\", \"b\"]\n");
}

#[test]
fn replace_new_or_changed_loosens() {
    let one = "replace = [{ pattern = '\\d+', with = \"N\" }]\n";
    let wider = "replace = [{ pattern = '.+', with = \"N\" }]\n";
    loosens("", one, "new or changed replace");
    loosens(one, wider, "new or changed replace");
    passes(one, one);
    passes(one, "");
    let two = "replace = [{ pattern = 'a', with = \"1\" }, { pattern = 'b', with = \"2\" }]\n";
    let swapped = "replace = [{ pattern = 'b', with = \"2\" }, { pattern = 'a', with = \"1\" }]\n";
    reviews(two, swapped);
}

#[test]
fn compare_entries() {
    let json = "[[diff.compare]]\nas = \"json\"\n";
    loosens("", json, "new entry");
    passes("", "[[diff.compare]]\nas = \"text\"\n");
    loosens(
        "[[diff.compare]]\nas = \"text\"\n",
        json,
        "not byte for byte",
    );
    loosens(
        json,
        "[[diff.compare]]\nas = \"json\"\nignore = [\"$.t\"]\n",
        "new ignore",
    );
    loosens(
        json,
        "[[diff.compare]]\nas = \"json\"\nunordered = [\"$.t\"]\n",
        "new unordered",
    );
    loosens(
        json,
        "[[diff.compare]]\nas = \"json\"\nfloat_tolerance = 0.1\n",
        "float_tolerance",
    );
    loosens(
        json,
        "[[diff.compare]]\nas = \"json\"\noutput = \"{out}/a.json\"\n",
        "new entry",
    );
    reviews(json, "[[diff.compare]]\nas = \"sorted-lines\"\n");
    passes(json, "");
    passes(
        "[[diff.compare]]\nas = \"json\"\nignore = [\"$.t\"]\n",
        json,
    );
    // The default tolerance counts for an entry that has none of its own.
    loosens(
        "float_tolerance = 1e-9\n[[diff.compare]]\nas = \"json\"\n",
        "float_tolerance = 1e-3\n[[diff.compare]]\nas = \"json\"\n",
        "float_tolerance",
    );
}

#[test]
fn files_cases_and_accepts() {
    loosens(
        "[diff.files]\ncompare = [\"a.html\"]\n",
        "",
        "no longer compared",
    );
    loosens("", "[diff.files]\nignore = [\"*.log\"]\n", "ignore pattern");
    loosens(
        "",
        "[diff.files]\nignore_permissions = true\n",
        "ignore_permissions",
    );
    passes("", "[diff.files]\ncompare = [\"a.html\"]\n");
    let case = "[[diff.case]]\nname = \"x\"\nargs = \"-h\"\n";
    loosens(case, "", "was removed");
    reviews(case, "[[diff.case]]\nname = \"x\"\nargs = \"-v\"\n");
    reviews(
        case,
        "[[diff.case]]\nname = \"x\"\nargs = \"-h\"\nunset = [\"HOME\"]\n",
    );
    loosens(
        case,
        "[[diff.case]]\nname = \"x\"\nargs = \"-h\"\ntimeout = 99\n",
        "timeout raised",
    );
    passes("", case);
    let accept = "[[diff.accept]]\ncase = \"c\"\nreason = \"why\"\n";
    loosens("", accept, "new accept");
    passes(
        accept,
        "[[diff.accept]]\ncase = \"c\"\nreason = \"another why\"\n",
    );
    passes(accept, "");
    let pinned =
        "[[diff.accept]]\ncase = \"c\"\nreason = \"why\"\ndifference = \"0123456789abcdef\"\n";
    loosens(pinned, accept, "any difference");
}

#[test]
fn known_failures_may_only_shrink() {
    let root = std::env::temp_dir().join(format!("riir-guard-known-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let list = |cases: &str, section: &str| {
        format!("[[failure]]\nid = \"{section}\"\ncases = [{cases}]\n")
    };
    let run = |base: Option<String>, now: Option<String>| {
        for (name, known) in [("base", base), ("now", now)] {
            let d = root.join(name);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("riir.toml"), contract("")).unwrap();
            let _ = std::fs::remove_file(d.join("riir-known.toml"));
            if let Some(k) = known {
                std::fs::write(d.join("riir-known.toml"), k).unwrap();
            }
        }
        check(
            &root.join("now/riir.toml"),
            &Base::File(root.join("base/riir.toml")),
        )
        .unwrap()
    };
    let a = list("\"a\"", "11111111");
    let ab = list("\"a\", \"b\"", "11111111");
    assert!(run(Some(a.clone()), Some(a.clone())).holds());
    assert!(run(Some(ab.clone()), Some(a.clone())).holds());
    assert!(
        run(Some(a.clone()), None).holds(),
        "a removed list tightens"
    );
    let v = run(Some(a.clone()), Some(ab));
    assert!(
        text(&v).contains("`b` is a new known failure"),
        "{}",
        text(&v)
    );
    assert!(!run(None, Some(a.clone())).holds());
    let other = list("\"a\"", "22222222");
    assert!(text(&run(Some(a.clone()), Some(other))).contains("another kind"));
    let flaky = format!("{}\n[intermittent]\ncases = [\"a\"]\n", "");
    assert!(!run(Some(a.clone()), Some(flaky.clone())).holds());
    assert!(
        run(Some(flaky), Some(a)).holds(),
        "watched again is tighter"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn recording_and_corpus_in_a_file_base() {
    loosens("", "old_recorded = \"r.jsonl\"\n", "no longer run");
    passes("old_recorded = \"r.jsonl\"\n", "");
    loosens(
        "old_recorded = \"r.jsonl\"\n",
        "old_recorded = \"s.jsonl\"\n",
        "moved",
    );
    let v = verdict(
        &contract("inputs = [\"corpus\"]\n"),
        &contract("inputs = []\n"),
    );
    assert!(v.holds(), "a copy of the contract cannot count files");
    assert!(v.notes.iter().any(|n| n.contains("not counted")));
}

#[test]
fn unreadable_contracts_are_errors() {
    let root = std::env::temp_dir().join(format!("riir-guard-bad-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("riir.toml"), contract("some_new_key = 1\n")).unwrap();
    let ok = root.join("ok.toml");
    std::fs::write(&ok, contract("")).unwrap();
    let e = check(&root.join("riir.toml"), &Base::File(ok.clone())).unwrap_err();
    assert!(format!("{e:#}").contains("some_new_key"), "{e:#}");
    let e = check(&ok, &Base::File(root.join("missing.toml"))).unwrap_err();
    assert!(format!("{e:#}").contains("does not exist"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn steps_and_the_preparation_are_classified() {
    let case = |extra: &str| format!("[[diff.case]]\nname = \"x\"\n{extra}\n");
    let two = case("steps = [\"add a\", \"list\"]");
    loosens(&two, &case("steps = [\"list\"]"), "add a");
    loosens(&two, &case(""), "add a");
    reviews(&two, &case("steps = [\"add a\", \"list\", \"list\"]"));
    reviews(&case(""), &two);
    reviews(
        &two,
        &case("before = \"git init\"\nsteps = [\"add a\", \"list\"]"),
    );
    reviews("", "before = \"git init\"\n");
}

#[test]
fn crlf_is_the_same_text_only_when_the_commit_has_none() {
    use super::same_content;
    assert!(same_content(b"a\nb\n", b"a\r\nb\n"));
    assert!(same_content(b"a\nb", b"a\nb"));
    assert!(!same_content(b"a\nb\n", b"a\r\nc\n"));
    // The commit has a CR of its own: byte for byte.
    assert!(!same_content(b"a\r\nb\n", b"a\nb\n"));
    // Binary content, and a lone CR.
    assert!(!same_content(b"a\0\nb", b"a\0\r\nb"));
    assert!(!same_content(b"a\nb", b"a\rb"));
}
