//! The formats that `format` asks about (Schema reference, section 5). Five are those of the
//! filter language, and their rules stand in [`formats`](crate::formats).

use std::sync::LazyLock;

use regex::Regex;

use crate::cond::Pattern;
use crate::formats::Format;
use crate::limits::SCHEMA_PATTERN_MAX_BYTES;

/// A format that is checked. Every other name asks nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextFormat {
    /// `email`, `uuid`, `date-time`, `date` and `ipv4`.
    Shared(Format),
    Time,
    Duration,
    Hostname,
    Ipv6,
    Uri,
    UriReference,
    Iri,
    IriReference,
    UriTemplate,
    JsonPointer,
    RelativeJsonPointer,
    /// What `pattern` takes. Each text is compiled, which is work.
    Regex,
}

/// The longest name of a host, in characters, which are all ASCII.
const HOSTNAME_MAX: usize = 253;

impl TextFormat {
    /// All of them.
    pub(crate) const ALL: [Self; 17] = [
        Self::Shared(Format::Email),
        Self::Shared(Format::Uuid),
        Self::Shared(Format::DateTime),
        Self::Shared(Format::Date),
        Self::Shared(Format::Ipv4),
        Self::Time,
        Self::Duration,
        Self::Hostname,
        Self::Ipv6,
        Self::Uri,
        Self::UriReference,
        Self::Iri,
        Self::IriReference,
        Self::UriTemplate,
        Self::JsonPointer,
        Self::RelativeJsonPointer,
        Self::Regex,
    ];

    /// The name in a schema.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Shared(format) => format.name(),
            Self::Time => "time",
            Self::Duration => "duration",
            Self::Hostname => "hostname",
            Self::Ipv6 => "ipv6",
            Self::Uri => "uri",
            Self::UriReference => "uri-reference",
            Self::Iri => "iri",
            Self::IriReference => "iri-reference",
            Self::UriTemplate => "uri-template",
            Self::JsonPointer => "json-pointer",
            Self::RelativeJsonPointer => "relative-json-pointer",
            Self::Regex => "regex",
        }
    }

    /// The format with this name, when it is checked.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.name() == name)
    }

    /// Whether the whole of `text` has this format.
    pub(crate) fn matches(self, text: &str) -> bool {
        match self {
            Self::Shared(format) => format.matches(text),
            Self::Time => TIME.is_match(text),
            Self::Duration => DURATION.is_match(text),
            Self::Hostname => text.len() <= HOSTNAME_MAX && HOSTNAME.is_match(text),
            Self::Ipv6 => is_ipv6(text),
            Self::Uri => fits(&URI, text),
            Self::UriReference => fits(&URI, text) || fits(&URI_RELATIVE, text),
            Self::Iri => fits(&IRI, text),
            Self::IriReference => fits(&IRI, text) || fits(&IRI_RELATIVE, text),
            Self::UriTemplate => URI_TEMPLATE.is_match(text),
            Self::JsonPointer => JSON_POINTER.is_match(text),
            Self::RelativeJsonPointer => RELATIVE_JSON_POINTER.is_match(text),
            Self::Regex => {
                text.len() as u64 <= SCHEMA_PATTERN_MAX_BYTES && Pattern::new(text, "").is_ok()
            }
        }
    }
}

/// An `ipv6` address, by the steps of the reference.
fn is_ipv6(text: &str) -> bool {
    // An `ipv4` at the end stands for two groups.
    let (text, last) = match text.rfind(':') {
        Some(at) if Format::Ipv4.matches(&text[at + 1..]) => (&text[..=at], "0:0"),
        _ => (text, ""),
    };
    let is_group = |group: &str| {
        (1..=4).contains(&group.len()) && group.bytes().all(|byte| byte.is_ascii_hexdigit())
    };
    // How many groups there are; `None` when one of them is none.
    let groups = |text: &str| match text {
        "" => Some(0),
        _ => text
            .split(':')
            .all(is_group)
            .then(|| text.split(':').count()),
    };
    let whole = [text, last].concat();
    match whole.split_once("::") {
        None => groups(&whole) == Some(8),
        Some((before, behind)) => groups(before)
            .zip(groups(behind))
            .is_some_and(|(before, behind)| before + behind <= 7),
    }
}

/// Whether an address fits the grammar, and what stands in brackets is an address of a host.
fn fits(grammar: &Regex, text: &str) -> bool {
    // To ask what a group has found takes 20 times as long. Only a host has a bracket.
    grammar.is_match(text)
        && text.split_once('[').is_none_or(|(_, rest)| {
            let host = rest.split(']').next().unwrap_or_default();
            is_ipv6(host) || LATER_HOST.is_match(host)
        })
}

