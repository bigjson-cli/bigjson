//! Which files a manifest, a folder or a list of paths names (design spec,
//! section 13, "Several files at once"). All functions here block.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use bigjson_core::limits::{SOURCE_FILES_MAX, SOURCE_LIST_MAX_BYTES};
use serde_json::Value;

use bigjson_text::paths;

use crate::browse::{Browser, path_failure, shown_path};
use crate::cli::{Input, Source, Sources};
use crate::failure::Failure;
use crate::protocol::{ErrorCode, FileKind};
use crate::saved_sessions::Origin;

const BYTE_ORDER_MARK: &[u8] = b"\xef\xbb\xbf";

/// What to do at the start, one after the other.
#[derive(Debug)]
pub(crate) enum Step {
    Open {
        path: PathBuf,
        /// `None`: the file itself tells.
        kind: Option<FileKind>,
        /// A plain argument. For a folder, the dialog opens there.
        is_plain: bool,
        /// What names it, for the session. Full paths.
        origin: Origin,
    },
    /// The data of standard input.
    Data,
    /// Something that names files cannot be used, or a part of it.
    Failed(Failure),
}

/// What the command line names.
#[derive(Debug)]
pub(crate) struct Found {
    pub steps: Vec<Step>,
    /// More than [`SOURCE_FILES_MAX`] files are named: the others are not in the
    /// steps.
    pub is_cut: bool,
}

/// Follows the sources in their order, up to the first [`SOURCE_FILES_MAX`] files.
/// `kind` is that of `--as`, and `input` is read only for a list of paths.
pub(crate) fn steps(
    sources: &Sources,
    kind: Option<FileKind>,
    browser: &Browser,
    start: &Path,
    input: &mut dyn Read,
) -> Found {
    let mut steps = Steps {
        list: Vec::new(),
        names: Names::new(browser, start),
        kind,
    };
    for source in &sources.list {
        let (named, origin) = match source {
            Source::File(path) => {
                // A folder is for the file dialog, and is no file.
                if steps.names.is_folder(path) || steps.names.take(path) != Take::Out {
                    steps.list.push(Step::Open {
                        path: path.clone(),
                        kind,
                        is_plain: true,
                        origin: Origin::Named,
                    });
                }
                continue;
            }
            Source::Input(Input::Data) => {
                steps.list.push(Step::Data);
                continue;
            }
            Source::Folder(path) => {
                let origin = Origin::Folder(full(path, browser, start));
                let read = browser.json_files(path, sources.recursive, &mut |file| {
                    let named = file.map(|path| Named { path, kind: None });
                    steps.add(named, &origin);
                    // What comes after the first file that is left out changes nothing.
                    if steps.names.is_cut {
                        ControlFlow::Break(())
                    } else {
                        ControlFlow::Continue(())
                    }
                });
                if let Err(failure) = read {
                    steps.list.push(Step::Failed(failure));
                }
                continue;
            }
            Source::Manifest(path) => (
                manifest(path, browser, start),
                Origin::Manifest(full(path, browser, start)),
            ),
            Source::Input(Input::Paths) => (list(input, b'\n'), Origin::Named),
            Source::Input(Input::Paths0) => (list(input, 0), Origin::Named),
        };
        match named {
            Ok(named) => named
                .into_iter()
                .for_each(|named| steps.add(Ok(named), &origin)),
            Err(failure) => steps.list.push(Step::Failed(failure)),
        }
    }
    Found {
        is_cut: steps.names.is_cut,
        steps: steps.list,
    }
}

/// Where a manifest or a folder lies. One that cannot be used is known by its name.
fn full(path: &Path, browser: &Browser, start: &Path) -> PathBuf {
    let real = browser.access().resolve(path);
    real.unwrap_or_else(|_| start.join(path))
}

struct Steps<'a> {
    list: Vec<Step>,
    names: Names<'a>,
    /// That of `--as`.
    kind: Option<FileKind>,
}

