//! The fuzz targets as ordinary tests, with the toolchain of the repository: over the
//! seeds, over the inputs that are kept, and with an answer changed, so that each oracle
//! is seen to fail.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use bigjson_fuzz::{
    Changed, Conditions, Document, Queries, QueryRun, RawEdit, Save, Scan, Schemas,
};

type Target = fn(&[u8]);

/// Each target and the fewest seeds that it has to have.
const TARGETS: [(&str, Target, usize); 9] = [
    ("scan", bigjson_fuzz::scan, 300),
    ("document", bigjson_fuzz::document, 500),
    ("conditions", bigjson_fuzz::conditions, 700),
    ("queries", bigjson_fuzz::queries, 1_800),
    ("query_run", bigjson_fuzz::query_run, 1_500),
    ("changes", bigjson_fuzz::changes, 350),
    ("save", bigjson_fuzz::save, 350),
    ("raw_edit", bigjson_fuzz::raw_edit, 350),
    ("schema", bigjson_fuzz::schema, 700),
];

/// Runs on a thread with the stack of the main thread, on which the fuzzer runs.
fn on_a_big_stack(run: impl FnOnce() + Send) {
    thread::scope(|scope| {
        let thread = thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn_scoped(scope, run)
            .expect("a thread can be started");
        if let Err(panic) = thread.join() {
            std::panic::resume_unwind(panic);
        }
    });
}

fn here() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.expect("the folder is read").path())
        .collect();
    found.sort();
    found
}

/// Gives each file to `target`, and names the file when it panics.
fn run_all(target: Target, inputs: &[PathBuf]) {
    for input in inputs {
        let data = fs::read(input).expect("the input is read");
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| target(&data))) {
            eprintln!("the input {}", input.display());
            std::panic::resume_unwind(panic);
        }
    }
}

#[test]
fn every_seed_holds() {
    let corpus = Path::new(env!("CARGO_TARGET_TMPDIR")).join("seeds");
    let _ = fs::remove_dir_all(&corpus);
    let status = Command::new("node")
        .arg(here().join("seeds.mjs"))
        .arg(&corpus)
        .status()
        .expect("node runs");
    assert!(status.success(), "seeds.mjs failed");
    on_a_big_stack(|| {
        for (name, target, fewest) in TARGETS {
            let seeds = files(&corpus.join(name));
            assert!(seeds.len() >= fewest, "{name} has {} seeds", seeds.len());
            run_all(target, &seeds);
        }
    });
}

#[test]
fn every_find_holds() {
    on_a_big_stack(|| {
        for (name, target, _) in TARGETS {
            let kept = files(&here().join("regressions").join(name));
            assert!(!kept.is_empty(), "{name} has no kept input");
            run_all(target, &kept);
        }
    });
}

/// `run` panics, with a message that names `sentence`.
fn fails(sentence: &str, run: impl FnOnce()) {
    let panic = catch_unwind(AssertUnwindSafe(run))
        .expect_err(&format!("the oracle \"{sentence}\" did not fail"));
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or_default();
    assert!(message.contains(sentence), "{sentence}: {message}");
}

