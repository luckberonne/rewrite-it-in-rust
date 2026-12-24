//! The original, or the cases, in a git submodule: the project's commit has only the name of a commit
//! of another repository, and the gate has to read the files there.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TOOL: &str = "import sys\nsys.stdout.write(open(sys.argv[1]).read())\n";
const PORT: &str = "use std::io::Write;\n\nfn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    match std::fs::read(&path) {\n        Ok(bytes) => std::io::stdout().write_all(&bytes).unwrap(),\n        Err(_) => std::process::exit(1),\n    }\n}\n";

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        // The other repository is a folder of this machine.
        .args(["-c", "protocol.file.allow=always"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn commit(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", "step"]);
}

/// Deleted at the end of the test: `tool` and `cases` are the other repositories, `app` the project,
/// which has them as `legacy` and `corpus`.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(name: &str, original: &str) -> Self {
        let home = std::env::temp_dir().join(format!("riir-module-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let (tool, cases) = (home.join("tool"), home.join("cases"));
        write(&tool, "src/show.py", TOOL);
        // Nothing loads a file like this by its name, so no other rule sees it.
        write(&tool, "src/table.go", "package table\n");
        write(&tool, "README", "the original\n");
        write(
            &cases,
            "a.txt",
            "a case with more than forty characters of text in it\n",
        );
        write(&cases, "b.txt", "another\n");
        for repo in [&tool, &cases] {
            git(repo, &["init", "-q", "-b", "main"]);
            commit(repo);
        }
        let app = home.join("app");
        write(&app, "src/main.rs", "fn main() {}\n");
        write(&app, ".gitignore", "target/\nCargo.lock\n");
        write(
            &app,
            "Cargo.toml",
            "[package]\nname = \"show\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
        );
        write(
            &app,
            "riir.toml",
            &format!(
                "[diff]\nold = \"python3 legacy/src/show.py {{}}\"\nnew = \"./target/debug/show {{}}\"\ninputs = [\"corpus\"]\nruns = 1\n[gate]\noriginal = \"{original}\"\n"
            ),
        );
        git(&app, &["init", "-q", "-b", "main"]);
        for (repo, at) in [("../tool", "legacy"), ("../cases", "corpus")] {
            git(&app, &["submodule", "--quiet", "add", repo, at]);
        }
        commit(&app);
        git(&app, &["tag", "pin"]);
        write(&app, "src/main.rs", PORT);
        Self(home)
    }

    fn app(&self) -> PathBuf {
        self.0.join("app")
    }

    fn riir(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(args)
            .current_dir(self.app())
            .env("NO_COLOR", "1")
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap()
    }

    /// The status of a check and all that it says.
    fn check(&self, id: &str) -> (String, String) {
        let out = self.riir(&["gate", "--fuzz", "4", "--json", "--base", "pin"]);
        let report: Value = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
        let checks = report["checks"].as_array().unwrap();
        let found = checks.iter().find(|c| c["id"] == id).unwrap();
        (
            found["status"].as_str().unwrap().to_string(),
            found.to_string(),
        )
    }
}

#[test]
fn an_untouched_submodule_is_the_original_that_was_pinned() {
    for (name, original) in [("whole", "legacy"), ("folder", "legacy/src")] {
        let home = Home::new(name, original);
        for id in ["sources", "guard"] {
            let (status, said) = home.check(id);
            assert_eq!(status, "pass", "{original}: {said}");
            assert!(!said.contains("new file"), "{original}: {said}");
        }
    }
}

#[test]
fn a_submodule_that_changed_is_not() {
    let home = Home::new("changed", "legacy");
    let legacy = home.app().join("legacy");
    let fails = |why: &str| {
        let (status, said) = home.check("sources");
        assert_eq!(status, "fail", "{said}");
        assert!(said.contains(why), "{said}");
    };
    write(&legacy, "src/table.go", "package other\n");
    fails("legacy/src/table.go was edited since the base");
    // Committed there, and then here: the pin still names the first commit.
    commit(&legacy);
    fails("legacy/src/table.go was edited since the base");
    commit(&home.app());
    fails("legacy/src/table.go was edited since the base");
    git(&legacy, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::remove_file(legacy.join("README")).unwrap();
    fails("legacy/README is gone");
    git(&legacy, &["checkout", "-q", "."]);
    write(&legacy, "src/json.py", "x = 1\n");
    fails("legacy/src/json.py is new in the original's folder");
}

/// Nothing to compare with is not a pass, and the reason has the command that solves it.
#[test]
fn a_submodule_that_is_not_there_cannot_be_judged() {
    let home = Home::new("empty", "legacy");
    git(
        &home.app(),
        &["submodule", "--quiet", "deinit", "-f", "legacy"],
    );
    let (status, said) = home.check("sources");
    assert_eq!(status, "not_checked", "{said}");
    assert!(
        said.contains("git submodule update --init --recursive -- legacy"),
        "{said}"
    );
    // The same files without their repository: nothing says that they are the same.
    write(&home.app(), "legacy/src/show.py", TOOL);
    assert_eq!(home.check("sources").0, "not_checked");
}

#[test]
fn cases_in_a_submodule_are_pinned_too() {
    let home = Home::new("cases", "legacy");
    let corpus = home.app().join("corpus");
    let pin = || {
        let out = home.riir(&["unit", "pin", "legacy/src/show"]);
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    write(&corpus, "b.txt", "easier\n");
    let (status, said) = home.check("guard");
    assert_eq!(status, "fail", "{said}");
    assert!(said.contains("b.txt"), "{said}");
    let (pinned, said) = pin();
    assert!(!pinned && said.contains("corpus"), "{said}");
    // Committed in the submodule, and the project still names the commit before.
    commit(&corpus);
    let (pinned, said) = pin();
    assert!(!pinned && said.contains("corpus"), "{said}");
    commit(&home.app());
    let (pinned, said) = pin();
    assert!(pinned, "{said}");
    // Only a folder of the submodule is the corpus: git says nothing of a path inside one.
    let home = Home::new("part", "legacy");
    let (app, corpus) = (home.app(), home.app().join("corpus"));
    write(&corpus, "part/c.txt", "one\n");
    commit(&corpus);
    let contract = std::fs::read_to_string(app.join("riir.toml")).unwrap();
    let part = contract.replace("[\"corpus\"]", "[\"corpus/part\"]");
    write(&app, "riir.toml", &part);
    commit(&app);
    let pin = || {
        let out = home.riir(&["unit", "pin", "legacy/src/show"]);
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    write(&corpus, "part/c.txt", "easier\n");
    let (pinned, said) = pin();
    assert!(!pinned && said.contains("corpus/part/c.txt"), "{said}");
    write(&corpus, "part/c.txt", "one\n");
    // Another file of the submodule is no case.
    write(&corpus, "a.txt", "edited\n");
    let (pinned, said) = pin();
    assert!(pinned, "{said}");
}

/// The gate builds and tests the project as the base had it: what it takes from a submodule is there.
#[test]
fn the_base_is_unpacked_with_its_submodules() {
    let home = Home::new("unpack", "legacy");
    write(&home.app(), "legacy/src/show.py", "edited\n");
    let into = home.0.join("base");
    let base = cargo_riir::guard::Snapshot::open(&home.app(), "pin").unwrap();
    assert!(base.unpack(&into).unwrap());
    let read = |rel: &str| std::fs::read_to_string(into.join(rel)).unwrap();
    assert_eq!(read("legacy/src/show.py"), TOOL);
    assert_eq!(read("corpus/b.txt"), "another\n");
}

/// git knows a submodule of a submodule only through the outer one: that is what to update, and the
/// inner one is named by its path from the top.
#[test]
fn a_missing_nested_submodule_is_named_from_the_top() {
    let home = Home::new("nested", "legacy");
    let inner = home.0.join("inner");
    write(&inner, "deep.py", "x = 1\n");
    git(&inner, &["init", "-q", "-b", "main"]);
    commit(&inner);
    let held = home.app().join("legacy");
    git(
        &held,
        &["submodule", "--quiet", "add", "../inner", "src/inner"],
    );
    commit(&held);
    commit(&home.app());
    git(&home.app(), &["tag", "-f", "pin"]);
    git(
        &held,
        &["submodule", "--quiet", "deinit", "-f", "src/inner"],
    );
    let (status, said) = home.check("sources");
    assert_eq!(status, "not_checked", "{said}");
    assert!(
        said.contains("the submodule legacy/src/inner does not"),
        "{said}"
    );
    assert!(
        said.contains("git submodule update --init --recursive -- legacy`"),
        "{said}"
    );
}
