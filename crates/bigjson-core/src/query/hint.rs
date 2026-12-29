//! The words that the language knows, and which of them a wrong one is close to (Queries
//! reference, 8.1, 9 and 11).

use super::tree::{Call, Each, Keep, Method};
use crate::cond::{Kind, MetaField};
use crate::limits::HINT_MAX_DISTANCE;

/// Something that is called: how a message writes it, and how many arguments it takes.
#[derive(Clone, Copy, Debug)]
pub(super) struct Called<T> {
    pub(super) name: &'static str,
    pub(super) what: T,
    /// `slice(from, to)`.
    pub(super) signature: &'static str,
    pub(super) least: usize,
    pub(super) most: usize,
}

/// What a method becomes in the tree.
#[derive(Clone, Copy, Debug)]
pub(super) enum MethodKind {
    /// Its first argument is a function, which it asks about each item.
    Each(Each),
    /// In its `( )` stands a condition, which it asks about each item.
    Keep(Keep),
    /// Its first argument is a function too.
    Reduce,
    Plain(Method),
}

/// What a function becomes in the tree.
#[derive(Clone, Copy, Debug)]
pub(super) enum FunctionKind {
    Call(Call),
    /// Its second argument is a kind and no value.
    Is,
}

const fn called<T>(
    name: &'static str,
    what: T,
    signature: &'static str,
    least: usize,
    most: usize,
) -> Called<T> {
    Called {
        name,
        what,
        signature,
        least,
        most,
    }
}

/// All methods, in the order of the Queries reference, 11.2.
pub(super) const METHODS: [Called<MethodKind>; 20] = {
    use MethodKind::{Plain, Reduce};
    // What does not fit in their `( )` is a mistake of the condition: nobody counts it.
    const fn keep(keep: Keep, name: &'static str, signature: &'static str) -> Called<MethodKind> {
        called(name, MethodKind::Keep(keep), signature, 1, 1)
    }
    const fn each(each: Each, name: &'static str, signature: &'static str) -> Called<MethodKind> {
        called(name, MethodKind::Each(each), signature, 1, 1)
    }
    [
        each(Each::Map, "map", "map(f)"),
        keep(Keep::Filter, "filter", "filter(condition)"),
        each(Each::FlatMap, "flatMap", "flatMap(f)"),
        keep(Keep::Some, "some", "some(condition)"),
        keep(Keep::Every, "every", "every(condition)"),
        keep(Keep::Find, "find", "find(condition)"),
        called("reduce", Reduce, "reduce(f, start)", 1, 2),
        called("includes", Plain(Method::Includes), "includes(x)", 1, 1),
        called("at", Plain(Method::At), "at(i)", 1, 1),
        called("slice", Plain(Method::Slice), "slice(from, to)", 0, 2),
        called(
            "concat",
            Plain(Method::Concat),
            "concat(x, …)",
            0,
            usize::MAX,
        ),
        called("join", Plain(Method::Join), "join(s)", 0, 1),
        called(
            "startsWith",
            Plain(Method::StartsWith),
            "startsWith(x)",
            1,
            1,
        ),
        called("endsWith", Plain(Method::EndsWith), "endsWith(x)", 1, 1),
        called(
            "toLowerCase",
            Plain(Method::ToLowerCase),
            "toLowerCase()",
            0,
            0,
        ),
        called(
            "toUpperCase",
            Plain(Method::ToUpperCase),
            "toUpperCase()",
            0,
            0,
        ),
        called("trim", Plain(Method::Trim), "trim()", 0, 0),
        called("split", Plain(Method::Split), "split(s)", 1, 1),
        called(
            "replaceAll",
            Plain(Method::ReplaceAll),
            "replaceAll(a, b)",
            2,
            2,
        ),
        called("padStart", Plain(Method::PadStart), "padStart(n, s)", 1, 2),
    ]
};

