//! `raw_edit`: a new text for a record or a value, and how it is spaced (design spec, section
//! 10, "Spacing of a raw edit"). The input is one byte for the shape, the old record, byte 0,
//! the new text.

use std::sync::Arc;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, Record};
use bigjson_core::doc::Containers;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::overlay::Look;
use bigjson_core::overlay::changes::{Applied, Changes, NewChange, Place, Refused, Step};
use bigjson_core::path::{ContainerPath, PathStep};
use bigjson_core::scan::validate;
use bigjson_core::source::ReadAt;
use bigjson_core::span::Span;

use crate::pieces::records;

/// A sentence of the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawEdit {
    /// A text is refused exactly when `validate` refuses it.
    Refused,
    /// The record has the same value, in digits and escapes as typed.
    Value,
    /// It is spaced by the rule.
    Spacing,
    /// When only the spacing is another one, no change is recorded.
    Same,
}

pub fn raw_edit(data: &[u8]) {
    raw_edit_with(data, None);
}

pub fn raw_edit_with(data: &[u8], fault: Option<RawEdit>) {
    let Some((&shape, rest)) = data.split_first() else {
        return;
    };
    let Some(at) = rest.iter().position(|&byte| byte == 0) else {
        return;
    };
    let Ok(new) = std::str::from_utf8(&rest[at + 1..]) else {
        return;
    };
    // One line: what ends one is a space here.
    let is_end = |byte: u8| matches!(byte, b'\n' | b'\r');
    let old: Vec<u8> = rest[..at]
        .iter()
        .map(|&byte| if is_end(byte) { b' ' } else { byte })
        .collect();
    let edit = Edit { new, fault };
    let old_tokens = validate(&old).ok().map(|_| tokens(&old));

    // A line of a file. What the first `:` or `,` of a broken one is nobody says.
    let line = old_tokens.as_ref().map(|_| Spacing::Line {
        is_wide: is_wide(&old),
    });
    let file = [&old, &b"\n"[..]].concat();
    edit.replace(&file, FileKind::Jsonl, 0, old_tokens.as_deref(), line);
    edit.insert(&file, FileKind::Jsonl, line);

    // A value in a line. On one line it stays as it was typed. A line end that is only around
    // the value counts here, too: the spec does not say which of the two it means.
    let start = if shape & 1 == 1 {
        "{\"k\": "
    } else {
        "{\"k\":"
    };
    let file = [start.as_bytes(), &old, b"}\n"].concat();
    if let Some(old_tokens) = &old_tokens {
        let spacing = if new.contains(['\n', '\r']) {
            Spacing::Line {
                is_wide: is_wide(&file[..file.len() - 1]),
            }
        } else {
            Spacing::Typed
        };
        edit.set(&file, old_tokens, spacing);
    }

    // An item of a document with each item on a line of its own.
    let Some(old_tokens) = old_tokens else { return };
    let pretty = Spacing::Pretty {
        indent: [" ", "  ", "    ", "\t"][usize::from(shape >> 1 & 3)],
        line_end: if shape & 8 == 0 { "\n" } else { "\r\n" },
        level: 1,
    };
    let Spacing::Pretty {
        indent, line_end, ..
    } = pretty
    else {
        unreachable!("it is pretty")
    };
    let mut file = format!("[{line_end}{indent}").into_bytes();
    let neighbour = pretty.write(&tokens(br#"{"a":[1,{}],"b":2}"#));
    for text in [neighbour, pretty.write(&old_tokens)] {
        file.extend(text);
        file.extend(format!(",{line_end}{indent}").bytes());
    }
    file.extend(format!("3{line_end}]{line_end}").bytes());
    edit.replace(&file, FileKind::Json, 1, Some(&old_tokens), Some(pretty));
    edit.insert(&file, FileKind::Json, Some(pretty));
    // With nothing beside it, compact.
    edit.insert(
        b"[]",
        FileKind::Json,
        Some(Spacing::Line { is_wide: false }),
    );
}

const WHITE: [char; 4] = [' ', '\t', '\n', '\r'];

struct Edit<'a> {
    new: &'a str,
    fault: Option<RawEdit>,
}

/// An open file with its changes.
struct Opened {
    place: Place,
    records: Vec<Record>,
    changes: Changes,
}

fn opened(file: &[u8], kind: FileKind) -> Opened {
    let bytes = Arc::new(file.to_vec());
    let container: Arc<dyn Container> = match kind {
        FileKind::Jsonl => Arc::new(Lines::new(bytes, 0, None)),
        FileKind::Json => Containers::new()
            .document(bytes, 0)
            .expect("the document opens"),
    };
    container.index(&Cancel::new()).expect("the index is made");
    Opened {
        records: records(&*container),
        changes: Changes::new(Arc::clone(&container), kind),
        place: Place {
            path: ContainerPath::File,
            container,
        },
    }
}

impl Edit<'_> {
    /// Makes the change, and says whether something was changed. `None`: the text is no JSON,
    /// and was refused for it.
    fn make(
        &self,
        opened: &mut Opened,
        record: Option<usize>,
        change: NewChange,
    ) -> Option<Applied> {
        let step = Step::Add {
            at: opened.place.clone(),
            record: record.map(|at| opened.records[at].id()),
            change,
        };
        let valid = validate(self.new.as_bytes());
        let mut made = opened.changes.prepare(step, &Cancel::new());
        if self.fault == Some(RawEdit::Refused) {
            made = Err(Refused::NoSuchChange);
        }
        match (made, valid) {
            (Ok(prepared), Ok(_)) => Some(opened.changes.apply(prepared)),
            (Err(Refused::NotJson(said)), Err(error)) if said == error => None,
            (Ok(_), Err(_)) => panic!("a text is refused when validate refuses it: it is taken"),
            (Err(error), _) => {
                panic!("a text is refused when validate refuses it: {error:?} for {valid:?}")
            }
        }
    }

    fn replace(
        &self,
        file: &[u8],
        kind: FileKind,
        at: usize,
        old_tokens: Option<&[&[u8]]>,
        spacing: Option<Spacing>,
    ) {
        let mut opened = opened(file, kind);
        let text = self.new.to_owned();
        let change = NewChange::Replace { text };
        let Some(applied) = self.make(&mut opened, Some(at), change) else {
            return;
        };
        if self.is_same(&applied, old_tokens) {
            return;
        }
        let shown = shown(&opened, at);
        // White space around the value of a line stays.
        let old = &file[opened.records[at].text().expect("it is indexed").range()];
        let own = if old_tokens.is_some() {
            inside(&shown, old)
        } else {
            &shown
        };
        self.compare(own, spacing);
    }

    fn set(&self, file: &[u8], old: &[&[u8]], spacing: Spacing) {
        let mut opened = opened(file, FileKind::Jsonl);
        let change = NewChange::Set {
            path: vec![PathStep::Key("k".to_owned())],
            text: self.new.to_owned(),
        };
        let Some(applied) = self.make(&mut opened, Some(0), change) else {
            return;
        };
        if self.is_same(&applied, Some(old)) {
            return;
        }
        let shown = shown(&opened, 0);
        let start = file
            .iter()
            .position(|&byte| byte == b':')
            .expect("a member")
            + 1;
        let start = start + usize::from(file[start] == b' ');
        // White space around the old value stays.
        let own = inside(&shown[start..shown.len() - 1], &file[start..file.len() - 2]);
        self.compare(own, Some(spacing));
    }

    /// A new record behind the first one, and one at the start.
    fn insert(&self, file: &[u8], kind: FileKind, spacing: Option<Spacing>) {
        for record in [Some(0), None] {
            let mut opened = opened(file, kind);
            if record.is_some() && opened.records.is_empty() {
                continue;
            }
            let text = self.new.to_owned();
            let change = NewChange::Insert { text };
            if self.make(&mut opened, record, change).is_none() {
                return;
            }
            let laid = opened.changes.overlay().over(&opened.place);
            let new = laid.inserted(&Cancel::new()).expect("the file is read");
            self.compare(&new[0].text, spacing);
        }
    }

    /// Whether only the spacing would be another one. Then nothing has changed.
    fn is_same(&self, applied: &Applied, old: Option<&[&[u8]]>) -> bool {
        let is_same = old.is_some_and(|old| old == tokens(self.new.as_bytes()));
        let is_changed = applied.is_changed != (self.fault == Some(RawEdit::Same));
        assert_eq!(
            is_changed, !is_same,
            "only another spacing is no change: {:?}",
            self.new
        );
        is_same
    }

    fn compare(&self, shown: &[u8], spacing: Option<Spacing>) {
        let mut shown = shown.to_vec();
        match self.fault {
            Some(RawEdit::Value) => shown = b"\"another\"".to_vec(),
            Some(RawEdit::Spacing) => shown.push(b' '),
            _ => {}
        }
        let new = tokens(self.new.as_bytes());
        let is_valid = validate(&shown).is_ok();
        assert!(
            is_valid && tokens(&shown) == new,
            "the record has the value that was typed: {:?} for {:?}",
            String::from_utf8_lossy(&shown),
            self.new
        );
        let expected = match spacing {
            Some(Spacing::Typed) => self.new.trim_matches(WHITE).as_bytes().to_vec(),
            Some(spacing) => spacing.write(&new),
            None => {
                let is_one_line = !shown.contains(&b'\n') && !shown.contains(&b'\r');
                assert!(is_one_line, "a text is spaced like its place: one line");
                return;
            }
        };
        assert_eq!(
            String::from_utf8_lossy(&shown),
            String::from_utf8_lossy(&expected),
            "a text is spaced like its place: {spacing:?}"
        );
    }
}