impl Steps<'_> {
    /// Adds a file that is not a plain argument, unless it was named before or is
    /// one too many.
    fn add(&mut self, named: Result<Named, Failure>, origin: &Origin) {
        match named {
            // Nothing is asked about the names that come after the cut.
            Ok(named) if !self.names.is_cut && self.names.take(&named.path) == Take::New => {
                self.list.push(Step::Open {
                    path: named.path,
                    kind: named.kind.or(self.kind),
                    is_plain: false,
                    origin: origin.clone(),
                });
            }
            Ok(_) => {}
            Err(failure) => self.list.push(Step::Failed(failure)),
        }
    }
}

/// A file that a source names.
#[derive(Debug, PartialEq, Eq)]
struct Named {
    path: PathBuf,
    /// The `as` of its entry.
    kind: Option<FileKind>,
}

/// The files that open, by their names: at most [`SOURCE_FILES_MAX`].
struct Names<'a> {
    browser: &'a Browser,
    start: &'a Path,
    /// As they were given, so that a long list of the same names is no work.
    given: HashSet<PathBuf>,
    /// One for each file.
    real: HashSet<PathBuf>,
    /// A further file was named.
    is_cut: bool,
}

/// What a name stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Take {
    /// A file that was not named yet, also not under another name.
    New,
    /// One that was.
    Again,
    /// One that is left out.
    Out,
}

impl<'a> Names<'a> {
    fn new(browser: &'a Browser, start: &'a Path) -> Self {
        Self {
            browser,
            start,
            given: HashSet::new(),
            real: HashSet::new(),
            is_cut: false,
        }
    }

    fn is_folder(&self, path: &Path) -> bool {
        let real = self.browser.access().resolve(&self.start.join(path));
        real.is_ok_and(|real| real.is_dir())
    }

    /// Takes the file, if it is not one too many.
    fn take(&mut self, path: &Path) -> Take {
        let given = self.start.join(path);
        if self.given.contains(&given) {
            return Take::Again;
        }
        // One that is not there, or not allowed, is known by its name.
        let real = self.browser.access().resolve(&given);
        let real = real.unwrap_or_else(|_| given.clone());
        let is_new = !self.real.contains(&real);
        if is_new {
            if self.real.len() == SOURCE_FILES_MAX {
                self.is_cut = true;
                return Take::Out;
            }
            self.real.insert(real);
        }
        self.given.insert(given);
        if is_new { Take::New } else { Take::Again }
    }
}

/// Reads to the end, but no more than the limit.
///
/// # Errors
///
/// The reason as a part of a sentence.
fn read_short(from: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read = from.take(SOURCE_LIST_MAX_BYTES + 1).read_to_end(&mut bytes);
    read.map_err(|error| error.to_string())?;
    if bytes.len() as u64 > SOURCE_LIST_MAX_BYTES {
        return Err(paths::list_too_large(SOURCE_LIST_MAX_BYTES).into());
    }
    if bytes.starts_with(BYTE_ORDER_MARK) {
        bytes.drain(..BYTE_ORDER_MARK.len());
    }
    Ok(bytes)
}

// ---------------------------------------------------------------- a manifest

fn manifest(path: &Path, browser: &Browser, start: &Path) -> Result<Vec<Named>, Failure> {
    let real = browser.access().resolve(path)?;
    let wrong = |reason: String| {
        Failure::said(
            ErrorCode::ReadFailed,
            paths::not_a_manifest(shown_path(path), reason),
        )
    };
    // Asked before opening: opening a pipe waits for its writer.
    if !real.is_file() {
        return Err(wrong(paths::NOT_A_FILE.to_string()));
    }
    let file = File::open(&real).map_err(|error| path_failure(path, error))?;
    let bytes = read_short(file).map_err(wrong)?;
    // The folder as it was named: a link to a manifest stands for one there.
    let given = start.join(path);
    let folder = given.parent().unwrap_or(start);
    read_manifest(&bytes, folder).map_err(wrong)
}

