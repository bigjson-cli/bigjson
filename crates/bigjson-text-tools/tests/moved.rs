//! Runs the tests of `moved.mjs` where Node is there.

use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

/// Set where Node has to be there: without it the test fails then.
const REQUIRED: &str = "BIGJSON_REQUIRE_NODE";

#[test]
fn a_move_is_shown_as_it_is() {
    let has_node = Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !has_node {
        assert!(
            std::env::var_os(REQUIRED).is_none(),
            "{REQUIRED} is set, but there is no node"
        );
        // Not with `eprintln!`: what that prints is hidden when a test passes.
        let _ = writeln!(io::stderr(), "skipped: there is no node");
        return;
    }
    // Each program that the tests start has a limit of its own, so this ends.
    let ran = Command::new("node")
        .arg("--test")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("moved.test.mjs"))
        .output()
        .expect("node runs");
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stdout)
    );
}
