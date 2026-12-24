//! How a caller keeps the values of a field: record by record into a column, to
//! bytes, and back.

use bigjson_core::column::{Column, ColumnBuilder, RecordState, Records};
use bigjson_core::kind::ValueKind;
use bigjson_core::limits::FIELD_VALUE_MAX_BYTES;
use proptest::prelude::*;

/// What is added for a record.
#[derive(Clone, Debug)]
enum Added {
    Text(String),
    Missing,
    TooLong,
    Unknown,
}

fn kind(text: &str) -> ValueKind {
    match text.as_bytes()[0] {
        b'"' => ValueKind::String,
        b'[' => ValueKind::Array,
        b'{' => ValueKind::Object,
        b't' | b'f' => ValueKind::Boolean,
        b'n' => ValueKind::Null,
        _ => ValueKind::Number,
    }
}

fn column(records: &[Added]) -> Column {
    let long = format!("\"{}\"", "x".repeat(FIELD_VALUE_MAX_BYTES));
    let mut builder = ColumnBuilder::new();
    for record in records {
        match record {
            Added::Text(text) => builder.add(Some((kind(text), text.as_bytes()))),
            Added::Missing => builder.add(None),
            Added::TooLong => builder.add(Some((ValueKind::String, long.as_bytes()))),
            Added::Unknown => builder.add_unknown(),
        }
    }
    builder.finish().1
}

/// Texts of every type, and records without one among them when `others` is set.
fn some_records(count: usize, different: usize, others: bool) -> Vec<Added> {
    let record = |at: usize| match at % 1_000 {
        7 if others => Added::Missing,
        8 if others => Added::Unknown,
        9 if others => Added::TooLong,
        _ => {
            // Not in the order of the records.
            let value = at * 7_919 % different;
            Added::Text(match value % 7 {
                0 => format!("\"text {value}\""),
                1 => format!("[{value}]"),
                2 => format!("{{\"a\": {value}}}"),
                3 if value == 3 => "true".to_owned(),
                4 if value == 4 => "null".to_owned(),
                5 => format!("-{value}.50"),
                _ => value.to_string(),
            })
        }
    };
    (0..count).map(record).collect()
}

#[test]
fn a_column_comes_back_as_it_was() {
    let mut seen = Vec::new();
    for (count, different) in [(0, 1), (1, 1), (70_000, 3), (70_000, 300), (70_000, 70_000)] {
        for others in [false, true] {
            let made = column(&some_records(count, different, others));
            let bytes = made.to_bytes();
            let records = u32::try_from(count).expect("it is small");
            let read = Column::read(records, &bytes);
            assert_eq!(read.as_ref(), Some(&made), "{count}, {different}, {others}");
            assert_eq!(Column::read(records + 1, &bytes), None, "another number");
            seen.push(bytes);
        }
    }
    let largest = seen.iter().map(Vec::len).max();
    assert!(largest > Some(70_000 * 4), "nothing was left out");
    let one = |record| column(&[record]);
    let alone = [
        one(Added::Missing),
        one(Added::Unknown),
        one(Added::TooLong),
        one(Added::Text("1".to_owned())),
        one(Added::Text("1.0".to_owned())),
    ];
    for (at, column) in alone.iter().enumerate() {
        assert_eq!(Column::read(1, &column.to_bytes()).as_ref(), Some(column));
        assert!(!alone[..at].contains(column), "{column:?}");
    }
}

fn records(start: u64, all: &[(u64, u64, RecordState)]) -> Records {
    let mut records = Records::new(start);
    let mut at = start;
    for &(gap, bytes, state) in all {
        records.add(at + gap, bytes, state);
        at += gap + bytes;
    }
    records
}

const STATES: [RecordState; 3] = [RecordState::Valid, RecordState::Broken, RecordState::Unread];

#[test]
fn a_records_part_comes_back_as_it_was() {
    const START: u64 = 3 << 40;
    let sizes = [0, 1, 127, 128, 5_000_000_000];
    let mixed: Vec<_> = (0..3_000_usize)
        .map(|at| (at as u64 % 301, sizes[at % 5], STATES[at / 5 % 3]))
        .collect();
    let lines: Vec<_> = (0..3_000)
        .map(|at| (1, 200 + at % 50, RecordState::Valid))
        .collect();
    let equal = vec![(1, 100, RecordState::Broken); 65];
    for all in [&mixed[..], &lines, &equal, &mixed[..1], &[]] {
        let made = records(START, all);
        assert_eq!(made.len() as usize, all.len());
        assert_eq!(made.is_empty(), all.is_empty());
        let bytes = made.to_bytes();
        assert_eq!(Records::read(START, &bytes).as_ref(), Some(&made));
    }
    // Each figure of each record is in the bytes.
    let made = records(START, &mixed[..50]);
    for at in 0..50 {
        for change in 0..3 {
            let mut other = mixed[..50].to_vec();
            match change {
                0 => other[at].0 += 1,
                1 => other[at].1 += 1,
                _ => other[at].2 = STATES[(at / 5 + 1) % 3],
            }
            let read = Records::read(START, &records(START, &other).to_bytes());
            assert!(read.is_some() && read != Some(made.clone()), "{at}");
        }
    }
    assert_eq!(
        Records::read(u64::MAX - 10, &made.to_bytes()),
        None,
        "no file is so large"
    );
}

