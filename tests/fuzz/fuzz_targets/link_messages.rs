// What a linked computer sends that root reads (sterenn-family-keys): a
// signed answer, and what a computer says of itself while linking. Reading
// them never panics, and what is kept is fit for a file name or a window
#![no_main]

use libfuzzer_sys::fuzz_target;
use sterenn_core::family_messages::{About, Received};
use sterenn_core::parental_links::valid_key;
use sterenn_core::parental_requests::valid_id;
use sterenn_core::parental_rules::valid_user;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Ok(answer) = Received::from_json(text) {
        assert!(valid_id(&answer.id) && valid_user(&answer.words.user));
        assert!(!answer.by.contains(char::is_control));
    }
    if let Some(about) = About::from_json(text) {
        assert!(valid_id(&about.id));
        assert!(valid_key(&about.link_key) && valid_key(&about.answer_key));
        assert!(!about.name.contains(char::is_control));
    }
});
