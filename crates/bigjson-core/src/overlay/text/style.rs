//! White space outside of strings.

use crate::scan::text::is_space;

/// The bytes of a valid text that are not white space, and those in its strings.
struct Written<'t> {
    text: &'t [u8],
    in_string: bool,
    is_escaped: bool,
}

impl<'t> Written<'t> {
    fn new(text: &'t [u8]) -> Self {
        Self {
            text,
            in_string: false,
            is_escaped: false,
        }
    }
}

impl Iterator for Written<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        loop {
            let (&byte, rest) = self.text.split_first()?;
            self.text = rest;
            if self.is_escaped {
                self.is_escaped = false;
            } else if byte == b'"' {
                self.in_string = !self.in_string;
            } else if self.in_string {
                self.is_escaped = byte == b'\\';
            } else if is_space(byte) {
                continue;
            }
            return Some(byte);
        }
    }
}

pub(super) fn is_same_but_for_space(one: &[u8], other: &[u8]) -> bool {
    one == other || Written::new(one).eq(Written::new(other))
}
