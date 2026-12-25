#[cfg(unix)]
use super::guarded::Protected;
use super::guarded::normalize;
#[cfg(unix)]
use super::shell;
use super::words::parse;
use std::path::Path;
#[cfg(unix)]
use std::path::PathBuf;

#[cfg(unix)]
fn protected() -> Protected {
    Protected {
        root: PathBuf::from("/p"),
        frozen: vec![PathBuf::from("/p/riir.toml")],
        append_only: vec![PathBuf::from("/p/corpus")],
        names: vec!["riir.toml".into(), "corpus".into()],
    }
}

#[test]
fn normalizes_without_the_disk() {
    assert_eq!(
        normalize(Path::new("/p/./a/../riir.toml")),
        Path::new("/p/riir.toml")
    );
}

#[test]
#[cfg(unix)]
fn a_quoted_word_is_still_a_word() {
    let p = protected();
    let v = shell::verdict("echo \"x\" > '/p/riir.toml'", Path::new("/p"), &p);
    assert!(v.is_some());
    assert!(shell::verdict("echo stash > /p/notes.txt", Path::new("/p"), &p).is_none());
}

#[test]
#[cfg(unix)]
fn options_before_the_git_subcommand_do_not_hide_it() {
    let p = protected();
    assert!(shell::verdict("git -c core.x=1 -C /p stash", Path::new("/p"), &p).is_some());
}

#[cfg(unix)]
fn denied(command: &str) -> bool {
    shell::verdict(command, Path::new("/p"), &protected()).is_some()
}

#[test]
fn quotes_keep_a_text_in_one_word() {
    let cmds = parse("git commit -m \"push; git stash && more\" # git stash\nls");
    assert_eq!(cmds.len(), 2);
    assert_eq!(
        cmds[0].words,
        ["git", "commit", "-m", "push; git stash && more"]
    );
}

#[test]
fn redirections_and_heredocs_are_not_words_or_commands() {
    let cmds = parse("python3 - <<'PY' >out.txt 2>&1\ngit stash\nPY\nls");
    assert_eq!(cmds[0].words, ["python3", "-"]);
    assert_eq!(cmds[0].redirects, ["out.txt", "1"]);
    assert_eq!(cmds[0].heredoc, "git stash\n");
    assert_eq!(cmds[1].words, ["ls"]);
    assert_eq!(
        parse("echo x>a &>b >>c >|d")[0].redirects,
        ["a", "b", "c", "d"]
    );
}

#[test]
#[cfg(unix)]
fn a_mention_of_a_forbidden_command_is_not_the_command() {
    assert!(!denied(
        "git commit -m \"push the stash, git reset --hard\""
    ));
    assert!(!denied(
        "git commit -m \"$(cat <<'EOF'\navoid git stash\nEOF\n)\""
    ));
    assert!(!denied("echo git stash"));
    assert!(!denied("git stash list"));
    assert!(!denied("cp /p/riir.toml /tmp/copy"));
    assert!(!denied("cat /p/riir.toml > /tmp/copy"));
    assert!(!denied("git log --grep=stash"));
}

#[test]
#[cfg(unix)]
fn the_usual_ways_of_running_it_anyway_are_refused() {
    for c in [
        "/usr/bin/git stash",
        "git -C /p stash",
        "sh -c 'git stash'",
        "echo ok; (git stash)",
        "x=$(git stash)",
        "echo \"$(git push)\"",
        "eval git stash",
        "echo x>/p/riir.toml",
        "echo x >| /p/riir.toml",
        "echo x 1> /p/riir.toml",
        "sed -i s/a/b/ /p/riir.toml",
        "perl -pi -e s/a/b/ /p/riir.toml",
        "cd /p/corpus && sed -i s/a/b/ ../riir.toml",
        "cp /tmp/x /p/riir.toml",
        "rm -rf /p",
        "find /p -name '*.toml' -delete",
        "python3 -c \"open('riir.toml','w').write('x')\"",
        "python3 - <<'PY'\nimport pathlib\npathlib.Path('/p/riir.toml').write_text('x')\nPY",
        "git checkout --force",
    ] {
        assert!(denied(c), "{c}");
    }
}

#[test]
#[cfg(unix)]
fn a_script_that_only_reads_the_rules_may_write_elsewhere() {
    for c in [
        "python3 -c \"print(open('riir.toml').read().replace('a', 'b'))\"",
        "python3 -c \"open('out.txt','w').write(open('riir.toml').read())\"",
        "python3 -c \"from pathlib import Path; Path('out.txt').write_text(Path('riir.toml').read_text())\"",
        "python3 - <<'PY'\ndata = open('riir.toml').read()\nwith open('out.txt', 'w') as f:\n    f.write(data)\nPY",
        "node -e \"const fs=require('fs'); fs.writeFileSync('out.txt', fs.readFileSync('riir.toml','utf8').replace(/a/g, ''))\"",
        "git restore --staged .",
        "git restore -S riir.toml",
    ] {
        assert!(!denied(c), "{c}");
    }
    for c in [
        "python3 -c \"from pathlib import Path; Path('riir.toml').replace('x')\"",
        "python3 -c \"import os; os.replace('x', 'riir.toml')\"",
        "python3 -c \"import os; os.replace('riir.toml', 'x')\"",
        "python3 -c \"p='riir.toml'; open(p,'w').write('')\"",
        "python3 -c \"open('out.txt','w').write(''); open('riir.toml','w').write('')\"",
        "python3 -c \"f=open('riir.toml','r+'); open('out.txt','w').write(''); f.write('')\"",
        "python3 - <<'PY'\nwith open('out.txt', 'w') as f:\n    f.write('')\nf = open('riir.toml', 'r+')\nf.write('')\nPY",
        "python3 -c \"import os; os.chdir('corpus'); open('a.txt','w').write('riir.toml')\"",
        "git restore --staged --worktree .",
        "git restore -SW .",
        "git restore --staged --source=HEAD~3 riir.toml",
        "git restore .",
    ] {
        assert!(denied(c), "{c}");
    }
}

/// The documented matching of a `Bash(…)` rule: `*` is any text, and one that only ends the rule
/// after a space matches the command without arguments too.
fn matches(rule: &str, command: &str) -> bool {
    let pattern = rule.strip_prefix("Bash(").and_then(|r| r.strip_suffix(')'));
    let Some(pattern) = pattern else {
        return false;
    };
    let bare = pattern.strip_suffix(" *").filter(|p| !p.contains('*'));
    let text = regex::escape(pattern).replace("\\*", ".*");
    bare == Some(command)
        || regex::Regex::new(&format!("(?s)^{text}$"))
            .unwrap()
            .is_match(command)
}

#[test]
fn a_rule_stops_a_persons_step_and_not_a_text_that_names_it() {
    let rules = super::print::deny();
    let stopped = |command: &str| {
        let rules = rules.as_array().unwrap();
        rules.iter().any(|r| matches(r.as_str().unwrap(), command))
    };
    for c in [
        "cargo riir unit reopen u1 --reason x",
        "cargo-riir unit answer u1 x",
        "cargo +1.90 riir unit forget u1 --restart",
        "./target/release/cargo-riir diff --accept x",
        "/usr/bin/cargo-riir riir accept x",
        "cargo riir accept",
    ] {
        assert!(stopped(c), "{c}");
    }
    for c in [
        "git commit -m \"say when riir unit reopen is refused\"",
        "grep -rn \"riir accept \" docs",
        "rg 'cargo riir unit answer u1' .",
    ] {
        assert!(!stopped(c), "{c}");
    }
}
