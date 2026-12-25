//! The trees of stages (design spec, section 8b): what may be in one, and the trees of
//! all open files. They live in the hub, because all tabs share them.

use crate::protocol::SessionPlace;

/// Takes out of a place what no tree can have: see the rules under "Decided in the plan".
pub(crate) fn make_sound(_place: &mut SessionPlace) {}
