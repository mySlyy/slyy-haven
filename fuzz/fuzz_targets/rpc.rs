#![no_main]
use haven_core::rpc;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut r = std::io::Cursor::new(data);
    let mut buf = Vec::new();
    while let Ok(Some(line)) = rpc::read_message(&mut r, &mut buf) {
        let _ = rpc::parse_request(&line);
    }
});
