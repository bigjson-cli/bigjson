//! Generated conditions on generated records, through the public interface: the
//! engine with the real `scan` and `formats` against a slow evaluator that uses
//! nothing of the crate.

use bigjson_core::cond::{Content, Subject, compile};
use bigjson_core::truth::Truth;
use proptest::prelude::*;

#[path = "../src/cond/plain.rs"]
mod plain;

use plain::{LINE, Sample, fixed_samples, samples};

fn check(sample: &Sample) -> Result<(), TestCaseError> {
    let condition = compile(&sample.condition);
    let condition =
        condition.map_err(|error| TestCaseError::fail(format!("{}: {error}", sample.condition)))?;
    let found = condition.test(&Subject {
        content: Content::Text(sample.record.as_bytes()),
        number: Some(LINE),
        key: None,
    });
    let expected = sample.expected.map_or(Truth::Unknown, Truth::from);
    prop_assert_eq!(found, expected, "{} on {}", sample.condition, sample.record);
    Ok(())
}

#[test]
fn the_fixed_samples_equal_a_plain_evaluation_from_outside() {
    for sample in fixed_samples() {
        check(&sample).unwrap_or_else(|error| panic!("{error}"));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn equals_a_plain_evaluation_from_outside(sample in samples()) {
        check(&sample)?;
    }
}
