use std::fmt::Write as _;

use proptest::prelude::*;

use super::values::{FIRST_TEXT, Numbers, kind_of};
use super::{Column, ColumnBuilder, Records};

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
    let mut builder = ColumnBuilder::new();
    for text in texts {
        let kind = kind_of(text.as_bytes()).expect("it is a value");
        builder.add(Some((kind, text.as_bytes())));
    }
    builder.finish().1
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
