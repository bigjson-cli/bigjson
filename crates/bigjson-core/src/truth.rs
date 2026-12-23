//! Three-valued logic for tests on records.

/// The result of a test on a record.
///
/// `Unknown` is the result of a test that cannot be answered: it reads a field
/// of a broken record, or the content of a record that is too large to test
/// (design spec, section 8; Conditions reference, section 11). A record
/// matches only on `True`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Truth {
    /// The test holds.
    True,
    /// The test does not hold.
    False,
    /// The test cannot be answered.
    Unknown,
}

impl Truth {
    /// Whether a record with this result matches: only `True` does.
    #[must_use]
    pub fn is_true(self) -> bool {
        self == Self::True
    }

    /// Both. `False` on one side decides, whatever the other side is.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, Self::True) => Self::True,
            _ => Self::Unknown,
        }
    }

    /// Either. `True` on one side decides, whatever the other side is.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }
}

/// `!truth`: `Unknown` stays `Unknown`.
impl std::ops::Not for Truth {
    type Output = Self;

    fn not(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
        }
    }
}

impl From<bool> for Truth {
    fn from(value: bool) -> Self {
        if value { Self::True } else { Self::False }
    }
}
