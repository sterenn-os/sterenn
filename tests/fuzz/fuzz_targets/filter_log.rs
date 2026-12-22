// The names a child's browser asked the filter for (its dnsmasq log), and
// the sites a parent types: reading them never panics, and a site always
// belongs to its own base site
#![no_main]

use std::collections::BTreeSet;

use libfuzzer_sys::fuzz_target;
use sterenn_core::parental_sites::{asked_for, base, queries, refused_site, site, under};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let asked = queries(text);
    let mut reachable = BTreeSet::new();
    for line in text.lines().take(16) {
        if let Some(name) = site(line) {
            assert!(under(&name, &base(&name)), "{name} outside {}", base(&name));
            reachable.insert(name);
        }
    }
    asked_for(&asked, &reachable);
    for (_, name) in asked.iter().take(16) {
        refused_site(name, &reachable);
    }
});
