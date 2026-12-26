//! Pending changes: what a step, a close or a switch says.

/// A step, a close or a second save while a save runs.
pub(crate) const WAIT_FOR_SAVE: &str = "Wait until the save is done";

/// Something would take the pending changes of a file away.
pub(crate) fn would_be_lost(file: &str, changes: u64) -> String {
    let changes = match changes {
        1 => "1 pending change".to_owned(),
        changes => format!("{changes} pending changes"),
    };
    format!("{file} has {changes}, which would be lost")
}

/// Before another session is opened. `others`: so many more files have changes.
pub(crate) fn discard_and_switch(file: &str, others: usize) -> String {
    match others {
        0 => format!("{file} has pending changes. Discard them and switch?"),
        1 => format!("{file} and 1 other file have pending changes. Discard them and switch?"),
        n => format!("{file} and {n} other files have pending changes. Discard them and switch?"),
    }
}
