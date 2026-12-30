//! Listing folders, completing paths, and recent files.

use std::fs;
use std::path::{MAIN_SEPARATOR, Path, PathBuf};

use bigjson::browse::{Access, Browser};
use bigjson::folders::Folders;
use bigjson::protocol::{ErrorCode, FsComplete, FsKind, FsList, FsListAnswer};
use bigjson_text::paths;
use tempfile::TempDir;

/// An empty start folder. The files of bigjson lie outside it.
struct Place {
    _data: TempDir,
    _start: TempDir,
    start: PathBuf,
    folders: Folders,
}

impl Place {
    fn new() -> Self {
        let data = tempfile::tempdir().expect("a temporary folder");
        let start = tempfile::tempdir().expect("a temporary folder");
        let folders = Folders::under(data.path(), start.path());
        Self {
            _data: data,
            _start: start,
            start: folders.start.clone(),
            folders,
        }
    }

    fn file(&self, path: &str) -> PathBuf {
        let path = self.start.join(path);
        fs::write(&path, "{}").expect("a file");
        path
    }

    fn folder(&self, path: &str) -> PathBuf {
        let path = self.start.join(path);
        fs::create_dir_all(&path).expect("a folder");
        path
    }

    fn browser(&self, roots: &[PathBuf]) -> Browser {
        let access = Access::new(roots, &self.folders).expect("the roots are folders");
        Browser::new(self.folders.clone(), access)
    }
}

