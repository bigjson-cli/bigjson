//! The steps of `large` that change a file and save it.
//!
//! They work on a copy of the large file. What must stand in it after a save is read by the
//! readers here, from both files, and not by the program.

use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::{ERRORS, Job, Peak, Seen, ms};
use crate::drive::Failed;
use crate::generate::{self, Amount, Dataset};
use crate::measure::edits::{MANY_SAVED, ONE_SAVED};
use crate::measure::page::{self, Page, Places, cool, failed, filter, size_of};

/// The new value of one `latency_ms`. No event has such a high one.
const ONE_VALUE: &str = "123456789";

/// The new `level` of every error.
const NEW_LEVEL: &str = r#""fatal""#;

/// The same as it stands in the lines, before and after.
const OLD_MEMBER: &[u8] = br#""level":"error""#;
const NEW_MEMBER: &[u8] = br#""level":"fatal""#;

/// Where it begins in a line: the time before it has always the same length.
const MEMBER_AT: usize = r#"{"ts":"2026-12-01T00:00:00.000Z","#.len();

/// How often a save is killed at some moment. One more kill comes just after its answer.
const KILLS: usize = 5;

/// The time in which they lie, as a share of what a save takes: the last one can come just
/// after the rename, too.
const KILLS_SHARE: f64 = 1.2;

/// The seed of the moments of the kills.
const KILLS_SEED: u64 = 4;

/// The file on the disk without room, at most.
const SMALL_BYTES_MAX: u64 = 20_000_000;

/// No save is too slow below this: a small file is copied in no time, and the flushes of a
/// busy disk take as long for it as for a large one.
const SAVE_TIME_LEAST: Duration = Duration::from_secs(5);

/// The steps that save, by their names in the table.
const ONE_VALUE_STEP: &str = "change one value and save";
const BULK_STEP: &str = "save a bulk change";
const KILLED_STEP: &str = "save it again, killed five times";
const WITHOUT_ROOM_STEP: &str = "save on a disk without room";

const COPY: &str = "edited.jsonl";
const SMALL_DISK: &str = "small-disk";

impl Job {
    /// All of them. bigjson does not save in place on Windows.
    pub(super) fn edits(&mut self) {
        if cfg!(windows) {
            for step in [ONE_VALUE_STEP, BULK_STEP, KILLED_STEP, WITHOUT_ROOM_STEP] {
                self.left_out(step, "there is no Save on Windows");
            }
            return;
        }
        self.step(ONE_VALUE_STEP, Self::one_value);
        self.step(BULK_STEP, Self::bulk);
        self.step(KILLED_STEP, Self::killed);
        let _ = fs::remove_file(self.copy());
        match small_disk(&self.folder, self.small_bytes() * 3 / 2) {
            Ok(folder) => self.step(WITHOUT_ROOM_STEP, |job, peak| {
                job.without_room(&folder, peak)
            }),
            Err(Failed(why)) => self.left_out(WITHOUT_ROOM_STEP, &why),
        }
        free_small_disk(&self.folder);
    }

    fn copy(&self) -> PathBuf {
        self.path(COPY)
    }

    /// Makes the copy anew. It takes the place of the one before. Gives the time of `cp`, too.
    fn copy_anew(&self) -> Result<(PathBuf, Duration), Failed> {
        let copy = self.copy();
        let took = page::copy_to_disk(&self.file(), &copy)?;
        Ok((copy, took))
    }

    fn one_value(&mut self, peak: &mut Peak) -> Seen {
        let (copy, plain) = self.copy_anew()?;
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let file = page.open_indexed(&copy)?;
        let (at, length) = page.change_one(&file, 0.5, ONE_VALUE)?;
        let _ = cool(&copy);
        let took = page.save(&file)?;
        self.see_time(took, plain, ONE_SAVED);
        let text = format!("latency_ms == {ONE_VALUE}");
        let count = page.count(&file, &json!([]), &text)?;
        self.expect_exactly("records with the new value", &count.matched.into(), 1);
        self.expect_exactly(
            "records of the saved file",
            &count.checked.into(),
            self.events.records,
        );
        peak.take(&page);
        page.stop()?;
        let fault = wrong_splice(&self.file(), &copy, at, length, ONE_VALUE.as_bytes())?;
        self.is_right("the file with one new value", fault);
        self.see_leftovers(0);
        Ok(format!(
            "one value at byte {at} in {}, every other byte is the same",
            ms(took)
        ))
    }

