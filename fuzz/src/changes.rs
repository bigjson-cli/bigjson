//! `changes`: the pending changes of a file against a model that is written from section 10
//! of the design spec. [`crate::play`] says how an input is read.

use crate::play::{Changed, Checked, Input, Play};

pub fn changes(data: &[u8]) {
    changes_with(data, None);
}

pub fn changes_with(data: &[u8], fault: Option<Changed>) {
    played(data, fault, |play| {
        play.go()?;
        play.undo_all()
    });
}

/// Runs `test` on what the input says.
pub(crate) fn played(data: &[u8], fault: Option<Changed>, test: impl FnOnce(&mut Play) -> Checked) {
    let play = Input::read(data).and_then(|input| Play::new(input, fault));
    if let Some(mut play) = play
        && let Err(message) = test(&mut play)
    {
        panic!("{message}");
    }
}
