// Two link services over the loopback: TLS with the keys each kept, the
// exchange of lists and answers, then both services whole, from linking to
// unlinking. What the other tests of the service share.

use super::*;
use crate::family_link_tls::{Known, Tls, spki};
use crate::family_link_wire::{Outgoing, exchange, fnv};
use aws_lc_rs::signature::KeyPair;
use serde_json::json;
use sterenn_core::host::Host;
use sterenn_core::parental_links::List;

const A: &str = "aaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbb";

/// A service's key and TLS, knowing these keys (SubjectPublicKeyInfo, id)
pub(crate) fn side(known: &[(Vec<u8>, &str)]) -> (Tls, Vec<u8>) {
    let pkcs8 =
        aws_lc_rs::signature::Ed25519KeyPair::generate_pkcs8(&aws_lc_rs::rand::SystemRandom::new())
            .unwrap();
    let pair =
        aws_lc_rs::signature::Ed25519KeyPair::from_pkcs8_maybe_unchecked(pkcs8.as_ref()).unwrap();
    let public: [u8; 32] = pair.public_key().as_ref().try_into().unwrap();
    let keys = Arc::new(Known::default());
    *keys.keys.write().unwrap() = known
        .iter()
        .map(|(key, id)| (key.clone(), (*id).to_owned()))
        .collect();
    (
        Tls::new(pkcs8.as_ref().to_vec(), &public, keys).unwrap(),
        spki(&public),
    )
}

fn list(id: &str, name: &str) -> String {
    List {
        id: id.into(),
        name: name.into(),
        children: Vec::new(),
    }
    .to_json()
}

pub(crate) async fn loopback() -> (TcpListener, std::net::SocketAddr) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    (listener, address)
}

#[test]
fn two_linked_computers_exchange_lists_and_answers() {
    let host = Host::new("link-exchange");
    for dir in ["remote", "inbox", "send"] {
        std::fs::create_dir_all(host.path(&format!("/var/lib/sterenn/family-link/{dir}"))).unwrap();
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (b_tls, b_key) = side(&[]);
        let (a_tls, a_key) = side(&[(b_key.clone(), B)]);
        *b_tls.known.keys.write().unwrap() = [(a_key.clone(), A.to_owned())].into();
        let (listener, address) = loopback().await;
        let answer = host.write("/var/lib/sterenn/family-link/send/x.json", "{}");
        let a_out = Outgoing {
            list: list(A, "Office"),
            hash: 1,
            answers: vec![(
                "1234567890abcdef".into(),
                json!({"body": "{}", "sig": "00"}),
                answer.clone(),
            )],
            next: None,
        };
        let b_out = Outgoing {
            list: list(B, "Léa’s laptop"),
            hash: fnv(b"b"),
            answers: Vec::new(),
            next: None,
        };
        let server = async {
            let (tcp, _) = listener.accept().await.unwrap();
            let stream = b_tls.acceptor.accept(tcp).await.unwrap();
            let key = stream.get_ref().1.peer_certificates().unwrap()[0].to_vec();
            assert_eq!(b_tls.known.peer(&key).as_deref(), Some(A));
            exchange(stream, B, A, b_out).await.unwrap()
        };
        let client = async {
            let tcp = TcpStream::connect(address).await.unwrap();
            let connector = a_tls.connector(Some(b_key.clone())).unwrap();
            let stream = connector
                .connect(family_link_tls::server_name(), tcp)
                .await
                .unwrap();
            exchange(stream, A, B, a_out).await.unwrap()
        };
        let (on_b, on_a) = tokio::join!(server, client);
        assert!(on_a.delivered && on_b.delivered);
        assert!(on_a.acked.contains("1234567890abcdef"));
        assert_eq!(
            on_b.name,
            Some(sterenn_core::parental_links::computer_name())
        );
    });
    // Each kept the other's list. B's inbox holds A's answer, with who
    // sent it as TLS proved it
    let kept = |path: &str| std::fs::read_to_string(host.path(path)).unwrap();
    assert_eq!(
        List::from_json(&kept(&format!(
            "/var/lib/sterenn/family-link/remote/{B}.json"
        )))
        .unwrap()
        .name,
        "Léa’s laptop"
    );
    assert!(host.exists(&format!("/var/lib/sterenn/family-link/remote/{A}.json")));
    let inbox: serde_json::Value = serde_json::from_str(&kept(
        "/var/lib/sterenn/family-link/inbox/1234567890abcdef.json",
    ))
    .unwrap();
    assert_eq!(inbox["peer"], A);
    assert_eq!(inbox["signed"]["sig"], "00");
}

