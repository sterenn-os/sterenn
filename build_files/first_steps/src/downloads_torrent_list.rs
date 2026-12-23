// What a torrent's line holds besides a file's, shared by the engine
// (downloads_torrent.rs, which fills it) and the window (which shows it):
// how it reads in JSON, what a magnet link or a .torrent address says, and
// the limits a torrent is held to.

use serde_json::{Value, json};

/// A .torrent file, at most
pub const MOST_METAINFO: u64 = 10_000_000;
/// Files in a torrent, at most. The choice file by file up to MOST_CHOICE
pub const MOST_FILES: usize = 10_000;
pub const MOST_CHOICE: usize = 500;

/// What a torrent's line is doing, beyond its state (not kept)
pub mod step {
    /// A magnet link: the list of its files is on its way
    pub const LIST: &str = "list";
    /// Nobody answered yet
    pub const SOURCES: &str = "sources";
    /// No source online: it resumes by itself
    pub const NOSOURCE: &str = "nosource";
    /// After a restart, what is already here is checked
    pub const CHECK: &str = "check";
    /// At 100 %: the files are checked and moved (as a video's last step)
    pub const FINISH: &str = crate::downloads_list::step::FINISH;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Torrent {
    /// Its info hash in lower-case hex (40 characters, 64 for BitTorrent
    /// v2 alone): how Transmission knows it
    pub hash: String,
    /// Files in the torrent, and how many were chosen (0 until known)
    pub files: u32,
    pub chosen: u32,
    /// Several files: the line's name is a folder
    pub folder: bool,
    /// Bytes sent to others (only with "Also send torrent pieces")
    pub sent: u64,
    /// Computers sending pieces now, and the speed sent to others (not
    /// kept)
    pub sources: u32,
    pub sending: u64,
}

impl Torrent {
    pub fn to_json(&self, kept: bool) -> Value {
        let mut value = json!({
            "hash": self.hash,
            "files": self.files,
            "chosen": self.chosen,
            "folder": self.folder,
            "sent": self.sent,
        });
        if !kept {
            value["sources"] = json!(self.sources);
            value["sending"] = json!(self.sending);
        }
        value
    }

    pub fn from_json(value: &Value) -> Option<Torrent> {
        let number = |key: &str| value.get(key).and_then(Value::as_u64).unwrap_or(0);
        let count = |key: &str| number(key).min(MOST_FILES as u64) as u32;
        value.is_object().then(|| Torrent {
            hash: value
                .get("hash")
                .and_then(Value::as_str)
                .filter(|hash| is_hash(hash))
                .unwrap_or("")
                .to_owned(),
            files: count("files"),
            chosen: count("chosen"),
            folder: value.get("folder").and_then(Value::as_bool) == Some(true),
            sent: number("sent"),
            sources: number("sources").min(10_000) as u32,
            sending: number("sending"),
        })
    }
}

/// An info hash as Transmission writes it
pub fn is_hash(hash: &str) -> bool {
    matches!(hash.len(), 40 | 64)
        && hash
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn is_magnet(link: &str) -> bool {
    link.trim()
        .get(..8)
        .is_some_and(|start| start.eq_ignore_ascii_case("magnet:?"))
}

/// A web link to a .torrent file (its path ends so)
pub fn is_torrent_link(link: &str) -> bool {
    let link = link.trim();
    if !crate::downloads_list::is_web_link(link) {
        return false;
    }
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let path = rest.split(['?', '#']).next().unwrap_or("");
    path.contains('/') && path.to_ascii_lowercase().ends_with(".torrent")
}

/// A magnet link's parameters, decoded: (key, value)
fn magnet_params(link: &str) -> Vec<(String, String)> {
    let Some(query) = link.trim().get(8..) else {
        return Vec::new();
    };
    query
        .split('&')
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            Some((decode(key).to_ascii_lowercase(), decode(value)))
        })
        .collect()
}

