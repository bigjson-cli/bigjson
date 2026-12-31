//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a [`cancel::Cancel`]. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |
//! | [`span`], [`truth`], [`kind`], [`cancel`], [`record`], [`path`], [`error`] | The words that the other modules share |
//! | [`source`] | Reads bytes at an offset; takes and compares identities |
//! | [`scan`] | Scans JSON in memory |
//! | [`container`] | The trait for a list of records |
//! | [`jsonl`] | The lines of a JSONL file as records |
//! | [`doc`] | Containers inside JSON values; the text of records |
//! | [`formats`] | Tests a text for a format, such as email |
//! | [`profile`] | Samples a container and describes its fields |
//! | [`column`](mod@column) | Keeps the values of one field in the records of a chunk |
//! | [`cond`] | The filter language |
//! | [`query`] | The language of an export: what it makes of a record |
//! | [`table`] | The bytes of an output in each format |
//! | [`overlay`] | Pending changes: a record as it looks now |
//! | [`rows`] | The records as they stand on the screen, with their changes |
//! | [`pass`] | Tests all records of a container and keeps which ones match |
//! | [`save`] | Writes the matching records, or what is made of them |
//! | [`saved`] | Seals what a session keeps of a file, and knows where it lies |
//! | [`fields`] | The indexes on fields of a container |
//! | [`schema`] | Defined in a later phase |

#![warn(missing_docs)]

pub mod cancel;
pub mod column;
pub mod cond;
pub mod container;
pub mod doc;
pub mod error;
pub mod fields;
pub mod formats;
#[cfg(test)]
#[path = "../tests/generated/mod.rs"]
mod generated;
#[cfg(test)]
mod growth;
pub mod jsonl;
pub mod kind;
pub mod limits;
pub mod overlay;
pub mod pass;
pub mod path;
pub mod profile;
pub mod query;
pub mod record;
pub mod rows;
pub mod save;
pub mod saved;
pub mod scan;
pub mod schema;
pub mod source;
pub mod span;
pub mod table;
pub mod truth;
