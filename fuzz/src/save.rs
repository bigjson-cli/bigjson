//! `save`: the changes of `changes` written into a file, which is then opened anew.
//!
//! The files lie in the folder for temporary files, each run in one of its own, and
//! `cargo xtask fuzz` chooses one in memory. Nothing stays there.

use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use bigjson_core::cancel::Cancel;
use bigjson_core::container::Container;
use bigjson_core::jsonl::Lines;
use bigjson_core::kind::FileKind;
use bigjson_core::save::{NewContent, SaveHow, SaveStep, SaveWatch, save as in_place, save_as};
use bigjson_core::source::{SourceFile, first_record_offset};

use crate::changes::held;
use crate::model::Id;
use crate::pieces::records;
use crate::play::{Checked, Play, ensure};

/// A sentence of the oracle, beside those of `changes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Save {
    /// The new file, opened anew, has exactly the records of the model.
    Records,
    /// It has the bytes that the changes make of the old one.
    Bytes,
    /// Nothing else is left in the folder.
    Left,
    /// The place of each old record in the new file is told.
    Places,
    /// And that of each new record.
    New,
    /// The lines that were counted on the way are those of the file.
    Lines,
}

pub fn save(data: &[u8]) {
    save_with(data, None, false);
}

/// `is_strict`: as for `changes`.
pub fn save_with(data: &[u8], fault: Option<Save>, is_strict: bool) {
    held(data, None, is_strict, |play| {
        play.make_all()?;
        written(play, fault)
    });
}

/// A folder that goes with its last file.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bigjson-fuzz-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).expect("a folder is made");
        Self(path.canonicalize().expect("it is there"))
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.0).expect("the folder is read");
        let name = |entry: io::Result<fs::DirEntry>| entry.expect("an entry").file_name();
        let mut names: Vec<String> = entries
            .map(|entry| name(entry).to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The clock of the file system is not waited for: nobody else writes here.
struct Hurry;

impl SaveWatch for Hurry {
    fn before(&self, _step: SaveStep) -> io::Result<()> {
        Ok(())
    }

    fn wait(&self, _time: Duration) {}
}

fn written(play: &Play, fault: Option<Save>) -> Checked {
    let input = play.input();
    let (kind, old) = (input.kind, &input.file);
    let folder = Folder::new();
    let path = folder.0.join("a.json");
    fs::write(&path, old).expect("the file is written");
    let source = SourceFile::open(&path).expect("the file opens");
    let overlay = play.overlay();
    let first = first_record_offset(&source).expect("it was opened before");
    let wanted = play.starts();
    let threads = NonZeroUsize::new(input.threads).expect("a thread");
    let content = NewContent {
        source: &source,
        kind,
        edits: overlay.edits(threads),
        size: overlay.size_after(old.len() as u64),
        may_grow: false,
        wanted: &wanted,
    };
    let how = SaveHow {
        progress: &mut |_, _| (),
        last_moment: &mut || Ok(()),
        watch: &Hurry,
        cancel: &Cancel::new(),
    };
    // Save as takes the same way to another name.
    let target: &Path = &if input.is_other_name {
        folder.0.join("b.json")
    } else {
        path.clone()
    };
    let saved = if input.is_other_name {
        save_as(target, false, content, how)
    } else {
        in_place(target, content, how)
    };
    let saved = saved.map_err(|error| format!("the file is saved: {error}"))?;
    drop(source);

    let mut new = fs::read(target).expect("the new file is there");
    if fault == Some(Save::Records) {
        new.truncate(first as usize);
    }
    play.compare_file(&new)?;
    let mut made = play.written(1);
    if fault == Some(Save::Bytes) {
        made.push(b' ');
    }
    ensure!(
        new == made,
        "the new file has the bytes that the changes make: {:?}",
        String::from_utf8_lossy(&new)
    );
    if input.is_other_name {
        let same = fs::read(&path).expect("the old file is there");
        ensure!(same == *old, "the old file stays as it was");
        fs::remove_file(&path).expect("it goes");
    }
    if fault == Some(Save::Left) {
        fs::write(folder.0.join("left"), "").expect("a file");
    }
    let name = target.file_name().expect("a name").to_string_lossy();
    let names = folder.names();
    ensure!(
        names == [name.as_ref()],
        "nothing else is left in the folder: {names:?}"
    );

    if let Some(places) = play.places_after(&new) {
        for (id, place) in &places {
            let told = match id {
                Id::File(start) => {
                    let at = wanted.binary_search(start).expect("it was wanted");
                    saved.places[at]
                }
                _ => {
                    let id = play.record_id(*id);
                    let found = saved.records.iter().find(|(one, _)| *one == id);
                    found.map(|(_, at)| *at)
                }
            };
            let sentence = match id {
                Id::File(_) => "the place of each old record is told",
                _ => "the place of each new record is told",
            };
            let is_changed = match id {
                Id::File(_) => fault == Some(Save::Places),
                _ => fault == Some(Save::New),
            };
            ensure!(
                told == *place && !is_changed,
                "{sentence}: {id:?} at {told:?}, not {place:?}: {:?}",
                String::from_utf8_lossy(&new)
            );
        }
    }
    let is_lines = kind == FileKind::Jsonl;
    ensure!(
        saved.lines.is_some() == is_lines,
        "the lines are counted on the way: there are none"
    );
    let begins = first_record_offset(&new).expect("it is text");
    // When a line has become a byte-order mark, the count is not about the lines behind it.
    if let Some(counted) = saved.lines.filter(|_| begins == first) {
        let bytes = Arc::new(new);
        let anew = Lines::new(Arc::clone(&bytes) as _, first, None);
        anew.index(&Cancel::new()).expect("the index is made");
        let lines = Lines::counted(bytes, first, None, counted);
        let is_done = lines.progress().done && fault != Some(Save::Lines);
        ensure!(
            is_done && lines.progress() == anew.progress() && records(&lines) == records(&anew),
            "the lines are counted on the way: {:?}, not {:?}",
            lines.progress(),
            anew.progress()
        );
    }
    Ok(())
}
