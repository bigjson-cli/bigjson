//! Finding the place of a dropped file.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bigjson::browse::{Access, Browser};
use bigjson::folders::Folders;
use bigjson::protocol::{FsLocate, FsLocateAnswer};
use bigjson_core::limits::IDENTITY_PART_BYTES;
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const NAME: &str = "dropped.jsonl";
const CONTENT: &[u8] = b"{\"a\":1}\n{\"a\":2}\n";

/// The time of the file, with a part below a millisecond that a browser does
/// not report.
const TIME: Duration = Duration::from_nanos(1_780_000_000_123_456_700);
const TIME_IN_BROWSER: i64 = 1_780_000_000_123;

/// The start folder `start`, and other folders beside it.
struct Place {
    _folder: TempDir,
    path: PathBuf,
    folders: Folders,
}

impl Place {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let path = fs::canonicalize(folder.path()).expect("it exists");
        fs::create_dir(path.join("start")).expect("a folder");
        let folders = Folders::under(&path.join("data"), &path.join("start"));
        Self {
            _folder: folder,
            path,
            folders,
        }
    }

    /// Writes the dropped file into a folder.
    fn put(&self, folder: &str, content: &[u8]) -> PathBuf {
        let folder = self.path.join(folder);
        fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join(NAME);
        fs::write(&path, content).expect("a file");
        File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(SystemTime::UNIX_EPOCH + TIME))
            .expect("a time");
        path
    }

    fn locate(&self, request: &FsLocate, near: &[PathBuf]) -> FsLocateAnswer {
        self.locate_in(&[], request, near)
    }

    fn locate_in(&self, roots: &[PathBuf], request: &FsLocate, near: &[PathBuf]) -> FsLocateAnswer {
        let access = Access::new(roots, &self.folders).expect("the roots are folders");
        Browser::new(self.folders.clone(), access).locate(request, near)
    }
}

fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What a page sends for a file with this content.
fn dropped(content: &[u8]) -> FsLocate {
    let part = usize::try_from(IDENTITY_PART_BYTES)
        .expect("a small number")
        .min(content.len());
    FsLocate {
        name: NAME.to_owned(),
        size: content.len() as u64,
        mtime: TIME_IN_BROWSER,
        head: Some(hash(&content[..part])),
        tail: Some(hash(&content[content.len() - part..])),
    }
}

fn without_hashes() -> FsLocate {
    FsLocate {
        head: None,
        tail: None,
        ..dropped(CONTENT)
    }
}

fn paths(answer: &FsLocateAnswer) -> Vec<&str> {
    answer
        .matches
        .iter()
        .map(|found| found.path.as_str())
        .collect()
}

