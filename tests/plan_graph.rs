//! The Mermaid graph in the plan.

use std::path::PathBuf;
use std::process::Command;

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-graph-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn source(&self, name: &str, body: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn plan(&self, extra: &[&str]) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "plan"])
            .arg(&self.0)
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

fn mermaid(plan: &str) -> &str {
    let from = plan.find("```mermaid\n").expect("a graph") + "```mermaid\n".len();
    let len = plan[from..].find("```").expect("a closed block");
    &plan[from..from + len]
}

#[test]
fn the_plan_draws_modules_in_their_waves() {
    let p = Project::new("small");
    p.source("a.py", "import b\n");
    p.source("b.py", "x = 1\n");
    let plan = p.plan(&[]);
    let g = mermaid(&plan);
    assert!(g.starts_with("flowchart LR\n"));
    assert!(g.contains("subgraph w0[\"Wave 0\"]") && g.contains("subgraph w1[\"Wave 1\"]"));
    assert!(g.contains("\"a\"") && g.contains("\"b\""));
    assert_eq!(g.matches("-->").count(), 1);
}

#[test]
fn no_imports_no_graph() {
    let p = Project::new("none");
    p.source("a.py", "x = 1\n");
    p.source("b.py", "y = 1\n");
    assert!(!p.plan(&[]).contains("mermaid"));
}

#[test]
fn a_big_project_is_collapsed_and_stays_small() {
    let p = Project::new("big");
    for i in 0..400 {
        let dep = if i == 0 {
            String::new()
        } else {
            format!("import pkg{}.m{}\n", (i - 1) % 8, i - 1)
        };
        p.source(&format!("pkg{}/m{i}.py", i % 8), &format!("{dep}x = {i}\n"));
    }
    let plan = p.plan(&[]);
    assert!(plan.contains("directories"), "says it is collapsed");
    assert!(mermaid(&plan).chars().count() < 45_000);
    assert!(mermaid(&plan).contains("pkg3/ (50 modules)"));
}

#[test]
fn rewriting_the_plan_keeps_notes_and_one_graph() {
    let p = Project::new("keep");
    p.source("a.py", "import b\n");
    p.source("b.py", "x = 1\n");
    let file = p.0.join("PLAN.md");
    let run = || {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "plan"])
            .arg(&p.0)
            .arg("-o")
            .arg(&file)
            .output()
            .unwrap();
        assert!(out.status.success());
    };
    run();
    let text = std::fs::read_to_string(&file).unwrap();
    let noted = text.replace("```mermaid\n", "My note about the graph\n\n```mermaid\n");
    std::fs::write(&file, noted).unwrap();
    p.source("c.py", "import a\n");
    run();
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.matches("```mermaid").count(), 1);
    assert!(text.contains("My note about the graph"));
    assert_eq!(mermaid(&text).matches("-->").count(), 2);
}

fn write_plan(p: &Project, file: &std::path::Path) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "plan"])
        .arg(&p.0)
        .arg("-o")
        .arg(file)
        .output()
        .unwrap();
    assert!(out.status.success());
}

#[test]
fn a_second_run_changes_nothing_and_a_note_after_the_graph_stays_after_it() {
    let p = Project::new("idem");
    p.source("a.py", "import b\n");
    p.source("b.py", "x = 1\n");
    let file = p.0.join("PLAN.md");
    write_plan(&p, &file);
    let first = std::fs::read_to_string(&file).unwrap();
    write_plan(&p, &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), first);
    let noted = first.replacen("```\n\n", "```\n\nMy note after it\n\n", 1);
    std::fs::write(&file, &noted).unwrap();
    p.source("c.py", "import a\n");
    write_plan(&p, &file);
    let text = std::fs::read_to_string(&file).unwrap();
    let graph_end = text
        .find("```\n\nMy note after it")
        .expect("note after the graph");
    assert!(
        mermaid(&text).matches("-->").count() == 2 && graph_end > text.find("```mermaid").unwrap()
    );
}

#[test]
fn a_graph_the_user_edited_is_kept() {
    let p = Project::new("edited");
    p.source("a.py", "import b\n");
    p.source("b.py", "x = 1\n");
    let file = p.0.join("PLAN.md");
    write_plan(&p, &file);
    let text = std::fs::read_to_string(&file).unwrap();
    let edited = text.replacen("  n0 --> n1\n", "  n0 --> n1\n  n1 --> n0\n", 1);
    std::fs::write(&file, edited).unwrap();
    write_plan(&p, &file);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("  n1 --> n0\n"),
        "the user's line is not lost"
    );
}

/// Taking a line out leaves a diagram made only of lines the tool wrote: it is still an edit.
#[test]
fn a_graph_with_a_line_taken_out_is_kept() {
    let p = Project::new("pruned");
    p.source("a.py", "import b\nimport c\n");
    p.source("b.py", "x = 1\n");
    p.source("c.py", "y = 1\n");
    let file = p.0.join("PLAN.md");
    write_plan(&p, &file);
    let text = std::fs::read_to_string(&file).unwrap();
    let edges: Vec<&str> = text.lines().filter(|l| l.contains(" --> ")).collect();
    assert_eq!(edges.len(), 2, "{text}");
    let pruned = text.replacen(&format!("{}\n", edges[0]), "", 1);
    std::fs::write(&file, pruned).unwrap();
    write_plan(&p, &file);
    let text = std::fs::read_to_string(&file).unwrap();
    // Their diagram with one edge, and the tool's with both.
    assert_eq!(text.matches("```mermaid").count(), 2, "{text}");
    assert_eq!(text.matches(edges[0]).count(), 1, "{text}");
    assert_eq!(text.matches(edges[1]).count(), 2, "{text}");
}

/// A diagram of the user's that happens to hold only lines the tool writes is not the tool's.
#[test]
fn a_diagram_the_user_wrote_is_kept_even_with_tool_lines() {
    let p = Project::new("theirs");
    p.source("a.py", "import b\n");
    p.source("b.py", "x = 1\n");
    let file = p.0.join("PLAN.md");
    write_plan(&p, &file);
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("\n```mermaid\nflowchart LR\n```\n");
    std::fs::write(&file, text).unwrap();
    write_plan(&p, &file);
    let text = std::fs::read_to_string(&file).unwrap();
    assert_eq!(text.matches("```mermaid").count(), 2, "{text}");
}