/// # Errors
///
/// The reason as a part of a sentence.
fn read_manifest(text: &[u8], folder: &Path) -> Result<Vec<Named>, String> {
    let text = std::str::from_utf8(text).map_err(|_| paths::NOT_UTF8.to_string())?;
    let entries: Value =
        serde_json::from_str(text).map_err(|error| String::from(paths::not_json(error)))?;
    let Value::Array(entries) = entries else {
        return Err(paths::NOT_AN_ARRAY.to_string());
    };
    if entries.is_empty() {
        return Err(paths::NAMES_NO_FILES.to_string());
    }
    let named = entries.iter().zip(1_usize..).map(|(entry, number)| {
        let (path, kind) =
            read_entry(entry).ok_or_else(|| String::from(paths::bad_entry(number as u64)))?;
        Ok(Named {
            path: folder.join(path),
            kind,
        })
    });
    named.collect()
}

fn read_entry(entry: &Value) -> Option<(&str, Option<FileKind>)> {
    let (path, kind) = match entry {
        Value::String(path) => (path.as_str(), None),
        Value::Object(fields) => {
            let mut kind = None;
            for (name, value) in fields {
                match name.as_str() {
                    "path" => {}
                    "as" => {
                        kind = Some(match value.as_str()? {
                            "json" => FileKind::Json,
                            "jsonl" => FileKind::Jsonl,
                            _ => return None,
                        });
                    }
                    // A misspelled `as` would do nothing, and nobody would know.
                    _ => return None,
                }
            }
            (fields.get("path")?.as_str()?, kind)
        }
        _ => return None,
    };
    (!path.is_empty()).then_some((path, kind))
}

// ------------------------------------------------------------ a list of paths

fn list(input: &mut dyn Read, end: u8) -> Result<Vec<Named>, Failure> {
    let paths = read_short(input).and_then(|bytes| read_list(&bytes, end));
    let paths =
        paths.map_err(|reason| Failure::said(ErrorCode::ReadFailed, paths::not_a_list(reason)))?;
    let named = paths.into_iter().map(|path| Named { path, kind: None });
    Ok(named.collect())
}

