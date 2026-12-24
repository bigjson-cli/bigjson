//! Between the types of the core and those of the protocol.

use std::io;

use bigjson_core::container::{Record, SyntaxError};
use bigjson_core::doc::{self, Content, Drawn, Opened};
use bigjson_core::kind::{ContainerKind, ValueKind};
use bigjson_core::path;
use bigjson_core::profile::{Profile, Scalar, SeenType};
use bigjson_core::record::{self, RecordNumber};
use bigjson_core::scan::Validity;
use serde::Serialize;

use crate::protocol::{
    ContainerPath, DocumentError, Field, FormatShare, Member, NumberStats, Outline, OutlinePart,
    PathStep, ProfileGetAnswer, RecordContent, RecordGetAnswer, RecordId, Stub, StubKind,
    TypeShare, ValuePath, ValueShare, ValueType, ViewKind, ViewRecord,
};

/// `None` when the path does not start with the id of a record of the file.
pub(crate) fn container_path(path: &ContainerPath) -> Option<path::ContainerPath> {
    let Some((first, steps)) = path.0.split_first() else {
        return Some(path::ContainerPath::File);
    };
    let PathStep::Key(id) = first else {
        return None;
    };
    let id: record::RecordId = id.parse().ok()?;
    path::ContainerPath::inside(id, steps.iter().map(step).collect())
}

/// The offset of a record of the file. `None` for everything else.
pub(crate) fn record_offset(id: &RecordId) -> Option<u64> {
    id.0.parse::<record::RecordId>().ok()?.file_offset()
}

pub(crate) fn value_path(path: &ValuePath) -> Vec<path::PathStep> {
    path.0.iter().map(step).collect()
}

fn step(step: &PathStep) -> path::PathStep {
    match step {
        PathStep::Position(position) => path::PathStep::Position(*position),
        PathStep::Key(key) => path::PathStep::Key(key.clone()),
    }
}

pub(crate) fn view_kind(kind: ContainerKind) -> ViewKind {
    match kind {
        ContainerKind::List => ViewKind::List,
        ContainerKind::Object => ViewKind::Object,
    }
}

pub(crate) fn document_error(error: SyntaxError) -> DocumentError {
    DocumentError {
        offset: error.error.offset,
        reason: error.error.fault.to_string(),
        context: error.context,
    }
}

fn validity(validity: Validity) -> (Option<bool>, Option<String>) {
    match validity {
        Validity::Valid => (Some(true), None),
        Validity::Broken(error) => (Some(false), Some(error.fault.to_string())),
        Validity::Unchecked => (None, None),
    }
}

pub(crate) fn view_record(record: &Record, drawn: Drawn) -> ViewRecord {
    let (number, estimate) = match record.number {
        RecordNumber::Exact(number) => (Some(number), None),
        RecordNumber::Estimate(number) => (None, Some(number)),
        RecordNumber::Unknown => (None, None),
    };
    let (valid, reason) = validity(drawn.validity);
    ViewRecord {
        id: RecordId(record.id().to_string()),
        at: record.start,
        number,
        estimate,
        key: drawn.key,
        bytes: drawn.bytes,
        valid,
        reason,
        violations: Vec::new(),
        state: None,
        kept: false,
        changed: Vec::new(),
        kinds: Vec::new(),
        text: drawn.line.text,
        cut: drawn.line.cut,
    }
}

pub(crate) fn opened(opened: Opened, rev: u64) -> RecordGetAnswer {
    let (valid, reason) = validity(opened.validity);
    let (content, cut) = match opened.content {
        Content::Text(text) => (RecordContent::Text(text), false),
        Content::Beginning(text) => (RecordContent::Text(text), true),
        Content::Outline(parts) => (RecordContent::Outline(outline(parts)), false),
    };
    RecordGetAnswer {
        rev,
        bytes: opened.bytes,
        cut,
        valid,
        reason,
        content,
    }
}

