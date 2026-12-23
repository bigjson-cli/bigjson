//! What `cond` needs from the modules `scan` and `formats`, behind one trait.
//! The unit tests put a simple stand-in in its place.

use super::moment::DayExists;

/// The other modules, as `cond` sees them.
pub(super) trait Outside {
    /// Whether a day exists in the calendar.
    const DAY_EXISTS: DayExists;
}

/// The real modules.
pub(super) struct Core;

impl Outside for Core {
    const DAY_EXISTS: DayExists = |_, _, _| todo!("package 2a, last task");
}
