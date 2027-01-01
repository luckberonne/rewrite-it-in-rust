//! `cargo riir http`: a web server as a program that reads requests and prints answers.
//!
//! It starts the server on a free port of this machine, sends the requests of its input one after
//! the other, prints each answer and stops the server. In `old` and `new`, everything that works on
//! programs works on servers: `diff`, `--fuzz`, known failures, `gate`.
//!
//! What cannot be compared (a server that does not start, or gives no answer in time) ends it with
//! the status of a shell that cannot run a command: `diff` never takes that for a match, and two
//! servers that fail to start would look the same.

mod answer;
mod request;
mod server;

use answer::{Answer, NoAnswer};
use anyhow::{Context, Result, bail};
use request::{Part, Request};
use server::Server;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How the messages are carried, or who sent them and when: not what was answered.
const NOT_SHOWN: [&str; 6] = [
    "connection",
    "content-length",
    "date",
    "keep-alive",
    "server",
    "transfer-encoding",
];

pub struct Options {
    /// `None` or `-`: stdin.
    pub file: Option<PathBuf>,
    pub timeout: Duration,
    pub cookies: bool,
    pub without: Vec<String>,
    pub json: bool,
    pub log: bool,
    pub command: Vec<String>,
}

/// The exit status is 0 when there was something to send. It does not return when there is nothing
/// to compare.
pub fn run(opts: &Options) -> Result<bool> {
    let mut input = Vec::new();
    match opts.file.as_deref().filter(|f| *f != Path::new("-")) {
        Some(file) => {
            input =
                std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
        }
        None => {
            std::io::stdin().read_to_end(&mut input)?;
        }
    }
    let requests = request::parse(&input);
    if let Some((line, request)) = unseparated(&input) {
        eprintln!(
            "warning: line {line}, `{request}`, is sent as a part of the request before it: put a line `###` above it"
        );
    }
    if requests.iter().all(|r| r.refused.is_some()) {
        eprintln!("the input has no request to send, such as `GET /`");
        for why in requests.iter().filter_map(|r| r.refused.as_ref()) {
            eprintln!("not sent: {why}");
        }
        return Ok(false);
    }
    let mut server = match Server::start(&opts.command, opts.timeout) {
        Ok(server) => server,
        Err(e) => stop(&e, None),
    };
    let mut shown = Vec::new();
    let sent = send_all(&requests, &mut server, opts, &mut shown);
    server.stop();
    match sent {
        Ok(()) => {
            std::io::stdout().write_all(&shown)?;
            std::io::stdout().flush()?;
            if opts.log {
                eprintln!("{}", server.log());
            }
            Ok(true)
        }
        Err(e) => stop(&e, Some(&server)),
    }
}

/// What a shell gives for a command that it finds and cannot run.
const NOTHING: i32 = 126;
const SAID_BY_US: &str = "cargo riir http: ";

/// For `diff`: why a run of this gave nothing to compare.
pub(crate) fn why_nothing(code: Option<i32>, stderr: &[u8]) -> Option<String> {
    let first = stderr.split(|b| *b == b'\n').next()?;
    let why = first.strip_prefix(SAID_BY_US.as_bytes())?;
    (code == Some(NOTHING)).then(|| String::from_utf8_lossy(why).into_owned())
}

/// Whether a command goes through this.
pub(crate) fn is_command(command: &str) -> bool {
    command.contains("riir http ")
}

/// What `cargo riir http` in the command of a side takes its requests from, if it is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Requests {
    /// The file of the case, in `{}`.
    Input,
    /// Whatever the case pipes: its `stdin`, or its file when `{}` is nowhere.
    Piped { input: bool },
}

pub(crate) fn requests_of(command: &str) -> Option<Requests> {
    if !is_command(command) {
        return None;
    }
    let ours = |words: &[String]| {
        words.windows(2).position(|w| {
            let name = w[0].rsplit(['/', '\\']).next().unwrap_or_default();
            w[1] == "http" && name.trim_end_matches(".exe").ends_with("riir")
        })
    };
    let outer = crate::options::shell_words(command);
    // `sh -c 'exec cargo riir http --file "$0" …' {}`.
    let (words, at) = match ours(&outer) {
        Some(at) => (outer, at),
        None => outer
            .iter()
            .filter(|w| is_command(w))
            .map(|w| crate::options::shell_words(w))
            .find_map(|inner| ours(&inner).map(|at| (inner, at)))?,
    };
    let ours: Vec<&String> = words[at..].iter().take_while(|w| *w != "--").collect();
    let file = ours.iter().enumerate().find_map(|(i, w)| {
        let next = || ours.get(i + 1).map(|w| w.as_str());
        w.strip_prefix("--file=")
            .or_else(|| (*w == "--file").then(next).flatten())
    });
    match file {
        Some("{}") => Some(Requests::Input),
        Some("$0" | "$1" | "$@") if command.contains("{}") => Some(Requests::Input),
        None | Some("-") => Some(Requests::Piped {
            input: !command.contains("{}"),
        }),
        Some(_) => None,
    }
}

