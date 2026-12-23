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