fn added() -> impl Strategy<Value = Vec<Added>> {
    let text = prop_oneof![
        prop::sample::select(&["1", "true", "\"a\"", "[1]", "{}", "null"][..])
            .prop_map(str::to_owned),
        (0_u32..2_000).prop_map(|number| number.to_string()),
    ];
    let record = prop_oneof![
        8 => text.prop_map(Added::Text),
        1 => Just(Added::Missing),
        1 => Just(Added::Unknown),
        1 => Just(Added::TooLong),
    ];
    prop_oneof![
        prop::collection::vec(record, 0..40),
        // Each has a new text.
        (0_usize..400)
            .prop_map(|count| { (0..count).map(|at| Added::Text(at.to_string())).collect() }),
    ]
}

fn sizes_and_states() -> impl Strategy<Value = Vec<(u64, u64, RecordState)>> {
    let size = prop_oneof![0_u64..300, Just(5_000_000_000)];
    let record = (0_u64..300, size, prop::sample::select(&STATES[..]));
    prop::collection::vec(record, 0..40)
}

/// `None`, or something whole.
fn check_column(records: u32, bytes: &[u8]) -> Result<(), TestCaseError> {
    if let Some(column) = Column::read(records, bytes) {
        prop_assert_eq!(Column::read(records, &column.to_bytes()), Some(column));
    }
    Ok(())
}

fn check_records(bytes: &[u8]) -> Result<(), TestCaseError> {
    if let Some(records) = Records::read(5, bytes) {
        prop_assert!(records.len() as usize <= bytes.len());
        prop_assert_eq!(Records::read(5, &records.to_bytes()), Some(records));
    }
    Ok(())
}

proptest! {
    #[test]
    fn bytes_of_something_else_are_refused(
        random in prop::collection::vec(prop_oneof![0_u8..5, any::<u8>()], 0..60),
        claimed in prop_oneof![0_u32..20, any::<u32>()],
        added in added(),
        states in sizes_and_states(),
        at in any::<prop::sample::Index>(),
        change in 1_u8..=255,
    ) {
        check_column(claimed, &random)?;
        check_records(&random)?;

        let count = u32::try_from(added.len()).expect("it is small");
        let sound = [column(&added).to_bytes(), records(5, &states).to_bytes()];
        for (is_records, sound) in [(false, &sound[0]), (true, &sound[1])] {
            let read = |bytes: &[u8]| if is_records {
                Records::read(5, bytes).is_some()
            } else {
                Column::read(count, bytes).is_some()
            };
            prop_assert!(read(sound));
            for end in 0..sound.len() {
                prop_assert!(!read(&sound[..end]), "cut at {}", end);
            }
            let mut other = sound.clone();
            other.push(change);
            prop_assert!(!read(&other), "one more");
            other.pop();
            let at = at.index(other.len());
            other[at] ^= change;
            check_column(count, &other)?;
            check_records(&other)?;
        }
    }
}

#[test]
fn a_text_above_the_limit_is_not_kept() {
    let text = |bytes: usize| format!("\"{}\"", "y".repeat(bytes - 2));
    let made = |text: Option<&str>| {
        let mut builder = ColumnBuilder::new();
        builder.add(text.map(|text| (ValueKind::String, text.as_bytes())));
        let column = builder.finish().1;
        assert_eq!(Column::read(1, &column.to_bytes()).as_ref(), Some(&column));
        column
    };
    assert_eq!(FIELD_VALUE_MAX_BYTES, 1_024);
    let kept = made(Some(&text(1_024))).to_bytes();
    let kept_text = text(1_024);
    assert!(
        kept.windows(1_024).any(|part| part == kept_text.as_bytes()),
        "it is kept"
    );
    let long = made(Some(&text(1_025)));
    assert!(long.to_bytes().len() < 20, "it is not kept");
    assert_ne!(long, made(None), "it is not missing");
    assert_eq!(long, made(Some(&text(9_999))), "nothing else is known");
}
