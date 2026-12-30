//! The conditions that a profile suggests (design spec, section 8, "Field
//! profile and suggestions"; UI reference, section 5, "Suggestions").
//!
//! A share is always that of the sampled records that the condition matches,
//! broken ones included, so what is counted here follows the rules by which
//! `cond` compares.

use std::fmt::Write as _;

use super::number::{Equal, Number};
use super::{Scalar, SeenType, Suggestion, SuggestionGroup};
use crate::cancel::Cancel;
use crate::cond;
use crate::error::Error;
use crate::formats::Format;
use crate::limits::LARGE_RECORD_PERCENTILE;
use crate::path::{FieldPath, FieldStep};

/// A field has conditions on its values only with this many different ones.
const VALUES_DIFFERENT: std::ops::RangeInclusive<usize> = 2..=12;
/// Most values of one field that are suggested.
const VALUES_PER_FIELD: usize = 4;
/// A longer value makes a long chip, so it is not suggested.
const VALUE_MAX_CHARS: usize = 60;
/// A field is measured when its numbers have more than this many different
/// values.
pub(super) const MEASURED_ABOVE: usize = 50;
/// A field is "missing" in more than the first and less than the second share
/// of the records.
const PRESENCE: (f64, f64) = (0.005, 0.995);
/// Records are called large only in a sample of more than this many.
const LARGE_SAMPLE_ABOVE: u64 = 100;
/// Most conditions in a profile. A wide file has one hundred thousand, and
/// their message would be too large to be sent.
const LISTED_MAX: usize = 1_000;
/// Most bytes that the listed conditions and their fields take in a message
/// together, `LISTED_OVERHEAD` for each one included.
const LISTED_MAX_BYTES: usize = 960 * 1024;
/// What one takes beside its texts: the names, the group and the share.
const LISTED_OVERHEAD: usize = 100;
/// A field with a longer path gets no condition.
const PATH_MAX_CHARS: usize = 200;

/// What was counted in one field.
pub(super) struct Evidence<'a> {
    pub path: &'a FieldPath,
    /// Records that have the field.
    pub with: u64,
    /// Most frequent first; whole and other numbers are one type when both
    /// occur.
    pub types: &'a [(SeenType, u64)],
    /// All different values that are not arrays or objects, most frequent
    /// first, when they are listed.
    pub values: Option<&'a [(Scalar, u64)]>,
    /// The format that the profile names, and how many texts fit it.
    pub format: Option<(Format, u64)>,
    pub empty_strings: u64,
    pub empty_arrays: u64,
    pub empty_objects: u64,
    pub numbers: Option<NumberEvidence>,
}

/// What was counted in the numbers of a field.
pub(super) struct NumberEvidence {
    /// Whether there are more than [`MEASURED_ABOVE`] different ones.
    pub many: bool,
    /// The upper end, as it is written: the number at the high percentile.
    /// When numbers were thrown away and none that was kept lies above that
    /// one, it is the next kept number below it.
    pub bound: String,
    /// How many are above it: an estimate when numbers were thrown away.
    pub above: f64,
    pub zeros: u64,
    pub negatives: u64,
}

/// A condition before it is known whether it compiles.
struct Candidate {
    text: String,
    /// How many records match.
    matches: f64,
    field: Option<FieldPath>,
}

/// The conditions, by group, in the order of the fields.
#[derive(Default)]
pub(super) struct Suggestions {
    /// Valid records of the sample, to be set before the first field.
    pub valid: u64,
    groups: [Vec<Candidate>; 8],
}

const GROUPS: [SuggestionGroup; 8] = [
    SuggestionGroup::Values,
    SuggestionGroup::Missing,
    SuggestionGroup::Types,
    SuggestionGroup::Formats,
    SuggestionGroup::Numbers,
    SuggestionGroup::Empties,
    SuggestionGroup::Broken,
    SuggestionGroup::Large,
];

#[expect(clippy::cast_precision_loss, reason = "counts of a sample are small")]
fn float(count: u64) -> f64 {
    count as f64
}

impl Suggestions {
    fn push(
        &mut self,
        group: SuggestionGroup,
        text: String,
        matches: f64,
        field: Option<&FieldPath>,
    ) {
        if matches > 0.0 {
            self.groups[group as usize].push(Candidate {
                text,
                matches,
                field: field.cloned(),
            });
        }
    }

    /// The conditions on one field. A field inside an array gets none.
    pub(super) fn field(&mut self, evidence: &Evidence<'_>) {
        let path = evidence.path;
        if path.0.contains(&FieldStep::Each) || path.to_string().chars().count() > PATH_MAX_CHARS {
            return;
        }
        self.values(evidence);
        let records = self.valid;
        let presence = float(evidence.with) / float(records.max(1));
        if presence > PRESENCE.0 && presence < PRESENCE.1 {
            let text = format!("missing({path})");
            let matches = float(records - evidence.with);
            self.push(SuggestionGroup::Missing, text, matches, Some(path));
        }
        let real: Vec<_> = evidence
            .types
            .iter()
            .filter(|(seen, _)| *seen != SeenType::Null)
            .collect();
        for &&(seen, count) in real.iter().skip(1) {
            // not a text: a suggested filter, which is syntax
            let text = format!("{path} is {}", kind(seen));
            self.push(SuggestionGroup::Types, text, float(count), Some(path));
        }
        if let (Some((format, fit)), [(SeenType::String, texts)]) = (
            evidence.format,
            &real.iter().map(|&&found| found).collect::<Vec<_>>()[..],
        ) && fit < *texts
        {
            // not a text: a suggested filter, which is syntax
            let text = format!("not ({path} is {})", format.name());
            let matches = float(records - fit);
            self.push(SuggestionGroup::Formats, text, matches, Some(path));
        }
        self.numbers(evidence);
        self.empties(evidence);
    }

