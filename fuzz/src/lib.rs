//! What each fuzz target does with an input. Each function compares what `bigjson-core`
//! answers with an oracle and panics when the two differ.
//!
//! The `*_with` functions take a sentence of the oracle whose answer is then changed, so
//! that a test can see that this sentence fails. The fuzzer gives none.

mod changes;
mod conditions;
mod document;
mod model;
mod pieces;
mod play;
mod queries;
mod query_run;
mod raw_edit;
mod save;
mod scan;
mod schema;

pub use changes::{changes, changes_with};
pub use conditions::{Conditions, conditions, conditions_with};
pub use document::{Document, document, document_with};
pub use play::Changed;
pub use queries::{Queries, queries, queries_with};
pub use query_run::{QueryRun, query_run, query_run_with};
pub use raw_edit::{RawEdit, raw_edit, raw_edit_with};
pub use save::{Save, save, save_with};
pub use scan::{Scan, scan, scan_with};
pub use schema::{Schemas, schema, schema_with};
