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
    /// Why it cannot be sent as it was meant.
    pub(super) refused: Option<String>,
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

/// `@name = value`, for `{{name}}` from there on.
#[derive(Default)]
struct Variables(Vec<(Vec<u8>, Vec<u8>)>);

impl Variables {
    /// Whether the line is one that gives a variable its value.
    fn define(&mut self, line: &[u8]) -> bool {
        let Some((name, value)) = line.strip_prefix(b"@").and_then(|l| l.cut(b'=')) else {
            return false;
        };
        let name = name.trim_ascii().to_vec();
        let value = self.fill(value.trim_ascii(), &mut None);
        self.0.retain(|(n, _)| *n != name);
        self.0.push((name, value));
        true
    }

    /// The line without a `{{host}}` that nothing defines: the server is ours.
    fn host(&self, line: &[u8]) -> Vec<u8> {
        let after_method = line.cut(b' ').filter(|(word, _)| method(word).is_some());
        let (before, target) = after_method.map_or((&b""[..], line), |(m, rest)| (m, rest));
        let inner = target.trim_ascii().strip_prefix(b"{{");
        let end = inner.and_then(|t| t.windows(2).position(|w| w == b"}}"));
        match (inner, end) {
            (Some(inner), Some(end)) if self.value(&inner[..end]).is_none() => {
                [before, &b" "[..], &inner[end + 2..]].concat()
            }
            _ => line.to_vec(),
        }
    }

    fn value(&self, name: &[u8]) -> Option<&[u8]> {
        let name = name.trim_ascii();
        let found = self.0.iter().find(|(n, _)| n == name)?;
        Some(&found.1)
    }

