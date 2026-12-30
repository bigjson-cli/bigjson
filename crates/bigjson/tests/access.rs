//! Which paths may be used: `--root`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bigjson::browse::Access;
use bigjson::failure::Failure;
use bigjson::folders::Folders;
use bigjson::protocol::ErrorCode;
use bigjson_text::{Text, paths};
use tempfile::TempDir;

/// A folder with `in/a.json`, `in2/a.json` and `out/a.json`. It is the start
/// folder, too.
struct Place {
    _folder: TempDir,
    path: PathBuf,
    folders: Folders,
}

impl Place {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = fs::canonicalize(folder.path()).expect("it exists");
        for name in ["in", "in2", "out"] {
            fs::create_dir(path.join(name)).expect("a folder");
            fs::write(path.join(name).join("a.json"), "{}").expect("a file");
        }
        let folders = Folders::under(&path.join("data"), &path);
        Self {
            _folder: folder,
            path,
            folders,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.path.join(path)
    }

    /// With the root `in`.
    fn limited(&self) -> Access {
        Access::new(&[self.at("in")], &self.folders).expect("the root is a folder")
    }
}

/// On Windows the canonical form has a prefix that messages do not show.
fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

fn outside(path: &Path) -> Result<PathBuf, Failure> {
    let path = shown(path);
    Err(Failure::said(
        ErrorCode::OutsideRoot,
        Text::data(format!("{path} is outside the folders given with --root")),
    ))
}

fn not_found(path: &Path) -> Failure {
    Failure::said(
        ErrorCode::NotFound,
        Text::data(format!("No file at {}", shown(path))),
    )
}

#[test]
fn without_roots_every_path_is_allowed() {
    let place = Place::new();
    let access = Access::new(&[], &place.folders).expect("no roots");
    assert!(access.roots().is_empty());
    let file = place.at("out/a.json");
    assert_eq!(access.resolve(&file), Ok(place.at("out").join("a.json")));
    assert_eq!(access.resolve(&place.at("in")), Ok(place.at("in")));
}

#[test]
fn a_path_outside_is_refused() {
    let place = Place::new();
    let access = place.limited();
    assert_eq!(access.roots(), [place.at("in")]);
    let file = place.at("out").join("a.json");
    assert_eq!(access.resolve(&file), outside(&file));
    assert_eq!(access.resolve(&place.path), outside(&place.path));
    let inside = place.at("in").join("a.json");
    assert_eq!(access.resolve(&inside), Ok(inside.clone()));
}

#[test]
fn a_relative_path_starts_at_the_start_folder() {
    let place = Place::new();
    fs::write(place.at("a.json"), "{}").expect("a file");
    assert_ne!(
        std::env::current_dir().expect("a current folder"),
        place.path
    );

    let everywhere = Access::new(&[], &place.folders).expect("no roots");
    assert_eq!(
        everywhere.resolve(Path::new("a.json")),
        Ok(place.at("a.json"))
    );

    let limited = Access::new(&["in".into()], &place.folders).expect("the root is a folder");
    assert_eq!(limited.roots(), [place.at("in")]);
    assert_eq!(
        limited.resolve(Path::new("in/a.json")),
        Ok(place.at("in").join("a.json"))
    );
    let file = Path::new("a.json");
    assert_eq!(limited.resolve(file), outside(file));
}

#[test]
fn dots_do_not_lead_out() {
    let place = Place::new();
    let access = place.limited();
    for path in ["in/../out/a.json", "in/../out/no.json"] {
        let path = Path::new(path);
        assert_eq!(access.resolve(path), outside(path));
    }
}

#[cfg(unix)]
#[test]
fn a_link_does_not_lead_out() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    symlink(place.at("out/a.json"), place.at("in/link")).expect("a link");
    symlink(place.at("out"), place.at("in/folder")).expect("a link");
    let access = place.limited();
    for path in ["in/link", "in/folder/a.json", "in/folder"] {
        let path = place.at(path);
        assert_eq!(access.resolve(&path), outside(&path));
    }
}

#[cfg(unix)]
#[test]
fn a_link_into_the_root_is_allowed() {
    let place = Place::new();
    std::os::unix::fs::symlink(place.at("in/a.json"), place.at("out/link")).expect("a link");
    assert_eq!(
        place.limited().resolve(&place.at("out/link")),
        Ok(place.at("in/a.json"))
    );
}

