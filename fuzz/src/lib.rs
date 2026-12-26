//! What each fuzz target does with an input. Each function compares what `bigjson-core`
//! answers with an oracle and panics when the two differ.
//!
//! The `*_with` functions take a sentence of the oracle whose answer is then changed, so
//! that a test can see that this sentence fails. The fuzzer gives none.

mod conditions;
mod document;
mod queries;
mod query_run;
mod scan;

pub use conditions::{Conditions, conditions, conditions_with};
pub use document::{Document, document, document_with};
pub use queries::{Queries, queries, queries_with};
pub use query_run::{QueryRun, query_run, query_run_with};
pub use scan::{Scan, scan, scan_with};
