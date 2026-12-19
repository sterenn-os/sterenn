// The link service's loop (family_link.rs): every two seconds it reads the
// linked computers (peers.json), announces this computer while it is
// linked, and starts an exchange with each computer that has something
// due: this computer's list changed since the computer got it, an answer
// is due, or a minute went by (so that each side knows when it last saw
// the other). An exchange either way carries both sides' news. A computer
// that cannot be reached is tried again later, less and less often.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sterenn_core::parental_links::{self, Peer, Seen};
use tokio::net::TcpStream;
use tokio::sync::mpsc::UnboundedReceiver;

use super::Shared;
use crate::family_link_avahi::{self as avahi, Announced, LINK_TYPE};
use crate::family_link_tls::spki;
use crate::family_link_wire::{self as wire, Exchanged};

const TICK: Duration = Duration::from_secs(2);
/// Each side sees the other this often at least
const KEEP_IN_TOUCH: Duration = Duration::from_secs(60);
/// The longest wait before trying an unreachable computer again
const LONGEST_WAIT: u64 = 120;

/// How an exchange went, with which computer
pub struct Report {
    peer: String,
    exchanged: Option<Exchanged>,
    /// The list sent, by its hash
    hash: u64,
    /// The address that worked (an exchange this side started)
    address: Option<SocketAddr>,
    /// The other computer refused this one's key (unlinked there)
    refused: bool,
    /// This side started it
    own: bool,
}

#[derive(Default)]
struct State {
    busy: bool,
    last: Option<Instant>,
    next_try: Option<Instant>,
    failures: u32,
    /// The hash of the list it last confirmed
    delivered: Option<u64>,
    address: Option<SocketAddr>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// One exchange on a connection made, either way: the answers the other
/// computer confirmed are no longer due
pub async fn exchange<S>(peer: &str, stream: S, address: Option<SocketAddr>) -> Report
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let me = parental_links::this_id().unwrap_or_default();
    let out = wire::outgoing(&me, peer, unix_now());
    let hash = out.hash;
    let files: BTreeMap<String, std::path::PathBuf> = out
        .answers
        .iter()
        .map(|(id, _, path)| (id.clone(), path.clone()))
        .collect();
    let mut refused = false;
    let exchanged = match wire::exchange(stream, &me, peer, out).await {
        Ok(exchanged) => {
            for id in &exchanged.acked {
                if let Some(path) = files.get(id) {
                    let _ = std::fs::remove_file(path);
                }
            }
            Some(exchanged)
        }
        Err(error) => {
            eprintln!("Exchange with {peer}: {error}");
            refused = crate::family_link_tls::refused_by_peer(&error);
            None
        }
    };
    Report {
        peer: peer.to_owned(),
        exchanged,
        hash,
        address,
        refused,
        own: false,
    }
}

/// Connects to a linked computer: the address that worked last, or where
/// Avahi finds it now
async fn sync_with(shared: Arc<Shared>, peer: Peer, last: Option<SocketAddr>) -> Report {
    let failed = |refused: bool| Report {
        peer: peer.id.clone(),
        exchanged: None,
        hash: 0,
        address: None,
        refused,
        own: true,
    };
    let Some(key) = unhex32(&peer.link_key) else {
        return failed(false);
    };
    let Ok(connector) = shared.tls.connector(Some(spki(&key))) else {
        return failed(false);
    };
    let mut addresses: Vec<SocketAddr> = last.into_iter().collect();
    let mut resolved = false;
    loop {
        let Some(address) = addresses.pop() else {
            if resolved {
                return failed(false);
            }
            resolved = true;
            if let Some(bus) = &shared.bus
                && let Some(found) = avahi::resolve(bus, &peer.id, LINK_TYPE).await
                && Some(found.address) != last
            {
                addresses.push(found.address);
            }
            continue;
        };
        let Ok(Ok(tcp)) =
            tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(address)).await
        else {
            continue;
        };
        let handshake = tokio::time::timeout(
            Duration::from_secs(10),
            connector.connect(crate::family_link_tls::server_name(), tcp),
        )
        .await;
        match handshake {
            Ok(Ok(stream)) => {
                return Report {
                    own: true,
                    ..exchange(&peer.id, stream, Some(address)).await
                };
            }
            // Its key is not the one kept, or it no longer knows this one
            Ok(Err(error)) if error.kind() == std::io::ErrorKind::InvalidData => {
                return failed(true);
            }
            _ => continue,
        }
    }
}

/// What an exchange says of a computer: when it was seen, what it got; a
/// computer that could not be reached is tried again later
fn note(state: &mut State, seen: &mut Seen, report: Report, now: Instant, unix: u64) {
    if report.own {
        state.busy = false;
    }
    match report.exchanged {
        Some(exchanged) => {
            state.last = Some(now);
            state.failures = 0;
            state.next_try = None;
            if report.address.is_some() {
                state.address = report.address;
            }
            seen.seen = Some(unix);
            seen.refused = false;
            seen.newer = exchanged.newer;
            if exchanged.name.is_some() {
                seen.name = exchanged.name;
            }
            if exchanged.delivered {
                state.delivered = Some(report.hash);
                seen.delivered = Some(unix);
            }
        }
        None if report.own => {
            state.failures += 1;
            state.next_try = Some(now + wait_after(state.failures));
            seen.refused = report.refused;
        }
        None => {}
    }
}

