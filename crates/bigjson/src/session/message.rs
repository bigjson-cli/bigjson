//! Reads a message of a page. Nothing in it is to be trusted.

use bigjson_core::limits::MIB;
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

pub(super) fn read(text: &str, read_only: bool) -> Received {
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
    let refused = read_only && id.is_some() && changes_something(&op);
    let request = if refused {
        Err(refused_in_read_only())
    } else {
        serde_json::from_str::<RequestMessage>(text)
            .map(|message| message.request)
            .map_err(|error| bad_request(&error.to_string()))
    };
    Received { id, op, request }
}

/// Looked at before the other fields: with `--read-only` such a request is
/// refused whatever is in it.
fn changes_something(op: &str) -> bool {
    op.starts_with("change.") || op == "save" || op == "save.as"
}

/// For a request that would write something. An `export` does so only with a path.
pub(super) fn refused_in_read_only() -> Failure {
    Failure::new(
        ErrorCode::ReadOnly,
        "bigjson was started with --read-only, so nothing can be changed",
    )
}

pub(super) fn bad_request(reason: &str) -> Failure {
    Failure::new(
        ErrorCode::BadRequest,
        format!("The message cannot be read: {reason}"),
    )
}
