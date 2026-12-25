//! Regular expression literals (Conditions reference, sections 2.6 and 14.5).

use std::fmt;
use std::sync::Arc;

use regex::RegexBuilder;

use super::search::Search;

/// `/pattern/flags`, compiled.
#[derive(Clone)]
pub(crate) struct Pattern {
    /// What stands between the slashes, as typed.
    pub(super) source: String,
    /// The flags, as typed.
    pub(super) flags: String,
    pub(crate) search: Arc<Search>,
}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/{}", self.source, self.flags)
    }
}

#[cfg(test)]
thread_local! {
    /// How many expressions this thread has compiled.
    pub(super) static COMPILED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The most memory that one compiled expression may need. This is the default of
/// the crate, written down so that it cannot change without a sign.
///
/// It bounds the time of a search only badly. So a long one can be stopped: see
/// [`Search`].
const COMPILED_MAX_BYTES: usize = 10 * 1024 * 1024;

const NOT_VALID: &str = "This regular expression is not valid";

impl Pattern {
    /// Compiles a literal. The error is the message for the user.
    pub(crate) fn new(source: &str, flags: &str) -> Result<Self, String> {
        if let Some(flag) = flags.chars().find(|flag| !"imsx".contains(*flag)) {
            return Err(format!(
                "The flag \"{flag}\" is not supported. Use i, m, s or x"
            ));
        }
        let has = |flag: char| flags.contains(flag);
        if "imsx".chars().any(|flag| flags.matches(flag).count() > 1) {
            return Err(NOT_VALID.to_owned());
        }
        #[cfg(test)]
        COMPILED.with(|compiled| compiled.set(compiled.get() + 1));
        let regex = RegexBuilder::new(source)
            .case_insensitive(has('i'))
            .multi_line(has('m'))
            .dot_matches_new_line(has('s'))
            .ignore_whitespace(has('x'))
            .size_limit(COMPILED_MAX_BYTES)
            .build()
            .map_err(|error| message(&error).to_owned())?;
        Ok(Self {
            source: source.to_owned(),
            flags: flags.to_owned(),
            search: Arc::new(Search::new(regex, source, flags)),
        })
    }
}

/// The crate tells its reasons apart only in the text of the error, in the last
/// line. The text before that line holds the pattern, so it must not be looked
/// at.
fn message(error: &regex::Error) -> &'static str {
    match error {
        regex::Error::CompiledTooBig(_) => "This regular expression is too large",
        regex::Error::Syntax(text) => {
            let reason = text.rsplit("error: ").next().unwrap_or_default();
            if reason.starts_with("look-around") {
                "Look-around such as (?=…) is not supported"
            } else if reason.starts_with("backreferences") {
                "Back-references such as \\1 are not supported"
            } else {
                NOT_VALID
            }
        }
        _ => NOT_VALID,
    }
}
