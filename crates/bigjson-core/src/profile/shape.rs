//! A JSON Schema made from the sample (Schema reference, section 12). What it is made from
//! is decided while the sample is at hand (see `fields`), and the text is written when it
//! is asked for, as long as there is room for.

use std::fmt::Write as _;
use std::ops::Range;

use super::SeenType;
use crate::cond::quoted;
use crate::formats::Format;

/// What the sampled records look like, as far as a schema can say it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    /// The record itself and then its fields, level by level, each level in the order in
    /// which it is written. So a field comes after the one around it. Empty when no record
    /// was read.
    pub(super) nodes: Vec<Node>,
    /// The field list left fields out, so the schema says nothing about them.
    pub(super) is_partly: bool,
}

/// What a schema says of a field, of the items of a list or of the record.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Node {
    /// `None` for the record and for items.
    pub name: Option<Box<str>>,
    /// As they are written: one, or all that were seen.
    pub types: Vec<SeenType>,
    /// The texts of an `enum`. Empty when there is none.
    pub texts: Vec<String>,
    pub format: Option<Format>,
    /// It is in every object that is directly around it.
    pub is_always: bool,
    /// The places of the fields of its objects in [`Shape::nodes`].
    pub properties: Range<usize>,
    /// The place of the items of its lists.
    pub items: Option<usize>,
}

/// What every schema starts with.
const HEAD: &str = "{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\"";

/// A schema that was made from a sample.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inferred {
    /// Indented by two blanks, as `JSON.stringify` writes it.
    pub text: String,
    /// Fields were left out, so that the text is not too long.
    pub is_partly: bool,
}

impl Shape {
    /// The schema, at most `most` bytes long. What has no room is left out, the deepest
    /// fields first: the schema then says nothing about them.
    #[must_use]
    pub fn to_schema(&self, most: usize) -> Inferred {
        let all = self.nodes.len();
        let mut found = self.text(all, most).map(|text| (all, text));
        if found.is_none() {
            // The longest run of nodes that has room: each one more only makes the text
            // longer, so it is found by halving.
            let (mut low, mut high) = (0, all);
            while low < high {
                let end = low + (high - low) / 2;
                match self.text(end, most) {
                    Some(text) => {
                        found = Some((end, text));
                        low = end + 1;
                    }
                    None => high = end,
                }
            }
        }
        let (end, text) = found.unwrap_or_default();
        Inferred {
            // Not even `$schema` has room: no JSON is that short.
            is_partly: self.is_partly || end < all || text.is_empty(),
            text,
        }
    }

    /// The schema of the nodes before `end`. `None` when it is longer than `most`: then it is
    /// given up as soon as that is seen.
    fn text(&self, end: usize, most: usize) -> Option<String> {
        let mut text = String::from(HEAD);
        if end > 0 {
            self.write(0, (end, most), 1, false, &mut text);
        }
        text.push_str("\n}");
        (text.len() <= most).then_some(text)
    }

    /// Writes the keywords of the node `at` on lines of their own, each at `depth`, and of
    /// the nodes only those before `end`. `is_first`: nothing stands in the object yet.
    /// Nothing more is written when the text is longer than `most`.
    fn write(
        &self,
        at: usize,
        (end, most): (usize, usize),
        depth: usize,
        is_first: bool,
        out: &mut String,
    ) {
        if out.len() > most {
            return;
        }
        let node = &self.nodes[at];
        let keyword = |out: &mut String, name: &str| {
            if !is_first || !out.ends_with('{') {
                out.push(',');
            }
            line(out, depth);
            let _ = write!(out, "\"{name}\": ");
        };
        keyword(out, "type");
        if let [only] = node.types[..] {
            out.push_str(&quoted(type_name(only)));
        } else {
            let names = node.types.iter().map(|&seen| quoted(type_name(seen)));
            list(out, depth, names);
        }
        if !node.texts.is_empty() {
            keyword(out, "enum");
            let null = node.types.contains(&SeenType::Null);
            let texts = node.texts.iter().map(|text| quoted(text));
            list(out, depth, texts.chain(null.then(|| "null".to_owned())));
        }
        if let Some(format) = node.format {
            keyword(out, "format");
            out.push_str(&quoted(format.name()));
        }
        let properties = node.properties.start..node.properties.end.min(end);
        if !properties.is_empty() {
            keyword(out, "properties");
            out.push('{');
            for child in properties.clone() {
                if out.len() > most {
                    return;
                }
                if child > properties.start {
                    out.push(',');
                }
                line(out, depth + 1);
                out.push_str(&quoted(self.name(child)));
                out.push_str(": {");
                self.write(child, (end, most), depth + 2, true, out);
                line(out, depth + 1);
                out.push('}');
            }
            line(out, depth);
            out.push('}');
            let mut required = properties
                .filter(|&child| self.nodes[child].is_always)
                .map(|child| quoted(self.name(child)))
                .peekable();
            if required.peek().is_some() {
                keyword(out, "required");
                list(out, depth, required);
            }
        }
        if let Some(items) = node.items.filter(|&items| items < end) {
            keyword(out, "items");
            out.push('{');
            self.write(items, (end, most), depth + 1, true, out);
            line(out, depth);
            out.push('}');
        }
    }

    fn name(&self, at: usize) -> &str {
        self.nodes[at].name.as_deref().unwrap_or_default()
    }
}

fn line(out: &mut String, depth: usize) {
    out.push('\n');
    out.extend(std::iter::repeat_n("  ", depth));
}

/// A list with at least one entry, each already written.
fn list(out: &mut String, depth: usize, entries: impl Iterator<Item = String>) {
    out.push('[');
    for (at, entry) in entries.enumerate() {
        if at > 0 {
            out.push(',');
        }
        line(out, depth + 1);
        out.push_str(&entry);
    }
    line(out, depth);
    out.push(']');
}

fn type_name(seen: SeenType) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A text that is too long is given up where that is seen, not written to its end: the
    /// texts of thousands of fields take tens of megabytes.
    #[test]
    fn a_text_without_room_is_not_written_to_its_end() {
        let field = Node {
            name: Some("a field".into()),
            types: vec![SeenType::String],
            texts: vec!["x".repeat(200); 12],
            format: None,
            is_always: true,
            properties: 0..0,
            items: None,
        };
        let record = Node {
            name: None,
            types: vec![SeenType::Object],
            texts: Vec::new(),
            format: None,
            is_always: false,
            properties: 1..1_001,
            items: None,
        };
        let mut nodes = vec![record];
        nodes.resize(1_001, field);
        let shape = Shape {
            nodes,
            is_partly: false,
        };
        let mut text = String::new();
        shape.write(0, (1_001, 10_000), 1, true, &mut text);
        assert!(text.len() < 14_000, "{}", text.len());
    }
}
