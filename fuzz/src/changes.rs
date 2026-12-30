//! `changes`: the pending changes of a file against a model that is written from section 10
//! of the design spec. [`crate::play`] says how an input is read.

use crate::model::Belongs;
use crate::play::{Changed, Checked, Input, Play};

pub fn changes(data: &[u8]) {
    changes_with(data, None, false);
}

/// `is_strict`: also the fault is told that `docs/HANDOFF.md` holds, where an edit moves to
/// another member. Without it such an input ends in peace, so that others are found.
pub fn changes_with(data: &[u8], fault: Option<Changed>, is_strict: bool) {
    held(data, fault, is_strict, |play| {
        play.go()?;
        play.undo_all()
    });
}

/// Runs `test`, and once more against the model of the held fault when it fails.
pub(crate) fn held(
    data: &[u8],
    fault: Option<Changed>,
    is_strict: bool,
    test: impl Fn(&mut Play) -> Checked,
) {
    let run = |belongs| match Input::read(data).and_then(|input| Play::new(input, belongs, fault)) {
        Some(mut play) => test(&mut play),
        None => Ok(()),
    };
    if let Err(message) = run(Belongs::WhereMade)
        && (is_strict || run(Belongs::Newest).is_err())
    {
        panic!("{message}");
    }
}
