//! Every text of bigjson that a user can see.
//!
//! The texts are in `texts/`, one file for each area. `cargo texts` writes `src/areas/`
//! and `web/src/texts/` from them. Only this crate can make a [`Text`] out of words.

use std::borrow::Cow;
use std::fmt::{self, Display};

// Written by `cargo texts`, one line for each message, so rustfmt leaves it alone.
#[rustfmt::skip]
mod areas;
pub mod format;

pub use areas::*;

/// A text for the user: a message of the catalogue, or something of the user's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text(Cow<'static, str>);

impl Text {
    pub(crate) const fn fixed(words: &'static str) -> Self {
        Self(Cow::Borrowed(words))
    }

    pub(crate) const fn made(words: String) -> Self {
        Self(Cow::Owned(words))
    }

    /// A name, a path or a value of the user's own, or what the system says. Never words
    /// of bigjson: a reviewer looks at each use.
    #[must_use]
    pub fn data(value: impl Display) -> Self {
        Self::made(value.to_string())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The same text, or its beginning when it has more than `most` characters: a message can
    /// repeat much of what the user has typed.
    #[must_use]
    pub fn cut(self, most: usize) -> Self {
        let Some((end, _)) = self.0.char_indices().nth(most) else {
            return self;
        };
        Self::made(format!("{}…", &self.0[..end]))
    }

    /// Without the signs that hold a name apart. They are for the page: a terminal would show
    /// them.
    #[must_use]
    pub fn for_terminal(&self) -> Self {
        Self::made(self.0.replace(['\u{2068}', '\u{2069}'], ""))
    }
}

impl Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl From<Text> for String {
    fn from(text: Text) -> Self {
        text.0.into_owned()
    }
}
