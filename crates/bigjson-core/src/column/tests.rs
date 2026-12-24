use std::fmt::Write as _;

use proptest::prelude::*;

use super::values::{FIRST_TEXT, Numbers, kind_of};
use super::{Column, ColumnBuilder, RecordState, Records, Summary};
use crate::cond::{Content, Subject, compile, figures};
use crate::kind::ValueKind;
use crate::truth::Truth;

impl Column {
    /// The number of each record.
    fn numbers_of(&self, records: usize) -> Vec<usize> {
        match &self.numbers {
            Numbers::InOrder => (FIRST_TEXT..records + FIRST_TEXT).collect(),
            Numbers::One(numbers) => numbers.iter().map(|&number| number.into()).collect(),
            Numbers::Two(numbers) => numbers.iter().map(|&number| number.into()).collect(),
            Numbers::Four(numbers) => numbers.iter().map(|&number| number as usize).collect(),
        }
    }

    /// The memory that it takes.
    fn held(&self) -> usize {
        let numbers = match &self.numbers {
            Numbers::InOrder => 0,
            Numbers::One(numbers) => numbers.capacity(),
            Numbers::Two(numbers) => 2 * numbers.capacity(),
            Numbers::Four(numbers) => 4 * numbers.capacity(),
        };
        self.texts.capacity() + 4 * self.ends.capacity() + numbers
    }
}

fn column(texts: impl IntoIterator<Item = String>) -> Column {
    made(texts).1
}

fn made(texts: impl IntoIterator<Item = String>) -> (Summary, Column) {
    let mut builder = ColumnBuilder::new();
    for text in texts {
        let kind = kind_of(text.as_bytes()).expect("it is a value");
        builder.add(Some((kind, text.as_bytes())));
    }
    builder.finish()
}

