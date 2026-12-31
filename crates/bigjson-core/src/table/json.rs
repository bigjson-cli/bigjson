//! A value as compact JSON, written to the end of a buffer and never beyond a limit
//! (Queries reference, "Values" and "JSONL and JSON").

use super::{Missing, TooLarge};
use crate::kind::ValueKind;
use crate::query::Value;
use crate::scan::text::is_space;

/// What a member that is left out counts there, in bytes. It takes about as long.
const MEMBER_BYTES: u64 = 8;

/// Appends to a buffer, up to a limit. After an error the buffer holds a part of what
/// was asked for: whoever made the writer takes it away.
pub(super) struct Writer<'o> {
    pub(super) out: &'o mut Vec<u8>,
    /// The length that the buffer may have at most.
    end: usize,
    /// What may still be gone over without a byte.
    skips: &'o mut u64,
}

impl<'o> Writer<'o> {
    /// A writer that appends no more than `most` bytes, and takes what it goes over
    /// without a byte from `skips`.
    pub(super) fn new(out: &'o mut Vec<u8>, most: usize, skips: &'o mut u64) -> Self {
        let end = out.len().saturating_add(most);
        Self { out, end, skips }
    }

    /// Whether so many bytes more fit.
    pub(super) fn fits(&self, bytes: usize) -> Result<(), TooLarge> {
        if bytes <= self.end - self.out.len() {
            Ok(())
        } else {
            Err(TooLarge)
        }
    }

    pub(super) fn push(&mut self, bytes: &[u8]) -> Result<(), TooLarge> {
        self.fits(bytes.len())?;
        self.out.extend_from_slice(bytes);
        Ok(())
    }

    fn skip(&mut self, bytes: u64) -> Result<(), TooLarge> {
        let left = self.skips.checked_sub(bytes);
        // What is used up stays so, also for a smaller part.
        *self.skips = left.unwrap_or(0);
        left.map(|_| ()).ok_or(TooLarge)
    }

    /// The JSON of a value. It calls itself for made values only, and these are at most
    /// [`QUERY_VALUE_MAX_DEPTH`](crate::limits::QUERY_VALUE_MAX_DEPTH) levels deep.
    pub(super) fn json(&mut self, value: &Value<'_>, missing: &Missing) -> Result<(), TooLarge> {
        match value {
            Value::Missing => match missing {
                Missing::Omit => self.push(b"null"),
                Missing::Write(json) => self.push(json.as_bytes()),
            },
            Value::Null => self.push(b"null"),
            Value::Boolean(true) => self.push(b"true"),
            Value::Boolean(false) => self.push(b"false"),
            Value::Number(number) => self.push(number.to_json().as_bytes()),
            Value::Text(text) => self.text(text),
            Value::Json(ValueKind::Array | ValueKind::Object, raw) => self.compact(raw.bytes()),
            Value::Json(_, raw) => self.push(raw.bytes()),
            Value::List(items) => {
                self.push(b"[")?;
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        self.push(b",")?;
                    }
                    self.json(item, missing)?;
                }
                self.push(b"]")
            }
            Value::Object(members) => {
                self.push(b"{")?;
                let mut is_first = true;
                for (name, value) in members.iter() {
                    if matches!((value, missing), (Value::Missing, Missing::Omit)) {
                        self.skip(MEMBER_BYTES)?;
                        continue;
                    }
                    if !is_first {
                        self.push(b",")?;
                    }
                    is_first = false;
                    self.text(name)?;
                    self.push(b":")?;
                    self.json(value, missing)?;
                }
                self.push(b"}")
            }
        }
    }

    /// A made text or name, with the escapes of `JSON.stringify`.
    fn text(&mut self, text: &str) -> Result<(), TooLarge> {
        self.push(b"\"")?;
        let mut rest = text.as_bytes();
        let is_special = |byte: &u8| matches!(byte, 0..=0x1f | b'"' | b'\\');
        while let Some(at) = rest.iter().position(is_special) {
            self.push(&rest[..at])?;
            let hex = |digit: u8| b"0123456789abcdef"[usize::from(digit)];
            let short = match rest[at] {
                b'\x08' => b'b',
                b'\t' => b't',
                b'\n' => b'n',
                b'\x0c' => b'f',
                b'\r' => b'r',
                sign @ (b'"' | b'\\') => sign,
                other => {
                    self.push(&[b'\\', b'u', b'0', b'0', hex(other >> 4), hex(other & 15)])?;
                    rest = &rest[at + 1..];
                    continue;
                }
            };
            self.push(&[b'\\', short])?;
            rest = &rest[at + 1..];
        }
        self.push(rest)?;
        self.push(b"\"")
    }

    /// A valid JSON value as it is written, without the white space outside of its
    /// texts. It can be nested without limit, so nothing here calls itself.
    pub(super) fn compact(&mut self, json: &[u8]) -> Result<(), TooLarge> {
        let (mut start, mut at) = (0, 0);
        while let Some(&byte) = json.get(at) {
            if byte == b'"' {
                at += string_length(&json[at..]);
            } else if is_space(byte) {
                self.push(&json[start..at])?;
                start = at;
                while json.get(at).is_some_and(|&byte| is_space(byte)) {
                    at += 1;
                }
                self.skip((at - start) as u64)?;
                start = at;
            } else {
                at += 1;
            }
        }
        self.push(&json[start..])
    }
}

/// The length of the JSON string at the start of `text`, with its quotes.
fn string_length(text: &[u8]) -> usize {
    let mut at = 1;
    while let Some(found) = memchr::memchr2(b'"', b'\\', text.get(at..).unwrap_or_default()) {
        if text[at + found] == b'"' {
            return at + found + 1;
        }
        at += found + 2;
    }
    text.len()
}

