//! `--jobs` with cases that use the same input file under two names.
#![cfg(unix)]

use std::process::Command;

/// `b` is another name of `a`, and one case writes it and puts it back while the others read.
#[test]
fn a_hard_link_is_the_file_it_links_to() {
    let dir = std::env::temp_dir().join(format!("riir-hard-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a"), "text\n").unwrap();
    std::fs::hard_link(dir.join("corpus/a"), dir.join("corpus/b")).unwrap();
    std::fs::write(
        dir.join("old.sh"),
        "if [ \"$KIND\" = write ]; then echo spoiled > \"$1\"; sleep 0.3; echo text > \"$1\"; echo text\n\
         else sleep 0.05; cat \"$1\"; fi\n",
    )
    .unwrap();
    let mut contract =
        String::from("[diff]\nold = \"sh old.sh {}\"\nnew = \"echo text\"\nruns = 1\n");
    for i in 0..12 {
        let file = if i % 2 == 0 { "a" } else { "b" };
        let kind = if i == 2 { "write" } else { "read" };
        contract.push_str(&format!(
            "[[diff.case]]\nname = \"{i}\"\ninput = \"corpus/{file}\"\nenv = {{ KIND = \"{kind}\" }}\n"
        ));
    }
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    for jobs in ["1", "5", "5", "5"] {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "diff", "--jobs", jobs])
            .current_dir(&dir)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "--jobs {jobs}: {text}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
