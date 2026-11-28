#![no_main]
use haven_core::sse::Reader;
use libfuzzer_sys::fuzz_target;
use std::io::Cursor;

fuzz_target!(|data: &[u8]| {
    let mut r = Reader::new(Cursor::new(data));
    while let Ok(Some(_ev)) = r.next_event() {}
});
