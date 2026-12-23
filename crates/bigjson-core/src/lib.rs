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

#![warn(missing_docs)]

pub mod cancel;
pub mod error;
pub mod kind;
pub mod limits;
pub mod path;
pub mod record;
pub mod scan;
pub mod source;
pub mod span;
pub mod truth;
