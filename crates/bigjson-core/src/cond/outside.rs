//! What `cond` needs from the modules `scan` and `formats`, behind one trait.
//! The unit tests put a simple stand-in in its place.

use std::borrow::Cow;

use super::moment::DayExists;
use crate::formats::{self, Format};
use crate::path::PathStep;
use crate::scan::{self, Child, Value};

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

impl Outside for Core {
    const DAY_EXISTS: DayExists = formats::day_exists;

    type Picker = scan::Picker;

    fn picker(paths: &[Vec<PathStep>]) -> Self::Picker {
        scan::Picker::new(paths)
    }

    fn pick(picker: &Self::Picker, text: &[u8], found: &mut Vec<Option<Value>>) -> bool {
        picker.pick(text, found).is_ok()
    }

    fn is_json(text: &[u8]) -> bool {
        scan::validate(text).is_ok()
    }

    fn children(text: &[u8]) -> impl Iterator<Item = Child> {
        // A valid value has no fault, so nothing is left out.
        scan::children(text).map_while(Result::ok)
    }

    fn decode(literal: &[u8]) -> Cow<'_, str> {
        scan::decode_string(literal)
    }

    fn has_format(format: Format, text: &str) -> bool {
        format.matches(text)
    }
}
