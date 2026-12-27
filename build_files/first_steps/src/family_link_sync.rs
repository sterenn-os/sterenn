// The link service's loop (family_link.rs). It announces this computer
// while it is linked, and starts an exchange with each linked computer that
// has something due: this computer's list changed since the computer got
// it, an answer is due, or a minute went by (so that each side knows when
// it last saw the other). It sleeps until then, or until root changes what
// it reads (peers.json, outbox.json, send/). An exchange either way carries
// both sides' news. A computer that cannot be reached is tried again later,
// less and less often.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use sterenn_core::family_messages::unhex_exact;
use sterenn_core::parental_links::{self, Peer, Seen};
use sterenn_core::parental_news::Watch;
use tokio::net::TcpStream;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::{Shared, locked};
use crate::family_link_avahi::{Announced, LINK_TYPE, Network};
use crate::family_link_tls::{refused_by_peer, server_name, spki};
use crate::family_link_wire::{self as wire, Exchanged};

/// How often root's files are read again when they cannot be watched
const UNWATCHED: Duration = Duration::from_secs(5);
/// Each side sees the other this often at least
const KEEP_IN_TOUCH: Duration = Duration::from_secs(60);
/// The longest wait before trying an unreachable computer again
const LONGEST_WAIT: u64 = 120;
/// How long a computer just unlinked has to be told
const GOODBYE_FOR: Duration = Duration::from_secs(5);

/// How an exchange went, with which computer
pub struct Report {
    peer: String,
    exchanged: Option<Exchanged>,
    /// The list sent, by its hash
    hash: Option<u64>,
    /// The other computer refused this one's key (unlinked there)
    refused: bool,
    /// This side started it
    own: bool,
    started: Instant,
}

#[derive(Default)]
struct State {
    busy: bool,
    last: Option<Instant>,
    next_try: Option<Instant>,
    failures: u32,
    /// The hash of the list it last confirmed
    delivered: Option<u64>,
    /// When the last exchange ended, and the hash of the list it sent
    sent: Option<(Instant, u64)>,
    /// When it last said that this computer is no longer linked
    unlinked: Option<Instant>,
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// One exchange on a connection made, either way: the answers the other
/// computer confirmed are no longer due
pub async fn exchange<S>(peer: &str, stream: S) -> Report
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send,
{
    let started = Instant::now();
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
            refused = refused_by_peer(&error);
            None
        }
    };
    Report {
        peer: peer.to_owned(),
        exchanged,
        hash: Some(hash),
        refused,
        own: false,
        started,
    }
}

/// A connection to a linked computer: at the address that worked last, or
/// where the network finds it now. Only the computer with this key counts:
/// another one may have the address since. Err(true): it refused this one.
async fn connect(
    shared: &Shared,
    id: &str,
    link_key: &str,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, bool> {
    let key = unhex_exact::<32>(link_key).ok_or(false)?;
    let connector = shared.tls.connector(Some(spki(&key))).map_err(|_| false)?;
    let last = locked(&shared.addresses).get(id).copied();
    let mut resolved = false;
    let mut next = last;
    loop {
        let address = match next.take() {
            Some(address) => address,
            None if resolved => return Err(false),
            None => {
                resolved = true;
                let found = shared.network.resolve(id, LINK_TYPE).await;
                match found.filter(|found| Some(found.address) != last) {
                    Some(found) => found.address,
                    None => return Err(false),
                }
            }
        };
        let Ok(Ok(tcp)) =
            tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(address)).await
        else {
            continue;
        };
        let handshake = tokio::time::timeout(
            Duration::from_secs(10),
            connector.connect(server_name(), tcp),
        );
        match handshake.await {
            Ok(Ok(stream)) => {
                locked(&shared.addresses).insert(id.to_owned(), address);
                return Ok(stream);
            }
            Ok(Err(error)) if refused_by_peer(&error) => return Err(true),
            _ => {
                locked(&shared.addresses).remove(id);
            }
        }
    }
}

