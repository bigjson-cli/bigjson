//! What every implementation behind the interfaces must keep.
//!
//! The compiler checks this file. It does not compile when a type that threads
//! share stops being shareable, or when a type no longer implements its trait.

use bigjson_core::cancel::Cancel;
use bigjson_core::column::{Column, Records, Summary};
use bigjson_core::cond::{ChainError, Condition, Plan};
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::fields::{FieldIndexes, FieldReader, Room};
use bigjson_core::jsonl::{Kept, Lines};
use bigjson_core::overlay::changes::{Changes, Overlay, Step};
use bigjson_core::overlay::{Current, Differs, Edits, Frozen, Laid, Untouched};
use bigjson_core::pass::{Filtered, InOrder, Passes, RecordTest, Search};
use bigjson_core::profile::Profile;
use bigjson_core::query::{Outputs, Query};
use bigjson_core::save::{AsIs, Maker, Matching, SaveWatch, Unwatched, Written};
use bigjson_core::saved::{IndexFolder, Seal};
use bigjson_core::scan::Picker;
use bigjson_core::source::{FirstBytes, ReadAt, SourceFile};
use bigjson_core::table::Form;

#[test]
fn what_threads_share_can_be_shared() {
    fn shared<T: Send + Sync + 'static + ?Sized>() {}
    shared::<AsIs>();
    shared::<Cancel>();
    shared::<ChainError>();
    shared::<Chunk>();
    shared::<Changes>();
    shared::<Column>();
    shared::<Condition>();
    shared::<Containers>();
    shared::<Current>();
    shared::<Error>();
    shared::<FieldIndexes>();
    shared::<FieldReader>();
    shared::<Filtered>();
    shared::<FirstBytes>();
    shared::<Form>();
    shared::<Frozen>();
    shared::<IndexFolder>();
    shared::<Kept>();
    shared::<Lines>();
    shared::<Outputs>();
    shared::<Overlay>();
    shared::<Passes>();
    shared::<Picker>();
    shared::<Plan>();
    shared::<Profile>();
    shared::<Query>();
    shared::<Records>();
    shared::<Room>();
    shared::<Seal>();
    shared::<SourceFile>();
    shared::<Step>();
    shared::<Summary>();
    shared::<Walk<'static>>();
    shared::<dyn Container>();
    shared::<dyn Differs>();
    shared::<dyn Laid>();
    shared::<dyn Maker>();
    shared::<dyn ReadAt>();
    shared::<dyn RecordTest>();
    shared::<dyn SaveWatch>();
}

#[test]
fn what_one_thread_uses_can_go_to_another() {
    fn sent<T: Send + 'static + ?Sized>() {}
    sent::<InOrder>();
    sent::<Search>();
    sent::<Written>();
    sent::<dyn Edits>();
}

#[test]
fn files_and_lines_implement_their_traits() {
    fn source<T: ReadAt>() {}
    fn container<T: Container>() {}
    fn matching<T: Matching>() {}
    source::<FirstBytes>();
    source::<SourceFile>();
    source::<Vec<u8>>();
    container::<Lines>();
    matching::<InOrder>();
}

#[test]
fn what_stands_for_nothing_implements_its_trait() {
    fn laid<T: Laid>() {}
    fn watch<T: SaveWatch>() {}
    laid::<Untouched>();
    watch::<Unwatched>();
}

#[test]
fn makers_implement_their_trait() {
    fn maker<T: Maker>() {}
    maker::<AsIs>();
    maker::<Outputs>();
}
