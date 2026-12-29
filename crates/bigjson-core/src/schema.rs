//! Schema check: reads a JSON Schema and says what breaks it in a record (design spec,
//! section 9; Schema reference).
//!
//! A schema is read once into a flat list of nodes, without recursion, and all of its
//! references are resolved then. Nothing here opens a file or a connection, whatever a schema
//! says. A record is never built in memory as values: it is cut into its values once, and the
//! schema looks at those that it names.

mod check;
#[allow(dead_code, reason = "package a2 divides by it")]
mod decimal;
#[allow(dead_code, reason = "package a2 tests texts with it")]
mod formats;
mod kinds;
mod names;
#[allow(dead_code, reason = "package a2 checks with what is kept here")]
mod read;
#[allow(dead_code, reason = "package a2 cuts records with it")]
mod tape;

use bigjson_text::{Text, schema};

use crate::path::PathStep;
use crate::scan::JsonFault;

pub use kinds::{KindTable, OTHER_KINDS};

/// The kind of a record that is not one valid JSON value.
// not a text: a kind is a name in the protocol and in the state of a session
pub const BROKEN_KIND: &str = "not valid JSON";

/// Why a text is no schema that can be used. Its text is the sentence for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.text())]
pub enum SchemaError {
    /// The text is not JSON.
    NotJson {
        /// What is wrong.
        reason: JsonFault,
        /// Counted from 1.
        line: u64,
        /// Counted from 1, in UTF-16 units.
        column: u64,
    },
    /// It is JSON and no schema.
    NotASchema {
        /// The place in the schema and what is wrong there.
        reason: Text,
    },
    /// It needs something outside of itself.
    Outside {
        /// The reference, cut after 200 characters.
        reference: String,
    },
}

impl SchemaError {
    /// The sentence for the user, from the catalogue.
    #[must_use]
    pub fn text(&self) -> Text {
        match self {
            Self::NotJson {
                reason,
                line,
                column,
            } => schema::not_json(*column, *line, &reason.text()),
            Self::NotASchema { reason } => schema::not_a_schema(reason),
            Self::Outside { reference } => schema::outside(reference),
        }
    }
}

/// A schema that is ready to check records, by several threads at once.
pub struct Schema {
    #[allow(dead_code, reason = "package a2 checks with it")]
    tree: read::Tree,
}

/// See [`Schema::outline`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    /// The regular expressions in it: at least all that are compiled when it is read.
    pub patterns: Vec<String>,
    /// How many values its text has. Each takes at most
    /// [`SCHEMA_VALUE_BYTES`](crate::limits::SCHEMA_VALUE_BYTES) once it is read.
    pub values: u64,
}

/// What a schema says about a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Checked {
    /// It fits.
    Fits,
    /// It is not one valid JSON value.
    Broken,
    /// It breaks the schema.
    Breaks(Violations),
    /// It has too many values, or it takes too much work: nobody knows.
    Untested,
}

/// What breaks the schema in a record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Violations {
    /// Each kind once, in the order in which it was found.
    pub kinds: Vec<String>,
    /// There are kinds that are not in `kinds`: their name is too long, or there are
    /// too many of them.
    pub has_others: bool,
    /// The first ones.
    pub first: Vec<Violation>,
}

/// One way in which a record breaks the schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// The value at fault; for a missing member, the object around it.
    pub path: Vec<PathStep>,
    /// What is wrong, for the user.
    pub message: String,
}

impl Schema {
    /// Reads a schema of draft 2020-12. It needs no more stack than any other function: the
    /// text can be nested in any way.
    ///
    /// # Errors
    ///
    /// One thing that is wrong with it.
    pub fn read(text: &str) -> Result<Self, SchemaError> {
        read::read(text).map(|tree| Self { tree })
    }

    /// What a schema would take, found without reading it as one and without compiling a
    /// regular expression: the caller makes room first.
    ///
    /// Neither this nor [`read`](Self::read) asks how long the text is. Who takes it from outside
    /// asks for [`SCHEMA_MAX_BYTES`](crate::limits::SCHEMA_MAX_BYTES) first: the server, before
    /// it hands the text on.
    ///
    /// # Errors
    ///
    /// [`SchemaError::NotJson`], and [`SchemaError::NotASchema`] when it is above a limit.
    pub fn outline(text: &str) -> Result<Outline, SchemaError> {
        read::outline(text)
    }
}