#[test]
fn the_oracles_can_fail() {
    on_a_big_stack(|| {
        let object = br#"{"a":[1,"x"],"b":2}"#;
        for (sentence, fault) in [
            ("serde_json agrees", Scan::Agrees),
            ("pick has the error of validate", Scan::Pick),
            ("a child is valid", Scan::Child),
            ("the one line is valid", Scan::OneLine),
        ] {
            bigjson_fuzz::scan_with(object, None);
            fails(sentence, || bigjson_fuzz::scan_with(object, Some(fault)));
        }
        let list = br#"[{"a":1},2,"x",[],4,5,6,7,8,9]"#;
        for (sentence, fault) in [
            ("the container is indexed", Document::Indexed),
            ("all records forwards", Document::Forwards),
            ("all records backwards", Document::Backwards),
            ("each record is drawn", Document::Drawn),
            ("a list has the records of serde_json", Document::AsSerde),
            ("a valid list has no syntax error", Document::NoSyntaxError),
        ] {
            bigjson_fuzz::document_with(list, None);
            fails(sentence, || bigjson_fuzz::document_with(list, Some(fault)));
        }
        let chain = b"a == 1\0!b == \"x\"";
        for (sentence, fault) in [
            ("analyze has the error of compile", Conditions::Analyze),
            ("cannot_match holds for no match", Conditions::CannotMatch),
            ("a chain is its links", Conditions::Links),
            ("a chain is its joined text", Conditions::Joined),
            ("a query reads what the filter bar reads", Conditions::Query),
            ("a query keeps the same records", Conditions::Step),
        ] {
            bigjson_fuzz::conditions_with(chain, None);
            fails(sentence, || {
                bigjson_fuzz::conditions_with(chain, Some(fault));
            });
        }
        for (sentence, input, fault) in [
            (
                "sound links are refused only for their regular expressions",
                &chain[..],
                Conditions::Refused,
            ),
            (
                "a chain with a broken link is refused at it",
                b"a == 1\0(",
                Conditions::Broken,
            ),
        ] {
            bigjson_fuzz::conditions_with(input, None);
            fails(sentence, || {
                bigjson_fuzz::conditions_with(input, Some(fault));
            });
        }
        let query = b"$.map(r => r.a)";
        bigjson_fuzz::queries_with(query, None);
        fails("analyze has an error when compile has one", || {
            bigjson_fuzz::queries_with(query, Some(Queries::Analyze));
        });
        let run = b"$.map(r => r.a)\0{\"a\":[1]}";
        for (sentence, fault) in [
            ("an output is valid JSON", QueryRun::Valid),
            ("twice the same bytes", QueryRun::Twice),
            ("the longer query compiles", QueryRun::Longer),
            ("one more map changes nothing", QueryRun::Map),
        ] {
            bigjson_fuzz::query_run_with(run, None);
            fails(sentence, || {
                bigjson_fuzz::query_run_with(run, Some(fault));
            });
        }
        for (sentence, fault) in [
            ("every record is that of the model", Changed::Record),
            ("every byte that no change touches", Changed::Byte),
            ("the same records are deleted", Changed::Mark),
            ("the new records are those of the model", Changed::New),
            ("a step is refused when the spec", Changed::Refused),
            ("the list has the changes of the model", Changed::List),
            ("the changes that have lost their value", Changed::Rests),
            ("the new file has the records of the model", Changed::File),
            ("what stands between the records stays", Changed::Between),
            ("after undo of everything", Changed::Undone),
        ] {
            bigjson_fuzz::changes_with(EDITED, None, true);
            fails(sentence, || {
                bigjson_fuzz::changes_with(EDITED, Some(fault), true);
            });
        }
        for (sentence, fault) in [
            ("the new file has the records of the model", Save::Records),
            ("the new file has the bytes", Save::Bytes),
            ("nothing else is left in the folder", Save::Left),
            ("the place of each old record", Save::Places),
            ("the place of each new record", Save::New),
            ("the lines are counted on the way", Save::Lines),
        ] {
            bigjson_fuzz::save_with(EDITED, None, true);
            fails(sentence, || {
                bigjson_fuzz::save_with(EDITED, Some(fault), true);
            });
        }
        let raw = b"\0{\"a\": [1, 2]}\0{\"a\":[1,3]}";
        let same = b"\0{\"a\": [1, 2]}\0{\"a\":[1,2]}";
        for (sentence, input, fault) in [
            (
                "a text is refused when validate refuses it",
                &raw[..],
                RawEdit::Refused,
            ),
            (
                "the record has the value that was typed",
                raw,
                RawEdit::Value,
            ),
            ("a text is spaced like its place", raw, RawEdit::Spacing),
            ("only another spacing is no change", same, RawEdit::Same),
        ] {
            bigjson_fuzz::raw_edit_with(input, None);
            fails(sentence, || {
                bigjson_fuzz::raw_edit_with(input, Some(fault));
            });
        }
        let checked = b"{\"format\":\"email\"}\0\"ada@example.com\"";
        for (sentence, fault) in [
            ("a schema is read twice", Schemas::Again),
            ("the same answer twice", Schemas::Twice),
            ("a reference to the outside is refused", Schemas::Outside),
            ("a schema and a condition agree", Schemas::Formats),
        ] {
            bigjson_fuzz::schema_with(checked, None);
            fails(sentence, || {
                bigjson_fuzz::schema_with(checked, Some(fault));
            });
        }
    });
}

/// Two lines; a value is set, a copy of the first line and a record made.
const EDITED: &[u8] =
    b"\x04\0{\"n\":1, \"o\":{}}\n[2]\n\0\x00\x00\x01\x02\x06\x00\x00\x00\x05\x08\x00\x01";

/// The first fault in "Held faults" of `docs/HANDOFF.md`: an edit that moves to another
/// member. The target knows it, and goes on to look for others.
#[test]
fn the_held_fault_is_told_apart() {
    // Delete `n`, rename `o` to `n`, set `n` with a bulk change, edit it.
    let steps: [[u8; 4]; 4] = [[7, 4, 0, 0], [4, 12, 0, 0], [8, 0, 0, 0], [0, 0, 1, 1]];
    let mut input = b"\x0e\0{\"n\":1,\"o\":{}}\n\0".to_vec();
    input.extend(steps.concat());
    bigjson_fuzz::changes_with(&input, None, true);
    // Take back the first of the four.
    input.extend([12, 0, 0, 0]);
    bigjson_fuzz::changes(&input);
}

/// Run by the next test, in a process of its own.
#[test]
#[ignore = "a_save_leaves_nothing_behind runs it"]
fn one_save() {
    bigjson_fuzz::save_with(EDITED, None, true);
}

#[test]
fn a_save_leaves_nothing_behind() {
    let room = Path::new(env!("CARGO_TARGET_TMPDIR")).join("room");
    fs::create_dir_all(&room).expect("a folder is made");
    let this = std::env::current_exe().expect("the test has a path");
    let run = Command::new(this)
        .args(["--exact", "one_save", "--ignored"])
        .env("TMPDIR", &room)
        .output()
        .expect("the test runs");
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && said.contains("1 passed"), "{said}");
    assert_eq!(files(&room), Vec::<PathBuf>::new());
}
