//! `cargo xtask guide`: the user guide is tried, and each check sees a fault.
//!
//! The tests start the `bigjson` beside them, which `cargo test --workspace` builds, or
//! else `target/release/bigjson`. Without either they are skipped, unless
//! `BIGJSON_REQUIRE_PROGRAM` is set.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn program() -> Option<PathBuf> {
    // `target/tmp`, so `target` is its parent.
    let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
    let name = format!("bigjson{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().unwrap();
    // The test lies in `deps`, below the folder of the programs.
    let beside = beside.parent().unwrap().parent().unwrap().join(&name);
    let found = [beside, target.join("release").join(&name)]
        .into_iter()
        .find(|path| path.is_file());
    if found.is_none() {
        let how = "cargo build --release -p bigjson";
        assert!(
            std::env::var_os("BIGJSON_REQUIRE_PROGRAM").is_none(),
            "the program is not built: {how}"
        );
        eprintln!("skipped: the program is not built: {how}");
    }
    found
}

/// Runs `xtask guide`. Gives whether it passed, and what it printed.
fn guide(program: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("guide")
        .args(["--program", program.to_str().unwrap()])
        .args(args)
        .output()
        .expect("xtask starts");
    let text = [output.stdout, output.stderr].concat();
    (output.status.success(), String::from_utf8(text).unwrap())
}

fn passes(check: &str) {
    let Some(program) = program() else { return };
    let (passed, said) = guide(&program, &["--only", check]);
    assert!(passed, "{said}");
}

#[test]
fn every_example_runs() {
    passes("examples");
}

#[test]
fn every_filter_and_query_compiles() {
    passes("languages");
}

#[test]
fn every_option_is_there() {
    passes("options");
}

#[test]
fn every_key_is_there() {
    passes("keys");
}

#[test]
fn every_link_leads_somewhere() {
    passes("links");
}

/// Makes `check` on a guide of one file with `text`. It must fail; what it printed is given.
fn faulty(check: &str, text: &str) -> Option<String> {
    let program = program()?;
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("docs/guide");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.md"), text).unwrap();
    let root = root.path().to_str().unwrap();
    let (passed, said) = guide(&program, &["--root", root, "--only", check]);
    assert!(!passed, "no fault found in:\n{text}\nIt said: {said}");
    Some(said)
}

