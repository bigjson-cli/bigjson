//! Reads the texts of `texts/`, for the tests of the texts.

#![allow(dead_code, reason = "each test uses a part of it")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const KINDS: [&str; 15] = [
    "action",
    "title",
    "label",
    "hint",
    "placeholder",
    "status",
    "empty",
    "notification",
    "question",
    "warning",
    "error",
    "reason",
    "part",
    "help",
    "reader",
];

/// One message, or both forms of it.
#[derive(Clone, Debug)]
pub struct Message {
    /// The file without its ending.
    pub area: String,
    /// The table in the file.
    pub name: String,
    pub kind: String,
    /// The code of the protocol that it belongs to.
    pub code: Option<String>,
    /// One text, or `one` and `other`.
    pub forms: Vec<Vec<Part>>,
    /// The forms as they stand in the file.
    pub written: Vec<String>,
}

impl Message {
    pub fn id(&self) -> String {
        format!("{}.{}", self.area, self.name)
    }

    /// Name and type of each place, in the order of the last form. A name has one type:
    /// `message` has looked.
    pub fn places(&self) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = Vec::new();
        for part in self.forms.iter().rev().flatten() {
            if let Part::Place(name, of) = part
                && !found.iter().any(|(known, _)| known == name)
            {
                found.push((name.clone(), of.clone()));
            }
        }
        found
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Words(String),
    /// Its name and its type.
    Place(String, String),
}

pub struct Unit {
    pub one: String,
    pub other: String,
}

pub struct Catalogue {
    pub units: BTreeMap<String, Unit>,
    /// Sorted by area and name.
    pub messages: Vec<Message>,
}

pub fn root() -> PathBuf {
    repository().join("crates/bigjson-text")
}

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// `{name:type}` is a place, `{name}` one for data, `{{` and `}}` are braces.
pub fn parts(text: &str) -> Result<Vec<Part>, String> {
    let mut parts = Vec::new();
    let mut words = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        words.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("{{") {
            words.push('{');
            rest = after;
        } else if let Some(after) = rest.strip_prefix("}}") {
            words.push('}');
            rest = after;
        } else if let Some((place, after)) = rest
            .strip_prefix('{')
            .and_then(|inside| inside.split_once('}'))
        {
            let (name, of) = place.split_once(':').unwrap_or((place, "data"));
            if !is_name(name) || !is_plain(of) {
                return Err(format!("{{{place}}} is no place. Write {{{{ for a brace"));
            }
            if !words.is_empty() {
                parts.push(Part::Words(std::mem::take(&mut words)));
            }
            parts.push(Part::Place(name.to_owned(), of.to_owned()));
            rest = after;
        } else {
            return Err("a brace stands alone. Write it twice".to_owned());
        }
    }
    words.push_str(rest);
    if !words.is_empty() {
        parts.push(Part::Words(words));
    }
    Ok(parts)
}

/// Words that Rust keeps.
const RUST_KEEPS: [&str; 51] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if", "impl",
    "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Words that TypeScript keeps.
const TYPESCRIPT_KEEPS: [&str; 49] = [
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

/// Names that the written files use themselves.
const FILES_USE: [&str; 13] = [
    "data",
    "display",
    "format",
    "format_bytes",
    "format_count",
    "format_percent",
    "format_seconds",
    "is_one",
    "made",
    "plural",
    "said",
    "text",
    "told",
];

/// Small letters, digits and `_`.
pub fn is_plain(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

/// A name for a message or a place: none that a language keeps or a written file uses.
pub fn is_name(name: &str) -> bool {
    let is_kept = [&RUST_KEEPS[..], &TYPESCRIPT_KEEPS, &FILES_USE]
        .iter()
        .any(|words| words.contains(&name));
    is_plain(name) && !is_kept
}

fn text_of(table: &toml::Table, name: &str) -> Option<String> {
    Some(table.get(name)?.as_str()?.to_owned())
}

/// Reads one message. The error names it and says what to write.
fn message(area: &str, name: &str, table: &toml::Table) -> Result<Message, String> {
    let at = format!("{area}.{name}");
    let refuse = |problem: &str| Err(format!("{at}: {problem}"));
    if !is_name(name) {
        return refuse("this name cannot be used");
    }
    for key in table.keys() {
        let known = ["kind", "code", "where", "text", "one", "other"];
        if !known.contains(&key.as_str()) {
            return refuse(&format!("`{key}` is not known"));
        }
    }
    let get = |name| text_of(table, name);
    let Some(kind) = get("kind") else {
        return refuse("`kind` is missing");
    };
    if !KINDS.contains(&kind.as_str()) {
        return refuse(&format!("no kind `{kind}`"));
    }
    let written = match (get("text"), get("one"), get("other")) {
        (Some(text), None, None) => vec![text],
        (None, Some(one), Some(other)) => vec![one, other],
        _ => return refuse("give `text`, or `one` and `other`"),
    };
    let is_seen = |c: char| {
        !c.is_control()
            && !('\u{2028}'..='\u{202e}').contains(&c)
            && !('\u{2066}'..='\u{2069}').contains(&c)
    };
    if !written.iter().all(|text| text.chars().all(is_seen)) {
        return refuse("a character that nobody sees. For a name of the user: {name:apart}");
    }
    let forms = written.iter().map(|text| parts(text));
    let forms: Result<Vec<_>, _> = forms.collect();
    let forms = forms.map_err(|problem| format!("{at}: {problem}"))?;
    let mut types = BTreeMap::new();
    for part in forms.iter().flatten() {
        if let Part::Place(name, of) = part {
            let first = *types.entry(name).or_insert(of);
            if first != of {
                return refuse(&format!("`{name}` is a `{first}` and a `{of}`"));
            }
        }
    }
    Ok(Message {
        area: area.to_owned(),
        name: name.to_owned(),
        kind,
        code: get("code"),
        forms,
        written,
    })
}

/// Reads the files of a catalogue: the name of each area, and its text.
pub fn catalogue_of<'a>(
    files: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<Catalogue, String> {
    let mut units = BTreeMap::new();
    let mut messages = Vec::new();
    for (area, text) in files {
        let table: toml::Table = text.parse().map_err(|error| format!("{area}: {error}"))?;
        for (name, value) in &table {
            let missing = |what: &str| format!("{area}.{name}: {what} is missing");
            let value = value.as_table().ok_or_else(|| missing("`[ ]`"))?;
            if area == "units" {
                let one = text_of(value, "one").ok_or_else(|| missing("`one`"))?;
                let other = text_of(value, "other").ok_or_else(|| missing("`other`"))?;
                units.insert(name.clone(), Unit { one, other });
            } else {
                messages.push(message(area, name, value)?);
            }
        }
    }
    messages.sort_by_key(Message::id);
    Ok(Catalogue { units, messages })
}

/// The catalogue of the product.
pub fn catalogue() -> Catalogue {
    let folder = root().join("texts");
    let files: BTreeMap<String, String> = fs::read_dir(&folder)
        .expect("the folder of the texts")
        .map(|entry| {
            let path = entry.expect("an entry").path();
            let area = path.file_stem().expect("a name").to_string_lossy();
            (area.into_owned(), read(&path))
        })
        .collect();
    let files = files
        .iter()
        .map(|(area, text)| (area.as_str(), text.as_str()));
    catalogue_of(files).unwrap_or_else(|problem| panic!("{problem}"))
}
