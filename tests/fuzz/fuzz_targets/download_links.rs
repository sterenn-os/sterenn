// The links web pages and browsers hand to Downloads, and the engine's
// list of downloads: reading them never panics
#![no_main]

use libfuzzer_sys::fuzz_target;
use serde_json::Value;
use sterenn_core::downloads_list::{self, Item, Settings};
use sterenn_core::downloads_torrent_list::{self, Torrent};

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    downloads_list::site(text);
    downloads_list::is_web_link(text);
    downloads_list::is_program(text);
    let (name, mime) = text.split_once('\n').unwrap_or((text, ""));
    downloads_list::kind(name, mime);
    downloads_torrent_list::is_magnet(text);
    downloads_torrent_list::is_torrent_link(text);
    downloads_torrent_list::magnet_hash(text);
    downloads_torrent_list::magnet_name(text);
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        if let Some(item) = Item::from_json(&value) {
            item.site();
            item.kind();
        }
        Settings::from_json(&value);
        Torrent::from_json(&value);
    }
});
