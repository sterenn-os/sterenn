// The parental controls' files, as the service reads them as root: the
// rules, the requests a child sends, the time used and given, and the
// focus file in the child's home. Reading never panics, and what is read
// is written back the same.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sterenn_core::parental_requests::{self, Answer, Item, Requests};
use sterenn_core::parental_rules::{self, Now, Rules, Usage};
use sterenn_core::parental_verdict;

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    if let Some(rules) = Rules::from_json(text) {
        assert_eq!(Rules::from_json(&rules.to_json()), Some(rules));
    }
    if let Some(requests) = Requests::from_json(text) {
        assert_eq!(Requests::from_json(&requests.to_json()), Some(requests));
    }
    let usage = Usage::from_json(text);
    assert_eq!(Usage::from_json(&usage.to_json()), usage);
    parental_requests::blocked_from_json(text);
    parental_verdict::parse_extra(text);
    parental_rules::alive(text, i64::MAX);
    parental_rules::clean_app_id(text);
    parental_requests::clean_name(text);
    Answer::parse(text);
    if let Some(now) = Now::parse(text) {
        now.minute_in(u64::MAX);
    }
    let (kind, name) = text.split_once('\n').unwrap_or((text, ""));
    Item::new(kind, name);
});
