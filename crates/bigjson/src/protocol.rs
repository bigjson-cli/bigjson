//! The messages between the server and the UI, as in section 12 of the design
//! spec. They are types only: the server converts between them and the types of
//! `bigjson-core`.
//!
//! The TypeScript types in `web/src/protocol/` are generated from these types,
//! doc comments included. After a change here, run `cargo protocol-types`.

mod changes;
mod common;
mod events;
mod fields;
mod files;
mod indexes;
mod queries;
mod requests;
mod sessions;
mod stages;
mod tallies;
mod views;

pub use changes::*;
pub use common::*;
pub use events::*;
pub use fields::*;
pub use files::*;
pub use indexes::*;
pub use queries::*;
pub use requests::*;
pub use sessions::*;
pub use stages::*;
pub use tallies::*;
pub use views::*;
