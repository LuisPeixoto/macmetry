//! The `/metrics` page a Prometheus reads. On this Mac only unless opened to the network, and then only with the
//! token. It is plain HTTP, which is what Prometheus expects of a target.

use crate::{FleetError, Result};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The port registered for macmetry's kind of exporter.
pub const PROMETHEUS_PORT: u16 = 9464;
const MAX_REQUEST: usize = 8 * 1024;
const MAX_CONNECTIONS: usize = 8;
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Listen {
    pub port: u16,
    /// Reachable from other machines; needs a token.
    pub network: bool,
    pub token: Option<String>,
}

pub struct MetricsServer {
    port: u16,
    stop: Arc<AtomicBool>,
}

impl Drop for MetricsServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

type Page = Arc<dyn Fn() -> String + Send + Sync>;

struct Gate {
    network: bool,
    token: Option<String>,
    page: Page,
    connections: AtomicUsize,
}

impl MetricsServer {
    pub fn start(listen: Listen, page: impl Fn() -> String + Send + Sync + 'static) -> Result<Self> {
        if listen.network && listen.token.as_deref().is_none_or(str::is_empty) {
            return Err(FleetError::Keys("A token is needed to open the page to the network.".into()));
        }
        let address = if listen.network { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        let listener = TcpListener::bind(SocketAddr::from((IpAddr::from(address), listen.port)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let gate = Arc::new(Gate {
            network: listen.network,
            token: listen.token,
            page: Arc::new(page),
            connections: AtomicUsize::new(0),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        thread::Builder::new().name("macmetry-metrics".into()).spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        if gate.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                            gate.connections.fetch_sub(1, Ordering::SeqCst);
                            continue;
                        }
                        let gate = gate.clone();
                        thread::spawn(move || {
                            let _ = serve(&gate, stream);
                            gate.connections.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(_) => thread::sleep(Duration::from_millis(50)),
                }
            }
        })?;
        Ok(Self { port, stop })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

/// The request line and headers, or nothing when they are too long or too slow.
fn read_head(stream: &mut TcpStream) -> Option<String> {
    let started = Instant::now();
    let mut head = Vec::new();
    let mut chunk = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).ok().filter(|n| *n > 0)?;
        head.extend_from_slice(&chunk[..n]);
        if head.len() > MAX_REQUEST || started.elapsed() > PATIENCE {
            return None;
        }
    }
    String::from_utf8(head).ok()
}

/// Compares every byte whatever the difference, so the time taken says nothing about the token.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |seen, (x, y)| seen | (x ^ y)) == 0
}

/// Which status a request deserves.
fn judge(head: &str, network: bool, token: Option<&str>) -> u16 {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, path) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
    let header = |name: &str| {
        head.split("\r\n")
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    // A page in a browser can be told a name of its own that points here; the name it asked for gives it away.
    if !network {
        let host = header("host").unwrap_or_default();
        let name = host.rsplit_once(':').map_or(host, |(n, port)| if port.parse::<u16>().is_ok() { n } else { host });
        if !matches!(name, "127.0.0.1" | "localhost" | "[::1]") {
            return 403;
        }
    }
    if let Some(token) = token.filter(|_| network) {
        let shown = header("authorization").and_then(|v| v.strip_prefix("Bearer "));
        if !shown.is_some_and(|s| same(s, token)) {
            return 401;
        }
    }
    match (method, path) {
        ("GET", "/metrics") => 200,
        ("GET", _) => 404,
        _ => 405,
    }
}

fn serve(gate: &Gate, mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    let Some(head) = read_head(&mut stream) else { return Ok(()) };
    let status = judge(&head, gate.network, gate.token.as_deref());
    let (reason, body) = match status {
        200 => ("OK", (gate.page)()),
        401 => ("Unauthorized", "A token is needed.\n".to_string()),
        403 => ("Forbidden", "Only for this Mac.\n".to_string()),
        404 => ("Not Found", "Try /metrics.\n".to_string()),
        _ => ("Method Not Allowed", "Only GET.\n".to_string()),
    };
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; version=0.0.4; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    fn server(network: bool, token: Option<&str>) -> MetricsServer {
        let listen = Listen { port: 0, network, token: token.map(str::to_string) };
        MetricsServer::start(listen, || "macmetry_info 1\n".to_string()).unwrap()
    }

    #[test]
    fn serves_the_page_to_this_mac() {
        let server = server(false, None);
        let answer = get(server.port(), "GET /metrics HTTP/1.1\r\nHost: localhost:9464\r\n\r\n");
        assert!(answer.starts_with("HTTP/1.1 200") && answer.ends_with("macmetry_info 1\n"), "{answer}");
        assert!(get(server.port(), "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").starts_with("HTTP/1.1 404"));
        assert!(get(server.port(), "POST /metrics HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").starts_with("HTTP/1.1 405"));
        for host in ["evil.example", "evil.example:9464", "127.0.0.1.evil.example", ""] {
            let answer = get(server.port(), &format!("GET /metrics HTTP/1.1\r\nHost: {host}\r\n\r\n"));
            assert!(answer.starts_with("HTTP/1.1 403"), "{host}: {answer}");
        }
    }

    #[test]
    fn open_to_the_network_it_needs_the_token() {
        assert!(MetricsServer::start(Listen { port: 0, network: true, token: None }, String::new).is_err());
        let ask = "GET /metrics HTTP/1.1\r\nHost: mac.local\r\n";
        assert_eq!(judge(&format!("{ask}\r\n"), true, Some("secret")), 401);
        assert_eq!(judge(&format!("{ask}Authorization: Bearer secreT\r\n\r\n"), true, Some("secret")), 401);
        assert_eq!(judge(&format!("{ask}Authorization: Bearer secre\r\n\r\n"), true, Some("secret")), 401);
        assert_eq!(judge(&format!("{ask}authorization: Bearer secret\r\n\r\n"), true, Some("secret")), 200);
    }

    #[test]
    fn an_endless_request_is_dropped_and_dropping_closes_the_port() {
        let server = server(false, None);
        let port = server.port();
        let long = format!("GET /metrics HTTP/1.1\r\nX: {}", "a".repeat(2 * MAX_REQUEST));
        assert_eq!(get(port, &long), "");
        drop(server);
        thread::sleep(Duration::from_millis(300));
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
    }
}
