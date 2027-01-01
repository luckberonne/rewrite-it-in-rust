//! End to end: `cargo riir http` on both sides of a comparison of two web servers.
#![cfg(unix)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const SERVER: &str = r#"
import json, os, socketserver, subprocess, sys, time
from http.server import BaseHTTPRequestHandler, HTTPServer

items = []

class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        print("asked", self.path, flush=True)

    def answer(self, status, body, *headers):
        body = body.encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        for name, value in headers:
            self.send_header(name, value)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def do_GET(self):
        if self.path == "/items":
            self.answer(200, json.dumps(items), ("Content-Type", "application/json"))
        elif self.path == "/me":
            self.answer(200, str(self.headers.get("Cookie")))
        elif self.path == "/end":
            os._exit(3)
        elif self.path == "/cut":
            self.wfile.write(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhalf")
            self.wfile.flush()
            os._exit(3)
        elif self.path == "/slow":
            time.sleep(60)
        else:
            self.answer(404, "no " + self.path)

    do_HEAD = do_GET

    def do_POST(self):
        items.append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        here = "http://127.0.0.1:%d/items" % self.server.server_port
        self.answer(201, "", ("Location", here), ("Set-Cookie", "n=%d; Path=/" % len(items)))

class Server(HTTPServer):
    def server_bind(self):
        # Without asking for the name of the machine, which takes many seconds on some.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address

if "--child" in sys.argv:
    print("child", subprocess.Popen(["sleep", "300"]).pid, flush=True)
Server(("127.0.0.1", int(sys.argv[1])), Handler).serve_forever()
"#;

const REQUESTS: &str = "POST /items\n\n{\"b\": 1.50, \"a\": [true]}\n\n### then\nGET /items\nnot a header\n\n###\nHEAD /nothing\n\n###\nGET /me\n";

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-http-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("requests")).unwrap();
    std::fs::write(dir.join("server.py"), SERVER).unwrap();
    std::fs::write(dir.join("requests/a.http"), REQUESTS).unwrap();
    dir
}

struct Ran {
    code: Option<i32>,
    out: String,
    err: String,
}