/// %XX and "+" as a URL's query writes them
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        match bytes[at] {
            b'%' if at + 2 < bytes.len() => {
                if let (Some(high), Some(low)) = (hex(bytes[at + 1]), hex(bytes[at + 2])) {
                    out.push((high * 16 + low) as u8);
                    at += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            byte => out.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The info hash a magnet link names, in lower-case hex: "btih" (v1, hex
/// or base32) first, else "btmh" (v2, a SHA-256 multihash)
pub fn magnet_hash(link: &str) -> Option<String> {
    if !is_magnet(link) {
        return None;
    }
    let params = magnet_params(link);
    let topics = params
        .iter()
        .filter(|(key, _)| key == "xt" || key.starts_with("xt."));
    let mut v2 = None;
    for (_, topic) in topics {
        let topic = topic.to_ascii_lowercase();
        if let Some(hash) = topic.strip_prefix("urn:btih:") {
            if hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Some(hash.to_owned());
            }
            if hash.len() == 32 {
                return base32_hex(hash);
            }
        } else if let Some(hash) = topic.strip_prefix("urn:btmh:1220")
            && hash.len() == 64
            && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            v2 = Some(hash.to_owned());
        }
    }
    v2
}

/// RFC 4648 base32 (32 characters, 20 bytes) as lower-case hex
fn base32_hex(text: &str) -> Option<String> {
    let mut bits: u64 = 0;
    let mut count = 0;
    let mut hex = String::with_capacity(40);
    for byte in text.bytes() {
        let value = match byte {
            b'a'..=b'z' => byte - b'a',
            b'2'..=b'7' => byte - b'2' + 26,
            _ => return None,
        };
        bits = (bits << 5) | u64::from(value);
        count += 5;
        if count >= 8 {
            count -= 8;
            hex.push_str(&format!("{:02x}", (bits >> count) & 0xff));
        }
    }
    (hex.len() == 40).then_some(hex)
}

/// The name a magnet link gives (dn), for its line until the list of its
/// files arrives. "" without one
pub fn magnet_name(link: &str) -> String {
    magnet_params(link)
        .into_iter()
        .find(|(key, _)| key == "dn")
        .map(|(_, name)| {
            name.chars()
                .filter(|c| !c.is_control() && *c != '/')
                .take(200)
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "c9e15763f722f23e98a29decdfae341b98d53056";

    #[test]
    fn magnet_links() {
        let link = format!(
            "magnet:?xt=urn:btih:{}&dn=Big+Buck%20Bunny&tr=udp%3A%2F%2Fx",
            HASH.to_uppercase()
        );
        assert!(is_magnet(&link));
        assert_eq!(magnet_hash(&link).as_deref(), Some(HASH));
        assert_eq!(magnet_name(&link), "Big Buck Bunny");
        // The same hash in base32
        let base32 = "magnet:?xt=urn:btih:ZHQVOY7XELZD5GFCTXWN7LRUDOMNKMCW";
        assert_eq!(magnet_hash(base32).as_deref(), Some(HASH));
        // BitTorrent v2 alone, and a hybrid (v1 first)
        let v2 = format!("magnet:?xt=urn:btmh:1220{}", "ab".repeat(32));
        assert_eq!(magnet_hash(&v2), Some("ab".repeat(32)));
        let hybrid = format!("{v2}&xt=urn:btih:{HASH}");
        assert_eq!(magnet_hash(&hybrid).as_deref(), Some(HASH));
        // Not a magnet link, no hash, a damaged one, a name with a slash
        assert!(magnet_hash("https://example.org/a.torrent").is_none());
        assert!(magnet_hash("magnet:?dn=nothing").is_none());
        assert!(magnet_hash("magnet:?xt=urn:btih:12345").is_none());
        assert_eq!(magnet_name("magnet:?dn=a%2Fb%0A%zz"), "ab%zz");
        assert!(!is_magnet("https://example.org/magnet:?") && !is_magnet("magnet:"));
        // A % too near the end stays as it is
        assert_eq!(decode("50%"), "50%");
        assert_eq!(decode("a%4"), "a%4");
        assert_eq!(decode("a%41"), "aA");
        assert_eq!(magnet_name("magnet:?xt=urn:btih:x"), "");
    }

    #[test]
    fn torrent_links() {
        assert!(is_torrent_link(
            "https://example.org/files/linux.iso.torrent"
        ));
        assert!(is_torrent_link("https://example.org/a/B.TORRENT?key=1"));
        assert!(!is_torrent_link("https://example.org/torrent"));
        assert!(!is_torrent_link("https://example.torrent"));
        assert!(!is_torrent_link("file:///tmp/a.torrent"));
        assert!(!is_torrent_link("magnet:?xt=urn:btih:x"));
    }

    #[test]
    fn lines_read_back() {
        let torrent = Torrent {
            hash: HASH.into(),
            files: 12,
            chosen: 4,
            folder: true,
            sent: 310,
            sources: 23,
            sending: 85,
        };
        assert_eq!(
            Torrent::from_json(&torrent.to_json(false)),
            Some(torrent.clone())
        );
        let kept = Torrent::from_json(&torrent.to_json(true)).unwrap();
        assert_eq!((kept.sources, kept.sending, kept.sent), (0, 0, 310));
        // A hash that is not one is left out, the counts are bounded
        let read = Torrent::from_json(&json!({"hash": "../x", "files": 1_000_000})).unwrap();
        assert_eq!((read.hash.as_str(), read.files), ("", MOST_FILES as u32));
        assert!(Torrent::from_json(&json!("x")).is_none());
        assert!(is_hash(HASH) && !is_hash(&HASH.to_uppercase()));
    }
}