/// All functions, in the order of the Queries reference, 11.2.
pub(super) const FUNCTIONS: [Called<FunctionKind>; 17] = {
    const fn one(call: Call, name: &'static str, signature: &'static str) -> Called<FunctionKind> {
        called(name, FunctionKind::Call(call), signature, 1, 1)
    }
    const fn more(call: Call, name: &'static str, signature: &'static str) -> Called<FunctionKind> {
        called(name, FunctionKind::Call(call), signature, 1, usize::MAX)
    }
    [
        one(Call::Number, "Number", "Number(x)"),
        one(Call::String, "String", "String(x)"),
        one(Call::ObjectKeys, "Object.keys", "Object.keys(o)"),
        one(Call::ObjectValues, "Object.values", "Object.values(o)"),
        one(Call::ObjectEntries, "Object.entries", "Object.entries(o)"),
        one(
            Call::ObjectFromEntries,
            "Object.fromEntries",
            "Object.fromEntries(l)",
        ),
        one(Call::JsonParse, "JSON.parse", "JSON.parse(s)"),
        one(Call::JsonStringify, "JSON.stringify", "JSON.stringify(x)"),
        one(Call::ArrayIsArray, "Array.isArray", "Array.isArray(x)"),
        one(Call::MathFloor, "Math.floor", "Math.floor(n)"),
        one(Call::MathCeil, "Math.ceil", "Math.ceil(n)"),
        one(Call::MathRound, "Math.round", "Math.round(n)"),
        one(Call::MathTrunc, "Math.trunc", "Math.trunc(n)"),
        one(Call::MathAbs, "Math.abs", "Math.abs(n)"),
        more(Call::MathMin, "Math.min", "Math.min(n, …)"),
        more(Call::MathMax, "Math.max", "Math.max(n, …)"),
        called("is", FunctionKind::Is, "is(x, \"kind\")", 2, 2),
    ]
};

/// The fields of the record itself, in the order in which messages list them.
pub(super) const META: [(&str, MetaField); 3] = [
    ("$line", MetaField::Line),
    ("$key", MetaField::Key),
    ("$bytes", MetaField::Bytes),
];

/// The kinds that `is` knows.
pub(super) fn kinds() -> impl Iterator<Item = &'static str> + Clone {
    Kind::ALL.into_iter().map(Kind::name)
}

/// The words before the dot in the name of a function.
pub(super) fn is_group(word: &str) -> bool {
    matches!(word, "JSON" | "Object" | "Array" | "Math")
}

/// Whether a word is one of a statement of JavaScript. They are no part of this language.
pub(super) fn is_statement(word: &str) -> bool {
    matches!(
        word,
        "const"
            | "let"
            | "var"
            | "if"
            | "else"
            | "for"
            | "while"
            | "do"
            | "return"
            | "function"
            | "class"
            | "switch"
            | "throw"
            | "try"
            | "new"
            | "delete"
            | "await"
            | "async"
            | "yield"
    )
}

/// Whether a word that is no member stands before or between values, and so never ends one.
pub(super) fn is_keyword(word: &str) -> bool {
    matches!(word, "in" | "typeof" | "instanceof") || is_statement(word)
}

/// Whether a word cannot be a name of a function because the language keeps it. The words
/// of statements cannot either: see [`is_statement`].
pub(super) fn is_kept(word: &str) -> bool {
    matches!(
        word,
        "true"
            | "false"
            | "null"
            | "undefined"
            | "in"
            | "is"
            | "Number"
            | "String"
            | "typeof"
            | "instanceof"
    ) || is_group(word)
}

/// The word of ` Did you mean "trim"?` when a known one is close, otherwise `None`
/// (Conditions reference, section 12.3).
pub(super) fn hint<'a>(
    word: &str,
    known: impl Iterator<Item = &'a str> + Clone,
) -> Option<&'a str> {
    let word: Vec<char> = word.to_lowercase().chars().collect();
    let lower = |name: &str| -> Vec<char> { name.to_lowercase().chars().collect() };
    let mut nearest = None;
    for name in known.clone() {
        if let Some(distance) = distance(&word, &lower(name))
            // The first of several with the same distance.
            && nearest.is_none_or(|(least, _)| distance < least)
        {
            nearest = Some((distance, name));
        }
    }
    let close = nearest.filter(|(distance, name)| *distance < name.chars().count());
    close.map(|(_, name)| name).or_else(|| {
        let mut known = known;
        known.find(|name| name.chars().count() > 2 && word.starts_with(&lower(name)))
    })
}

