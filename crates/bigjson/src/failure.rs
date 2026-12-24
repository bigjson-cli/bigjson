//! One error type for everything that the server reports to a page.

use bigjson_core::cond::ConditionError;
use bigjson_core::error::{Error, ErrorCode};

use crate::browse::shown_path;
use crate::protocol::{self, TextRange};

/// Why something did not work, ready to be sent as the event `error`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct Failure {
    pub code: protocol::ErrorCode,
    /// A full sentence for the user (spec, section 17).
    pub message: String,
    /// What to underline in the text of a filter. Only with the codes `filter`
    /// and `regex`.
    pub span: Option<TextRange>,
}

impl Failure {
    pub fn new(code: protocol::ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            span: None,
        }
    }
}

/// Keeps the message of the core and maps its code. Every code of
/// [`ErrorCode::ALL`] has the protocol code of the same name. The path of a file
/// that was to be written is the full one, so it is shown as users know it.
impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let error = match error {
            Error::NoSpace { path } => Error::NoSpace {
                path: shown_path(&path).into(),
            },
            Error::Write { path, reason } => Error::Write {
                path: shown_path(&path).into(),
                reason,
            },
            error => error,
        };
        Self::new(from_core(error.code()), error.to_string())
    }
}

/// Also keeps the place of the error in the text.
impl From<ConditionError> for Failure {
    fn from(error: ConditionError) -> Self {
        let span = error.span();
        Self {
            span: Some(TextRange {
                start: span.start as u64,
                end: span.end as u64,
            }),
            ..Self::new(from_core(error.code()), error.to_string())
        }
    }
}

fn from_core(code: ErrorCode) -> protocol::ErrorCode {
    match code {
        ErrorCode::NotFound => protocol::ErrorCode::NotFound,
        ErrorCode::NoPermission => protocol::ErrorCode::NoPermission,
        ErrorCode::IsFolder => protocol::ErrorCode::IsFolder,
        ErrorCode::Encoding => protocol::ErrorCode::Encoding,
        ErrorCode::BadId => protocol::ErrorCode::BadId,
        ErrorCode::ContainerGone => protocol::ErrorCode::ContainerGone,
        ErrorCode::Filter => protocol::ErrorCode::Filter,
        ErrorCode::Regex => protocol::ErrorCode::Regex,
        ErrorCode::TooLarge => protocol::ErrorCode::TooLarge,
        ErrorCode::Changed => protocol::ErrorCode::Changed,
        ErrorCode::Cancelled => protocol::ErrorCode::Cancelled,
        ErrorCode::ReadFailed => protocol::ErrorCode::ReadFailed,
        ErrorCode::Exists => protocol::ErrorCode::Exists,
        ErrorCode::NoSpace => protocol::ErrorCode::NoSpace,
        ErrorCode::WriteFailed => protocol::ErrorCode::WriteFailed,
        ErrorCode::Internal => protocol::ErrorCode::Internal,
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::compile;

    use super::*;

    #[test]
    fn every_code_of_the_core_has_its_code_here() {
        for code in ErrorCode::ALL {
            let text = serde_json::to_value(from_core(code)).expect("a code can be written");
            assert_eq!(text, code.as_str());
        }
    }

    #[test]
    fn the_message_of_the_core_stays() {
        let failure = Failure::from(Error::NotFound {
            path: "a.jsonl".into(),
        });
        assert_eq!(failure.code, protocol::ErrorCode::NotFound);
        assert_eq!(failure.message, "No file at a.jsonl");
        assert_eq!(failure.to_string(), failure.message);
        assert_eq!(failure.span, None);
    }

    #[test]
    fn a_path_that_cannot_be_written_is_shown_as_the_user_knows_it() {
        let (path, shown) = if cfg!(windows) {
            (r"\\?\C:\data\a.json", r"C:\data\a.json")
        } else {
            ("/data/a.json", "/data/a.json")
        };
        let failure = Failure::from(Error::Write {
            path: path.into(),
            reason: std::io::Error::other("the disk is gone"),
        });
        assert_eq!(failure.code, protocol::ErrorCode::WriteFailed);
        assert_eq!(
            failure.message,
            format!("{shown} cannot be written: the disk is gone")
        );
        let failure = Failure::from(Error::NoSpace { path: path.into() });
        assert_eq!(failure.code, protocol::ErrorCode::NoSpace);
        assert_eq!(
            failure.message,
            format!("There is not enough space for {shown}")
        );
    }

    #[test]
    fn an_error_of_a_condition_keeps_its_span() {
        for (text, code, start, end) in [
            ("level ==", protocol::ErrorCode::Filter, 8, 8),
            ("a matches /(?=b)/", protocol::ErrorCode::Regex, 10, 17),
        ] {
            let error = compile(text).err().expect("an error");
            let message = error.to_string();
            let failure = Failure::from(error);
            assert_eq!(failure.code, code, "{text}");
            assert_eq!(failure.message, message);
            assert_eq!(failure.span, Some(TextRange { start, end }), "{text}");
        }
    }
}
