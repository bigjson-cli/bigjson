//! The bytes of an output in each format: JSONL, JSON, CSV and TSV (design spec, section
//! 11a, "Formats"; Queries reference, "Tables" and "JSONL and JSON").

mod cell;
mod json;

use cell::Cells;
use json::Writer;

use crate::limits::GIB;
use crate::query::{Raw, TableColumn, Value};
use crate::scan;

/// How much the outputs of a record may go over without writing a byte: white space of
/// the file, and members that are left out. Made values share their parts, so the same ones
/// can come again and again, and the limit of the text never ends that. A record whose
/// outputs share nothing comes nowhere near it.
pub(crate) const IDLE_MAX: u64 = GIB;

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
        // White space around a value of the user is no danger: it is read once.
        let mut idle = u64::MAX;
        let mut writer = Writer::new(&mut out, usize::MAX, &mut idle);
        writer.compact(&json.as_bytes()[value.span.range()]).ok()?;
        Some(Self::Write(json::into_text(out)))
    }
}

/// How outputs are written.
#[derive(Clone, Debug)]
pub struct Form {
    format: Format,
    missing: Missing,
    columns: Vec<TableColumn>,
    /// For each column, where the members of its path stand in an output of a query.
    places: Vec<Vec<usize>>,
    /// The whole cell of a value that is not there.
    missing_cell: Vec<u8>,
    has_guard: bool,
    is_for_excel: bool,
}

impl Form {
    /// `columns` is empty for JSONL and JSON, and never for a table. A column leads
    /// through made objects only, as those that the text of a query tells.
    #[must_use]
    pub fn new(format: Format, missing: Missing, columns: Vec<TableColumn>) -> Self {
        let mut form = Self {
            format,
            missing,
            places: cell::places(&columns),
            missing_cell: Vec::new(),
            columns,
            has_guard: true,
            is_for_excel: false,
        };
        form.missing_cell = form.cell_of_missing();
        form
    }

    /// The user has given this value, so the guard never changes it.
    fn cell_of_missing(&self) -> Vec<u8> {
        let value = match &self.missing {
            Missing::Omit => Value::Null,
            Missing::Write(json) => match scan::validate(json.as_bytes()) {
                Ok(value) => {
                    let json = &json.as_bytes()[value.span.range()];
                    Value::Json(value.kind, Raw::Record(json))
                }
                Err(_) => Value::Null,
            },
        };
        self.without_limit(|cells, writer| cells.write(&value, false, writer))
    }

    /// What `write` writes.
    fn without_limit(
        &self,
        write: impl FnOnce(Cells<'_>, &mut Writer<'_>) -> Result<(), TooLarge>,
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut idle = u64::MAX;
        let mut writer = Writer::new(&mut out, usize::MAX, &mut idle);
        let written = write(self.cells(), &mut writer);
        debug_assert!(written.is_ok(), "nothing limits it");
        out
    }

    fn cells(&self) -> Cells<'_> {
        Cells {
            format: self.format,
            missing: &self.missing,
            is_only: self.columns.len() == 1,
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
        match self.format {
            Format::Jsonl => Frame {
                head: Vec::new(),
                lead: b"",
                tail: b"",
                empty: Vec::new(),
            },
            Format::Json => Frame {
                head: b"[\n".to_vec(),
                lead: b",\n",
                tail: b"\n]\n",
                empty: b"[]\n".to_vec(),
            },
            Format::Csv | Format::Tsv => {
                let head = self.head();
                Frame {
                    head: head.clone(),
                    lead: b"",
                    tail: b"",
                    empty: head,
                }
            }
        }
    }

    /// The first line of a table, with the mark before it.
    fn head(&self) -> Vec<u8> {
        self.without_limit(|cells, writer| {
            if self.is_for_excel {
                writer.push("\u{feff}".as_bytes())?;
            }
            for (at, column) in self.columns.iter().enumerate() {
                if at > 0 {
                    writer.push(self.separator())?;
                }
                cells.name(&column.name(), self.has_guard, writer)?;
            }
            writer.push(self.end())
        })
    }

    /// What stands between two cells.
    fn separator(&self) -> &'static [u8] {
        if self.format == Format::Csv {
            b","
        } else {
            b"\t"
        }
    }

    /// What ends an output.
    fn end(&self) -> &'static [u8] {
        match self.format {
            Format::Jsonl | Format::Tsv => b"\n",
            Format::Json => b"",
            Format::Csv => b"\r\n",
        }
    }

    /// Appends one output with its lead and what ends it, and no more than `most` bytes
    /// besides these two. When the answer is not [`Written::Yes`], `out` is as before.
    ///
    /// The limit holds while it writes, and the text is never measured afterwards: made
    /// values share their parts, so a small one can have a text without end.
    pub fn write(&self, output: &Value<'_>, out: &mut Vec<u8>, most: usize) -> Written {
        self.write_within(output, out, most, &mut { IDLE_MAX })
    }

    /// The same, and what is gone over without writing a byte is taken from `idle`. When
    /// that is used up, the answer is [`Written::TooLarge`].
    ///
    /// Whoever writes the outputs of a record begins each record with one [`IDLE_MAX`] and
    /// hands the same `idle` to every call here and to [`json_text_within`]: a record can
    /// give a million outputs that each go over the same blanks. One call has no signal
    /// and can take about a second, so the caller looks at its `cancel` between two.
    pub(crate) fn write_within(
        &self,
        output: &Value<'_>,
        out: &mut Vec<u8>,
        most: usize,
        idle: &mut u64,
    ) -> Written {
        if matches!((output, &self.missing), (Value::Missing, Missing::Omit)) {
            return Written::LeftOut;
        }
        let before = out.len();
        if self.format == Format::Json {
            out.extend_from_slice(b",\n");
        }
        let mut writer = Writer::new(out, most, idle);
        let written = if self.format.is_table() {
            self.row(output, &mut writer)
        } else {
            writer.json(output, &self.missing)
        };
        if written.is_err() {
            out.truncate(before);
            return Written::TooLarge;
        }
        out.extend_from_slice(self.end());
        Written::Yes
    }

    /// The cells of an output. When it is not there itself, none of them is.
    fn row(&self, output: &Value<'_>, writer: &mut Writer<'_>) -> Result<(), TooLarge> {
        let cells = self.cells();
        for (at, (column, places)) in self.columns.iter().zip(&self.places).enumerate() {
            if at > 0 {
                writer.push(self.separator())?;
            }
            match cell::find(output, column, places) {
                None | Some(Value::Missing) => writer.push(&self.missing_cell)?,
                Some(value) => cells.write(value, self.has_guard, writer)?,
            }
        }
        Ok(())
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
    json_text_within(value, most, &mut { IDLE_MAX })
}

/// The same, and what is gone over without writing a byte is taken from `idle`. When that
/// is used up, the answer is `Err(TooLarge)`.
///
/// A query that runs calls this one, with the `idle` of the record that it works on, as
/// [`Form::write_within`] says, and looks at its `cancel` between two calls.
#[allow(dead_code, reason = "a query that runs needs it")]
pub(crate) fn json_text_within(
    value: &Value<'_>,
    most: usize,
    idle: &mut u64,
) -> Result<Option<String>, TooLarge> {
    if matches!(value, Value::Missing) {
        return Ok(None);
    }
    let mut out = Vec::new();
    Writer::new(&mut out, most, idle).json(value, &Missing::Omit)?;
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
