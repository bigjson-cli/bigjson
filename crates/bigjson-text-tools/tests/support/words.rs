//! The checker of words: the dictionary, the forbidden words and the plain ones.

use std::collections::{BTreeMap, BTreeSet};

use regex::{Regex, RegexBuilder};

use crate::support::{Catalogue, Message, Part, read, root};

pub struct Rule {
    pub id: String,
    find: Regex,
    pub say: String,
    not_in: Vec<String>,
    not_kinds: Vec<String>,
}

pub struct Words {
    /// Each term with the words not to use for it.
    pub not: Vec<(String, String)>,
    /// Every term, one by one.
    pub terms: BTreeSet<String>,
    /// Those that only a reviewer can hold.
    pub reviewer: BTreeSet<String>,
    pub rules: Vec<Rule>,
    /// Those of the dictionary and the plain ones, in small letters.
    known: BTreeSet<String>,
    word: Regex,
    /// What is no word of bigjson: quoted, an option, a name of a language, a key.
    code: Regex,
}

fn list(table: &toml::Table, name: &str) -> Vec<String> {
    let values = table.get(name).and_then(toml::Value::as_array);
    let texts = values.into_iter().flatten().filter_map(toml::Value::as_str);
    texts.map(str::to_owned).collect()
}

/// The words of `plain.txt`, one on a line.
pub fn plain_words(plain: &str) -> impl Iterator<Item = &str> {
    plain.lines().filter(|line| !line.starts_with('#'))
}

impl Words {
    pub fn load() -> Self {
        let file = |name: &str| read(&root().join(name));
        Self::of(&file("words.toml"), &file("plain.txt"))
    }

    /// Reads the text of a dictionary and of a list of plain words.
    pub fn of(dictionary: &str, plain: &str) -> Self {
        let file: toml::Table = dictionary.parse().expect("words.toml");
        let table = |name: &str| file[name].as_table().expect("a table");
        let text = |table: &toml::Table, name: &str| -> String {
            table[name].as_str().expect("a text").to_owned()
        };
        // The parts of a word with a hyphen are words too.
        let word = Regex::new(r"[A-Za-z]+(?:['’][A-Za-z]+)*").expect("a pattern");
        let mut known: BTreeSet<String> = plain_words(plain).map(str::to_owned).collect();
        for terms in table("terms").keys() {
            let words = word.find_iter(terms);
            known.extend(words.map(|found| found.as_str().to_lowercase()));
        }
        let not = table("terms").iter().flat_map(|(term, of)| {
            let words = of["not"].as_str().expect("a text").split(',');
            let words = words.map(|one| one.split('(').next().unwrap_or_default().trim());
            let words = words.filter(|one| !one.is_empty());
            words.map(move |one| (term.clone(), one.to_owned()))
        });
        let terms = table("terms").keys().flat_map(|terms| terms.split(", "));
        let terms = terms.map(|term| term.split(" (").next().unwrap_or_default().to_owned());
        let rules = file["rule"].as_array().expect("a list").iter();
        let rules = rules.map(|rule| {
            let rule = rule.as_table().expect("a table");
            Rule {
                id: text(rule, "id"),
                find: RegexBuilder::new(&text(rule, "find"))
                    .case_insensitive(true)
                    .build()
                    .expect("a pattern"),
                say: text(rule, "say"),
                not_in: list(rule, "not_in"),
                not_kinds: list(rule, "not_kinds"),
            }
        });
        // `\B`: the hyphen of "non-member" begins no option.
        let code =
            r#"#/\S*|"[^"]*"|`[^`]*`|\B--?[a-z][\w-]*|\$\w*|\S*[\w)][./=_(\[]\w\S*|\S*\d\S*"#;
        Self {
            not: not.collect(),
            terms: terms.collect(),
            reviewer: table("reviewer").keys().cloned().collect(),
            rules: rules.collect(),
            known,
            word,
            code: Regex::new(code).expect("a pattern"),
        }
    }

    /// The forbidden words of a text, each with what to say in its place and the rule.
    pub fn forbidden(&self, area: &str, kind: &str, text: &str) -> Vec<String> {
        let text = &self.code.replace_all(text, " ¤ ");
        let allowed = |rule: &&Rule| {
            !rule.not_in.iter().any(|one| one == area)
                && !rule.not_kinds.iter().any(|one| one == kind)
        };
        let rules = self.rules.iter().filter(allowed);
        let found = rules.flat_map(|rule| {
            rule.find.find_iter(text).map(|found| {
                let found = found.as_str().trim();
                format!("`{found}`: say {} ({})", rule.say, rule.id)
            })
        });
        found.collect()
    }