#[test]
fn one_device_does_not_take_every_place() {
    let slots = Slots::default();
    let from = |address: &str| slots.take(address.parse().unwrap());
    let mut held: Vec<_> = (0..FROM_ONE)
        .map(|_| from("192.168.1.66").unwrap())
        .collect();
    assert!(from("192.168.1.66").is_none());
    // (the same device, as the IPv6 port names it)
    assert!(from("::ffff:192.168.1.66").is_none());
    let linked = from("192.168.1.20").unwrap();
    linked.0.proved();
    // A place is free again once its connection ends
    held.pop();
    held.push(from("192.168.1.66").unwrap());
    for i in 0..AT_ONCE - FROM_ONE - 1 {
        held.push(from(&format!("10.0.0.{i}")).unwrap());
    }
    // Every place taken: the oldest one that proved nothing is closed,
    // never the linked computer
    let closed = |held: &mut [(Slot, oneshot::Receiver<()>)]| {
        let over = Err(oneshot::error::TryRecvError::Closed);
        held.iter_mut()
            .map(|one| usize::from(one.1.try_recv() == over))
            .sum::<usize>()
    };
    assert_eq!(closed(&mut held), 0);
    let new = from("10.0.1.1").unwrap();
    assert_eq!(closed(&mut held), 1);
    assert_eq!(closed(&mut held[..1]), 1);
    assert_eq!(locked(&slots.0).by_age.len(), AT_ONCE);
    // Linked computers only: no place to take
    for (slot, _) in &held {
        slot.proved();
    }
    new.0.proved();
    assert!(from("10.0.1.2").is_none());
    drop((held, linked, new));
    assert!(locked(&slots.0).by_age.is_empty());
}

/// A computer of the home, its link service running on a thread of its own
struct Computer {
    root: std::path::PathBuf,
    stop: Option<oneshot::Sender<()>>,
    running: Option<std::thread::JoinHandle<()>>,
}

impl Computer {
    fn start(id: &'static str, home: family_link_avahi::tests::Table) -> Computer {
        let (stop, stopped) = oneshot::channel();
        let (send, place) = std::sync::mpsc::channel();
        let running = std::thread::spawn(move || {
            // (its socket's path must stay under 108 bytes: a short name)
            let host = Host::new(&format!("link-{}", &id[..4]));
            for dir in ["remote", "inbox", "send", "service"] {
                std::fs::create_dir_all(host.path(&format!("{}/{dir}", parental_links::DIR)))
                    .unwrap();
            }
            std::fs::create_dir_all(host.path(CONTROL).parent().unwrap()).unwrap();
            host.write(&format!("{}/id", parental_links::DIR), id);
            send.send(host.root.clone()).unwrap();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let (listener, _) = loopback().await;
                tokio::select! {
                    done = serve(Network::Table(home), listener) => done.unwrap(),
                    _ = stopped => {}
                }
            });
        });
        let computer = Computer {
            root: place.recv().unwrap(),
            stop: Some(stop),
            running: Some(running),
        };
        until("the service answers", || {
            computer.root.join(&CONTROL[1..]).exists()
                && computer.read("service/link.pub").len() > 60
        });
        computer
    }

    fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.join(&parental_links::DIR[1..]).join(name)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    /// Written as root writes it: all at once
    fn write(&self, name: &str, text: &str) {
        let new = self.root.join("new");
        std::fs::write(&new, text).unwrap();
        std::fs::rename(new, self.path(name)).unwrap();
    }

    /// What root keeps of the computers linked to this one
    fn link(&self, others: &[(&str, &Computer)]) {
        let peers: Vec<parental_links::Peer> = others
            .iter()
            .map(|(id, other)| parental_links::Peer {
                id: (*id).to_owned(),
                name: "Linked".to_owned(),
                link_key: other.read("service/link.pub").trim().to_owned(),
            })
            .collect();
        self.write("peers.json", &parental_links::peers_json(&peers));
    }

    fn seen(&self, id: &str) -> parental_links::Seen {
        parental_links::status_from_json(&self.read("service/status.json"))
            .remove(id)
            .unwrap_or_default()
    }

    fn control(&self) -> Control {
        let stream =
            std::os::unix::net::UnixStream::connect(self.root.join(&CONTROL[1..])).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        Control(std::io::BufReader::new(stream))
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        let _ = self.stop.take().map(|stop| stop.send(()));
        let ended = self.running.take().map(std::thread::JoinHandle::join);
        if !std::thread::panicking() {
            ended.unwrap().unwrap();
        }
    }
}