#[test]
fn a_folder_with_a_longer_name_is_outside() {
    let place = Place::new();
    let file = place.at("in2").join("a.json");
    assert_eq!(place.limited().resolve(&file), outside(&file));
}

#[test]
fn the_folder_of_copies_is_always_allowed() {
    let place = Place::new();
    // As in the program: the check is made before the folder exists.
    let access = place.limited();
    fs::create_dir_all(&place.folders.copies).expect("a folder");
    let copy = place.folders.copies.join("a.json");
    fs::write(&copy, "{}").expect("a file");
    assert_eq!(access.resolve(&copy), Ok(copy.clone()));
    // The folders around it are not.
    let around = place.at("data");
    assert_eq!(access.resolve(&around), outside(&around));
}

#[test]
fn a_missing_path_does_not_say_what_is_outside() {
    let place = Place::new();
    let access = place.limited();
    for path in ["out/no.json", "no/no.json", "out/a.json/no"] {
        let path = place.at(path);
        assert_eq!(access.resolve(&path), outside(&path));
    }
}

#[test]
fn a_way_through_the_outside_does_not_say_what_is_there() {
    let place = Place::new();
    fs::create_dir(place.at("out").join("folder")).expect("a folder");
    let access = place.limited();
    for name in ["folder", "a.json", "no"] {
        let path = format!("out/{name}/../../in/a.json");
        for path in [PathBuf::from(&path), PathBuf::from(format!("in/../{path}"))] {
            assert_eq!(access.resolve(&path), outside(&path));
        }
    }
    let path = Path::new("in/../in/a.json");
    assert_eq!(access.resolve(path), outside(path));
}

#[test]
fn dots_inside_a_root_are_allowed() {
    let place = Place::new();
    fs::create_dir(place.at("in").join("folder")).expect("a folder");
    let access = place.limited();
    let file = place.at("in").join("a.json");
    assert_eq!(
        access.resolve(Path::new("in/folder/../a.json")),
        Ok(file.clone())
    );
    // As the system does: a file has no parent folder to go to.
    let path = Path::new("in/a.json/../a.json");
    assert_eq!(access.resolve(path), Err(not_found(path)));
}

#[test]
fn dots_at_the_front_lead_from_the_start_folder_into_a_root() {
    let place = Place::new();
    let folders = Folders::under(&place.at("data"), &place.at("out"));
    let access = Access::new(&["../in".into()], &folders).expect("the root is a folder");
    assert_eq!(
        access.resolve(Path::new("../in/a.json")),
        Ok(place.at("in").join("a.json"))
    );
    for path in ["../in2/a.json", "../in2/no", "../in2/../in/a.json"] {
        let path = Path::new(path);
        assert_eq!(access.resolve(path), outside(path));
    }
}

#[cfg(unix)]
#[test]
fn a_way_through_a_link_that_leaves_is_refused() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    symlink(place.at("out"), place.at("in/away")).expect("a link");
    symlink(place.at("in/a.json"), place.at("out/back")).expect("a link");
    let access = place.limited();
    for path in ["in/away/back", "in/away/../in/a.json"] {
        let path = place.at(path);
        assert_eq!(access.resolve(&path), outside(&path));
    }
}

#[test]
fn a_missing_path_inside_is_not_found() {
    let place = Place::new();
    let access = place.limited();
    for path in ["in/no.json", "in/no/no.json"] {
        let path = place.at(path);
        assert_eq!(access.resolve(&path), Err(not_found(&path)));
    }
}

#[cfg(unix)]
#[test]
fn a_broken_link_does_not_say_what_is_outside() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    symlink(place.at("out/no.json"), place.at("in/away")).expect("a link");
    symlink("../out/no.json", place.at("in/relative")).expect("a link");
    symlink("circle", place.at("in/circle")).expect("a link");
    symlink("no.json", place.at("in/inside")).expect("a link");
    let access = place.limited();
    for path in ["in/away", "in/relative", "in/away/a.json", "in/circle"] {
        let path = place.at(path);
        assert_eq!(access.resolve(&path), outside(&path));
    }
    let path = place.at("in/inside");
    assert_eq!(access.resolve(&path), Err(not_found(&path)));
}