    fn bulk(&mut self, peak: &mut Peak) -> Seen {
        let (copy, plain) = self.copy_anew()?;
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let (file, errors) = self.change_errors(&mut page, &copy)?;
        let took = page.save(&file)?;
        self.see_time(took, plain, MANY_SAVED);
        self.saved_in = Some(took);
        peak.take(&page);
        page.stop()?;
        self.see_changed(&copy, errors, peak)?;
        self.see_leftovers(0);
        Ok(format!(
            "{errors} records with another level in {}, every other byte is the same",
            ms(took)
        ))
    }

    fn killed(&mut self, peak: &mut Peak) -> Seen {
        let took = self.saved_in;
        let took = took.ok_or_else(|| Failed("no save before it has told its time".to_owned()))?;
        let (mut copy, mut plain) = self.copy_anew()?;
        let (mut old, mut new, mut left) = (0, 0, 0);
        let mut moments = Vec::new();
        for (round, place) in Places::new(KILLS_SEED).take(KILLS + 1).enumerate() {
            let is_answered = round == KILLS;
            let mut page = Page::start_plain(&self.program, &self.data())?;
            page.forget_peak()?;
            let (file, errors) = self.change_errors(&mut page, &copy)?;
            let moment = took.mul_f64((round as f64 + place) / KILLS as f64 * KILLS_SHARE);
            if is_answered {
                let took = page.save(&file)?;
                self.see_time(took, plain, MANY_SAVED);
            } else {
                page.driven.send("save", json!({ "file": file["id"] }))?;
                thread::sleep(moment);
                moments.push(format!("{:.0}", moment.as_secs_f64() * 1e3));
            }
            peak.take(&page);
            page.driven.kill();

            left += self.leftovers()?.len();
            // That of the kill before was deleted by this save, or is still there alone.
            self.see_leftovers(1);
            let what = format!("the file after kill {}", round + 1);
            let is_old = first_difference(&self.file(), &copy)?.is_none();
            if is_answered {
                let fault = "a save that was answered is not in the file";
                self.looks.is_so(!is_old, fault);
            }
            if is_old {
                old += 1;
                continue;
            }
            new += 1;
            let (changed, wrong) = changed_lines(&self.file(), &copy)?;
            self.is_right(&what, wrong);
            self.expect_exactly(&what, &changed.into(), errors);
            (copy, plain) = self.copy_anew()?;
        }
        // Whatever is still there, a save that may end takes it away.
        let mut page = Page::start_plain(&self.program, &self.data())?;
        let (file, errors) = self.change_errors(&mut page, &copy)?;
        let took = page.save(&file)?;
        self.see_time(took, plain, MANY_SAVED);
        peak.take(&page);
        page.stop()?;
        self.see_leftovers(0);
        self.see_changed(&copy, errors, peak)?;
        Ok(format!(
            "after {} ms, and once behind the answer: {old} times the old file, {new} times the new one, and {left} \
             unfinished files, gone after the next save",
            moments.join(", ")
        ))
    }

    fn small_bytes(&self) -> u64 {
        (self.size / 100).min(SMALL_BYTES_MAX)
    }

