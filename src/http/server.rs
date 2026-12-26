//! The server of one run: its port, its process and what it prints.

use crate::diff::{group_is_alive, kill_tree, reaper, terminate};
use crate::fuzz::Rng;
use anyhow::{Context, Result, bail};
use std::io::Read;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Kept of what the server prints: the end, where the error is.
const LOG: usize = 64 << 10;

/// Below those that systems give to connections (from 32768 on Linux and from 49152 on the others).
/// One of those can be taken at any moment, even by the connection that looks whether the server
/// listens: it then finds itself, and reads its own request as the answer.
const PORTS: std::ops::Range<u16> = 20_000..26_000;

/// From the port of a server to the one that its run holds.
const HELD: u16 = 6_000;

/// A port that no other run has, until this one ends. Between looking for a free port and the
/// server that takes it there is a moment, and with two runs at the same time one could talk to the
/// server of the other: the port would answer as the original because it is the original. So each run
/// holds a UDP port that goes with it, which the system gives to one only and takes back however
/// the run ends.
struct Port {
    number: u16,
    _held: UdpSocket,
}

impl Port {
    fn free() -> Result<Port> {
        let mut rng = Rng::new(crate::fuzz::fresh_seed());
        for _ in 0..1000 {
            let number = PORTS.start + rng.below(PORTS.len()) as u16;
            let Ok(held) = UdpSocket::bind((Ipv4Addr::LOCALHOST, number + HELD)) else {
                continue;
            };
            // One that somebody else listens on, at any address of this machine, is of no use.
            if TcpListener::bind((Ipv4Addr::UNSPECIFIED, number)).is_ok()
                && connect(number).is_none()
            {
                return Ok(Port {
                    number,
                    _held: held,
                });
            }
        }
        bail!("no free port on this machine")
    }
}

/// Some servers listen on `localhost`, which can be the address of either version.
fn connect(port: u16) -> Option<TcpStream> {
    let addresses: [SocketAddr; 2] = [
        (Ipv4Addr::LOCALHOST, port).into(),
        (Ipv6Addr::LOCALHOST, port).into(),
    ];
    addresses
        .iter()
        .filter_map(|a| TcpStream::connect_timeout(a, Duration::from_secs(1)).ok())
        // With itself, where the system gives those ports too.
        .find(|c| !matches!((c.local_addr(), c.peer_addr()), (Ok(a), Ok(b)) if a == b))
}

pub(super) struct Server {
    port: Port,
    child: Child,
    /// The connection that showed that it was ready. The first request goes in it: a server that
    /// takes one at a time would wait for a request that never comes.
    first: Option<TcpStream>,
    timeout: Duration,
    log: Arc<Mutex<Vec<u8>>>,
    /// The server has a group of its own, so that it can be ended with what it started, and these
    /// end it if we are gone before.
    _listed: Option<reaper::Entry>,
    _session: reaper::Session,
}

fn keep_the_end(mut pipe: impl Read + Send + 'static, log: &Arc<Mutex<Vec<u8>>>) {
    let log = Arc::clone(log);
    std::thread::spawn(move || {
        let mut chunk = [0; 8 << 10];
        while let Ok(n @ 1..) = pipe.read(&mut chunk) {
            let mut log = log.lock().unwrap_or_else(PoisonError::into_inner);
            log.extend(&chunk[..n]);
            let over = log.len().saturating_sub(LOG);
            log.drain(..over);
        }
    });
}

impl Server {
    /// Start it, and wait until it listens.
    pub(super) fn start(command: &[String], timeout: Duration) -> Result<Server> {
        let port = Port::free()?;
        let number = port.number.to_string();
        let words: Vec<_> = command
            .iter()
            .map(|w| w.replace("{port}", &number))
            .collect();
        let [program, args @ ..] = &words[..] else {
            bail!("write the command of the server after `--`");
        };
        let session = reaper::Session::start();
        let mut command = Command::new(program);
        command
            .args(args)
            .env("PORT", &number)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .spawn()
            .with_context(|| format!("cannot start `{program}`"))?;
        let listed = reaper::group(child.id());
        let log = Arc::default();
        if let Some(pipe) = child.stdout.take() {
            keep_the_end(pipe, &log);
        }
        if let Some(pipe) = child.stderr.take() {
            keep_the_end(pipe, &log);
        }
        let mut server = Server {
            port,
            child,
            first: None,
            timeout,
            log,
            _listed: listed,
            _session: session,
        };
        if let Err(e) = server.wait() {
            server.stop();
            let log = server.log();
            let printed = if log.is_empty() { "nothing" } else { &log };
            bail!("{e:#}. It printed:\n{printed}");
        }
        Ok(server)
    }

    fn wait(&mut self) -> Result<()> {
        let start = Instant::now();
        loop {
            // First this: whoever listens when it has ended is not it.
            if let Some(status) = self.child.try_wait()? {
                bail!(
                    "the server ended before it listened ({status}); it has to stay in the foreground, and if it went to the background it still runs"
                );
            }
            self.first = connect(self.port.number);
            if self.first.is_some() {
                return Ok(());
            }
            let waited = start.elapsed();
            if waited > self.timeout {
                bail!(
                    "nothing listens on port {} after {} s: the command has to take the port from `{{port}}` or from the variable PORT, or it needs a longer `--timeout`",
                    self.port.number,
                    self.timeout.as_secs_f64()
                );
            }
            // Each try is a connection for the system. A tenth of the time so far is not noticed.
            let pause = (waited / 10).clamp(Duration::from_millis(5), Duration::from_millis(100));
            std::thread::sleep(pause);
        }
    }

    pub(super) fn port(&self) -> u16 {
        self.port.number
    }

    /// `None`: it has ended.
    pub(super) fn connect(&mut self) -> Result<Option<TcpStream>> {
        if let Some(first) = self.first.take() {
            return Ok(Some(first));
        }
        let start = Instant::now();
        loop {
            if let Some(connection) = connect(self.port.number) {
                return Ok(Some(connection));
            }
            if self.child.try_wait()?.is_some() {
                return Ok(None);
            }
            if start.elapsed() > self.timeout {
                bail!("the server still runs and no longer listens");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Ask it to end, and end what is left.
    pub(super) fn stop(&mut self) {
        self.first = None;
        let group = self.child.id();
        terminate(group);
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if !matches!(self.child.try_wait(), Ok(None)) && !group_is_alive(group) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        if !matches!(self.child.try_wait(), Ok(Some(_))) || group_is_alive(group) {
            kill_tree(&mut self.child);
            let _ = self.child.wait();
        }
    }

    pub(super) fn log(&self) -> String {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&log).trim_end().to_string()
    }
}