/// Root's side of the control socket
struct Control(std::io::BufReader<std::os::unix::net::UnixStream>);

impl Control {
    fn say(&mut self, message: &serde_json::Value) {
        use std::io::Write;
        writeln!(self.0.get_mut(), "{message}").unwrap();
    }

    fn hear(&mut self) -> serde_json::Value {
        use std::io::BufRead;
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_default()
    }

    fn ask(&mut self, message: &serde_json::Value) -> serde_json::Value {
        self.say(message);
        self.hear()
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn two_computers_from_linking_to_unlinking() {
    let home = family_link_avahi::tests::Table::default();
    let office = Computer::start(A, home.clone());
    let laptop = Computer::start(B, home.clone());

    // The office shows a code: the laptop finds it, joins, and what each
    // root says goes to the other
    let session = "0123456789abcdef".repeat(2);
    let mut showing = office.control();
    showing.say(&json!({"op": "show", "name": "Office", "session": session}));
    until("the code is announced", || {
        !home.browse(family_link_avahi::PAIR_TYPE).is_empty()
    });
    let found = laptop.control().ask(&json!({"op": "find"}));
    assert_eq!(
        found["list"],
        json!([{"session": session, "name": "Office"}])
    );
    let mut joining = laptop.control();
    assert_eq!(
        joining.ask(&json!({"op": "join", "session": session}))["op"],
        "peer"
    );
    assert_eq!(showing.hear()["op"], "peer");
    joining.say(&json!({"data": "01"}));
    assert_eq!(showing.ask(&json!({"data": "02"}))["data"], "01");
    assert_eq!(joining.hear()["data"], "02");
    drop((joining, showing));
    until("the code is no longer announced", || {
        home.browse(family_link_avahi::PAIR_TYPE).is_empty()
    });
    // A run that is over, and one never announced
    for unknown in [&session, &"ee".repeat(16)] {
        let reply = office
            .control()
            .ask(&json!({"op": "join", "session": unknown}));
        assert!(reply["error"].is_string());
    }

    // Linked: each gets the other's list, then each change of it
    office.link(&[(B, &laptop)]);
    laptop.link(&[(A, &office)]);
    laptop.write("outbox.json", &list(B, "Laptop"));
    let remote = format!("remote/{B}.json");
    until("the list arrives", || {
        office.read(&remote).contains("Laptop")
    });
    until("both saw each other", || {
        office.seen(B).seen.is_some() && laptop.seen(A).delivered.is_some()
    });
    // (when: by this computer's clock)
    let clock = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!((clock - 30..=clock).contains(&office.seen(B).seen.unwrap()));
    laptop.write("outbox.json", &list(B, "Léa’s laptop"));
    until("the new list arrives", || {
        office.read(&remote).contains("Léa’s laptop")
    });

    // An answer goes once, and leaves the office
    let file = format!("send/{B}-1234567890abcdef.json");
    let answer = json!({"msg": "1234567890abcdef", "after": 0, "signed": {"body": "{}"}});
    office.write(&file, &answer.to_string());
    until("the answer arrives", || {
        laptop.path("inbox/1234567890abcdef.json").exists()
    });
    until("the answer is confirmed", || !office.path(&file).exists());

    // Unlinked on the laptop, which says so before its service stops
    let key = office.read("service/link.pub");
    laptop.link(&[]);
    let bye = json!({"op": "bye", "id": A, "link_key": key.trim()});
    assert_eq!(laptop.control().ask(&bye)["op"], "told");
    until("the office knows", || office.seen(B).refused);
    drop(laptop);
    // Gone: nobody to tell, and what it said last stays
    let key = "ab".repeat(32);
    let bye = json!({"op": "bye", "id": B, "link_key": key});
    assert_eq!(office.control().ask(&bye)["op"], "away");
    assert!(office.seen(B).refused);
}
