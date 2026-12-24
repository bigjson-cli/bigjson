//! The pass: tests every record of a container, chunk by chunk, and keeps which
//! records match, how many, and where they lie (design spec, section 8, "The
//! pass"). Its interface is defined in phase 2, package 2b.

#[cfg(test)]
mod matches;
