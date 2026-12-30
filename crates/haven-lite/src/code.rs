//! The pairing code a person types or pastes (proposal: hub ADR 0019).
//!
//! ```text
//! 7KQF-M2XT-93VA-0C5E-...       groups of four, 32 characters (36 with a port)
//!
//! bits   4  version: 4 = port 443, 5 = the port follows
//!       32  IPv4 address
//!      (16  port, version 5 only)
//!       56  one-time secret
//!       60  tag
//!    8/12   check, finds typing errors before anything is sent
//! ```
//!
//! The tag is HMAC-SHA256 with the secret as key over the address and the
//! SHA-256 of the DART's public key. The DART and the person's code are the
//! only places that know the secret, so nobody between them can offer another
//! key that fits; Haven refuses such a key before it sends anything. A server
//! whose key fits gets the secret as the single-use pairing token.

use crate::os;
use crate::prelude::*;

/// The letters of Crockford's base 32: no I, L, O or U.
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub struct Code {
    /// `a.b.c.d` or `a.b.c.d:port`.
    pub host: Text,
    pub secret: [u8; 7],
    tag: u64,
}

fn value(c: u8) -> Option<u8> {
    let c = match c.to_ascii_uppercase() {
        b'O' => b'0',
        b'I' | b'L' => b'1',
        c => c,
    };
    LETTERS.iter().position(|l| *l == c).map(|i| i as u8)
}

/// Cuts `n` bits off the top of `bits`, of which `left` remain.
fn cut(bits: &[u8], at: &mut usize, n: usize) -> u64 {
    let mut v = 0;
    for i in *at..*at + n {
        v = v << 1 | u64::from(bits[i / 8] >> (7 - i % 8) & 1);
    }
    *at += n;
    v
}

impl Code {
    pub fn parse(text: &str) -> Option<Code> {
        let mut bits = [0u8; 23];
        let mut n = 0;
        for c in text.trim_ascii().bytes() {
            if matches!(c, b'-' | b' ') {
                continue;
            }
            let v = value(c)?;
            if n == 36 {
                return None;
            }
            for b in 0..5 {
                let at = n * 5 + b;
                bits[at / 8] |= (v >> (4 - b) & 1) << (7 - at % 8);
            }
            n += 1;
        }
        let mut at = 0;
        let (port, check) = match (cut(&bits, &mut at, 4), n) {
            (4, 32) => (false, 8),
            (5, 36) => (true, 12),
            _ => return None,
        };
        let mut host = Text::new();
        for i in 0..4 {
            if i > 0 {
                host.push('.');
            }
            host.push_str(&int(cut(&bits, &mut at, 8) as i64));
        }
        if port {
            host.push(':');
            host.push_str(&int(cut(&bits, &mut at, 16) as i64));
        }
        let mut secret = [0; 7];
        for b in &mut secret {
            *b = cut(&bits, &mut at, 8) as u8;
        }
        let tag = cut(&bits, &mut at, 60);
        // The check covers everything before it, with the rest zero.
        let end = at;
        let given = cut(&bits, &mut at, check);
        let mut body = bits;
        for i in end..body.len() * 8 {
            body[i / 8] &= !(0x80 >> (i % 8));
        }
        let sum = cut(&os::sha256(&body), &mut 0, check);
        (sum == given).then_some(Code { host, secret, tag })
    }

    /// Whether the server with this key is the one the code was made by.
    pub fn is_from(&self, spki: &[u8; 32]) -> bool {
        let said = cat(&["slyy pairing 1 ", &self.host, " "]);
        let mut said = said.as_bytes().to_vec();
        said.extend_from_slice(spki);
        cut(&os::hmac(&self.secret, &said), &mut 0, 60) == self.tag
    }

    /// The single-use pairing token slyyd expects on the upgrade.
    pub fn token(&self) -> Text {
        cat(&["ppt1.", &hex(&self.secret)])
    }
}

pub fn hex(b: &[u8]) -> Text {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = Text::new();
    for x in b {
        s.push(D[usize::from(x >> 4)] as char);
        s.push(D[usize::from(x & 15)] as char);
    }
    s
}

/// 32 bytes from 64 hexadecimal digits.
pub fn unhex(s: &str) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    let digits = s.as_bytes();
    if digits.len() != 64 {
        return None;
    }
    for (i, c) in digits.iter().enumerate() {
        out[i / 2] = out[i / 2] << 4 | (*c as char).to_digit(16)? as u8;
    }
    Some(out)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 with padding.
