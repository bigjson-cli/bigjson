//! What schemas have looked at in one array or object, for `unevaluatedItems` and
//! `unevaluatedProperties` (Schema reference, section 4, row 23).

/// Stands among the [`Marks::order`] for "all".
const ALL: u32 = u32::MAX;

/// The items or keys that were looked at, by their place in the array or the object. What a
/// schema has noted that does not fit after all is taken back.
#[derive(Debug, Default)]
pub(super) struct Marks {
    /// One bit for each place, up to the last one that is noted.
    seen: Vec<u64>,
    has_all: bool,
    /// What was noted, each once, in this order. So it is never longer than the value.
    order: Vec<u32>,
}

fn bit(place: usize) -> (usize, u64) {
    (place / 64, 1 << (place % 64))
}

impl Marks {
    /// How much is noted, for [`take_back`](Self::take_back).
    pub(super) fn len(&self) -> usize {
        self.order.len()
    }

    pub(super) fn mark(&mut self, place: usize) {
        if self.has(place) {
            return;
        }
        let (word, bit) = bit(place);
        if word >= self.seen.len() {
            self.seen.resize(word + 1, 0);
        }
        self.seen[word] |= bit;
        self.order
            .push(u32::try_from(place).expect("there are fewer values than bytes"));
    }

    pub(super) fn mark_all(&mut self) {
        if !self.has_all {
            self.has_all = true;
            self.order.push(ALL);
        }
    }

    /// Forgets all that was noted after there was so much.
    pub(super) fn take_back(&mut self, before: usize) {
        for place in self.order.drain(before..) {
            if place == ALL {
                self.has_all = false;
            } else {
                let (word, bit) = bit(place as usize);
                self.seen[word] &= !bit;
            }
        }
    }

    pub(super) fn has(&self, place: usize) -> bool {
        let (word, bit) = bit(place);
        self.has_all || self.seen.get(word).is_some_and(|seen| seen & bit != 0)
    }

    pub(super) fn has_all(&self) -> bool {
        self.has_all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_noted_can_be_taken_back() {
        let mut marks = Marks::default();
        let seen = |marks: &Marks| (0..200).filter(|&at| marks.has(at)).count();
        marks.mark(3);
        marks.mark(3);
        marks.mark(130);
        assert_eq!((marks.len(), seen(&marks)), (2, 2));
        let before = marks.len();
        marks.mark(3);
        marks.mark(64);
        marks.mark_all();
        marks.mark_all();
        marks.mark(5);
        assert!(marks.has_all() && marks.has(5) && marks.has(1_000_000));
        marks.take_back(before);
        assert!(!marks.has_all());
        assert_eq!((marks.len(), seen(&marks)), (2, 2));
        assert!(marks.has(3) && marks.has(130) && !marks.has(64) && !marks.has(5));
        marks.take_back(0);
        assert_eq!(seen(&marks), 0);
    }
}
