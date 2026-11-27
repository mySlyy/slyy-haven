#![no_main]
use haven_core::anthropic::StreamMapper;
use haven_core::sse::Reader;
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let mut r = Reader::new(Cursor::new(data));
    let mut m = StreamMapper::default();
    while let Ok(Some(ev)) = r.next_event() {
        let _ = m.feed(&ev);
    }
});