#[test]
fn a_path_of_very_many_parts_is_refused_quickly() {
    let place = Place::new();
    fs::create_dir(place.at("in").join("folder")).expect("a folder");
    let everywhere = Access::new(&[], &place.folders).expect("no roots");
    for access in [everywhere, place.limited()] {
        for step in ["a/", "folder/../", "./"] {
            let path = PathBuf::from(format!("in/{}a.json", step.repeat(1_000_000)));
            let began = Instant::now();
            let failure = access.resolve(&path).expect_err("no system has this path");
            assert!(began.elapsed() < Duration::from_secs(1), "{step}");
            assert_eq!(
                failure,
                Failure::said(ErrorCode::NotFound, Text::data("The path is too long"))
            );
        }
    }
}

#[test]
fn a_root_must_be_a_folder() {
    let place = Place::new();
    let refusal = |path: &Path| {
        Access::new(&[path.to_path_buf()], &place.folders).expect_err("this is no folder")
    };
    let file = place.at("in").join("a.json");
    assert_eq!(
        refusal(&file),
        Failure::said(ErrorCode::NotFound, paths::not_a_folder(shown(&file)))
    );
    let missing = place.at("no");
    assert_eq!(refusal(&missing), not_found(&missing));
}

/// With the root `in`, and without a root.
fn both(place: &Place) -> [Access; 2] {
    let everywhere = Access::new(&[], &place.folders).expect("no roots");
    [place.limited(), everywhere]
}

#[test]
fn a_new_file_inside_the_root() {
    let place = Place::new();
    let new = place.at("in").join("new.jsonl");
    for access in both(&place) {
        for path in [Path::new("in/new.jsonl"), &new] {
            assert_eq!(access.resolve_new(path), Ok(new.clone()));
        }
        // One that is there already is no error here: the user is asked first.
        let old = place.at("in").join("a.json");
        assert_eq!(access.resolve_new(&old), Ok(old));
        assert!(!new.exists());
    }
    // In the start folder itself.
    let [limited, everywhere] = both(&place);
    let name = Path::new("new.jsonl");
    assert_eq!(everywhere.resolve_new(name), Ok(place.at("new.jsonl")));
    assert_eq!(limited.resolve_new(name), outside(name));
}

#[test]
fn a_new_file_outside_the_root() {
    let place = Place::new();
    let [limited, everywhere] = both(&place);
    // The words are the same whether the folder is there, is a file, or is not
    // there.
    for path in [
        "out/new.jsonl",
        "in/../out/new.jsonl",
        "no/new.jsonl",
        "in/../no/new.jsonl",
        "out/a.json/new.jsonl",
        "out/a.json",
        "in2/new.jsonl",
        "../new.jsonl",
    ] {
        for path in [PathBuf::from(path), place.at(path)] {
            assert_eq!(limited.resolve_new(&path), outside(&path));
        }
    }
    for path in ["out/new.jsonl", "in/../out/new.jsonl"] {
        let new = place.at("out").join("new.jsonl");
        assert_eq!(everywhere.resolve_new(Path::new(path)), Ok(new));
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_a_folder_outside() {
    let place = Place::new();
    std::os::unix::fs::symlink(place.at("out"), place.at("in/link")).expect("a link");
    let [limited, everywhere] = both(&place);
    let path = Path::new("in/link/new.jsonl");
    assert_eq!(limited.resolve_new(path), outside(path));
    assert_eq!(everywhere.resolve_new(path), Ok(place.at("out/new.jsonl")));
}

#[cfg(unix)]
#[test]
fn a_link_as_the_target() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    let path = Path::new("in/link.jsonl");
    let link = place.at("in/link.jsonl");
    for (target, everywhere_leads_to) in [
        ("out/a.json", place.at("out/a.json")),
        ("out/no.json", link.clone()),
        ("out", place.at("out")),
        ("no/no.json", link.clone()),
    ] {
        for target in [place.at(target), Path::new("..").join(target)] {
            symlink(&target, &link).expect("a link");
            let [limited, everywhere] = both(&place);
            assert_eq!(limited.resolve_new(path), outside(path));
            assert_eq!(
                everywhere.resolve_new(path),
                Ok(everywhere_leads_to.clone())
            );
            fs::remove_file(&link).expect("the link goes");
        }
    }
    // Nobody knows where this one leads.
    symlink("link.jsonl", &link).expect("a link");
    assert_eq!(place.limited().resolve_new(path), outside(path));
}

#[cfg(unix)]
#[test]
fn a_link_inside_the_root_leads_to_its_file() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    symlink("a.json", place.at("in/link")).expect("a link");
    symlink("no.json", place.at("in/nowhere")).expect("a link");
    for access in both(&place) {
        let file = access.resolve_new(Path::new("in/link"));
        assert_eq!(file, Ok(place.at("in/a.json")));
        // It counts as a file that is there.
        let link = access.resolve_new(Path::new("in/nowhere"));
        assert_eq!(link, Ok(place.at("in/nowhere")));
    }
}

