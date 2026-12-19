// Two link services over the loopback: TLS with the keys each kept, the
// exchange of lists and answers, and the keys refused.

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
fn side(known: &[(Vec<u8>, &str)]) -> (Tls, Vec<u8>) {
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

async fn loopback() -> (TcpListener, std::net::SocketAddr) {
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
        };
        let b_out = Outgoing {
            list: list(B, "Léa’s laptop"),
            hash: fnv(b"b"),
            answers: Vec::new(),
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
    // Each kept the other's list; B's inbox holds A's answer, with who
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
fn a_key_not_kept_is_refused_during_the_handshake() {
    let _host = Host::new("link-refused");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let (b_tls, b_key) = side(&[]);
        let (stranger, _) = side(&[]);
        let (listener, address) = loopback().await;
        // B knows nobody: the stranger cannot finish its handshake
        let server = async {
            let (tcp, _) = listener.accept().await.unwrap();
            b_tls.acceptor.accept(tcp).await.is_ok()
        };
        let client = async {
            let tcp = TcpStream::connect(address).await.unwrap();
            let connector = stranger.connector(Some(b_key.clone())).unwrap();
            let stream = connector.connect(family_link_tls::server_name(), tcp).await;
            // (TLS 1.3: the client may finish first, then learn it was refused)
            match stream {
                Ok(mut stream) => family_link_wire::read_frame(&mut stream).await.is_ok(),
                Err(_) => false,
            }
        };
        let (accepted, talked) = tokio::join!(server, client);
        assert!(!accepted);
        assert!(!talked);

        // While a code shows, an unknown key finishes the handshake
        b_tls
            .known
            .pairing
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let server = async {
            let (tcp, _) = listener.accept().await.unwrap();
            b_tls.acceptor.accept(tcp).await.is_ok()
        };
        let client = async {
            let tcp = TcpStream::connect(address).await.unwrap();
            let connector = stranger.connector(None).unwrap();
            connector
                .connect(family_link_tls::server_name(), tcp)
                .await
                .is_ok()
        };
        assert_eq!(tokio::join!(server, client), (true, true));

        // A server whose key is not the one expected: refused by the client
        let (other, _) = side(&[]);
        other
            .known
            .pairing
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let server = async {
            let (tcp, _) = listener.accept().await.unwrap();
            other.acceptor.accept(tcp).await.is_ok()
        };
        let client = async {
            let tcp = TcpStream::connect(address).await.unwrap();
            let connector = stranger.connector(Some(b_key.clone())).unwrap();
            connector
                .connect(family_link_tls::server_name(), tcp)
                .await
                .is_ok()
        };
        let (_, connected) = tokio::join!(server, client);
        assert!(!connected);
    });
}

#[test]
fn the_service_s_key_is_made_once() {
    let host = Host::new("link-key");
    std::fs::create_dir_all(host.path("/var/lib/sterenn/family-link/service")).unwrap();
    let (_, first) = family_link_tls::own_key().unwrap();
    let (_, again) = family_link_tls::own_key().unwrap();
    assert_eq!(first, again);
    let public =
        std::fs::read_to_string(host.path("/var/lib/sterenn/family-link/service/link.pub"))
            .unwrap();
    assert_eq!(public.trim().len(), 64);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(host.path("/var/lib/sterenn/family-link/service/link.key"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}
