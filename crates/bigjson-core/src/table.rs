//! The bytes of an output in each format: JSONL, JSON, CSV and TSV (design spec, section
//! 11a, "Formats"; Queries reference, "Tables" and "JSONL and JSON").

mod json;

use json::Writer;

use crate::query::{TableColumn, Value};
use crate::scan;

/// The formats of an export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Format {
    /// One output on each line.
    Jsonl,
    /// One array of the outputs.
    Json,
    /// A table with commas (RFC 4180).
    Csv,
    /// A table with tabs.
    Tsv,
}

impl Format {
    /// Whether it is a table, which needs columns.
    #[must_use]
    pub fn is_table(self) -> bool {
        matches!(self, Self::Csv | Self::Tsv)
    }
}

/// What stands for a value that is not there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Missing {
    /// Nothing.
    #[default]
    Omit,
    /// This JSON value, compact. Made by [`write`](Self::write) only.
    Write(String),
}

impl Missing {
    /// `None` when the text is not one JSON value.
    #[must_use]
    pub fn write(json: &str) -> Option<Self> {
        let value = scan::validate(json.as_bytes()).ok()?;
        let mut out = Vec::new();
        let mut writer = Writer::new(&mut out, usize::MAX);
        writer.compact(&json.as_bytes()[value.span.range()]).ok()?;
        Some(Self::Write(json::into_text(out)))
    }
}

/// How outputs are written.
#[derive(Clone, Debug)]
pub struct Form {
    format: Format,
    missing: Missing,
    #[expect(dead_code, reason = "no table is written yet")]
    columns: Vec<TableColumn>,
    #[expect(dead_code, reason = "no table is written yet")]
    has_guard: bool,
    #[expect(dead_code, reason = "no table is written yet")]
    is_for_excel: bool,
}

impl Form {
    /// `columns` is empty for JSONL and JSON, and never for a table.
    #[must_use]
    pub fn new(format: Format, missing: Missing, columns: Vec<TableColumn>) -> Self {
        Self {
            format,
            missing,
            columns,
            has_guard: true,
            is_for_excel: false,
        }
    }

    /// Whether a text cell that a spreadsheet would run gets a `'`. At first it does.
    #[must_use]
    pub fn with_guard(self, guard: bool) -> Self {
        Self {
            has_guard: guard,
            ..self
        }
    }

    /// Whether a table begins with the mark that Excel needs. At first it does not.
    #[must_use]
    pub fn for_excel(self, excel: bool) -> Self {
        Self {
            is_for_excel: excel,
            ..self
        }
    }

    /// What stands around the outputs.
    #[must_use]
    pub fn frame(&self) -> Frame {
        let (head, lead, tail, empty): (&[u8], &[u8], &[u8], &[u8]) = match self.format {
            Format::Json => (b"[\n", b",\n", b"\n]\n", b"[]\n"),
            Format::Jsonl | Format::Csv | Format::Tsv => (b"", b"", b"", b""),
        };
        Frame {
            head: head.to_vec(),
            lead,
            tail,
            empty: empty.to_vec(),
        }
    }

    /// Appends one output with its lead and what ends it, and no more than `most` bytes
    /// besides these two. When the answer is not [`Written::Yes`], `out` is as before.
    ///
    /// The limit holds while it writes, and the text is never measured afterwards: made
    /// values share their parts, so a small one can have a text without end.
    pub fn write(&self, output: &Value<'_>, out: &mut Vec<u8>, most: usize) -> Written {
        if matches!((output, &self.missing), (Value::Missing, Missing::Omit)) {
            return Written::LeftOut;
        }
        let before = out.len();
        let (lead, end): (&[u8], &[u8]) = match self.format {
            Format::Jsonl => (b"", b"\n"),
            Format::Json => (b",\n", b""),
            Format::Csv | Format::Tsv => return Written::TooLarge,
        };
        out.extend_from_slice(lead);
        let mut writer = Writer::new(out, most);
        if writer.json(output, &self.missing).is_err() {
            out.truncate(before);
            return Written::TooLarge;
        }
        out.extend_from_slice(end);
        Written::Yes
    }
}

/// What became of an output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Written {
    /// It is written.
    Yes,
    /// It is not there, and is left out.
    LeftOut,
    /// It takes more bytes than it may.
    TooLarge,
}

/// What stands around the outputs in a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Before the first output.
    pub head: Vec<u8>,
    /// Each output begins with it. That of the first one in the file is taken away.
    pub lead: &'static [u8],
    /// After the last output.
    pub tail: &'static [u8],
    /// The whole file when there is no output.
    pub empty: Vec<u8>,
}

/// The JSON text of a value, as `JSON.stringify` of the language gives it. `Ok(None)` for
/// one that is not there, `Err(TooLarge)` as soon as it takes more than `most` bytes.
#[allow(dead_code, reason = "a query that runs needs it")]
pub(crate) fn json_text(value: &Value<'_>, most: usize) -> Result<Option<String>, TooLarge> {
    if matches!(value, Value::Missing) {
        return Ok(None);
    }
    let mut out = Vec::new();
    Writer::new(&mut out, most).json(value, &Missing::Omit)?;
    Ok(Some(json::into_text(out)))
}

/// A text would be longer than it may.
pub(crate) struct TooLarge;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_csv_and_tsv_are_tables() {
        let formats = [Format::Jsonl, Format::Json, Format::Csv, Format::Tsv];
        assert_eq!(formats.map(Format::is_table), [false, false, true, true]);
    }
}
