//! `scan`: the scanner against `serde_json` and against itself.

use bigjson_core::kind::ValueKind;
use bigjson_core::path::PathStep;
use bigjson_core::scan::{
    JsonError, JsonFault, Picker, Spacing, children, decode_string, one_line, validate,
};

/// A sentence of the oracle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scan {
    /// `validate` and `serde_json` agree.
    Agrees,
    /// `Picker::pick` has the same error as `validate`.
    Pick,
    /// Every child of a valid value is valid, and its key decodes.
    Child,
    /// `one_line` of a valid text without its cut is valid JSON.
    OneLine,
}

pub fn scan(data: &[u8]) {
    scan_with(data, None);
}

pub fn scan_with(data: &[u8], fault: Option<Scan>) {
    let ours = validate(data);
    agrees(data, ours.is_ok() != (fault == Some(Scan::Agrees)));

    let picker = Picker::new(&[
        Vec::new(),
        vec![PathStep::Key("a".to_owned())],
        vec![PathStep::Position(0)],
        vec![PathStep::Key("a".to_owned()), PathStep::Position(1)],
    ]);
    let mut found = Vec::new();
    let mut picked = picker.pick(data, &mut found);
    if fault == Some(Scan::Pick) {
        let other = JsonError {
            fault: JsonFault::Empty,
            offset: 0,
        };
        picked = if picked.is_ok() { Err(other) } else { Ok(()) };
    }
    assert_eq!(picked, ours.map(|_| ()), "pick has the error of validate");

    let Ok(value) = ours else { return };
    if matches!(value.kind, ValueKind::Array | ValueKind::Object) {
        for child in children(data) {
            let child = child.expect("a child is valid: a fault in a valid value");
            let mut text = &data[child.value.span.range()];
            if fault == Some(Scan::Child) {
                text = &text[..text.len() - 1];
            }
            let again = validate(text).expect("a child is valid");
            assert_eq!(again.kind, child.value.kind, "a child is valid: its kind");
            assert_eq!(
                again.span.len(),
                text.len() as u64,
                "a child is valid: its span"
            );
            if let Some(key) = child.key {
                let key = &data[key.range()];
                let key_is = validate(key).map(|key| key.kind);
                assert_eq!(key_is, Ok(ValueKind::String), "a child is valid: its key");
                let _ = decode_string(key);
            }
        }
    }

    let line = one_line(data, Spacing::Remove);
    if !line.cut {
        let mut text = line.text;
        if fault == Some(Scan::OneLine) {
            text.push('}');
        }
        let again = validate(text.as_bytes());
        assert!(
            again.is_ok(),
            "the one line is valid: {again:?} in {text:?}"
        );
    }
}

/// `serde_json` accepts what `validate` accepts, but where it is stricter than the standard.
fn agrees(data: &[u8], is_valid: bool) {
    match serde_json::from_slice::<serde_json::Value>(data) {
        Ok(_) => assert!(is_valid, "serde_json agrees: it accepts, validate does not"),
        Err(error) if is_valid => {
            let message = error.to_string();
            assert!(
                is_stricter(&message) || names_a_private_member(data),
                "serde_json agrees: validate accepts, serde_json says {message}"
            );
        }
        Err(_) => {}
    }
}

/// The four refusals of `serde_json` for texts that the JSON standard allows.
fn is_stricter(message: &str) -> bool {
    [
        "number out of range",
        "lone leading surrogate",
        "unexpected end of hex escape",
        "recursion limit",
    ]
    .iter()
    .any(|reason| message.starts_with(reason))
}

/// Whether the text can have a member with a name that `serde_json` keeps to itself. An
/// object with such a member is read as something else, and can be refused.
fn names_a_private_member(data: &[u8]) -> bool {
    // The name can be written with `\u00XX`.
    let mut plain = Vec::with_capacity(data.len());
    let mut rest = data;
    while let Some(&byte) = rest.first() {
        let escaped = rest
            .strip_prefix(br"\u00")
            .and_then(|after| after.get(..2))
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        plain.push(escaped.unwrap_or(byte));
        rest = &rest[if escaped.is_some() { 6 } else { 1 }..];
    }
    let name = b"$serde_json::private::";
    plain.windows(name.len()).any(|window| window == name)
}
