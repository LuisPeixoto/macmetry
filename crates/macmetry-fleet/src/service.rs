//! Listening for paired Macs and asking them how they are. Nothing listens until [`Service::start`], and dropping the
//! service closes the port.

use crate::channel::Channel;
use crate::keys::{Peer, Registry};
use crate::pair::{Hello, Offer, PROTOCOL, answer, offer, verdict};
use crate::report::Report;
use crate::{FleetError, Result, hex};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

/// Tried first, so an address can be typed by hand.
pub const PORT: u16 = 47651;
const MAX_CONNECTIONS: usize = 8;
const CONNECT: Duration = Duration::from_secs(3);
const TALK: Duration = Duration::from_secs(10);
/// How long this Mac takes new pairings after the person asks, and waits for both answers.
pub const PAIRING: Duration = Duration::from_secs(120);

/// Where a pairing is.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum Pairing {
    Closed,
    /// Waiting for the other Mac to call.
    Waiting,
    Connecting,
    /// Both people compare this code.
    Code {
        code: String,
        name: String,
    },
    /// This person said yes; the other has not yet.
    Confirming {
        code: String,
        name: String,
    },
    Done {
        name: String,
    },
    Failed {
        reason: String,
    },
}

struct Window {
    state: Pairing,
    /// Until when an incoming pairing is taken.
    until: Option<Instant>,
    /// Takes this person's answer to the pairing in progress.
    decide: Option<mpsc::Sender<bool>>,
    /// Changes when a pairing is given up, so a late one does not write over a newer state.
    turn: u64,
}

/// A connection with a limit on the whole conversation: a peer that sends a byte now and then cannot hold a slot.
struct Timed {
    stream: TcpStream,
    deadline: Instant,
}

impl Timed {
    fn new(stream: TcpStream, patience: Duration) -> std::io::Result<Self> {
        stream.set_write_timeout(Some(TALK))?;
        Ok(Self { stream, deadline: Instant::now() + patience })
    }

    fn allow(&mut self, patience: Duration) {
        self.deadline = Instant::now() + patience;
    }
}

impl Read for Timed {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(buffer)
    }
}

impl Write for Timed {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        self.stream.write(buffer)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stream.flush()
    }
}

struct Shared {
    registry: Mutex<Registry>,
    name: Mutex<String>,
    report: Box<dyn Fn() -> Report + Send + Sync>,
    pairing: Mutex<Window>,
    stop: AtomicBool,
    connections: AtomicUsize,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Service {
    shared: Arc<Shared>,
    port: u16,
}

/// Gives back a connection slot however the thread ends.
struct Slot(Arc<Shared>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

fn listen(port: u16) -> std::io::Result<TcpListener> {
    // One socket on `::` takes IPv4 as well on macOS. A port already in use falls back to any free one.
    let any = |port| {
        TcpListener::bind(SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)))
            .or_else(|_| TcpListener::bind(SocketAddr::from((Ipv4Addr::UNSPECIFIED, port))))
    };
    any(port).or_else(|_| any(0))
}

impl Service {
    pub fn start(
        registry: Registry,
        name: &str,
        port: u16,
        report: impl Fn() -> Report + Send + Sync + 'static,
    ) -> Result<Self> {
        let listener = listen(port)?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared {
            registry: Mutex::new(registry),
            name: Mutex::new(name.to_string()),
            report: Box::new(report),
            pairing: Mutex::new(Window { state: Pairing::Closed, until: None, decide: None, turn: 0 }),
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
        });
        let accepting = shared.clone();
        thread::Builder::new().name("macmetry-fleet".into()).spawn(move || accept_loop(&listener, &accepting))?;
        Ok(Self { shared, port })
    }

    /// Closes the port and gives up any pairing, even while something still holds the service.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.close_pairing();
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// What identifies this Mac when it is announced: the start of its public key.
    pub fn id(&self) -> String {
        hex(&lock(&self.shared.registry).identity.public())[..16].to_string()
    }

    pub fn set_name(&self, name: &str) {
        *lock(&self.shared.name) = name.to_string();
    }

    pub fn peers(&self) -> Vec<Peer> {
        lock(&self.shared.registry).peers().to_vec()
    }

    pub fn unpair(&self, key: &str) -> Result<()> {
        lock(&self.shared.registry).unpair(key)
    }

    /// Asks a paired Mac how it is, at `address`. The Mac that answers has to hold that peer's key.
    pub fn fetch(&self, key: &str, address: &str) -> Result<Report> {
        let identity = lock(&self.shared.registry).identity.clone();
        let mut channel = Channel::connect(dial(address)?, &identity)?;
        if hex(&channel.remote_key()) != key {
            return Err(FleetError::Keys("A different Mac answered at that address.".into()));
        }
        channel.send(&Hello::Report { protocol: PROTOCOL })?;
        let report: Report = channel.receive()?;
        lock(&self.shared.registry).seen_at(key, address)?;
        Ok(report.sanitized())
    }

    pub fn pairing(&self) -> Pairing {
        let mut window = lock(&self.shared.pairing);
        if window.state == Pairing::Waiting && window.until.is_none_or(|u| Instant::now() > u) {
            window.state = Pairing::Closed;
        }
        window.state.clone()
    }

    /// Takes one incoming pairing for a while.
    pub fn open_pairing(&self) {
        let mut window = lock(&self.shared.pairing);
        window.turn += 1;
        window.state = Pairing::Waiting;
        window.until = Some(Instant::now() + PAIRING);
        window.decide = None;
    }

    pub fn close_pairing(&self) {
        let mut window = lock(&self.shared.pairing);
        window.turn += 1;
        window.state = Pairing::Closed;
        window.until = None;
        // Dropping the sender tells a waiting pairing to give up.
        window.decide = None;
    }

    /// Calls another Mac to pair with it, on a thread of its own.
    pub fn pair_with(&self, address: &str) {
        let turn = {
            let mut window = lock(&self.shared.pairing);
            window.turn += 1;
            window.state = Pairing::Connecting;
            window.until = None;
            window.decide = None;
            window.turn
        };
        let (shared, address) = (self.shared.clone(), address.to_string());
        thread::spawn(move || {
            let result = (|| {
                let identity = lock(&shared.registry).identity.clone();
                let mut channel = Channel::connect(dial(&address)?, &identity)?;
                let name = lock(&shared.name).clone();
                let found = offer(&mut channel, &name)?;
                conclude(&shared, turn, channel, found, Some(address.clone()))
            })();
            fail(&shared, turn, result);
        });
    }

    /// The person compared the codes.
    pub fn decide(&self, accept: bool) {
        let mut window = lock(&self.shared.pairing);
        if let Pairing::Code { code, name } = window.state.clone()
            && let Some(decide) = window.decide.take()
            && decide.send(accept).is_ok()
        {
            window.state = if accept { Pairing::Confirming { code, name } } else { Pairing::Closed };
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.stop();
    }
}

