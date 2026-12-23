//! Kinds of files, containers and values.

/// How a file is read (design spec, section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileKind {
    /// One record on each line.
    Jsonl,
    /// One JSON value: a single document.
    Json,
}

/// What a container holds (design spec, section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContainerKind {
    /// The lines of a JSONL file, the items of an array, or the one value of a
    /// document whose root is neither an array nor an object.
    List,
    /// The members of an object. Its records have a key.
    Object,
}

/// The type of a JSON value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueKind {
    /// Text.
    String,
    /// Any number, whole or not.
    Number,
    /// `true` or `false`.
    Boolean,
    /// `null`.
    Null,
    /// A list of values.
    Array,
    /// Members with names.
    Object,
}

impl ValueKind {
    /// The name that Conditions uses after `is` and as the result of `type()`:
    /// `string`, `number`, `boolean`, `null`, `array` or `object`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Null => "null",
            Self::Array => "array",
            Self::Object => "object",
        }
    }
}
