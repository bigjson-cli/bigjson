//! Whether the time for some work grows with its size, for tests. A number of seconds would say
//! something about the machine, too.

use std::time::Duration;

/// So many small pieces of work are as much as the large one.
const PIECES: usize = 16;

/// So often as long the large one may take. On a busy machine honest work took up to 3.4 times as
/// long, because it does not fit into the caches that a small piece fits into. Work that grows
/// with the square of its size took 14 times and more.
const LONGER_MAX: u32 = 7;

/// So many times both are measured before the time is called right, and before it is not.
const ROUNDS_LEAST: usize = 3;
const ROUNDS_MOST: usize = 12;

/// Fails when work of the size `most` takes far longer than the same work in small pieces.
///
/// Other tests run beside this one, and that only makes a time longer: both are measured in
/// turns, and the shortest time of each counts. All small pieces are taken together, and not one
/// of them: a time of a few milliseconds can pass without a wait for the processor, on a machine
/// where a longer one always has many.
#[track_caller]
pub(crate) fn assert_grows_with_its_size(most: usize, mut work: impl FnMut(usize) -> Duration) {
    let (mut pieces, mut whole) = (Duration::MAX, Duration::MAX);
    for round in 1..=ROUNDS_MOST {
        pieces = pieces.min((0..PIECES).map(|_| work(most / PIECES)).sum());
        whole = whole.min(work(most));
        if round >= ROUNDS_LEAST && whole <= LONGER_MAX * pieces {
            println!("{whole:?} for {most}, and {pieces:?} in {PIECES} pieces, after {round}");
            return;
        }
    }
    panic!("{whole:?} for {most}, and {pieces:?} in {PIECES} pieces");
}