    /// `unknown` is the first name that has no value, which stays as it is.
    fn fill(&self, text: &[u8], unknown: &mut Option<String>) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.windows(2).position(|w| w == b"{{") {
            let inner = &rest[at + 2..];
            let Some(end) = inner.windows(2).position(|w| w == b"}}") else {
                break;
            };
            out.extend(&rest[..at]);
            if let Some(value) = self.value(&inner[..end]) {
                out.extend(value);
            } else {
                out.extend(&rest[at..at + end + 4]);
                let name = String::from_utf8_lossy(inner[..end].trim_ascii());
                unknown.get_or_insert_with(|| name.into_owned());
            }
            rest = &inner[end + 2..];
        }
        out.extend(rest);
        out
    }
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

    fn read(lines: &[&[u8]], variables: &mut Variables) -> Option<Request> {
        let start = lines.iter().position(|l| {
            let l = l.trim_ascii();
            let comment = l.is_empty() || l.starts_with(b"#") || l.starts_with(b"//");
            !(comment || variables.define(l))
        })?;
        let mut lines = lines[start..].iter();
        let mut unknown = None;
        let first = lines.next()?;
        let script = first.trim_ascii().starts_with(b"< {%");
        let first = variables.host(first.trim_ascii());
        let (method, target) = first_line(&variables.fill(&first, &mut unknown));
        let mut request = Request {
            method,
            target,
            ..Request::default()
        };
        for line in lines.by_ref() {
            let line = &variables.fill(line.trim_ascii(), &mut unknown)[..];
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
        let body: Vec<_> = lines.copied().collect();
        // They name a file or a program of the editor, and sent as they are would be another request.
        let theirs = |l: &&[u8]| l.starts_with(b"> {%") || l.starts_with(b"< {%");
        let file = body.iter().find(|l| !l.trim_ascii().is_empty());
        let file = file.is_some_and(|l| l.starts_with(b"< ") || l.starts_with(b"<@ "));
        let editor = script || file || body.iter().any(theirs);
        // Only the variables that there are: a body may be a template.
        let body = variables.fill(&body.concat(), &mut None);
        let end = body
            .iter()
            .rposition(|b| !matches!(b, b'\r' | b'\n'))
            .map_or(0, |i| i + 1);
        request.body = body[..end].to_vec();
        request.refused = if editor {
            Some("files (`<`) and scripts (`{% %}`) of the editors are not read".to_string())
        } else {
            unknown.map(|name| format!("no variable `{name}` (`@{name} = value`)"))
        };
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
    // `http://localhost:3000/a`.
    let after = |t: &[u8], mark: &[u8]| t.windows(mark.len()).position(|w| w == mark);
    if target.starts_with(b"http://") || target.starts_with(b"https://") {
        let host = after(target, b"//").map_or(0, |i| i + 2);
        let path = target[host..].iter().position(|b| b"/?".contains(b));
        target = path.map_or(&b"/"[..], |i| &target[host + i..]);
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
    let mut variables = Variables::default();
    lines
        .split(|l| l.starts_with(b"###"))
        .filter_map(|block| Request::read(block, &mut variables))
        .collect()
}

/// The first line, with its number, that reads as another request and has no `###` before it: it
/// would go in the headers or the body of the one above.
pub(crate) fn unseparated(input: &[u8]) -> Option<(usize, String)> {
    let mut started = false;
    let mut in_body = false;
    let mut after_empty = false;
    // Its body has messages of its own, up to the line that closes it.
    let mut nested = false;
    let mut closing = None;
    for (i, line) in input.split(|b| *b == b'\n').enumerate() {
        if line.starts_with(b"###") {
            (started, in_body, nested) = (false, false, false);
            closing = None;
            continue;
        }
        let line = line.trim_ascii();
        if !started {
            started = !(line.is_empty() || line.starts_with(b"#") || line.starts_with(b"//"))
                && !(line.starts_with(b"@") && line.contains(&b'='));
            continue;
        }
        // In the middle of a text, it is a line of the text.
        if !in_body {
            let header = String::from_utf8_lossy(line).to_ascii_lowercase();
            nested |= header.starts_with("content-type")
                && (header.contains("multipart/") || header.contains("/http"));
            if let Some(at) = header.find("boundary=").filter(|_| nested) {
                let value = &String::from_utf8_lossy(line)[at + "boundary=".len()..];
                let name = value.split(';').next().unwrap_or_default();
                closing = Some(format!("--{}--", name.trim().trim_matches('"')));
            }
        } else if closing.as_ref().is_some_and(|c| c.as_bytes() == line) {
            nested = false;
        }
        if (!in_body || after_empty) && !(in_body && nested) && is_request(line) {
            return Some((i + 1, String::from_utf8_lossy(line).into_owned()));
        }
        after_empty = line.is_empty();
        in_body |= after_empty;
    }
    None
}

/// `GET /a`, `POST {{host}}/a HTTP/1.1`, and nothing else in the line.
fn is_request(line: &[u8]) -> bool {
    let mut words = line.split(|b| *b == b' ').filter(|w| !w.is_empty());
    let known = words
        .next()
        .is_some_and(|w| METHODS.iter().any(|m| m.as_bytes() == w));
    let target = words.next().unwrap_or_default();
    known
        && ["/", "http://", "https://", "{{"]
            .iter()
            .any(|start| target.starts_with(start.as_bytes()))
        && words.next().is_none_or(|v| v.starts_with(b"HTTP/"))
        && words.next().is_none()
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
        assert_eq!(parse(text.as_bytes()), []);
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
    fn a_request_without_its_separator_is_found() {
        for (text, line) in [
            ("GET /a\n\nGET /b\n", 3),
            ("# x\n@h = 1\nGET /a\nGET /b HTTP/1.1\r\n", 4),
            ("POST /a\n\n{}\n\nDELETE {{h}}/a\n", 5),
            ("GET /a\n###\nGET /b\n\n\nGET http://x/c\n", 6),
            // After the line that closes a body with parts.
            (
                "POST /a\nContent-Type: multipart/mixed; Boundary=\"Xy\"; a=b\n\n--Xy\n\nGET /b\n\n--Xy--\n\nGET /health\n",
                10,
            ),
        ] {
            assert_eq!(unseparated(text.as_bytes()).unwrap().0, line, "{text}");
        }
        for fine in [
            "GET /a\n\n###\nGET /b\n",
            "POST /a\n\nfirst\nGET /b\n",
            "POST /a\n\nGET / and see\n",
            "POST /a\n\nget /b\n",
            "POST /a\nContent-Type: multipart/mixed; boundary=x\n\n--x\n\nGET /b HTTP/1.1\n\n--x--\n",
        ] {
            assert_eq!(unseparated(fine.as_bytes()), None, "{fine}");
        }
    }

    #[test]
    fn variables_have_the_value_of_the_file() {
        let text = "@host = http://localhost:3000\n@token = s3\n@all = Bearer {{token}}\n\nPOST {{host}}/a/{{ token }}\nAuthorization: {{all}}\n\n{{token}} {{name}}\n";
        assert_eq!(parse(text.as_bytes())[0].refused, None);
        assert_eq!(
            message(text),
            "POST /a/s3 HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer s3\r\nContent-Length: 11\r\nConnection: close\r\n\r\ns3 {{name}}"
        );
        for refused in [
            "GET /{{id}}",
            "GET /\nA: {{$guid}}",
            "POST /\n\n< ./a.json",
            "GET /\n\n> {%\n x\n%}",
            "< {%\n x\n%}\nGET /",
        ] {
            assert!(parse(refused.as_bytes())[0].refused.is_some(), "{refused}");
        }
        for sent in ["GET {{host}}/a", "{{host}}", "POST /\n\n<a> {{b}}</a>"] {
            assert_eq!(parse(sent.as_bytes())[0].refused, None, "{sent}");
        }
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
