//! Sending a request and reading its answer. Only what HTTP/1.1 needs when each connection has one
//! request.

use super::request::{Part, Request};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// More than this is no answer to compare.
const MAX_BODY: u64 = 16 << 20;
const MAX_LINE: u64 = 64 << 10;

#[derive(Debug, PartialEq)]
pub(super) struct Answer {
    pub(super) status: u16,
    /// Names in lower case, in the order they came.
    pub(super) headers: Vec<(String, Vec<u8>)>,
    pub(super) body: Vec<u8>,
}

impl Answer {
    /// `application/json`, and types such as `application/problem+json`.
    pub(super) fn is_json(&self) -> bool {
        self.headers.iter().any(|(name, value)| {
            let kind = value.split(|b| *b == b';').next().unwrap_or_default();
            let kind = kind.trim_ascii().to_ascii_lowercase();
            name == "content-type" && (kind.ends_with(b"/json") || kind.ends_with(b"+json"))
        })
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum NoAnswer {
    /// Closed before the first byte.
    Closed,
    /// Closed before the end. How much of it arrived is a matter of time.
    Cut,
    Late,
    Wrong(String),
}

impl From<std::io::Error> for NoAnswer {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            ErrorKind::WouldBlock | ErrorKind::TimedOut => NoAnswer::Late,
            _ => NoAnswer::Cut,
        }
    }
}

/// Reads until a moment, whatever comes in the meantime.
struct Until {
    stream: TcpStream,
    end: Instant,
}

impl Read for Until {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buf)
    }
}

pub(super) fn ask(
    mut stream: TcpStream,
    request: &Request,
    cookies: Option<Vec<u8>>,
    timeout: Duration,
) -> Result<Answer, NoAnswer> {
    let end = Instant::now() + timeout;
    stream.set_write_timeout(Some(timeout))?;
    // A server may answer without reading everything, so an error here is not the end.
    let _ = stream.write_all(&request.message(cookies));
    read(&mut BufReader::new(Until { stream, end }), &request.method)
}

