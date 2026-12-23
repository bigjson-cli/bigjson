//! What `cond` needs from the modules `scan` and `formats`, behind one trait.
//! The unit tests put a simple stand-in in its place.

use std::borrow::Cow;

use super::moment::DayExists;
use crate::formats::Format;
use crate::path::PathStep;
use crate::scan::{Child, Value};

/// The other modules, as `cond` sees them.
pub(super) trait Outside: 'static {
    /// Whether a day exists in the calendar.
    const DAY_EXISTS: DayExists;

    /// Picks the values at some paths out of many texts.
    type Picker;

    fn picker(paths: &[Vec<PathStep>]) -> Self::Picker;

    /// Whether the text is one valid JSON value. If it is, `found` holds one
    /// entry for each path of the picker, in their order.
    fn pick(picker: &Self::Picker, text: &[u8], found: &mut Vec<Option<Value>>) -> bool;

    /// Whether the text is one valid JSON value.
    fn is_json(text: &[u8]) -> bool;

    /// The items or members of a valid value. Members with the same name are all
    /// given. Other values have none.
    fn children(text: &[u8]) -> impl Iterator<Item = Child>;

    /// The text that a valid JSON string stands for. `literal` has the quotes.
    fn decode(literal: &[u8]) -> Cow<'_, str>;

    fn has_format(format: Format, text: &str) -> bool;
}

/// The real modules.
pub(super) struct Core;

/// Until the packages 1b and 1c are there.
fn later<T>() -> T {
    todo!("package 2a, last task")
}

impl Outside for Core {
    const DAY_EXISTS: DayExists = |_, _, _| later();

    type Picker = ();

    /// This one has a body already, because it runs when a condition is
    /// compiled.
    fn picker(_: &[Vec<PathStep>]) -> Self::Picker {}

    fn pick((): &Self::Picker, _: &[u8], _: &mut Vec<Option<Value>>) -> bool {
        later()
    }

    fn is_json(_: &[u8]) -> bool {
        later()
    }

    fn children(_: &[u8]) -> impl Iterator<Item = Child> {
        later::<std::iter::Empty<Child>>()
    }

    fn decode(_: &[u8]) -> Cow<'_, str> {
        later()
    }

    fn has_format(_: Format, _: &str) -> bool {
        later()
    }
}