/// A guide of one file without a fault passes, so the faults below are what is found.
#[test]
fn a_right_guide_passes() {
    let Some(program) = program() else { return };
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("docs/guide");
    fs::create_dir_all(&folder).unwrap();
    let text = r#"# A guide

<!-- file: one.jsonl -->
```json
{"level":"error","n":1}
```

```sh
bigjson export one.jsonl --filter 'n == 1'
```
```text
Exported 1 record
{"level":"error","n":1}
```

```sh
bigjson export missing.jsonl
```
```text exit: 1
No file at …
```

```sh
bigjson export - < one.jsonl
bigjson one.jsonl
```

```sh not run: needs a cluster
kubectl logs web | bigjson --from-pipe
```

<!-- run-table: filter on one.jsonl -->
| What | Example |
|---|---|
| equal | `n == 1` |

```query
$.map(r => r.n)
```

[down](#a-guide)
"#;
    fs::write(folder.join("a.md"), text).unwrap();
    let root = root.path().to_str().unwrap();
    for check in ["examples", "languages", "links"] {
        let (passed, said) = guide(&program, &["--root", root, "--only", check]);
        assert!(passed, "{check}: {said}");
    }
}

#[test]
fn a_wrong_output_is_found() {
    let text = "<!-- file: one.jsonl -->\n```json\n{\"n\":1}\n```\n\n```sh\n\
                bigjson export one.jsonl\n```\n```text\nExported 2 records\n…\n```\n";
    let Some(said) = faulty("examples", text) else {
        return;
    };
    assert!(
        said.contains("a.md:6: bigjson export one.jsonl: it printed"),
        "{said}"
    );
}

#[test]
fn a_wrong_exit_code_is_found() {
    let Some(said) = faulty("examples", "```sh\nbigjson export missing.jsonl\n```\n") else {
        return;
    };
    assert!(
        said.contains("a.md:1:") && said.contains("not with 0"),
        "{said}"
    );
}

#[test]
fn a_block_that_is_not_run_needs_a_reason() {
    let Some(said) = faulty("examples", "```sh not run\nbigjson a.json\n```\n") else {
        return;
    };
    assert!(said.contains("a.md:1: not run, without a reason"), "{said}");
}

#[test]
fn a_command_that_is_not_bigjson_is_found() {
    let Some(said) = faulty("examples", "```sh\nrm -rf data\n```\n") else {
        return;
    };
    assert!(said.contains("mark the block"), "{said}");
}

#[test]
fn a_filter_that_does_not_compile_is_found() {
    let text = "```filter\nlevel ==\n```\n\n```query\n$.map(\n```\n";
    let Some(said) = faulty("languages", text) else {
        return;
    };
    assert!(said.contains("a.md:1: this does not compile"), "{said}");
    assert!(said.contains("a.md:5: this does not compile"), "{said}");
}

#[test]
fn a_row_that_matches_nothing_is_found() {
    let text = "<!-- file: one.jsonl -->\n```json\n{\"n\":1}\n```\n\n\
                <!-- run-table: filter on one.jsonl -->\n| Example |\n|---|\n| `n == 2` |\n";
    let Some(said) = faulty("languages", text) else {
        return;
    };
    assert!(said.contains("\"n == 2\" gives no record"), "{said}");
}

#[test]
fn a_missing_option_is_found() {
    let Some(said) = faulty("options", "Start with `--port`.\n") else {
        return;
    };
    assert!(
        said.contains("--host is in --help and not in the guide"),
        "{said}"
    );
}

#[test]
fn an_option_that_does_not_exist_is_found() {
    let text = "Use `--frobnicate`.\n\n```sh\ncargo xtask gen --size 1MB --out a.jsonl\n```\n";
    let Some(said) = faulty("options", text) else {
        return;
    };
    assert!(
        said.contains("a.md:1: there is no option --frobnicate"),
        "{said}"
    );
    assert!(!said.contains("no option --size"), "{said}");
}

#[test]
fn a_link_to_nothing_is_found() {
    let text = "# A\n\n[a](b.md) and [c](#c) and [web](https://example.com/x)\n";
    let Some(said) = faulty("links", text) else {
        return;
    };
    assert!(said.contains("a.md:3: there is no file b.md"), "{said}");
    assert!(said.contains("a.md:3: there is no heading #c"), "{said}");
    assert!(said.contains("not opened: https://example.com/x"), "{said}");
}

#[test]
fn a_server_that_leaves_a_file_out_is_found() {
    let text = "<!-- file: one.jsonl -->\n```json\n{\"n\":1}\n```\n\n\
                ```sh\nbigjson one.jsonl missing.json\n```\n";
    let Some(said) = faulty("examples", text) else {
        return;
    };
    assert!(
        said.contains("a.md:6:") && said.contains("it serves, but says"),
        "{said}"
    );
    assert!(said.contains("No file at missing.json"), "{said}");
}

#[test]
fn a_command_in_a_block_that_is_not_run_is_found() {
    let text = "```console\n$ bigjson a.json\n```\n\n```\nbigjson a.json\n```\n\n\
                ~~~sh\nbigjson a.json\n~~~\n\n```bash\nbigjson a.json\n```\n";
    let Some(said) = faulty("examples", text) else {
        return;
    };
    for line in [1, 5, 9, 13] {
        let found = format!("a.md:{line}: a command of bigjson is run only in a ```sh block");
        assert!(said.contains(&found), "{line}: {said}");
    }
}

#[test]
fn an_example_that_leads_out_of_its_folder_is_found() {
    // What a run without the guard has left behind.
    let escaped = ["bigjson-guide-out", "bigjson-guide-gen.jsonl"]
        .map(|name| std::env::temp_dir().join(name));
    for file in &escaped {
        let _ = fs::remove_file(file);
    }
    let outside = tempfile::tempdir().unwrap();
    let absolute = outside.path().join("b.jsonl");
    let absolute = absolute.to_str().unwrap().replace('\\', "/");
    let text = format!(
        "<!-- file: ../bigjson-guide-out -->\n```json\n1\n```\n\n\
         ```sh\ncargo xtask gen --records 1 --out ../bigjson-guide-gen.jsonl\n```\n\n\
         ```sh\nbigjson export a.jsonl --out '{absolute}'\n\
         bigjson export a.jsonl -o'{absolute}'\n\
         bigjson export - < ../a.jsonl\n```\n"
    );
    let Some(said) = faulty("examples", &text) else {
        return;
    };
    assert!(
        said.contains("a.md:2: ../bigjson-guide-out: a file of the examples"),
        "{said}"
    );
    assert_eq!(said.matches("leads out of the folder").count(), 4, "{said}");
    assert!(escaped.iter().all(|file| !file.exists()));
}

#[test]
fn an_option_behind_ssh_is_checked() {
    let text =
        "```sh not run: a server\nssh -t user@example.com 'bigjson --readonly a.jsonl'\n```\n";
    let Some(said) = faulty("options", text) else {
        return;
    };
    assert!(
        said.contains("a.md:2: there is no option --readonly"),
        "{said}"
    );
}

#[test]
fn a_mark_without_its_block_is_found() {
    let text = "<!-- file: a -->\n<!-- file: b -->\n```json\n1\n```\n";
    let Some(said) = faulty("examples", text) else {
        return;
    };
    assert!(
        said.contains("a.md:1: nothing follows the mark \"file: a\""),
        "{said}"
    );
}

#[test]
fn a_text_block_apart_from_its_command_is_found() {
    let text = "```sh\nbigjson --version\n```\n\nIt prints:\n\n```text\nbigjson …\n```\n";
    let Some(said) = faulty("examples", text) else {
        return;
    };
    assert!(
        said.contains("a.md:7: a text block is compared only"),
        "{said}"
    );
}

/// A program of the test stands in for bigjson: it leaves a child that holds its error
/// output.
#[cfg(unix)]
#[test]
fn a_child_that_holds_the_error_output_does_not_keep_the_check_waiting() {
    let folder = tempfile::tempdir().unwrap();
    let docs = folder.path().join("docs/guide");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("a.md"), "```sh\nbigjson --version\n```\n").unwrap();
    let id = folder.path().join("child");
    let program = folder.path().join("bigjson");
    let script = format!(
        "#!/bin/sh\nsleep 60 >/dev/null &\necho $! > '{}'\n",
        id.display()
    );
    // Another process writes it: a file that is open for writing cannot be started, and a
    // program that another test starts at this moment would get hold of it.
    let written = Command::new("sh")
        .args(["-c", r#"printf %s "$1" > "$2" && chmod +x "$2""#, "sh"])
        .arg(script)
        .arg(&program)
        .status();
    assert!(written.unwrap().success());

    let root = folder.path().to_str().unwrap();
    let (passed, said) = guide(&program, &["--root", root, "--only", "examples"]);

    let child = fs::read_to_string(id).unwrap();
    let _ = Command::new("kill").arg(child.trim()).status();
    assert!(
        !passed && said.contains("still holds its error output"),
        "{said}"
    );
}

#[test]
fn a_key_that_is_missing_or_too_many_is_found() {
    let Some(program) = program() else { return };
    let root = tempfile::tempdir().unwrap();
    let file = |path: &str, text: &str| {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    file(
        "web/src/help.ts",
        "const shortcuts = () => [[data('G'), helpDialog.goTo], [data(keyLabel('Z', true)), x],\n\
         [helpDialog.shiftClick, y]];\nfunction openHelp() { data('not listed'); }\n",
    );
    file(
        "crates/bigjson-text/texts/help_dialog.toml",
        "[go_to]\nkind = \"help\"\ntext = \"Go\"\n\n[shift_click]\nkind = \"label\"\n\
         text = \"Shift click\"\n",
    );
    file(
        "docs/guide/keyboard.md",
        "| Key | What |\n|---|---|\n| `G` | go |\n| `Q` | no |\n",
    );
    let at = root.path().to_str().unwrap();
    let (passed, said) = guide(&program, &["--root", at, "--only", "keys"]);
    assert!(!passed, "{said}");
    assert!(
        said.contains("the key `Ctrl Shift Z` of the page is missing"),
        "{said}"
    );
    assert!(
        said.contains("the key `Shift click` of the page is missing"),
        "{said}"
    );
    assert!(said.contains("the page has no key `Q`"), "{said}");
    assert_eq!(said.lines().count(), 3, "{said}");
}

/// Makes `check` on a planted README beside a guide of one empty page. It must fail.
fn faulty_readme(check: &str, readme: &str) -> Option<String> {
    let program = program()?;
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("docs/guide");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("a.md"), "# A\n").unwrap();
    fs::write(root.path().join("README.md"), readme).unwrap();
    let root = root.path().to_str().unwrap();
    let (passed, said) = guide(&program, &["--root", root, "--only", check]);
    assert!(!passed, "no fault found in:\n{readme}\nIt said: {said}");
    Some(said)
}

#[test]
fn an_option_of_the_readme_that_does_not_exist_is_found() {
    let text = "Start with `--read-only`, not `--port`.\n\n```bash\nbigjson --frob a.jsonl\n\
                ssh user@example.com 'bigjson --grob a.jsonl'\n```\n";
    let Some(said) = faulty_readme("options", text) else {
        return;
    };
    assert!(
        said.contains("README.md:1: there is no option --read-only"),
        "{said}"
    );
    assert!(
        said.contains("README.md:4: there is no option --frob"),
        "{said}"
    );
    assert!(
        said.contains("README.md:5: there is no option --grob"),
        "{said}"
    );
    // What the README alone names is not in the guide for that.
    assert!(
        said.contains("--port is in --help and not in the guide"),
        "{said}"
    );
}

#[test]
fn a_picture_that_is_not_there_is_found() {
    let text = "<picture>\n  <source srcset=\"dark.png 2x, wide.png\">\n\
                \x20 <img alt=\"a\" src=\"light.png\">\n</picture>\n";
    let Some(said) = faulty_readme("links", text) else {
        return;
    };
    for (line, file) in [(2, "dark.png"), (2, "wide.png"), (3, "light.png")] {
        let found = format!("README.md:{line}: there is no file {file}");
        assert!(said.contains(&found), "{said}");
    }
}
