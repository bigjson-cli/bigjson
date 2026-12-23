//! The `bigjson` program. Until phase 1 it only prints its version.

fn main() {
    println!("bigjson {}", env!("CARGO_PKG_VERSION"));
}
