// The link service's control socket, for root only: linking two computers
// (family_pairing.rs). A JSON message a line:
//
//   {"op": "find"} -> {"op": "found", "list": [{"session", "name"}]}
//       the computers showing a code now (_sterenn-pair._tcp)
//   {"op": "join", "session": <hex>} -> {"op": "peer"} | {"error": ...}
//   {"op": "show", "name": <name>, "session": <hex>} -> {"op": "peer"}
//       announces the code showing here; one unknown computer may connect
//   {"op": "bye", "id": <link id>, "link_key": <hex>} -> {"op": "told"}
//       tells a computer just unlinked, when it can be reached now
// Then the run's {"data": <hex>} lines, both ways, until the socket closes

use std::net::SocketAddr;
use std::os::unix::fs::MetadataExt;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpStream, UnixListener, UnixStream};

use super::{PairStream, Shared, locked};
use crate::family_link_avahi::PAIR_TYPE;
use crate::family_link_wire::{read_frame, write_frame};

/// How long the search for a computer showing a code lasts, then the one
/// for where each is, and how many at most
const FIND_FOR: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 3 });
const PLACE_FOR: Duration = Duration::from_secs(5);
const MOST_FOUND: usize = 16;
/// A code shows 10 minutes; a little more here, root ends it first
const SHOW_FOR: Duration = Duration::from_secs(11 * 60);

pub async fn serve(shared: Arc<Shared>, path: &'static str) {
    let path = sterenn_core::host::file(path);
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("No control socket, no linking: {error}");
            return;
        }
    };
    let own = std::fs::metadata(&path).map(|socket| socket.uid()).ok();
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        };
        // Root only, or this service's own account (whose folder it is)
        let from = stream.peer_cred().map(|cred| cred.uid()).ok();
        if from != Some(0) && from != own {
            continue;
        }
        let shared = shared.clone();
        tokio::spawn(async move {
            if let Err(error) = handle(&shared, stream).await {
                eprintln!("Linking: {error}");
            }
            stop_showing(&shared);
        });
    }
}

fn stop_showing(shared: &Shared) {
    shared.tls.known.pairing.store(false, Ordering::SeqCst);
    *locked(&shared.pairing) = None;
}

async fn say(writer: &mut OwnedWriteHalf, message: &Value) -> std::io::Result<()> {
    writer.write_all(format!("{message}\n").as_bytes()).await
}

fn session(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|session| session.len() == 32 && session.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_owned)
}

async fn handle(shared: &Shared, stream: UnixStream) -> std::io::Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let message: Value = serde_json::from_str(&line).unwrap_or_default();
        match message["op"].as_str() {
            Some("find") => {
                let list = find(shared).await;
                say(&mut writer, &json!({"op": "found", "list": list})).await?;
            }
            Some("join") => {
                let known = session(&message["session"]).and_then(|id| {
                    let address = locked(&shared.found).get(&id).copied()?;
                    Some((id, address))
                });
                let Some((id, address)) = known else {
                    return say(&mut writer, &json!({"error": "no such run"})).await;
                };
                let Some(stream) = join(shared, address, &id).await else {
                    return say(&mut writer, &json!({"error": "unreachable"})).await;
                };
                say(&mut writer, &json!({"op": "peer"})).await?;
                return relay(lines, writer, stream).await;
            }
            Some("show") => {
                let (Some(id), Some(name)) = (
                    session(&message["session"]),
                    message["name"]
                        .as_str()
                        .and_then(sterenn_core::parental_requests::clean_name),
                ) else {
                    return say(&mut writer, &json!({"error": "no run"})).await;
                };
                return show(shared, lines, writer, &id, &name).await;
            }
            Some("bye") => {
                let told = crate::family_link_sync::goodbye(
                    shared,
                    message["id"].as_str().unwrap_or_default(),
                    message["link_key"].as_str().unwrap_or_default(),
                )
                .await;
                let reply = if told { "told" } else { "away" };
                return say(&mut writer, &json!({"op": reply})).await;
            }
            _ => return say(&mut writer, &json!({"error": "not understood"})).await,
        }
    }
    Ok(())
}

/// The run's id, in a TXT record "s=<hex>"
fn session_in(txt: &[Vec<u8>]) -> Option<String> {
    txt.iter()
        .find_map(|record| record.strip_prefix(b"s="))
        .and_then(|id| std::str::from_utf8(id).ok())
        .and_then(|id| session(&json!(id)))
}

