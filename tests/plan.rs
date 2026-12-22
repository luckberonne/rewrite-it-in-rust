//! `plan -o FILE` run over a plan a person has worked on.

use std::path::{Path, PathBuf};
use std::process::Command;

struct Project(PathBuf);

impl Project {
    /// `a.py` and `b.py` are leaves; `app.py` imports both.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-plan-it-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let project = Self(dir);
        project.source("a.py", "def a():\n    return 1\n");
        project.source("b.py", "def b():\n    return 2\n");
        project.source("app.py", "import a\nimport b\nprint(a.a() + b.b())\n");
        project
    }

    fn source(&self, name: &str, body: &str) {
        std::fs::write(self.0.join("src").join(name), body).unwrap();
    }

    fn file(&self) -> PathBuf {
        self.0.join("PLAN.md")
    }

    fn run(&self, extra: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "plan"])
            .arg(self.0.join("src"))
            .arg("-o")
            .arg(self.file())
            .args(extra)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn plan(&self, extra: &[&str]) -> String {
        let (ok, err) = self.run(extra);
        assert!(ok, "{err}");
        read(&self.file())
    }

    fn edit(&self, from: &str, to: &str) {
        let text = read(&self.file());
        assert!(text.contains(from), "no {from:?} in\n{text}");
        std::fs::write(self.file(), text.replacen(from, to, 1)).unwrap();
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn row<'a>(plan: &'a str, module: &str) -> &'a str {
    let name = format!("| `{module}");
    plan.lines()
        .find(|l| l.starts_with("| [") && l.contains(&name))
        .unwrap_or_else(|| panic!("no row for {module} in\n{plan}"))
}

#[test]
fn an_unchanged_project_leaves_the_file_as_it_is() {
    let p = Project::new("same");
    let first = p.plan(&[]);
    assert_eq!(p.plan(&[]), first);
}

#[test]
fn ticks_and_notes_survive_and_counts_are_updated() {
    let p = Project::new("keep");
    p.plan(&[]);
    p.edit("| [ ] | `a", "| [x] | `a");
    p.edit("- [ ] Delete dead code", "- [x] Delete dead code");
    p.edit(
        "- [ ] `git tag last-before-rust`",
        "- [ ] `git tag last-before-rust` (ask Ana first)\n  - tagged on the old server too",
    );
    p.edit(
        "## Inventory\n",
        "## Inventory\n\nOur note: ignore the scripts.\n",
    );
    p.edit("### Phase 1", "```sh\n- [ ] not a box\n```\n\n### Phase 1");
    let mut text = read(&p.file());
    text.push_str("\n## Decisions\n\nWe keep the CLI flags.\n");
    std::fs::write(p.file(), text).unwrap();
    p.source("a.py", "def a():\n    x = 1\n    y = 2\n    return x + y\n");

    let (ok, err) = p.run(&[]);
    assert!(ok, "{err}");
    let plan = read(&p.file());
    assert!(row(&plan, "a").starts_with("| [x] |"), "{plan}");
    assert!(row(&plan, "a").contains("| 4 |"), "new count: {plan}");
    for kept in [
        "- [x] Delete dead code",
        "- [ ] `git tag last-before-rust` (ask Ana first)\n  - tagged on the old server too\n",
        "## Inventory\n\nOur note: ignore the scripts.\n",
        "```sh\n- [ ] not a box\n```",
        "## Decisions\n\nWe keep the CLI flags.\n",
    ] {
        assert_eq!(plan.matches(kept).count(), 1, "{kept:?} in\n{plan}");
    }
    assert!(!plan.contains("## Kept from"), "{plan}");
    assert!(err.contains("2 ticked"), "{err}");
    assert_eq!(p.plan(&[]), plan, "a second run changes nothing");
}

#[test]
fn edited_cells_and_added_columns_stay_in_their_row() {
    let p = Project::new("cells");
    p.plan(&[]);
    let text = read(&p.file());
    let old = row(&text, "a").to_string();
    p.edit(&old, &format!("{old} Ana |"));
    let old = row(&text, "b").to_string();
    let why = old.trim_end_matches(" |").rsplit(" | ").next().unwrap();
    p.edit(&old, &old.replace(why, "blocked: needs a \\| parser"));

    let plan = p.plan(&[]);
    assert!(row(&plan, "a").ends_with("| Ana |"), "{plan}");
    assert!(
        row(&plan, "b").ends_with("| blocked: needs a \\| parser |"),
        "{plan}"
    );
    assert_eq!(p.plan(&[]), plan);
}

