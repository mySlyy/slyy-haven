#![no_main]
use haven_core::grants::Store;
use libfuzzer_sys::fuzz_target;

// The grants file is local state an attacker on the box could tamper with.
fuzz_target!(|data: &[u8]| {
    if let Ok(s) = std::str::from_utf8(data) {
        if let Ok(store) = Store::from_json(s) {
            let again = Store::from_json(&store.to_json()).expect("re-encoded grants must parse");
            assert_eq!(again, store);
        }
    }
});
