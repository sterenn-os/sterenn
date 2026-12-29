// What a browser's extension sends to the downloads' engine
// (downloads_browsers.rs), as its gate reads it (downloads_gate.rs).
// Whatever it says, a line of the list has a web link or none, a browser's
// own download is a file of a folder, and a line reads the same once
// written again
#![no_main]
#![allow(dead_code)]

// The engine, whose modules are beside it
include!("../../../build_files/first_steps/src/downloads_engine.rs");

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    // Messages, one a line, each after its length. From "!" on the first
    // line: the bytes as they are
    let sent = match data.strip_prefix(b"!") {
        Some(raw) => raw.to_vec(),
        None => data
            .split(|byte| *byte == b'\n')
            .flat_map(|line| [&u32::try_from(line.len()).unwrap().to_ne_bytes(), line].concat())
            .collect(),
    };
    // No folder: a file handed over is refused before its site is asked,
    // and nothing is written
    let nowhere = std::path::Path::new("/nonexistent/downloads");
    let mut engine = Engine::load(nowhere, nowhere);
    engine.settings.private = true;
    let shared = Arc::new(Shared::new(engine));
    let (_browser, writer) = UnixStream::pair().unwrap();
    let _ = writer.set_nonblocking(true);
    let writer = Arc::new(std::sync::Mutex::new(writer));
    let mut takes = std::collections::VecDeque::new();
    let mut sent = sent.as_slice();
    while let Some(message) = downloads_gate::read_message(&mut sent) {
        downloads_browsers::heard(
            &shared,
            &writer,
            "org.mozilla.firefox",
            &message,
            &mut takes,
            true,
        );
    }
    // (a file handed over has a thread of its own)
    while Arc::strong_count(&shared) > 1 {
        std::thread::yield_now();
    }
    for item in &shared.lock().items {
        assert!(item.link.is_empty() || list::is_web_link(&item.link));
        assert!(!item.mirror || item.folder.is_absolute() && !item.name.contains(['/', '\n']));
        let read = list::Item::from_json(&item.to_json(false));
        assert_eq!(read.as_ref(), Some(item));
    }
});