    /// The disk has room for the file and half of another one.
    fn without_room(&mut self, folder: &Path, peak: &mut Peak) -> Seen {
        let path = folder.join("events.jsonl");
        let bytes = self.small_bytes();
        generate::write(Dataset::Events, &Amount::of_size(bytes), 0, &path)
            .map_err(failed("the small file cannot be written"))?;
        let before = fs::read(&path).map_err(failed("the small file cannot be read"))?;
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let (file, errors) = self.change_errors(&mut page, &path)?;
        let mark = page.driven.mark();
        let id = page.driven.send("save", json!({ "file": file["id"] }))?;
        let answer = page
            .driven
            .after(mark, "the refusal", page::LONG_WAIT, |message| {
                message["re"] == id
            })?;
        let is_refused = answer["code"] == "no_space";
        let fault = format!("the save was not refused for the room: {answer}");
        self.looks.is_so(is_refused, &fault);
        let after = fs::read(&path).map_err(failed("the small file cannot be read"))?;
        self.looks
            .is_so(before == after, "the file has changed without a save");
        self.see_names(folder);
        let (list, _) = page.ask("change.list", json!({ "file": file["id"] }))?;
        let changes = list["changes"].as_array().map_or(0, Vec::len);
        self.expect_exactly("changes after the refusal", &changes.into(), 1);

        // With room the same changes are saved.
        mount(folder, bytes * 3, true)?;
        let took = page.save(&file)?;
        self.see_time(took, Duration::ZERO, MANY_SAVED);
        peak.take(&page);
        page.stop()?;
        self.see_names(folder);
        let old = self.path("before.jsonl");
        fs::write(&old, before).map_err(failed("the old file cannot be written"))?;
        let (changed, wrong) = changed_lines(&old, &path)?;
        self.is_right("the file that was saved at last", wrong);
        self.expect_exactly("records changed at last", &changed.into(), errors);
        fs::remove_file(&old).map_err(failed("the old file cannot be deleted"))?;
        Ok(format!(
            "refused, the file as before, and {errors} changes saved when there was room"
        ))
    }

    // ------------------------------------------------------------------ what is right

    /// Sees that an error became fatal in every sound line, and nothing else happened.
    fn see_changed(&self, copy: &Path, errors: u64, peak: &mut Peak) -> Result<(), Failed> {
        let mut page = Page::start_plain(&self.program, &self.data())?;
        page.forget_peak()?;
        let file = page.open_indexed(copy)?;
        let count = page.count(&file, &json!([]), &format!("level == {NEW_LEVEL}"))?;
        self.expect_exactly("records with the new level", &count.matched.into(), errors);
        let count = page.count(&file, &json!([]), ERRORS)?;
        self.expect_exactly("records with the old level", &count.matched.into(), 0);
        peak.take(&page);
        page.stop()?;
        let (changed, wrong) = changed_lines(&self.file(), copy)?;
        self.is_right("the file with another level", wrong);
        self.expect_exactly("lines with the new level", &changed.into(), errors);
        Ok(())
    }

    /// Opens the file and gives every error another level. The change is pending, and the count
    /// after it is done. Gives the file and the number of records.
    fn change_errors(&self, page: &mut Page, path: &Path) -> Result<(Value, u64), Failed> {
        let file = page.open_indexed(path)?;
        let counting = page.filter(&file, &json!([]), filter(ERRORS))?;
        let errors = page.finish(&counting)?.matched;
        if errors == 0 {
            return Err(Failed("there is no error to change".to_owned()));
        }
        let next = page.next_count(&counting);
        page.change_all(&file, &counting.view, "level", NEW_LEVEL)?;
        let matched = page.finish(&next)?.matched;
        let what = "records that match still after the change";
        self.expect_exactly(what, &matched.into(), 0);
        // Every save has to read it from the disk, so that one takes as long as the other.
        let _ = cool(path);
        Ok((file, errors))
    }

    /// A save takes ten times its goal at most. `plain` is what `cp` has taken.
    fn see_time(&self, took: Duration, plain: Duration, goal: (&str, f64)) {
        self.looks
            .is_within("the save", took, longest_save(plain, goal.1));
    }

    fn is_right(&self, what: &str, wrong: Option<String>) {
        let is_right = wrong.is_none();
        let why = wrong.unwrap_or_else(|| "it is as it should be".to_owned());
        self.looks.is_so(is_right, &format!("{what}: {why}"));
    }