/// An expression that is made once.
macro_rules! expression {
    ($name:ident, $text:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(&$text).expect("the expression is valid"));
    };
}

expression!(
    TIME,
    r"^([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\.[0-9]+)?([Zz]|[+-]([01][0-9]|2[0-3]):[0-5][0-9])$"
);
expression!(
    DURATION,
    r"^P([0-9]+W|([0-9]+Y([0-9]+M([0-9]+D)?)?|[0-9]+M([0-9]+D)?|[0-9]+D)(<clock>)?|<clock>)$"
        .replace(
            "<clock>",
            "T([0-9]+H([0-9]+M([0-9]+S)?)?|[0-9]+M([0-9]+S)?|[0-9]+S)"
        )
);
expression!(
    HOSTNAME,
    r"^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?)*$"
);
expression!(JSON_POINTER, r"^(?:/(?:[^~/]|~[01])*)*$");
expression!(
    RELATIVE_JSON_POINTER,
    r"^(?:0|[1-9][0-9]*)(?:#|(?:/(?:[^~/]|~[01])*)*)$"
);
expression!(
    LATER_HOST,
    r"^[Vv][0-9A-Fa-f]+\.[A-Za-z0-9._~!$&'()*+,;=:-]+$"
);
// not a text: a regular expression
expression!(
    URI_TEMPLATE,
    r##"^(?:[^\x00-\x20\x7F-\x9F"%<>\\^`{|}]|<pct>|\{[+#./;?&=,!@|]?<var>(?:,<var>)*\})*$"##
        .replace("<var>", r"<name>(?::[1-9][0-9]{0,3}|\*)?")
        .replace(
            "<name>",
            r"(?:[A-Za-z0-9_]|<pct>)(?:\.?(?:[A-Za-z0-9_]|<pct>))*"
        )
        .replace("<pct>", PERCENT)
);

const PERCENT: &str = "%[0-9A-Fa-f]{2}";

/// The parts of the grammar of RFC 3986, as the reference has them.
// not a text: a regular expression
const URI_PARTS: [(&str, &str); 8] = [
    (
        "<below>",
        r"//(?:<user>*@)?(?:\[([^\]]*)\]|<host>*)(?::[0-9]*)?(?:/<char>*)*",
    ),
    ("<rooted>", r"/(?:<char>+(?:/<char>*)*)?"),
    ("<user>", r"(?:[A-Za-z0-9._~!$&'()*+,;=:<wide>-]|<pct>)"),
    ("<host>", r"(?:[A-Za-z0-9._~!$&'()*+,;=<wide>-]|<pct>)"),
    ("<char>", r"(?:[A-Za-z0-9._~!$&'()*+,;=:@<wide>-]|<pct>)"),
    ("<first>", r"(?:[A-Za-z0-9._~!$&'()*+,;=@<wide>-]|<pct>)"),
    (
        "<query>",
        r"(?:[A-Za-z0-9._~!$&'()*+,;=:@/?<wide><private>-]|<pct>)*",
    ),
    (
        "<fragment>",
        r"(?:[A-Za-z0-9._~!$&'()*+,;=:@/?<wide>-]|<pct>)*",
    ),
];
// not a text: a regular expression
const URI_WHOLE: &str =
    r"^[A-Za-z][A-Za-z0-9+.-]*:(?:<below>|<rooted>|<char>+(?:/<char>*)*)?<end>$";
const URI_WITHOUT_SCHEME: &str = r"^(?:<below>|<rooted>|<first>+(?:/<char>*)*)?<end>$";

/// The characters that an `iri` has beside those of a `uri`.
fn wide() -> String {
    let mut wide =
        r"\x{A0}-\x{D7FF}\x{F900}-\x{FDCF}\x{FDF0}-\x{FFEF}\x{10000}-\x{1FFFD}".to_owned();
    for plane in 2..=13 {
        wide.push_str(&format!(r"\x{{{plane:X}0000}}-\x{{{plane:X}FFFD}}"));
    }
    wide + r"\x{E1000}-\x{EFFFD}"
}
const PRIVATE: &str = r"\x{E000}-\x{F8FF}\x{F0000}-\x{FFFFD}\x{100000}-\x{10FFFD}";

