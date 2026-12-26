//! The requests of a case, written as in the `.http` files of the editors: a line with the method
//! and the path, headers, an empty line and the body; `###` before the next one.
//!
//! Any bytes give requests that every server can read, or none. `--fuzz` changes these files, and
//! what a server says to a broken message is its library's and not the program's.

/// Cut in two at the first of something.
pub(super) trait Part {
    fn cut(&self, at: u8) -> Option<(&[u8], &[u8])>;
}

impl Part for [u8] {
    fn cut(&self, at: u8) -> Option<(&[u8], &[u8])> {
        let i = self.iter().position(|b| *b == at)?;
        Some((&self[..i], &self[i + 1..]))
    }
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Request {
    pub(super) method: Vec<u8>,
    pub(super) target: Vec<u8>,
    pub(super) headers: Vec<(Vec<u8>, Vec<u8>)>,
    pub(super) body: Vec<u8>,
    /// Lines among the headers that are none, or that say how the message is sent.
    pub(super) not_sent: Vec<Vec<u8>>,
}

/// What we write ourselves, or what would change how the connection works.
const OURS: [&str; 7] = [
    "connection",
    "content-length",
    "expect",
    "keep-alive",
    "te",
    "transfer-encoding",
    "upgrade",
];

/// What servers know. Another word is taken for a part of the path: some libraries refuse the message
/// and others look for the page, and neither is the program's doing.
const METHODS: [&str; 19] = [
    "GET",
    "HEAD",
    "POST",
    "PUT",
    "PATCH",
    "DELETE",
    "OPTIONS",
    "TRACE",
    "QUERY",
    "PROPFIND",
    "PROPPATCH",
    "MKCOL",
    "COPY",
    "MOVE",
    "LOCK",
    "UNLOCK",
    "REPORT",
    "SEARCH",
    "PURGE",
];

fn method(word: &[u8]) -> Option<Vec<u8>> {
    let known = METHODS
        .iter()
        .find(|m| m.as_bytes().eq_ignore_ascii_case(word));
    known.map(|m| m.as_bytes().to_vec())
}

fn is_token(name: &[u8]) -> bool {
    !name.is_empty()
        && name
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(b))
}

impl Request {
    pub(super) fn line(&self) -> Vec<u8> {
        [&self.method[..], b" ", &self.target].concat()
    }

    fn has(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case(name.as_bytes()))
    }

    /// The bytes of the message.
    pub(super) fn message(&self, cookies: Option<Vec<u8>>) -> Vec<u8> {
        let mut out = [&self.line()[..], b" HTTP/1.1\r\n"].concat();
        // Without the port, which is another in each run.
        if !self.has("host") {
            out.extend(b"Host: localhost\r\n");
        }
        for (name, value) in &self.headers {
            out.extend([name, &b": "[..], value, b"\r\n"].concat());
        }
        if let Some(cookies) = cookies.filter(|_| !self.has("cookie")) {
            out.extend([&b"Cookie: "[..], &cookies, b"\r\n"].concat());
        }
        if !self.body.is_empty() || matches!(&self.method[..], b"POST" | b"PUT" | b"PATCH") {
            out.extend(format!("Content-Length: {}\r\n", self.body.len()).into_bytes());
        }
        out.extend(b"Connection: close\r\n\r\n");
        out.extend(&self.body);
        out
    }

    fn read(lines: &[&[u8]]) -> Option<Request> {
        let mut lines = lines.iter().enumerate().skip_while(|(_, l)| {
            let l = l.trim_ascii();
            l.is_empty() || l.starts_with(b"#") || l.starts_with(b"//")
        });
        let (_, first) = lines.next()?;
        let (method, target) = first_line(first);
        let mut request = Request {
            method,
            target,
            ..Request::default()
        };
        for (_, line) in lines.by_ref() {
            let line = line.trim_ascii();
            if line.is_empty() {
                break;
            }
            let header = line
                .cut(b':')
                .map(|(n, v)| (n.trim_ascii(), v.trim_ascii()));
            match header {
                Some((name, value))
                    if is_token(name)
                        && !OURS.iter().any(|o| name.eq_ignore_ascii_case(o.as_bytes()))
                        // A second host is an error of the message.
                        && !(name.eq_ignore_ascii_case(b"host") && request.has("host"))
                        && value.iter().all(|b| *b == b'\t' || (0x20..0x7f).contains(b)) =>
                {
                    request.headers.push((name.to_vec(), value.to_vec()));
                }
                _ => request.not_sent.push(line.to_vec()),
            }
        }
        let body: Vec<_> = lines.map(|(_, l)| *l).collect();
        let body = body.concat();
        let end = body
            .iter()
            .rposition(|b| !matches!(b, b'\r' | b'\n'))
            .map_or(0, |i| i + 1);
        request.body = body[..end].to_vec();
        Some(request)
    }
}