    /// What unfinished saves have left beside the copy.
    fn leftovers(&self) -> Result<Vec<String>, Failed> {
        let names = names_in(&self.folder)?.into_iter();
        Ok(names
            .filter(|name| page::is_unfinished(name, COPY))
            .collect())
    }

    fn see_leftovers(&self, most: usize) {
        let left = self.leftovers();
        let is_right = left.as_ref().is_ok_and(|left| left.len() <= most);
        let fault = format!("unfinished files, at most {most} expected: {left:?}");
        self.looks.is_so(is_right, &fault);
    }

    /// The disk without room has the file alone.
    fn see_names(&self, folder: &Path) {
        let names = names_in(folder);
        let is_right = names.as_ref().is_ok_and(|names| names == &["events.jsonl"]);
        let fault = format!("something was left on the small disk: {names:?}");
        self.looks.is_so(is_right, &fault);
    }
}

fn longest_save(plain: Duration, goal: f64) -> Duration {
    plain.mul_f64(10.0 * goal).max(SAVE_TIME_LEAST)
}

fn names_in(folder: &Path) -> Result<Vec<String>, Failed> {
    let entries = fs::read_dir(folder).map_err(failed("a folder cannot be read"))?;
    let mut names: Vec<_> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names)
}

// --------------------------------------------------------------------- both files

const WHY: &str = "a file cannot be compared";

fn open(path: &Path) -> Result<BufReader<File>, Failed> {
    let file = File::open(path).map_err(failed(WHY))?;
    Ok(BufReader::with_capacity(1 << 20, file))
}

/// The first byte that is not the same in the next `bytes` of both, counted from here. The
/// end of one of them counts as such a byte.
fn difference(
    old: &mut impl BufRead,
    new: &mut impl BufRead,
    bytes: u64,
) -> Result<Option<u64>, Failed> {
    let mut at = 0;
    while at < bytes {
        let one = old.fill_buf().map_err(failed(WHY))?;
        let other = new.fill_buf().map_err(failed(WHY))?;
        let most = usize::try_from(bytes - at).unwrap_or(usize::MAX);
        let length = one.len().min(other.len()).min(most);
        if length == 0 {
            return Ok(Some(at));
        }
        if one[..length] != other[..length] {
            let mut both = one.iter().zip(other);
            let same = both.position(|(one, other)| one != other);
            return Ok(Some(at + same.unwrap_or_default() as u64));
        }
        old.consume(length);
        new.consume(length);
        at += length as u64;
    }
    Ok(None)
}

/// The first byte in which two files differ.
fn first_difference(old: &Path, new: &Path) -> Result<Option<u64>, Failed> {
    let (length, other) = (size_of(old)?, size_of(new)?);
    let found = difference(&mut open(old)?, &mut open(new)?, length.min(other))?;
    Ok(found.or_else(|| (length != other).then_some(length.min(other))))
}

/// Sees that `text` has taken the place of `length` bytes at `at`, and that all others are
/// the same. Says what is wrong.
fn wrong_splice(
    old: &Path,
    new: &Path,
    at: u64,
    length: u64,
    text: &[u8],
) -> Result<Option<String>, Failed> {
    let behind = at + text.len() as u64;
    let rest = size_of(old)?.saturating_sub(at + length);
    let (wanted, found) = (behind + rest, size_of(new)?);
    if found != wanted {
        return Ok(Some(format!(
            "it has {found} bytes and should have {wanted}"
        )));
    }
    let (mut old, mut new) = (open(old)?, open(new)?);
    if let Some(at) = difference(&mut old, &mut new, at)? {
        return Ok(Some(format!("byte {at}, before the value, is another one")));
    }
    let mut value = vec![0; text.len()];
    new.read_exact(&mut value).map_err(failed(WHY))?;
    if value != text {
        let value = String::from_utf8_lossy(&value);
        return Ok(Some(format!("at byte {at} stands {value}")));
    }
    std::io::copy(&mut (&mut old).take(length), &mut std::io::sink()).map_err(failed(WHY))?;
    let found = difference(&mut old, &mut new, rest)?;
    Ok(found.map(|at| format!("byte {}, behind the value, is another one", behind + at)))
}

