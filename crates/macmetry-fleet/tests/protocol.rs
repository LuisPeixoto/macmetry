//! The protocol between two ends of a real socket on this Mac.

use macmetry_fleet::{Channel, FleetError, Hello, Identity, PROTOCOL, Registry, Report, answer, offer, verdict};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::thread;
use std::time::Duration;

fn pipe() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let server = listener.accept().unwrap().0;
    for s in [&client, &server] {
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    }
    (client, server)
}

fn channels(a: &Identity, b: &Identity) -> (Channel<TcpStream>, Channel<TcpStream>) {
    let (client, server) = pipe();
    let b = b.clone();
    let other = thread::spawn(move || Channel::accept(server, &b).unwrap());
    let mine = Channel::connect(client, a).unwrap();
    (mine, other.join().unwrap())
}

/// Answers one pairing on `channel`.
fn answered(mut channel: Channel<TcpStream>, name: &'static str) -> thread::JoinHandle<(String, Channel<TcpStream>)> {
    thread::spawn(move || {
        let Hello::Pair { commit, name: peer, .. } = channel.receive().unwrap() else { panic!("not a pairing") };
        let found = answer(&mut channel, name, &commit, &peer).unwrap();
        (found.code, channel)
    })
}

#[test]
fn both_sides_show_the_same_code_and_learn_the_other_key() {
    let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (mut mine, theirs) = channels(&a, &b);
    assert_eq!((mine.remote_key(), theirs.remote_key()), (b.public(), a.public()));
    let other = answered(theirs, "Mini");
    let found = offer(&mut mine, "Book").unwrap();
    let (code, mut theirs) = other.join().unwrap();
    assert_eq!(found.code, code);
    assert_eq!((found.code.len(), found.peer_name.as_str()), (6, "Mini"));
    let other = thread::spawn(move || verdict(&mut theirs, true).unwrap());
    assert!(verdict(&mut mine, true).unwrap() && other.join().unwrap());
}

#[test]
fn one_no_is_enough() {
    let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (mut mine, mut theirs) = channels(&a, &b);
    let other = thread::spawn(move || verdict(&mut theirs, false).unwrap());
    assert!(!verdict(&mut mine, true).unwrap() && !other.join().unwrap());
}

#[test]
fn someone_in_the_middle_cannot_make_the_codes_match() {
    let (book, mini, intruder) =
        (Identity::generate().unwrap(), Identity::generate().unwrap(), Identity::generate().unwrap());
    // The intruder holds a channel with each, and pretends to be the other.
    let (mut book_side, intruder_as_mini) = channels(&book, &intruder);
    let (mut intruder_as_book, mini_side) = channels(&intruder, &mini);
    let first = answered(intruder_as_mini, "Mini");
    let at_book = offer(&mut book_side, "Book").unwrap();
    first.join().unwrap();
    let second = answered(mini_side, "Mini");
    offer(&mut intruder_as_book, "Book").unwrap();
    let (at_mini, _) = second.join().unwrap();
    assert_ne!(at_book.code, at_mini, "one chance in a million");
    assert_eq!(at_book.peer_key, intruder.public(), "and the key shown to the book is not the mini's");
}

#[test]
fn a_commitment_that_is_not_kept_ends_the_pairing() {
    let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (mut mine, mut theirs) = channels(&a, &b);
    let other = thread::spawn(move || {
        let Hello::Pair { commit, name, .. } = theirs.receive().unwrap() else { panic!("not a pairing") };
        answer(&mut theirs, "Mini", &commit, &name)
    });
    mine.send(&Hello::Pair { protocol: PROTOCOL, commit: "0".repeat(64), name: "x".into() }).unwrap();
    let _: serde_json::Value = mine.receive().unwrap();
    mine.send(&serde_json::json!({ "nonce": "1".repeat(64) })).unwrap();
    assert!(matches!(other.join().unwrap(), Err(FleetError::Cheated)));
}

#[test]
fn what_is_too_large_broken_or_not_noise_is_refused() {
    let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (mut mine, _theirs) = channels(&a, &b);
    assert!(matches!(mine.send(&"x".repeat(20_000)), Err(FleetError::TooLarge)));

    for junk in [&[0xff, 0xff][..], &[0, 4, 1, 2, 3, 4], &[0]] {
        let (mut client, server) = pipe();
        client.write_all(junk).unwrap();
        drop(client);
        assert!(Channel::accept(server, &b).is_err(), "{junk:?}");
    }
    // Silence ends too.
    let (_client, server) = pipe();
    server.set_read_timeout(Some(Duration::from_millis(100))).unwrap();
    assert!(Channel::accept(server, &b).is_err());
}

#[test]
fn a_message_changed_on_the_way_is_not_read() {
    let (a, b) = (Identity::generate().unwrap(), Identity::generate().unwrap());
    let (client, relay_in) = pipe();
    let (relay_out, server) = pipe();
    // Passes the handshake through and flips one bit of what comes after.
    thread::spawn(move || {
        let (mut from, mut to) = (relay_in.try_clone().unwrap(), relay_out.try_clone().unwrap());
        let (mut back_from, mut back_to) = (relay_out, relay_in);
        thread::spawn(move || std::io::copy(&mut back_from, &mut back_to));
        let mut frames = 0;
        loop {
            let mut length = [0u8; 2];
            if from.read_exact(&mut length).is_err() {
                return;
            }
            let mut body = vec![0; usize::from(u16::from_be_bytes(length))];
            from.read_exact(&mut body).unwrap();
            frames += 1;
            if frames == 3 {
                body[0] ^= 1;
            }
            to.write_all(&length).unwrap();
            to.write_all(&body).unwrap();
        }
    });
    let other = thread::spawn(move || {
        let mut channel = Channel::accept(server, &b).unwrap();
        channel.receive::<Report>()
    });
    let mut mine = Channel::connect(client, &a).unwrap();
    mine.send(&Report::default()).unwrap();
    assert!(other.join().unwrap().is_err());
}

#[test]
fn the_file_is_private_keeps_the_same_identity_and_knows_keys_not_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fleet.json");
    let mut registry = Registry::open(&path).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    let mini = Identity::generate().unwrap();
    registry.pair(mini.public(), "Mini", None).unwrap();

    let again = Registry::open(&path).unwrap();
    assert_eq!(again.identity.public(), registry.identity.public());
    assert_eq!(again.peer(&mini.public()).map(|p| p.name.as_str()), Some("Mini"));
    let impostor = Identity::generate().unwrap();
    assert_eq!(again.peer(&impostor.public()), None, "the same name with another key is not the same Mac");

    let key = registry.peers()[0].key.clone();
    registry.unpair(&key).unwrap();
    assert!(Registry::open(&path).unwrap().peers().is_empty());

    std::fs::write(&path, "not json").unwrap();
    assert!(Registry::open(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json", "a damaged file is left for a person to see");
}