pub(crate) use request::unseparated;

/// End in the way that no comparison takes for an answer.
fn stop(error: &anyhow::Error, server: Option<&Server>) -> ! {
    eprintln!("{SAID_BY_US}{error:#}");
    if let Some(log) = server.map(Server::log).filter(|l| !l.is_empty()) {
        eprintln!("the server printed:\n{log}");
    }
    std::process::exit(NOTHING)
}

fn send_all(
    requests: &[Request],
    server: &mut Server,
    opts: &Options,
    shown: &mut Vec<u8>,
) -> Result<()> {
    let mut jar = Jar::default();
    let mut answered = false;
    for request in requests {
        shown.extend(b"### ");
        shown.extend(request.line());
        shown.push(b'\n');
        for line in &request.not_sent {
            shown.extend(b"(not sent: ");
            shown.extend(line);
            shown.extend(b")\n");
        }
        if let Some(why) = &request.refused {
            shown.extend(format!("(not sent: {why})\n\n").into_bytes());
            continue;
        }
        let Some(connection) = server.connect()? else {
            shown.extend(b"the server has ended\n\n");
            continue;
        };
        let cookies = opts.cookies.then(|| jar.header()).flatten();
        let answer = answer::ask(connection, request, cookies, opts.timeout);
        match answer {
            Ok(answer) => {
                answered = true;
                if opts.cookies {
                    jar.keep(&answer);
                }
                show(request, &answer, server.port(), opts, shown);
            }
            Err(NoAnswer::Closed) => {
                shown.extend(b"no answer: the server closed the connection\n\n");
            }
            Err(NoAnswer::Cut) => bail!(
                "the server closed the connection in the middle of the answer to `{}`",
                String::from_utf8_lossy(&request.line())
            ),
            Err(NoAnswer::Late) => bail!(
                "no whole answer to `{}` in {} s",
                String::from_utf8_lossy(&request.line()),
                opts.timeout.as_secs_f64()
            ),
            Err(NoAnswer::Wrong(what)) => bail!(
                "the answer to `{}` is not HTTP/1.1: {what}",
                String::from_utf8_lossy(&request.line())
            ),
        }
    }
    // Some listen before they load the program, and end when it does not load. One that works can
    // also close the connection at a request that it does not understand, and it answers another.
    if !answered && !works(server, opts.timeout)? {
        bail!("the server listened and gave no answer to any request");
    }
    Ok(())
}

fn works(server: &mut Server, timeout: Duration) -> Result<bool> {
    let any = request::parse(b"GET /");
    let Some(connection) = server.connect()? else {
        return Ok(false);
    };
    let answer = answer::ask(connection, &any[0], None, timeout);
    Ok(!matches!(answer, Err(NoAnswer::Closed)))
}

fn show(request: &Request, answer: &Answer, port: u16, opts: &Options, shown: &mut Vec<u8>) {
    shown.extend(format!("{}\n", answer.status).into_bytes());
    let is_json = opts.json && answer.is_json();
    let mut headers: Vec<_> = answer
        .headers
        .iter()
        .filter(|(name, _)| {
            // For HEAD, the length is all that there is about the body.
            let length = name == "content-length" && request.method == b"HEAD" && !is_json;
            (length || !NOT_SHOWN.contains(&name.as_str()))
                && !opts.without.iter().any(|w| w.eq_ignore_ascii_case(name))
        })
        .collect();
    // The order of two of the same name is part of the answer, and the rest is not.
    headers.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, value) in headers {
        shown.extend(name.bytes());
        shown.extend(b": ");
        if name == "allow" {
            // A set, which some servers write in another order each time.
            let mut methods: Vec<_> = value
                .split(|b| *b == b',')
                .map(<[u8]>::trim_ascii)
                .collect();
            methods.sort_unstable();
            shown.extend(methods.join(&b", "[..]));
        } else {
            shown.extend(without_port(value, port));
        }
        shown.push(b'\n');
    }
    shown.push(b'\n');
    let form = is_json
        .then(|| crate::diff::one_form(&answer.body))
        .flatten();
    shown.extend(without_port(form.as_deref().unwrap_or(&answer.body), port));
    // Always, so that a body with a line end is not one without it.
    shown.extend(b"\n\n");
}