/// The method and what is asked for. Only a path: the server is ours, whatever the file says.
fn first_line(line: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let line = line.trim_ascii();
    let (word, rest) = line.cut(b' ').unwrap_or((line, b""));
    let (method, target) = match method(word) {
        Some(method) => (method, rest.trim_ascii()),
        None => (b"GET".to_vec(), line),
    };
    let mut target = target;
    for version in [&b" HTTP/1.1"[..], b" HTTP/1.0", b" HTTP/2"] {
        target = target.strip_suffix(version).unwrap_or(target);
    }
    // `http://localhost:3000/a` and `{{host}}/a`.
    let after = |t: &[u8], mark: &[u8]| t.windows(mark.len()).position(|w| w == mark);
    if target.starts_with(b"http://") || target.starts_with(b"https://") {
        let host = after(target, b"//").map_or(0, |i| i + 2);
        let path = target[host..].iter().position(|b| b"/?".contains(b));
        target = path.map_or(&b"/"[..], |i| &target[host + i..]);
    } else if target.starts_with(b"{{") {
        target = after(target, b"}}").map_or(target, |i| &target[i + 2..]);
    }
    let mut path = Vec::new();
    if !target.starts_with(b"/") && target != b"*" {
        path.push(b'/');
    }
    for b in target.trim_ascii() {
        if b.is_ascii_graphic() && *b != b'#' {
            path.push(*b);
        } else {
            path.extend(format!("%{b:02X}").into_bytes());
        }
    }
    (method, path)
}

pub(super) fn parse(input: &[u8]) -> Vec<Request> {
    let lines: Vec<&[u8]> = input.split_inclusive(|b| *b == b'\n').collect();
    lines
        .split(|l| l.starts_with(b"###"))
        .filter_map(Request::read)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(text: &str) -> String {
        let all = parse(text.as_bytes());
        assert_eq!(all.len(), 1, "{text}");
        String::from_utf8(all[0].message(None)).unwrap()
    }

    #[test]
    fn reads_the_files_of_the_editors() {
        let text = "# The list\n@host = x\n";
        assert_eq!(parse(text.as_bytes()).len(), 1);
        let text = "### Create\r\nPOST http://localhost:3000/a?b=c HTTP/1.1\r\nContent-Type: text/plain\r\nContent-Length: 90\r\n\r\none\r\n\r\ntwo\r\n\r\n### List\n\n# all\n{{host}}/a b/ñ\nHost: a.test\n###\n";
        let all = parse(text.as_bytes());
        assert_eq!(all.len(), 2);
        assert_eq!(
            String::from_utf8(all[0].message(None)).unwrap(),
            "POST /a?b=c HTTP/1.1\r\nHost: localhost\r\nContent-Type: text/plain\r\nContent-Length: 10\r\nConnection: close\r\n\r\none\r\n\r\ntwo"
        );
        assert_eq!(all[0].not_sent, [b"Content-Length: 90"]);
        assert_eq!(
            String::from_utf8(all[1].message(Some(b"s=1".to_vec()))).unwrap(),
            "GET /a%20b/%C3%B1 HTTP/1.1\r\nHost: a.test\r\nCookie: s=1\r\nConnection: close\r\n\r\n"
        );
    }

    #[test]
    fn a_first_line_always_gives_a_path() {
        for (line, first) in [
            ("GET", "GET / "),
            ("/x", "GET /x "),
            ("DELETE x#y", "DELETE /x%23y "),
            ("GET http://a.test", "GET / "),
            ("GET https://a.test?q=1", "GET /?q=1 "),
            ("OPTIONS *", "OPTIONS * "),
            ("post /a", "POST /a "),
            ("a b", "GET /a%20b "),
            ("GET /\u{7f}\u{0}a HTTP/1.1", "GET /%7F%00a "),
        ] {
            assert!(
                message(line).starts_with(first),
                "{line}: {}",
                message(line)
            );
        }
    }

    #[test]
    fn whatever_the_input_the_message_is_well_formed() {
        let seed =
            b"POST /a?b=1 HTTP/1.1\nHost: x\nX-A: 1\n\n{\"a\": 1}\n\n### b\nGET /\nCookie: a=b\n"
                .to_vec();
        for mutant in crate::fuzz::generate(&[seed], 3000, 7) {
            for request in parse(&mutant.data) {
                let message = request.message(None);
                let end = message.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
                let head = String::from_utf8(message[..end].to_vec()).unwrap();
                let mut lines = head.split("\r\n");
                assert_eq!(lines.next().unwrap().split(' ').count(), 3, "{head:?}");
                assert_eq!(head.to_lowercase().matches("\r\nhost: ").count(), 1);
                for line in lines {
                    assert!(is_token(line.split(':').next().unwrap().as_bytes()));
                    assert!(!line.contains(['\r', '\n', '\0']));
                }
                assert_eq!(&message[end + 4..], &request.body[..]);
            }
        }
    }
}
