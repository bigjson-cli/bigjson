//! Counts the work of an analysis for the tests: a text can be made so that a loop in a loop
//! takes minutes, and a time tells that badly. Outside of the tests nothing is counted.

#[cfg(test)]
thread_local! {
    static DONE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MOST: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}

/// Tells of steps in a loop: tokens, brackets, fields, or characters of names.
#[cfg_attr(not(test), allow(unused_variables, clippy::missing_const_for_fn))]
pub(super) fn count(steps: usize) {
    #[cfg(test)]
    {
        DONE.set(DONE.get() + steps);
        let most = MOST.get();
        assert!(DONE.get() <= most, "more than {most} steps");
    }
}

/// Runs something that may take so many steps, and gives their number. One step more ends it
/// at once, so that a test fails and does not go on for minutes.
#[cfg(test)]
pub(super) fn steps_of(most: usize, run: impl FnOnce()) -> usize {
    DONE.set(0);
    MOST.set(most);
    run();
    MOST.set(usize::MAX);
    DONE.get()
}
