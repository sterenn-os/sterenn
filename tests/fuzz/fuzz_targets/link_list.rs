// A list of children another linked computer sent (sterenn-family-link):
// reading it never panics, and a list read here reads the same once
// written again
#![no_main]

use libfuzzer_sys::fuzz_target;
use sterenn_core::parental_links::List;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Some(list) = List::from_json(text) {
        let again = List::from_json(&list.to_json()).expect("a list written here reads");
        assert_eq!(again.to_json(), list.to_json());
    }
});
