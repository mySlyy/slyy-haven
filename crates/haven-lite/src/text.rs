//! `Text`: a string that is one pointer wide. `String` is three, and with the
//! many short strings of a JSON program, moving and freeing those was an
//! eighth of the whole code.

use core::ffi::{c_char, CStr};
use core::ops::Deref;
use core::ptr::NonNull;

/// Before the bytes, which end with a NUL that does not count.
struct Head {
    len: usize,
    cap: usize,
}

const HEAD: usize = size_of::<Head>();

/// Owns one block from `malloc`: a `Head`, `cap` bytes and the NUL. The first
/// `len` bytes are UTF-8.
pub struct Text(NonNull<Head>);

// It owns its block alone, as `String` does.
unsafe impl Send for Text {}
unsafe impl Sync for Text {}

/// A block for `cap` bytes, moved from `old` if there is one.
fn block(old: *mut Head, cap: usize) -> NonNull<Head> {
    let size = cap.checked_add(HEAD + 1);
    let p = size.map(|n| unsafe { libc::realloc(old.cast(), n) });
    // No memory: there is nothing sensible left to do.
    let Some(p) = p.and_then(|p| NonNull::new(p.cast::<Head>())) else {
        unsafe { libc::abort() }
    };
    unsafe { (*p.as_ptr()).cap = cap };
    p
}

impl Text {
    pub fn new() -> Text {
        let p = block(core::ptr::null_mut(), 15);
        unsafe {
            (*p.as_ptr()).len = 0;
            p.as_ptr().add(1).cast::<u8>().write(0);
        }
        Text(p)
    }

    #[inline(never)]
    pub fn push_str(&mut self, s: &str) {
        unsafe {
            let len = self.0.as_ref().len;
            // Neither can wrap: both texts are in memory.
            let need = len + s.len();
            if need > self.0.as_ref().cap {
                self.0 = block(self.0.as_ptr(), need * 2);
            }
            let p = self.0.as_ptr();
            let end = p.add(1).cast::<u8>().add(len);
            end.copy_from_nonoverlapping(s.as_ptr(), s.len());
            end.add(s.len()).write(0);
            (*p).len = need;
        }
    }

    #[inline(never)]
    pub fn push(&mut self, c: char) {
        self.push_str(c.encode_utf8(&mut [0; 4]));
    }

    /// For the system: up to the first NUL.
    pub fn as_c(&self) -> &CStr {
        unsafe { CStr::from_ptr(self.0.as_ptr().add(1).cast::<c_char>()) }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        unsafe { libc::free(self.0.as_ptr().cast()) }
    }
}

impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        unsafe {
            let p = self.0.as_ptr();
            let bytes = core::slice::from_raw_parts(p.add(1).cast::<u8>(), (*p).len);
            core::str::from_utf8_unchecked(bytes)
        }
    }
}

impl Clone for Text {
    fn clone(&self) -> Text {
        self.own()
    }
}

impl Default for Text {
    fn default() -> Text {
        Text::new()
    }
}

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        **self == **other
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        **self == **other
    }
}

#[cfg(debug_assertions)]
impl core::fmt::Debug for Text {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        (**self).fmt(f)
    }
}

/// A `Text` of one's own from a `&str`.
pub trait Own {
    fn own(&self) -> Text;
}

impl Own for str {
    #[inline(never)]
    fn own(&self) -> Text {
        let mut t = Text::new();
        t.push_str(self);
        t
    }
}

impl FromIterator<char> for Text {
    fn from_iter<I: IntoIterator<Item = char>>(chars: I) -> Text {
        let mut t = Text::new();
        for c in chars {
            t.push(c);
        }
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_and_keeps_its_nul() {
        let mut t = Text::new();
        assert_eq!((&*t, t.as_c()), ("", c""));
        for i in 0..1000 {
            t.push_str("ab");
            t.push('ü');
            assert_eq!(t.len(), (i + 1) * 4);
            assert_eq!(t.as_c().to_bytes(), t.as_bytes());
        }
        let c = t.clone();
        drop(t);
        assert!(c.starts_with("abüabü") && c.len() == 4000);
        assert_eq!("a\0b".own().as_c(), c"a");
        assert_eq!("xyz".chars().rev().collect::<Text>().len(), 3);
    }
}