    fn values(&mut self, evidence: &Evidence<'_>) {
        let Some(values) = evidence
            .values
            .filter(|values| VALUES_DIFFERENT.contains(&values.len()))
        else {
            return;
        };
        let path = evidence.path;
        let rarest_first = values.iter().rev().filter_map(|(value, count)| {
            let written = written(value)?;
            Some((value, written, *count))
        });
        for (value, written, count) in rarest_first.take(VALUES_PER_FIELD) {
            // Numbers that the profile tells apart can be equal to `cond`.
            let matches = match value {
                Scalar::Number(text) => {
                    let number = Number::written(text).equal;
                    values
                        .iter()
                        .filter(|(other, _)| {
                            matches!(other, Scalar::Number(other)
                                if equal(number, Number::written(other).equal))
                        })
                        .map(|(_, count)| count)
                        .sum()
                }
                _ => count,
            };
            let text = format!("{path} == {written}");
            self.push(SuggestionGroup::Values, text, float(matches), Some(path));
        }
    }

    fn numbers(&mut self, evidence: &Evidence<'_>) {
        let path = evidence.path;
        let is_id = matches!(path.0.last(), Some(FieldStep::Key(name))
            if name == "id" || name.ends_with("_id"));
        let Some(numbers) = evidence
            .numbers
            .as_ref()
            .filter(|numbers| numbers.many && !is_id)
        else {
            return;
        };
        let group = SuggestionGroup::Numbers;
        let above = format!("{path} > {}", numbers.bound);
        self.push(group, above, numbers.above, Some(path));
        let zero = format!("{path} == 0");
        self.push(group, zero, float(numbers.zeros), Some(path));
        let negative = format!("{path} < 0");
        self.push(group, negative, float(numbers.negatives), Some(path));
    }

    fn empties(&mut self, evidence: &Evidence<'_>) {
        let path = evidence.path;
        let count = |wanted| {
            let found = evidence.types.iter().find(|(seen, _)| *seen == wanted);
            found.map(|&(_, count)| count)
        };
        let group = SuggestionGroup::Empties;
        if let Some(nulls) = count(SeenType::Null) {
            self.push(group, format!("{path} == null"), float(nulls), Some(path));
        }
        if count(SeenType::Array).is_some() {
            // `len` of an empty text and of an empty object is 0 too.
            let empty = evidence.empty_strings + evidence.empty_arrays + evidence.empty_objects;
            self.push(group, format!("len({path}) == 0"), float(empty), Some(path));
        } else if count(SeenType::String).is_some() {
            let empty = float(evidence.empty_strings);
            self.push(group, format!("{path} == \"\""), empty, Some(path));
        }
    }

    /// The conditions on whole records. `sizes` are those of the sampled
    /// records whose size is known.
    pub(super) fn records(&mut self, broken: u64, sampled: u64, mut sizes: Vec<u64>) {
        let text = "$valid == false".to_owned();
        self.push(SuggestionGroup::Broken, text, float(broken), None);
        if sampled <= LARGE_SAMPLE_ABOVE || sizes.is_empty() {
            return;
        }
        sizes.sort_unstable();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a position in a short list"
        )]
        let place = (LARGE_RECORD_PERCENTILE * float(sizes.len() as u64)).floor() as usize;
        let bound = sizes[place.min(sizes.len() - 1)];
        let above = sizes.iter().filter(|&&size| size > bound).count();
        let text = format!("$bytes > {bound}");
        self.push(SuggestionGroup::Large, text, float(above as u64), None);
    }

    /// The conditions that compile, in the order of display, within the limits
    /// of [`LISTED_MAX`] and [`LISTED_MAX_BYTES`].
    ///
    /// The groups take turns, one condition each, so a group with many never
    /// crowds out another, and what one group does not use goes to the others.
    /// Each keeps its first ones.
    pub(super) fn finish(self, sampled: u64, cancel: &Cancel) -> Result<Vec<Suggestion>, Error> {
        let mut waiting = self.groups.map(Vec::into_iter);
        let mut listed: [Vec<Suggestion>; 8] = Default::default();
        let (mut count, mut bytes) = (0, 0);
        let mut more = true;
        while more && count < LISTED_MAX {
            more = false;
            for ((group, candidates), taken) in
                GROUPS.into_iter().zip(&mut waiting).zip(&mut listed)
            {
                if count == LISTED_MAX {
                    break;
                }
                // The next one of the group that can be listed.
                for candidate in candidates.by_ref() {
                    if cancel.is_cancelled() {
                        return Err(Error::Cancelled);
                    }
                    let field = candidate.field.as_ref().map(ToString::to_string);
                    let size = LISTED_OVERHEAD
                        + in_json(&candidate.text)
                        + field.as_deref().map_or(0, in_json);
                    if bytes + size > LISTED_MAX_BYTES || cond::compile(&candidate.text).is_err() {
                        continue;
                    }
                    taken.push(Suggestion {
                        group,
                        text: candidate.text,
                        share: candidate.matches / float(sampled.max(1)),
                        field: candidate.field,
                    });
                    count += 1;
                    bytes += size;
                    more = true;
                    break;
                }
            }
        }
        Ok(listed.into_iter().flatten().collect())
    }
}

