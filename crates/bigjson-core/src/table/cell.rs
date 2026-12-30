//! The cells of a table, and how they are found in an output (Queries reference,
//! "Tables").

use std::collections::HashMap;

use super::json::Writer;
use super::{Format, Missing, TooLarge};
use crate::kind::ValueKind;
use crate::query::{TableColumn, Value};
use crate::scan::decode_string;

/// How the cells of a table are written.
#[derive(Clone, Copy)]
pub(super) struct Cells<'f> {
    pub(super) format: Format,
    /// What stands inside of a list or an object for a value that is not there.
    pub(super) missing: &'f Missing,
    /// Whether the table has one column.
    pub(super) is_only: bool,
}

impl Cells<'_> {
    /// Appends the cell of a value. One that is not there is as `null` here.
    pub(super) fn write(
        self,
        value: &Value<'_>,
        has_guard: bool,
        writer: &mut Writer<'_>,
    ) -> Result<(), TooLarge> {
        let start = writer.out.len();
        match value {
            Value::Missing | Value::Null | Value::Json(ValueKind::Null, _) => {}
            Value::Text(text) => plain(text, has_guard, writer)?,
            Value::Json(ValueKind::String, raw) => {
                plain(&decode_string(raw.bytes()), has_guard, writer)?;
            }
            _ => writer.json(value, self.missing)?,
        }
        self.finish(start, writer)
    }

    /// Appends the cell of a name in the first line.
    pub(super) fn name(
        self,
        name: &str,
        has_guard: bool,
        writer: &mut Writer<'_>,
    ) -> Result<(), TooLarge> {
        let start = writer.out.len();
        plain(name, has_guard, writer)?;
        self.finish(start, writer)
    }

    /// Gives the cell that begins at `start` and ends the buffer the quotes and escapes
    /// of the format.
    fn finish(self, start: usize, writer: &mut Writer<'_>) -> Result<(), TooLarge> {
        let cell = &writer.out[start..];
        if self.format == Format::Tsv {
            let added = cell.iter().filter(|&&byte| tsv_escape(byte).is_some());
            let added = added.count();
            if added > 0 {
                writer.fits(added)?;
                widen(writer.out, start, added, 0, tsv_escape);
            }
            return Ok(());
        }
        // Readers pass over an empty line, and a row would be lost.
        let is_lost = self.is_only && cell.is_empty();
        let needs_quotes = |byte: &u8| matches!(byte, b',' | b'"' | b'\r' | b'\n');
        if is_lost || cell.iter().any(needs_quotes) {
            let added = 2 + cell.iter().filter(|&&byte| byte == b'"').count();
            writer.fits(added)?;
            widen(writer.out, start, added, 1, csv_escape);
            writer.out[start] = b'"';
        }
        Ok(())
    }
}

/// A text as it is, behind a `'` when a spreadsheet would run it as a formula. Some pass over a
/// tab or a carriage return before one.
fn plain(text: &str, has_guard: bool, writer: &mut Writer<'_>) -> Result<(), TooLarge> {
    if has_guard && text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        writer.push(b"'")?;
    }
    writer.push(text.as_bytes())
}

/// The two bytes that stand for a byte in a cell in quotes.
fn csv_escape(byte: u8) -> Option<[u8; 2]> {
    (byte == b'"').then_some([b'"'; 2])
}

/// The two bytes that stand for a byte in a cell of TSV.
fn tsv_escape(byte: u8) -> Option<[u8; 2]> {
    let sign = match byte {
        b'\\' => b'\\',
        b'\t' => b't',
        b'\n' => b'n',
        b'\r' => b'r',
        _ => return None,
    };
    Some([b'\\', sign])
}

/// Escapes what stands from `start` on, in its place, from the end to the start. It gets
/// `added` bytes longer, and `around` of them are left at each end. The one at the end is
/// a quote.
fn widen(
    out: &mut Vec<u8>,
    start: usize,
    added: usize,
    around: usize,
    escape: fn(u8) -> Option<[u8; 2]>,
) {
    let mut from = out.len();
    out.resize(from + added, b'"');
    let mut to = out.len() - around;
    while from > start {
        from -= 1;
        let byte = out[from];
        if let Some(pair) = escape(byte) {
            to -= 2;
            out[to..to + 2].copy_from_slice(&pair);
        } else {
            to -= 1;
            out[to] = byte;
        }
    }
}

/// For each name of each column, the place that it has in its object when the members
/// stand in the order of the columns. So they do in what a query makes: its text names
/// them.
pub(super) fn places(columns: &[TableColumn]) -> Vec<Vec<usize>> {
    // For each object the place of each name, and the object that is its value.
    let mut objects: Vec<HashMap<&str, (usize, usize)>> = vec![HashMap::new()];
    let mut all = Vec::with_capacity(columns.len());
    for column in columns {
        let mut inside = 0;
        let mut places = Vec::with_capacity(column.path.len());
        for name in &column.path {
            let next = (objects[inside].len(), objects.len());
            let (place, object) = *objects[inside].entry(name).or_insert(next);
            if object == objects.len() {
                objects.push(HashMap::new());
            }
            places.push(place);
            inside = object;
        }
        all.push(places);
    }
    all
}

/// The value of a column in an output. `None` when its path does not lead through made
/// objects.
pub(super) fn find<'v, 'a>(
    output: &'v Value<'a>,
    column: &TableColumn,
    places: &[usize],
) -> Option<&'v Value<'a>> {
    let mut value = output;
    for (name, &place) in column.path.iter().zip(places) {
        let Value::Object(members) = value else {
            return None;
        };
        let member = members
            .get(place)
            .filter(|(other, _)| other == name)
            .or_else(|| members.iter().find(|(other, _)| other == name))?;
        value = &member.1;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_has_its_place_in_its_object() {
        let columns = |paths: &[&str]| {
            let path = |path: &&str| path.split('/').map(str::to_owned).collect();
            let columns = paths.iter().map(|names| TableColumn { path: path(names) });
            columns.collect::<Vec<_>>()
        };
        let wanted = columns(&["id", "who/id", "who/name/first", "who/x", "a.b", "last/id"]);
        let expected: [&[usize]; 6] = [&[0], &[1, 0], &[1, 1, 0], &[1, 2], &[2], &[3, 0]];
        assert_eq!(places(&wanted), expected);
        assert!(places(&[]).is_empty());
    }
}