/// On Windows the canonical form has a prefix that is not shown.
fn shown(path: &Path) -> String {
    let text = path.to_str().expect("test paths are UTF-8");
    text.strip_prefix(r"\\?\").unwrap_or(text).to_owned()
}

fn list(browser: &Browser, path: &Path, all: bool) -> FsListAnswer {
    let path = shown(path);
    browser
        .list(&FsList { path, all })
        .expect("the folder can be listed")
}

fn names(answer: &FsListAnswer) -> Vec<&str> {
    answer
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .collect()
}

fn complete(browser: &Browser, prefix: String) -> Vec<String> {
    browser.complete(&FsComplete { prefix }).paths
}

/// `path` with a separator and `rest` after it.
fn below(path: &Path, rest: &str) -> String {
    format!("{}{MAIN_SEPARATOR}{rest}", shown(path))
}

fn mixed() -> Place {
    let place = Place::new();
    for name in ["b.json", "A.jsonl", "note.txt"] {
        place.file(name);
    }
    place.folder("z");
    place
}

#[test]
fn folders_come_first_then_names() {
    let place = mixed();
    let answer = list(&place.browser(&[]), &place.start, false);
    assert_eq!(names(&answer), ["z", "A.jsonl", "b.json"]);
    assert_eq!(answer.path, shown(&place.start));
    assert_eq!(answer.parent, place.start.parent().map(shown));
    assert!(!answer.cut);

    let [folder, file, _] = answer.entries.as_slice() else {
        panic!("three entries");
    };
    assert_eq!((folder.kind, folder.size), (FsKind::Folder, None));
    assert_eq!((file.kind, file.size), (FsKind::File, Some(2)));
    let time = fs::metadata(place.start.join("A.jsonl"))
        .and_then(|facts| facts.modified())
        .expect("the file has a time")
        .duration_since(std::time::UNIX_EPOCH)
        .expect("it is after 1970");
    assert_eq!(file.mtime, i64::try_from(time.as_millis()).ok());
}

#[test]
fn all_shows_every_file() {
    let place = mixed();
    let answer = list(&place.browser(&[]), &place.start, true);
    assert_eq!(names(&answer), ["z", "A.jsonl", "b.json", "note.txt"]);
}

#[test]
fn the_three_extensions_in_any_case() {
    let place = Place::new();
    for name in ["a.JSON", "b.NdJson", "c.jsonl", "d.json5"] {
        place.file(name);
    }
    let answer = list(&place.browser(&[]), &place.start, false);
    assert_eq!(names(&answer), ["a.JSON", "b.NdJson", "c.jsonl"]);
}

#[test]
fn an_empty_path_is_the_start_folder() {
    let place = mixed();
    place.file("z/in.json");
    let empty = Path::new("");
    let answer = list(&place.browser(&[]), empty, false);
    assert_eq!(names(&answer), ["z", "A.jsonl", "b.json"]);

    let root = place.start.join("z");
    let answer = list(&place.browser(&[root]), empty, false);
    assert_eq!(names(&answer), ["in.json"]);
}

#[test]
fn the_parent_stops_at_a_root() {
    let place = Place::new();
    let root = place.folder("root");
    let inner = place.folder("root/inner");
    let browser = place.browser(std::slice::from_ref(&root));
    assert_eq!(list(&browser, &root, false).parent, None);
    assert_eq!(list(&browser, &inner, false).parent, Some(shown(&root)));
}

#[test]
fn ten_thousand_entries_at_most() {
    let place = Place::new();
    for number in 0..10_001 {
        fs::File::create(place.start.join(format!("{number:05}.json"))).expect("a file");
    }
    let browser = place.browser(&[]);
    let answer = list(&browser, &place.start, false);
    assert_eq!(answer.entries.len(), 10_000);
    assert!(answer.cut);
    assert_eq!(answer.entries[9_999].name, "09999.json");

    fs::remove_file(place.start.join("00000.json")).expect("the file is there");
    let answer = list(&browser, &place.start, false);
    assert_eq!(answer.entries.len(), 10_000);
    assert!(!answer.cut);
}

#[cfg(unix)]
#[test]
fn a_broken_link_is_listed_without_size() {
    let place = Place::new();
    std::os::unix::fs::symlink("nothing", place.start.join("link")).expect("a link");
    let link = bigjson::protocol::FsEntry {
        name: "link".to_owned(),
        kind: FsKind::File,
        size: None,
        mtime: None,
    };
    for roots in [vec![], vec![place.start.clone()]] {
        let answer = list(&place.browser(&roots), &place.start, true);
        assert_eq!(answer.entries, std::slice::from_ref(&link));
    }
}

#[test]
fn a_file_is_not_a_folder() {
    let place = mixed();
    let path = shown(&place.start.join("b.json"));
    let failure = place
        .browser(&[])
        .list(&FsList {
            path: path.clone(),
            all: false,
        })
        .expect_err("a file cannot be listed");
    assert_eq!(failure.code(), ErrorCode::NotFound);
    assert_eq!(failure.message(), paths::not_a_folder(&path).as_str());
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_out_is_not_shown() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    let root = place.folder("root");
    let secret = place.file("secret.json");
    symlink(&secret, root.join("there.json")).expect("a link");
    symlink(place.start.join("no.json"), root.join("missing.json")).expect("a link");
    symlink(&place.start, root.join("folder")).expect("a link");
    let browser = place.browser(std::slice::from_ref(&root));
    assert!(list(&browser, &root, true).entries.is_empty());
    assert!(complete(&browser, below(&root, "")).is_empty());
}

#[test]
fn completion_ends_folders_with_a_separator() {
    let place = Place::new();
    place.folder("data");
    place.file("d.json");
    place.file("other.json");
    let browser = place.browser(&[]);
    let expected = [
        below(&place.start, &format!("data{MAIN_SEPARATOR}")),
        below(&place.start, "d.json"),
    ];
    assert_eq!(complete(&browser, below(&place.start, "d")), expected);
    // A relative path starts at the start folder, and case does not matter.
    assert_eq!(complete(&browser, "D".to_owned()), expected);
}

#[test]
fn completion_gives_twenty_at_most() {
    let place = Place::new();
    for number in 0..30 {
        place.file(&format!("a{number:02}.json"));
    }
    let paths = complete(&place.browser(&[]), below(&place.start, "a"));
    assert_eq!(paths.len(), 20);
    assert_eq!(paths[19], below(&place.start, "a19.json"));
}

#[test]
fn completion_shows_nothing_outside() {
    let place = mixed();
    let root = place.folder("z");
    let browser = place.browser(&[root]);
    assert!(complete(&browser, below(&place.start, "")).is_empty());
    assert!(complete(&browser, below(&place.start, "b")).is_empty());
    assert!(complete(&browser, below(&place.start.join("no"), "b")).is_empty());
}

#[test]
fn completion_does_not_say_what_is_outside() {
    let place = Place::new();
    let root = place.folder("root");
    place.file("root/a.json");
    place.folder("out/folder");
    place.file("out/file");
    let browser = place.browser(&[root]);
    for name in ["folder", "file", "no"] {
        let prefix = format!("out/{name}/../../root/a");
        assert!(complete(&browser, prefix).is_empty(), "{name}");
    }
    assert_eq!(complete(&browser, "root/a".to_owned()).len(), 1);
}

#[test]
fn hidden_names_are_completed_when_asked_for() {
    let place = Place::new();
    place.folder(".x");
    place.folder("a");
    let browser = place.browser(&[]);
    let folder = |name: &str| below(&place.start, &format!("{name}{MAIN_SEPARATOR}"));
    assert_eq!(complete(&browser, below(&place.start, "")), [folder("a")]);
    assert_eq!(complete(&browser, below(&place.start, ".")), [folder(".x")]);
}

#[test]
fn recent_files_keep_their_order() {
    let place = Place::new();
    let root = place.folder("root");
    let gone = place.file("root/gone.json");
    let there = place.file("root/a.json");
    let outside = place.file("outside.json");
    fs::remove_file(&gone).expect("the file is there");

    let answer = place
        .browser(&[root])
        .recent(&[gone.clone(), outside, there.clone()]);
    let [first, second] = answer.files.as_slice() else {
        panic!("two files: {:?}", answer.files);
    };
    assert_eq!(
        (&first.path, first.name.as_str()),
        (&shown(&gone), "gone.json")
    );
    assert_eq!((first.size, first.mtime), (None, None));
    assert_eq!(
        (&second.path, second.name.as_str()),
        (&shown(&there), "a.json")
    );
    assert_eq!(second.size, Some(2));
    assert!(second.mtime.is_some());
}
