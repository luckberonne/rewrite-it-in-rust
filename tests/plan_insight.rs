//! What `plan` says about cycles, big modules and where to resume.

use std::path::PathBuf;
use std::process::Command;

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-insight-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        Self(dir)
    }

    fn source(&self, name: &str, body: &str) {
        std::fs::write(self.0.join("src").join(name), body).unwrap();
    }

    fn plan(&self, extra: &[&str]) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "plan"])
            .arg(self.0.join("src"))
            .args(extra)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `a → b → c → d → a`; `d` imports `a` once, the others import their neighbour three times.
fn ring(p: &Project) {
    p.source("a.py", "import b\nimport b\nimport b\n");
    p.source("b.py", "import c\nimport c\nimport c\n");
    p.source("c.py", "import d\nimport d\nimport d\n");
    p.source("d.py", "import a\n");
}

#[test]
fn a_small_cycle_is_ported_whole() {
    let p = Project::new("small");
    p.source("a.py", "import b\n");
    p.source("b.py", "import a\n");
    let plan = p.plan(&[]);
    assert!(plan.contains("Port it whole: 2 modules"), "{plan}");
    assert!(!plan.contains("Cheapest cut"), "{plan}");
}

#[test]
fn a_big_cycle_names_the_edge_with_fewest_imports() {
    let p = Project::new("ring");
    ring(&p);
    let plan = p.plan(&[]);
    assert!(
        plan.contains("Cheapest cut: `d` stops importing `a` (1 import). No cycle is left"),
        "{plan}"
    );
}

#[test]
fn a_module_over_a_thousand_lines_says_split_first() {
    let p = Project::new("big");
    let body: String = (0..1001).map(|i| format!("x{i} = {i}\n")).collect();
    p.source("big.py", &body);
    p.source("small.py", "y = 1\n");
    let plan = p.plan(&[]);
    let row = plan
        .lines()
        .find(|l| l.starts_with("| [ ]") && l.contains("`big`"))
        .unwrap();
    assert!(row.contains("**split first**: 1,001 lines"), "{row}");
    let small = plan
        .lines()
        .find(|l| l.starts_with("| [ ]") && l.contains("`small`"))
        .unwrap();
    assert!(!small.contains("split first"), "{small}");
}

#[test]
fn resume_section_says_what_is_next_and_how_to_refresh() {
    let p = Project::new("resume");
    ring(&p);
    p.source("leaf.py", "z = 1\n");
    let plan = p.plan(&["--all-dirs"]);
    let at = plan.find("## Resume here").expect("no section");
    let section = &plan[at..];
    let section = &section[..section.find("\n## Strategy").unwrap()];
    assert!(section.contains("`leaf`"), "{section}");
    assert!(section.contains("1 dependency cycle(s)"), "{section}");
    assert!(section.contains("cargo riir plan"), "{section}");
}

#[test]
fn notes_under_a_cycle_survive_a_second_run() {
    let p = Project::new("keep");
    ring(&p);
    let file = p.0.join("PLAN.md");
    let run = || {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "plan"])
            .arg(p.0.join("src"))
            .arg("-o")
            .arg(&file)
            .output()
            .unwrap();
        assert!(out.status.success());
    };
    run();
    let text = std::fs::read_to_string(&file).unwrap();
    let marker = "No cycle is left after that.";
    let edited = text.replacen(
        marker,
        &format!("{marker} MY NOTE: d's import is in a test."),
        1,
    );
    std::fs::write(&file, edited).unwrap();
    run();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("MY NOTE: d's import is in a test."), "{text}");
    assert_eq!(text.matches("## Resume here").count(), 1);
}

#[test]
fn when_no_single_edge_ends_the_cycle_the_cheapest_ones_are_listed() {
    let p = Project::new("star");
    p.source("a.py", "import b\nimport c\nimport d\n");
    p.source("b.py", "import a\n");
    p.source("c.py", "import a\nimport a\n");
    p.source("d.py", "import a\nimport a\nimport a\n");
    let plan = p.plan(&[]);
    assert!(
        plan.contains("Cheapest cuts, 3 imports in all: `a` stops importing `b` (1 import)"),
        "{plan}"
    );
    assert!(
        plan.contains("`a` stops importing `d` (1 import)"),
        "{plan}"
    );
}