fn dial(address: &str) -> Result<Timed> {
    let mut last = None;
    for target in address.to_socket_addrs()?.take(4) {
        match TcpStream::connect_timeout(&target, CONNECT) {
            Ok(stream) => return Ok(Timed::new(stream, TALK)?),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::from(std::io::ErrorKind::AddrNotAvailable)).into())
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                if shared.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    shared.connections.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let slot = Slot(shared.clone());
                thread::spawn(move || {
                    if let Err(e) = serve(&slot.0, stream) {
                        tracing::debug!("A connection ended: {e}");
                    }
                });
            }
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn serve(shared: &Arc<Shared>, stream: TcpStream) -> Result<()> {
    stream.set_nonblocking(false)?;
    let identity = lock(&shared.registry).identity.clone();
    let mut channel = Channel::accept(Timed::new(stream, TALK)?, &identity)?;
    match channel.receive()? {
        Hello::Report { protocol: PROTOCOL } => {
            // Nothing at all is said to a key that was not paired.
            if lock(&shared.registry).peer(&channel.remote_key()).is_none() {
                return Ok(());
            }
            channel.send(&(shared.report)().sanitized())
        }
        Hello::Pair { protocol: PROTOCOL, commit, name: peer } => {
            let turn = {
                let mut window = lock(&shared.pairing);
                if window.state != Pairing::Waiting || window.until.is_none_or(|u| Instant::now() > u) {
                    return Ok(());
                }
                window.state = Pairing::Connecting;
                window.turn
            };
            let result = (|| {
                let name = lock(&shared.name).clone();
                let found = answer(&mut channel, &name, &commit, &peer)?;
                conclude(shared, turn, channel, found, None)
            })();
            fail(shared, turn, result);
            Ok(())
        }
        _ => Err(FleetError::Malformed),
    }
}

/// Shows the code, waits for this person, then for the other side, and keeps the key only when both said yes.
fn conclude(
    shared: &Shared,
    turn: u64,
    mut channel: Channel<Timed>,
    found: Offer,
    address: Option<String>,
) -> Result<()> {
    let (send, hear) = mpsc::channel();
    {
        let mut window = lock(&shared.pairing);
        if window.turn != turn {
            return Ok(());
        }
        window.state = Pairing::Code { code: found.code.clone(), name: found.peer_name.clone() };
        window.decide = Some(send);
    }
    // The other person may take a while too.
    let accept = hear.recv_timeout(PAIRING).unwrap_or(false);
    channel.stream_mut().allow(PAIRING + TALK);
    let both = verdict(&mut channel, accept)?;
    if lock(&shared.pairing).turn != turn {
        return Ok(());
    }
    if both {
        lock(&shared.registry).pair(found.peer_key, &found.peer_name, address)?;
        lock(&shared.pairing).state = Pairing::Done { name: found.peer_name };
    } else if accept {
        lock(&shared.pairing).state = Pairing::Failed { reason: "refused".into() };
    }
    Ok(())
}

fn fail(shared: &Shared, turn: u64, result: Result<()>) {
    if let Err(e) = result {
        tracing::debug!("A pairing ended: {e}");
        let mut window = lock(&shared.pairing);
        if window.turn == turn {
            window.state = Pairing::Failed { reason: "connection".into() };
            window.decide = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trickle_ends_when_the_conversation_is_over() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let sender = thread::spawn(move || {
            let mut stream = TcpStream::connect(address).unwrap();
            for _ in 0..50 {
                if stream.write_all(b"x").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(30));
            }
        });
        let mut timed = Timed::new(listener.accept().unwrap().0, Duration::from_millis(300)).unwrap();
        let started = Instant::now();
        assert!(timed.read_exact(&mut [0u8; 1000]).is_err());
        assert!(started.elapsed() < Duration::from_secs(1), "{:?}", started.elapsed());
        drop(timed);
        sender.join().unwrap();
    }
}
