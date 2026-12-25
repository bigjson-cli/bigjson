//! Every message of the protocol, read from JSON text and written back. The
//! texts are written by hand from section 12 of the design spec.

use std::collections::BTreeSet;

use bigjson::protocol::{AnswerMessage, ClientRequest, RequestBody, RequestMessage};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod changes;
mod events;
mod fields;
mod files;
mod indexes;
mod queries;
mod sessions;
mod stages;
mod views;

/// Reads the text as a `T`, and checks that the `T` is written as the same JSON.
fn round_trip<T: Serialize + DeserializeOwned>(text: &str) -> T {
    let before: Value = serde_json::from_str(text).expect("the test text is JSON");
    let message: T =
        serde_json::from_str(text).unwrap_or_else(|error| panic!("cannot read {text}: {error}"));
    let after = serde_json::to_value(&message).expect("a message can be written");
    assert_eq!(after, before);
    message
}

/// A round trip of a request message.
fn request(text: &str) -> ClientRequest {
    round_trip::<RequestMessage>(text).request
}

/// A round trip of an answer message to a request of type `R`.
fn answer<R: RequestBody>(text: &str) -> R::Answer {
    round_trip::<AnswerMessage<R::Answer>>(text).answer
}

/// Why a text is not a request message.
fn refusal(text: &str) -> String {
    serde_json::from_str::<RequestMessage>(text)
        .expect_err("this is not a request")
        .to_string()
}

fn examples() -> Vec<&'static str> {
    [
        files::REQUESTS,
        views::REQUESTS,
        fields::REQUESTS,
        changes::REQUESTS,
        sessions::REQUESTS,
        indexes::REQUESTS,
        queries::REQUESTS,
        stages::REQUESTS,
    ]
    .concat()
}

#[test]
fn every_request_survives_a_round_trip() {
    for text in examples() {
        request(text);
    }
}

#[test]
fn every_request_has_an_example() {
    let tested: BTreeSet<String> = examples()
        .into_iter()
        .map(|text| {
            let message: Value = serde_json::from_str(text).expect("the test text is JSON");
            message["op"].as_str().expect("`op` is text").to_owned()
        })
        .collect();
    let known: BTreeSet<String> = ClientRequest::OPS.iter().map(ToString::to_string).collect();
    assert_eq!(tested, known);
}

/// The server answers such a message with the error `bad_request`.
#[test]
fn an_unknown_request_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "view.explode", "view": 3}"#);
    assert!(error.contains("view.explode"), "{error}");
}

#[test]
fn a_missing_field_is_refused_by_name() {
    let error = refusal(r#"{"id": 1, "op": "fs.list", "path": "/data"}"#);
    assert!(error.contains("`all`"), "{error}");
}
