//! A chain as one text.

use super::{ChainError, Link};
use crate::cond::{ConditionError, TextSpan};

/// A chain as one condition that has the same records, for any record: valid, broken or
/// too large to test. The one exception is a member with a name above 16 MiB.
///
/// It can be longer than a filter may be, or have too many regular expressions or
/// levels for one: the caller compiles it to find out.
///
/// # Errors
///
/// As [`compile_chain`](super::compile_chain).
pub fn joined_text(_links: &[Link<'_>]) -> Result<String, ChainError> {
    Err(ChainError {
        link: 0,
        error: ConditionError::Syntax {
            message: "This version of bigjson cannot do this yet.".to_owned(),
            span: TextSpan { start: 0, end: 0 },
        },
    })
}
