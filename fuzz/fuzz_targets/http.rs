#![no_main]
use haven_core::http::{read_head, Body};
use libfuzzer_sys::fuzz_target;
use std::io::{BufReader, Cursor};

fuzz_target!(|data: &[u8]| {
    let mut r = BufReader::new(Cursor::new(data));
    if let Ok(head) = read_head(&mut r) {
        if let Ok(mut body) = Body::new(r, &head) {
            let _ = body.read_capped(1 << 20);
        }
    }
});
