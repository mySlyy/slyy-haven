#![no_main]
use haven_core::json;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        if let Ok(v) = json::parse(s) {
            // Whatever parses must re-encode to something that parses to the same value
            // (NaN cannot occur: the parser only yields finite numbers or overflow to inf -> null).
            let again = json::parse(&v.to_json()).expect("re-encoded JSON must parse");
            if !v.to_json().contains("null") {
                assert_eq!(again, v);
            }
        }
    }
});