#[test]
fn a_name_is_needed() {
    let place = Place::new();
    for access in both(&place) {
        for path in ["in/", "in/..", "in/.", "", ".", "..", "/", "in/new\0.jsonl"] {
            let failure = access
                .resolve_new(Path::new(path))
                .expect_err("there is no name");
            assert_eq!(failure.code(), ErrorCode::NotFound, "{path:?}");
        }
    }
    #[cfg(windows)]
    for access in both(&place) {
        // The second one is a stream beside the content of a file.
        for path in ["in\\", "in/a.json:b"] {
            let failure = access.resolve_new(Path::new(path)).expect_err("no name");
            assert_eq!(failure.code(), ErrorCode::NotFound, "{path:?}");
        }
    }
}

#[test]
fn a_name_that_windows_cannot_have_is_refused() {
    let place = Place::new();
    let access =
        |name: &str| both(&place).map(|access| access.resolve_new(&Path::new("in").join(name)));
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
        for refused in access(name) {
            assert_eq!(refused, Err(refusal.clone()), "{name:?}");
        }
    }
    for name in [
        "CONSOLE", "CONIN", "CONIN$1", "con1", "a.con", "COM", "COM0", "COM10", "lpt.json", "nul_",
        ".nul", " a", ".a",
    ] {
        for new in access(name) {
            assert_eq!(new, Ok(place.at("in").join(name)), "{name:?}");
        }
    }
}

#[test]
fn a_folder_that_is_not_there() {
    let place = Place::new();
    for access in both(&place) {
        for folder in ["in/no", "in/a.json"] {
            let path = Path::new(folder).join("new.jsonl");
            let failure = access.resolve_new(&path).expect_err("no such folder");
            assert_eq!(failure.code(), ErrorCode::NotFound);
            assert_eq!(failure.message(), paths::not_a_folder(folder).as_str());
        }
        assert!(!place.at("in").join("no").exists());
    }
}

#[test]
fn a_new_path_that_is_too_long() {
    let place = Place::new();
    for access in both(&place) {
        let path = PathBuf::from(format!("in/{}new.jsonl", "./".repeat(1_000_000)));
        let failure = access.resolve_new(&path).expect_err("no system has it");
        assert_eq!(
            failure,
            Failure::said(ErrorCode::NotFound, Text::data("The path is too long"))
        );
    }
}

#[cfg(unix)]
#[test]
fn what_lies_behind_a_linked_folder_of_copies_is_not_allowed() {
    let place = Place::new();
    let copies = place.folders.copies.clone();
    fs::create_dir_all(copies.parent().expect("the cache")).expect("a folder");
    std::os::unix::fs::symlink(place.at("out"), &copies).expect("a link");
    // The link is made after the start, and is there before.
    let before = place.folders.clone();
    let after = Folders::under(&place.at("data"), &place.path);
    for folders in [before, after] {
        let access = Access::new(&[place.at("in")], &folders).expect("the root is a folder");
        for path in [
            copies.join("a.json"),
            place.at("out/a.json"),
            copies.clone(),
        ] {
            assert_eq!(access.resolve(&path), outside(&path));
        }
        let new = copies.join("new.json");
        assert_eq!(access.resolve_new(&new), outside(&new));
        let inside = place.at("in").join("a.json");
        assert_eq!(access.resolve(&inside), Ok(inside));
    }
    // A root that is there by the wish of the user counts as ever.
    let folders = Folders::under(&place.at("data"), &place.path);
    let access = Access::new(&[place.at("out")], &folders).expect("the root is a folder");
    assert_eq!(
        access.resolve(&copies.join("a.json")),
        Ok(place.at("out/a.json"))
    );
}
