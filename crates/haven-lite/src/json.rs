//! JSON: a value read from the other side, and text written by template.
//! Whole numbers up to 2^53 are numbers; any other keeps its digits as text,
//! so an app's request passes through unchanged.

use crate::prelude::*;

/// Nesting beyond this is refused; the parser is recursive.
const MAX_DEPTH: u32 = 64;
/// Values in one message. The largest there are, long lists from an app, have a
/// few ten thousand.
const MAX_VALUES: u32 = 200_000;

#[cfg_attr(debug_assertions, derive(Debug, PartialEq))]
pub enum V {
    Null,
    Bool(bool),
    Num(i64),
    /// A fraction, an exponent or more digits than fit, as it was written.
    Dec(Text),
    Str(Text),
    Arr(Box<Vec<V>>),
    Obj(Box<Vec<(Text, V)>>),
}

static NULL: V = V::Null;

impl V {
    /// The field, or null if it is missing or this is no object.
    pub fn at(&self, key: &str) -> &V {
        self.get(key).unwrap_or(&NULL)
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        match self {
            V::Obj(o) => o.iter().find(|(k, _)| **k == *key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The field, moved out.
    pub fn take(&mut self, key: &str) -> V {
        if let V::Obj(o) = self {
            if let Some((_, v)) = o.iter_mut().find(|(k, _)| **k == *key) {
                return core::mem::replace(v, V::Null);
            }
        }
        V::Null
    }

    pub fn str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn num(&self) -> Option<i64> {
        match self {
            V::Num(n) => Some(*n),
            _ => None,
        }
    }

    pub fn is_true(&self) -> bool {
        matches!(self, V::Bool(true))
    }

    pub fn is_null(&self) -> bool {
        matches!(self, V::Null)
    }

    /// The items; none if this is no array.
    pub fn items(&self) -> &[V] {
        match self {
            V::Arr(a) => a,
            _ => &[],
        }
    }

    pub fn json(&self) -> Text {
        let mut s = Text::new();
        self.write(&mut s);
        s
    }

    fn write(&self, out: &mut Text) {
        match self {
            V::Null => out.push_str("null"),
            V::Bool(b) => out.push_str(boolean(*b)),
            V::Num(n) => out.push_str(&int(*n)),
            V::Dec(s) => out.push_str(s),
            V::Str(s) => quote(s, out),
            V::Arr(a) => {
                let mut sep = "[";
                for v in a.iter() {
                    out.push_str(sep);
                    v.write(out);
                    sep = ",";
                }
                out.push_str(if a.is_empty() { "[]" } else { "]" });
            }
            V::Obj(o) => {
                let mut sep = "{";
                for (k, v) in o.iter() {
                    out.push_str(sep);
                    quote(k, out);
                    out.push(':');
                    v.write(out);
                    sep = ",";
                }
                out.push_str(if o.is_empty() { "{}" } else { "}" });
            }
        }
    }
}

pub fn boolean(b: bool) -> &'static str {
    match b {
        true => "true",
        false => "false",
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";

fn quote(s: &str, out: &mut Text) {
    out.push('"');
    let mut from = 0;
    for (i, c) in s.bytes().enumerate() {
        if c >= 0x20 && c != b'"' && c != b'\\' {
            continue;
        }
        out.push_str(&s[from..i]);
        from = i + 1;
        out.push('\\');
        match c {
            b'\n' => out.push('n'),
            b'\t' => out.push('t'),
            b'\r' => out.push('r'),
            b'"' | b'\\' => out.push(c as char),
            _ => {
                out.push_str("u00");
                out.push(HEX[usize::from(c >> 4)] as char);
                out.push(HEX[usize::from(c & 15)] as char);
            }
        }
    }
    out.push_str(&s[from..]);
    out.push('"');
}

/// JSON text from a template: `$` is the next argument as a string, `%` the
/// next one as it is, which must be JSON already.
pub fn fill(template: &str, args: &[&str]) -> Text {
    let mut out = Text::new();
    let mut args = args.iter();
    let mut from = 0;
    for (i, c) in template.bytes().enumerate() {
        if c != b'$' && c != b'%' {
            continue;
        }
        out.push_str(&template[from..i]);
        from = i + 1;
        let a = args.next().copied().unwrap_or("null");
        match c {
            b'$' => quote(a, &mut out),
            _ => out.push_str(a),
        }
    }
    out.push_str(&template[from..]);
    out
}

/// A JSON array of texts that are JSON already.
pub fn list(items: impl Iterator<Item = Text>) -> Text {
    let mut out = "[".own();
    for i in items {
        if out.len() > 1 {
            out.push(',');
        }
        out.push_str(&i);
    }
    out.push(']');
    out
}

struct Parser<'a> {
    src: &'a str,
    i: usize,
    depth: u32,
    values: u32,
}

/// One value and nothing after it.
pub fn parse(src: &str) -> Option<V> {
    let mut p = Parser {
        src,
        i: 0,
        depth: 0,
        values: 0,
    };
    let v = p.value()?;
    p.space();
    (p.i == src.len()).then_some(v)
}

/// One value in bytes that may be no text at all.
pub fn read(b: &[u8]) -> Option<V> {
    parse(core::str::from_utf8(b).ok()?)
}

impl Parser<'_> {
    fn peek(&self) -> u8 {
        self.src.as_bytes().get(self.i).copied().unwrap_or(0)
    }

    fn space(&mut self) {
        while matches!(self.peek(), b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    /// Whether `c` is next; it is taken then.
    fn eat(&mut self, c: u8) -> bool {
        let yes = self.peek() == c && self.i < self.src.len();
        self.i += usize::from(yes);
        yes
    }

    fn word(&mut self, w: &str, v: V) -> Option<V> {
        let yes = self.src.as_bytes()[self.i..].starts_with(w.as_bytes());
        self.i += w.len();
        yes.then_some(v)
    }

    fn value(&mut self) -> Option<V> {
        self.values += 1;
        if self.values > MAX_VALUES {
            return None;
        }
        self.space();
        match self.peek() {
            b'"' => self.string().map(V::Str),
            b'{' | b'[' => {
                self.depth += 1;
                let v = match self.depth > MAX_DEPTH {
                    true => None,
                    false if self.eat(b'{') => self.object(),
                    false => self.array(),
                };
                self.depth -= 1;
                v
            }
            b't' => self.word("true", V::Bool(true)),
            b'f' => self.word("false", V::Bool(false)),
            b'n' => self.word("null", V::Null),
            _ => self.number(),
        }
    }

    fn array(&mut self) -> Option<V> {
        self.i += 1;
        let mut a = Box::new(Vec::new());
        self.space();
        if self.eat(b']') {
            return Some(V::Arr(a));
        }
        loop {
            a.push(self.value()?);
            self.space();
            if self.eat(b']') {
                return Some(V::Arr(a));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }

    /// The opening brace is taken. Of two equal keys the first counts.
    fn object(&mut self) -> Option<V> {
        let mut o = Box::new(Vec::new());
        self.space();
        if self.eat(b'}') {
            return Some(V::Obj(o));
        }
        loop {
            self.space();
            if self.peek() != b'"' {
                return None;
            }
            let k = self.string()?;
            self.space();
            if !self.eat(b':') {
                return None;
            }
            o.push((k, self.value()?));
            self.space();
            if self.eat(b'}') {
                return Some(V::Obj(o));
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }

    fn digits(&mut self) -> usize {
        let from = self.i;
        while self.peek().is_ascii_digit() {
            self.i += 1;
        }
        self.i - from
    }

    fn number(&mut self) -> Option<V> {
        let from = self.i;
        let minus = self.eat(b'-');
        let zero = self.peek() == b'0';
        let n = self.digits();
        if n == 0 || (zero && n > 1) {
            return None;
        }
        let mut whole = n < 16 && !(zero && minus);
        if self.eat(b'.') {
            whole = false;
            if self.digits() == 0 {
                return None;
            }
        }
        if self.eat(b'e') || self.eat(b'E') {
            whole = false;
            let _sign = self.eat(b'+') || self.eat(b'-');
            if self.digits() == 0 {
                return None;
            }
        }
        let text = &self.src[from..self.i];
        if !whole {
            return Some(V::Dec(text.own()));
        }
        let digits = text.bytes().filter(u8::is_ascii_digit);
        let n = digits.fold(0, |a, c| a * 10 + i64::from(c - b'0'));
        Some(V::Num(if minus { -n } else { n }))
    }

    fn hex4(&mut self) -> Option<u32> {
        let mut v = 0;
        for _ in 0..4 {
            v = v * 16 + (self.peek() as char).to_digit(16)?;
            self.i += 1;
        }
        Some(v)
    }

    /// The opening quote is next.
    fn string(&mut self) -> Option<Text> {
        self.i += 1;
        let mut s = Text::new();
        loop {
            let from = self.i;
            while self.peek() >= 0x20 && !matches!(self.peek(), b'"' | b'\\') {
                self.i += 1;
            }
            // Stops only at ASCII, so between characters.
            s.push_str(&self.src[from..self.i]);
            if self.eat(b'"') {
                return Some(s);
            }
            if !self.eat(b'\\') {
                return None;
            }
            let c = self.peek();
            self.i += 1;
            s.push(match c {
                b'"' | b'\\' | b'/' => c as char,
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => {
                    let mut u = self.hex4()?;
                    if u & 0xfc00 == 0xd800 {
                        let pair = self.eat(b'\\') && self.eat(b'u');
                        let low = pair.then(|| self.hex4()).flatten()?;
                        if low & 0xfc00 != 0xdc00 {
                            return None;
                        }
                        u = 0x10000 + ((u & 0x3ff) << 10) + (low & 0x3ff);
                    }
                    // Half a pair is no character.
                    char::from_u32(u)?
                }
                _ => return None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two bytes in a message become more than ten in memory.
    #[test]
    fn a_message_has_at_most_so_many_values() {
        let zeros = |n: usize| {
            let mut t = "[0".own();
            (1..n).for_each(|_| t.push_str(",0"));
            t.push(']');
            t
        };
        assert!(parse(&zeros(MAX_VALUES as usize - 1)).is_some());
        assert!(parse(&zeros(MAX_VALUES as usize)).is_none());
        // Also spread over many small arrays.
        let mut spread = "[[]".own();
        (0..MAX_VALUES).for_each(|_| spread.push_str(",[]"));
        spread.push(']');
        assert!(parse(&spread).is_none());
    }
}