/// 20 s after a first failure, then 40 s, 80 s, then every 2 minutes
fn wait_after(failures: u32) -> Duration {
    Duration::from_secs((10u64 << failures.min(4)).min(LONGEST_WAIT))
}

/// Whether a computer has something due: an answer, this computer's list
/// as it is now, or a word after a minute
fn due(state: &State, out: &wire::Outgoing, now: Instant) -> bool {
    !out.answers.is_empty()
        || state.delivered != Some(out.hash)
        || state
            .last
            .is_none_or(|last| now.duration_since(last) > KEEP_IN_TOUCH)
}

fn unhex32(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 {
        return None;
    }
    let mut bytes = [0u8; 32];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(text.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(bytes)
}

/// Writes status.json when it changed
fn write_status(status: &BTreeMap<String, Seen>, written: &mut String) {
    use std::os::unix::fs::PermissionsExt;
    let text = parental_links::status_json(status);
    if text == *written {
        return;
    }
    let path = parental_links::status_path();
    let tmp = path.with_extension("tmp");
    // Read by the parents' windows, and by a child's, which says whether
    // its request reached the other computer
    let readable = std::fs::write(&tmp, &text)
        .and_then(|()| std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)));
    if readable.is_ok() && std::fs::rename(&tmp, &path).is_ok() {
        *written = text;
    }
}

pub async fn run(shared: Arc<Shared>, mut reports: UnboundedReceiver<Report>) {
    let mut peers: Vec<Peer> = Vec::new();
    let mut peers_text = String::new();
    let mut states: BTreeMap<String, State> = BTreeMap::new();
    let mut status = super::status_at_start();
    let mut written = String::new();
    let mut announced: Option<(String, Announced)> = None;
    let mut checked = Instant::now();
    let mut tick = tokio::time::interval(TICK);
    loop {
        let mut news = Vec::new();
        tokio::select! {
            _ = tick.tick() => {}
            Some(report) = reports.recv() => news.push(report),
        }
        while let Ok(report) = reports.try_recv() {
            news.push(report);
        }
        let now = Instant::now();
        for report in news {
            let state = states.entry(report.peer.clone()).or_default();
            let seen = status.entry(report.peer.clone()).or_default();
            note(state, seen, report, now, unix_now());
        }

        // The linked computers, read again when root changed them
        let text = std::fs::read_to_string(parental_links::path("peers.json")).unwrap_or_default();
        if text != peers_text {
            peers = parental_links::peers_from_json(&text);
            peers_text = text;
            let keys = peers
                .iter()
                .filter_map(|peer| Some((spki(&unhex32(&peer.link_key)?), peer.id.clone())))
                .collect();
            if let Ok(mut known) = shared.tls.known.keys.write() {
                *known = keys;
            }
            states.retain(|id, _| peers.iter().any(|peer| &peer.id == id));
            status.retain(|id, _| peers.iter().any(|peer| &peer.id == id));
        }

        // Announced under its link id while linked
        let me = parental_links::this_id();
        let wanted = me.clone().filter(|_| !peers.is_empty());
        if checked.elapsed() > KEEP_IN_TOUCH {
            checked = Instant::now();
            if let Some((_, current)) = &announced
                && !current.alive().await
                && let Some((_, gone)) = announced.take()
            {
                gone.remove().await;
            }
        }
        if announced.as_ref().map(|(id, _)| id) != wanted.as_ref() {
            if let Some((_, gone)) = announced.take() {
                gone.remove().await;
            }
            if let (Some(id), Some(bus)) = (&wanted, &shared.bus) {
                match Announced::new(bus, id, LINK_TYPE, super::PORT, Vec::new()).await {
                    Ok(now_announced) => announced = Some((id.clone(), now_announced)),
                    Err(error) => eprintln!("Could not announce this computer: {error}"),
                }
            }
        }

        let Some(me) = me else {
            write_status(&status, &mut written);
            continue;
        };
        for peer in &peers {
            let state = states.entry(peer.id.clone()).or_default();
            if state.busy || state.next_try.is_some_and(|at| at > now) {
                continue;
            }
            if !due(state, &wire::outgoing(&me, &peer.id, unix_now()), now) {
                continue;
            }
            state.busy = true;
            let (shared, peer, address) = (shared.clone(), peer.clone(), state.address);
            tokio::spawn(async move {
                let report = sync_with(shared.clone(), peer, address).await;
                let _ = shared.reports.send(report);
            });
        }
        write_status(&status, &mut written);
    }
}

#[cfg(test)]
#[path = "family_link_sync_tests.rs"]
mod tests;
