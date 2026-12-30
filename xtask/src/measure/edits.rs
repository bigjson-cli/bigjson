//! The rows about pending changes and Save (plan of phase 5, package m). The design spec has
//! no targets for them: the goals are those of the plan.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::page::{self, Counting, Page, Places, failed, filter, mb, part, size_of};
use super::{
    Bench, JUMP, NoRows, ROUNDS_MAX, Row, Rows, SCROLL, WINDOWS, WINDOWS_BYTES, behind, gb, ms,
    no_memory, peaks, plain, row, too_short, went_on, window_row,
};
use crate::drive::Failed;

/// About 1,000,000 records of 10 GB, spread over all of the file.
const MANY: &str = r#"level == "error" or latency_ms is string"#;

/// A bulk change, its undo and its redo are each answered within this time.
const ANSWER: (&str, f64) = ("within 1 s", 1000.0);

/// A save takes at most so many times as long as a copy: with one value that is new, and with
/// one in very many records.
pub const ONE_SAVED: (&str, f64) = ("at most 2", 2.0);
pub const MANY_SAVED: (&str, f64) = ("at most 3", 3.0);

/// What is free on the disk before the copies are made, as a share of the file: one that is
/// edited, and one that `cp` or a save writes beside it.
const COPIES_SHARE: f64 = 2.2;

const EDITED: &str = "edited.jsonl";
const COPIED: &str = "copied.jsonl";

/// Deletes the copies of a command that was killed, and what its save had not finished. They
/// would take the room that the next ones need.
pub fn delete_copies(folder: &Path) -> Result<(), Failed> {
    let why = "the old copies cannot be deleted";
    for entry in fs::read_dir(folder).map_err(failed(why))?.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if [EDITED, COPIED].contains(&&*name) || page::is_unfinished(&name, EDITED) {
            fs::remove_file(entry.path()).map_err(failed(why))?;
        }
    }
    Ok(())
}

/// A file that goes when nobody needs it any more, also after a fault.
struct Passing(PathBuf);

impl Drop for Passing {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// The saves of a group, and the copies beside them.
#[derive(Default)]
struct Saves {
    copies: Vec<f64>,
    saves: Vec<f64>,
    memory: Vec<f64>,
}

impl Bench {
    /// A copy of the large file, to be edited.
    fn edited(&self) -> Result<Passing, NoRows> {
        if cfg!(windows) {
            let why = "there is no Save on Windows";
            return Err(NoRows::LeftOut(why.to_owned()));
        }
        let events = self.events()?;
        has_room(size_of(&events)?, page::free_space(&self.folder))?;
        let edited = Passing(self.folder.join(EDITED));
        page::copy_to_disk(&events, &edited.0)?;
        Ok(edited)
    }

    /// Copies the file with `cp`, then changes it and saves it. `change` gives a filter for
    /// what was changed, and the number of its records.
    fn save_beside_a_copy(
        &self,
        edited: &Passing,
        saves: &mut Saves,
        change: impl FnOnce(&mut Page, &Value) -> Result<(String, u64), Failed>,
    ) -> Result<(), NoRows> {
        Self::prepare(&edited.0, true)?;
        let copied = Passing(self.folder.join(COPIED));
        let copy = page::copy_to_disk(&edited.0, &copied.0)?;
        drop(copied);

        let mut page = self.start()?;
        let file = page.open_indexed(&edited.0)?;
        // Its thread would go on beside the save.
        page.profile(&file)?;
        let (text, known) = change(&mut page, &file)?;
        Self::prepare(&edited.0, true)?;
        let before = page.read_from_disk();
        let bytes = size_of(&edited.0)?;
        page.forget_peak()?;
        let save = page.save(&file)?;
        saves
            .memory
            .extend(page.driven.memory().map(|memory| mb(memory.peak)));
        self.see_reads(&page, before, bytes, true);
        let saved = page.count(&file, &json!([]), &text)?;
        self.looks
            .is_known("records with the saved value", &saved.matched.into(), known);
        page.stop()?;
        saves.copies.push(copy.as_secs_f64());
        saves.saves.push(save.as_secs_f64());
        Ok(())
    }

    pub(super) fn save_one_value(&self) -> Rows {
        let edited = self.edited()?;
        let mut saves = Saves::default();
        for (run, place) in Places::new(5).take(self.runs).enumerate() {
            self.save_beside_a_copy(&edited, &mut saves, |page, file| {
                // No event has such a high one.
                let value = (123_456_789 + run).to_string();
                page.change_one(file, place, &value)?;
                Ok((format!("latency_ms == {value}"), 1))
            })?;
        }
        let what = format!("one changed value in {}", gb(size_of(&edited.0)?));
        Ok(saves.rows(&what, ONE_SAVED))
    }