/// The bytes of a text inside a JSON string, at most.
fn in_json(text: &str) -> usize {
    text.chars()
        .map(|character| match character {
            '"' | '\\' => 2,
            control if control < ' ' => 6,
            other => other.len_utf8(),
        })
        .sum()
}

/// The word after `is` for a type.
fn kind(seen: SeenType) -> &'static str {
    match seen {
        SeenType::String => "string",
        SeenType::Integer => "integer",
        SeenType::Number => "number",
        SeenType::Boolean => "boolean",
        SeenType::Null => "null",
        SeenType::Array => "array",
        SeenType::Object => "object",
    }
}

/// A value as a condition writes it, the same as JSON. `None` for one that is
/// not suggested: `null`, an empty text, and a long one.
fn written(value: &Scalar) -> Option<String> {
    match value {
        Scalar::Null => None,
        Scalar::Boolean(value) => Some(value.to_string()),
        Scalar::Number(text) => (text.len() <= VALUE_MAX_CHARS).then(|| text.clone()),
        Scalar::String(text) => {
            let suited = !text.is_empty() && text.chars().count() <= VALUE_MAX_CHARS;
            suited.then(|| quoted(text))
        }
    }
}

fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            control if control < ' ' => {
                // Writing to a `String` does not fail.
                let _ = write!(quoted, "\\u{:04x}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

#[expect(clippy::cast_precision_loss, reason = "as `cond` compares them")]
fn double(number: Equal) -> f64 {
    match number {
        Equal::Integer(value) => value as f64,
        Equal::Double(bits) => f64::from_bits(bits),
    }
}

/// As `cond` compares: exactly for two 64-bit integers, as doubles for any
/// other pair.
fn equal(a: Equal, b: Equal) -> bool {
    match (a, b) {
        (Equal::Integer(a), Equal::Integer(b)) => a == b,
        _ => double(a) == double(b),
    }
}

/// Whether `a > b`, as `cond` compares.
pub(super) fn greater(a: Equal, b: Equal) -> bool {
    match (a, b) {
        (Equal::Integer(a), Equal::Integer(b)) => a > b,
        _ => double(a) > double(b),
    }
}

/// Whether a number is 0, and whether it is below 0.
pub(super) fn sign(number: Equal) -> (bool, bool) {
    let double = double(number);
    (double == 0.0, double < 0.0)
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::sync::Arc;

    use proptest::collection::vec;
    use proptest::prelude::*;

    use super::*;
    use crate::cond::{self, Content, Subject};
    use crate::doc::Containers;
    use crate::jsonl::Lines;
    use crate::path::{FieldPath, FieldStep};
    use crate::profile::fields::Tree;
    use crate::profile::{Field, Profile, profile};

    fn of_lines(text: &str) -> Profile {
        let file = Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None);
        profile(&file, &Cancel::new()).expect("it reads")
    }

    fn of_document(text: &str) -> Profile {
        let bytes = Arc::new(text.as_bytes().to_vec());
        let root = Containers::new().document(bytes, 0).expect("it opens");
        profile(&*root, &Cancel::new()).expect("it reads")
    }

    /// One record on each line: `{"<name>":<value>}`.
    fn of_values<S: AsRef<str>>(name: &str, values: impl IntoIterator<Item = S>) -> Profile {
        let lines = values
            .into_iter()
            .map(|value| format!("{{\"{name}\":{}}}\n", value.as_ref()));
        of_lines(&lines.collect::<String>())
    }

    fn of_group(profile: &Profile, group: SuggestionGroup) -> Vec<(&str, f64)> {
        profile
            .suggestions
            .iter()
            .filter(|suggestion| suggestion.group == group)
            .map(|suggestion| (suggestion.text.as_str(), suggestion.share))
            .collect()
    }

    fn texts(profile: &Profile) -> Vec<&str> {
        profile
            .suggestions
            .iter()
            .map(|suggestion| suggestion.text.as_str())
            .collect()
    }

    #[test]
    fn rare_values_come_first() {
        let values = std::iter::repeat_n("\"info\"", 90)
            .chain(std::iter::repeat_n("\"warn\"", 8))
            .chain(std::iter::repeat_n("\"error\"", 2));
        let profile = of_values("level", values);
        assert_eq!(
            of_group(&profile, SuggestionGroup::Values),
            [
                ("level == \"error\"", 0.02),
                ("level == \"warn\"", 0.08),
                ("level == \"info\"", 0.9),
            ]
        );
        assert_eq!(
            profile.suggestions[0].field,
            Some(FieldPath(vec![FieldStep::Key("level".to_owned())]))
        );
    }

    #[test]
    fn thirteen_values_give_none() {
        let different = |count: u32| {
            let profile = of_values("a", (0..count).map(|n| format!("\"v{n}\"")));
            of_group(&profile, SuggestionGroup::Values).len()
        };
        assert_eq!(different(13), 0);
        assert_eq!(different(12), 4);
    }

    #[test]
    fn a_field_that_is_almost_everywhere_is_missed() {
        let missing = |with: usize| {
            let text = "{\"a\":1}\n".repeat(with) + &"{}\n".repeat(1000 - with);
            let profile = of_lines(&text);
            of_group(&profile, SuggestionGroup::Missing)
                .into_iter()
                .map(|(text, share)| (text.to_owned(), share))
                .collect::<Vec<_>>()
        };
        assert_eq!(missing(500), [("missing(a)".to_owned(), 0.5)]);
        assert_eq!(missing(996), []);
        assert_eq!(missing(4), []);
    }

    #[test]
    fn another_type_is_an_outlier() {
        let numbers = ["1", "2", "3", "4", "5", "6", "7", "8", "9"];
        let profile = of_values("a", numbers.iter().copied().chain(["\"x\""]));
        assert_eq!(
            of_group(&profile, SuggestionGroup::Types),
            [("a is string", 0.1)]
        );
        let profile = of_values("a", numbers.iter().copied().chain(["null"]));
        assert_eq!(of_group(&profile, SuggestionGroup::Types), []);
    }

    #[test]
    fn texts_that_do_not_fit_are_an_outlier() {
        let emails = std::iter::repeat_n("\"ada@example.com\"", 19);
        let profile = of_values("a", emails.chain(["\"x\""]));
        assert_eq!(
            of_group(&profile, SuggestionGroup::Formats),
            [("not (a is email)", 0.05)]
        );
    }

    fn one_to_a_hundred(name: &str) -> Profile {
        of_values(name, (1..=100).map(|n| n.to_string()))
    }

    #[test]
    fn numbers_have_an_upper_end() {
        assert_eq!(
            of_group(&one_to_a_hundred("a"), SuggestionGroup::Numbers),
            [("a > 96", 0.04)]
        );
    }

    #[test]
    fn ids_are_not_measured() {
        for name in ["user_id", "id"] {
            let profile = one_to_a_hundred(name);
            assert_eq!(of_group(&profile, SuggestionGroup::Numbers), []);
        }
        assert_eq!(
            of_group(&one_to_a_hundred("grid"), SuggestionGroup::Numbers),
            [("grid > 96", 0.04)]
        );
    }

    #[test]
    fn an_estimated_upper_end_is_still_one_that_records_pass() {
        // 40 columns, each with every number from 0 to 19,999: more numbers
        // than the profile keeps.
        let mut text = String::new();
        for record in 0..20_000 {
            let columns: Vec<String> = (0..40).map(|c| format!("\"c{c}\":{record}")).collect();
            writeln!(text, "{{{}}}", columns.join(",")).expect("written");
        }
        let profile = of_lines(&text);
        let numbers = profile.fields[0].numbers.as_ref().expect("numbers");
        assert!(numbers.estimated, "the premise");
        let above: Vec<_> = of_group(&profile, SuggestionGroup::Numbers)
            .into_iter()
            .filter(|(text, _)| text.starts_with("c0 > "))
            .collect();
        assert_eq!(above.len(), 1);
        let bound: u64 = above[0].0["c0 > ".len()..].parse().expect("a number");
        assert!((18_000..19_999).contains(&bound), "{bound}");
        assert!((0.03..0.07).contains(&above[0].1), "{above:?}");
        // The counts of zero are not estimates.
        assert!(of_group(&profile, SuggestionGroup::Numbers).contains(&("c0 == 0", 0.000_05)));
    }

    #[test]
    fn nothing_and_empty() {
        let profile = of_lines("{\"a\":null,\"b\":\"\",\"c\":[]}\n");
        assert_eq!(
            of_group(&profile, SuggestionGroup::Empties),
            [("a == null", 1.0), ("b == \"\"", 1.0), ("len(c) == 0", 1.0)]
        );
    }

    #[test]
    fn broken_and_large_records() {
        let mut text = String::new();
        for record in 0..200 {
            if record == 100 {
                writeln!(text, "{{\"a\":\"{}\"}}", "x".repeat(1_000_000)).expect("written");
            } else if record % 20 == 10 {
                text.push_str("{\"a\":\n");
            } else {
                text.push_str("{\"a\":1}\n");
            }
        }
        let profile = of_lines(&text);
        assert_eq!(profile.sampled, 200);
        assert_eq!(
            of_group(&profile, SuggestionGroup::Broken),
            [("$valid == false", 0.05)]
        );
        let large = of_group(&profile, SuggestionGroup::Large);
        assert_eq!(large.len(), 1, "{large:?}");
        assert!(large[0].0.starts_with("$bytes > "), "{large:?}");
        assert!(large[0].1 > 0.0 && large[0].1 <= 0.01, "{large:?}");
    }

    #[test]
    fn large_records_are_those_above_the_99th_percentile() {
        // 200 sizes, each once and out of order: `{"a":""}` has 8 bytes, and
        // the text has from 0 to 199 more.
        let values = (0..200).map(|n| format!("\"{}\"", "x".repeat(n * 7 % 200)));
        let profile = of_values("a", values);
        // At position 198 of the sorted sizes stands the second largest one.
        assert_eq!(
            of_group(&profile, SuggestionGroup::Large),
            [("$bytes > 206", 0.005)]
        );
    }

    #[test]
    fn fields_in_arrays_get_none() {
        let profile = of_lines("{\"items\":[{\"price\":1}]}\n{\"items\":[{\"price\":\"x\"},{}]}\n");
        assert!(!profile.fields.is_empty());
        assert_eq!(texts(&profile), Vec::<&str>::new());
    }

    #[test]
    fn odd_names_are_quoted() {
        for name in ["a b", "and", "x-y", "", "q\"uote", "tab\there", "date-time"] {
            let written = name.replace('"', "\\\"").replace('\t', "\\t");
            let text = format!("{{\"{written}\":null}}\n{{}}\n");
            let profile = of_lines(&text);
            assert_eq!(profile.suggestions.len(), 2, "{name:?}");
            for suggestion in &profile.suggestions {
                let condition = cond::compile(&suggestion.text).expect("it compiles");
                let path = FieldPath(vec![FieldStep::Key(name.to_owned())]);
                assert_eq!(condition.reads().fields, [path], "{}", suggestion.text);
            }
        }
    }

    #[test]
    fn a_long_value_is_no_chip() {
        let fits = format!("\"{}\"", "é".repeat(60));
        let long = format!("\"{}\"", "é".repeat(61));
        let profile = of_values("a", [fits.as_str(), long.as_str()]);
        let expected = format!("a == {fits}");
        assert_eq!(
            of_group(&profile, SuggestionGroup::Values),
            [(expected.as_str(), 0.5)]
        );
    }

    #[test]
    fn nothing_is_above_an_infinite_number() {
        let values = (1..=60)
            .map(|n| n.to_string())
            .chain(std::iter::repeat_n("1E+400".to_owned(), 40));
        let profile = of_values("a", values);
        assert_eq!(of_group(&profile, SuggestionGroup::Numbers), []);
    }

    #[test]
    fn a_condition_that_does_not_compile_is_left_out() {
        let mut suggestions = Suggestions::default();
        let group = SuggestionGroup::Numbers;
        suggestions.push(group, "a > 1.".to_owned(), 1.0, None);
        suggestions.push(group, "a > 1".to_owned(), 1.0, None);
        let found = suggestions
            .finish(2, &Cancel::new())
            .expect("not cancelled");
        let texts: Vec<_> = found.iter().map(|found| found.text.as_str()).collect();
        assert_eq!(texts, ["a > 1"]);
    }

    #[test]
    fn numbers_that_conditions_take_as_equal_count_together() {
        // The second one is not whole, but the nearest double is 1.
        let profile = of_values("a", ["1", "1.0000000000000000001", "2", "2"]);
        let shares: Vec<_> = of_group(&profile, SuggestionGroup::Values)
            .into_iter()
            .map(|(_, share)| share)
            .collect();
        assert_eq!(shares, [0.5, 0.5, 0.5]);
    }

    #[test]
    fn the_compiling_can_be_cancelled() {
        let mut suggestions = Suggestions::default();
        suggestions.push(SuggestionGroup::Broken, "a".to_owned(), 1.0, None);
        let cancel = Cancel::new();
        cancel.cancel();
        let found = suggestions.finish(1, &cancel);
        assert!(matches!(found, Err(Error::Cancelled)));
    }

    /// What the suggestions take in a message.
    fn as_json(suggestions: &[Suggestion]) -> usize {
        let list: Vec<_> = suggestions
            .iter()
            .map(|suggestion| {
                serde_json::json!({
                    "group": format!("{:?}", suggestion.group).to_lowercase(),
                    "text": suggestion.text,
                    "share": suggestion.share,
                    "field": suggestion.field.as_ref().map(ToString::to_string),
                })
            })
            .collect();
        serde_json::to_string(&list).expect("JSON").len()
    }

    /// 10,000 columns and 9 records, with values of many types in each column.
    fn mixed_columns(name: impl Fn(usize) -> String) -> Profile {
        const VALUES: [&str; 9] = ["1", "\"x\"", "true", "null", "[]", "{}", "\"\"", "2", "3"];
        let names: Vec<String> = (0..10_000).map(name).collect();
        let mut text = String::new();
        for row in 0..VALUES.len() {
            let members: Vec<String> = names
                .iter()
                .enumerate()
                .map(|(column, name)| format!("\"{name}\":{}", VALUES[(row + column) % 9]))
                .collect();
            writeln!(text, "{{{}}}", members.join(",")).expect("written");
        }
        of_lines(&text)
    }

    #[test]
    fn a_wide_file_gives_a_list_that_fits_a_message() {
        let names: [Box<dyn Fn(usize) -> String>; 3] = [
            Box::new(|column| format!("c{column:0>199}")),
            Box::new(|column| format!("c{column:0>649}")),
            // 320 quotes, each written with a backslash.
            Box::new(|column| format!("{}{column}", "\\\"".repeat(320))),
        ];
        for (case, name) in names.into_iter().enumerate() {
            let profile = mixed_columns(name);
            assert!(profile.suggestions.len() <= 1_000, "case {case}");
            let bytes = as_json(&profile.suggestions);
            assert!(bytes < 1 << 20, "case {case}: {bytes} bytes");
            // Paths of 200 characters are suggested, longer ones are not.
            assert_eq!(profile.suggestions.is_empty(), case > 0, "case {case}");
            assert!(!profile.partly, "case {case}");
        }
    }

    #[test]
    fn a_path_of_more_than_200_characters_gets_none() {
        let suggested = |length: usize| {
            let name = "n".repeat(length);
            !of_lines(&format!("{{\"{name}\":null}}\n"))
                .suggestions
                .is_empty()
        };
        assert!(suggested(200));
        assert!(!suggested(201));
    }

    #[test]
    fn long_conditions_stay_below_the_bytes() {
        let mut suggestions = Suggestions::default();
        for number in 0..1_000 {
            let text = format!("a > {number}{}", "0".repeat(4_000));
            suggestions.push(SuggestionGroup::Numbers, text, 1.0, None);
        }
        let found = suggestions
            .finish(1, &Cancel::new())
            .expect("not cancelled");
        assert!(found.len() > 100, "{}", found.len());
        let bytes = as_json(&found);
        assert!(bytes < 1 << 20, "{bytes} bytes");
    }

    /// 200 records that give candidates in every group, far more than are
    /// listed in most of them.
    fn a_wide_mixed_file() -> String {
        let mut text = String::new();
        for row in 0..200 {
            if row == 7 {
                text.push_str("{\"broken\":\n");
                continue;
            }
            let mut members = vec![format!("\"pad\":\"{}\"", "p".repeat(row))];
            for column in 0..200 {
                members.push(format!(
                    "\"v{column}\":\"{}\"",
                    if row % 2 == 0 { "a" } else { "b" }
                ));
                if row % 2 == 0 {
                    members.push(format!("\"m{column}\":1"));
                }
                let typed = if row % 9 == 0 { "true" } else { "1" };
                members.push(format!("\"t{column}\":{typed}"));
                let mail = if row == 3 { "x" } else { "ada@example.com" };
                members.push(format!("\"f{column}\":\"{mail}\""));
                members.push(format!("\"n{column}\":{row}"));
                let nothing = if row % 3 == 0 { "null" } else { "1" };
                members.push(format!("\"e{column}\":{nothing}"));
            }
            writeln!(text, "{{{}}}", members.join(",")).expect("written");
        }
        text
    }

    #[test]
    fn every_group_keeps_its_places() {
        let text = a_wide_mixed_file();
        let profile = of_lines(&text);
        assert_eq!(profile.suggestions.len(), 1_000);
        let of = |group| of_group(&profile, group).len();
        let shares: Vec<usize> = GROUPS.into_iter().map(of).collect();
        // Broken and large records have one condition each. The six others
        // share the 998 places that are left.
        assert_eq!(shares[6..], [1, 1]);
        for &share in &shares[..6] {
            assert!((166..=167).contains(&share), "{shares:?}");
        }
        // Each group keeps its first ones, in the order of the fields.
        assert_eq!(
            of_group(&profile, SuggestionGroup::Missing)[0].0,
            "missing(m0)"
        );
        assert_eq!(of_lines(&text).suggestions, profile.suggestions);
    }

    /// The conditions on numbers of a table, before the list is cut, and its
    /// fields.
    fn numbers_of_a_table(
        rows: i64,
        columns: usize,
        value: impl Fn(i64) -> i64,
    ) -> (Vec<String>, Vec<Field>) {
        let cancel = Cancel::new();
        let mut tree = Tree::new();
        for row in 0..rows {
            let value = value(row);
            let members: Vec<String> = (0..columns).map(|c| format!("\"c{c}\":{value}")).collect();
            let record = format!("{{{}}}", members.join(","));
            tree.add(record.as_bytes(), &cancel).expect("not cancelled");
        }
        let mut suggestions = Suggestions::default();
        let fields = tree
            .into_fields(&cancel, &mut suggestions)
            .expect("not cancelled");
        assert!(
            fields
                .iter()
                .all(|field| field.numbers.as_ref().is_some_and(|n| n.estimated)),
            "the premise: thinned"
        );
        let group = &suggestions.groups[SuggestionGroup::Numbers as usize];
        let texts = group.iter().map(|candidate| candidate.text.clone());
        (texts.collect(), fields)
    }

    #[test]
    fn thinning_takes_no_field_out_of_the_numbers() {
        for (rows, columns) in [(100, 10_000), (1_000, 4_000)] {
            // 0, -1, and then all different.
            let value = |row| if row == 1 { -1 } else { row };
            let (texts, _) = numbers_of_a_table(rows, columns, value);
            let found: std::collections::HashSet<&str> = texts
                .iter()
                .map(|text| text.trim_end_matches(|c: char| c.is_ascii_digit()))
                .collect();
            for column in 0..columns {
                for start in [format!("c{column} > "), format!("c{column} < ")] {
                    assert!(found.contains(start.as_str()), "{rows} rows: {start}");
                }
                assert!(texts.contains(&format!("c{column} == 0")), "{rows} rows");
            }
        }
    }

    #[test]
    fn an_estimated_bound_is_below_the_largest_number() {
        let (texts, fields) = numbers_of_a_table(100, 10_000, |row| row + 1);
        assert_eq!(texts.len(), fields.len());
        // Some fields kept so little that their percentile is their largest.
        let at_the_top = fields.iter().filter(|field| {
            let numbers = field.numbers.as_ref().expect("numbers");
            numbers.p95 == numbers.maximum
        });
        assert!(at_the_top.count() > 0, "the premise");
        for text in &texts {
            let bound = text.split(" > ").nth(1).expect("an upper bound");
            assert!(bound.parse::<i64>().expect("a number") < 100, "{text}");
        }
    }

    /// The share that each condition `column > x` states, and the share of the
    /// records that it finds.
    fn upper_ends(records: &[String]) -> Vec<(String, f64, f64)> {
        let profile = of_lines(&(records.join("\n") + "\n"));
        assert!(profile.whole, "the premise");
        let found = profile
            .suggestions
            .iter()
            .filter(|suggestion| suggestion.text.contains(" > "));
        // A few columns stand for all of them: testing is slow.
        found
            .take(3)
            .map(|suggestion| {
                let condition = cond::compile(&suggestion.text).expect("it compiles");
                let matches = records
                    .iter()
                    .filter(|record| {
                        let subject = Subject {
                            content: Content::Text(record.as_bytes()),
                            number: None,
                            key: None,
                        };
                        condition.test(&subject).is_true()
                    })
                    .count();
                let truth = float(matches as u64) / float(records.len() as u64);
                (suggestion.text.clone(), suggestion.share, truth)
            })
            .collect()
    }

    #[test]
    fn a_share_above_a_repeated_maximum_is_counted() {
        type Value = fn(u64) -> String;
        let cases: [(u64, usize, Value); 3] = [
            // 1 in 10 is 100, the rest from 0 to 99.
            (20_000, 30, |row| {
                let value = if row % 10 == 3 { 100 } else { row * 7 % 100 };
                value.to_string()
            }),
            // 3 in 4 are 1.0, the rest below.
            (20_000, 30, |row| {
                if row % 4 == 0 {
                    format!("0.{:03}", row / 4 % 997)
                } else {
                    "1.0".to_owned()
                }
            }),
            // All but 60 are the maximum.
            (1_000, 4_000, |row| {
                if row < 60 {
                    format!("5.{row:02}")
                } else {
                    "6".to_owned()
                }
            }),
        ];
        for (case, (rows, columns, value)) in cases.into_iter().enumerate() {
            let records: Vec<String> = (0..rows)
                .map(|row| {
                    let value = value(row);
                    let members: Vec<String> =
                        (0..columns).map(|c| format!("\"c{c}\":{value}")).collect();
                    format!("{{{}}}", members.join(","))
                })
                .collect();
            let found = upper_ends(&records);
            assert_eq!(found.len(), 3, "case {case}: {found:?}");
            for (text, given, truth) in found {
                assert!(
                    given < truth * 1.5 && given > truth / 1.5,
                    "case {case}: {text}: {given} given, {truth} true"
                );
            }
        }
    }

    #[test]
    fn numbers_too_long_to_be_kept_are_counted_above_an_estimated_end() {
        for sign in ["", "-"] {
            // Every second number of the first column has 4,200 digits.
            let long = format!("{sign}1{}", "0".repeat(4_199));
            let records: Vec<String> = (0..12_000_u64)
                .map(|row| {
                    let value = (row / 2 * 7 % 1_000).to_string();
                    let mut members: Vec<String> =
                        (0..80).map(|c| format!("\"c{c}\":{value}")).collect();
                    if row % 2 == 1 {
                        members[0] = format!("\"c0\":{long}");
                    }
                    format!("{{{}}}", members.join(","))
                })
                .collect();
            let (text, given, truth) = upper_ends(&records).remove(0);
            assert!(text.starts_with("c0 > "), "{text}");
            assert!(
                given < truth * 1.2 && given > truth / 1.2,
                "\"{sign}\": {text}: {given} given, {truth} true"
            );
        }
    }

    #[test]
    fn a_field_is_measured_from_51_different_numbers_on() {
        let measured = |different: u32| {
            // Each three times, and 1 in three spellings.
            let values = (0..different).flat_map(|n| {
                if n == 1 {
                    ["1".to_owned(), "1.0".to_owned(), "1e0".to_owned()]
                } else {
                    [n.to_string(), n.to_string(), n.to_string()]
                }
            });
            let profile = of_values("a", values);
            !of_group(&profile, SuggestionGroup::Numbers).is_empty()
        };
        assert!(!measured(50));
        assert!(measured(51));
    }

    #[test]
    fn escapes_and_what_stands_beside_the_texts_count_in_the_bytes() {
        // A name of quotes and backslashes: each takes 4 bytes in the message.
        let path = FieldPath(vec![FieldStep::Key("\"\\".repeat(60))]);
        let text = format!("missing({path})");
        let mut suggestions = Suggestions::default();
        for _ in 0..1_000 {
            suggestions.push(SuggestionGroup::Missing, text.clone(), 1.0, Some(&path));
        }
        let found = suggestions
            .finish(30_000, &Cancel::new())
            .expect("not cancelled");
        assert!(found.len() > 800, "{}", found.len());
        let bytes = as_json(&found);
        assert!(bytes < 1 << 20, "{bytes} bytes");
    }

    /// A value of a field, as it is written.
    fn value() -> impl Strategy<Value = String> {
        prop_oneof![
            3 => prop::sample::select(&[
                "null", "true", "false", "0", "-0", "1", "1.0", "1.0000000000000000001", "1e0", "-1", "-2.5", "0.0",
                "1e-400", "1E+400", "9007199254740993", "9007199254740992", "18446744073709551615",
                "\"\"", "\"a\"", "\"b\"", "\"q\\\"\\\\\"", "\"\\u0001\\n\"", "\"\\ud800\"",
                "\"é\\u0061\"", "\"ada@example.com\"", "\"2026-01-02\"", "\"12\"", "[]", "{}",
                "[ ]", "[1]", "{\"x\":null}",
            ][..])
            .prop_map(str::to_owned),
            1 => (-300_i32..300).prop_map(|n| n.to_string()),
            1 => Just("\"ada@example.com\"".to_owned()),
        ]
    }

    fn name() -> impl Strategy<Value = &'static str> {
        prop::sample::select(
            &[
                "a", "b", "id", "a_id", "a b", "and", "x-y", "", "q\\\"", "\\u0061", "$line",
            ][..],
        )
    }

    /// A record: an object, a value on its own, or nothing that can be read.
    fn record() -> impl Strategy<Value = String> {
        let object = vec((name(), value()), 0..5).prop_map(|members| {
            let members: Vec<String> = members
                .into_iter()
                .map(|(name, value)| format!("\"{name}\":{value}"))
                .collect();
            format!("{{{}}}", members.join(","))
        });
        let nested = vec((name(), value()), 0..3).prop_map(|members| {
            let members: Vec<String> = members
                .into_iter()
                .map(|(name, value)| format!("\"{name}\":{value}"))
                .collect();
            format!("{{\"n\":{{{}}}}}", members.join(","))
        });
        prop_oneof![
            8 => object,
            3 => nested,
            1 => value(),
            1 => Just("{\"a\":".to_owned()),
        ]
    }

    /// Checks every suggestion against the records, given as their texts.
    fn check(profile: &Profile, records: &[&str]) -> Result<(), TestCaseError> {
        prop_assert!(profile.whole);
        prop_assert_eq!(profile.sampled, records.len() as u64);
        for suggestion in &profile.suggestions {
            let condition = cond::compile(&suggestion.text).expect("it compiles");
            let matches = records
                .iter()
                .enumerate()
                .filter(|(at, record)| {
                    let subject = Subject {
                        content: Content::Text(record.as_bytes()),
                        number: Some(*at as u64 + 1),
                        key: None,
                    };
                    condition.test(&subject).is_true()
                })
                .count();
            prop_assert!(matches > 0, "{} matches nothing", suggestion.text);
            #[expect(clippy::cast_precision_loss, reason = "few records")]
            let share = matches as f64 / records.len() as f64;
            prop_assert_eq!(suggestion.share, share, "{}", &suggestion.text);
        }
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        #[test]
        fn the_share_is_what_the_condition_finds(
            records in vec(record(), 1..150),
            shape in 0..3,
        ) {
            let records: Vec<&str> = records.iter().map(String::as_str).collect();
            let lines = || check(&of_lines(&(records.join("\n") + "\n")), &records);
            if shape == 0 {
                lines()?;
            } else {
                // A document has no broken records.
                let records: Vec<&str> = records
                    .iter()
                    .copied()
                    .filter(|record| *record != "{\"a\":")
                    .collect();
                if shape == 1 {
                    check(&of_document(&format!("[{}]", records.join(","))), &records)?;
                } else {
                    // The records of an object are the values of its members.
                    let members: Vec<String> = records
                        .iter()
                        .enumerate()
                        .map(|(at, record)| format!("\"k{at}\":{record}"))
                        .collect();
                    check(&of_document(&format!("{{{}}}", members.join(","))), &records)?;
                }
            }
        }

        #[test]
        fn a_format_is_measured_as_the_condition_tests_it(
            records in vec(prop_oneof![
                40 => Just("{\"a\":\"ada@example.com\"}".to_owned()),
                1 => Just("{\"a\":\"x\"}".to_owned()),
                1 => Just("{\"a\":null}".to_owned()),
                1 => Just("{}".to_owned()),
                1 => Just("7".to_owned()),
                1 => Just("{\"a\":".to_owned()),
            ], 1..150),
        ) {
            let records: Vec<&str> = records.iter().map(String::as_str).collect();
            check(&of_lines(&(records.join("\n") + "\n")), &records)?;
        }

        #[test]
        fn many_numbers_are_measured_as_the_conditions_measure_them(
            records in vec(prop_oneof![
                (-100_i32..100).prop_map(|n| format!("{{\"a\":{n}}}")),
                value().prop_map(|value| format!("{{\"a\":{value}}}")),
            ], 60..200),
        ) {
            let records: Vec<&str> = records.iter().map(String::as_str).collect();
            check(&of_lines(&(records.join("\n") + "\n")), &records)?;
        }
    }
}