/// Puts the parts into a line of the grammar.
fn grammar(line: &str, wide: &str, private: &str) -> String {
    let line = line.replace("<end>", r"(?:\?<query>)?(?:#<fragment>)?");
    let parts = URI_PARTS.iter();
    let line = parts.fold(line, |line, (name, part)| line.replace(name, part));
    line.replace("<pct>", PERCENT)
        .replace("<wide>", wide)
        .replace("<private>", private)
}

expression!(URI, grammar(URI_WHOLE, "", ""));
expression!(URI_RELATIVE, grammar(URI_WITHOUT_SCHEME, "", ""));
expression!(IRI, grammar(URI_WHOLE, &wide(), PRIVATE));
expression!(IRI_RELATIVE, grammar(URI_WITHOUT_SCHEME, &wide(), PRIVATE));

#[cfg(test)]
mod tests {
    use std::collections::{HashMap, HashSet};
    use std::path::Path;

    use proptest::prelude::*;
    use proptest::test_runner::{Config, TestRunner};
    use serde_json::Value;

    use super::*;

    /// The texts of the cases of each format, and whether they have it.
    fn cases() -> Vec<(TextFormat, String, bool)> {
        let cases: Vec<Value> = serde_json::from_str(include_str!("../../tests/schema/cases.json"))
            .expect("the cases are JSON");
        let texts = cases.iter().filter_map(|case| {
            let name = case["group"].as_str()?.strip_prefix("format ")?;
            let format = TextFormat::named(name).expect("a format");
            let text: Value = serde_json::from_str(case["record"].as_str()?).ok()?;
            let schema: Value = serde_json::from_str(case["schema"].as_str()?).ok()?;
            let is_alone = schema == serde_json::json!({ "format": name });
            let is_asked = is_alone && text.is_string();
            is_asked.then(|| {
                (
                    format,
                    text.as_str().unwrap().to_owned(),
                    case["says"] == "fits",
                )
            })
        });
        texts.collect()
    }

    #[test]
    fn the_formats_have_their_rules() {
        let cases = cases();
        for format in TextFormat::ALL {
            let count = cases.iter().filter(|case| case.0 == format).count();
            assert!(count >= 10, "{}: {count} texts", format.name());
        }
        let wrong: Vec<_> = cases
            .iter()
            .filter(|(format, text, fits)| format.matches(text) != *fits)
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_host_and_an_expression_have_a_most_of_letters() {
        let label = "a".repeat(63);
        let host = [&label[..], &label, &label, &label[..61]].join(".");
        assert_eq!(host.len(), HOSTNAME_MAX);
        assert!(TextFormat::Hostname.matches(&host));
        assert!(!TextFormat::Hostname.matches(&format!("{host}a")));
        // A list of plain words can be longer in a filter.
        let longest = "a".repeat(usize::try_from(SCHEMA_PATTERN_MAX_BYTES).unwrap());
        assert!(TextFormat::Regex.matches(&longest));
        assert!(!TextFormat::Regex.matches(&format!("{longest}a")));
    }

    #[test]
    fn other_names_are_no_formats() {
        for name in [
            "idn-email",
            "idn-hostname",
            "url",
            "int",
            "numeric",
            "json",
            "EMAIL",
            "",
        ] {
            assert_eq!(TextFormat::named(name), None, "{name}");
        }
        let names: HashSet<_> = TextFormat::ALL.iter().map(|format| format.name()).collect();
        assert_eq!(names.len(), 17);
    }

    /// The expressions as the reference writes them, by the word behind the fence.
    fn written() -> HashMap<String, String> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/superpowers/specs/2026-12-26-bigjson-schema-reference.md");
        let text = std::fs::read_to_string(file).expect("the reference is there");
        let mut found = HashMap::new();
        for block in text.split("\n```regex").skip(1) {
            let (name, rest) = block.split_once('\n').expect("a name");
            let (lines, _) = rest.split_once("\n```").expect("an end");
            if name == "-parts uri" {
                for line in lines.lines() {
                    let (part, line) = line.split_once(' ').expect("a part");
                    found.insert(part.to_owned(), line.trim().to_owned());
                }
            } else {
                found.insert(name.trim().to_owned(), lines.to_owned());
            }
        }
        found
    }