pub fn b64(b: &[u8]) -> Text {
    let mut s = Text::new();
    for c in b.chunks(3) {
        let n = c.iter().fold(0, |n, x| n << 8 | u32::from(*x)) << (8 * (3 - c.len()));
        for i in 0..4 {
            s.push(match i <= c.len() {
                true => B64[(n >> (18 - 6 * i) & 63) as usize] as char,
                false => '=',
            });
        }
    }
    s
}

/// The 32 bytes of a stored pin.
pub fn unb64(s: &str) -> Option<[u8; 32]> {
    let mut out = [0u8; 33];
    let digits = s.strip_suffix('=').filter(|d| d.len() == 43)?;
    for (i, c) in digits.bytes().enumerate() {
        let v = B64.iter().position(|l| *l == c)?;
        for b in 0..6 {
            let at = i * 6 + b;
            out[at / 8] |= ((v >> (5 - b) & 1) as u8) << (7 - at % 8);
        }
    }
    let (pin, rest) = out.split_first_chunk()?;
    (rest == [0]).then_some(*pin)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maker::make;

    const SPKI: [u8; 32] = [9; 32];

    #[test]
    fn a_code_names_the_server_and_its_key() {
        for (port, host, len) in [(None, "10.0.0.7", 39), (Some(8443), "10.0.0.7:8443", 44)] {
            let text = make([10, 0, 0, 7], port, [1, 2, 3, 4, 5, 6, 255], &SPKI);
            assert_eq!(text.len(), len, "{text}");
            let c = Code::parse(&text).unwrap();
            assert_eq!(c.host, host);
            assert_eq!(c.token(), "ppt1.010203040506ff");
            assert!(c.is_from(&SPKI));
            let mut other = SPKI;
            other[31] ^= 1;
            assert!(!c.is_from(&other));
            // Typed by hand: any case, spaces, and letters that look alike.
            let typed = text.to_lowercase().replace('-', " ").replace('0', "o");
            assert!(Code::parse(&typed.replace('1', "l")) == Some(c));
        }
    }

    #[test]
    fn the_tag_covers_the_address() {
        let a = make([10, 0, 0, 7], None, [1; 7], &SPKI);
        let mut c = Code::parse(&a).unwrap();
        c.host = "10.0.0.8".own();
        assert!(!c.is_from(&SPKI));
    }

    #[test]
    fn typing_errors_are_found() {
        for port in [None, Some(8443)] {
            let good = make([192, 168, 1, 20], port, [7; 7], &SPKI).replace('-', "");
            let mut missed = 0;
            for i in 0..good.len() {
                for l in LETTERS {
                    let mut t = good.clone().into_bytes();
                    if t[i] != *l {
                        t[i] = *l;
                        missed += u32::from(Code::parse(str::from_utf8(&t).unwrap()).is_some());
                    }
                }
            }
            // One in 256 can fit by chance; it is refused at the key then.
            assert!(missed < 20, "{missed} of 1000");
            assert!(Code::parse(&good[1..]).is_none());
            assert!(Code::parse(&(good.clone() + "0")).is_none());
        }
        for bad in ["", "ppt1.abc", "slyy_AQE", "{\"slyy\":1}", "UUUU", "\u{e9}"] {
            assert!(Code::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn pins_are_stored_as_before() {
        let pin: [u8; 32] = core::array::from_fn(|i| (i * 37) as u8);
        assert_eq!(*b64(&pin), haven_core::crypto::b64(&pin));
        assert_eq!(unb64(&b64(&pin)), Some(pin));
        for bad in ["", "AAAA", &b64(&[1; 31]), &b64(&[1; 33])] {
            assert!(unb64(bad).is_none(), "{bad}");
        }
        assert_eq!(unhex(&hex(&pin)), Some(pin));
        assert!(unhex("zz").is_none());
    }

    #[test]
    fn a_known_code_for_both_sides() {
        // slyyd's tests check the same line.
        let code = make([10, 0, 0, 7], None, [1, 2, 3, 4, 5, 6, 7], &SPKI);
        assert_eq!(code, include_str!("../tests/known-code.txt").trim());
    }
}
