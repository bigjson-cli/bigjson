//! One error type for everything that the server reports to a page.

use bigjson_core::error::{Error, ErrorCode};

use crate::protocol;

/// Why something did not work, ready to be sent as the event `error`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct Failure {
    pub code: protocol::ErrorCode,
    /// A full sentence for the user (spec, section 17).
    pub message: String,
}

impl Failure {
    pub fn new(code: protocol::ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

/// Keeps the message of the core and maps its code. Every code of
/// [`ErrorCode::ALL`] has the protocol code of the same name.
impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::new(from_core(error.code()), error.to_string())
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
        ErrorCode::Internal => protocol::ErrorCode::Internal,
    }
}

#[cfg(test)]
mod tests {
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
    }
}
