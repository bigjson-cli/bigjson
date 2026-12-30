//! Reads a message of a page. Nothing in it is to be trusted.

use bigjson_core::limits::MIB;
use bigjson_text::terminal;
use serde::Deserialize;
use serde_json::value::RawValue;

use crate::failure::Failure;
use crate::protocol::{ClientRequest, ErrorCode, RequestMessage};

/// A message above this size is read on a thread of its own.
pub(super) const LARGE_BYTES: usize = MIB as usize;

/// A request, or why there is none. `id` is known as far as it can be read.
pub(super) struct Received {
    pub id: Option<u64>,
    /// The name of the request, for the log.
    pub op: String,
    pub request: Result<ClientRequest, Failure>,
}

/// The part of a message that says what it is. The rest is not looked at.
#[derive(Deserialize)]
struct Head<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    #[serde(borrow)]
    op: Option<&'a RawValue>,
}

pub(super) fn read(text: &str) -> Received {
    let head: Head<'_> = match serde_json::from_str(text) {
        Ok(head) => head,
        Err(error) => {
            return Received {
                id: None,
                op: String::new(),
                request: Err(bad_request(&error.to_string())),
            };
        }
    };
    let id = head.id.and_then(|id| serde_json::from_str(id.get()).ok());
    let op: Option<String> = head.op.and_then(|op| serde_json::from_str(op.get()).ok());
    let op = op.unwrap_or_default();
    let request = serde_json::from_str::<RequestMessage>(text)
        .map(|message| message.request)
        .map_err(|error| bad_request(&error.to_string()));
    Received { id, op, request }
}

pub(super) fn bad_request(reason: &str) -> Failure {
    Failure::said(ErrorCode::BadRequest, terminal::message_unreadable(reason))
}
