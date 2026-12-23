//! `--profile FILE`: the time per module, and the most a port could gain.

use std::path::PathBuf;
use std::process::Command;

struct Project(PathBuf);

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-prof-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let p = Self(dir);
        p.write("src/a.py", "def a():\n    return 1\n");
        p.write("src/b.py", "import a\n");
        p
    }

    fn write(&self, name: &str, body: &str) {
        std::fs::write(self.0.join(name), body).unwrap();
    }

    fn run(&self, command: &str, extra: &[&str]) -> (bool, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", command])
            .arg(self.0.join("src"))
            .args(extra)
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn arg(&self, name: &str) -> String {
        self.0.join(name).display().to_string()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn csv_gives_each_module_a_ceiling_and_shows_what_is_left_over() {
    let p = Project::new("csv");
    p.write(
        "p.csv",
        "file,function,seconds\nsrc/a.py,a,6\nsrc/b.py,main,2\n/usr/lib/python3/json.py,loads,2\n",
    );
    let (ok, plan, err) = p.run("plan", &["--profile", &p.arg("p.csv")]);
    assert!(ok, "{err}");
    assert!(plan.contains("## Where the time goes"), "{plan}");
    let a = plan.lines().find(|l| l.starts_with("| `a` ")).unwrap();
    assert!(
        a.contains("6.00 s") && a.contains("60.0%") && a.contains("2.50×"),
        "{a}"
    );
    assert!(
        plan.contains("Not on a module: 20.0% (2.00 s)")
            && plan.contains("`/usr/lib/python3/json.py`"),
        "{plan}"
    );
    assert!(
        plan.contains("80.0% of the time, a ceiling of 5.00×"),
        "{plan}"
    );
}

#[test]
fn collapsed_stacks_count_samples_and_say_when_frames_have_no_file() {
    let p = Project::new("stacks");
    p.write(
        "p.txt",
        "<module> (b.py:1);run (src/a.py:2) 30\n<module> (b.py:1) 10\nmain;malloc 60\n",
    );
    let (ok, plan, err) = p.run("plan", &["--profile", &p.arg("p.txt")]);
    assert!(ok, "{err}");
    let a = plan.lines().find(|l| l.starts_with("| `a` ")).unwrap();
    assert!(a.contains("30 samples") && a.contains("30.0%"), "{a}");
    assert!(
        plan.contains("Not on a module: 60.0% (60 samples)"),
        "{plan}"
    );
    assert!(plan.contains("names no source file"), "{plan}");
}

#[test]
fn a_profile_that_cannot_be_read_is_an_error_and_a_bad_line_is_counted() {
    let p = Project::new("bad");
    p.write("junk.txt", "hello world\n");
    let (ok, _, err) = p.run("plan", &["--profile", &p.arg("junk.txt")]);
    assert!(!ok);
    assert!(
        err.contains("no line of the profile could be read"),
        "{err}"
    );
    let (ok, _, err) = p.run("plan", &["--profile", &p.arg("missing.csv")]);
    assert!(!ok && err.contains("cannot read the profile"), "{err}");
    p.write("p.csv", "src/a.py,a,1\nbroken row\n");
    let (_, plan, _) = p.run("plan", &["--profile", &p.arg("p.csv")]);
    assert!(
        plan.contains("1 line(s) of the profile could not be read"),
        "{plan}"
    );
}

#[test]
fn scan_mentions_the_profile_in_the_verdict_and_in_json() {
    let p = Project::new("scan");
    p.write("p.csv", "src/a.py,a,3\nsrc/b.py,m,1\n");
    let (ok, text, err) = p.run("scan", &["--profile", &p.arg("p.csv")]);
    assert!(ok, "{err}");
    assert!(
        text.contains("A profile (p.csv) puts 100% of the time in 2 module(s)"),
        "{text}"
    );
    assert!(text.contains("no limit"), "{text}");
    let (_, json, _) = p.run("scan", &["--json", "--profile", &p.arg("p.csv")]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["profile"]["total"], 4.0);
    let (_, json, _) = p.run("scan", &["--json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(v.get("profile").is_none());
}

#[test]
fn the_section_goes_through_the_merge_and_keeps_notes() {
    let p = Project::new("merge");
    p.write("p.csv", "src/a.py,a,6\nsrc/b.py,m,2\n");
    let out = p.arg("PLAN.md");
    let run = || {
        let (ok, _, err) = p.run("plan", &["-o", &out, "--profile", &p.arg("p.csv")]);
        assert!(ok, "{err}");
    };
    run();
    let text = std::fs::read_to_string(p.0.join("PLAN.md")).unwrap();
    let edited = text.replacen("2.00 s | 25.0%", "2.00 s | 25.0% (my numbers differ)", 1);
    assert_ne!(text, edited);
    std::fs::write(p.0.join("PLAN.md"), edited).unwrap();
    p.write("p.csv", "src/a.py,a,8\nsrc/b.py,m,2\n");
    run();
    let text = std::fs::read_to_string(p.0.join("PLAN.md")).unwrap();
    assert!(text.contains("my numbers differ"), "{text}");
    assert_eq!(text.matches("## Where the time goes").count(), 1, "{text}");
    assert!(text.contains("8.00 s"), "{text}");
}