    pub(super) fn save_bulk_change(&self) -> Rows {
        let edited = self.edited()?;
        let mut saves = Saves::default();
        let mut records = 0;
        for run in 0..self.runs {
            self.save_beside_a_copy(&edited, &mut saves, |page, file| {
                let counting = page.filter(file, &json!([]), filter(MANY))?;
                records = page.finish(&counting)?.matched;
                let next = page.next_count(&counting);
                page.change_all(file, &counting.view, "service", &new_service(run))?;
                page.finish(&next)?;
                Ok((format!("service == {}", new_service(run)), records))
            })?;
        }
        let what = format!(
            "a change in {records} records of {}",
            gb(size_of(&edited.0)?)
        );
        Ok(saves.rows(&what, MANY_SAVED))
    }

    /// The change is added, undone and done again, and windows are read beside it. Each run
    /// takes back that of the run before, so there is never more than one. Nothing is saved.
    pub(super) fn bulk_change(&self) -> Rows {
        let path = self.events()?;
        let (mut page, file) = self.ready(&path)?;
        let all = page.view_all(&file, &json!([]))?;
        let counting = page.filter(&file, &json!([]), filter(MANY))?;
        let records = page.finish(&counting)?.matched;
        let fault = "there is nothing to change";
        self.looks.is_so(records > 0, fault);
        let before = page.forget_peak()?;

        let mut held = Vec::new();
        let mut answers = [const { Vec::new() }; 3];
        let mut counts = Vec::new();
        for run in 0..self.runs {
            let text = new_service(run);
            if run > 0 {
                let next = page.next_count(&counting);
                page.step("change.undo", &file)?;
                page.finish(&next)?;
            }
            for (step, times) in answers.iter_mut().enumerate() {
                let next = page.next_count(&counting);
                let took = match step {
                    0 => page.change_all(&file, &counting.view, "service", &text)?,
                    1 => page.step("change.undo", &file)?,
                    _ => page.step("change.redo", &file)?,
                };
                let is_changed = step != 1;
                times.push(ms(took));
                let count = page.finish(&next)?;
                self.looks
                    .is_known("records of the filter", &count.matched.into(), records);
                counts.push(count.took.as_secs_f64());
                self.see_values(&mut page, &counting, &text, is_changed)?;
            }
            let (list, _) = page.ask("change.list", json!({ "file": file["id"] }))?;
            let pending = list["changes"].as_array().map_or(0, Vec::len);
            self.looks.is_known("pending changes", &pending.into(), 1);
            if let (Some(before), Some(now)) = (before, page.driven.memory()) {
                let more = now.own.saturating_sub(before.own);
                held.push(more as f64 / records as f64);
            }
        }
        let mut rows = Vec::new();
        for (word, times) in ["added", "undone", "done again"].iter().zip(answers) {
            let what = format!("A bulk change on {records} records, {word}: the answer");
            rows.push(row(what, "ms", times, ANSWER.0, |run| run < ANSWER.1));
        }
        rows.push(plain(
            "The count of its filter after each of these, until it is complete",
            "s",
            counts,
        ));

        // It is pending from here on.
        let read = page.read_from_disk();
        let mut from = json!({ "fraction": 0.3 });
        let mut scrolled = Vec::new();
        for _ in 0..WINDOWS {
            let (answer, took) = page.window(&all, from)?;
            scrolled.push(ms(took));
            from = behind(&answer);
        }
        let mut jumped = Vec::new();
        for place in Places::new(6).take(WINDOWS) {
            jumped.push(ms(page.window(&all, json!({ "fraction": place }))?.1));
        }
        self.see_reads(&page, read, WINDOWS_BYTES, false);
        let beside = self.jumps_beside_its_count(&mut page, &file, &all, &counting)?;
        let state = "with that change pending, in memory";
        rows.push(window_row(
            format!("The next 200 records while scrolling, {state}"),
            scrolled,
            SCROLL,
        ));
        rows.push(window_row(format!("A jump, {state}"), jumped, JUMP));
        rows.push(window_row(
            format!("A jump while the count after it runs, {state}"),
            beside,
            JUMP,
        ));
        let Some(end) = page.driven.memory() else {
            return Err(no_memory());
        };
        rows.extend(peaks("Peak memory during all of that", vec![mb(end.peak)]));
        let what = "What it holds more for each record of the change, one pending";
        rows.push(plain(what, "B", held));
        Ok(rows)
    }

