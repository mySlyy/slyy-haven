//! Makes pairing codes, as slyyd does (`pairing_code.rs` there). Written
//! apart from the reader in `src/code.rs`, so that each checks the other.

use haven_core::crypto::sha256;

fn hmac(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let pad = |x: u8| {
        let mut b = vec![x; 64];
        b.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        b
    };
    let inner = sha256(&[pad(0x36), msg.to_vec()].concat());
    sha256(&[pad(0x5c), inner.to_vec()].concat())
}

pub fn make(ip: [u8; 4], port: Option<u16>, secret: [u8; 7], spki: &[u8; 32]) -> String {
    let mut host = ip.map(|b| b.to_string()).join(".");
    let mut bits = format!("{:04b}", if port.is_some() { 5 } else { 4 });
    let mut put = |b: &[u8]| b.iter().for_each(|b| bits += &format!("{b:08b}"));
    put(&ip);
    if let Some(p) = port {
        host += &format!(":{p}");
        put(&p.to_be_bytes());
    }
    put(&secret);
    let tag = hmac(
        &secret,
        &[format!("slyy pairing 1 {host} ").as_bytes(), spki].concat(),
    );
    put(&tag[..7]);
    bits += &format!("{:04b}", tag[7] >> 4);
    // The check covers the 23 bytes with zeros where it will stand.
    let mut body = [0u8; 23];
    for (i, b) in bits.bytes().enumerate() {
        body[i / 8] |= (b - b'0') << (7 - i % 8);
    }
    let sum = sha256(&body);
    let sum = format!("{:08b}{:08b}", sum[0], sum[1]);
    bits += &sum[..if port.is_some() { 12 } else { 8 }];
    let letter = |c: &[u8]| {
        let i = c.iter().fold(0, |n, b| n * 2 + usize::from(b - b'0'));
        b"0123456789ABCDEFGHJKMNPQRSTVWXYZ"[i] as char
    };
    let letters: Vec<char> = bits.as_bytes().chunks(5).map(letter).collect();
    let groups: Vec<String> = letters.chunks(4).map(String::from_iter).collect();
    groups.join("-")
}
