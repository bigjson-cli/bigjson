//! How long some work takes, for tests that compare it with other work. A number of seconds
//! would say something about the machine, too.

use std::time::Duration;

/// The time that the processor has worked for this thread. The waits for it, while others have
/// it, do not count: they hit a long piece of work, and a short one passes between them.
#[cfg(unix)]
pub(crate) fn worked() -> Duration {
    use rustix::time::{ClockId, clock_gettime};

    let time = clock_gettime(ClockId::ThreadCPUTime);
    Duration::try_from(time).expect("it is not negative")
}

/// Always the same here, so that no comparison finds anything: without `unsafe` code only the
/// time that passes is known, and other programs alone can make that any number of times longer.
/// What the comparisons look for is the same on every system, and the others find it.
#[cfg(not(unix))]
pub(crate) fn worked() -> Duration {
    Duration::ZERO
}

/// So many small pieces of work are as much as the large one.
const PIECES: usize = 16;

/// So often as long the large one may take. Honest work takes a few times as long, because it
/// does not fit into the caches that a small piece fits into. Work that grows with the square of
/// its size took 14 times and more.
const LONGER_MAX: u32 = 7;

/// So many times both are measured before the time is called right, and before it is not.
const ROUNDS_LEAST: usize = 3;
const ROUNDS_MOST: usize = 12;

/// Fails when work of the size `most` takes far longer than the same work in small pieces. `work`
/// says how long it has [`worked`].
///
/// Other tests run beside this one, and that only makes a time longer: both are measured in
/// turns, and the shortest time of each counts.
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
