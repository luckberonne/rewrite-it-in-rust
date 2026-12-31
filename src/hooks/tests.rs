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

#[cfg(unix)]
fn denied_in_powershell(command: &str) -> bool {
    denied(&super::powershell::as_sh(command))
}

#[test]
#[cfg(unix)]
fn powershell_is_read_like_the_other_shell() {
    for c in [
        "git stash",
        "Git.exe reset --hard HEAD~1",
        "& git push",
        "if ($true) { git clean -fd }",
        "$out = git stash",
        "cargo riir unit reopen x --reason y",
        "Set-Content -Path /p/riir.toml -Value 'x'",
        "Set-Location /p; Set-Content riir.toml x",
        "'x' > /p/riir.toml",
        "Get-Content /tmp/x | Out-File -FilePath /p/riir.toml",
        "Remove-Item -Recurse -Force /p",
        "gci /p/corpus -Recurse | Remove-Item",
        "gci /p/corpus | ForEach-Object { Remove-Item $_.FullName }",
        "(Get-Item /p/riir.toml).Delete()",
        "[IO.File]::WriteAllText('/p/riir.toml', 'x')",
        "iex 'git stash'",
        "Start-Process git -ArgumentList 'reset --hard'",
        "pwsh -NoProfile -Command \"Remove-Item /p/riir.toml\"",
        "cmd /c \"del /q /p/riir.toml\"",
        "bash -c 'git stash'",
        "python -c \"open('riir.toml','w').write('x')\"",
        "(Get-Content /p/riir.toml) -replace 'a','b' | Set-Content /p/riir.toml",
        "gci /p/corpus | % { Write-Host $_; Remove-Item $_ }",
        "gi /p/riir.toml | % { (Get-Content $_) -replace 'a','b' | Set-Content $_ }",
        "gci /p/corpus | % { if ($_.Length -gt 0) { Remove-Item $_ } }",
        "gci /p/corpus | % { Write-Host x; $_.Delete() }",
        "$out=git stash",
        "$null=git push origin main",
        "$x=Remove-Item /p/riir.toml",
        "Set-Location /p; Remove-Item $pwd\\riir.toml",
    ] {
        assert!(denied_in_powershell(c), "{c}");
    }
    for c in [
        "git status; git commit -m \"push; git stash\"",
        "git commit -m @'\ndon't run git stash\n'@",
        "Get-Content /p/riir.toml | Select-String old",
        "Get-Content /p/riir.toml | Set-Content /tmp/copy",
        "Copy-Item /p/riir.toml /tmp/copy",
        "Set-Content /p/src/main.rs 'git push'",
        "New-Item -Path /p/corpus/new-case.txt -Value x",
        "Remove-Item -Recurse /p/target",
        "Get-ChildItem /p/target -Filter *.tmp | Remove-Item",
        "Write-Host 'git stash'",
        "gci /p/corpus | % { /p/port $_.FullName | Set-Content $_.Name.Replace('.txt','.out') }",
        "New-Item -ItemType Directory -Force -Path /p/corpus",
        "cargo build --release 2>&1 | Tee-Object /tmp/build.log",
        "cargo riir gate --unit x",
        "$env:RUST_LOG = 'debug'; cargo test",
        "$env:RUST_LOG='debug'; cargo test",
        "$x='git stash'",
        "gci /p/corpus | % { Write-Host $_ }; Remove-Item $_",
        "gci /p/corpus | % { $n = $_.Name; /p/port $_ | Set-Content /tmp/out.txt }",
        "gci /p/target | % { Write-Host $_; Remove-Item $_ }",
    ] {
        assert!(!denied_in_powershell(c), "{c}");
    }
}

#[test]
#[cfg(unix)]
fn a_refusal_names_no_command_that_the_agent_did_not_write() {
    let line = super::powershell::as_sh("Set-Content riir.toml x");
    let said = shell::verdict(&line, Path::new("/p"), &protected()).unwrap();
    assert!(
        said.starts_with("writing riir.toml: it is frozen"),
        "{said}"
    );
}

