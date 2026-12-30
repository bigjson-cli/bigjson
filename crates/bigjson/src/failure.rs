//! One error type for everything that the server reports to a page.

use std::fmt::Display;

use bigjson_core::cond::ConditionError;
use bigjson_core::error::{Error, ErrorCode};
use bigjson_core::query::QueryError;

use bigjson_text::{Text, exporting, terminal};

use crate::browse::shown_path;
use crate::protocol::{self, TextRange};

/// Why something did not work, ready to be sent as the event `error`. Only [`Failure::said`]
/// makes one, out of a text of the catalogue.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{text}")]
pub struct Failure {
    code: protocol::ErrorCode,
    text: Text,
    span: Option<TextRange>,
    link: Option<u64>,
}

impl Failure {
    /// `text` is a full sentence for the user (spec, section 17).
    #[must_use]
    pub const fn said(code: protocol::ErrorCode, text: Text) -> Self {
        Self {
            code,
            text,
            span: None,
            link: None,
        }
    }

    /// With what to underline in the text of a filter or a query. Only with the codes
    /// `filter`, `regex` and `query`.
    #[must_use]
    pub fn with_span(self, span: Option<TextRange>) -> Self {
        Self { span, ..self }
    }

    /// With the place in the chain of stages of the filter that is wrong, from 0. The span
    /// counts in its text then.
    #[must_use]
    pub fn with_link(self, link: Option<u64>) -> Self {
        Self { link, ..self }
    }

    #[must_use]
    pub const fn code(&self) -> protocol::ErrorCode {
        self.code
    }

    /// The sentence, for another door.
    #[must_use]
    pub const fn text(&self) -> &Text {
        &self.text
    }

    /// The words of the sentence, for a message of the protocol.
    #[must_use]
    pub fn message(&self) -> &str {
        self.text.as_str()
    }

    #[must_use]
    pub const fn span(&self) -> Option<TextRange> {
        self.span
    }

    #[must_use]
    pub const fn link(&self) -> Option<u64> {
        self.link
    }

    /// For what comes in a later phase.
    pub(crate) fn not_yet() -> Self {
        Self::said(protocol::ErrorCode::Internal, terminal::NOT_YET.clone())
    }

    /// Why an export that becomes a download failed. Its file lies in a folder
    /// of bigjson under a random name, which says nothing to the user, so the
    /// message calls it the download.
    #[must_use]
    pub fn of_download(error: Error) -> Self {
        let not_written = |reason: &dyn Display| {
            Self::said(
                protocol::ErrorCode::WriteFailed,
                exporting::download_not_written(reason),
            )
        };
        match error {
            Error::NoSpace { .. } => Self::said(
                protocol::ErrorCode::NoSpace,
                exporting::NO_SPACE_FOR_DOWNLOAD.clone(),
            ),
            Error::Write { reason, .. } => not_written(&reason),
            // Nobody is to be asked whether to replace it.
            Error::Exists { .. } => not_written(&exporting::NAME_TAKEN.as_str()),
            error => error.into(),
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
        Self::said(from_core(error.code()), error.text())
    }
}

/// Also keeps the place of the error in the text.
impl From<ConditionError> for Failure {
    fn from(error: ConditionError) -> Self {
        let span = error.span();
        let (ConditionError::Syntax { message, .. } | ConditionError::Pattern { message, .. }) =
            &error;
        Self::said(from_core(error.code()), message.clone()).with_span(Some(TextRange {
            start: span.start as u64,
            end: span.end as u64,
        }))
    }
}

/// The same for a query. One that is about no place in its text has no span.
impl From<QueryError> for Failure {
    fn from(error: QueryError) -> Self {
        let span = error.span.map(|span| TextRange {
            start: span.start as u64,
            end: span.end as u64,
        });
        Self::said(from_core(error.code()), error.message).with_span(span)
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
        ErrorCode::Query => protocol::ErrorCode::Query,
        ErrorCode::TooLarge => protocol::ErrorCode::TooLarge,
        ErrorCode::Changed => protocol::ErrorCode::Changed,
        ErrorCode::Cancelled => protocol::ErrorCode::Cancelled,
        ErrorCode::ReadFailed => protocol::ErrorCode::ReadFailed,
        ErrorCode::Exists => protocol::ErrorCode::Exists,
        ErrorCode::NoSpace => protocol::ErrorCode::NoSpace,
        ErrorCode::WriteFailed => protocol::ErrorCode::WriteFailed,
        ErrorCode::CannotReplace => protocol::ErrorCode::CannotReplace,
        ErrorCode::Locked => protocol::ErrorCode::Locked,
        ErrorCode::IndexRefused => protocol::ErrorCode::IndexRefused,
        ErrorCode::Internal => protocol::ErrorCode::Internal,
    }
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::compile;
    use bigjson_core::query::TextSpan;
    use bigjson_text::{Text, exporting, files};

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
        assert_eq!(failure.code(), protocol::ErrorCode::NotFound);
        assert_eq!(failure.message(), files::not_found("a.jsonl").as_str());
        assert_eq!(failure.to_string(), failure.message());
        assert_eq!(failure.span(), None);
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
        assert_eq!(failure.code(), protocol::ErrorCode::WriteFailed);
        assert_eq!(
            failure.message(),
            files::cannot_be_written(shown, "the disk is gone").as_str()
        );
        let failure = Failure::from(Error::NoSpace { path: path.into() });
        assert_eq!(failure.code(), protocol::ErrorCode::NoSpace);
        assert_eq!(failure.message(), files::no_space(shown).as_str());
    }

    #[test]
    fn a_failed_download_does_not_show_where_it_was_written() {
        let path = || std::path::PathBuf::from("/data/cache/downloads/0123456789abcdef");
        for (error, code, message) in [
            (
                Error::NoSpace { path: path() },
                protocol::ErrorCode::NoSpace,
                exporting::NO_SPACE_FOR_DOWNLOAD.clone(),
            ),
            (
                Error::Write {
                    path: path(),
                    reason: std::io::Error::other("the disk is gone"),
                },
                protocol::ErrorCode::WriteFailed,
                exporting::download_not_written("the disk is gone"),
            ),
            (
                Error::Exists { path: path() },
                protocol::ErrorCode::WriteFailed,
                exporting::download_not_written(exporting::NAME_TAKEN.as_str()),
            ),
            (
                Error::Changed,
                protocol::ErrorCode::Changed,
                files::CHANGED.clone(),
            ),
        ] {
            let failure = Failure::of_download(error);
            assert_eq!(failure, Failure::said(code, message));
        }
    }

    #[test]
    fn an_error_of_a_query_keeps_its_span() {
        for (span, range) in [
            (
                Some(TextSpan { start: 18, end: 19 }),
                Some(TextRange { start: 18, end: 19 }),
            ),
            (None, None),
        ] {
            let message = "Unknown name \"x\"".to_owned();
            let failure = Failure::from(QueryError {
                message: Text::data(&message),
                span,
            });
            assert_eq!(failure.code(), protocol::ErrorCode::Query);
            assert_eq!(failure.message(), message);
            assert_eq!(failure.span(), range);
        }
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
            assert_eq!(failure.code(), code, "{text}");
            assert_eq!(failure.message(), message);
            assert_eq!(failure.span(), Some(TextRange { start, end }), "{text}");
        }
    }
}