/// The computers showing a code, each with its run's id: kept for "join"
async fn find(shared: &Shared) -> Vec<Value> {
    let names = shared.network.browse(PAIR_TYPE, FIND_FOR).await;
    // All at once: one that does not answer does not keep the others
    let places = names.into_iter().take(MOST_FOUND).map(async |name| {
        let place = shared.network.resolve(&name, PAIR_TYPE);
        let service = tokio::time::timeout(PLACE_FOR, place).await.ok()??;
        Some((session_in(&service.txt)?, name, service.address))
    });
    let list: Vec<(String, String, SocketAddr)> = futures_util::future::join_all(places)
        .await
        .into_iter()
        .flatten()
        .collect();
    *locked(&shared.found) = list
        .iter()
        .map(|(id, _, address)| (id.clone(), *address))
        .collect();
    list.iter()
        .map(|(id, name, _)| json!({"session": id, "name": name}))
        .collect()
}

async fn join(shared: &Shared, address: SocketAddr, id: &str) -> Option<PairStream> {
    let connector = shared.tls.connector(None).ok()?;
    let tcp = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(address))
        .await
        .ok()?
        .ok()?;
    let mut stream = tokio::time::timeout(
        Duration::from_secs(10),
        connector.connect(crate::family_link_tls::server_name(), tcp),
    )
    .await
    .ok()?
    .ok()?;
    write_frame(&mut stream, &json!({"t": "pair", "session": id}))
        .await
        .ok()?;
    Some(tokio_rustls::TlsStream::Client(stream))
}

async fn show(
    shared: &Shared,
    mut lines: Lines<BufReader<OwnedReadHalf>>,
    mut writer: OwnedWriteHalf,
    id: &str,
    name: &str,
) -> std::io::Result<()> {
    let (sender, receiver) = tokio::sync::oneshot::channel();
    *locked(&shared.pairing) = Some((id.to_owned(), sender));
    shared.tls.known.pairing.store(true, Ordering::SeqCst);
    let txt = vec![format!("s={id}").into_bytes()];
    let announced = shared
        .network
        .announce(name, PAIR_TYPE, shared.port, txt)
        .await
        .ok();
    // Waits for the other computer, or for root to give up
    let stream = tokio::select! {
        stream = tokio::time::timeout(SHOW_FOR, receiver) => stream.ok().and_then(Result::ok),
        _ = lines.next_line() => None,
    };
    stop_showing(shared);
    if let Some(announced) = announced {
        announced.remove().await;
    }
    let Some(stream) = stream else {
        return Ok(());
    };
    say(&mut writer, &json!({"op": "peer"})).await?;
    relay(lines, writer, stream).await
}

/// The run's messages, both ways, until either side ends
async fn relay(
    mut lines: Lines<BufReader<OwnedReadHalf>>,
    mut writer: OwnedWriteHalf,
    stream: PairStream,
) -> std::io::Result<()> {
    let (mut from_peer, mut to_peer) = tokio::io::split(stream);
    // Read on a task of its own: a message half read is never dropped
    let (frames, mut received) = tokio::sync::mpsc::channel::<String>(4);
    let reading = tokio::spawn(async move {
        while let Ok(Ok(frame)) =
            tokio::time::timeout(Duration::from_secs(60), read_frame(&mut from_peer)).await
        {
            let Some(data) = frame["data"].as_str().filter(|_| frame["t"] == "data") else {
                break;
            };
            if frames.send(data.to_owned()).await.is_err() {
                break;
            }
        }
    });
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else {
                    break;
                };
                let message: Value = serde_json::from_str(&line).unwrap_or_default();
                let Some(data) = message["data"].as_str() else {
                    break;
                };
                write_frame(&mut to_peer, &json!({"t": "data", "data": data})).await?;
            }
            data = received.recv() => {
                let Some(data) = data else {
                    break;
                };
                say(&mut writer, &json!({"data": data})).await?;
            }
        }
    }
    reading.abort();
    let _ = to_peer.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_s_id_is_32_hex_digits() {
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(session(&json!(id)).as_deref(), Some(id));
        assert_eq!(session(&json!(&id[1..])), None);
        assert_eq!(session(&json!(id.replace('0', "g"))), None);
        assert_eq!(session(&json!(7)), None);
        let txt = |records: &[&str]| -> Vec<Vec<u8>> {
            records.iter().map(|r| r.as_bytes().to_vec()).collect()
        };
        assert_eq!(
            session_in(&txt(&["v=1", &format!("s={id}")])).as_deref(),
            Some(id)
        );
        assert_eq!(session_in(&txt(&["v=1"])), None);
        assert_eq!(session_in(&txt(&["s=../x"])), None);
    }
}
