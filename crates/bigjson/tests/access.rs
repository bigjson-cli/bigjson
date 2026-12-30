//! Where a path leads, and which names a new file may have.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bigjson::browse::Access;
use bigjson::failure::Failure;
use bigjson::folders::Folders;
use bigjson::protocol::ErrorCode;
use bigjson_text::{Text, paths};
use tempfile::TempDir;

/// A folder with `in/a.json` and `out/a.json`. It is the start folder, too.
struct Place {
    _folder: TempDir,
    path: PathBuf,
    access: Access,
}

impl Place {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = fs::canonicalize(folder.path()).expect("it exists");
        for name in ["in", "out"] {
            fs::create_dir(path.join(name)).expect("a folder");
            fs::write(path.join(name).join("a.json"), "{}").expect("a file");
        }
        let access = Access::new(&Folders::under(&path.join("data"), &path));
        Self {
            _folder: folder,
            path,
            access,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.path.join(path)
    }
}

/// On Windows the canonical form has a prefix that messages do not show.
fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

fn not_found(path: &Path) -> Failure {
    Failure::said(
        ErrorCode::NotFound,
        Text::data(format!("No file at {}", shown(path))),
    )
}

#[test]
fn a_file_and_a_folder_are_found() {
    let place = Place::new();
    let file = place.at("out").join("a.json");
    assert_eq!(place.access.resolve(&place.at("out/a.json")), Ok(file));
    assert_eq!(place.access.resolve(&place.at("in")), Ok(place.at("in")));
}

#[test]
fn a_relative_path_starts_at_the_start_folder() {
    let place = Place::new();
    assert_ne!(
        std::env::current_dir().expect("a current folder"),
        place.path
    );
    let file = place.at("in").join("a.json");
    for path in ["in/a.json", "out/../in/a.json"] {
        assert_eq!(place.access.resolve(Path::new(path)), Ok(file.clone()));
    }
}

#[cfg(unix)]
#[test]
fn links_are_resolved() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    symlink(place.at("out/a.json"), place.at("in/link")).expect("a link");
    symlink(place.at("out"), place.at("in/folder")).expect("a link");
    for path in ["in/link", "in/folder/a.json"] {
        let real = place.access.resolve(&place.at(path));
        assert_eq!(real, Ok(place.at("out/a.json")), "{path}");
    }
}

#[test]
fn a_missing_path_is_not_found() {
    let place = Place::new();
    for path in ["in/no.json", "in/no/no.json", "in/a.json/no"] {
        let path = place.at(path);
        assert_eq!(place.access.resolve(&path), Err(not_found(&path)));
    }
}

#[test]
fn a_path_of_very_many_parts_is_refused_quickly() {
    let place = Place::new();
    fs::create_dir(place.at("in").join("folder")).expect("a folder");
    for step in ["a/", "folder/../", "./"] {
        let path = PathBuf::from(format!("in/{}a.json", step.repeat(1_000_000)));
        let began = Instant::now();
        let resolved = place.access.resolve(&path);
        let failure = resolved.expect_err("no system has this path");
        assert!(began.elapsed() < Duration::from_secs(1), "{step}");
        assert_eq!(
            failure,
            Failure::said(ErrorCode::NotFound, Text::data("The path is too long"))
        );
    }
}

#[test]
fn a_new_file() {
    let place = Place::new();
    let access = &place.access;
    let new = place.at("in").join("new.jsonl");
    for path in [
        Path::new("in/new.jsonl"),
        Path::new("out/../in/new.jsonl"),
        &new,
    ] {
        assert_eq!(access.resolve_new(path), Ok(new.clone()));
    }
    // One that is there already is no error here: the user is asked first.
    let old = place.at("in").join("a.json");
    assert_eq!(access.resolve_new(&old), Ok(old));
    assert!(!new.exists());
    // In the start folder itself.
    let name = Path::new("new.jsonl");
    assert_eq!(access.resolve_new(name), Ok(place.at("new.jsonl")));
}

