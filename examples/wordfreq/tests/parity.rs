//! The parity corpus as a test, so `cargo test` and `cargo mutants` see it.
//! Same check as `cargo riir diff` with ./riir.toml: Python original vs this port.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output};

fn python(args: &[impl AsRef<OsStr>]) -> Output {
    Command::new("python3")
        .arg("legacy/wordfreq.py")
        .args(args)
        .output()
        .expect("python3 is needed to run the original program")
}

fn port(args: &[impl AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wordfreq"))
        .args(args)
        .output()
        .unwrap()
}

fn same(name: &str, args: &[impl AsRef<OsStr>]) -> Option<String> {
    let (old, new) = (python(args), port(args));
    if old.status.code() != new.status.code() {
        return Some(format!(
            "{name}: exit status {:?} vs {:?}",
            old.status.code(),
            new.status.code()
        ));
    }
    (old.stdout != new.stdout).then(|| {
        format!(
            "{name}: stdout differs\n--- old\n{}--- new\n{}",
            String::from_utf8_lossy(&old.stdout),
            String::from_utf8_lossy(&new.stdout)
        )
    })
}

#[test]
fn port_matches_the_original() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    std::env::set_current_dir(dir).unwrap();
    let mut inputs: Vec<_> = std::fs::read_dir("tests/parity")
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    inputs.sort();
    assert!(inputs.len() >= 30, "the corpus is missing");

    let mut failures: Vec<String> = inputs
        .iter()
        .filter_map(|p| {
            let p = p.to_str().unwrap();
            same(p, &[p])
        })
        .collect();
    failures.extend(same("no arguments", &[] as &[&str]));
    failures.extend(same("missing file", &["does-not-exist.txt"]));
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        inputs.len() + 2,
        failures.join("\n")
    );
}

#[cfg(unix)]
#[test]
fn a_file_name_that_is_not_utf8() {
    use std::os::unix::ffi::OsStrExt;
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR")).unwrap();
    let name = OsStr::from_bytes(b"missing-\xff");
    assert_eq!(same("not UTF-8", &[name]), None);
}
