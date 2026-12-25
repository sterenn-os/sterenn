// The keys of the linked computers, as root (sterenn-family-keys), started
// by sterenn-parental-helper and sterenn-family-link-apply.service:
//
//   link            links this computer with another one, with a code,
//                   talking with the window on stdin and stdout
//   unlink <id>     forgets a linked computer, prints how many stay, tells it
//   answer <link id> <request id> <user> <kind> <name> <answer> <by>
//                   signs an answer to another computer's request ("-" for
//                   the name: the first line of the standard input)
//   undo <request id>   takes back an answer not delivered yet
//   apply           checks and applies the answers received
//
// The answer key never leaves this computer, readable by root only.

mod family_answers;
mod family_cpace;
mod family_pairing;

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use sterenn_core::family_messages::{hex, unhex, unhex_exact};
use sterenn_core::host;
use sterenn_core::parental_links::{self, Peer};
use sterenn_core::parental_requests;
use sterenn_core::state_files;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(command(&args));
}

fn command(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("link") if args.len() == 1 => family_pairing::link(),
        Some("unlink") if args.len() == 2 => unlink(&args[1]),
        Some("answer") if args.len() == 8 => {
            let mut words = args[1..].to_vec();
            words[4] = parental_requests::given(&words[4]);
            family_answers::sign(&words)
        }
        Some("undo") if args.len() == 2 => family_answers::undo(&args[1]),
        Some("apply") if args.len() == 1 => family_answers::apply(),
        _ => {
            eprintln!(
                "Usage: sterenn-family-keys link | unlink <id> | answer <link id> <request id> <user> <kind> <name> <answer> <by> | undo <request id> | apply"
            );
            2
        }
    }
}

/// Random bytes, from the kernel
fn random<const N: usize>() -> [u8; N] {
    use std::io::Read;
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .expect("the kernel's random bytes");
    bytes
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

/// The id of a group, from the system's list
fn gid(group: &str) -> Option<u32> {
    let output = host::program("getent")
        .args(["group", group])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout)
        .split(':')
        .nth(2)?
        .parse()
        .ok()
}

/// A file of a folder that the link service writes too, `largest` bytes at
/// most: a plain file alone, neither what a link leads to nor a pipe that
/// would keep root waiting
fn read_shared(path: &Path, largest: u64) -> Option<String> {
    use std::io::Read;
    const O_NOFOLLOW: i32 = 0o400_000;
    const O_NONBLOCK: i32 = 0o4_000;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
        .open(path)
        .ok()?;
    let about = file.metadata().ok()?;
    if !about.is_file() || about.len() > largest {
        return None;
    }
    let mut text = String::new();
    file.take(largest).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Writes a file all at once, with this mode and group (None: root's)
fn write_file(path: &Path, text: &str, mode: u32, group: Option<&str>) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    std::fs::create_dir_all(dir)?;
    // A new name each time: the link service may write in send/ too, and
    // create_new never follows a link left there
    let tmp = dir.join(format!(".{}.tmp", hex(&random::<8>())));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)?;
    file.write_all(text.as_bytes())?;
    let group = match group {
        Some(name) => Some(gid(name).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, format!("no group {name}"))
        })?),
        None => None,
    };
    if let Err(error) = host::fchown(&file, Some(0), group.or(Some(0))) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error);
    }
    file.set_permissions(std::fs::Permissions::from_mode(mode))?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)
}

/// This computer's link id, made the first time
fn this_id() -> std::io::Result<String> {
    if let Some(id) = parental_links::this_id() {
        return Ok(id);
    }
    let id = hex(&random::<8>());
    write_file(&parental_links::path("id"), &format!("{id}\n"), 0o644, None)?;
    Ok(id)
}

/// The key that signs this computer's answers, made the first time
fn answer_key() -> std::io::Result<SigningKey> {
    let path = parental_links::path("answer.key");
    // (a damaged one: the computers linked keep the old one, and drop the
    // answers signed with the new one until they are linked again)
    let there = sterenn_core::state_files::read_or_set_aside(&path, 1, |text| {
        unhex_exact::<32>(text.trim())
    });
    if let Some(seed) = there {
        return Ok(SigningKey::from_bytes(&seed));
    }
    let seed = random::<32>();
    write_file(&path, &format!("{}\n", hex(&seed)), 0o600, None)?;
    Ok(SigningKey::from_bytes(&seed))
}

/// A linked computer, as root keeps it
#[derive(Clone, Debug, PartialEq)]
struct Link {
    id: String,
    name: String,
    link_key: String,
    answer_key: String,
    linked: u64,
}

fn link_path(id: &str) -> PathBuf {
    parental_links::path("links").join(format!("{id}.json"))
}

fn load_link(id: &str) -> Option<Link> {
    if !parental_links::valid_id(id) {
        return None;
    }
    let value: Value = serde_json::from_str(&std::fs::read_to_string(link_path(id)).ok()?).ok()?;
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    Some(Link {
        id: text("id").filter(|read| read == id)?,
        name: text("name")?,
        link_key: text("link_key").filter(|key| parental_links::valid_key(key))?,
        answer_key: text("answer_key").filter(|key| parental_links::valid_key(key))?,
        linked: value["linked"].as_u64().unwrap_or(0),
    })
}

fn links() -> Vec<Link> {
    let mut links: Vec<Link> = std::fs::read_dir(parental_links::path("links"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|file| {
            let name = file.file_name().to_string_lossy().into_owned();
            load_link(name.strip_suffix(".json")?)
        })
        .collect();
    links.sort_by_key(|link| link.linked);
    links
}

/// Keeps a linked computer, and tells the link service
fn save_link(link: &Link) -> std::io::Result<()> {
    let dir = parental_links::path("links");
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    let text = json!({
        "id": link.id,
        "name": link.name,
        "link_key": link.link_key,
        "answer_key": link.answer_key,
        "linked": link.linked,
    });
    let path = link_path(&link.id);
    let text = state_files::with_unknown_keys(&path, text).to_string();
    write_file(&path, &text, 0o600, None)?;
    write_peers()
}

/// The list the link service reads: who it may talk to
fn write_peers() -> std::io::Result<()> {
    let peers: Vec<Peer> = links()
        .into_iter()
        .map(|link| Peer {
            id: link.id,
            name: link.name,
            link_key: link.link_key,
        })
        .collect();
    write_file(
        &parental_links::path("peers.json"),
        &parental_links::peers_json(&peers),
        0o644,
        None,
    )
}

fn unlink(id: &str) -> i32 {
    if !parental_links::valid_id(id) {
        eprintln!("Not a link id: {id}");
        return 2;
    }
    let link = load_link(id);
    if let Err(error) = forget(id) {
        eprintln!("Could not forget {id}: {error}");
        return 1;
    }
    println!("{}", links().len());
    if let Some(link) = link {
        family_pairing::tell_unlinked(&link);
    }
    0
}

/// Removes a computer's keys, what it sent and what waited for it
fn forget(id: &str) -> std::io::Result<()> {
    match std::fs::remove_file(link_path(id)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let _ = std::fs::remove_file(parental_links::path("remote").join(format!("{id}.json")));
    for file in std::fs::read_dir(parental_links::path("send"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
    {
        if file
            .file_name()
            .to_string_lossy()
            .starts_with(&format!("{id}-"))
        {
            let _ = std::fs::remove_file(file.path());
        }
    }
    write_peers()
}

#[cfg(test)]
#[path = "family_keys_tests.rs"]
mod tests;
