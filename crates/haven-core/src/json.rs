//! Minimal JSON codec. No serde: small binary, strict limits.
//!
//! Untrusted input crosses this parser (apps on the socket, Slyyd
//! responses), so it enforces a nesting depth limit and rejects anything
//! that is not RFC 8259 JSON.

use std::fmt::Write as _;

/// Maximum nesting depth accepted by the parser.
pub const MAX_DEPTH: usize = 64;
/// Maximum members of one object. The duplicate-key check is linear per key,
/// so this also bounds parse time (CRIE E3: 200k keys took 71 s uncapped).
pub const MAX_OBJECT_MEMBERS: usize = 1024;

/// 2^53: below it an f64 holds every integer exactly.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// Value of validated JSON number text. Exact for up to 19 significant digits
/// and a power of ten up to 22 (the usual case); otherwise within a few ulps.
fn approx(t: &str) -> f64 {
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let (m, e) = t.split_once(['e', 'E']).unwrap_or((t, "0"));
    let mut exp: i32 = e
        .trim_start_matches('+')
        .parse::<i32>()
        .unwrap_or(if e.starts_with('-') { -9999 } else { 9999 });
    let (mut mant, mut n) = (0u64, 0);
    let mut frac = false;
    for c in m.bytes() {
        if c == b'.' {
            frac = true;
        } else if n < 19 {
            if mant > 0 || c != b'0' {
                n += 1;
            }
            mant = mant * 10 + u64::from(c - b'0');
            if frac {
                exp = exp.saturating_sub(1);
            }
        } else if !frac {
            exp = exp.saturating_add(1);
        }
    }
    let m = mant as f64;
    let x = match exp {
        0..=22 => m * 10f64.powi(exp),
        -22..=-1 => m / 10f64.powi(-exp),
        _ => m * 10f64.powi(exp.clamp(-400, 400)),
    };
    if neg {
        -x
    } else {
        x
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// An integer in the exact f64 range (|n| < 2^53). Built by code or parsed.
    Num(f64),
    /// Any other number (fraction, exponent, beyond 2^53), kept as its source
    /// text: exact round trip without float parsing or printing code (~35 KB).
    Dec(Box<str>),
    Str(String),
    Arr(Vec<Value>),
    /// Object keys keep insertion order; duplicate keys are rejected.
    Obj(Vec<(String, Value)>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub pos: usize,
    pub msg: &'static str,
}

impl Value {
    /// Move a member out of an object (order of the rest is not kept).
    pub fn take(&mut self, key: &str) -> Option<Value> {
        match self {
            Value::Obj(m) => {
                let i = m.iter().position(|(k, _)| k == key)?;
                Some(m.swap_remove(i).1)
            }
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Num(n) => Some(*n),
            Value::Dec(t) => Some(approx(t)),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }
    pub fn str(s: impl Into<String>) -> Value {
        Value::Str(s.into())
    }
    /// Build an object from `(key, value)` pairs.
    pub fn obj<const N: usize>(pairs: [(&str, Value); N]) -> Value {
        Value::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    pub fn to_json(&self) -> String {
        let mut out = String::new();
        write_value(self, &mut out);
        out
    }
}

fn write_value(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Num(n) => {
            // Code builds integers only; anything else has no exact text here.
            if n.fract() == 0.0 && n.abs() < EXACT {
                let _ = write!(out, "{}", *n as i64);
            } else {
                out.push_str("null");
            }
        }
        Value::Dec(t) => out.push_str(t),
        Value::Str(s) => write_str(s, out),
        Value::Arr(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(x, out);
            }
            out.push(']');
        }
        Value::Obj(m) => {
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(k, out);
                out.push(':');
                write_value(x, out);
            }
            out.push('}');
        }
    }
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn parse(input: &str) -> Result<Value, Error> {
    let mut p = Parser {
        b: input.as_bytes(),
        i: 0,
        src: input,
    };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.i != p.b.len() {
        return Err(p.err("trailing characters"));
    }
    Ok(v)
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
    src: &'a str,
}

impl<'a> Parser<'a> {
    fn err(&self, msg: &'static str) -> Error {
        Error { pos: self.i, msg }
    }
    fn ws(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if matches!(c, b' ' | b'\t' | b'\n' | b'\r') {
                self.i += 1;
            } else {
                break;
            }
        }
    }
    fn lit(&mut self, s: &[u8], v: Value) -> Result<Value, Error> {
        if self.b[self.i..].starts_with(s) {
            self.i += s.len();
            Ok(v)
        } else {
            Err(self.err("invalid literal"))
        }
    }
    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        if depth > MAX_DEPTH {
            return Err(self.err("nesting too deep"));
        }
        match self.b.get(self.i) {
            None => Err(self.err("unexpected end")),
            Some(b'n') => self.lit(b"null", Value::Null),
            Some(b't') => self.lit(b"true", Value::Bool(true)),
            Some(b'f') => self.lit(b"false", Value::Bool(false)),
            Some(b'"') => self.string().map(Value::Str),
            Some(b'[') => {
                self.i += 1;
                let mut a = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Value::Arr(a));
                }
                loop {
                    self.ws();
                    a.push(self.value(depth + 1)?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Value::Arr(a));
                        }
                        _ => return Err(self.err("expected , or ]")),
                    }
                }
            }
            Some(b'{') => {
                self.i += 1;
                let mut m: Vec<(String, Value)> = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Value::Obj(m));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return Err(self.err("expected key"));
                    }
                    if m.len() == MAX_OBJECT_MEMBERS {
                        return Err(self.err("too many object members"));
                    }
                    let k = self.string()?;
                    if m.iter().any(|(x, _)| *x == k) {
                        return Err(self.err("duplicate key"));
                    }
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return Err(self.err("expected :"));
                    }
                    self.i += 1;
                    self.ws();
                    let v = self.value(depth + 1)?;
                    m.push((k, v));
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Value::Obj(m));
                        }
                        _ => return Err(self.err("expected , or }")),
                    }
                }
            }
            Some(c) if *c == b'-' || c.is_ascii_digit() => self.number(),
            _ => Err(self.err("unexpected character")),
        }
    }
    fn number(&mut self) -> Result<Value, Error> {
        let start = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        match self.b.get(self.i) {
            Some(b'0') => self.i += 1,
            Some(c) if c.is_ascii_digit() => self.digits(),
            _ => return Err(self.err("invalid number")),
        }
        if self.b.get(self.i) == Some(&b'.') {
            self.i += 1;
            if !self.b.get(self.i).is_some_and(|c| c.is_ascii_digit()) {
                return Err(self.err("invalid fraction"));
            }
            self.digits();
        }
        if matches!(self.b.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !self.b.get(self.i).is_some_and(|c| c.is_ascii_digit()) {
                return Err(self.err("invalid exponent"));
            }
            self.digits();
        }
        let t = &self.src[start..self.i];
        // Plain integers of up to 16 digits below 2^53 are exact as f64.
        let digits = t.strip_prefix('-').unwrap_or(t);
        if digits.len() <= 16 && digits.bytes().all(|c| c.is_ascii_digit()) {
            let n = digits
                .bytes()
                .fold(0u64, |a, c| a * 10 + u64::from(c - b'0')) as f64;
            if n < EXACT {
                return Ok(Value::Num(if t.starts_with('-') { -n } else { n }));
            }
        }
        Ok(Value::Dec(t.into()))
    }
    fn digits(&mut self) {
        while self.b.get(self.i).is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
    }
    fn hex4(&mut self) -> Result<u32, Error> {
        let s = self
            .b
            .get(self.i..self.i + 4)
            .ok_or_else(|| self.err("short \\u escape"))?;
        let mut v = 0u32;
        for &c in s {
            let d = (c as char)
                .to_digit(16)
                .ok_or_else(|| self.err("bad \\u escape"))?;
            v = v * 16 + d;
        }
        self.i += 4;
        Ok(v)
    }
    fn string(&mut self) -> Result<String, Error> {
        self.i += 1; // opening quote
        let mut s = String::new();
        loop {
            let start = self.i;
            while let Some(&c) = self.b.get(self.i) {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.i += 1;
            }
            // Input is &str, and we only stop on ASCII bytes, so this slice is valid UTF-8.
            s.push_str(&self.src[start..self.i]);
            match self.b.get(self.i) {
                None => return Err(self.err("unterminated string")),
                Some(b'"') => {
                    self.i += 1;
                    return Ok(s);
                }
                Some(b'\\') => {
                    self.i += 1;
                    let c = *self.b.get(self.i).ok_or_else(|| self.err("bad escape"))?;
                    self.i += 1;
                    match c {
                        b'"' => s.push('"'),
                        b'\\' => s.push('\\'),
                        b'/' => s.push('/'),
                        b'b' => s.push('\u{8}'),
                        b'f' => s.push('\u{c}'),
                        b'n' => s.push('\n'),
                        b'r' => s.push('\r'),
                        b't' => s.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            let cp = if (0xD800..0xDC00).contains(&hi) {
                                if self.b.get(self.i..self.i + 2) != Some(b"\\u") {
                                    return Err(self.err("lone surrogate"));
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return Err(self.err("bad surrogate pair"));
                                }
                                0x10000 + ((hi - 0xD800) << 10) + (lo - 0xDC00)
                            } else if (0xDC00..0xE000).contains(&hi) {
                                return Err(self.err("lone surrogate"));
                            } else {
                                hi
                            };
                            s.push(char::from_u32(cp).ok_or_else(|| self.err("bad code point"))?);
                        }
                        _ => return Err(self.err("bad escape")),
                    }
                }
                Some(_) => return Err(self.err("control character in string")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let src = r#"{"a":[1,2.5,-3e2,true,false,null],"b":"x\"y\n\u00e9\ud83d\ude00","c":{}}"#;
        let v = parse(src).unwrap();
        let a = v.get("a").unwrap().as_arr().unwrap();
        assert_eq!(a[2].as_f64(), Some(-300.0));
        assert_eq!(a[1].as_f64(), Some(2.5));
        assert!(v.to_json().starts_with(r#"{"a":[1,2.5,-3e2,"#));
        assert_eq!(v.get("b").unwrap().as_str().unwrap(), "x\"y\né😀");
        assert_eq!(parse(&v.to_json()).unwrap(), v);
    }

    #[test]
    fn numbers() {
        for (t, want) in [
            ("0", 0.0),
            ("-7", -7.0),
            ("9007199254740991", 9007199254740991.0),
            ("0.1", 0.1),
            ("-1.5e3", -1500.0),
            ("1E-3", 0.001),
            ("123.456", 123.456),
            ("12345678901234567890", 12345678901234567890.0),
            ("1e400", f64::INFINITY),
        ] {
            let v = parse(t).unwrap();
            assert_eq!(v.as_f64(), Some(want), "{t}");
            assert_eq!(v.to_json(), t, "{t} round trip");
        }
        assert_eq!(
            parse("9007199254740993").unwrap(),
            Value::Dec("9007199254740993".into())
        );
        assert_eq!(Value::Num(0.5).to_json(), "null");
    }

    #[test]
    fn rejects() {
        for bad in [
            "",
            "{",
            "[1,]",
            "{\"a\":1,}",
            "01",
            "1.",
            "-",
            "\"\\x\"",
            "\"\u{1}\"",
            "{\"a\":1,\"a\":2}",
            "\"\\ud800\"",
            "nul",
            "[1] x",
            "1e",
        ] {
            assert!(parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn object_member_limit() {
        let obj = |n: usize| {
            let body: Vec<String> = (0..n).map(|i| format!("\"k{i}\":0")).collect();
            format!("{{{}}}", body.join(","))
        };
        assert!(parse(&obj(MAX_OBJECT_MEMBERS)).is_ok());
        let t = std::time::Instant::now();
        assert!(parse(&obj(200_000)).is_err());
        assert!(
            t.elapsed() < std::time::Duration::from_secs(1),
            "cap must stop early"
        );
    }

    #[test]
    fn depth_limit() {
        let deep = "[".repeat(MAX_DEPTH + 2) + &"]".repeat(MAX_DEPTH + 2);
        assert!(parse(&deep).is_err());
        let ok = "[".repeat(MAX_DEPTH) + &"]".repeat(MAX_DEPTH);
        assert!(parse(&ok).is_ok());
    }
}