fn outline(outline: doc::Outline) -> Outline {
    let part = |part| match part {
        doc::OutlinePart::Text(text) => OutlinePart::Text(text),
        doc::OutlinePart::Stub(stub) => {
            let (kind, children) = match stub.kind {
                ValueKind::Array => (StubKind::Array, Some(stub.children)),
                ValueKind::Object => (StubKind::Object, Some(stub.children)),
                // No other value is large.
                _ => (StubKind::String, None),
            };
            let steps = stub.path.into_iter().map(|step| match step {
                path::PathStep::Key(key) => PathStep::Key(key),
                path::PathStep::Position(position) => PathStep::Position(position),
            });
            OutlinePart::Stub(Stub {
                path: ValuePath(steps.collect()),
                kind,
                bytes: stub.bytes,
                children,
            })
        }
    };
    Outline {
        parts: outline.parts.into_iter().map(part).collect(),
        cut: outline.cut,
    }
}

pub(crate) fn profile(profile: &Profile) -> ProfileGetAnswer {
    let members = profile.members.as_ref().map(|members| {
        let member = |member: &bigjson_core::profile::Member| Member {
            id: RecordId(record::RecordId::File(member.start).to_string()),
            key: member.name.clone(),
            kind: value_type(member.seen),
            children: member.children,
        };
        members.iter().map(member).collect()
    });
    ProfileGetAnswer {
        fields: profile.fields.iter().map(field).collect(),
        members,
        // From phase 2 on.
        suggestions: Vec::new(),
        sampled: profile.sampled,
        whole: profile.whole,
        partly: profile.partly,
    }
}

fn field(field: &bigjson_core::profile::Field) -> Field {
    let types = field.types.iter().map(|&(seen, share)| TypeShare {
        kind: value_type(seen),
        share,
    });
    let top = field.values.iter().map(|seen| ValueShare {
        value: json_text(&seen.value),
        share: seen.share,
    });
    Field {
        path: field.path.to_string(),
        in_array: field.path.0.contains(&path::FieldStep::Each),
        presence: field.presence,
        types: types.collect(),
        top: top.collect(),
        numbers: field.numbers.as_ref().map(|numbers| NumberStats {
            min: numbers.minimum.clone(),
            median: numbers.median.clone(),
            p95: numbers.p95.clone(),
            max: numbers.maximum.clone(),
            estimated: numbers.estimated,
        }),
        format: field.format.map(|(format, share)| FormatShare {
            name: format.name().to_owned(),
            share,
        }),
    }
}

fn value_type(seen: SeenType) -> ValueType {
    match seen {
        SeenType::String => ValueType::String,
        SeenType::Integer => ValueType::Integer,
        SeenType::Number => ValueType::Number,
        SeenType::Boolean => ValueType::Boolean,
        SeenType::Null => ValueType::Null,
        SeenType::Array => ValueType::Array,
        SeenType::Object => ValueType::Object,
    }
}

fn json_text(value: &Scalar) -> String {
    match value {
        Scalar::Null => "null".to_owned(),
        Scalar::Boolean(value) => value.to_string(),
        Scalar::Number(text) => text.clone(),
        Scalar::String(text) => serde_json::Value::from(text.as_str()).to_string(),
    }
}

/// The first of these that take at most so many bytes in a message, and whether
/// these are all.
pub(crate) fn first_that_fit<T: Serialize>(
    all: impl IntoIterator<Item = T>,
    most_bytes: usize,
) -> (Vec<T>, bool) {
    let mut left = most_bytes;
    let mut fit = Vec::new();
    for one in all {
        // With the comma behind it.
        match left.checked_sub(message_bytes(&one) + 1) {
            Some(rest) => left = rest,
            None => return (fit, false),
        }
        fit.push(one);
    }
    (fit, true)
}