/// What a writer has written, as text.
pub(super) fn into_text(bytes: Vec<u8>) -> String {
    // The parts of a valid record are UTF-8, and so is all that is made.
    String::from_utf8(bytes)
        .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::rc::Rc;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::limits::MIB;
    use crate::query::{Raw, TableColumn};
    use crate::table::{Form, Format, Written, json_text, json_text_within};

    fn list(items: Vec<Value<'_>>) -> Value<'_> {
        Value::List(Rc::new(items))
    }

    fn object<'a>(members: Vec<(&'a str, Value<'a>)>) -> Value<'a> {
        let named = |(name, value)| (Cow::Borrowed(name), value);
        Value::Object(Rc::new(members.into_iter().map(named).collect()))
    }

    fn stringify(value: &Value<'_>) -> Option<String> {
        let text = json_text(value, 1_000);
        text.unwrap_or_else(|TooLarge| panic!("it is short: {value:?}"))
    }

    #[test]
    fn json_text_leaves_the_setting_alone() {
        let value = object(vec![
            ("a", Value::Missing),
            ("b", list(vec![Value::Missing])),
        ]);
        assert_eq!(stringify(&value).as_deref(), Some(r#"{"b":[null]}"#));
        assert_eq!(stringify(&Value::Missing), None);
        assert_eq!(stringify(&Value::Null).as_deref(), Some("null"));

        let zero = Missing::write("0").expect("it is JSON");
        let mut out = Vec::new();
        let form = Form::new(Format::Jsonl, zero, Vec::new());
        assert_eq!(form.write(&value, &mut out, 1_000), Written::Yes);
        assert_eq!(out, b"{\"a\":0,\"b\":[0]}\n");
    }

    #[test]
    fn a_shared_value_does_not_explode() {
        // Every part of it would take years, so whoever waits decides. In time it is done at once.
        let (done, is_done) = mpsc::channel();
        let test = thread::spawn(move || {
            write_a_shared_value();
            let _ = done.send(());
        });
        let ended = is_done.recv_timeout(Duration::from_secs(60));
        assert_ne!(ended, Err(mpsc::RecvTimeoutError::Timeout), "it explodes");
        test.join().expect("it is told that it is too large");
    }

    fn write_a_shared_value() {
        let shared = (0..60).fold(Value::Null, |inner, _| list(vec![inner.clone(), inner]));
        let most = usize::try_from(MIB).expect("it is small");
        for format in [Format::Jsonl, Format::Json, Format::Csv, Format::Tsv] {
            let column = TableColumn {
                path: vec!["a".to_owned()],
            };
            let (columns, output) = if format.is_table() {
                (vec![column], object(vec![("a", shared.clone())]))
            } else {
                (Vec::new(), shared.clone())
            };
            let form = Form::new(format, Missing::Omit, columns);
            let mut out = b"before".to_vec();
            assert_eq!(form.write(&output, &mut out, most), Written::TooLarge);
            assert_eq!(out, b"before");
            assert!(out.capacity() <= 2 * most, "it stops while it writes");
        }
        assert!(matches!(json_text(&shared, most), Err(TooLarge)));
    }

    #[test]
    fn what_gives_no_byte_has_a_limit_too() {
        let nothing = object(vec![("a", Value::Missing), ("b", Value::Missing)]);
        let blanks = Value::Json(ValueKind::Array, Raw::Record(b"[ \r\n\t    1        ]"));
        for (value, skipped, text) in [(nothing, 16, "{}"), (blanks, 16, "[1]")] {
            let thrice = list(vec![value.clone(), value.clone(), value]);
            let write = |mut skips| {
                let mut out = Vec::new();
                let mut writer = Writer::new(&mut out, 1_000, &mut skips);
                let is_written = writer.json(&thrice, &Missing::Omit).is_ok();
                is_written.then(|| into_text(out))
            };
            assert_eq!(write(3 * skipped - 1), None);
            let expected = format!("[{text},{text},{text}]");
            assert_eq!(write(3 * skipped), Some(expected));
        }
    }

    #[test]
    fn outputs_can_share_what_they_go_over() {
        // Each takes 16 of what may be gone over.
        let nothing = object(vec![("a", Value::Missing), ("b", Value::Missing)]);
        let blanks = Value::Json(ValueKind::Array, Raw::Record(b"[ \r\n\t    1        ]"));
        let column = TableColumn {
            path: vec!["a".to_owned()],
        };
        for value in [nothing, blanks] {
            for format in [Format::Jsonl, Format::Json, Format::Csv, Format::Tsv] {
                let (columns, output) = if format.is_table() {
                    (vec![column.clone()], object(vec![("a", value.clone())]))
                } else {
                    (Vec::new(), value.clone())
                };
                let form = Form::new(format, Missing::Omit, columns);
                let (mut out, mut idle) = (Vec::new(), 31);
                let mut write = |out: &mut _| form.write_within(&output, out, 1_000, &mut idle);
                assert_eq!(write(&mut out), Written::Yes);
                let first = out.clone();
                assert_eq!(write(&mut out), Written::TooLarge);
                assert_eq!(out, first, "the second one is taken away");
                assert_eq!(idle, 0, "what is used up stays so");
                // By itself each output has an allowance of its own.
                assert_eq!(form.write(&output, &mut out, 1_000), Written::Yes);
                assert_eq!(form.write(&output, &mut out, 1_000), Written::Yes);
            }

            let mut idle = 31;
            assert!(json_text_within(&value, 1_000, &mut idle).is_ok());
            assert_eq!(idle, 15);
            assert!(json_text_within(&value, 1_000, &mut idle).is_err());
            assert!(json_text(&value, 1_000).is_ok());
        }
    }
}