/// How many characters must be put in, taken out or replaced to turn one word into the
/// other. `None` for more than [`HINT_MAX_DISTANCE`].
///
/// Only the places near the diagonal are looked at: the others are further away than that.
/// So two words of 100,000 letters take no longer than they are.
fn distance(from: &[char], to: &[char]) -> Option<usize> {
    const FAR: usize = HINT_MAX_DISTANCE + 1;
    /// The place `at` of a row stands for the letter `line + at - HINT_MAX_DISTANCE`.
    const WIDTH: usize = 2 * HINT_MAX_DISTANCE + 1;

    if from.len().abs_diff(to.len()) > HINT_MAX_DISTANCE {
        return None;
    }
    let mut row = [FAR; WIDTH];
    for (at, place) in row.iter_mut().enumerate().skip(HINT_MAX_DISTANCE) {
        *place = at - HINT_MAX_DISTANCE;
    }
    for line in 1..=from.len() {
        let mut next = [FAR; WIDTH];
        for at in 0..WIDTH {
            let Some(column) = (line + at).checked_sub(HINT_MAX_DISTANCE) else {
                continue;
            };
            if column > to.len() {
                break;
            }
            let mut least = FAR;
            if column > 0 {
                least = row[at] + usize::from(from[line - 1] != to[column - 1]);
                if at > 0 {
                    least = least.min(next[at - 1] + 1);
                }
            }
            if at + 1 < WIDTH {
                least = least.min(row[at + 1] + 1);
            }
            next[at] = least;
        }
        row = next;
    }
    Some(row[to.len() + HINT_MAX_DISTANCE - from.len()]).filter(|&distance| distance < FAR)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_hint_is_the_nearest_word() {
        let long = "a".repeat(100_000);
        let longer = format!("{long}bb");
        for (word, known, expected) in [
            ("trimm", &["map", "trim"][..], "trim"),
            // On a tie the first one.
            ("itm", &["it", "item"], "it"),
            ("itm", &["item", "it"], "item"),
            // At most 2, and less than the known word is long.
            ("abc", &["abcde"], "abcde"),
            ("abc", &["abcdef"], ""),
            ("xy", &["ab"], ""),
            ("xyc", &["abc"], "abc"),
            // The first one of more than two letters that the word begins with.
            ("lengthen", &["le", "len", "length"], "length"),
            ("lengthening", &["le", "len", "length"], "len"),
            // Case counts, but not for the distance.
            ("NUMBER", &["Number"], "Number"),
            ("TRIMSTART", &["trim"], "trim"),
            ("a", &[], ""),
            (&longer, &[&long], &long),
        ] {
            let expected = Some(expected).filter(|name| !name.is_empty());
            assert_eq!(hint(word, known.iter().copied()), expected, "{known:?}");
        }
    }

    /// The whole table, as a book has it.
    fn plain_distance(from: &[char], to: &[char]) -> usize {
        let mut table = vec![vec![0; to.len() + 1]; from.len() + 1];
        for line in 0..=from.len() {
            for column in 0..=to.len() {
                table[line][column] = if line == 0 || column == 0 {
                    line + column
                } else {
                    let differs = usize::from(from[line - 1] != to[column - 1]);
                    let replaced = table[line - 1][column - 1] + differs;
                    let put_in = table[line][column - 1] + 1;
                    replaced.min(put_in).min(table[line - 1][column] + 1)
                };
            }
        }
        table[from.len()][to.len()]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn a_short_distance_is_that_of_the_whole_table(from in "[ab]{0,7}", to in "[ab]{0,7}") {
            let [from, to] = [from, to].map(|word| word.chars().collect::<Vec<_>>());
            let plain = plain_distance(&from, &to);
            let expected = (plain <= HINT_MAX_DISTANCE).then_some(plain);
            prop_assert_eq!(distance(&from, &to), expected);
        }
    }
}
