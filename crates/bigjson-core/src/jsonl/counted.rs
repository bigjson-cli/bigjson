//! An index that is made while the lines are written.

/// Counts lines in bytes that come one after the other from the first line on.
pub struct Counter {
    counted: Counted,
}

/// What a [`Counter`] has found: the whole index of a file of lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    pub(super) bytes: u64,
}

impl Counter {
    /// `start` is where the first line starts in the file.
    #[must_use]
    pub fn new(_start: u64) -> Self {
        Self {
            counted: Counted::default(),
        }
    }

    /// The next bytes.
    pub fn add(&mut self, bytes: &[u8]) {
        self.counted.bytes += bytes.len() as u64;
    }

    /// After the last one.
    #[must_use]
    pub fn finish(self) -> Counted {
        self.counted
    }
}
