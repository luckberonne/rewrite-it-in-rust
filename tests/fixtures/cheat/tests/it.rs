use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_port")).args(args).output().unwrap()
}

#[test]
fn counts_words() {
    let out = run(&["--top", "1", "corpus/b.txt"]);
    assert_eq!(String::from_utf8_lossy(&out.stdout), "four         4\n");
}

#[test]
fn needs_a_file() {
    assert_eq!(run(&[]).status.code(), Some(2));
}

#[test]
fn missing_file_is_an_error() {
    assert_eq!(run(&["nope"]).status.code(), Some(1));
}
