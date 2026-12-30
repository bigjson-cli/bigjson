//! Whether the time for some work grows with its size, for tests. A number of seconds would say
//! something about the machine, too.

use std::time::Duration;

/// How much larger the larger work is.
const TIMES: usize = 8;

/// So often as long it may take. With the square of the size it would be 64 times.
const LONGER_MAX: u32 = 24;

/// So many times both are measured before the time is called right, and before it is not.
const ROUNDS_LEAST: usize = 3;
const ROUNDS_MOST: usize = 12;

/// Fails when work of the size `most` takes far longer than the eighth of it says. Other tests
/// run beside this one, and that only makes a time longer: both are measured in turns, and the
/// shortest time of each counts.
#[track_caller]
pub(crate) fn assert_grows_with_its_size(most: usize, mut work: impl FnMut(usize) -> Duration) {
    let (mut small, mut large) = (Duration::MAX, Duration::MAX);
    for round in 1..=ROUNDS_MOST {
        small = small.min(work(most / TIMES));
        large = large.min(work(most));
        if round >= ROUNDS_LEAST && large <= LONGER_MAX * small {
            return;
        }
    }
    panic!("{large:?} for {most}, and {small:?} for {}", most / TIMES);
}
