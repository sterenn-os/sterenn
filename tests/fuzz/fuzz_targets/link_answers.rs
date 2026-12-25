// What root does with an answer of a linked computer before it applies it
// (family_answers.rs): as it came, then signed with the key of that
// computer, since random bytes never carry a good signature. An answer that
// passes is for this computer, from that one, of these days, and its words
// are fit for the parental service: its command line, and the one line of
// its standard input
#![no_main]
#![allow(dead_code)]

include!("../../../build_files/first_steps/src/family_keys.rs");

use ed25519_dalek::Signer;
use family_answers::{Clock, check};
use sterenn_core::parental_requests::valid_id;
use sterenn_core::parental_rules::valid_user;

const ME: &str = "fedcba9876543210";
const OFFICE: &str = "0123456789abcdef";
const DAY: u64 = 24 * 3600;
const NOW: u64 = 1_800_000_000;

/// A computer with Office linked, and the key Office signs with
fn linked() -> (host::Host, SigningKey) {
    let host = host::Host::new("fuzz-link-answers");
    let key = SigningKey::from_bytes(&[7; 32]);
    let link = json!({"v": 1, "id": OFFICE, "name": "Office", "link_key": "ab".repeat(32),
        "answer_key": hex(key.verifying_key().as_bytes()), "linked": 1});
    host.write(
        &format!("{}/links/{OFFICE}.json", parental_links::DIR),
        &link.to_string(),
    );
    (host, key)
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    thread_local! {
        static LINKED: (host::Host, SigningKey) = linked();
    }
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let clock = Clock {
        now: NOW,
        midnight: NOW - DAY / 2,
    };
    LINKED.with(|(_, key)| {
        assert!(check(text, ME, clock).is_err(), "signed by no one");
        let covered = [b"sterenn-family-link answer 1\n", text.as_bytes()].concat();
        let signature = hex(&key.sign(&covered).to_bytes());
        let signed = json!({"peer": OFFICE, "signed": {"body": text, "sig": signature}});
        if let Ok(answer) = check(&signed.to_string(), ME, clock) {
            assert!(answer.to == ME && answer.from == OFFICE);
            assert!(answer.unix + 7 * DAY >= NOW && answer.unix <= NOW + DAY);
            assert!(valid_id(&answer.id) && valid_user(&answer.words.user));
            let item = &answer.words.item;
            let [kind, name] = item.args();
            assert_eq!(name, "-", "the name is for the standard input");
            let line = item.line();
            let name = line.strip_suffix('\n').expect("a whole line");
            for word in [&kind, name] {
                assert!(
                    !word.is_empty() && !word.starts_with('-') && !word.contains(char::is_control)
                );
            }
        }
    });
});
