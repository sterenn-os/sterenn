// What the link service reads from a linked computer (family_link_wire.rs):
// the frames, then the list and the answers it keeps for the parents'
// windows and for root. Whatever that computer sends, only its own list and
// answers of a size and in a number that root reads are kept
#![no_main]
#![allow(dead_code)]

#[path = "../../../build_files/first_steps/src/family_link_wire.rs"]
mod family_link_wire;

use family_link_wire::{Outgoing, exchange};
use sterenn_core::host::Host;
use sterenn_core::parental_links::{self, LARGEST_ANSWER, List, MOST_ANSWERS, valid_id};

const ME: &str = "fedcba9876543210";
const PEER: &str = "0123456789abcdef";

fn frame(message: &[u8]) -> Vec<u8> {
    [
        &u32::try_from(message.len()).unwrap().to_be_bytes(),
        message,
    ]
    .concat()
}

/// The names in a folder of the service, which is emptied
fn kept(folder: &str) -> Vec<(String, u64, String)> {
    std::fs::read_dir(parental_links::path(folder))
        .unwrap()
        .flatten()
        .map(|file| {
            let text = std::fs::read_to_string(file.path()).unwrap();
            let size = file.metadata().unwrap().len();
            std::fs::remove_file(file.path()).unwrap();
            (file.file_name().into_string().unwrap(), size, text)
        })
        .collect()
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    thread_local! {
        static HOST: Host = {
            let host = Host::new("fuzz-link-exchange");
            for folder in ["remote", "inbox"] {
                std::fs::create_dir_all(parental_links::path(folder)).unwrap();
            }
            host
        };
        static RUNTIME: tokio::runtime::Runtime =
            tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
    }
    // Messages, one a line, each after its length and after a right hello.
    // From "!" on the first line: the bytes as they are
    let sent = match data.strip_prefix(b"!") {
        Some(raw) => raw.to_vec(),
        None => {
            let hello = format!(r#"{{"t": "hello", "v": 1, "id": "{PEER}", "name": "Office"}}"#);
            std::iter::once(hello.as_bytes())
                .chain(data.split(|byte| *byte == b'\n'))
                .flat_map(frame)
                .collect()
        }
    };
    HOST.with(|_| {
        let stream = tokio::io::join(sent.as_slice(), tokio::io::sink());
        let done = RUNTIME
            .with(|runtime| runtime.block_on(exchange(stream, ME, PEER, Outgoing::default())));
        if let Ok(done) = done {
            assert!(
                !done
                    .name
                    .is_some_and(|name| name.contains(char::is_control))
            );
            assert!(done.acked.is_empty());
        }
        for (name, _, text) in kept("remote") {
            assert_eq!(name, format!("{PEER}.json"));
            assert_eq!(List::from_json(&text).unwrap().id, PEER);
        }
        let answers = kept("inbox");
        assert!(answers.len() <= MOST_ANSWERS);
        for (name, size, _) in answers {
            assert!(name.strip_suffix(".json").is_some_and(valid_id), "{name}");
            assert!(size <= LARGEST_ANSWER as u64);
        }
    });
});
