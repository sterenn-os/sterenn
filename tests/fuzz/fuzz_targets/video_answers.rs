// What the video tool prints about a page, whose words are the site's: the
// formats and what they weigh, the list a video is in, why it gave up. A
// list holds only web links, and a title always gives a plain file name
#![no_main]
#![allow(dead_code)]

#[path = "../../../build_files/first_steps/src/downloads_files.rs"]
mod downloads_files;
#[path = "../../../build_files/first_steps/src/downloads_video_info.rs"]
mod downloads_video_info;

use downloads_video_info::{MOST_LIST, classify, formats, list_entries, name_for, sizes, top};
use serde_json::Value;
use sterenn_core::downloads_list::is_web_link;

fn named(title: &str) {
    let name = name_for(title, false);
    assert!(
        name.len() <= 255 && !name.starts_with('.') && !name.contains(['/', '\0', '\n']),
        "{title:?} gives {name:?}"
    );
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    classify(text, true);
    named(text);
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let formats = formats(&value);
    sizes(&formats);
    top(&formats);
    let (title, videos) = list_entries(&value);
    named(&title);
    assert!(videos.len() <= MOST_LIST && videos.iter().all(|video| is_web_link(&video.link)));
});
