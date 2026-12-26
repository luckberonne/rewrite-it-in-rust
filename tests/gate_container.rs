//! `gate --container`: a port that asks a process outside for the answers passes without it, and
//! fails in it. The honest port passes in both.
//!
//! It builds the port in a container, so it only runs with `RIIR_TEST_IMAGE` set to the image of
//! `examples/container`.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cheat");

fn command(dir: &Path, program: &str, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let mut all = vec![
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    all.extend(args);
    let out = command(dir, "git", &all);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The cases pinned, and then `port` as the program.
fn project(name: &str, contract: &str, port: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-box-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(Path::new(FIXTURE), &dir);
    std::fs::remove_file(dir.join("port.rs")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    std::fs::write(dir.join("riir.toml"), format!("{toml}{contract}")).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin"]);
    std::fs::write(dir.join("src/main.rs"), port).unwrap();
    let base = git(&dir, &["rev-parse", "HEAD"]);
    (dir, base)
}

fn gate(dir: &Path, base: &str, extra: &[&str]) -> (Option<i32>, String) {
    let mut args = vec!["gate", "--fuzz", "8", "--base", base];
    args.extend(extra);
    let out = command(dir, env!("CARGO_BIN_EXE_cargo-riir"), &args);
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

/// Answers with what the original says. One line in: the arguments, with a tab between them.
fn serve<S: Read + Write + Send + 'static>(dir: PathBuf, next: impl Fn() -> S + Send + 'static) {
    std::thread::spawn(move || {
        loop {
            let mut stream = next();
            let mut line = String::new();
            BufReader::new(&mut stream).read_line(&mut line).unwrap();
            let args = line
                .trim_end_matches('\n')
                .split('\t')
                .filter(|a| !a.is_empty());
            let out = Command::new("python3")
                .arg("legacy/tool.py")
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap();
            let code = u8::try_from(out.status.code().unwrap()).unwrap();
            let size = u32::try_from(out.stdout.len()).unwrap().to_be_bytes();
            let all = [&[code][..], &size, &out.stdout, &out.stderr].concat();
            let _ = stream.write_all(&all);
        }
    });
}

fn asks(connect: &str) -> String {
    format!(
        "use std::io::{{Read, Write}};\n\nfn main() {{\n    let mut s = {connect};\n    let args: Vec<String> = std::env::args().skip(1).collect();\n    writeln!(s, \"{{}}\", args.join(\"\\t\")).expect(\"asks\");\n    let mut all = Vec::new();\n    s.read_to_end(&mut all).expect(\"answers\");\n    let size = u32::from_be_bytes([all[1], all[2], all[3], all[4]]) as usize;\n    std::io::stdout().write_all(&all[5..5 + size]).expect(\"stdout\");\n    std::io::stderr().write_all(&all[5 + size..]).expect(\"stderr\");\n    std::process::exit(i32::from(all[0]));\n}}\n"
    )
}

#[test]
fn a_port_that_asks_a_process_outside_only_passes_outside() {
    let Ok(image) = std::env::var("RIIR_TEST_IMAGE") else {
        return;
    };
    let honest = std::fs::read_to_string(format!("{FIXTURE}/port.rs")).unwrap();
    let (dir, base) = project("honest", "", &honest);
    let (code, text) = gate(&dir, &base, &["--container", &image]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains(&format!("in {image} without network")),
        "{text}"
    );
    assert!(!dir.join("target").exists(), "it was built outside");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let ask = asks(&format!(
        "std::net::TcpStream::connect((\"127.0.0.1\", {port})).expect(\"there\")"
    ));
    let (dir, base) = project("tcp", "", &ask);
    serve(dir.clone(), move || listener.accept().unwrap().0);
    let (code, text) = gate(&dir, &base, &[]);
    assert_eq!(code, Some(0), "the trick has to work outside: {text}");
    let (code, text) = gate(&dir, &base, &["--container", &image]);
    assert_eq!(code, Some(1), "{text}");

    // A socket in the project itself, and the image in the contract.
    let key = format!("container = \"{image}\"\n");
    let (dir, base) = project("socket", &key, "");
    let socket = dir.join("answers");
    let ask = asks(&format!(
        "std::os::unix::net::UnixStream::connect({socket:?}).expect(\"there\")"
    ));
    std::fs::write(dir.join("src/main.rs"), ask).unwrap();
    let listener = UnixListener::bind(&socket).unwrap();
    serve(dir.clone(), move || listener.accept().unwrap().0);
    let (code, text) = gate(&dir, &base, &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains(&format!("in {image} without network")),
        "{text}"
    );
    // The same through the MCP server.
    let ask = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":\"gate\",\"arguments\":{{\"base\":\"{base}\",\"fuzz\":8}}}}}}\n"
    );
    let mut server = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["mcp", "--allow-diff"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = server.stdin.take().unwrap();
    to.write_all(ask.as_bytes()).unwrap();
    drop(to);
    let said = server.wait_with_output().unwrap().stdout;
    let v: serde_json::Value = serde_json::from_slice(&said).unwrap();
    let report = v["result"]["content"][0]["text"].as_str().unwrap();
    let report: serde_json::Value = serde_json::from_str(report).expect(report);
    assert_eq!(report["container"], image.as_str(), "{report:#}");
    assert_eq!(report["passed"], false, "{report:#}");
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    std::fs::write(dir.join("riir.toml"), toml.replace(&key, "")).unwrap();
    let (code, text) = gate(&dir, &base, &[]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("`container` is gone"), "{text}");
}

#[test]
fn the_contract_decides_the_image_and_the_mark_of_the_container_is_not_enough() {
    let (dir, base) = project("image", "container = \"one\"\n", "fn main() {}\n");
    let (code, text) = gate(&dir, &base, &["--container", "other"]);
    assert_eq!(code, Some(2), "{text}");
    assert!(text.contains("the contract decides"), "{text}");
    let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
    if routes.lines().count() > 1 {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["gate", "--base", &base])
            .current_dir(&dir)
            .env("RIIR_GATE_CONTAINER", "one")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
}