/// Reads both files line by line. In each sound line of the old one an error is fatal in the
/// new one, and nothing else differs. Gives the number of lines with that, and the first
/// line that is wrong.
fn changed_lines(old: &Path, new: &Path) -> Result<(u64, Option<String>), Failed> {
    let (mut old, mut new) = (open(old)?, open(new)?);
    let (mut line, mut other) = (Vec::new(), Vec::new());
    let (mut number, mut changed) = (0_u64, 0);
    loop {
        line.clear();
        other.clear();
        number += 1;
        old.read_until(b'\n', &mut line).map_err(failed(WHY))?;
        new.read_until(b'\n', &mut other).map_err(failed(WHY))?;
        if line.is_empty() && other.is_empty() {
            return Ok((changed, None));
        }
        // A broken line is cut before its end, and no change is made in it.
        let is_sound = line.ends_with(b"}\n") || line.ends_with(b"}");
        let behind = MEMBER_AT + OLD_MEMBER.len();
        if is_sound && line.get(MEMBER_AT..behind) == Some(OLD_MEMBER) {
            line.splice(MEMBER_AT..behind, NEW_MEMBER.iter().copied());
            changed += 1;
        }
        if line != other {
            return Ok((changed, Some(format!("line {number} is another one"))));
        }
    }
}

// ----------------------------------------------------------------- a disk without room

/// A disk of this size in memory, in a folder of its own. Only Linux has it, and only for
/// root.
fn small_disk(folder: &Path, bytes: u64) -> Result<PathBuf, Failed> {
    let folder = folder.join(SMALL_DISK);
    fs::create_dir_all(&folder).map_err(failed("the folder cannot be made"))?;
    if let Err(failed) = mount(&folder, bytes, false) {
        let _ = fs::remove_dir(&folder);
        return Err(failed);
    }
    Ok(folder)
}

