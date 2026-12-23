//! Tells cargo when the embedded page is another one. Without this, a program
//! that was built without its page stays without it.

use std::path::Path;

fn main() {
    let built = "../../web/dist";
    // cargo runs this again and again for a path that does not exist, and
    // compiles the crate each time. The folder around it is there.
    let watched = if Path::new(built).is_dir() {
        built
    } else {
        "../../web"
    };
    println!("cargo::rerun-if-changed={watched}");
}
