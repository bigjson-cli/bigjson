//! Between the types of the core and those of the protocol.

use bigjson_core::container::{Record, SyntaxError};
use bigjson_core::doc::{self, Content, Drawn, Opened};
use bigjson_core::kind::{ContainerKind, ValueKind};
use bigjson_core::path;
use bigjson_core::profile::{Profile, Scalar, SeenType};
use bigjson_core::record::{self, RecordNumber};
use bigjson_core::scan::Validity;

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