/// Makes the small disk, or gives it another size.
fn mount(folder: &Path, bytes: u64, is_there: bool) -> Result<(), Failed> {
    let again = if is_there { "remount," } else { "" };
    let made = cfg!(target_os = "linux")
        && Command::new("mount")
            .args(["-t", "tmpfs", "-o", &format!("{again}size={bytes}"), "none"])
            .arg(folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
    if made {
        return Ok(());
    }
    Err(Failed(
        "a small disk needs Linux and root; the tests of the program have this case".to_owned(),
    ))
}

/// Takes the small disk away, if there is one below `folder`.
pub(super) fn free_small_disk(folder: &Path) {
    let folder = folder.join(SMALL_DISK);
    if cfg!(target_os = "linux") && folder.is_dir() {
        let _ = Command::new("umount")
            .arg(&folder)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = fs::remove_dir(&folder);
    }
}

/// So that no time of a test stands here: a moment of a kill is a part of the save before.
#[cfg(test)]
mod tests {
    use super::*;

    /// Two files with these contents.
    fn files(old: &str, new: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let folder = tempfile::tempdir().unwrap();
        let (one, other) = (folder.path().join("old"), folder.path().join("new"));
        fs::write(&one, old).unwrap();
        fs::write(&other, new).unwrap();
        (folder, one, other)
    }

    #[test]
    fn a_save_may_take_ten_times_its_goal() {
        let of = |plain, goal: (&str, f64)| longest_save(Duration::from_secs(plain), goal.1);
        assert_eq!(of(10, ONE_SAVED), Duration::from_secs(200));
        assert_eq!(of(10, MANY_SAVED), Duration::from_secs(300));
        assert_eq!(of(0, MANY_SAVED), SAVE_TIME_LEAST);
    }

    #[test]
    fn a_wrong_byte_is_named() {
        let see = |new: &str| {
            let (_folder, old, new) = files("abc-12-xyz", new);
            wrong_splice(&old, &new, 4, 2, b"9876").unwrap()
        };
        assert_eq!(see("abc-9876-xyz"), None);
        let faults = [
            ("abX-9876-xyz", "byte 2, before the value, is another one"),
            ("abc-9875-xyz", "at byte 4 stands 9875"),
            ("abc-9876-xYz", "byte 10, behind the value, is another one"),
            ("abc-9876-xy", "it has 11 bytes and should have 12"),
            ("abc-9876-xyzz", "it has 13 bytes and should have 12"),
        ];
        for (new, fault) in faults {
            assert_eq!(see(new).as_deref(), Some(fault), "{new}");
        }
    }

    /// The parts that are read at a time do not matter.
    #[test]
    fn a_difference_far_behind_is_found() {
        let old = "x".repeat((3 << 20) + 5);
        let at = (2 << 20) + 7;
        let mut new = old.clone();
        new.replace_range(at..=at, "y");
        let see = |new: &str| {
            let (_folder, old, new) = files(&old, new);
            first_difference(&old, &new).unwrap()
        };
        assert_eq!(see(&new), Some(at as u64));
        assert_eq!(see(&old), None);
        assert_eq!(see(&old[1..]), Some(old.len() as u64 - 1));
        let longer = format!("{old}x");
        assert_eq!(see(&longer), Some(old.len() as u64));
    }

    /// Also when a file has become shorter since it was asked for its size.
    #[test]
    fn the_end_of_a_file_is_a_difference() {
        let see = |old: &str, new: &str| {
            let (mut old, mut new) = (old.as_bytes(), new.as_bytes());
            difference(&mut old, &mut new, 3).unwrap()
        };
        assert_eq!(see("abc", "abcd"), None);
        assert_eq!(see("abc", "ab"), Some(2));
        assert_eq!(see("ab", "abc"), Some(2));
    }

    #[test]
    fn a_wrong_line_is_named() {
        let mut lines = Vec::new();
        for index in 0..20_000 {
            let mut line = String::new();
            generate::push_event(0, index, &mut line);
            lines.push(line);
        }
        let old = lines.join("\n");
        let expected: Vec<_> = lines
            .iter()
            .map(|line| {
                let is_sound = serde_json::from_str::<Value>(line).is_ok();
                let new = line.replacen(r#""level":"error""#, r#""level":"fatal""#, 1);
                if is_sound { new } else { line.clone() }
            })
            .collect();
        let known = lines.iter().zip(&expected);
        let known = known.filter(|(old, new)| old != new).count() as u64;
        // One that is broken, and would be an error.
        let broken = |line: &&String| {
            line.contains(r#""level":"error""#) && serde_json::from_str::<Value>(line).is_err()
        };
        let mut old = old;
        let mut new = expected.join("\n");
        if !lines.iter().any(|line| broken(&line)) {
            let line = &lines[known_error(&lines)][..70];
            old = format!("{line}\n{old}");
            new = format!("{line}\n{new}");
        }
        let see = |new: &str| {
            let (_folder, old, new) = files(&old, new);
            changed_lines(&old, &new).unwrap()
        };
        assert_eq!(see(&new), (known, None));
        // An error that stayed one.
        let first = new.lines().position(|line| line.contains("fatal")).unwrap() + 1;
        let stayed = new.replacen(r#""level":"fatal""#, r#""level":"error""#, 1);
        assert_eq!(see(&stayed).1, Some(format!("line {first} is another one")));
        // A line too many, and one too few.
        let count = new.lines().count();
        assert_eq!(
            see(&format!("{new}\n{{}}")).1,
            Some(format!("line {count} is another one"))
        );
        let shorter = new.rsplit_once('\n').unwrap().0;
        assert!(see(shorter).1.is_some());
    }

    fn known_error(lines: &[String]) -> usize {
        let mut lines = lines.iter();
        let error = lines.position(|line| line.contains(r#""level":"error""#));
        error.unwrap()
    }

    #[test]
    fn a_folder_without_a_small_disk_stays() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("mine"), "x").unwrap();
        free_small_disk(folder.path());
        assert_eq!(names_in(folder.path()).unwrap(), ["mine"]);
    }
}
