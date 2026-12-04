#![no_main]
use haven_core::http::read_head;
use libfuzzer_sys::fuzz_target;
use std::io::{BufReader, Cursor};

fuzz_target!(|data: &[u8]| {
    let _ = read_head(&mut BufReader::new(Cursor::new(data)));
});
