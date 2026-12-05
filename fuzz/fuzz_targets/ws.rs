#![no_main]
//! RACP link input from the network: WebSocket frames (fed in random
//! chunks) and the JSON in them, plus pairing codes.
use haven_core::{json, link, ws};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut d = ws::Decoder::new(64 * 1024);
    let (split, rest) = data.split_first().map_or((0, data), |(s, r)| (*s as usize, r));
    for chunk in rest.chunks(split.max(1)) {
        d.push(chunk);
        loop {
            match d.next_msg() {
                Ok(Some(ws::Msg::Text(t))) => {
                    if let Ok(v) = json::parse(&t) {
                        let _ = link::chat_delta("s1", &v);
                        let _ = link::remote_error(&v);
                    }
                }
                Ok(Some(_)) => {}
                Ok(None) | Err(_) => break,
            }
        }
    }
    if let Ok(s) = std::str::from_utf8(data) {
        let _ = link::parse_pairing(s, None, 0);
        let _ = link::parse_time(s);
    }
});
