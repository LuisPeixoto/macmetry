//! Two services on this Mac, talking over the loopback.

use macmetry_fleet::{Channel, Hello, Identity, PROTOCOL, Pairing, Registry, Report, Service};
use std::io::Write;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, Instant};

fn service(dir: &tempfile::TempDir, name: &'static str) -> Service {
    let registry = Registry::open(&dir.path().join(format!("{name}.json"))).unwrap();
    Service::start(registry, name, 0, move || Report { name: name.into(), alerts: 2, ..Default::default() }).unwrap()
}

fn address(service: &Service) -> String {
    format!("127.0.0.1:{}", service.port())
}

fn until(service: &Service, wanted: impl Fn(&Pairing) -> bool) -> Pairing {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let now = service.pairing();
        if wanted(&now) || Instant::now() > deadline {
            return now;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn pair(book: &Service, mini: &Service, book_says: bool, mini_says: bool) {
    mini.open_pairing();
    book.pair_with(&address(mini));
    let code = |p: &Pairing| matches!(p, Pairing::Code { .. });
    let (Pairing::Code { code: a, name: seen_by_book }, Pairing::Code { code: b, name: seen_by_mini }) =
        (until(book, code), until(mini, code))
    else {
        panic!("{:?} {:?}", book.pairing(), mini.pairing());
    };
    assert_eq!((a, seen_by_book.as_str(), seen_by_mini.as_str()), (b, "mini", "book"));
    book.decide(book_says);
    mini.decide(mini_says);
}

#[test]
fn paired_macs_can_ask_and_unpaired_ones_hear_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (book, mini) = (service(&dir, "book"), service(&dir, "mini"));
    pair(&book, &mini, true, true);
    let done = |p: &Pairing| matches!(p, Pairing::Done { .. });
    assert!(done(&until(&book, done)) && done(&until(&mini, done)));
    let (mini_key, book_key) = (book.peers()[0].key.clone(), mini.peers()[0].key.clone());

    let report = book.fetch(&mini_key, &address(&mini)).unwrap();
    assert_eq!((report.name.as_str(), report.alerts), ("mini", 2));
    assert_eq!(mini.fetch(&book_key, &address(&book)).unwrap().name, "book");
    // The right address with the wrong key is not believed.
    assert!(book.fetch(&"0".repeat(64), &address(&mini)).is_err());
    // Unpairing from one side is enough.
    mini.unpair(&book_key).unwrap();
    assert!(book.fetch(&mini_key, &address(&mini)).is_err());

    let stranger = service(&dir, "stranger");
    assert!(stranger.fetch(&mini_key, &address(&mini)).is_err());
}

#[test]
fn one_no_keeps_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (book, mini) = (service(&dir, "book"), service(&dir, "mini"));
    pair(&book, &mini, true, false);
    let failed = |p: &Pairing| matches!(p, Pairing::Failed { .. });
    assert!(failed(&until(&book, failed)));
    assert!(book.peers().is_empty() && mini.peers().is_empty());
}

#[test]
fn a_mac_that_did_not_ask_takes_no_pairing() {
    let dir = tempfile::tempdir().unwrap();
    let (book, mini) = (service(&dir, "book"), service(&dir, "mini"));
    book.pair_with(&address(&mini));
    let failed = |p: &Pairing| matches!(p, Pairing::Failed { .. });
    assert!(failed(&until(&book, failed)));
    assert_eq!(mini.pairing(), Pairing::Closed);
}

#[test]
fn junk_and_many_silent_connections_do_not_stop_it() {
    let dir = tempfile::tempdir().unwrap();
    let mini = service(&dir, "mini");
    let silent: Vec<TcpStream> = (0..20).map(|_| TcpStream::connect(address(&mini)).unwrap()).collect();
    for stream in &silent {
        let _ = (&*stream).write_all(&[0xff; 64]);
    }
    drop(silent);
    thread::sleep(Duration::from_millis(500));
    // Still answering a proper handshake.
    let who = Identity::generate().unwrap();
    let mut channel = Channel::connect(TcpStream::connect(address(&mini)).unwrap(), &who).unwrap();
    channel.send(&Hello::Report { protocol: PROTOCOL }).unwrap();
    // An unpaired key is told nothing: the connection just closes.
    assert!(channel.receive::<Report>().is_err());
}

#[test]
fn a_stopped_service_closes_its_port() {
    let dir = tempfile::tempdir().unwrap();
    let mini = service(&dir, "mini");
    let at = address(&mini);
    drop(mini);
    thread::sleep(Duration::from_millis(300));
    assert!(TcpStream::connect(&at).is_err());
}
