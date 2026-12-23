//! The program starts and says which version it is.

use std::process::Command;

#[test]
fn prints_its_name_and_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_bigjson"))
        .arg("--version")
        .output()
        .expect("the bigjson program starts");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("the output is UTF-8");
    assert_eq!(
        text.trim_end(),
        format!("bigjson {}", env!("CARGO_PKG_VERSION"))
    );
}
