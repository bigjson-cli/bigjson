//! Which paths may be used: `--root`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use bigjson::browse::Access;
use bigjson::failure::Failure;
use bigjson::folders::Folders;
use bigjson::protocol::ErrorCode;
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
    Err(Failure::new(
        ErrorCode::OutsideRoot,
        format!("{path} is outside the folders given with --root"),
    ))
}

fn not_found(path: &Path) -> Failure {
    Failure::new(ErrorCode::NotFound, format!("No file at {}", shown(path)))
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
                Failure::new(ErrorCode::NotFound, "The path is too long")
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
        Failure::new(
            ErrorCode::NotFound,
            format!("{} is not a folder", shown(&file))
        )
    );
    let missing = place.at("no");
    assert_eq!(refusal(&missing), not_found(&missing));
}