/// An exchange that this side starts
async fn sync_with(shared: &Shared, peer: &Peer) -> Report {
    match connect(shared, &peer.id, &peer.link_key).await {
        Ok(stream) => Report {
            own: true,
            ..exchange(&peer.id, stream).await
        },
        Err(refused) => Report {
            peer: peer.id.clone(),
            exchanged: None,
            hash: None,
            refused,
            own: true,
            started: Instant::now(),
        },
    }
}

/// Tells a computer that root just unlinked: whether it could be told
pub async fn goodbye(shared: &Shared, id: &str, link_key: &str) -> bool {
    let Some(me) = parental_links::this_id().filter(|_| parental_links::valid_id(id)) else {
        return false;
    };
    let tell = async {
        let stream = connect(shared, id, link_key).await.ok()?;
        wire::goodbye(stream, &me).await.ok()
    };
    let told = tokio::time::timeout(GOODBYE_FOR, tell).await;
    locked(&shared.addresses).remove(id);
    matches!(told, Ok(Some(())))
}

/// What an exchange says of a computer: when it was seen, what it got. A
/// computer that could not be reached is tried again later
fn note(state: &mut State, seen: &mut Seen, report: Report, now: Instant, unix: u64) {
    if report.own {
        state.busy = false;
    }
    // This side's exchange and the other's went on together with two lists,
    // the change between them: the old one can have arrived last
    let mixed = report.hash.is_some_and(|sent| {
        let during = state.sent.filter(|(ended, _)| report.started < *ended);
        during.is_some_and(|(_, other)| other != sent)
    });
    if mixed {
        state.delivered = None;
    }
    state.sent = report.hash.map(|sent| (now, sent)).or(state.sent);
    match report.exchanged {
        Some(exchanged) => {
            state.last = Some(now);
            if exchanged.unlinked {
                state.unlinked = Some(now);
            }
            // (an exchange under way at the goodbye can end after it)
            let unlinked =
                exchanged.unlinked || state.unlinked.is_some_and(|at| report.started < at);
            // An answer that it could not keep, or unlinked there: not at
            // once again
            if exchanged.left || unlinked {
                state.failures += 1;
                state.next_try = Some(now + wait_after(state.failures));
            } else {
                state.failures = 0;
                state.next_try = None;
            }
            seen.seen = Some(unix);
            seen.refused = unlinked;
            seen.newer = exchanged.newer;
            if exchanged.name.is_some() {
                seen.name = exchanged.name;
            }
            if exchanged.delivered {
                state.delivered = report.hash.filter(|_| !mixed);
                seen.delivered = Some(unix);
            }
        }
        None if report.own => {
            state.failures += 1;
            state.next_try = Some(now + wait_after(state.failures));
            // (out of reach since: what it said last stays)
            seen.refused |= report.refused;
            if report.refused {
                state.unlinked = Some(now);
            }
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
            .is_none_or(|last| now.duration_since(last) >= KEEP_IN_TOUCH)
}

/// How long nothing is due for a computer, unless something changes: until
/// it is tried again, or heard of again, or its next answer leaves
fn idle(state: &State, next_answer: Option<u64>, now: Instant, unix: u64) -> Duration {
    if state.busy {
        return KEEP_IN_TOUCH;
    }
    if let Some(at) = state.next_try.filter(|at| *at > now) {
        return at.duration_since(now);
    }
    let seen = state.last.map_or(Duration::ZERO, |last| {
        (last + KEEP_IN_TOUCH).saturating_duration_since(now)
    });
    next_answer.map_or(seen, |at| {
        seen.min(Duration::from_secs(at.saturating_sub(unix)))
    })
}

/// Tells the loop when root changes what this service reads: a thread, as
/// the wait is the kernel's. False when nothing can be watched.
fn watch(changed: UnboundedSender<()>) -> bool {
    let dir = parental_links::path("");
    let send = parental_links::path("send");
    let Some(mut watch) = Watch::on(&[&dir, &send]) else {
        return false;
    };
    std::thread::spawn(move || {
        while !changed.is_closed() {
            if watch.wait(Duration::from_secs(60)) && changed.send(()).is_err() {
                return;
            }
        }
    });
    true
}

/// This computer, announced under its link id while it is linked
#[derive(Default)]
struct Presence {
    announced: Option<(String, Announced)>,
    checked: Option<Instant>,
    failures: u32,
    next_try: Option<Instant>,
}

impl Presence {
    /// Announces `wanted`, or nothing. Without Avahi, tried again less and
    /// less often, and said once
    async fn keep(&mut self, network: &Network, wanted: Option<&String>, port: u16, now: Instant) {
        if self
            .checked
            .is_none_or(|checked| now.duration_since(checked) >= KEEP_IN_TOUCH)
        {
            self.checked = Some(now);
            if let Some((_, current)) = &self.announced
                && !current.alive().await
            {
                self.stop().await;
            }
        }
        if self.announced.as_ref().map(|(id, _)| id) == wanted {
            return;
        }
        self.stop().await;
        let Some(id) = wanted else {
            return;
        };
        if self.next_try.is_some_and(|at| at > now) {
            return;
        }
        match network.announce(id, LINK_TYPE, port, Vec::new()).await {
            Ok(announced) => {
                self.announced = Some((id.clone(), announced));
                self.failures = 0;
                self.next_try = None;
            }
            Err(error) => {
                if self.failures == 0 {
                    eprintln!("Could not announce this computer, trying again: {error}");
                }
                self.failures += 1;
                self.next_try = Some(now + wait_after(self.failures));
            }
        }
    }

    async fn stop(&mut self) {
        if let Some((_, gone)) = self.announced.take() {
            gone.remove().await;
        }
    }

    /// How long until it is looked at again
    fn idle(&self, now: Instant) -> Duration {
        self.next_try.map_or(KEEP_IN_TOUCH, |at| {
            at.saturating_duration_since(now).min(KEEP_IN_TOUCH)
        })
    }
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
    let mut presence = Presence::default();
    let (changed, mut changes) = unbounded_channel();
    let longest = if watch(changed.clone()) {
        KEEP_IN_TOUCH
    } else {
        UNWATCHED
    };
    let mut pause = Duration::ZERO;
    loop {
        let mut news = Vec::new();
        tokio::select! {
            () = tokio::time::sleep(pause) => {}
            Some(()) = changes.recv() => {}
            Some(report) = reports.recv() => news.push(report),
        }
        while changes.try_recv().is_ok() {}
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
                .filter_map(|peer| Some((spki(&unhex_exact(&peer.link_key)?), peer.id.clone())))
                .collect();
            if let Ok(mut known) = shared.tls.known.keys.write() {
                *known = keys;
            }
        }
        states.retain(|id, _| peers.iter().any(|peer| &peer.id == id));
        status.retain(|id, _| peers.iter().any(|peer| &peer.id == id));

        let me = parental_links::this_id();
        let wanted = me.as_ref().filter(|_| !peers.is_empty());
        presence
            .keep(&shared.network, wanted, shared.port, now)
            .await;

        pause = longest.min(presence.idle(now));
        for peer in me.iter().flat_map(|_| &peers) {
            let state = states.entry(peer.id.clone()).or_default();
            let unix = unix_now();
            let out = wire::outgoing(me.as_deref().unwrap_or_default(), &peer.id, unix);
            if !state.busy && state.next_try.is_none_or(|at| at <= now) && due(state, &out, now) {
                state.busy = true;
                let (shared, peer) = (shared.clone(), peer.clone());
                tokio::spawn(async move {
                    let report = sync_with(&shared, &peer).await;
                    let _ = shared.reports.send(report);
                });
            }
            pause = pause.min(idle(state, out.next, now, unix));
        }
        // (a second at least: `after` and the clocks count in seconds)
        pause = pause.max(Duration::from_secs(1));
        write_status(&status, &mut written);
    }
}

#[cfg(test)]
#[path = "family_link_sync_tests.rs"]
mod tests;
