// The link service of the linked computers (sterenn-family-link.service),
// as its own account, sterenn-link, without privileges, on a computer
// linked to another one (or showing a code to link). It announces this
// computer on the home network (Avahi), finds the computers it is linked
// to, and carries between them, over TLS 1.3 with the keys both showed
// when they were linked (family_link_tls.rs), each one's list of children
// and requests and the answers root signed (family_link_wire.rs). It holds
// no key that grants anything: root checks whatever it hands over.
//
// It reads peers.json, outbox.json and send/, writes inbox/, remote/ and
// service/ (its key, and status.json) in /var/lib/sterenn/family-link.

mod family_link_avahi;
mod family_link_control;
mod family_link_sync;
mod family_link_tls;
mod family_link_wire;

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use family_link_avahi::Network;

use sterenn_core::parental_links;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};

/// The port of the firewall's sterenn-family-link service (unassigned by
/// IANA)
pub const PORT: u16 = 48621;
/// Root's way in, to link (family_pairing.rs). The folder is the service's
/// own (RuntimeDirectory=, 0700)
const CONTROL: &str = "/run/sterenn-family-link/control";
/// Connections handled at once, in all and from one address: a device that
/// holds some open does not keep the linked computers out
const AT_ONCE: usize = 24;
const FROM_ONE: usize = 3;
/// A connection has this long to prove who it is
const HANDSHAKE_FOR: Duration = Duration::from_secs(5);

/// A linking run's connection, from the computer where the code is typed
pub type PairStream = tokio_rustls::TlsStream<TcpStream>;

/// What the service's tasks share
pub struct Shared {
    pub tls: family_link_tls::Tls,
    pub network: Network,
    /// Where this service listens
    pub port: u16,
    /// While a code shows: the run's id, and where its connection goes
    pub pairing: Mutex<Option<(String, oneshot::Sender<PairStream>)>>,
    /// The computers found showing a code, by their run's id
    pub found: Mutex<BTreeMap<String, SocketAddr>>,
    /// The address that worked last for each linked computer
    pub addresses: Mutex<BTreeMap<String, SocketAddr>>,
    /// The exchanges' outcomes, for the sync loop
    pub reports: mpsc::UnboundedSender<family_link_sync::Report>,
}

/// A lock's content, whatever happened to the task that held it
pub fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// The connection of a linking run, for the code showing now (once)
    fn take_pairing(&self, session: &str) -> Option<oneshot::Sender<PairStream>> {
        let mut pairing = locked(&self.pairing);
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
    let network = match zbus::Connection::system().await {
        Ok(bus) => Network::Avahi(bus),
        Err(error) => {
            eprintln!("No system bus, no Avahi: only the last addresses known will do ({error})");
            Network::None
        }
    };
    serve(network, listen().await?).await
}

/// The service, on this network and port
async fn serve(network: Network, listener: TcpListener) -> std::io::Result<()> {
    let (pkcs8, public) = family_link_tls::own_key()?;
    let known = Arc::new(family_link_tls::Known::default());
    let tls = family_link_tls::Tls::new(pkcs8, &public, known).map_err(std::io::Error::other)?;
    let (reports, received) = mpsc::unbounded_channel();
    let shared = Arc::new(Shared {
        tls,
        network,
        port: listener.local_addr()?.port(),
        pairing: Mutex::default(),
        found: Mutex::default(),
        addresses: Mutex::default(),
        reports,
    });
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

/// The connections handled now, by the address each comes from
#[derive(Clone, Default)]
struct Slots(Arc<Mutex<BTreeMap<IpAddr, usize>>>);

/// A connection's place, given back when dropped
struct Slot {
    slots: Slots,
    from: IpAddr,
}

impl Slots {
    fn take(&self, from: IpAddr) -> Option<Slot> {
        // (an IPv4 address, as the IPv6 port names it)
        let from = from.to_canonical();
        let mut held = locked(&self.0);
        if held.values().sum::<usize>() >= AT_ONCE
            || held.get(&from).is_some_and(|held| *held >= FROM_ONE)
        {
            return None;
        }
        *held.entry(from).or_default() += 1;
        Some(Slot {
            slots: self.clone(),
            from,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut held = locked(&self.slots.0);
        if let Some(count) = held.get_mut(&self.from) {
            *count -= 1;
            if *count == 0 {
                held.remove(&self.from);
            }
        }
    }
}

async fn accept(shared: Arc<Shared>, listener: TcpListener) {
    let slots = Slots::default();
    loop {
        let Ok((tcp, from)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        // (too many at once: this one is dropped)
        let Some(slot) = slots.take(from.ip()) else {
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            let _slot = slot;
            incoming(shared, tcp).await;
        });
    }
}

/// A connection from another computer: a linked one (its key known), or
/// the computer where the code showing here is typed
async fn incoming(shared: Arc<Shared>, tcp: TcpStream) {
    let handshake = tokio::time::timeout(HANDSHAKE_FOR, shared.tls.acceptor.accept(tcp));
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
        let report = family_link_sync::exchange(&peer, stream).await;
        let _ = shared.reports.send(report);
        return;
    }
    let first =
        tokio::time::timeout(HANDSHAKE_FOR, family_link_wire::read_frame(&mut stream)).await;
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
