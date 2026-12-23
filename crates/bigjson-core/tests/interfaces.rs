//! What every implementation behind the interfaces must keep.
//!
//! The compiler checks this file. It does not compile when a type that threads
//! share stops being shareable, or when a type no longer implements its trait.

use bigjson_core::cancel::Cancel;
use bigjson_core::cond::Condition;
use bigjson_core::container::{Chunk, Container, Walk};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::profile::Profile;
use bigjson_core::scan::Picker;
use bigjson_core::source::{ReadAt, SourceFile};

#[test]
fn what_threads_share_can_be_shared() {
    fn shared<T: Send + Sync + 'static + ?Sized>() {}
    shared::<Cancel>();
    shared::<Chunk>();
    shared::<Condition>();
    shared::<Containers>();
    shared::<Error>();
    shared::<Lines>();
    shared::<Picker>();
    shared::<Profile>();
    shared::<SourceFile>();
    shared::<Walk<'static>>();
    shared::<dyn Container>();
    shared::<dyn ReadAt>();
}

#[test]
fn files_and_lines_implement_their_traits() {
    fn source<T: ReadAt>() {}
    fn container<T: Container>() {}
    source::<SourceFile>();
    source::<Vec<u8>>();
    container::<Lines>();
}