#[test]
fn a_number_is_as_wide_as_it_must_be() {
    for (different, width) in [(1, 1), (253, 1), (254, 2), (65_533, 2), (65_534, 4)] {
        let texts = |count: usize| (0..count).map(move |at| (at % different).to_string());
        let twice = column(texts(different + 1));
        let once = column(texts(different));
        let bytes = twice.to_bytes();
        assert_eq!(bytes[0], width, "{different}");
        assert_eq!(once.to_bytes()[0], 0, "each record has a new text");
        let expected: Vec<_> = (FIRST_TEXT..different + FIRST_TEXT)
            .chain([FIRST_TEXT])
            .collect();
        assert_eq!(twice.numbers_of(different + 1), expected);
        assert_eq!(once.numbers_of(different), expected[..different]);
        let mut found = String::new();
        for text in twice.texts() {
            let _ = write!(found, "{} ", String::from_utf8_lossy(text));
        }
        let all: Vec<_> = texts(different).collect();
        assert_eq!(found.trim_end(), all.join(" "));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn what_is_read_takes_little_memory(
        random in prop::collection::vec(prop_oneof![0_u8..5, any::<u8>()], 0..60),
        numbers in prop::collection::vec(0_u32..300, 0..300),
        claimed in prop_oneof![0_u32..20, any::<u32>()],
        change in (any::<prop::sample::Index>(), any::<u8>()),
    ) {
        let mut sound = column(numbers.iter().map(u32::to_string)).to_bytes();
        let count = u32::try_from(numbers.len()).expect("it is small");
        let at = change.0.index(sound.len());
        sound[at] = change.1;
        for (records, bytes) in [(claimed, &random), (count, &sound), (claimed, &sound)] {
            let limit = 64 * (bytes.len() + records as usize);
            if let Some(column) = Column::read(records, bytes) {
                prop_assert!(column.held() <= limit);
                let found = column.numbers_of(records as usize);
                prop_assert_eq!(found.len(), records as usize);
                let end = column.texts().len() + FIRST_TEXT;
                prop_assert!(found.iter().all(|&number| number < end));
                prop_assert!(column.texts().all(|text| kind_of(text).is_some()));
            }
            if let Some(records) = Records::read(0, bytes) {
                let words = records.starts.capacity() + records.sizes.capacity()
                    + records.valid.capacity() + records.broken.capacity();
                prop_assert!(8 * words <= 64 * bytes.len());
            }
        }
    }
}

/// The key of a JSON text in the filter of a summary.
fn key(text: &str) -> u64 {
    let kind = kind_of(text.as_bytes()).expect("it is a value");
    let key = figures(kind, text.as_bytes()).key;
    key.unwrap_or_else(|| panic!("{text} has a key"))
}

fn are_equal(a: &str, b: &str) -> bool {
    let condition = compile(&format!("{a} == {b}")).expect("it compiles");
    let subject = Subject {
        content: Content::Text(b"{}"),
        number: None,
        key: None,
    };
    condition.test(&subject) == Truth::True
}

#[test]
fn numbers_that_are_equal_have_one_key() {
    let groups = [
        &["1", "1.0", "1e0", "10e-1"][..],
        &["-0", "0", "0.0", "-1e-400"],
        &["9007199254740993", "9007199254740992", "9007199254740992.5"],
        &["18446744073709551615", "18446744073709551616"],
        &["1e400", "1e999"],
        &["-1e400"],
        &["-1", "-1.0"],
        &["0.1", "1e-1"],
        &["5e-324"],
    ];
    let mut equal = 0;
    for a in groups.concat() {
        for b in groups.concat() {
            if are_equal(a, b) {
                assert_eq!(key(a), key(b), "{a} and {b}");
                equal += usize::from(a != b);
            }
        }
    }
    assert!(equal > 20, "pairs written in different ways: {equal}");
    // Texts and numbers that look alike are told apart.
    let others = [
        "1", "\"1\"", "0", "2", "true", "false", "null", "\"null\"", "\"\"",
    ];
    for (at, a) in others.iter().enumerate() {
        assert!(others[..at].iter().all(|b| key(a) != key(b)), "{a}");
    }
}

#[test]
fn texts_have_the_key_of_what_they_say() {
    for (a, b) in [
        (r#""a""#, r#""\u0061""#),
        (r#""\ud800""#, r#""\ufffd""#),
        (r#""\ud800""#, "\"\u{fffd}\""),
        (r#""\/""#, r#""/""#),
        ("\"\u{1f600}\"", r#""\ud83d\ude00""#),
    ] {
        assert_eq!(key(a), key(b), "{a} and {b}");
    }
    assert_ne!(key(r#""\\u0061""#), key(r#""a""#));
}

fn scalar() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<i64>().prop_map(|number| number.to_string()),
        any::<f64>()
            .prop_filter("JSON has only these", |number| number.is_finite())
            .prop_map(|number| format!("{number:e}")),
        (0_u32..100_000).prop_map(|number| format!("\"user {number}\"")),
        any::<u32>().prop_map(|number| format!("\"{number:x}\"")),
        prop::sample::select(&["true", "false", "null", "\"\"", "\"\\u0061\""][..])
            .prop_map(str::to_owned),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    #[test]
    fn the_filter_forgets_nothing(
        some in prop::collection::vec(scalar(), 1..300),
        count in prop_oneof![Just(0_usize), 0_usize..3_000, 0_usize..70_000],
        first in any::<u32>(),
    ) {
        // The numbers follow each other, which a weak hash does not spread well.
        let many = (0..count).map(|at| (u64::from(first) + at as u64).to_string());
        let all: Vec<_> = some.into_iter().chain(many).collect();
        let (summary, column) = made(all.iter().cloned());
        for text in &all {
            prop_assert!(summary.may_hold(key(text)), "{} is lost", text);
        }
        prop_assert!(summary.to_bytes().len() <= 50 + 10 * column.texts().len() / 8 + 8);
        let wrong = (0..10_000).filter(|at| summary.may_hold(key(&format!("\"other {at}\""))));
        let texts = wrong.count();
        let wrong = (0..10_000).filter(|at| summary.may_hold(key(&format!("-{at}.25"))));
        let numbers = wrong.count();
        // A filter for a few values has so few bits that chance decides.
        prop_assert!(column.texts().len() < 50 || texts <= 300 && numbers <= 300, "{} and {} of 10,000", texts, numbers);
    }
}

#[test]
fn the_smallest_and_the_largest() {
    let texts = [
        "5",
        "-2.5",
        "9007199254740993",
        r#""2026-12-15""#,
        r#""2026-12-15T07:00:00+07:00""#,
        r#""2026-12-14T23:59""#,
        r#""2026-12-15T10:00:00.250Z""#,
        r#""\u0032026-12-16""#,
        r#""2026-02-30""#,
        r#""3000""#,
        "[99999999999999999]",
        r#"{"a":"1970-01-01"}"#,
        "true",
        "null",
    ];
    // Moments of the texts above, worked out by hand.
    let day = 1_797_292_800_000;
    let moment = |text: &str| match text {
        r#""2026-12-15""# | r#""2026-12-15T07:00:00+07:00""# => Some(day),
        r#""2026-12-14T23:59""# => Some(day - 60_000),
        r#""2026-12-15T10:00:00.250Z""# => Some(day + 36_000_250),
        r#""\u0032026-12-16""# => Some(day + 86_400_000),
        _ => None,
    };
    // Every choice of them.
    for choice in 0..1_u32 << texts.len() {
        let chosen = texts.iter().enumerate();
        let chosen = chosen.filter(|(at, _)| choice >> at & 1 == 1);
        let chosen: Vec<_> = chosen.map(|(_, text)| (*text).to_owned()).collect();
        let summary = made(chosen.iter().cloned()).0;

        let mut numbers: Vec<f64> = chosen.iter().filter_map(|text| text.parse().ok()).collect();
        numbers.sort_by(f64::total_cmp);
        let ends = |list: &[f64]| Some((*list.first()?, *list.last()?));
        assert_eq!(summary.numbers, ends(&numbers), "{chosen:?}");

        let mut moments: Vec<_> = chosen.iter().filter_map(|text| moment(text)).collect();
        moments.sort_unstable();
        let ends = moments.first().copied().zip(moments.last().copied());
        assert_eq!(summary.moments, ends, "{chosen:?}");

        let all = !chosen.is_empty();
        let all_moments = all && chosen.iter().all(|text| moment(text).is_some());
        assert_eq!(
            summary.has_only(ValueKind::String) && !summary.other_texts,
            all_moments
        );
        let all_numbers = all && chosen.iter().all(|text| text.parse::<f64>().is_ok());
        assert_eq!(summary.has_only(ValueKind::Number), all_numbers);
    }
    let infinite = made(["1e400", "-1e400"].map(str::to_owned)).0;
    assert_eq!(infinite.numbers, Some((f64::NEG_INFINITY, f64::INFINITY)));
}

#[test]
fn a_summary_comes_back_as_it_was() {
    let mut all = Vec::new();
    for texts in [
        &[][..],
        &["1"],
        &["-1e400", "1e400", "[1]", "null", "false"],
        &[r#""2026-12-15""#],
        &[r#""2026-12-15""#, r#""x""#, "{}"],
    ] {
        for others in 0..8 {
            let mut builder = ColumnBuilder::new();
            for text in texts {
                let kind = kind_of(text.as_bytes()).expect("it is a value");
                builder.add(Some((kind, text.as_bytes())));
            }
            if others & 1 != 0 {
                builder.add(None);
            }
            if others & 2 != 0 {
                let long = format!("1{}", "0".repeat(1_100));
                builder.add(Some((ValueKind::Number, long.as_bytes())));
            }
            if others & 4 != 0 {
                builder.add_unknown();
            }
            let summary = builder.finish().0;
            assert_eq!(summary.missing, others & 1 != 0);
            assert_eq!(summary.too_long, others & 2 != 0);
            assert_eq!(
                summary.numbers.is_some(),
                texts.contains(&"1") || texts.len() == 5
            );
            let mut bytes = summary.to_bytes();
            assert_eq!(Summary::read(&bytes).as_ref(), Some(&summary));
            for end in 0..bytes.len() {
                assert_eq!(Summary::read(&bytes[..end]), None, "cut at {end}");
            }
            bytes.push(0);
            assert_eq!(Summary::read(&bytes), None);
            all.push(summary);
        }
    }
    assert_eq!(all.len(), 40);
}

/// Written out by hand and by another program, not by this one. When this test fails,
/// indexes on the disk of a user are read wrongly: then the format needs a new version,
/// not the test other numbers.
#[test]
fn the_bytes_on_the_disk_stay_the_same() {
    assert_eq!(key("\"a\""), 0x16bc_26fa_3458_bfad);
    assert_eq!(key("\"\\u0061\""), 0x16bc_26fa_3458_bfad);
    assert_eq!(key("1"), 0xe8ee_5585_8afd_77c1);
    assert_eq!(key("true"), 0xbdb8_bfd2_738f_4ddb);
    assert_eq!(key("null"), 0x0e49_abb0_b396_f44c);

    let hex = |bytes: &[u8]| {
        let mut text = String::new();
        for byte in bytes {
            let _ = write!(text, "{byte:02x}");
        }
        text
    };
    let mut builder = ColumnBuilder::new();
    builder.add(Some((ValueKind::Number, b"1")));
    builder.add(Some((ValueKind::String, b"\"2026-12-15\"")));
    builder.add(None);
    builder.add(Some((ValueKind::Boolean, b"true")));
    let (summary, column) = builder.finish();
    assert_eq!(
        hex(&summary.to_bytes()),
        // Types and marks, records, numbers, moments, the filter.
        "071904000000\
         000000000000f03f000000000000f03f\
         00b8ff76a201000000b8ff76a2010000\
         010000006514901284ca0084"
    );
    assert_eq!(
        column.to_bytes(),
        [
            &[1, 3, 0, 0, 0, 1, 0, 12, 0, 4, 0][..],
            b"1\"2026-12-15\"true",
            &[3, 4, 0, 5],
        ]
        .concat()
    );
    let mut records = Records::new(5);
    records.add(5, 10, RecordState::Valid);
    records.add(16, 300, RecordState::Broken);
    records.add(317, 0, RecordState::Unread);
    assert_eq!(
        records.to_bytes(),
        [
            3, 0, 0, 0, // How many.
            1, 0, 1, 1, // The gaps.
            2, 10, 0, 44, 1, 0, 0, // The sizes.
            1, 0, 1, 2, // The states.
        ]
    );
}
