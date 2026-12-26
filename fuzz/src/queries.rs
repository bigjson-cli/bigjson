//! `queries`: what the editor says of a query against what compiling says.

use bigjson_core::kind::ContainerKind;
use bigjson_core::query::{analyze, compile, is_all};

/// The sentence of the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Queries {
    /// `analyze` has an error exactly when `compile` has one.
    Analyze,
}

pub fn queries(data: &[u8]) {
    queries_with(data, None);
}

pub fn queries_with(data: &[u8], fault: Option<Queries>) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let cursor = text.encode_utf16().count() / 2;
    let analysis = analyze(text, cursor, ContainerKind::List, false, None);
    // Only that nothing panics: here the columns can be what is wrong.
    let _ = analyze(text, cursor, ContainerKind::Object, true, None);
    let compiled = compile(text);
    // A text without a query has no error for the editor and is refused by `compile`.
    if is_all(text) {
        return;
    }
    if let Ok(query) = &compiled {
        let _ = query.columns();
    }
    let has_error = analysis.error.is_some() != (fault == Some(Queries::Analyze));
    assert_eq!(
        has_error,
        compiled.is_err(),
        "analyze has an error when compile has one: {text:?}"
    );
}
