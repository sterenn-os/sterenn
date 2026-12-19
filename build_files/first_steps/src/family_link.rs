// The link service of the linked computers (sterenn-family-link.service),
// run as its own account, sterenn-link, without privileges and in a strict
// sandbox, and only on a computer linked to another one (or showing a code
// to link). It announces this computer on the home network (Avahi), finds
// the computers it is linked to, and carries between them, over TLS 1.3
// with the keys both showed when they were linked (family_link_tls.rs):
// each computer's list of children and requests, and the answers root
// signed (family_link_wire.rs). It holds no key that grants anything: it
// can delay or drop a message, root checks whatever it hands over
// (family_answers.rs).
//
// Its files are in /var/lib/sterenn/family-link (parental_links.rs): it
// reads peers.json, outbox.json and send/, writes inbox/, remote/ and
// service/ (its key, and status.json, what it saw of each computer).

mod family_link_avahi;
mod family_link_control;
mod family_link_sync;
mod family_link_tls;
mod family_link_wire;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sterenn_core::parental_links;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};

/// The port of the firewall's sterenn-family-link service (unassigned by
/// IANA)
pub const PORT: u16 = 48621;
/// Root's way in, to link (family_pairing.rs); the folder is the service's
/// own (RuntimeDirectory=, 0700)
const CONTROL: &str = "/run/sterenn-family-link/control";
/// Connections handled at once
const AT_ONCE: usize = 8;

/// A linking run's connection, from the computer where the code is typed
pub type PairStream = tokio_rustls::TlsStream<TcpStream>;

/// What the service's tasks share
pub struct Shared {
    pub tls: family_link_tls::Tls,
    pub bus: Option<zbus::Connection>,
    /// While a code shows: the run's id, and where its connection goes
    pub pairing: Mutex<Option<(String, oneshot::Sender<PairStream>)>>,
    /// The exchanges' outcomes, for the sync loop
    pub reports: mpsc::UnboundedSender<family_link_sync::Report>,
}

impl Shared {
    /// The connection of a linking run, for the code showing now (once)
    fn take_pairing(&self, session: &str) -> Option<oneshot::Sender<PairStream>> {
        let mut pairing = self.pairing.lock().unwrap_or_else(|e| e.into_inner());
        if pairing.as_ref().is_some_and(|(id, _)| id == session) {
            self.tls
                .known
                .pairing
                .store(false, std::sync::atomic::Ordering::SeqCst);
            return pairing.take().map(|(_, sender)| sender);
        }
        None
    }
}

fn main() {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("No runtime: {error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = runtime.block_on(run()) {
        eprintln!("The link service stopped: {error}");
        std::process::exit(1);
    }
}

async fn run() -> std::io::Result<()> {
    let (pkcs8, public) = family_link_tls::own_key()?;
    let known = Arc::new(family_link_tls::Known::default());
    let tls = family_link_tls::Tls::new(pkcs8, &public, known).map_err(std::io::Error::other)?;
    let bus = match zbus::Connection::system().await {
        Ok(bus) => Some(bus),
        Err(error) => {
            eprintln!("No system bus, no Avahi: only the last addresses known will do ({error})");
            None
        }
    };
    let (reports, received) = mpsc::unbounded_channel();
    let shared = Arc::new(Shared {
        tls,
        bus,
        pairing: Mutex::new(None),
        reports,
    });
    let listener = listen().await?;
    tokio::spawn(accept(shared.clone(), listener));
    tokio::spawn(family_link_control::serve(shared.clone(), CONTROL));
    family_link_sync::run(shared, received).await;
    Ok(())
}

/// The port, on IPv6 and IPv4 (or IPv4 alone without IPv6)
async fn listen() -> std::io::Result<TcpListener> {
    match TcpListener::bind(("::", PORT)).await {
        Ok(listener) => Ok(listener),
        Err(_) => TcpListener::bind(("0.0.0.0", PORT)).await,
    }
}

async fn accept(shared: Arc<Shared>, listener: TcpListener) {
    let limit = Arc::new(tokio::sync::Semaphore::new(AT_ONCE));
    loop {
        let tcp = match listener.accept().await {
            Ok((tcp, _)) => tcp,
            Err(_) => {
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        };
        // (too many at once: this one is dropped)
        let Ok(permit) = limit.clone().try_acquire_owned() else {
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            let _permit = permit;
            incoming(shared, tcp).await;
        });
    }
}

/// A connection from another computer: a linked one (its key known), or
/// the computer where the code showing here is typed
async fn incoming(shared: Arc<Shared>, tcp: TcpStream) {
    let handshake = tokio::time::timeout(Duration::from_secs(10), shared.tls.acceptor.accept(tcp));
    let Ok(Ok(mut stream)) = handshake.await else {
        return;
    };
    let key = stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certificates| certificates.first())
        .map(|key| key.as_ref().to_vec())
        .unwrap_or_default();
    if let Some(peer) = shared.tls.known.peer(&key) {
        let report = family_link_sync::exchange(&peer, stream, None).await;
        let _ = shared.reports.send(report);
        return;
    }
    let first = tokio::time::timeout(
        Duration::from_secs(10),
        family_link_wire::read_frame(&mut stream),
    )
    .await;
    if let Ok(Ok(first)) = first
        && first["t"] == "pair"
        && let Some(session) = first["session"].as_str()
        && let Some(sender) = shared.take_pairing(session)
    {
        let _ = sender.send(tokio_rustls::TlsStream::Server(stream));
    }
}

#[cfg(test)]
#[path = "family_link_tests.rs"]
mod tests;

/// The status as written last, read back at start: when each computer was
/// last seen survives a restart
fn status_at_start() -> BTreeMap<String, parental_links::Seen> {
    parental_links::load_status()
}