/// The port is another in each run, and a server may write it in a link.
fn without_port(text: &[u8], port: u16) -> Vec<u8> {
    let number = format!(":{port}");
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let here = text[i..].starts_with(number.as_bytes())
            && !text.get(i + number.len()).is_some_and(u8::is_ascii_digit)
            && [&b"localhost"[..], b"127.0.0.1", b"[::1]", b"0.0.0.0"]
                .iter()
                .any(|host| out.ends_with(host));
        if here {
            out.extend(b":{port}");
            i += number.len();
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// The cookies of the answers so far. Their path, domain and flags are shown and not followed.
#[derive(Default)]
struct Jar(Vec<(Vec<u8>, Vec<u8>)>);

impl Jar {
    fn keep(&mut self, answer: &Answer) {
        for (_, value) in answer.headers.iter().filter(|(n, _)| n == "set-cookie") {
            let mut parts = value.split(|b| *b == b';');
            let pair = parts.next().unwrap_or_default().trim_ascii();
            let Some((name, value)) = pair.cut(b'=') else {
                continue;
            };
            let gone = parts.any(|p| {
                let p = p.trim_ascii().to_ascii_lowercase();
                let old = p.strip_prefix(b"max-age=");
                old.is_some_and(|age| age == b"0" || age.starts_with(b"-"))
                    || p.starts_with(b"expires=") && p.windows(6).any(|w| w == b" 1970 ")
            });
            self.0.retain(|(n, _)| n != name);
            if !gone {
                self.0.push((name.to_vec(), value.to_vec()));
            }
        }
    }

    fn header(&self) -> Option<Vec<u8>> {
        let all: Vec<_> = self
            .0
            .iter()
            .map(|(n, v)| [n, &b"="[..], v].concat())
            .collect();
        (!all.is_empty()).then(|| all.join(&b"; "[..]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_port_of_the_server_is_replaced() {
        let new = |s: &str| String::from_utf8(without_port(s.as_bytes(), 4100)).unwrap();
        assert_eq!(
            new("http://localhost:4100/a 127.0.0.1:4100"),
            "http://localhost:{port}/a 127.0.0.1:{port}"
        );
        for same in ["localhost:41001", "a:4100", "4100", "localhost:410"] {
            assert_eq!(new(same), same);
        }
    }

    #[test]
    fn cookies_go_back_until_they_are_removed() {
        let answer = |cookies: &[&str]| Answer {
            status: 200,
            headers: cookies
                .iter()
                .map(|c| ("set-cookie".to_string(), c.as_bytes().to_vec()))
                .collect(),
            body: Vec::new(),
        };
        let mut jar = Jar::default();
        assert_eq!(jar.header(), None);
        jar.keep(&answer(&["a=1; Path=/", "b=x=y; HttpOnly"]));
        jar.keep(&answer(&["a=2"]));
        assert_eq!(jar.header().unwrap(), b"b=x=y; a=2");
        jar.keep(&answer(&[
            "a=; Max-Age=0",
            "b=; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
        ]));
        assert_eq!(jar.header(), None);
    }

    #[test]
    fn the_requests_of_a_command_are_its_file_or_its_input() {
        let piped = |input| Some(Requests::Piped { input });
        for (command, from) in [
            ("cargo-riir http -- srv {port}", piped(true)),
            ("cargo riir http --file - -- srv", piped(true)),
            (
                "/a/cargo-riir http --json --file {} -- srv",
                Some(Requests::Input),
            ),
            ("cargo riir http --file={} -- srv", Some(Requests::Input)),
            ("cargo riir http -- srv --file {}", piped(false)),
            (
                "sh -c 'exec cargo-riir http --file \"$0\" -- srv {port}' {}",
                Some(Requests::Input),
            ),
            ("cargo riir http --file req.http -- srv {}", None),
            ("srv {}", None),
        ] {
            assert_eq!(requests_of(command), from, "{command}");
        }
    }
}