fn line(from: &mut impl BufRead) -> Result<Vec<u8>, NoAnswer> {
    let mut line = Vec::new();
    from.take(MAX_LINE).read_until(b'\n', &mut line)?;
    if line.pop() != Some(b'\n') {
        return Err(if line.len() as u64 >= MAX_LINE - 1 {
            NoAnswer::Wrong("a line is too long".to_string())
        } else {
            NoAnswer::Cut
        });
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Ok(line)
}

fn exactly(from: &mut impl BufRead, n: u64, to: &mut Vec<u8>) -> Result<(), NoAnswer> {
    if n > MAX_BODY - (to.len() as u64).min(MAX_BODY) {
        return Err(too_long());
    }
    match from.take(n).read_to_end(to)? as u64 {
        read if read == n => Ok(()),
        _ => Err(NoAnswer::Cut),
    }
}

fn too_long() -> NoAnswer {
    NoAnswer::Wrong(format!("the body has more than {} MiB", MAX_BODY >> 20))
}

fn read(from: &mut impl BufRead, method: &[u8]) -> Result<Answer, NoAnswer> {
    match from.fill_buf().map_err(NoAnswer::from) {
        Ok([]) | Err(NoAnswer::Cut) => return Err(NoAnswer::Closed),
        Err(e) => return Err(e),
        Ok(_) => {}
    }
    let (status, headers) = loop {
        let first = line(from)?;
        let status = first
            .strip_prefix(b"HTTP/1.")
            .and_then(|l| l.get(1..5))
            .and_then(|l| l.strip_prefix(b" "))
            .and_then(|code| std::str::from_utf8(code).ok()?.parse::<u16>().ok())
            .ok_or_else(|| NoAnswer::Wrong(format!("{:?}", String::from_utf8_lossy(&first))))?;
        let mut headers = Vec::new();
        loop {
            let line = line(from)?;
            if line.is_empty() {
                break;
            }
            let Some((name, value)) = line.cut(b':') else {
                let line = String::from_utf8_lossy(&line).into_owned();
                return Err(NoAnswer::Wrong(format!("{line:?} is not a header")));
            };
            let name = String::from_utf8_lossy(name).to_ascii_lowercase();
            headers.push((name, value.trim_ascii().to_vec()));
        }
        // `100 Continue` and the like come before the answer.
        if !(100..200).contains(&status) || status == 101 {
            break (status, headers);
        }
    };
    let find = |name: &str| headers.iter().find(|(n, _)| n == name).map(|(_, v)| v);
    let mut body = Vec::new();
    let chunked = find("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case(b"chunked"));
    if method == b"HEAD" || matches!(status, 101 | 204 | 304) {
        // They have none, whatever the headers say.
    } else if chunked {
        chunks(from, &mut body)?;
    } else if let Some(length) = find("content-length") {
        let length = std::str::from_utf8(length)
            .ok()
            .and_then(|l| l.parse().ok())
            .ok_or_else(|| NoAnswer::Wrong("its content-length is no number".to_string()))?;
        exactly(from, length, &mut body)?;
    } else {
        from.take(MAX_BODY + 1).read_to_end(&mut body)?;
        if body.len() as u64 > MAX_BODY {
            return Err(too_long());
        }
    }
    Ok(Answer {
        status,
        headers,
        body,
    })
}

fn chunks(from: &mut impl BufRead, body: &mut Vec<u8>) -> Result<(), NoAnswer> {
    loop {
        let size = line(from)?;
        let size = size.split(|b| *b == b';').next().unwrap_or_default();
        let size = std::str::from_utf8(size.trim_ascii())
            .ok()
            .and_then(|s| u64::from_str_radix(s, 16).ok())
            .ok_or_else(|| NoAnswer::Wrong("the size of a chunk is no number".to_string()))?;
        if size == 0 {
            // Trailers, which are rare enough to leave out.
            while !line(from)?.is_empty() {}
            return Ok(());
        }
        exactly(from, size, body)?;
        if !line(from)?.is_empty() {
            return Err(NoAnswer::Wrong(
                "a chunk is longer than it says".to_string(),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(text: &str) -> Result<(u16, String), NoAnswer> {
        read(&mut text.as_bytes(), b"GET").map(|a| (a.status, String::from_utf8(a.body).unwrap()))
    }

    #[test]
    fn the_body_ends_where_the_message_says() {
        let ok = |status, body: &str| Ok((status, body.to_string()));
        for (text, expected) in [
            (
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nabc",
                ok(200, "ab"),
            ),
            ("HTTP/1.0 404 Not Found\n\nabc", ok(404, "abc")),
            ("HTTP/1.1 200\r\n\r\n", ok(200, "")),
            (
                "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3;x=y\r\nabc\r\nA\r\n0123456789\r\n0\r\nx: y\r\n\r\n",
                ok(200, "abc0123456789"),
            ),
            ("HTTP/1.1 204 No\r\nContent-Length: 5\r\n\r\n", ok(204, "")),
            (
                "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 Created\r\nContent-Length: 0\r\n\r\n",
                ok(201, ""),
            ),
        ] {
            assert_eq!(get(text), expected, "{text}");
        }
        let head = read(
            &mut &b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n"[..],
            b"HEAD",
        );
        assert_eq!(head.unwrap().body, b"");
    }

    #[test]
    fn a_cut_answer_is_none() {
        assert_eq!(get(""), Err(NoAnswer::Closed));
        for text in [
            "HTTP",
            "HTTP/1.1 200 OK\r\nA: b\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nabc",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n",
        ] {
            assert_eq!(get(text), Err(NoAnswer::Cut), "{text}");
        }
        for text in [
            "hello\n",
            "HTTP/1.1 abc\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: -5\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\nabc",
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nabc\r\n0\r\n\r\n",
        ] {
            assert!(matches!(get(text), Err(NoAnswer::Wrong(_))), "{text}");
        }
    }
}
