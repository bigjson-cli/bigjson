//! What `cond` needs from the modules `scan` and `formats`, behind one trait.
//! The unit tests put a simple stand-in in its place.

use std::borrow::Cow;

use super::moment::DayExists;
use super::watch::Watch;
use crate::formats::{self, Format};
use crate::path::PathStep;
use crate::scan::{self, Child, Value};

/// The other modules, as `cond` sees them. What scans a text notes that work,
/// and may break off when the signal is set.
pub(super) trait Outside: 'static {
    /// Whether a day exists in the calendar.
    const DAY_EXISTS: DayExists;

    /// Picks the values at some paths out of many texts.
    type Picker;

    fn picker(paths: &[Vec<PathStep>]) -> Self::Picker;

    /// Whether the text is one valid JSON value. If it is, `found` gets what each
    /// path of the picker leads to, in their order. It has one entry for each
    /// path, and nothing in it.
    fn pick(
        picker: &Self::Picker,
        text: &[u8],
        found: &mut [Option<Value>],
        watch: &Watch<'_>,
    ) -> bool;

    /// The items of a valid array, each with what the paths lead to in it.
    fn items<'a>(
        picker: &'a Self::Picker,
        array: &'a [u8],
        watch: &'a Watch<'a>,
    ) -> impl PickedItems + 'a;

    /// Whether the text is one valid JSON value.
    fn is_json(text: &[u8], watch: &Watch<'_>) -> bool;

    /// The items or members of a valid value. Members with the same name are all
    /// given. Other values have none.
    fn children<'a>(text: &'a [u8], watch: &'a Watch<'a>) -> impl Iterator<Item = Child> + 'a;

    /// The text that a valid JSON string stands for. `literal` has the quotes.
    fn decode(literal: &[u8]) -> Cow<'_, str>;

    fn has_format(format: Format, text: &str) -> bool;
}

/// The items of an array, one after the other.
pub(super) trait PickedItems {
    /// The next one. `found` gets one entry for each path. All spans count from
    /// the start of the array.
    fn next(&mut self, found: &mut Vec<Option<Value>>) -> Option<Value>;
}

impl PickedItems for scan::Items<'_> {
    fn next(&mut self, found: &mut Vec<Option<Value>>) -> Option<Value> {
        Self::next(self, found)
    }
}

/// The real modules.
pub(super) struct Core;

impl Outside for Core {
    const DAY_EXISTS: DayExists = formats::day_exists;

    type Picker = scan::Picker;

    fn picker(paths: &[Vec<PathStep>]) -> Self::Picker {
        scan::Picker::new(paths)
    }

    fn pick(
        picker: &Self::Picker,
        text: &[u8],
        found: &mut [Option<Value>],
        watch: &Watch<'_>,
    ) -> bool {
        watch.scans(text)
            && matches!(
                picker.pick_within(text, found, watch.cancel()),
                Some(Ok(()))
            )
    }

    fn items<'a>(
        picker: &'a Self::Picker,
        array: &'a [u8],
        watch: &'a Watch<'a>,
    ) -> impl PickedItems + 'a {
        watch.scans(array);
        picker.items(array, watch.cancel())
    }

    fn is_json(text: &[u8], watch: &Watch<'_>) -> bool {
        watch.scans(text)
            && matches!(
                scan::validate_within(text, Some(watch.cancel())),
                Some(Ok(_))
            )
    }

    fn children<'a>(text: &'a [u8], watch: &'a Watch<'a>) -> impl Iterator<Item = Child> + 'a {
        watch.scans(text);
        // A valid value has no fault, so nothing is left out.
        scan::children_within(text, Some(watch.cancel())).map_while(Result::ok)
    }

    fn decode(literal: &[u8]) -> Cow<'_, str> {
        scan::decode_string(literal)
    }

    fn has_format(format: Format, text: &str) -> bool {
        format.matches(text)
    }
}