#[test]
fn a_module_that_disappears_is_reported_and_its_tick_kept() {
    let p = Project::new("gone");
    p.plan(&[]);
    p.edit("| [ ] | `a", "| [x] | `a");
    std::fs::remove_file(p.0.join("src/a.py")).unwrap();
    p.source("app.py", "import b\nprint(b.b())\n");

    let (ok, err) = p.run(&[]);
    assert!(ok, "{err}");
    assert!(err.contains("No longer found by the scan: `a"), "{err}");
    let plan = read(&p.file());
    let gone = plan.split("## No longer in this plan").nth(1).unwrap();
    assert!(row(gone, "a").starts_with("| [x] |"), "{plan}");
    assert_eq!(p.plan(&[]), plan);

    // It comes back: the tick goes back to its wave.
    p.source("a.py", "def a():\n    return 1\n");
    let plan = p.plan(&[]);
    assert!(row(&plan, "a").starts_with("| [x] |"), "{plan}");
    assert!(!plan.contains("## No longer"), "{plan}");
}

#[test]
fn a_ticked_module_is_listed_beyond_the_per_wave_limit() {
    let p = Project::new("limit");
    p.plan(&["--per-wave", "0"]);
    p.edit("| [ ] | `a", "| [x] | `a");
    p.edit("| [ ] | `b", "| [x] | `b");
    let plan = p.plan(&["--per-wave", "1"]);
    assert!(row(&plan, "a").starts_with("| [x] |"), "{plan}");
    assert!(row(&plan, "b").starts_with("| [x] |"), "{plan}");
}

#[test]
fn a_plan_from_an_older_version_loses_nothing() {
    let p = Project::new("legacy");
    let plan = p.plan(&[]);
    let plain = plan.split("\n\n<!-- riir-plan-base:").next().unwrap();
    std::fs::write(
        p.file(),
        format!("{plain}\nMy last words.\n").replace('\n', "\r\n"),
    )
    .unwrap();
    p.edit("| [ ] | `a", "| [X] | `a");
    let plan = p.plan(&[]);
    assert!(row(&plan, "a").starts_with("| [X] |"), "{plan}");
    assert!(plan.contains("My last words.\r\n"), "{plan}");
    assert!(!plan.contains("## Kept from"), "{plan}");
}

#[test]
fn another_file_is_not_overwritten_without_force() {
    let p = Project::new("force");
    std::fs::write(p.file(), "# My README\n").unwrap();
    let (ok, err) = p.run(&[]);
    assert!(!ok && err.contains("--force"), "{err}");
    assert_eq!(read(&p.file()), "# My README\n");
    std::fs::write(p.file(), [0xff, 0xfe, 0]).unwrap();
    assert!(!p.run(&[]).0);
    let plan = p.plan(&["--force"]);
    assert!(plan.starts_with("# 🦀 RIIR plan"), "{plan}");
    p.edit("| [ ] | `a", "| [x] | `a");
    assert!(row(&p.plan(&["--force"]), "a").starts_with("| [ ] |"));
}

#[test]
fn a_note_on_a_heading_stays_there() {
    let p = Project::new("heading");
    p.plan(&[]);
    p.edit("### Wave 0 — 2 modules", "### Wave 0 — 2 modules (Ana)");
    p.edit(
        "### Phase 0 — Before any Rust",
        "### Phase 0 — Before any Rust, in May",
    );
    p.source("c.py", "def c():\n    return 3\n");
    for _ in 0..2 {
        let plan = p.plan(&[]);
        assert!(plan.contains("\n### Wave 0 — 3 modules (Ana)\n"), "{plan}");
        assert!(
            plan.contains("\n### Phase 0 — Before any Rust, in May\n"),
            "{plan}"
        );
        assert_eq!(plan.matches("### Wave 0").count(), 1, "{plan}");
    }
}

#[test]
fn a_document_that_only_mentions_a_plan_is_not_one() {
    let p = Project::new("mention");
    let mine = "# Notes\n\nThe RIIR plan is in another file.\n";
    std::fs::write(p.file(), mine).unwrap();
    let (ok, err) = p.run(&[]);
    assert!(!ok && err.contains("does not look like a plan"), "{err}");
    assert_eq!(read(&p.file()), mine);
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_to_come_stays_a_link() {
    let p = Project::new("dangling");
    let real = p.0.join("real.md");
    std::os::unix::fs::symlink(&real, p.file()).unwrap();
    p.plan(&[]);
    assert!(p.file().is_symlink());
    assert!(read(&real).contains("RIIR plan"));
}
