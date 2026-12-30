//! The kinds of violations of one schema, with their numbers (Schema reference, section 9).

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};

use crate::limits::VIOLATION_KINDS_MAX;

/// The number of "other kinds": of all that came when the table was full.
pub const OTHER_KINDS: u32 = 0;

/// Gives each kind a number, up to [`VIOLATION_KINDS_MAX`] of them. All passes that use one
/// schema share one table, so a number means the same in each of their results.
#[derive(Debug, Default)]
pub struct KindTable {
    known: RwLock<HashMap<Box<str>, u32>>,
}

impl KindTable {
    /// The number of a kind, from 1. [`OTHER_KINDS`] when the table is full.
    pub fn number(&self, kind: &str) -> u32 {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(&number) = known.get(kind) {
            return number;
        }
        let is_full = known.len() == VIOLATION_KINDS_MAX;
        drop(known);
        if is_full {
            return OTHER_KINDS;
        }
        let mut known = self.known.write().unwrap_or_else(PoisonError::into_inner);
        let next = u32::try_from(known.len() + 1).unwrap_or(OTHER_KINDS);
        match known.get(kind) {
            Some(&number) => number,
            None if known.len() == VIOLATION_KINDS_MAX => OTHER_KINDS,
            None => {
                known.insert(kind.into(), next);
                next
            }
        }
    }

    /// The names of these numbers; `None` for [`OTHER_KINDS`].
    #[must_use]
    pub fn names(&self) -> HashMap<u32, String> {
        let known = self.known.read().unwrap_or_else(PoisonError::into_inner);
        let names = known.iter();
        names
            .map(|(kind, &number)| (number, kind.to_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_table_keeps_its_numbers() {
        let table = KindTable::default();
        for turn in 0..2 {
            for number in 1..=VIOLATION_KINDS_MAX {
                let given = table.number(&format!("k{number}"));
                assert_eq!(given as usize, number, "turn {turn}");
            }
            assert_eq!(table.number("one more"), OTHER_KINDS);
        }
        let names = table.names();
        assert_eq!(names.len(), VIOLATION_KINDS_MAX);
        assert_eq!(names[&7], "k7");
        assert_eq!(names.get(&OTHER_KINDS), None);
    }
}
