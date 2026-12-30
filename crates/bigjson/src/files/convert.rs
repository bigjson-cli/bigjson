//! Between the types of the core and those of the protocol.

use std::io;

use bigjson_core::container::{Place, SyntaxError};
use bigjson_core::doc::{self, Content, Opened};
use bigjson_core::kind::{ContainerKind, ValueKind};
use bigjson_core::limits::MIB;
use bigjson_core::overlay::Mark;
use bigjson_core::path;
use bigjson_core::profile::{self, Profile, Scalar, SeenType};
use bigjson_core::record::{self, RecordNumber};
use bigjson_core::rows::{DrawnRow, Row, RowOf, RowPlace};
use bigjson_core::scan::Validity;
use serde::Serialize;

use crate::protocol::{
    ContainerPath, DocumentError, Field, FormatShare, Member, NumberStats, Outline, OutlinePart,
    PathStep, ProfileGetAnswer, RecordContent, RecordGetAnswer, RecordId, RecordState, Stub,
    StubKind, Suggestion, SuggestionGroup, TypeShare, ValuePath, ValueShare, ValueType, ViewKind,
    ViewRecord,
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

/// Where a record with this id stands on the screen. `None`: no record can have it.
pub(crate) fn row_place(id: &RecordId) -> Option<RowPlace> {
    Some(place_of_id(id.0.parse().ok()?))
}

/// The same for a row.
pub(crate) fn place_of(row: &Row) -> RowPlace {
    place_of_id(row.id())
}

fn place_of_id(id: record::RecordId) -> RowPlace {
    match id {
        record::RecordId::File(start) => RowPlace::File(Place::Record(start)),
        record::RecordId::Inserted { .. } => RowPlace::New(id),
    }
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

pub(crate) fn view_record(row: &Row, drawn: DrawnRow) -> ViewRecord {
    let DrawnRow { drawn, changed } = drawn;
    let (at, number) = match &row.of {
        RowOf::File(record) => (record.start, record.number),
        RowOf::New(new) => (new.after.unwrap_or(0), RecordNumber::Unknown),
    };
    let (number, estimate) = match number {
        RecordNumber::Exact(number) => (Some(number), None),
        RecordNumber::Estimate(number) => (None, Some(number)),
        RecordNumber::Unknown => (None, None),
    };
    let (valid, reason) = validity(drawn.validity);
    let state = row.mark.map(|mark| match mark {
        Mark::Edited => RecordState::Edited,
        Mark::Inserted => RecordState::Inserted,
        Mark::Deleted => RecordState::Deleted,
    });
    ViewRecord {
        id: RecordId(row.id().to_string()),
        at,
        number,
        estimate,
        key: drawn.key,
        bytes: drawn.bytes,
        valid,
        reason,
        violations: Vec::new(),
        state,
        kept: row.is_kept,
        changed: changed.into_iter().map(shown_path).collect(),
        kinds: Vec::new(),
        text: drawn.line.text,
        cut: drawn.line.cut,
    }
}

fn shown_path(path: Vec<path::PathStep>) -> ValuePath {
    let step = |step| match step {
        path::PathStep::Key(key) => PathStep::Key(key),
        path::PathStep::Position(position) => PathStep::Position(position),
    };
    ValuePath(path.into_iter().map(step).collect())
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
            OutlinePart::Stub(Stub {
                path: shown_path(stub.path),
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

/// How much of the message each part of a profile may take. Together they stay
/// below [`MESSAGE_MAX_BYTES`] with room for the rest of the answer. Only a file
/// with very many and very long names or values comes near them.
///
/// [`MESSAGE_MAX_BYTES`]: bigjson_core::limits::MESSAGE_MAX_BYTES
const FIELDS_MAX_BYTES: usize = 20 * MIB as usize;
const MEMBERS_MAX_BYTES: usize = 4 * MIB as usize;
const SUGGESTIONS_MAX_BYTES: usize = 14 * MIB as usize;

/// What is kept free for each group of suggestions behind the one that takes the
/// most, so that none is pushed out as a whole.
const GROUP_BYTES: usize = MIB as usize;

/// The answer to `profile.get`. What does not fit into a message is left out:
/// the last fields, which `partly` tells; the members, as of an object with too
/// many; and the last suggestions of a group.
pub(crate) fn profile(profile: &Profile) -> ProfileGetAnswer {
    let members = profile.members.as_ref().map(|members| {
        let member = |member: &bigjson_core::profile::Member| Member {
            id: RecordId(record::RecordId::File(member.start).to_string()),
            key: member.name.clone(),
            kind: value_type(member.seen),
            children: member.children,
        };
        first_that_fit(members.iter().map(member), MEMBERS_MAX_BYTES)
    });
    let (fields, are_all) = first_that_fit(profile.fields.iter().map(field), FIELDS_MAX_BYTES);
    ProfileGetAnswer {
        fields,
        members: members.and_then(|(members, are_all)| are_all.then_some(members)),
        suggestions: suggestions(&profile.suggestions),
        sampled: profile.sampled,
        whole: profile.whole,
        partly: profile.partly || !are_all,
    }
}

fn suggestions(all: &[profile::Suggestion]) -> Vec<Suggestion> {
    let groups: Vec<_> = all.chunk_by(|one, next| one.group == next.group).collect();
    let mut left = SUGGESTIONS_MAX_BYTES;
    let mut fit = Vec::new();
    for (at, group) in groups.iter().enumerate() {
        let behind = groups.len() - at - 1;
        let most = left.saturating_sub(behind * GROUP_BYTES);
        let (group, _) = first_that_fit(group.iter().map(suggestion), most);
        let taken: usize = group.iter().map(|one| message_bytes(one) + 1).sum();
        left -= taken;
        fit.extend(group);
    }
    fit
}

fn suggestion(suggestion: &profile::Suggestion) -> Suggestion {
    Suggestion {
        group: match suggestion.group {
            profile::SuggestionGroup::Values => SuggestionGroup::Values,
            profile::SuggestionGroup::Missing => SuggestionGroup::Missing,
            profile::SuggestionGroup::Types => SuggestionGroup::Types,
            profile::SuggestionGroup::Formats => SuggestionGroup::Formats,
            profile::SuggestionGroup::Numbers => SuggestionGroup::Numbers,
            profile::SuggestionGroup::Empties => SuggestionGroup::Empties,
            profile::SuggestionGroup::Broken => SuggestionGroup::Broken,
            profile::SuggestionGroup::Large => SuggestionGroup::Large,
        },
        text: suggestion.text.clone(),
        share: suggestion.share,
        field: suggestion.field.as_ref().map(ToString::to_string),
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
pub(crate) fn message_bytes(part: &impl Serialize) -> usize {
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
    use bigjson_core::limits::MESSAGE_MAX_BYTES;
    use bigjson_core::path::{FieldPath, FieldStep};
    use bigjson_core::profile::{Numbers, SeenValue, Suggestion, SuggestionGroup};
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
            suggestions: vec![
                Suggestion {
                    group: SuggestionGroup::Values,
                    text: "items[].price == 1.50".to_owned(),
                    share: 0.4,
                    field: Some(FieldPath(vec![key("items"), FieldStep::Each, key("price")])),
                },
                Suggestion {
                    group: SuggestionGroup::Broken,
                    text: "$valid == false".to_owned(),
                    share: 0.05,
                    field: None,
                },
            ],
            partly: true,
            shape: profile::Shape::default(),
        };
        let answer = serde_json::to_value(super::profile(&given)).expect("JSON");
        assert_eq!(
            answer,
            json!({
                "sampled": 20,
                "whole": true,
                "partly": true,
                "suggestions": [
                    {
                        "group": "values", "text": "items[].price == 1.50", "share": 0.4,
                        "field": "items[].price",
                    },
                    {
                        "group": "broken", "text": "$valid == false", "share": 0.05,
                        "field": null,
                    },
                ],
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

    fn suggestion(group: SuggestionGroup, text: String) -> Suggestion {
        Suggestion {
            group,
            text,
            share: 0.5,
            field: None,
        }
    }

    fn seen_field(name: String, values: Vec<SeenValue>) -> profile::Field {
        profile::Field {
            path: FieldPath(vec![FieldStep::Key(name)]),
            presence: 1.0,
            types: vec![(SeenType::String, 1.0)],
            values,
            numbers: None,
            format: None,
        }
    }

    #[test]
    fn every_group_is_passed_on() {
        let groups = [
            (SuggestionGroup::Values, "values"),
            (SuggestionGroup::Missing, "missing"),
            (SuggestionGroup::Types, "types"),
            (SuggestionGroup::Formats, "formats"),
            (SuggestionGroup::Numbers, "numbers"),
            (SuggestionGroup::Empties, "empties"),
            (SuggestionGroup::Broken, "broken"),
            (SuggestionGroup::Large, "large"),
        ];
        let given = groups.map(|(group, _)| suggestion(group, "a".to_owned()));
        let given = Profile {
            suggestions: given.into(),
            ..Profile::default()
        };
        let answer = serde_json::to_value(super::profile(&given)).expect("JSON");
        for (at, (_, name)) in groups.into_iter().enumerate() {
            assert_eq!(answer["suggestions"][at]["group"], name);
        }
    }

    /// The names of a file are of any length, and what is written with escapes
    /// takes six times as much in a message.
    #[test]
    fn a_wide_profile_fits_a_message() {
        let long = |number: usize| format!("{number}{}", "\u{1}".repeat(4_000));
        let value = SeenValue {
            value: Scalar::String(long(0)),
            share: 0.5,
        };
        let member = |number: usize| profile::Member {
            start: number as u64,
            name: long(number),
            seen: SeenType::Null,
            children: None,
        };
        let mut suggestions: Vec<_> = (0..2_000)
            .map(|number| suggestion(SuggestionGroup::Values, long(number)))
            .collect();
        // As long as the others: it does not fit into what they leave by chance.
        suggestions.push(suggestion(SuggestionGroup::Large, long(9_999)));
        let given = Profile {
            fields: (0..1_000)
                .map(|number| seen_field(long(number), vec![value.clone(); 2]))
                .collect(),
            members: Some((0..1_000).map(member).collect()),
            suggestions,
            ..Profile::default()
        };
        let answer = super::profile(&given);
        // The envelope of an answer is short.
        let most = usize::try_from(MESSAGE_MAX_BYTES).expect("it is small") - 1_000;
        assert!(message_bytes(&answer) < most);
        assert!(answer.partly);
        assert_eq!(answer.members, None);
        let count = answer.fields.len();
        assert!((10..1_000).contains(&count), "{count}");
        assert_eq!(
            answer.fields[count - 1],
            super::field(&given.fields[count - 1])
        );
        let count = answer.suggestions.len();
        assert!((10..2_000).contains(&count), "{count}");
        assert_eq!(answer.suggestions[0].text, long(0));
        assert_eq!(answer.suggestions[count - 1].text, long(9_999));
    }

    #[test]
    fn a_usual_profile_is_not_cut() {
        let given = Profile {
            fields: (0..10_000)
                .map(|number| seen_field(format!("field{number}"), Vec::new()))
                .collect(),
            suggestions: (0..40_000)
                .map(|number| {
                    let text = format!("field{} == {number}", number / 4);
                    let group = if number < 30_000 {
                        SuggestionGroup::Values
                    } else {
                        SuggestionGroup::Missing
                    };
                    suggestion(group, text)
                })
                .collect(),
            ..Profile::default()
        };
        let answer = super::profile(&given);
        assert_eq!(answer.fields.len(), 10_000);
        assert_eq!(answer.suggestions.len(), 40_000);
        assert!(!answer.partly);
    }
}
