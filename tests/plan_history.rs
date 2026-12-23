//! `plan --history`: counts from the local git history.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Repo(PathBuf);

impl Repo {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-history-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn git(&self, args: &[&str]) {
        git_in(&self.0, args);
    }

    fn init(&self) {
        self.git(&["init", "-q"]);
    }

    fn write(&self, name: &str, body: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
    }

    fn plan(&self) -> String {
        plan_of(&self.0)
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git_in(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn plan_of(dir: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "plan"])
        .arg(dir)
        .arg("--history")
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `a.py` and `c.py` change together four times; `b.py` imports `a.py`, and goes along once.
fn project(r: &Repo) {
    r.init();
    r.write("a.py", "x = 0\n");
    r.write("b.py", "import a\n");
    r.write("c.py", "y = 0\n");
    r.commit("start");
    for i in 1..=4 {
        r.write("a.py", &format!("x = {i}\n"));
        r.write("c.py", &format!("y = {i}\n"));
        if i == 1 {
            r.write("b.py", "import a\nz = 1\n");
        }
        r.commit(&format!("change {i}"));
    }
}

#[test]
fn hot_files_and_files_that_change_together_are_counted() {
    let r = Repo::new("counts");
    project(&r);
    let plan = r.plan();
    assert!(plan.contains("## What changes (git history)"));
    assert!(plan.contains("Counted 5 commits"), "{plan}");
    assert!(plan.contains("That is the whole history."));
    assert!(plan.contains("| `a.py` | 5 |"), "a.py was in 5 commits");
    let together: Vec<&str> = plan
        .lines()
        .skip_while(|l| !l.starts_with("### Files that change together"))
        .filter(|l| l.starts_with("| `a.py`") || l.starts_with("| `b.py`"))
        .collect();
    assert_eq!(
        together,
        ["| `a.py` | `c.py` | 5 | 5 | 5 |"],
        "b.py imports a.py: not hidden"
    );
}

#[test]
fn without_the_flag_there_is_no_history_section() {
    let r = Repo::new("off");
    project(&r);
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "plan"])
        .arg(&r.0)
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&out.stdout).contains("git history"));
}

#[test]
fn a_folder_without_git_says_so() {
    let r = Repo::new("nogit");
    r.write("a.py", "x = 1\n");
    let plan = r.plan();
    assert!(
        plan.contains("No history was read: this folder is not in a git repository"),
        "{plan}"
    );
}

#[test]
fn a_repository_without_commits_says_so() {
    let r = Repo::new("empty");
    r.init();
    r.write("a.py", "x = 1\n");
    assert!(r.plan().contains("the repository has no commits yet"));
}

#[cfg(unix)]
#[test]
fn a_shallow_clone_is_named() {
    let r = Repo::new("shallow");
    project(&r);
    let clone = Repo::new("shallow-clone");
    std::fs::remove_dir_all(&clone.0).unwrap();
    let url = format!("file://{}", r.0.display());
    let parent = clone.0.parent().unwrap();
    git_in(
        parent,
        &[
            "clone",
            "-q",
            "--depth",
            "2",
            &url,
            clone.0.to_str().unwrap(),
        ],
    );
    let plan = clone.plan();
    assert!(plan.contains("shallow clone"), "{plan}");
    assert!(plan.contains("Counted 2 commits"));
    assert!(!plan.contains("That is the whole history."));
}

#[test]
fn a_commit_that_touches_everything_is_left_out() {
    let r = Repo::new("bulk");
    r.init();
    for i in 0..60 {
        r.write(&format!("m{i}.py"), "x = 0\n");
    }
    r.commit("add all");
    for i in 0..60 {
        r.write(&format!("m{i}.py"), "x = 1\n");
    }
    r.commit("format all");
    let plan = r.plan();
    assert!(
        plan.contains("leaving out 2 that touched over 50 files each"),
        "{plan}"
    );
    assert!(plan.contains("nothing to rank"));
}

#[test]
fn a_subfolder_counts_only_its_own_files() {
    let r = Repo::new("sub");
    project(&r);
    r.write("other/z.py", "q = 1\n");
    r.commit("elsewhere");
    let plan = plan_of(&r.0.join("other"));
    assert!(plan.contains("Counted 1 commit "), "{plan}");
}

#[test]
fn rewriting_the_plan_keeps_a_note_in_the_history_tables() {
    let r = Repo::new("rewrite");
    project(&r);
    let file = r.0.join("PLAN.md");
    let run = || {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "plan"])
            .arg(&r.0)
            .args(["--history", "-o"])
            .arg(&file)
            .output()
            .unwrap();
        assert!(out.status.success());
    };
    run();
    let first = std::fs::read_to_string(&file).unwrap();
    run();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), first);
    let noted = first.replace(
        "| `a.py` | `c.py` | 5 | 5 | 5 |",
        "| `a.py` | `c.py` | 5 | 5 | 5 | both read config.yml |",
    );
    std::fs::write(&file, noted).unwrap();
    r.write("a.py", "x = 9\n");
    r.write("c.py", "y = 9\n");
    r.commit("change 5");
    run();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("both read config.yml"), "{text}");
    assert!(text.contains("| `a.py` | `c.py` | 6 | 6 | 6 |"));
}
