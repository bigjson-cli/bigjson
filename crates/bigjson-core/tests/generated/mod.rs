//! Generated JSON texts, for the property tests of `scan` and `doc`.
//!
//! A text is made from a tree, so a test can write the same value in two ways,
//! and knows every part of it without parsing.

// Each test file uses a part of this module.
#![allow(dead_code)]

use proptest::collection::vec;
use proptest::prelude::*;

/// A JSON value. Numbers and strings are kept as they are written.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    /// A number, `true`, `false`, `null`, or a string with its quotes.
    Scalar(String),
    List(Vec<Json>),
    /// Each name is a string with its quotes.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The text without white space outside strings.
    pub fn compact(&self) -> String {
        self.spaced(&[])
    }

    /// The text with white space wherever JSON allows it. `spaces` says how
    /// much, over and over again.
    pub fn spaced(&self, spaces: &[u8]) -> String {
        let mut writer = Writer {
            text: String::new(),
            spaces: spaces.iter().copied().cycle(),
        };
        writer.space();
        writer.value(self);
        writer.space();
        writer.text
    }

    pub fn parsed(&self) -> serde_json::Value {
        serde_json::from_str(&self.compact()).expect("a generated text is valid")
    }
}

struct Writer<I> {
    text: String,
    spaces: I,
}

impl<I: Iterator<Item = u8>> Writer<I> {
    fn space(&mut self) {
        let choice = usize::from(self.spaces.next().unwrap_or(0));
        self.text
            .push_str(["", "", "", " ", "\n", "\t", "\r\n", "  \n "][choice % 8]);
    }

    fn value(&mut self, value: &Json) {
        match value {
            Json::Scalar(text) => self.text.push_str(text),
            Json::List(items) => {
                self.text.push('[');
                self.space();
                for (at, item) in items.iter().enumerate() {
                    if at > 0 {
                        self.text.push(',');
                        self.space();
                    }
                    self.value(item);
                    self.space();
                }
                self.text.push(']');
            }
            Json::Object(members) => {
                self.text.push('{');
                self.space();
                for (at, (name, value)) in members.iter().enumerate() {
                    if at > 0 {
                        self.text.push(',');
                        self.space();
                    }
                    self.text.push_str(name);
                    self.space();
                    self.text.push(':');
                    self.space();
                    self.value(value);
                    self.space();
                }
                self.text.push('}');
            }
        }
    }
}

/// The text that a string of a generated value stands for.
pub fn decoded(literal: &str) -> String {
    serde_json::from_str(literal).expect("a generated string is valid")
}

/// A string with its quotes: letters of one to four bytes, brackets and quotes
/// that must not count, and every kind of escape but halves of surrogates.
pub fn string() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        4 => "[a-z0-9 ]{1,12}",
        1 => "[éß→漢😀\u{7f}\u{2028}]{1,3}",
        1 => "[\\[\\]{},:]{1,3}",
        1 => prop::sample::select(vec![
            "\\\"", "\\\\", "\\/", "\\b", "\\f", "\\n", "\\r", "\\t",
        ]).prop_map(str::to_owned),
        1 => (0u32..0xd800).prop_map(|code| format!("\\u{code:04x}")),
        1 => (0xe000u32..0x1_0000).prop_map(|code| format!("\\u{code:04X}")),
    ];
    vec(piece, 0..5).prop_map(|pieces| format!("\"{}\"", pieces.concat()))
}

/// A number with an exponent of at most 2 digits.
pub fn number() -> impl Strategy<Value = String> {
    "-?(0|[1-9][0-9]{0,20})(\\.[0-9]{1,8})?([eE][+-]?[0-9]{1,2})?"
}

fn scalar() -> impl Strategy<Value = Json> {
    prop_oneof![
        1 => Just("null".to_owned()),
        1 => Just("true".to_owned()),
        1 => Just("false".to_owned()),
        3 => number(),
        4 => string(),
    ]
    .prop_map(Json::Scalar)
}

/// The name of a member. Short names are frequent, so that names repeat.
fn name() -> impl Strategy<Value = String> {
    prop_oneof![
        3 => prop::sample::select(vec!["\"a\"", "\"b\"", "\"\\u0061\"", "\"\""])
            .prop_map(str::to_owned),
        2 => string(),
    ]
}

/// Any value, nested a few levels deep.
pub fn json() -> impl Strategy<Value = Json> {
    scalar().prop_recursive(5, 60, 8, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..8).prop_map(Json::List),
            vec((name(), inner), 0..8).prop_map(Json::Object),
        ]
    })
}

/// Any value, nested up to 100 levels deep.
pub fn deep_json() -> impl Strategy<Value = Json> {
    let around = prop_oneof![
        3 => Just(Vec::new()),
        1 => vec(any::<bool>(), 0..94),
    ];
    (json(), around).prop_map(|(value, around)| {
        around.into_iter().fold(value, |value, list| {
            if list {
                Json::List(vec![value])
            } else {
                Json::Object(vec![("\"a\"".to_owned(), value)])
            }
        })
    })
}

/// An array or an object.
pub fn container() -> impl Strategy<Value = Json> {
    prop_oneof![
        vec(json(), 0..12).prop_map(Json::List),
        vec((name(), json()), 0..12).prop_map(Json::Object),
    ]
}

/// The same value without the later ones of two members with the same name.
pub fn without_repeated_names(value: Json) -> Json {
    match value {
        Json::Scalar(_) => value,
        Json::List(items) => Json::List(items.into_iter().map(without_repeated_names).collect()),
        Json::Object(members) => {
            let mut seen = std::collections::HashSet::new();
            Json::Object(
                members
                    .into_iter()
                    .filter(|(name, _)| seen.insert(decoded(name)))
                    .map(|(name, value)| (name, without_repeated_names(value)))
                    .collect(),
            )
        }
    }
}

/// Numbers that choose the white space of [`Json::spaced`].
pub fn spaces() -> impl Strategy<Value = Vec<u8>> {
    vec(any::<u8>(), 1..20)
}
