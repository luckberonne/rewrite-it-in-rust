//! How the gate unpacks the base: raw blobs, whatever the names and modes.
#![cfg(unix)]

use cargo_riir::guard::Snapshot;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e.com",
            "-c",
            "commit.gpgsign=false",
        ])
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
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn repo(name: &str, extra: &[&str]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-unpack-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &[&["init", "-q", "-b", "main"], extra].concat());
    dir
}

#[test]
fn odd_names_links_modes_and_a_subfolder_come_out_as_stored() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    let dir = repo("odd", &[]);
    let sub = dir.join("proj");
    std::fs::create_dir_all(sub.join("a b")).unwrap();
    std::fs::write(sub.join("riir.toml"), "[diff]\n").unwrap();
    std::fs::write(sub.join("a b/with space.rs"), "x\r\ny\r\n").unwrap();
    std::fs::write(sub.join("tab\there.txt"), "t").unwrap();
    std::fs::write(sub.join("new\nline.txt"), "n").unwrap();
    let raw = std::ffi::OsStr::from_bytes(b"bad-\xff-name.txt");
    // macOS refuses names that are not UTF-8.
    let raw_names = cfg!(target_os = "linux");
    if raw_names {
        std::fs::write(sub.join(raw), "bytes").unwrap();
    }
    std::fs::write(sub.join("run.sh"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(sub.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    std::os::unix::fs::symlink("riir.toml", sub.join("link")).unwrap();
    std::fs::write(dir.join("outside.txt"), "not in the project").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    let base = Snapshot::open(&sub, "HEAD").unwrap();
    let out = dir.join("unpacked");
    assert!(base.unpack(&out).unwrap());
    assert_eq!(
        std::fs::read(out.join("a b/with space.rs")).unwrap(),
        b"x\r\ny\r\n"
    );
    assert_eq!(std::fs::read(out.join("tab\there.txt")).unwrap(), b"t");
    assert_eq!(std::fs::read(out.join("new\nline.txt")).unwrap(), b"n");
    if raw_names {
        assert_eq!(std::fs::read(out.join(raw)).unwrap(), b"bytes");
    }
    assert!(!out.join("outside.txt").exists());
    let mode = std::fs::metadata(out.join("run.sh"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o111, 0o111);
    assert_eq!(
        std::fs::read_link(out.join("link")).unwrap(),
        Path::new("riir.toml")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_sha256_repository_unpacks_too() {
    let dir = repo("sha", &["--object-format=sha256"]);
    std::fs::create_dir_all(dir.join("p")).unwrap();
    std::fs::write(dir.join("p/riir.toml"), "[diff]\n").unwrap();
    std::fs::write(dir.join("p/a.rs"), "fn a() {}\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    let out = dir.join("unpacked");
    let base = Snapshot::open(&dir.join("p"), "HEAD").unwrap();
    assert!(base.unpack(&out).unwrap());
    assert_eq!(std::fs::read(out.join("a.rs")).unwrap(), b"fn a() {}\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_link_that_is_also_a_folder_is_refused_and_nothing_is_written_through_it() {
    let dir = repo("link", &[]);
    let hash = |text: &str| {
        let mut c = Command::new("git")
            .args(["hash-object", "-w", "--stdin"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut c.stdin.take().unwrap(), text.as_bytes()).unwrap();
        String::from_utf8(c.wait_with_output().unwrap().stdout)
            .unwrap()
            .trim()
            .to_string()
    };
    let mktree = |lines: String| {
        let mut c = Command::new("git")
            .args(["mktree"])
            .current_dir(&dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut c.stdin.take().unwrap(), lines.as_bytes()).unwrap();
        String::from_utf8(c.wait_with_output().unwrap().stdout)
            .unwrap()
            .trim()
            .to_string()
    };
    let outside = std::env::temp_dir().join(format!("riir-unpack-out-{}", std::process::id()));
    std::fs::create_dir_all(&outside).unwrap();
    let target = hash(outside.to_str().unwrap());
    let file = hash("planted");
    let inner = mktree(format!("100644 blob {file}\tx\n"));
    let root = mktree(format!(
        "100644 blob {file}\triir.toml\n120000 blob {target}\tl\n040000 tree {inner}\tl\n"
    ));
    let commit = git(&dir, &["commit-tree", &root, "-m", "base"]);
    git(&dir, &["update-ref", "refs/heads/main", &commit]);
    git(&dir, &["reset", "-q", "--hard", "main"]);
    let base = Snapshot::open(&dir, "HEAD").unwrap();
    let out = dir.join("unpacked");
    assert!(base.unpack(&out).is_err());
    assert!(!outside.join("x").exists(), "written through the link");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}
