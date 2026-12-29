//! A JSON text cut into its values, for looking at them in any order.
//!
//! A schema and a record are both cut in this way. A value takes 24 bytes, and nothing of it
//! is copied: it is known by its place in the list, and what is inside of it stands behind it.

use std::borrow::Cow;

use crate::cancel::Cancel;
use crate::kind::ValueKind;
use crate::scan::machine::{Machine, Step};
use crate::scan::{JsonError, JsonFault, decode_string};

/// After so many values the signal is asked.
const VALUES_PER_LOOK: usize = 4_096;

/// One value. All places are offsets in the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) start: u32,
    pub(crate) end: u32,
    /// The value behind this one and behind all that is inside of it.
    pub(crate) next: u32,
    /// The name of a member with its quotes; empty for an item and for the whole text.
    key_start: u32,
    key_end: u32,
    pub(crate) kind: ValueKind,
}

/// The values of a text in the order in which they begin. The first one is the whole text.
#[derive(Debug, Default)]
pub(crate) struct Tape {
    items: Vec<Item>,
    /// The values that have not ended yet.
    open: Vec<u32>,
}

/// How far [`Tape::fill`] came.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Filled {
    /// All values are there.
    Whole,
    /// There are more values than are allowed, or the text is too long to count its bytes.
    TooMany,
    /// The signal was set.
    Cancelled,
}

/// Whether the places in a text of so many bytes fit into an [`Item`]. There are never more
/// values than bytes.
fn is_in_reach(length: usize) -> bool {
    u32::try_from(length).is_ok()
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "`is_in_reach` was asked first"
)]
fn place(offset: u64) -> u32 {
    offset as u32
}

impl Tape {
    /// Cuts a text of at most `most` values. What was there before goes; its room is used
    /// again. Only after [`Filled::Whole`] may anything else be asked.
    ///
    /// # Errors
    ///
    /// The first fault of the text, when it comes before the value that is one too many.
    pub(crate) fn fill(
        &mut self,
        text: &[u8],
        most: usize,
        cancel: &Cancel,
    ) -> Result<Filled, JsonError> {
        self.items.clear();
        self.open.clear();
        if !is_in_reach(text.len()) {
            return Ok(Filled::TooMany);
        }
        let mut machine = Machine::strict(0);
        let mut key = (0, 0);
        loop {
            match machine.next(text, 0, true) {
                Step::Start { at, kind, .. } => {
                    if self.items.len() == most {
                        return Ok(Filled::TooMany);
                    }
                    if self.items.len().is_multiple_of(VALUES_PER_LOOK) && cancel.is_cancelled() {
                        return Ok(Filled::Cancelled);
                    }
                    let index = place(self.items.len() as u64);
                    self.open.push(index);
                    let (key_start, key_end) = std::mem::take(&mut key);
                    self.items.push(Item {
                        start: place(at),
                        end: place(at),
                        next: index + 1,
                        key_start,
                        key_end,
                        kind,
                    });
                }
                Step::Key { span, .. } => key = (place(span.start), place(span.end)),
                Step::End { at, .. } => {
                    let next = place(self.items.len() as u64);
                    if let Some(index) = self.open.pop() {
                        let item = &mut self.items[index as usize];
                        item.end = place(at);
                        item.next = next;
                    }
                }
                Step::Done => return Ok(Filled::Whole),
                Step::Fault(error) => return Err(error),
                Step::More => {
                    return Err(JsonError {
                        fault: JsonFault::Incomplete,
                        offset: text.len() as u64,
                    });
                }
            }
        }
    }

    /// How many values there are.
    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// All values, in their order.
    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }

    pub(crate) fn item(&self, at: u32) -> &Item {
        &self.items[at as usize]
    }

    pub(crate) fn kind(&self, at: u32) -> ValueKind {
        self.item(at).kind
    }

    /// The items of a list or the members of an object, in their order: also those whose
    /// name comes again.
    pub(crate) fn kids(&self, of: u32) -> Kids<'_> {
        Kids {
            items: &self.items,
            at: of + 1,
            end: self.item(of).next,
        }
    }

    /// The value as it is written. `text` is the one that was cut.
    pub(crate) fn json<'t>(&self, text: &'t [u8], at: u32) -> &'t [u8] {
        let item = self.item(at);
        &text[item.start as usize..item.end as usize]
    }

    /// The name of a member, with its quotes, as it is written.
    pub(crate) fn key<'t>(&self, text: &'t [u8], at: u32) -> &'t [u8] {
        let item = self.item(at);
        &text[item.key_start as usize..item.key_end as usize]
    }

    /// The name of a member.
    pub(crate) fn name<'t>(&self, text: &'t [u8], at: u32) -> Cow<'t, str> {
        decode_string(self.key(text, at))
    }

    /// What a text says; `None` for another value.
    pub(crate) fn text<'t>(&self, text: &'t [u8], at: u32) -> Option<Cow<'t, str>> {
        (self.kind(at) == ValueKind::String).then(|| decode_string(self.json(text, at)))
    }
}