/// How many bytes a part of a message takes.
fn message_bytes(part: &impl Serialize) -> usize {
    /// Counts what is written.
    struct Count(usize);

    impl io::Write for Count {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0 += bytes.len();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut count = Count(0);
    // Counting does not fail, and every message can be written.
    let _ = serde_json::to_writer(&mut count, part);
    count.0
}

#[cfg(test)]
mod tests {
    use bigjson_core::formats::Format;
    use bigjson_core::path::{FieldPath, FieldStep};
    use bigjson_core::profile::{self, Numbers, SeenValue};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_profile_is_passed_on() {
        let key = |name: &str| FieldStep::Key(name.to_owned());
        let seen = |value, share| SeenValue { value, share };
        let given = Profile {
            sampled: 20,
            whole: true,
            provisional: false,
            fields: vec![
                profile::Field {
                    path: FieldPath(vec![key("items"), FieldStep::Each, key("price")]),
                    presence: 0.5,
                    types: vec![(SeenType::Number, 0.75), (SeenType::Null, 0.25)],
                    values: vec![
                        seen(Scalar::Number("1.50".to_owned()), 0.4),
                        seen(Scalar::Null, 0.3),
                        seen(Scalar::Boolean(true), 0.2),
                        seen(Scalar::String("a \"b\"\n".to_owned()), 0.1),
                    ],
                    numbers: Some(Numbers {
                        minimum: "0".to_owned(),
                        median: "1.50".to_owned(),
                        p95: "9e2".to_owned(),
                        maximum: "1000".to_owned(),
                        estimated: true,
                    }),
                    format: None,
                },
                profile::Field {
                    path: FieldPath(vec![key("mail")]),
                    presence: 1.0,
                    types: vec![(SeenType::String, 1.0)],
                    values: vec![],
                    numbers: None,
                    format: Some((Format::Email, 0.95)),
                },
            ],
            members: Some(vec![
                profile::Member {
                    start: 12,
                    name: "orders".to_owned(),
                    seen: SeenType::Array,
                    children: Some(3),
                },
                profile::Member {
                    start: 90,
                    name: "version".to_owned(),
                    seen: SeenType::Integer,
                    children: None,
                },
            ]),
            suggestions: Vec::new(),
            partly: true,
        };
        let answer = serde_json::to_value(super::profile(&given)).expect("JSON");
        assert_eq!(
            answer,
            json!({
                "sampled": 20,
                "whole": true,
                "partly": true,
                "suggestions": [],
                "fields": [
                    {
                        "path": "items[].price",
                        "inArray": true,
                        "presence": 0.5,
                        "types": [
                            { "type": "number", "share": 0.75 },
                            { "type": "null", "share": 0.25 },
                        ],
                        "top": [
                            { "value": "1.50", "share": 0.4 },
                            { "value": "null", "share": 0.3 },
                            { "value": "true", "share": 0.2 },
                            { "value": "\"a \\\"b\\\"\\n\"", "share": 0.1 },
                        ],
                        "numbers": {
                            "min": "0", "median": "1.50", "p95": "9e2", "max": "1000",
                            "estimated": true,
                        },
                    },
                    {
                        "path": "mail",
                        "inArray": false,
                        "presence": 1.0,
                        "types": [{ "type": "string", "share": 1.0 }],
                        "top": [],
                        "format": { "name": "email", "share": 0.95 },
                    },
                ],
                "members": [
                    { "id": "12", "key": "orders", "type": "array", "children": 3 },
                    { "id": "90", "key": "version", "type": "integer", "children": null },
                ],
            })
        );
        let list = Profile::default();
        let answer = serde_json::to_value(super::profile(&list)).expect("JSON");
        assert_eq!(answer.get("members"), None);
        assert_eq!(answer.get("partly"), None);
    }

    #[test]
    fn exact_numbers_are_not_called_estimates() {
        let field = |estimated| {
            super::field(&profile::Field {
                path: FieldPath(Vec::new()),
                presence: 1.0,
                types: Vec::new(),
                values: Vec::new(),
                numbers: Some(Numbers {
                    minimum: "1".to_owned(),
                    median: "2".to_owned(),
                    p95: "3".to_owned(),
                    maximum: "4".to_owned(),
                    estimated,
                }),
                format: None,
            })
        };
        for estimated in [true, false] {
            let numbers = field(estimated).numbers.expect("numbers");
            assert_eq!(numbers.estimated, estimated);
        }
    }
}