/// `end` is the byte after each path. Before a line end, `\r` belongs to it.
///
/// # Errors
///
/// The reason as a part of a sentence.
fn read_list(bytes: &[u8], end: u8) -> Result<Vec<PathBuf>, String> {
    let is_lines = end == b'\n';
    let paths = bytes
        .split(|&byte| byte == end)
        .map(|path| match path.strip_suffix(b"\r") {
            Some(path) if is_lines => path,
            _ => path,
        })
        .filter(|path| !(path.is_empty() || is_lines && path.trim_ascii().is_empty()))
        .map(|path| path_of(path).ok_or_else(|| paths::NOT_UTF8.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    if paths.is_empty() {
        return Err(paths::NAMES_NO_FILES.to_string());
    }
    Ok(paths)
}

/// A path can be any bytes there.
#[cfg(unix)]
#[expect(clippy::unnecessary_wraps, reason = "on Windows it can fail")]
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(std::ffi::OsStr::from_bytes(bytes).into())
}

#[cfg(not(unix))]
fn path_of(bytes: &[u8]) -> Option<PathBuf> {
    std::str::from_utf8(bytes).ok().map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;

    fn named(text: &str) -> Result<Vec<Named>, String> {
        read_short(text.as_bytes()).and_then(|bytes| read_manifest(&bytes, Path::new("base")))
    }

    #[test]
    fn a_manifest_names_paths_and_kinds() {
        let text = "\u{feff} [\"a.json\", {\"path\": \"logs/b.log\", \"as\": \"jsonl\"},\n\
                    {\"as\": \"json\", \"path\": \"c\"}, {\"path\": \"d\"}]\r\n";
        let entry = |path: &str, kind| Named {
            path: Path::new("base").join(path),
            kind,
        };
        assert_eq!(
            named(text).expect("a manifest"),
            [
                entry("a.json", None),
                entry("logs/b.log", Some(FileKind::Jsonl)),
                entry("c", Some(FileKind::Json)),
                entry("d", None),
            ]
        );
        let full = std::env::temp_dir().join("x.json");
        let text = serde_json::to_string(&[&full]).expect("JSON");
        assert_eq!(named(&text).expect("a manifest")[0].path, full);
    }

    #[test]
    fn a_wrong_manifest_says_what_is_wrong() {
        // What the reader of JSON says begins inside the message, so its end is cut off.
        let not_json = |error: &str| {
            let reason = paths::not_json(error).to_string();
            reason.trim_end_matches(')').to_owned()
        };
        for (text, reason) in [
            ("", not_json("EOF")),
            ("a.json\nb.json\n", not_json("expected value at line 1")),
            ("[\"a\"] x", not_json("trailing characters")),
            ("{\"files\": [\"a\"]}", paths::NOT_AN_ARRAY.to_string()),
            ("\"a.json\"", paths::NOT_AN_ARRAY.to_string()),
            ("[]", paths::NAMES_NO_FILES.to_string()),
        ] {
            let found = named(text).expect_err(text);
            assert!(found.starts_with(&reason), "{text}: {found}");
        }
        for entry in [
            "1",
            "null",
            "[\"a\"]",
            "\"\"",
            "{}",
            "{\"path\": 1}",
            "{\"path\": \"\"}",
            "{\"as\": \"json\"}",
            "{\"path\": \"a\", \"as\": \"csv\"}",
            "{\"path\": \"a\", \"as\": null}",
            "{\"path\": \"a\", \"As\": \"json\"}",
        ] {
            let found = named(&format!("[\"a\", {entry}]")).expect_err(entry);
            assert_eq!(found, paths::bad_entry(2).as_str(), "{entry}");
        }
        let wide: Vec<u8> = "[\"a\"]"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        let wide = [&b"\xff\xfe"[..], &wide].concat();
        let found = read_manifest(&wide, Path::new("base"));
        assert_eq!(found, Err(paths::NOT_UTF8.to_string()));
    }

    fn paths(bytes: &[u8], end: u8) -> Vec<String> {
        let bytes = read_short(bytes).expect("it is short");
        let paths = read_list(&bytes, end).expect("a list");
        let paths = paths.iter().map(|path| path.to_str().expect("text"));
        paths.map(str::to_owned).collect()
    }

    #[test]
    fn a_list_has_one_path_on_each_line() {
        let text = b"\xef\xbb\xbfa.json\n\n b c.jsonl \r\n  \t\r\n\r\n#d.json\n./e\r";
        assert_eq!(
            paths(text, b'\n'),
            ["a.json", " b c.jsonl ", "#d.json", "./e"]
        );
        for nothing in [&b""[..], b"\n", b"\r\n \n"] {
            let found = read_list(nothing, b'\n');
            assert_eq!(found, Err(paths::NAMES_NO_FILES.to_string()));
        }
    }

    #[test]
    fn a_list_with_zero_bytes_keeps_line_ends() {
        assert_eq!(paths(b"a\nb\0c\r\0\0 \0d", 0), ["a\nb", "c\r", " ", "d"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_path_need_not_be_text() {
        use std::os::unix::ffi::OsStrExt;
        let found = read_list(b"a\xff.json\n", b'\n').expect("a list");
        assert_eq!(found[0].as_os_str().as_bytes(), b"a\xff.json");
    }

    /// One that never ends is not read further than needed.
    #[test]
    fn a_long_list_is_refused() {
        let limit = SOURCE_LIST_MAX_BYTES;
        let read = |bytes| read_short(io::repeat(b'a').take(bytes)).map(|read| read.len() as u64);
        assert_eq!(read(limit), Ok(limit));
        let too_large = "it is larger than 4.2 MB".to_owned();
        assert_eq!(read(limit + 1), Err(too_large.clone()));
        let endless = read_short(io::repeat(b'a'));
        assert_eq!(endless, Err(too_large));
    }
}
