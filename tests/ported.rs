//! End-to-end: `cargo riir ported` and `cargo riir status --drift`.

use std::path::Path;
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap(), text)
}

fn project() -> tempdir::Dir {
    let dir = tempdir::Dir::new();
    let p = dir.path();
    std::fs::create_dir_all(p.join("legacy/a")).unwrap();
    std::fs::create_dir_all(p.join("legacy/b")).unwrap();
    std::fs::create_dir_all(p.join("src")).unwrap();
    // Two files with the same name in different folders: only full paths tell them apart.
    std::fs::write(p.join("legacy/a/util.c"), "int a;\n").unwrap();
    std::fs::write(p.join("legacy/b/util.c"), "int b;\nint c;\n").unwrap();
    std::fs::write(p.join("src/util.rs"), "// port\n").unwrap();
    dir
}

mod tempdir {
    use std::path::{Path, PathBuf};
    pub struct Dir(PathBuf);
    impl Dir {
        pub fn new() -> Self {
            // A clock may tick in microseconds: two tests would share a folder. A counter does not.
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!("riir-ported-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        pub fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn nothing_registered_is_no_pass() {
    let dir = project();
    let (code, text) = riir(dir.path(), &["status", "--drift"]);
    assert_eq!(code, 2, "{text}");
    assert!(
        text.contains("nothing to check") && text.contains("ported add"),
        "{text}"
    );
}

#[test]
fn flags_a_changed_original_by_full_path_and_names_the_next_step() {
    let dir = project();
    let p = dir.path();
    let (code, text) = riir(
        p,
        &[
            "ported",
            "add",
            "legacy/a/util.c",
            "legacy/b/util.c",
            "--to",
            "src/util.rs",
        ],
    );
    assert_eq!(code, 0, "{text}");
    assert_eq!(riir(p, &["status", "--drift"]).0, 0);

    std::fs::write(p.join("legacy/b/util.c"), "int b;\nint d;\n").unwrap();
    let (code, text) = riir(p, &["status", "--drift"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("changed legacy/b/util.c"), "{text}");
    assert!(text.contains("same    legacy/a/util.c"), "{text}");
    assert!(text.contains("src/util.rs"), "{text}");
    assert!(
        text.contains("cargo riir ported add legacy/a/util.c legacy/b/util.c --to src/util.rs"),
        "{text}"
    );

    // Porting the change and adding again records the original as it is now.
    assert_eq!(
        riir(
            p,
            &[
                "ported",
                "add",
                "legacy/a/util.c",
                "legacy/b/util.c",
                "--to",
                "src/util.rs"
            ]
        )
        .0,
        0
    );
    assert_eq!(riir(p, &["status", "--drift"]).0, 0);
    let file = std::fs::read_to_string(p.join("riir.ported.toml")).unwrap();
    assert_eq!(file.matches("[[unit]]").count(), 1, "{file}");
}

#[test]
fn a_moved_or_deleted_file_fails_and_so_does_a_moved_rust_side() {
    let dir = project();
    let p = dir.path();
    riir(
        p,
        &["ported", "add", "legacy/a/util.c", "--to", "src/util.rs"],
    );
    std::fs::rename(p.join("legacy/a/util.c"), p.join("legacy/a/util2.c")).unwrap();
    let (code, text) = riir(p, &["status", "--drift", "--json"]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("\"state\": \"missing\"") && text.contains("\"holds\": false"),
        "{text}"
    );

    std::fs::rename(p.join("legacy/a/util2.c"), p.join("legacy/a/util.c")).unwrap();
    assert_eq!(riir(p, &["status", "--drift"]).0, 0);
    std::fs::rename(p.join("src/util.rs"), p.join("src/util_new.rs")).unwrap();
    let (code, text) = riir(p, &["status", "--drift"]);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("Rust side is not there") && text.contains("ported remove src/util.rs"),
        "{text}"
    );
}

#[test]
fn a_change_of_line_endings_only_is_told_but_does_not_fail() {
    let dir = project();
    let p = dir.path();
    riir(
        p,
        &["ported", "add", "legacy/b/util.c", "--to", "src/util.rs"],
    );
    std::fs::write(p.join("legacy/b/util.c"), "int b;\r\nint c;\r\n").unwrap();
    let (code, text) = riir(p, &["status", "--drift"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("only the line endings differ"), "{text}");
}

#[test]
fn list_remove_and_paths_given_from_a_subfolder() {
    let dir = project();
    let p = dir.path();
    // From another folder, with --dir: the file stores paths from the project, with `/`.
    let sub = p.join("src");
    let proj = p.to_str().unwrap();
    let (code, text) = riir(
        &sub,
        &[
            "ported",
            "--dir",
            proj,
            "add",
            "../legacy/a/util.c",
            "--to",
            "./util.rs",
        ],
    );
    assert_eq!(code, 0, "{text}");
    let file = std::fs::read_to_string(p.join("riir.ported.toml")).unwrap();
    assert!(
        file.contains("rust = \"src/util.rs\"") && file.contains("\"legacy/a/util.c\""),
        "{file}"
    );
    let (code, text) = riir(p, &["ported", "list"]);
    assert_eq!(code, 0);
    assert!(
        text.contains("src/util.rs") && text.contains("legacy/a/util.c"),
        "{text}"
    );

    assert_eq!(
        riir(p, &["ported", "add", "legacy", "--to", "src/util.rs"]).0,
        2
    );
    assert_eq!(
        riir(
            p,
            &["ported", "add", "/etc/hostname", "--to", "src/util.rs"]
        )
        .0,
        2
    );
    assert_eq!(riir(p, &["ported", "remove", "src/nope.rs"]).0, 2);
    assert_eq!(riir(p, &["ported", "remove", "src/util.rs"]).0, 0);
    assert_eq!(riir(p, &["status", "--drift"]).0, 2);
}

#[test]
fn the_file_does_not_depend_on_the_order_of_the_arguments() {
    let (one, two) = (project(), project());
    riir(
        one.path(),
        &[
            "ported",
            "add",
            "legacy/a/util.c",
            "legacy/b/util.c",
            "--to",
            "src/util.rs",
        ],
    );
    riir(
        two.path(),
        &[
            "ported",
            "add",
            "legacy/b/util.c",
            "legacy/a/util.c",
            "--to",
            "src/util.rs",
        ],
    );
    let read =
        |d: &tempdir::Dir| std::fs::read_to_string(d.path().join("riir.ported.toml")).unwrap();
    assert_eq!(read(&one), read(&two));
}

#[test]
fn plan_shows_a_ported_unit_as_done_without_calling_it_an_edit() {
    let dir = project();
    let p = dir.path();
    let row = |plan: &str, unit: &str| {
        plan.lines()
            .find(|l| l.starts_with("| [") && l.contains(unit))
            .map(|l| l.chars().take(7).collect::<String>())
            .unwrap_or_default()
    };
    let (code, text) = riir(p, &["plan", ".", "-o", "PLAN.md"]);
    assert_eq!(code, 0, "{text}");
    let plan = std::fs::read_to_string(p.join("PLAN.md")).unwrap();
    assert_eq!(row(&plan, "`legacy/a/util`"), "| [ ] |");

    let (code, text) = riir(
        p,
        &["ported", "add", "legacy/a/util.c", "--to", "src/util.rs"],
    );
    assert_eq!(code, 0, "{text}");
    let (code, text) = riir(p, &["plan", ".", "-o", "PLAN.md"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("1 ticked box(es), 0 edit(s)"), "{text}");
    let plan = std::fs::read_to_string(p.join("PLAN.md")).unwrap();
    assert_eq!(row(&plan, "`legacy/a/util`"), "| [x] |");
    assert_eq!(row(&plan, "`legacy/b/util`"), "| [ ] |", "the other file");

    // The original changed after it was ported: the unit needs a look, so it is not done.
    std::fs::write(p.join("legacy/a/util.c"), "int changed;\n").unwrap();
    let (code, text) = riir(p, &["plan", ".", "-o", "PLAN.md"]);
    assert_eq!(code, 0, "{text}");
    let plan = std::fs::read_to_string(p.join("PLAN.md")).unwrap();
    assert_eq!(row(&plan, "`legacy/a/util`"), "| [ ] |");
}

#[test]
fn a_box_ticked_by_the_user_survives_when_the_tool_unticks_its_own() {
    let dir = project();
    let p = dir.path();
    let tick = |unit: &str, to: &str| {
        let plan = std::fs::read_to_string(p.join("PLAN.md")).unwrap();
        let out: Vec<String> = plan
            .lines()
            .map(
                |l| match (l.starts_with("| [ ] |") && l.contains(unit), to) {
                    (true, to) => l.replacen("[ ]", to, 1),
                    _ => l.to_string(),
                },
            )
            .collect();
        std::fs::write(p.join("PLAN.md"), out.join("\n") + "\n").unwrap();
    };
    let row = |unit: &str| {
        let plan = std::fs::read_to_string(p.join("PLAN.md")).unwrap();
        plan.lines()
            .find(|l| l.starts_with("| [") && l.contains(unit))
            .map(|l| l.chars().take(7).collect::<String>())
            .unwrap_or_default()
    };
    let plan = || riir(p, &["plan", ".", "-o", "PLAN.md"]);
    assert_eq!(plan().0, 0);
    let (code, text) = riir(
        p,
        &["ported", "add", "legacy/a/util.c", "--to", "src/util.rs"],
    );
    assert_eq!(code, 0, "{text}");
    assert_eq!(plan().0, 0);
    assert_eq!(row("`legacy/a/util`"), "| [x] |");
    // The user ticks the other unit by hand, then the original of the first one changes.
    tick("`legacy/b/util`", "[x]");
    std::fs::write(p.join("legacy/a/util.c"), "int changed;\n").unwrap();
    let (code, text) = plan();
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        row("`legacy/a/util`"),
        "| [ ] |",
        "the tool's own tick goes"
    );
    assert_eq!(row("`legacy/b/util`"), "| [x] |", "the user's tick stays");
}