    /// Undoes and does again, so that the count begins anew, until there are enough jumps.
    fn jumps_beside_its_count(
        &self,
        page: &mut Page,
        file: &Value,
        all: &Value,
        counting: &Counting,
    ) -> Result<Vec<f64>, NoRows> {
        let mut places = Places::new(7);
        let mut runs = Vec::new();
        for _ in 0..ROUNDS_MAX {
            // Its own count is not one with the change.
            let next = page.next_count(counting);
            page.step("change.undo", file)?;
            page.finish(&next)?;
            let next = page.next_count(counting);
            page.step("change.redo", file)?;
            while runs.len() < WINDOWS {
                let from = json!({ "fraction": places.next() });
                let (answer, took) = page.window(all, from)?;
                let end = page.count_end(&next);
                if !went_on(page.driven.came(&answer), end) {
                    break;
                }
                runs.push(ms(took));
            }
            page.finish(&next)?;
            if runs.len() == WINDOWS {
                return Ok(runs);
            }
        }
        Err(too_short("count"))
    }

    /// Sees that the records of the filter have the new value, or that none has it.
    fn see_values(
        &self,
        page: &mut Page,
        counting: &Counting,
        text: &str,
        is_changed: bool,
    ) -> Result<(), Failed> {
        let (answer, _) = page.window(&counting.view, json!({ "fraction": 0.5 }))?;
        let member = format!(r#""service":{text}"#);
        let records = answer["records"].as_array().into_iter().flatten();
        let mut texts = records.filter_map(|record| record["text"].as_str());
        let is_right = texts.all(|record| record.contains(&member) == is_changed);
        let word = if is_changed { "without" } else { "with" };
        let fault = format!("a record is {word} the new value");
        self.looks.is_so(is_right, &fault);
        Ok(())
    }
}

impl Saves {
    fn rows(self, what: &str, (goal, most): (&str, f64)) -> Vec<Row> {
        let pairs = self.saves.iter().zip(&self.copies);
        let shares = pairs.map(|(save, copy)| save / copy).collect();
        let mut rows = vec![
            plain(
                format!("`cp` of the file and a flush, before the save of {what}"),
                "s",
                self.copies,
            ),
            plain(format!("Save of {what}"), "s", self.saves),
            row(
                format!("The same, as a share of that `cp`: {what}"),
                "",
                shares,
                goal,
                |run| run <= most,
            ),
        ];
        rows.extend(peaks(
            format!("Peak memory during the save of {what}"),
            self.memory,
        ));
        rows
    }
}

/// A value of `service` that no event has. Each run has another one.
fn new_service(run: usize) -> String {
    format!(r#""new{run}""#)
}

fn has_room(bytes: u64, free: Option<u64>) -> Result<(), NoRows> {
    let needed = part(bytes, COPIES_SHARE);
    match free {
        Some(free) if free < needed => Err(NoRows::LeftOut(format!(
            "the copies need {:.1} GB of free disk, and there are {:.1}",
            mb(needed) / 1e3,
            mb(free) / 1e3
        ))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_without_room_are_not_made() {
        assert!(has_room(1000, Some(2200)).is_ok());
        assert!(has_room(1000, None).is_ok());
        let Err(NoRows::LeftOut(why)) = has_room(10_000_000_000, Some(21_900_000_000)) else {
            panic!("it is no fault, and there are no rows");
        };
        assert!(why.contains("need 22.0 GB"), "{why}");
        assert!(why.contains("there are 21.9"), "{why}");
    }

    #[test]
    fn a_save_may_take_as_long_as_its_goal() {
        let of = |share: f64| Saves {
            copies: vec![1.0, 10.0],
            saves: vec![1.0, 10.0 * share],
            memory: vec![299.0],
        };
        let met = |share: f64, goal| {
            let rows = of(share).rows("it", goal);
            rows.iter().map(|row| row.met).collect::<Vec<_>>()
        };
        let all = |share| [None, None, Some(share), Some(true)];
        assert_eq!(of(2.0).rows("it", ONE_SAVED)[2].runs, [1.0, 2.0]);
        assert_eq!(met(2.0, ONE_SAVED), all(true));
        assert_eq!(met(2.1, ONE_SAVED), all(false));
        assert_eq!(met(3.0, MANY_SAVED), all(true));
        assert_eq!(met(3.1, MANY_SAVED), all(false));
    }
}
