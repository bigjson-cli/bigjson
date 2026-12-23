//! Everything bigjson knows about files and records. No network, no async.
//!
//! Every function here blocks. The program calls them on threads of its own,
//! and stops a long one with a cancel signal. Progress is asked for, never
//! reported.
//!
//! | Module | Does |
//! |---|---|
//! | [`limits`] | Holds every number of the design spec |

#![warn(missing_docs)]

pub mod limits;