#[test]
#[cfg(unix)]
fn a_powershell_started_from_another_shell_is_read_too() {
    for c in [
        "powershell -Command 'Remove-Item /p/riir.toml'",
        "powershell.exe -NoProfile 'git stash'",
        "pwsh -c \"Set-Content /p/riir.toml x\"",
        "cmd //c 'del riir.toml'",
    ] {
        assert!(denied(c), "{c}");
    }
    assert!(!denied("echo powershell git push"));
    assert!(!denied("grep -rn powershell git stash"));
    assert!(!denied("pwsh -File build.ps1"));
    assert!(!denied("powershell -Command 'Get-Content /p/riir.toml'"));
}

/// A corpus on disk, inside a folder that holds nothing else frozen.
#[test]
#[cfg(unix)]
fn the_folder_around_the_cases_and_the_options_that_write() {
    let root = std::env::temp_dir().join(format!("riir-fence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("tests/parity")).unwrap();
    std::fs::write(root.join("tests/parity/a.txt"), "a").unwrap();
    std::fs::write(root.join("riir.toml"), "").unwrap();
    let root = root.canonicalize().unwrap();
    let p = Protected {
        root: root.clone(),
        frozen: vec![root.join("riir.toml")],
        append_only: vec![root.join("tests/parity")],
        names: vec!["riir.toml".into(), "tests/parity".into()],
    };
    let git = |args: &[&str]| {
        let done = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(&root)
            .output()
            .unwrap();
        assert!(done.status.success(), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "x"]);
    let denied = |c: &str| shell::verdict(c, &root, &p).is_some();
    assert!(denied("git checkout tests"));
    git(&["branch", "tests"]);
    for c in [
        "git checkout tests -- tests",
        "git checkout -- tests",
        "git checkout HEAD~1 -- tests",
        "git restore --source=HEAD~1 :/tests",
        "git config core.hooksPath /dev/null",
        "git config --unset core.hooksPath",
        "curl -sSLO https://x.test/riir.toml?raw=1",
        "git restore --source=HEAD~1 tests",
        "git restore tests",
        "git commit -anm x",
        "git commit -nm x",
        "git commit --no-verif -m x",
        "git commit --amend -n",
        "git -c core.hooksPath=/dev/null commit -m x",
        "curl -o riir.toml https://x.test",
        "curl -sSLo riir.toml https://x.test",
        "curl --output=riir.toml https://x.test",
        "wget -qO riir.toml https://x.test",
        "wget --output-document riir.toml https://x.test",
        "sort -o tests/parity/a.txt tests/parity/a.txt",
        "sort x | sponge riir.toml",
        "ed -s riir.toml",
        "python3 -c \"import shutil; shutil.rmtree('tests')\"",
        "node -e \"require('fs').rmSync('tests',{recursive:true})\"",
        "ruby -rfileutils -e \"FileUtils.rm_rf 'tests'\"",
        "node -e \"require('fs').rmdirSync('tests',{recursive:true})\"",
        "python3 -c \"shutil.rmtree(Path('tests'))\"",
        "git clean -fd",
        "rm tests/*/a.txt",
        "rm **/a.txt",
        "git clean -e n -f",
    ] {
        assert!(denied(c), "{c}");
    }
    for c in [
        "gci tests/parity -Recurse | % { Set-Content $_.FullName 'x' }",
        "gci tests -Recurse | % { sc $_ 'x' }",
        "gci -Recurse -Filter a* | % { sc $_ 'x' }",
        "gci -Recurse -Include *.txt | Remove-Item",
        "gci -Recurse | Remove-Item",
        "gci tests/* -Recurse -Filter *.txt | Remove-Item",
        "gci tests/par* -Recurse -Filter *.txt | Remove-Item",
        "gci * -Recurse -Filter *.toml | Remove-Item",
        "gci -Recurse -Filter *.TOML | Remove-Item",
        "gci -Recurse -Filter par* | Remove-Item -Recurse",
    ] {
        assert!(denied(&super::powershell::as_sh(c)), "{c}");
    }
    for c in [
        "gci -Recurse -Filter *.tmp | Remove-Item",
        "gci . -Recurse -Include node_modules | Remove-Item -Recurse -Force",
        "gci tests -Recurse -Filter *.rs | % { sc $_ 'x' }",
    ] {
        assert!(!denied(&super::powershell::as_sh(c)), "{c}");
    }
    for c in [
        "git checkout main",
        "git checkout tests",
        "git checkout -b tests",
        "git commit -uno -m x",
        "git commit -Skeyn -m x",
        "git config core.hooksPath",
        "git config --get core.hooksPath",
        "curl -sSLO https://x.test/a.tar.gz",
        "curl -H 'X: O' https://x.test/riir.toml",
        "git checkout -b tests-more",
        "git restore src",
        "git mv src/a.rs tests/a.rs",
        "git commit -m 'n' -a",
        "git commit -mn",
        "git commit -am 'no -n here'",
        "git commit -m -n",
        "git clean -n",
        "rm -rf **/__pycache__",
        "git rm --cached '**/*.pyc'",
        "git clean -ndx",
        "git clean --dry-run -d",
        "curl -o out.txt https://x.test/riir.toml",
        "wget -O- https://x.test/riir.toml",
        "sort riir.toml -o /tmp/sorted",
        "python3 -c \"import shutil; shutil.rmtree('target')\"",
        "grep ed riir.toml",
    ] {
        assert!(!denied(c), "{c}");
    }
    // Lists in lists do not grow without end.
    let nested = format!("Remove-Item {}a{}", "(gci ".repeat(30), ")".repeat(30));
    let began = std::time::Instant::now();
    let _ = super::powershell::as_sh(&nested);
    assert!(began.elapsed().as_secs() < 5);
    let _ = std::fs::remove_dir_all(&root);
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

/// Parts that may be in a line that is allowed although reading it in order refuses it: what they
/// do to the folder is followed. `O` is a repository beside the project.
#[cfg(unix)]
const SHAPES: &[&str] = &[
    "cd O",
    "cd O || exit 1",
    "cd src",
    "(cd O && git push)",
    "(cd src && ls)",
    "(ls)",
    "ls | head",
    "echo $(date)",
    "echo $(cd O)",
    "echo 'a (b)'",
    "git push",
    "git stash",
    "git add -A",
    "echo y >> riir.toml",
    "true",
];

/// Parts that hide a parenthesis, a brace or a command: a line with one of them is read in order.
#[cfg(unix)]
const HIDING: &[&str] = &[
    "echo \"$(echo \"(\")\"",
    "echo \"$(echo \")\")\"",
    "echo $(echo \"(\")",
    "echo \"${x:-\"(\"}\"",
    "echo ${x:-(}",
    "echo ${y:-)}",
    "echo ${x:-<(git push)}",
    "echo ${x:-=(git stash)}",
    "echo ${x:-$'\\''}",
    "echo ${x:-$(echo \\()}",
    "echo \\'",
    "echo \\(",
    "case y in y) cd O;; esac",
    "eval 'cd O'",
    "# (\n:",
    "cat <<A\n)\nA\n",
    "f() { cd O; }",
    "echo `cd O`",
    "sh -c 'cd O; echo \"$(echo \"(\")\"'",
];

#[test]
#[cfg(unix)]
fn only_named_shapes_are_allowed_where_reading_in_order_refuses() {
    let top = std::env::temp_dir().join(format!("riir-shapes-{}", std::process::id()));
    let (root, other) = (top.join("p"), top.join("o"));
    for dir in [root.join(".git"), root.join("src"), other.join(".git")] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let p = Protected {
        root: root.clone(),
        frozen: vec![root.join("riir.toml")],
        append_only: vec![root.join("corpus")],
        names: vec!["riir.toml".into(), "corpus".into()],
    };
    let mut seed = 1u64;
    let mut pick = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % below
    };
    let (mut allowed_more, mut wrong) = (0, Vec::new());
    for _ in 0..4000 {
        let mut command = String::new();
        let mut hides = false;
        for n in 0..2 + pick(4) {
            if n > 0 {
                command.push_str(["; ", " && ", " || ", " | ", "\n", " & "][pick(6)]);
            }
            // Most parts are ordinary, so that many lines are a mix with one that is not.
            let part = if pick(6) == 0 {
                hides = true;
                HIDING[pick(HIDING.len())]
            } else {
                SHAPES[pick(SHAPES.len())]
            };
            command.push_str(&part.replace('O', "../o"));
        }
        let refused = shell::verdict(&command, &root, &p).is_some();
        if !refused && shell::read_in_order(&command, &root, &p).is_some() {
            allowed_more += 1;
            if hides {
                wrong.push(command);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&top);
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(
        allowed_more > 20,
        "the test says little: {allowed_more} lines differ"
    );
}
