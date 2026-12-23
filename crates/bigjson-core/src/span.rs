//! A run of bytes.

use std::ops::Range;

/// A run of bytes: `start` is the first byte, `end` the one after the last.
///
/// Offsets count from the start of the file or from the start of a text. Each
/// function that returns a span says which. A text in memory is a part of a
/// file, so [`Span::moved`] turns the one into the other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    /// Offset of the first byte.
    pub start: u64,
    /// Offset after the last byte. Never below `start`.
    pub end: u64,
}

impl Span {
    /// The bytes from `start` up to, but not including, `end`.
    ///
    /// # Panics
    ///
    /// When `end` is below `start`.
    #[must_use]
    pub fn new(start: u64, end: u64) -> Self {
        assert!(
            start <= end,
            "a span cannot end before it starts: {start}..{end}"
        );
        Self { start, end }
    }

    /// Number of bytes.
    #[must_use]
    pub fn len(self) -> u64 {
        self.end - self.start
    }

    /// Whether the span holds no byte.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Whether the byte at `offset` is in the span. The byte at `end` is not.
    #[must_use]
    pub fn contains(self, offset: u64) -> bool {
        self.start <= offset && offset < self.end
    }

    /// The same bytes, counted from a place that lies `by` bytes earlier. A
    /// span in a text that starts at offset `by` of a file becomes a span in
    /// the file.
    #[must_use]
    pub fn moved(self, by: u64) -> Self {
        Self::new(self.start + by, self.end + by)
    }

    /// The span as an index into a slice: `&text[span.range()]`.
    ///
    /// # Panics
    ///
    /// When an end does not fit in `usize`, which cannot happen for a span in
    /// a text that is in memory.
    #[must_use]
    pub fn range(self) -> Range<usize> {
        let index = |offset: u64| usize::try_from(offset).expect("the text is in memory");
        index(self.start)..index(self.end)
    }
}
