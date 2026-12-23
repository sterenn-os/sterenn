// The link service's TLS: a key not kept is refused, but while a code
// shows. The service's own key, made once.

use super::*;
use crate::tests::{loopback, side};
use sterenn_core::host::Host;
use tokio::net::TcpStream;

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
            let stream = connector.connect(server_name(), tcp).await;
            // (TLS 1.3: the client may finish first, then learn it was
            // refused, which says the other computer no longer knows it)
            match stream {
                Ok(mut stream) => match crate::family_link_wire::read_frame(&mut stream).await {
                    Ok(_) => (true, false),
                    Err(error) => (false, refused_by_peer(&error)),
                },
                Err(error) => (false, refused_by_peer(&error)),
            }
        };
        let (accepted, (talked, refused)) = tokio::join!(server, client);
        assert!(!accepted);
        assert!(!talked);
        assert!(refused);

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
            connector.connect(server_name(), tcp).await.is_ok()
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
            connector.connect(server_name(), tcp).await.is_ok()
        };
        let (_, connected) = tokio::join!(server, client);
        assert!(!connected);
    });
}

#[test]
fn the_service_s_key_is_made_once() {
    let host = Host::new("link-key");
    std::fs::create_dir_all(host.path("/var/lib/sterenn/family-link/service")).unwrap();
    let (_, first) = own_key().unwrap();
    let (_, again) = own_key().unwrap();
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