/// The iterator of [`Tape::kids`].
#[derive(Clone)]
pub(crate) struct Kids<'a> {
    items: &'a [Item],
    at: u32,
    end: u32,
}

impl Iterator for Kids<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.at >= self.end {
            return None;
        }
        let at = self.at;
        self.at = self.items[at as usize].next;
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::generated;
    use crate::scan::{children, validate};

    fn cut(text: &[u8]) -> Tape {
        let mut tape = Tape::default();
        let filled = tape.fill(text, usize::MAX, &Cancel::new());
        assert_eq!(filled, Ok(Filled::Whole));
        tape
    }

    /// Compares a value and all that is inside of it with what the scanner says.
    fn is_as_scanned(tape: &Tape, text: &[u8], at: u32) {
        let json = tape.json(text, at);
        let value = validate(json).expect("it is valid");
        assert_eq!((value.span.start, value.span.end), (0, json.len() as u64));
        assert_eq!(value.kind, tape.kind(at));
        let scanned: Vec<_> = children(json).map(|child| child.expect("valid")).collect();
        let kids: Vec<u32> = tape.kids(at).collect();
        assert_eq!(scanned.len(), kids.len());
        let base = u64::from(tape.item(at).start);
        for (child, kid) in scanned.iter().zip(kids) {
            let item = tape.item(kid);
            let span = (child.value.span.start, child.value.span.end);
            assert_eq!(
                span,
                (u64::from(item.start) - base, u64::from(item.end) - base)
            );
            let key = child.key.map_or(&b""[..], |key| {
                &json[usize::try_from(key.start).unwrap()..usize::try_from(key.end).unwrap()]
            });
            assert_eq!(tape.key(text, kid), key);
            is_as_scanned(tape, text, kid);
        }
    }

    proptest! {
        #[test]
        fn the_values_are_those_of_the_scanner(json in generated::json(), spaces in prop::collection::vec(any::<u8>(), 0..9)) {
            let text = json.spaced(&spaces);
            let tape = cut(text.as_bytes());
            is_as_scanned(&tape, text.as_bytes(), 0);
            prop_assert_eq!(tape.item(0).next as usize, tape.len());
        }
    }

    #[test]
    fn there_is_a_most_of_values() {
        let mut tape = Tape::default();
        let mut fill = |text: &[u8], most| tape.fill(text, most, &Cancel::new());
        assert_eq!(fill(b"[1,{\"a\":2}]", 4), Ok(Filled::Whole));
        assert_eq!(fill(b"[1,{\"a\":2}]", 3), Ok(Filled::TooMany));
        // A fault counts only when it comes before.
        assert_eq!(fill(b"[1,2,x", 2), Ok(Filled::TooMany));
        let fault = fill(b"[1,x,2", 2).expect_err("it is broken");
        assert_eq!((fault.fault, fault.offset), (JsonFault::Unexpected, 3));
        // The room is used again, and nothing of before is left.
        assert_eq!(fill(b"7", 1), Ok(Filled::Whole));
        assert_eq!(tape.len(), 1);
    }

    #[test]
    fn a_signal_ends_it() {
        let cancel = Cancel::new();
        cancel.cancel();
        let mut tape = Tape::default();
        assert_eq!(tape.fill(b"1", 9, &cancel), Ok(Filled::Cancelled));
    }

    #[test]
    fn a_text_has_a_most_of_bytes() {
        assert!(is_in_reach(u32::MAX as usize));
        assert!(!is_in_reach(u32::MAX as usize + 1));
    }

    #[test]
    fn a_value_is_small() {
        assert_eq!(size_of::<Item>(), 24);
    }
}
