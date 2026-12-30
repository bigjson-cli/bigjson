//! White space outside of strings.

use crate::limits::TESTED_RECORD_MAX_BYTES;
use crate::overlay::text::Style;
use crate::scan::text::is_space;
use crate::scan::{JsonError, validate};

/// Tells the bytes in the strings of a text from the others.
#[derive(Default)]
struct Strings {
    is_inside: bool,
    is_escaped: bool,
}

impl Strings {
    /// Whether the next byte belongs to a string. Its quotes do.
    #[inline]
    fn holds(&mut self, byte: u8) -> bool {
        if self.is_escaped {
            self.is_escaped = false;
        } else if byte == b'"' {
            self.is_inside = !self.is_inside;
        } else {
            self.is_escaped = self.is_inside && byte == b'\\';
            return self.is_inside;
        }
        true
    }
}

/// The text without the white space outside of its strings, and whether each byte belongs to
/// a string.
fn written(text: &[u8]) -> impl Iterator<Item = (u8, bool)> {
    let mut strings = Strings::default();
    text.iter().filter_map(move |&byte| {
        let is_in_string = strings.holds(byte);
        (is_in_string || !is_space(byte)).then_some((byte, is_in_string))
    })
}

pub(super) fn is_same_but_for_space(one: &[u8], other: &[u8]) -> bool {
    one == other || written(one).eq(written(other))
}

pub(super) fn of(text: &[u8], line_start: Option<&[u8]>) -> Style {
    let mut strings = Strings::default();
    let mut is_wide = None;
    // How many brackets are open, and whether a member or an item can start here.
    let (mut depth, mut before_child) = (0_usize, false);
    // The last line end since the last byte that is not white space.
    let mut line_end = None;
    for (at, &byte) in text.iter().enumerate() {
        if strings.holds(byte) || !is_space(byte) {
            if let (Some(line_start), Some(line_end), true) = (line_start, line_end, before_child)
                && !matches!(byte, b']' | b'}')
            {
                return pretty(text, line_start, line_end, at, depth);
            }
            line_end = None;
            before_child = false;
        } else if byte == b'\n' {
            line_end = Some(at);
        }
        if strings.is_inside || byte == b'"' {
            continue;
        }
        match byte {
            b'[' | b'{' => {
                depth += 1;
                before_child = true;
            }
            b']' | b'}' => {
                depth = depth.saturating_sub(1);
                // Whatever stands behind the text is not a part of it.
                if depth == 0 {
                    break;
                }
            }
            b',' => before_child = true,
            _ => {}
        }
        if matches!(byte, b':' | b',') && is_wide.is_none() {
            is_wide = Some(text.get(at + 1) == Some(&b' '));
            // The style of a line is known.
            if line_start.is_none() {
                break;
            }
        }
    }
    Style::Line {
        is_wide: is_wide.unwrap_or(false),
    }
}

/// The style of a text with a line end at `line_end`, behind which a member or an item starts
/// at `child`, inside of `depth` brackets.
fn pretty(text: &[u8], line_start: &[u8], line_end: usize, child: usize, depth: usize) -> Style {
    let is_indent = |byte: &&u8| matches!(byte, b' ' | b'\t');
    let base = line_start.iter().take_while(is_indent).count();
    let base = &line_start[..base];
    // Less than the line of the text begins with: such a document has no levels.
    let inside = text[line_end + 1..child].strip_prefix(base).unwrap_or(b"");
    let of_one = inside.len() / depth.max(1);
    let read = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Style::Pretty {
        indent: read(&inside[..of_one]),
        base: read(base),
        line_end: match text[..line_end].last() {
            Some(b'\r') => "\r\n",
            _ => "\n",
        },
    }
}

pub(super) fn respaced(text: &str, style: &Style) -> Result<Vec<u8>, JsonError> {
    let text = text.as_bytes();
    validate(text)?;
    // Each level can cost an indent for each item in it, so a short text can become huge.
    let mut size = 0_u64;
    space(text, style, |part, times| {
        size = size.saturating_add((part.len() as u64).saturating_mul(times as u64));
    });
    let line = Style::Line { is_wide: true };
    let style = match style {
        Style::Pretty { .. } if size > TESTED_RECORD_MAX_BYTES => &line,
        _ => style,
    };
    let mut spaced = Vec::new();
    space(text, style, |part, times| {
        if times == 1 {
            spaced.extend_from_slice(part);
        } else {
            spaced.extend_from_slice(&part.repeat(times));
        }
    });
    Ok(spaced)
}

/// Gives the parts of a valid text in its new spacing, each with how often it stands there.
fn space(text: &[u8], style: &Style, mut give: impl FnMut(&[u8], usize)) {
    let mut depth = 0;
    // An opening bracket was the last byte.
    let mut is_opened = false;
    for (byte, is_in_string) in written(text) {
        let (opens, closes) = match byte {
            _ if is_in_string => (false, false),
            b'[' | b'{' => (true, false),
            b']' | b'}' => (false, true),
            _ => (false, false),
        };
        if closes {
            depth -= 1;
        }
        // Empty brackets stay together.
        if is_opened != closes {
            new_line(style, depth, &mut give);
        }
        is_opened = opens;
        depth += usize::from(opens);
        give(&[byte], 1);
        let is_wide = match style {
            Style::Line { is_wide } => *is_wide,
            Style::Pretty { .. } => byte == b':',
        };
        if !is_in_string && matches!(byte, b':' | b',') {
            if is_wide {
                give(b" ", 1);
            } else {
                new_line(style, depth, &mut give);
            }
        }
    }
}

/// The start of a new line, in a style that has any.
fn new_line(style: &Style, depth: usize, give: &mut impl FnMut(&[u8], usize)) {
    let Style::Pretty {
        indent,
        base,
        line_end,
    } = style
    else {
        return;
    };
    give(line_end.as_bytes(), 1);
    give(base.as_bytes(), 1);
    give(indent.as_bytes(), depth);
}