#[cfg(unix)]
#[test]
fn a_new_file_behind_a_link_to_a_folder() {
    let place = Place::new();
    std::os::unix::fs::symlink(place.at("out"), place.at("in/link")).expect("a link");
    let new = place.access.resolve_new(Path::new("in/link/new.jsonl"));
    assert_eq!(new, Ok(place.at("out/new.jsonl")));
}

#[cfg(unix)]
#[test]
fn a_link_as_the_target() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    let path = Path::new("in/link.jsonl");
    let link = place.at("in/link.jsonl");
    // A link to nothing counts as a file that is there.
    for (target, leads_to) in [
        ("out/a.json", place.at("out/a.json")),
        ("out/no.json", link.clone()),
        ("out", place.at("out")),
        ("no/no.json", link.clone()),
        ("in/link.jsonl", link.clone()),
    ] {
        for target in [place.at(target), Path::new("..").join(target)] {
            symlink(&target, &link).expect("a link");
            assert_eq!(place.access.resolve_new(path), Ok(leads_to.clone()));
            fs::remove_file(&link).expect("the link goes");
        }
    }
}

#[test]
fn a_name_is_needed() {
    let place = Place::new();
    let access = &place.access;
    for path in ["in/", "in/..", "in/.", "", ".", "..", "/", "in/new\0.jsonl"] {
        let failure = access
            .resolve_new(Path::new(path))
            .expect_err("there is no name");
        assert_eq!(failure.code(), ErrorCode::NotFound, "{path:?}");
    }
    #[cfg(windows)]
    // The second one is a stream beside the content of a file.
    for path in ["in\\", "in/a.json:b"] {
        let failure = access.resolve_new(Path::new(path)).expect_err("no name");
        assert_eq!(failure.code(), ErrorCode::NotFound, "{path:?}");
    }
}

#[test]
fn a_name_that_windows_cannot_have_is_refused() {
    let place = Place::new();
    let access = |name: &str| place.access.resolve_new(&Path::new("in").join(name));
    let refusal = Failure::said(
        ErrorCode::NotFound,
        Text::data("The path does not end with the name of a file"),
    );
    for name in [
        "CON",
        "CONIN$",
        "conout$.json",
        "con",
        "PRN",
        "Aux",
        "NUL",
        "nul.json",
        "Nul.tar.gz",
        "nul .json",
        "COM1",
        "com9",
        "LPT1.jsonl",
        "lpt9",
        "COM\u{b2}",
        "a.",
        "a.json..",
        "a ",
        "a.json ",
    ] {
        assert_eq!(access(name), Err(refusal.clone()), "{name:?}");
    }
    for name in [
        "CONSOLE", "CONIN", "CONIN$1", "con1", "a.con", "COM", "COM0", "COM10", "lpt.json", "nul_",
        ".nul", " a", ".a",
    ] {
        assert_eq!(access(name), Ok(place.at("in").join(name)), "{name:?}");
    }
}

#[test]
fn a_folder_that_is_not_there() {
    let place = Place::new();
    let access = &place.access;
    for folder in ["in/no", "in/a.json"] {
        let path = Path::new(folder).join("new.jsonl");
        let failure = access.resolve_new(&path).expect_err("no such folder");
        assert_eq!(failure.code(), ErrorCode::NotFound);
        assert_eq!(failure.message(), paths::not_a_folder(folder).as_str());
    }
    assert!(!place.at("in").join("no").exists());
}

#[test]
fn a_new_path_that_is_too_long() {
    let place = Place::new();
    let access = &place.access;
    let path = PathBuf::from(format!("in/{}new.jsonl", "./".repeat(1_000_000)));
    let failure = access.resolve_new(&path).expect_err("no system has it");
    assert_eq!(
        failure,
        Failure::said(ErrorCode::NotFound, Text::data("The path is too long"))
    );
}