/// On Windows the canonical form has a prefix that is not shown.
fn shown(path: &Path) -> &str {
    let text = path.to_str().expect("test paths are UTF-8");
    text.strip_prefix(r"\\?\").unwrap_or(text)
}

#[test]
fn found_by_hashes_is_sure() {
    let place = Place::new();
    let file = place.put("near", CONTENT);
    let near = [place.path.join("near").join("other.json")];
    let answer = place.locate(&dropped(CONTENT), &near);
    assert_eq!(paths(&answer), [shown(&file)]);
    assert!(answer.sure);
}

#[test]
fn without_hashes_it_is_not_sure() {
    let place = Place::new();
    let file = place.put("near", CONTENT);
    let near = [place.path.join("near").join("other.json")];
    let answer = place.locate(&without_hashes(), &near);
    assert_eq!(paths(&answer), [shown(&file)]);
    assert!(!answer.sure);
}

#[test]
fn another_content_is_no_match() {
    let place = Place::new();
    let mut other = CONTENT.to_vec();
    other[5] = b'9';
    place.put("start", &other);
    assert!(paths(&place.locate(&dropped(CONTENT), &[])).is_empty());
    // It is the content alone that differs.
    assert_eq!(paths(&place.locate(&without_hashes(), &[])).len(), 1);
}

#[test]
fn another_name_size_or_time_is_no_match() {
    let place = Place::new();
    place.put("start", CONTENT);
    let right = without_hashes();
    for wrong in [
        FsLocate {
            name: "other.jsonl".to_owned(),
            ..right.clone()
        },
        FsLocate {
            size: right.size + 1,
            ..right.clone()
        },
        FsLocate {
            mtime: right.mtime + 1,
            ..right.clone()
        },
    ] {
        assert!(paths(&place.locate(&wrong, &[])).is_empty(), "{wrong:?}");
    }
}

#[test]
fn large_files_are_compared_at_both_ends() {
    let place = Place::new();
    let content = vec![b'1'; 200_000];
    let file = place.put("start", &content);
    let request = dropped(&content);
    assert_eq!(paths(&place.locate(&request, &[])), [shown(&file)]);

    for at in [0, content.len() - 1] {
        let mut other = content.clone();
        other[at] = b'2';
        place.put("start", &other);
        assert!(paths(&place.locate(&request, &[])).is_empty());
    }
}

#[test]
fn two_equal_files_are_both_named() {
    let place = Place::new();
    let near = place.put("near", CONTENT);
    let below = place.put("start/a", CONTENT);
    let answer = place.locate(&dropped(CONTENT), std::slice::from_ref(&near));
    assert_eq!(paths(&answer), [shown(&near), shown(&below)]);
    assert!(answer.sure);
}

#[test]
fn a_path_is_named_once() {
    let place = Place::new();
    let file = place.put("start/a", CONTENT);
    let answer = place.locate(&dropped(CONTENT), std::slice::from_ref(&file));
    assert_eq!(paths(&answer), [shown(&file)]);
}

#[test]
fn the_depth_is_counted() {
    let mut place = Place::new();
    let start = place.put("start/2/3/4", CONTENT);
    place.put("start/2/3/4/5", CONTENT);
    let user = place.put("user/2/3", CONTENT);
    place.put("user/2/3/4", CONTENT);
    place.folders.user = vec![place.path.join("user")];
    let answer = place.locate(&dropped(CONTENT), &[]);
    assert_eq!(paths(&answer), [shown(&start), shown(&user)]);
}

#[test]
fn downloads_is_searched() {
    let mut place = Place::new();
    let file = place.put("Downloads", CONTENT);
    place.folders.user = vec![place.path.join("Downloads")];
    let answer = place.locate(&dropped(CONTENT), &[]);
    assert_eq!(paths(&answer), [shown(&file)]);
    assert!(answer.sure);
}

#[test]
fn roots_limit_the_search() {
    let mut place = Place::new();
    let near = place.put("near", CONTENT);
    place.put("start", CONTENT);
    place.put("user", CONTENT);
    let inside = place.path.join("start").join("root");
    fs::create_dir(&inside).expect("a folder");
    place.folders.user = vec![place.path.join("user")];
    let near = [near];
    let roots = [inside];
    let answer = place.locate_in(&roots, &dropped(CONTENT), &near);
    assert!(paths(&answer).is_empty());

    // A root below the start folder is searched, although the start folder
    // itself is not allowed.
    let file = place.put("start/root", CONTENT);
    let answer = place.locate_in(&roots, &dropped(CONTENT), &near);
    assert_eq!(paths(&answer), [shown(&file)]);
}

#[cfg(unix)]
#[test]
fn a_link_does_not_lead_the_search_out() {
    use std::os::unix::fs::symlink;

    let place = Place::new();
    let file = place.put("out", CONTENT);
    let root = place.path.join("start");
    symlink(&file, root.join(NAME)).expect("a link");
    symlink(place.path.join("out"), root.join("folder")).expect("a link");
    let answer = place.locate_in(&[root], &dropped(CONTENT), &[]);
    assert!(paths(&answer).is_empty());
}