fn riir(dir: &Path, args: &[&str], input: &str) -> Ran {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    Ran {
        code: out.status.code(),
        out: String::from_utf8_lossy(&out.stdout).into_owned(),
        err: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// `http` with some options, on the server of the project.
fn http(dir: &Path, options: &[&str], input: &str) -> Ran {
    let command = ["--", "python3", "server.py", "{port}"];
    riir(dir, &[&["http"], options, &command[..]].concat(), input)
}

#[test]
fn prints_the_answers_without_what_changes_in_each_run() {
    let dir = project("prints");
    let ran = http(&dir, &["--json", "--cookies"], REQUESTS);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert_eq!(
        ran.out,
        "### POST /items\n201\nlocation: http://127.0.0.1:{port}/items\nset-cookie: n=1; Path=/\n\n\n\n\
         ### GET /items\n(not sent: not a header)\n200\ncontent-type: application/json\n\n[\n  {\n    \"a\": [\n      true\n    ],\n    \"b\": 1.5\n  }\n]\n\n\
         ### HEAD /nothing\n404\ncontent-length: 11\n\n\n\n\
         ### GET /me\n200\n\nn=1\n\n"
    );
    let plain = http(
        &dir,
        &["--file", "requests/a.http", "--without", "Location"],
        "",
    );
    assert!(
        plain.out.contains("[{\"b\": 1.5, \"a\": [true]}]"),
        "{}{}",
        plain.out,
        plain.err
    );
    assert!(plain.out.contains("\nNone\n") && !plain.out.contains("location"));
}

#[test]
fn a_server_that_cannot_be_compared_is_never_an_answer() {
    let dir = project("fails");
    let slow = http(&dir, &["--timeout", "1"], "GET /slow\n");
    assert_eq!((slow.code, &slow.out[..]), (Some(126), ""));
    assert!(
        slow.err.contains("no whole answer to `GET /slow` in 1 s"),
        "{}",
        slow.err
    );
    let deaf = riir(
        &dir,
        &["http", "--timeout", "0.5", "--", "sleep", "60"],
        "GET /\n",
    );
    assert_eq!(deaf.code, Some(126));
    assert!(deaf.err.contains("nothing listens on port"), "{}", deaf.err);
    let ended = riir(&dir, &["http", "--", "python3", "nothing.py"], "GET /\n");
    assert_eq!(ended.code, Some(126));
    assert!(ended.err.contains("ended before it listened") && ended.err.contains("nothing.py"));

    let silent = http(&dir, &[], "GET /end\n###\nGET /items\n");
    assert_eq!((silent.code, &silent.out[..]), (Some(126), ""));
    assert!(
        silent.err.contains("gave no answer to any request"),
        "{}",
        silent.err
    );
    // It works, and does not take what it was sent.
    let refused = http(&dir, &[], "POST /items\n\n{\n");
    assert_eq!(refused.code, Some(0), "{}", refused.err);
    assert!(refused.out.contains("no answer"));
    let cut = http(&dir, &[], "GET /me\n###\nGET /cut\n");
    assert_eq!((cut.code, &cut.out[..]), (Some(126), ""));
    assert!(
        cut.err
            .contains("in the middle of the answer to `GET /cut`")
    );
    let unknown = http(&dir, &[], "GET /{{id}}\n");
    assert_eq!((unknown.code, &unknown.out[..]), (Some(1), ""));
    assert!(unknown.err.contains("no variable `id`"), "{}", unknown.err);

    // The same on both sides: no match.
    let both = "[diff]\nold = 'cargo-riir http -- python3 nothing.py'\nnew = 'cargo-riir http -- python3 nothing.py'\ninputs = ['requests']\n"
        .replace("cargo-riir", env!("CARGO_BIN_EXE_cargo-riir"));
    std::fs::write(dir.join("riir.toml"), both).unwrap();
    let diff = riir(&dir, &["diff", "--runs", "1"], "");
    assert_eq!(diff.code, Some(1), "{}", diff.out);
    assert!(
        diff.out
            .contains("gave nothing to compare: the server ended"),
        "{}",
        diff.out
    );
}

#[test]
fn a_server_that_ends_is_told_and_leaves_nothing_behind() {
    let dir = project("ends");
    let ran = http(&dir, &[], "GET /me\n###\nGET /end\n###\nGET /items\n");
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert_eq!(
        ran.out,
        "### GET /me\n200\n\nNone\n\n### GET /end\nno answer: the server closed the connection\n\n### GET /items\nthe server has ended\n\n"
    );
    let command = [
        "http",
        "--log",
        "--",
        "python3",
        "server.py",
        "{port}",
        "--child",
    ];
    let ran = riir(&dir, &command, "GET /me\n");
    let child = ran.err.lines().find_map(|l| l.strip_prefix("child "));
    let alive = Command::new("sh")
        .args(["-c", "ps -o stat= -p \"$0\" | grep -qv Z", child.unwrap()])
        .status()
        .unwrap();
    assert!(!alive.success(), "{}", ran.err);
    assert!(ran.err.contains("asked /me"), "{}", ran.err);
}

#[test]
fn servers_run_at_the_same_time_and_each_answers_for_itself() {
    let dir = project("diff");
    // It keeps the port of another busy: if two shared one, some case would match.
    let other = SERVER.replace("\"no \"", "\"No \"");
    std::fs::write(dir.join("port.py"), other).unwrap();
    std::fs::write(dir.join("requests/b.http"), "GET /b\n").unwrap();
    let write = |new: &str| {
        let text = format!(
            "[diff]\nold = 'BIN http --json -- python3 server.py {{port}}'\nnew = 'BIN http --json -- python3 {new} {{port}}'\ninputs = ['requests']\n"
        );
        let text = text.replace("BIN", env!("CARGO_BIN_EXE_cargo-riir"));
        std::fs::write(dir.join("riir.toml"), text).unwrap();
    };
    let args = [
        "diff", "--runs", "1", "--fuzz", "20", "--seed", "4", "--json",
    ];
    write("server.py");
    let same = riir(&dir, &args, "");
    assert_eq!(same.code, Some(0), "{}{}", same.out, same.err);
    write("port.py");
    let differs = riir(&dir, &args, "");
    assert_eq!(differs.code, Some(1), "{}{}", differs.out, differs.err);
    let report: serde_json::Value = serde_json::from_str(&differs.out).unwrap();
    let cases = report["cases"].as_array().unwrap();
    let b = cases
        .iter()
        .find(|c| c.to_string().contains("requests/b.http"))
        .unwrap();
    assert!(b.to_string().contains("No /b"), "{b}");
}

#[test]
fn a_request_without_its_separator_stops_the_comparison() {
    let dir = project("separator");
    std::fs::write(dir.join("requests/b.http"), "GET /items\n\nGET /me\n").unwrap();
    let both = "[diff]\nold = 'cargo-riir http -- python3 server.py {port}'\nnew = 'cargo-riir http -- python3 server.py {port}'\ninputs = ['requests']\n"
        .replace("cargo-riir", env!("CARGO_BIN_EXE_cargo-riir"));
    std::fs::write(dir.join("riir.toml"), both).unwrap();
    let diff = riir(&dir, &["diff", "--runs", "1"], "");
    assert_eq!(diff.code, Some(2), "{}", diff.out);
    assert!(
        diff.err.contains("b.http:3: `GET /me` would be sent"),
        "{}",
        diff.err
    );
    let ran = http(&dir, &["--file", "requests/b.http"], "");
    assert!(ran.err.contains("warning: line 3"), "{}", ran.err);
}
