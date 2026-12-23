//! Property tests of the whole engine, with the stand-in for the other modules.

use proptest::prelude::*;

use super::eval;
use super::plain::{LINE, samples};
use super::stand_in::StandIn;
use super::{Content, Subject, parse, program};
use crate::truth::Truth;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    #[test]
    fn equals_a_plain_evaluation(sample in samples()) {
        let tree = parse::<StandIn>(&sample.condition);
        prop_assert!(tree.is_ok(), "{}: {:?}", sample.condition, tree.err());
        let program = program::program::<StandIn>(&tree.expect("it compiles"));
        let subject = Subject {
            content: Content::Text(sample.record.as_bytes()),
            number: Some(LINE),
            key: None,
        };
        let found = eval::test::<StandIn>(&program, &subject);
        let expected = sample.expected.map_or(Truth::Unknown, Truth::from);
        prop_assert_eq!(found, expected);
    }
}
