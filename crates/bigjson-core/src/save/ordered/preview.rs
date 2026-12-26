//! The first outputs of an export, as a text.

use std::borrow::Cow;

use super::{First, Made, Maker, Matching, Preview};
use crate::cancel::Cancel;
use crate::container::{Container, Record};
use crate::error::Error;
use crate::limits::{TESTED_ALONE_ABOVE_BYTES, TESTED_RECORD_MAX_BYTES};
use crate::pass::{Candidate, read_record};
use crate::scan::decode_string;
use crate::source::ReadAt;
use crate::table::Frame;

/// Stands at the end of a text that was cut.
const CUT: &str = "…";

/// Makes a preview. See [`first_outputs`](super::first_outputs).
pub(super) fn first_outputs(
    container: &dyn Container,
    matches: &mut dyn Matching,
    maker: &dyn Maker,
    frame: &Frame,
    most: First,
    cancel: &Cancel,
) -> Result<Preview, Error> {
    let mut shown = Shown {
        text: String::from_utf8_lossy(&frame.head).into_owned(),
        starts: Vec::new(),
        borders: Borders::of(frame),
        most,
    };
    let mut preview = Preview {
        text: String::new(),
        outputs: 0,
        looked: 0,
        skipped: 0,
        failed: 0,
        is_all: false,
    };
    let mut reader = Reader::default();
    'all: while preview.looked < most.records && !shown.is_full() {
        let Some(records) = matches.next(cancel)? else {
            preview.is_all = true;
            break;
        };
        // Asked for each time: the file can have grown.
        let bytes = container.bytes();
        for record in records {
            if preview.looked == most.records || shown.is_full() {
                break 'all;
            }
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            preview.looked += 1;
            let mut out = Vec::new();
            match reader.make(&*bytes, &record, maker, most.bytes, &mut out, cancel)? {
                Made::Outputs(0) => {}
                Made::Outputs(count) => shown.add(&out, count, frame)?,
                Made::Broken => preview.skipped += 1,
                Made::Failed => preview.failed += 1,
            }
        }
    }
    preview.outputs = shown.finish();
    preview.text = if preview.outputs == 0 && preview.is_all {
        // The whole file, when it is known that nothing comes.
        shown.text = String::from_utf8_lossy(&frame.empty).into_owned();
        shown.finish();
        shown.text
    } else {
        shown.text
    };
    Ok(preview)
}

/// Reads records one by one.
#[derive(Default)]
struct Reader {
    text: Vec<u8>,
    key: Vec<u8>,
}

impl Reader {
    fn make(
        &mut self,
        bytes: &dyn ReadAt,
        record: &Record,
        maker: &dyn Maker,
        most: u64,
        out: &mut Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Made, Error> {
        // Whoever finds a record that matches has seen its end.
        let span = record.text().ok_or(Error::Fault)?;
        // As in a walk: such a member is not read, and its name neither.
        let has_short_key = record
            .key
            .is_none_or(|key| key.len() <= TESTED_ALONE_ABOVE_BYTES);
        let is_read = span.len() <= TESTED_RECORD_MAX_BYTES && has_short_key;
        if is_read {
            read_record(bytes, span, &mut self.text, cancel)?;
        }
        let key = match record.key.filter(|_| has_short_key) {
            Some(key) => {
                read_record(bytes, key, &mut self.key, cancel)?;
                Some(decode_string(&self.key))
            }
            None => None,
        };
        let candidate = Candidate {
            text: is_read.then_some(&self.text),
            bytes: span.len(),
            number: record.number.exact(),
            key: key.as_deref(),
        };
        if is_read {
            maker.make(&candidate, out, cancel)
        } else {
            maker.make_beginning(&candidate, (bytes, span), most, out, cancel)
        }
    }
}

/// The text that is shown.
struct Shown {
    text: String,
    /// Where each output begins in it.
    starts: Vec<usize>,
    borders: Borders,
    most: First,
}

impl Shown {
    /// Whether nothing more is shown.
    fn is_full(&self) -> bool {
        self.starts.len() as u64 >= self.most.outputs || self.text.len() as u64 >= self.most.bytes
    }

    /// Adds the outputs of a record, `count` of them, as far as they are wanted.
    fn add(&mut self, out: &[u8], count: u64, frame: &Frame) -> Result<(), Error> {
        let mut out = String::from_utf8_lossy(out);
        if self.starts.is_empty() {
            let without = out.as_bytes().strip_prefix(frame.lead);
            let lead = out.len() - without.ok_or(Error::Fault)?.len();
            out = Cow::Owned(out[lead..].to_owned());
        }
        let left = self.most.outputs - self.starts.len() as u64;
        let mut at = 0;
        for number in 1..=count.min(left) {
            self.starts.push(self.text.len() + at);
            // The last output of a record ends with it, whatever it holds.
            at = if number == count {
                out.len()
            } else {
                self.borders.end_of_first(&out, at)
            };
        }
        self.text.push_str(&out[..at]);
        Ok(())
    }

    /// Cuts the text at its limit. Gives the number of outputs that can be seen.
    fn finish(&mut self) -> u64 {
        if self.text.len() as u64 > self.most.bytes {
            let most = usize::try_from(self.most.bytes).unwrap_or(usize::MAX);
            let end = self
                .text
                .floor_char_boundary(most.saturating_sub(CUT.len()));
            self.text.truncate(end);
            self.text.push_str(CUT);
            self.starts.retain(|&start| start < end);
        }
        self.starts.len() as u64
    }
}

/// How the outputs of one record are told apart. A maker writes them as one run of bytes,
/// in a form of the Queries reference, 12.3 and 13.
enum Borders {
    /// Each begins with this. JSON that was made has no line break in it.
    Lead(&'static str),
    /// Each ends with `\r\n`, which can also stand in a cell, between quotes.
    Csv,
    /// Each ends with `\n`, and has none in it.
    Lines,
}

impl Borders {
    fn of(frame: &Frame) -> Self {
        match std::str::from_utf8(frame.lead) {
            Ok(lead) if !lead.is_empty() => Self::Lead(lead),
            // The line of names ends as all others.
            _ if frame.head.ends_with(b"\r\n") => Self::Csv,
            _ => Self::Lines,
        }
    }

    /// Where the output ends that begins at `start`.
    fn end_of_first(&self, out: &str, start: usize) -> usize {
        let rest = &out[start..];
        let length = match self {
            Self::Lead(lead) => {
                // Its own lead is not there when it is the first one of the file.
                let own = if rest.starts_with(lead) {
                    lead.len()
                } else {
                    0
                };
                rest[own..].find(lead).map(|at| own + at)
            }
            Self::Csv => {
                let mut is_quoted = false;
                let mut before = 0;
                rest.bytes()
                    .position(|byte| {
                        is_quoted ^= byte == b'"';
                        let ends = !is_quoted && (before, byte) == (b'\r', b'\n');
                        before = byte;
                        ends
                    })
                    .map(|at| at + 1)
            }
            Self::Lines => rest.find('\n').map(|at| at + 1),
        };
        start + length.unwrap_or(rest.len())
    }
}
