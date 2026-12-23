//! Record ids and numbers, container paths and field paths.

use bigjson_core::path::FieldStep::{Each, Key, Position};
use bigjson_core::path::{ContainerPath, FieldPath, FieldStep, PathStep};
use bigjson_core::record::{NotARecordId, RecordId, RecordNumber};
use proptest::prelude::*;

#[test]
fn ids_travel_as_text() {
    let cases = [
        (RecordId::File(0), "0"),
        (RecordId::File(8_421_376), "8421376"),
        (
            RecordId::Inserted {
                after: Some(8_421_376),
                sequence: 3,
            },
            "8421376+3",
        ),
        (
            RecordId::Inserted {
                after: None,
                sequence: 12,
            },
            "start+12",
        ),
        (RecordId::File(u64::MAX), "18446744073709551615"),
    ];
    for (id, text) in cases {
        assert_eq!(id.to_string(), text);
        assert_eq!(text.parse(), Ok(id));
    }
}

#[test]
fn any_other_text_is_not_an_id() {
    let texts = [
        "",
        " 1",
        "1 ",
        "-1",
        "+1",
        "1+",
        "01",
        "1+02",
        "1+2+3",
        "start",
        "start+",
        "Start+1",
        "1.0",
        "1e3",
        "٣",
        "18446744073709551616",
    ];
    for text in texts {
        assert_eq!(
            text.parse::<RecordId>(),
            Err(NotARecordId(text.to_owned())),
            "{text:?}"
        );
    }
    assert_eq!(
        NotARecordId("x".to_owned()).to_string(),
        "`x` is not a record id"
    );
}

#[test]
fn only_a_record_of_the_file_has_an_offset() {
    assert_eq!(RecordId::File(7).file_offset(), Some(7));
    assert_eq!(
        RecordId::Inserted {
            after: Some(7),
            sequence: 1
        }
        .file_offset(),
        None
    );
}

#[test]
fn only_an_exact_number_is_given_as_exact() {
    assert_eq!(RecordNumber::Exact(7).exact(), Some(7));
    assert_eq!(RecordNumber::Estimate(7).exact(), None);
    assert_eq!(RecordNumber::Unknown.exact(), None);
}

#[test]
fn a_container_path_starts_at_a_record_of_the_file() {
    let steps = vec![PathStep::Key("items".to_owned()), PathStep::Position(3)];
    assert_eq!(
        ContainerPath::inside(RecordId::File(8_421_376), steps.clone()),
        Some(ContainerPath::Inside {
            record: 8_421_376,
            steps: steps.clone()
        })
    );
    let inserted = RecordId::Inserted {
        after: None,
        sequence: 1,
    };
    assert_eq!(ContainerPath::inside(inserted, steps), None);
    assert_eq!(ContainerPath::default(), ContainerPath::File);
}

fn key(name: &str) -> FieldStep {
    Key(name.to_owned())
}

#[test]
fn field_paths_are_written_as_in_a_filter() {
    let cases = [
        (vec![], "."),
        (vec![key("level")], "level"),
        (vec![key("user"), key("email")], "user.email"),
        (vec![key("items"), Each, key("price")], "items[].price"),
        (vec![key("items"), Position(0)], "items[0]"),
        (vec![key("items"), Position(-1), key("id")], "items[-1].id"),
        (vec![key("user-agent")], ".\"user-agent\""),
        (
            vec![key("headers"), key("user-agent")],
            "headers.\"user-agent\"",
        ),
        (vec![key("2fa")], ".\"2fa\""),
        (vec![key("")], ".\"\""),
        (vec![key("and")], ".and"),
        (vec![key("Null")], ".Null"),
        (vec![key("a"), key("and")], "a.and"),
        (vec![key("größe")], "größe"),
        (vec![key("a\"b\\c\n\u{1}")], ".\"a\\\"b\\\\c\\n\\u0001\""),
    ];
    for (steps, text) in cases {
        assert_eq!(FieldPath(steps).to_string(), text);
    }
}

proptest! {
    #[test]
    fn every_id_survives_its_text_form(after in any::<Option<u64>>(), sequence: u64, inserted: bool) {
        let id = match after {
            Some(offset) if !inserted => RecordId::File(offset),
            after => RecordId::Inserted { after, sequence },
        };
        prop_assert_eq!(id.to_string().parse(), Ok(id));
    }

    #[test]
    fn a_text_that_is_accepted_is_the_text_that_is_written(text in "(start|[0-9]{0,3})[+]?[0-9]{0,3}") {
        if let Ok(id) = text.parse::<RecordId>() {
            prop_assert_eq!(id.to_string(), text);
        }
    }
}