    /// The words that are neither in the dictionary nor plain.
    pub fn unknown(&self, text: &str) -> Vec<String> {
        let text = self.code.replace_all(text, " ");
        let words = self
            .word
            .find_iter(&text)
            .map(|found| found.as_str().to_lowercase());
        words.filter(|word| !self.known.contains(word)).collect()
    }

    /// What is wrong with one form of a text: its words.
    fn wrong_words(&self, area: &str, kind: &str, text: &str) -> Vec<String> {
        let mut wrong = self.forbidden(area, kind, text);
        let unknown = self.unknown(text).into_iter();
        // A rule has said already what to use.
        let unknown = unknown.filter(|word| self.forbidden(area, kind, word).is_empty());
        wrong.extend(unknown.map(|word| {
            let term = self.not.iter().find(|(_, one)| *one == word);
            let say = term.map_or(
                "take a word of the dictionary or a plain one".to_owned(),
                |(term, _)| format!("say {term}"),
            );
            format!("`{word}` is not known: {say}")
        }));
        wrong
    }

    /// What is wrong in a catalogue: the id of each text that breaks a rule, with its
    /// faults. The words of a unit are read too, because a message shows only its place.
    pub fn wrong(&self, catalogue: &Catalogue) -> BTreeMap<String, Vec<String>> {
        let mut found = BTreeMap::new();
        for (name, unit) in &catalogue.units {
            let words = [&unit.one, &unit.other].into_iter();
            let wrong: Vec<String> = words
                .flat_map(|words| self.wrong_words("units", "part", words))
                .collect();
            found.insert(format!("units.{name}"), wrong);
        }
        for message in &catalogue.messages {
            let mut wrong = Vec::new();
            for form in bare(message) {
                wrong.extend(self.wrong_words(&message.area, &message.kind, &form));
                let outside = style(&message.kind, &form).into_iter();
                wrong.extend(outside.map(|what| format!("{what}: “{form}”")));
            }
            found.insert(message.id(), wrong);
        }
        found.retain(|_, wrong| !wrong.is_empty());
        found
    }
}

/// The words of each form of a message, with a sign in place of its places.
pub fn bare(message: &Message) -> Vec<String> {
    let words = |part: &Part| match part {
        Part::Words(words) => words.clone(),
        Part::Place(..) => "…".to_owned(),
    };
    message
        .forms
        .iter()
        .map(|form| form.iter().map(words).collect())
        .collect()
}

/// What the style guide says about the outside of a text.
pub fn style(kind: &str, form: &str) -> Vec<&'static str> {
    let mut wrong = Vec::new();
    let text = form.trim();
    let is_one_of = |kinds: &[&str]| kinds.contains(&kind);
    // A sentence can begin with a place, a quoted word or an option.
    let border = Regex::new(r#"[.?] (?:[A-Z…"]|--|bigjson)"#).expect("a pattern");
    let is_one_sentence = !border.is_match(text);
    // `JSON` is a name; `The` and `A` are the beginning of a sentence.
    let capital = Regex::new(r"^[A-Z](?:[a-z]|\s|$)").expect("a pattern");
    if is_one_of(&["reason", "part"]) {
        if capital.is_match(text) || text.ends_with('.') {
            wrong.push("a reason or a part begins small and has no full stop");
        }
    } else if kind != "help" && text.starts_with(char::is_lowercase) && !text.starts_with("bigjson")
    {
        wrong.push("begin with a capital letter");
    }
    if kind == "question" && !text.ends_with('?') {
        wrong.push("a question ends with ?");
    }
    if is_one_of(&["action", "title", "label", "placeholder"]) && text.ends_with('.') {
        wrong.push("no full stop here");
    }
    if is_one_of(&[
        "error",
        "warning",
        "notification",
        "hint",
        "empty",
        "status",
    ]) {
        if is_one_sentence && text.ends_with('.') {
            wrong.push("one sentence alone has no full stop");
        }
        if !is_one_sentence && !text.ends_with(['.', '?', '…']) {
            wrong.push("the last of several sentences has a full stop");
        }
    }
    wrong
}
