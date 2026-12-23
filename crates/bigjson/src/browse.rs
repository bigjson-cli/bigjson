//! File browsing for the Open dialog, finding a dropped file, copies (`fs.*`
//! and `POST /upload`), and which paths may be used at all.
//!
//! All functions here block. The server calls them on a blocking thread.

mod access;
mod paths;

pub use access::Access;