/// What `shown` has between the white space that is around `old`.
fn inside<'a>(shown: &'a [u8], old: &[u8]) -> &'a [u8] {
    let before = &old[..old.len() - old.trim_ascii_start().len()];
    let behind = &old[old.trim_ascii_end().len()..];
    let own = shown.strip_prefix(before);
    let own = own.and_then(|own| own.strip_suffix(behind));
    own.expect("a text is spaced like its place: the white space around it stays")
}

/// A record as it looks now.
fn shown(opened: &Opened, at: usize) -> Vec<u8> {
    let laid = opened.changes.overlay().over(&opened.place);
    let now = laid.now(&opened.records[at], Look::Whole, &Cancel::new());
    let text = now
        .expect("the file is read")
        .expect("it has a change")
        .text;
    let whole = text.read_span(Span::new(0, text.size()));
    whole.expect("the text is read")
}

/// How a text is written.
#[derive(Clone, Copy, Debug)]
enum Spacing {
    /// As it was typed.
    Typed,
    /// On one line.
    Line {
        /// A space behind each `:` and `,`.
        is_wide: bool,
    },
    /// Each member and item on its own line.
    Pretty {
        indent: &'static str,
        line_end: &'static str,
        level: usize,
    },
}

impl Spacing {
    /// The text of some tokens.
    fn write(self, tokens: &[&[u8]]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let (indent, line_end, mut level) = match self {
            Self::Pretty {
                indent,
                line_end,
                level,
            } => (indent, line_end, level),
            _ => ("", "", 0),
        };
        let new_line = |out: &mut Vec<u8>, level: usize| {
            out.extend(line_end.bytes());
            (0..if line_end.is_empty() { 0 } else { level })
                .for_each(|_| out.extend(indent.bytes()));
        };
        let is_wide = !matches!(self, Self::Line { is_wide: false });
        for (at, token) in tokens.iter().enumerate() {
            let is_empty =
                |open: &[u8], close: &[u8]| matches!((open, close), (b"[", b"]") | (b"{", b"}"));
            let before = at.checked_sub(1).map(|at| tokens[at]);
            match *token {
                b"[" | b"{" => {
                    out.extend(*token);
                    level += 1;
                    if tokens
                        .get(at + 1)
                        .is_some_and(|next| !is_empty(token, next))
                    {
                        new_line(&mut out, level);
                    }
                }
                b"]" | b"}" => {
                    level -= 1;
                    if before.is_some_and(|before| !is_empty(before, token)) {
                        new_line(&mut out, level);
                    }
                    out.extend(*token);
                }
                b"," => {
                    out.push(b',');
                    if line_end.is_empty() && is_wide {
                        out.push(b' ');
                    }
                    new_line(&mut out, level);
                }
                b":" => {
                    out.push(b':');
                    if is_wide {
                        out.push(b' ');
                    }
                }
                _ => out.extend(*token),
            }
        }
        out
    }
}

/// Whether the first `:` or `,` outside of a text has a space behind it.
fn is_wide(text: &[u8]) -> bool {
    let mut at = 0;
    for token in tokens(text) {
        at += text[at..]
            .windows(token.len())
            .position(|part| part == token)
            .expect("a token is in its text")
            + token.len();
        if matches!(token, b":" | b",") {
            return text.get(at) == Some(&b' ');
        }
    }
    false
}

/// The parts of a valid text without the white space between them.
fn tokens(text: &[u8]) -> Vec<&[u8]> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(&byte) = text.get(at) {
        let from = at;
        at += 1;
        match byte {
            b' ' | b'\t' | b'\n' | b'\r' => continue,
            b'"' => {
                while text[at] != b'"' {
                    at += if text[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            b'[' | b']' | b'{' | b'}' | b':' | b',' => {}
            _ => {
                let is_in = |byte: &u8| byte.is_ascii_alphanumeric() || b"+-.".contains(byte);
                while text.get(at).is_some_and(is_in) {
                    at += 1;
                }
            }
        }
        found.push(&text[from..at]);
    }
    found
}
