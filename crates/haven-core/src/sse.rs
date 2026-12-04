//! Server-Sent Events parser. Kept for phase 3; RACP over WebSocket may not need it (CRIE R5).

use std::io::{self, BufRead, Read};

pub const MAX_EVENT: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Event {
    pub event: String,
    pub data: String,
}

pub struct Reader<R> {
    r: R,
    line: Vec<u8>,
}

impl<R: BufRead> Reader<R> {
    pub fn new(r: R) -> Self {
        Reader {
            r,
            line: Vec::new(),
        }
    }

    /// Next event, `None` at end of stream.
    pub fn next_event(&mut self) -> io::Result<Option<Event>> {
        let mut ev = Event::default();
        let mut has_data = false;
        let mut size = 0usize;
        loop {
            self.line.clear();
            let budget = (MAX_EVENT - size + 1) as u64;
            let n = (&mut self.r)
                .take(budget)
                .read_until(b'\n', &mut self.line)?;
            if n == 0 {
                return Ok(if has_data { Some(ev) } else { None });
            }
            size += n;
            if size > MAX_EVENT {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "event too large",
                ));
            }
            let l = std::str::from_utf8(&self.line)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not UTF-8"))?
                .trim_end_matches(['\r', '\n']);
            if l.is_empty() {
                if has_data || !ev.event.is_empty() {
                    return Ok(Some(ev));
                }
                continue;
            }
            if l.starts_with(':') {
                continue; // comment / keep-alive
            }
            let (field, value) = match l.split_once(':') {
                Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
                None => (l, ""),
            };
            match field {
                "event" => ev.event = value.to_string(),
                "data" => {
                    if has_data {
                        ev.data.push('\n');
                    }
                    ev.data.push_str(value);
                    has_data = true;
                }
                _ => {} // id, retry: unused
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_events() {
        let s = ": ping\n\nevent: message_start\ndata: {\"a\":1}\n\nevent: content_block_delta\r\ndata: x\r\ndata: y\r\n\r\ndata: tail";
        let mut r = Reader::new(Cursor::new(s.as_bytes()));
        let e = r.next_event().unwrap().unwrap();
        assert_eq!(
            (e.event.as_str(), e.data.as_str()),
            ("message_start", "{\"a\":1}")
        );
        let e = r.next_event().unwrap().unwrap();
        assert_eq!(
            (e.event.as_str(), e.data.as_str()),
            ("content_block_delta", "x\ny")
        );
        let e = r.next_event().unwrap().unwrap();
        assert_eq!(e.data, "tail");
        assert!(r.next_event().unwrap().is_none());
    }
}
