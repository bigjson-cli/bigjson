//! For each record of a chunk, which results a part of a condition can have.

use crate::cond::watch::Watch;
use crate::error::Error;

/// Bit `n % 64` of word `n / 64` belongs to record `n`. A record that was not read is
/// in none of the sets, and every other one is in at least one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sets {
    pub(super) can_be_true: Vec<u64>,
    pub(super) can_be_false: Vec<u64>,
    pub(super) can_be_unknown: Vec<u64>,
}

/// Goes through the words of two sets at once.
fn zip(a: &[u64], b: &[u64], join: impl Fn(u64, u64) -> u64) -> Vec<u64> {
    a.iter().zip(b).map(|(&a, &b)| join(a, b)).collect()
}

fn either(a: &[u64], b: &[u64]) -> Vec<u64> {
    zip(a, b, |a, b| a | b)
}

fn both(a: &[u64], b: &[u64]) -> Vec<u64> {
    zip(a, b, |a, b| a & b)
}

impl Sets {
    pub(super) fn negated(self) -> Self {
        Self {
            can_be_true: self.can_be_false,
            can_be_false: self.can_be_true,
            can_be_unknown: self.can_be_unknown,
        }
    }

    /// True where the result is false or unknown, false where it is true.
    pub(super) fn rest(self) -> Self {
        Self {
            can_be_true: either(&self.can_be_false, &self.can_be_unknown),
            can_be_unknown: vec![0; self.can_be_true.len()],
            can_be_false: self.can_be_true,
        }
    }

    /// `and`, for every choice of a result from each side.
    pub(super) fn and(&self, other: &Self) -> Self {
        Self {
            can_be_true: both(&self.can_be_true, &other.can_be_true),
            can_be_false: either(&self.can_be_false, &other.can_be_false),
            // One is unknown, and the other one is not false.
            can_be_unknown: either(
                &both(&self.can_be_unknown, &other.not_only_false()),
                &both(&other.can_be_unknown, &self.not_only_false()),
            ),
        }
    }

    /// `or`, in the same way.
    pub(super) fn or(&self, other: &Self) -> Self {
        Self {
            can_be_true: either(&self.can_be_true, &other.can_be_true),
            can_be_false: both(&self.can_be_false, &other.can_be_false),
            can_be_unknown: either(
                &both(&self.can_be_unknown, &other.not_only_true()),
                &both(&other.can_be_unknown, &self.not_only_true()),
            ),
        }
    }

    fn not_only_false(&self) -> Vec<u64> {
        either(&self.can_be_true, &self.can_be_unknown)
    }

    fn not_only_true(&self) -> Vec<u64> {
        either(&self.can_be_false, &self.can_be_unknown)
    }

    /// Whether every record has the result false. Unknown is something else: `not`
    /// around it stays unknown, and false becomes true.
    pub(super) fn is_all_false(&self) -> bool {
        is_empty(&self.can_be_true) && is_empty(&self.can_be_unknown)
    }

    /// Whether every record has the result true.
    pub(super) fn is_all_true(&self) -> bool {
        is_empty(&self.can_be_false) && is_empty(&self.can_be_unknown)
    }

    /// Notes the work of going through so many words.
    pub(super) fn note(&self, watch: &Watch<'_>) -> Result<(), Error> {
        if watch.go_on(self.can_be_true.len() / 64 + 1) {
            Ok(())
        } else {
            Err(Error::Cancelled)
        }
    }
}

fn is_empty(bits: &[u64]) -> bool {
    bits.iter().all(|&word| word == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One record for each combination of possible results, and one that was not read.
    #[test]
    fn a_rest_of_sets() {
        let has = |result: usize| {
            let records = (0..8).filter(|bits| bits >> result & 1 == 1);
            vec![records.fold(0, |word, record| word | 1 << record)]
        };
        let sets = Sets {
            can_be_true: has(0),
            can_be_false: has(1),
            can_be_unknown: has(2),
        };
        let (yes, no, unknown) = (has(0)[0], has(1)[0], has(2)[0]);
        let rest = sets.rest();
        assert_eq!(rest.can_be_true, [no | unknown]);
        assert_eq!(rest.can_be_false, [yes]);
        assert_eq!(rest.can_be_unknown, [0]);
    }
}