    /// What the reference says by its expressions alone.
    fn by_reference() -> Vec<(TextFormat, Vec<Regex>)> {
        let written = written();
        let put = |line: &str, wide: &str, private: &str| {
            let mut line = written[line].replace("<clock>", &written["clock"]);
            line = line.replace("<var>", &written["var"]);
            line = line.replace("<name>", &written["name"]);
            for _ in 0..3 {
                for (name, part) in written.iter().filter(|(name, _)| name.starts_with('<')) {
                    line = line.replace(name, part);
                }
            }
            let line = line.replace("<wide>", wide).replace("<private>", private);
            Regex::new(&line).expect("an expression")
        };
        let plain = |name| put(name, "", "");
        let wide = wide();
        vec![
            (TextFormat::Time, vec![plain("time")]),
            (TextFormat::Duration, vec![plain("duration")]),
            (TextFormat::Hostname, vec![plain("hostname")]),
            (TextFormat::Uri, vec![plain("uri")]),
            (
                TextFormat::UriReference,
                vec![plain("uri"), plain("relative")],
            ),
            (TextFormat::Iri, vec![put("uri", &wide, PRIVATE)]),
            (
                TextFormat::IriReference,
                vec![put("uri", &wide, PRIVATE), put("relative", &wide, PRIVATE)],
            ),
            (TextFormat::UriTemplate, vec![plain("uri-template")]),
            (TextFormat::JsonPointer, vec![plain("json-pointer")]),
            (
                TextFormat::RelativeJsonPointer,
                vec![plain("relative-json-pointer")],
            ),
        ]
    }

    fn runner(cases: u32) -> TestRunner {
        TestRunner::new(Config {
            cases,
            failure_persistence: None,
            ..Config::default()
        })
    }

    /// Texts of the cases with a few letters changed, so that they nearly have a format.
    #[test]
    fn changed_texts_fit_as_the_reference_writes_it() {
        let cases = cases();
        for (format, rules) in by_reference() {
            let rules_of_hosts = ["uri", "iri"].iter().any(|name| {
                let rest = format.name().strip_prefix(name);
                rest.is_some_and(|rest| ["", "-reference"].contains(&rest))
            });
            let own = cases.iter().filter(|case| case.0 == format);
            let texts: Vec<String> = own.map(|case| case.1.clone()).collect();
            let letter = prop::sample::select(
                "aZ09 .:/?#[]@!$&'()*+,;=-_~%{}<>\"\\^`|TPWYMDHSzv\né\u{E000}\u{A0}\u{FFFE}漢"
                    .chars()
                    .collect::<Vec<_>>(),
            );
            let change = (
                any::<prop::sample::Index>(),
                prop::option::of(letter),
                any::<bool>(),
            );
            let changed = (
                prop::sample::select(texts),
                prop::collection::vec(change, 1..4),
            );
            let mut runner = runner(1_500);
            let result = runner.run(&changed, |(text, changes)| {
                let mut letters: Vec<char> = text.chars().collect();
                for (at, letter, replaces) in changes {
                    let at = at.index(letters.len() + 1);
                    if replaces && at < letters.len() {
                        letters.remove(at);
                    }
                    letters.splice(at..at, letter);
                }
                let text: String = letters.into_iter().collect();
                let mut fits = rules.iter().any(|rule| rule.is_match(&text));
                if fits
                    && rules_of_hosts
                    && let Some(start) = text.find('[')
                {
                    // What stands in brackets has a rule of its own.
                    let host = text[start + 1..].split(']').next().unwrap_or_default();
                    let later = r"^[Vv][0-9A-Fa-f]+\.[A-Za-z0-9._~!$&'()*+,;=:-]+$";
                    fits = is_ipv6(host) || Regex::new(later).unwrap().is_match(host);
                }
                fits &= format != TextFormat::Hostname || text.chars().count() <= HOSTNAME_MAX;
                prop_assert_eq!(format.matches(&text), fits, "{} {:?}", format.name(), text);
                Ok(())
            });
            if let Err(error) = result {
                panic!("{error}");
            }
        }
    }

    /// An `ipv6` against the reader of the standard library.
    #[test]
    fn addresses_are_read_as_elsewhere() {
        let piece = prop::sample::select(vec![
            "1", "ab", "FfFf", "0", "::", ":", "1.2.3.4", "g", "12345",
        ]);
        let text = prop::collection::vec(piece, 1..18).prop_map(|pieces| pieces.concat());
        let groups = prop::collection::vec("[0-9a-f]{1,4}", 6..10).prop_map(|all| all.join(":"));
        let mut runner = runner(4_000);
        let result = runner.run(&prop_oneof![text, groups], |text| {
            let elsewhere = text.parse::<std::net::Ipv6Addr>().is_ok();
            prop_assert_eq!(is_ipv6(&text), elsewhere, "{}", text);
            Ok(())
        });
        if let Err(error) = result {
            panic!("{error}");
        }
    }
}
