//! How a caller uses `profile_of_lists`: one profile of the records of several files.

mod generated;
mod overlay_support;

use std::sync::{Arc, Mutex};

use bigjson_core::cancel::Cancel;
use bigjson_core::container::{Container, LongRecords, Walk};
use bigjson_core::doc::Containers;
use bigjson_core::error::Error;
use bigjson_core::jsonl::Lines;
use bigjson_core::limits::{MIB, SAMPLE_AFTER_INDEX_UNDER_BYTES, SAMPLE_MAX_RECORDS};
use bigjson_core::overlay::changes::{Action, NewChange};
use bigjson_core::overlay::{Laid, Untouched};
use bigjson_core::profile::{
    Field, Listed, Profile, Scalar, profile, profile_of_lists, profile_over,
};
use bigjson_core::record::RecordId;
use bigjson_core::source::ReadAt;
use overlay_support::{Opened, insert, records, replace, set_all};
use proptest::prelude::*;

/// The fewest records of one list.
const LEAST: u64 = 20;

fn try_together(
    lists: &[(&dyn Container, &dyn Laid)],
    cancel: &Cancel,
) -> Result<Profile, (usize, Error)> {
    let lists: Vec<_> = lists
        .iter()
        .map(|&(container, laid)| Listed { container, laid })
        .collect();
    let how = Walk {
        cancel,
        alone: &Mutex::new(()),
        long: &LongRecords::default(),
    };
    profile_of_lists(&lists, how)
}

fn together(lists: &[&dyn Container]) -> Profile {
    let lists: Vec<_> = lists
        .iter()
        .map(|&list| (list, &Untouched as &dyn Laid))
        .collect();
    try_together(&lists, &Cancel::new()).expect("it reads")
}

fn lines(text: &str) -> Lines {
    Lines::new(Arc::new(text.as_bytes().to_vec()), 0, None)
}

fn field<'a>(profile: &'a Profile, path: &str) -> &'a Field {
    let mut fields = profile.fields.iter();
    let found = fields.find(|field| field.path.to_string() == path);
    found.expect("it is listed")
}

fn paths(profile: &Profile) -> Vec<String> {
    let paths = profile.fields.iter();
    paths.map(|field| field.path.to_string()).collect()
}

/// `head`, then `unit` `count` times, without the memory for it.
struct Repeated {
    head: Vec<u8>,
    unit: Vec<u8>,
    count: u64,
    /// How many bytes were read.
    read: Mutex<u64>,
}

impl Repeated {
    /// Lines of `length` bytes each.
    fn lines(record: &str, length: usize, count: u64) -> Arc<Self> {
        Self::with_head("", record, length, count)
    }

    fn with_head(head: &str, record: &str, length: usize, count: u64) -> Arc<Self> {
        let mut unit = record.as_bytes().to_vec();
        unit.resize(length - 1, b' ');
        unit.push(b'\n');
        Arc::new(Self {
            head: head.as_bytes().to_vec(),
            unit,
            count,
            read: Mutex::default(),
        })
    }
}

impl ReadAt for Repeated {
    fn size(&self) -> u64 {
        self.head.len() as u64 + self.unit.len() as u64 * self.count
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        let left = self.size().saturating_sub(offset);
        let length = buffer.len().min(usize::try_from(left).expect("64 bits"));
        *self.read.lock().expect("no panic") += length as u64;
        let mut filled = 0;
        while filled < length {
            let at = usize::try_from(offset).expect("64 bits") + filled;
            let rest = match at.checked_sub(self.head.len()) {
                None => &self.head[at..],
                Some(at) => &self.unit[at % self.unit.len()..],
            };
            let take = rest.len().min(length - filled);
            buffer[filled..filled + take].copy_from_slice(&rest[..take]);
            filled += take;
        }
        Ok(length)
    }
}

/// Stops whoever reads it behind its first 10 MiB.
struct StopsAt {
    text: Vec<u8>,
    stop: Cancel,
}

impl ReadAt for StopsAt {
    fn size(&self) -> u64 {
        self.text.len() as u64
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, Error> {
        if offset > 10 * MIB && offset < self.size() - MIB {
            self.stop.cancel();
        }
        self.text.read_at(offset, buffer)
    }
}

fn of(source: &Arc<Repeated>) -> Lines {
    Lines::new(Arc::clone(source) as Arc<dyn ReadAt>, 0, None)
}

// ------------------------------------------------------------------- one list

/// Some changes of a file, as numbers from outside.
fn change(file: &mut Opened, steps: &[(u8, prop::sample::Index)], texts: &[String]) {
    let root = file.root();
    let starts: Vec<u64> = records(&root).iter().map(|one| one.start).collect();
    for ((what, at), text) in steps.iter().zip(texts.iter().cycle()) {
        let at = at.index(starts.len());
        let record = Some(RecordId::File(starts[at]));
        // Some are refused, as an edit of a record that is marked deleted.
        let _ = match what {
            0 => file.add(&root, record, replace(text)),
            1 => file.add(&root, record, NewChange::Delete),
            2 => file.add(&root, record, insert(text)),
            3 => file.add(&root, None, insert(text)),
            4 => {
                let set = overlay_support::set_of(&root, &[at, 0], &[]);
                file.try_bulk(&root, set, set_all("a", text))
            }
            _ => {
                let set = overlay_support::set_of(&root, &[at], &[]);
                file.try_bulk(&root, set, Action::Delete)
            }
        };
    }
}

fn steps() -> impl Strategy<Value = Vec<(u8, prop::sample::Index)>> {
    prop::collection::vec((0..6_u8, any::<prop::sample::Index>()), 0..10)
}

fn texts(count: impl Into<prop::collection::SizeRange>) -> impl Strategy<Value = Vec<String>> {
    prop::collection::vec(generated::json().prop_map(|json| json.compact()), count)
}

proptest! {
    #[test]
    fn one_list_is_todays_profile(
        records in texts(1..12),
        changes in texts(6),
        is_document in any::<bool>(),
        steps in steps(),
    ) {
        let mut file = if is_document {
            overlay_support::document(&format!("[{}]", records.join(",")))
        } else {
            overlay_support::lines(&(records.join("\n") + "\n"))
        };
        change(&mut file, &steps, &changes);
        let laid = file.changes.overlay().over(&file.root());
        let cancel = Cancel::new();
        let found = try_together(&[(&*file.file, &*laid)], &cancel);
        let today = profile_over(&*file.file, &*laid, &cancel).expect("it reads");
        prop_assert_eq!(found.expect("it reads"), today);
    }

    /// The records of all files as they look, one file after the other, in one file.
    #[test]
    fn many_lists_are_one_behind_the_other(
        files in prop::collection::vec((texts(1..8), steps()), 1..5),
        changes in texts(6),
    ) {
        let mut opened = Vec::new();
        for (records, steps) in &files {
            let mut file = overlay_support::lines(&(records.join("\n") + "\n"));
            change(&mut file, steps, &changes);
            opened.push(file);
        }
        let laid: Vec<_> = opened
            .iter()
            .map(|file| file.changes.overlay().over(&file.root()))
            .collect();
        let lists: Vec<_> = opened
            .iter()
            .zip(&laid)
            .map(|(file, laid)| (&*file.file, &**laid))
            .collect();
        let found = try_together(&lists, &Cancel::new()).expect("it reads");
        // The new records of a file come last in a sample, so only what does not depend on
        // the order is compared when there are any.
        let saved: Vec<String> = opened.iter().map(Opened::saved).collect();
        let whole = profile(&lines(&saved.concat()), &Cancel::new()).expect("it reads");
        prop_assert_eq!((found.sampled, found.whole), (whole.sampled, whole.whole));
        let shares = |profile: &Profile| {
            let fields = profile.fields.iter();
            let mut all: Vec<_> = fields
                .map(|field| (field.path.to_string(), field.presence.to_string()))
                .collect();
            all.sort();
            all
        };
        prop_assert_eq!(shares(&found), shares(&whole));
        if files.iter().all(|(_, steps)| steps.is_empty()) {
            prop_assert_eq!(found, whole);
        }
    }
}

/// Also where only a part is read, and where the index is not at the end.
#[test]
fn one_large_list_is_todays_profile() {
    let source = Repeated::lines(r#"{"a":1}"#, 4_096, 40_000);
    assert!(source.size() > SAMPLE_AFTER_INDEX_UNDER_BYTES);
    let today = profile(&of(&source), &Cancel::new()).expect("it reads");
    assert!(!today.whole);
    assert_eq!(together(&[&of(&source)]), today);

    // Small and indexed, with more records than a sample has.
    let text: String = (0..30_000).map(|n| format!("{{\"a\":{n}}}\n")).collect();
    let today = profile(&lines(&text), &Cancel::new()).expect("it reads");
    assert!(!today.whole);
    assert_eq!(together(&[&lines(&text)]), today);

    // One record that takes nearly all: few places have any, and one list is not filled up.
    let huge = format!("{{\"h\":\"{}\"}}\n", "x".repeat(70 * MIB as usize));
    let text = "{\"a\":1}\n".repeat(150) + &huge;
    let today = profile(&lines(&text), &Cancel::new()).expect("it reads");
    assert_eq!(today.sampled, 100);
    assert_eq!(together(&[&lines(&text)]), today);

    let text = format!("[{}{{\"a\":1}}]", " ".repeat(65 * MIB as usize));
    let document = || {
        let bytes = Arc::new(text.as_bytes().to_vec());
        Containers::new().document(bytes, 0).expect("it opens")
    };
    let today = profile(&*document(), &Cancel::new()).expect("it reads");
    assert!(today.provisional);
    assert_eq!(together(&[&*document()]), today);
}

// ---------------------------------------------------------------- several lists

#[test]
fn shares_are_of_all_records() {
    let with = lines(&"{\"a\":1,\"b\":1}\n".repeat(1_000));
    let without = lines(&"{\"b\":2}\n".repeat(9_000));
    let found = together(&[&with, &without]);
    assert_eq!((found.sampled, found.whole), (10_000, true));
    assert_eq!(field(&found, "a").presence, 0.1);
    assert_eq!(field(&found, "b").presence, 1.0);
    let values: Vec<f64> = field(&found, "b")
        .values
        .iter()
        .map(|one| one.share)
        .collect();
    assert_eq!(values, [0.9, 0.1]);
    let texts: Vec<_> = found
        .suggestions
        .iter()
        .map(|one| (&*one.text, one.share))
        .collect();
    assert!(texts.contains(&("b == 1", 0.1)), "{texts:?}");

    // By its bytes alone the second one would have room for a part of its records only.
    let padding = " ".repeat(2_000);
    let with = lines(&format!("{{\"a\":1}}{padding}\n").repeat(1_000));
    let without = lines(&"{\"b\":1}\n".repeat(9_000));
    let found = together(&[&with, &without]);
    assert_eq!((found.sampled, found.whole), (10_000, true));
    assert_eq!(field(&found, "a").presence, 0.1);
}

#[test]
fn a_later_list_adds_its_fields_behind() {
    let one = lines("{\"b\":{\"x\":1},\"a\":1}\n");
    let other = lines("{\"c\":1,\"a\":1,\"b\":{\"y\":1}}\n");
    assert_eq!(
        paths(&together(&[&one, &other])),
        ["b", "b.x", "b.y", "a", "c"]
    );
    assert_eq!(
        paths(&together(&[&other, &one])),
        ["c", "a", "b", "b.y", "b.x"]
    );
}

#[test]
fn each_file_has_its_records() {
    // 1 GiB, and 200 files of 1,000 records.
    let large = Repeated::lines(r#"{"large":1}"#, 1 << 10, 1 << 20);
    let mut lists: Vec<Box<dyn Container>> = vec![Box::new(of(&large))];
    for number in 0..200 {
        lists.push(Box::new(lines(
            &format!("{{\"f{number}\":1}}\n").repeat(1_000),
        )));
    }
    let all: Vec<&dyn Container> = lists.iter().map(|list| &**list).collect();
    let found = together(&all);
    assert!(!found.whole && !found.provisional);
    let sampled = found.sampled as f64;
    let count = |path: &str| (field(&found, path).presence * sampled).round() as u64;
    for number in 0..200 {
        assert_eq!(count(&format!("f{number}")), LEAST, "file {number}");
    }
    let of_large = count("large");
    assert!(of_large <= SAMPLE_MAX_RECORDS, "{of_large}");
    assert!(of_large > SAMPLE_MAX_RECORDS * 9 / 10, "{of_large}");
    assert!(found.sampled <= SAMPLE_MAX_RECORDS + 200 * LEAST);
}

/// Of a list from which few records are taken, few bytes are read, and they come from all over it.
#[test]
fn a_large_list_is_not_read_for_few_records() {
    let large = Repeated::lines(r#"{"a":1}"#, 1 << 10, 1 << 27);
    // The last of its seven places have a field that the first ones have not.
    let small = Repeated::with_head(
        &"{\"b\":1}\n".repeat(4 << 20),
        r#"{"c":1}"#,
        1 << 10,
        30_000,
    );
    assert!(small.size() < SAMPLE_AFTER_INDEX_UNDER_BYTES);
    let list = of(&small);
    list.index(&Cancel::new()).expect("an index");
    let _ = std::mem::take(&mut *small.read.lock().expect("no panic"));
    let found = together(&[&of(&large), &list]);
    let of_small = ["b", "c"].map(|path| {
        let share = field(&found, path).presence;
        (share * found.sampled as f64).round() as u64
    });
    assert_eq!(of_small.iter().sum::<u64>(), LEAST);
    assert!(of_small.iter().all(|&count| count >= 8), "{of_small:?}");
    let read = *small.read.lock().expect("no panic");
    assert!(read < small.size() / 3, "{read} of {}", small.size());
}

/// A list with a few records more than are taken is read once, and gives them evenly.
#[test]
fn a_small_list_gives_its_records_evenly() {
    let large = Repeated::lines(r#"{"a":1}"#, 1 << 10, 1 << 20);
    let text: String = (0..200).map(|n| format!("{{\"n\":{n}}}\n")).collect();
    let found = together(&[&of(&large), &lines(&text)]);
    let mut seen: Vec<u64> = Vec::new();
    for one in &field(&found, "n").values {
        if let Scalar::Number(text) = &one.value {
            seen.push(text.parse().expect("a number"));
        }
    }
    // The most frequent ones, which are the first of them.
    assert_eq!(seen, (0..12).map(|at| at * 10 + 9).collect::<Vec<_>>());
    let numbers = field(&found, "n").numbers.clone().expect("numbers");
    assert_eq!((&*numbers.minimum, &*numbers.maximum), ("9", "199"));
}

/// Records of very different sizes: the places of a sample can all lie in one of them.
#[test]
fn records_of_very_different_sizes_are_enough() {
    let many = Repeated::lines(r#"{"many":1}"#, 1 << 10, 1 << 27);
    // In a list that is read once, and in one with places.
    let all = [(30, 0), (0, 30), (10, 20), (20, 0), (3, 10)];
    for (bytes, cases) in [(300_000, &all[..]), (8 * MIB as usize, &all[..2])] {
        let huge = format!("{{\"h\":\"{}\"}}\n", "x".repeat(bytes));
        for &(before, after) in cases {
            let small = |numbers: std::ops::Range<u64>| -> String {
                numbers.map(|n| format!("{{\"a\":{n}}}\n")).collect()
            };
            let text = small(0..before) + &huge + &small(before..before + after);
            let found = together(&[&of(&many), &lines(&text)]);
            let of_file = |path: &str| {
                let mut fields = found.fields.iter();
                let field = fields.find(|field| field.path.to_string() == path);
                let share = field.map_or(0.0, |field| field.presence);
                (share * found.sampled as f64).round() as u64
            };
            let all = before + after + 1;
            // None of them twice.
            assert!(of_file("h") <= 1);
            let most = field(&found, "a").values[0].share * found.sampled as f64;
            assert_eq!(most.round() as u64, 1);
            let taken = of_file("a") + of_file("h");
            assert_eq!(taken, LEAST.min(all), "{bytes}, {before}, {after}");
        }
    }
}

#[test]
fn whole_only_when_all_are() {
    let small = || lines("{\"a\":1}\n");
    let state = |profile: &Profile| (profile.whole, profile.provisional, profile.partly);
    assert_eq!(
        state(&together(&[&small(), &small()])),
        (true, false, false)
    );

    let large = Repeated::lines(r#"{"b":1}"#, 4_096, 40_000);
    let found = together(&[&small(), &of(&large)]);
    assert_eq!(state(&found), (false, false, false));

    let text = format!("[{}{{\"a\":1}}]", " ".repeat(65 * MIB as usize));
    let bytes = Arc::new(text.into_bytes());
    let document = Containers::new().document(bytes, 0).expect("it opens");
    let found = together(&[&small(), &*document]);
    assert_eq!(state(&found), (false, true, false));
    assert_eq!(state(&together(&[&*document, &small()])), state(&found));
    document.index(&Cancel::new()).expect("an index");
    let found = together(&[&small(), &*document]);
    assert_eq!((state(&found), found.sampled), ((true, false, false), 2));

    // As far as their indexes have come, the first records of each, by its part.
    let half_indexed = || {
        let bytes = Arc::new(StopsAt {
            text: format!(
                "[{}1{}]",
                "1,".repeat(30_000),
                " ".repeat(70 * MIB as usize)
            )
            .into_bytes(),
            stop: Cancel::new(),
        });
        let document = Containers::new().document(Arc::clone(&bytes) as Arc<dyn ReadAt>, 0);
        let document = document.expect("it opens");
        assert!(document.index(&bytes.stop).is_err());
        assert!(document.progress().records > SAMPLE_MAX_RECORDS);
        document
    };
    let found = together(&[&*half_indexed(), &*half_indexed()]);
    assert_eq!(state(&found), (false, true, false));
    assert_eq!(found.sampled, SAMPLE_MAX_RECORDS);

    let names: Vec<String> = (0..1_001).map(|n| format!("\"n{n}\":1")).collect();
    let wide = lines(&format!("{{\"a\":{{{}}}}}\n", names.join(",")));
    assert_eq!(state(&together(&[&wide, &small()])), (true, false, true));
}

/// As many as a sample has are read whole, and with one more none of the lists has too many.
#[test]
fn a_sample_has_room_for_so_many() {
    let half = SAMPLE_MAX_RECORDS as usize / 2;
    let list = |count: usize| lines(&"[1]\n".repeat(count));
    let found = together(&[&list(half), &list(half)]);
    assert_eq!((found.sampled, found.whole), (SAMPLE_MAX_RECORDS, true));
    let found = together(&[&list(half), &list(half + 1)]);
    assert!(!found.whole && found.sampled <= SAMPLE_MAX_RECORDS);
}

/// The new records of a file are in when there is room for them beside all others.
#[test]
fn new_records_need_room() {
    let half = SAMPLE_MAX_RECORDS as usize / 2;
    let mut one = overlay_support::lines(&"[1]\n".repeat(half));
    let other = lines(&"[1]\n".repeat(half - 1));
    let root = one.root();
    let found = |one: &Opened| {
        let laid = one.changes.overlay().over(&root);
        let lists: [(&dyn Container, &dyn Laid); 2] = [(&*one.file, &*laid), (&other, &Untouched)];
        let profile = try_together(&lists, &Cancel::new()).expect("it reads");
        let has_new = paths(&profile).contains(&"new".to_owned());
        (profile.sampled, profile.whole, has_new)
    };
    one.new_record(&root, None, insert("{\"new\":1}"));
    assert_eq!(found(&one), (SAMPLE_MAX_RECORDS, true, true));
    one.new_record(&root, None, insert("{\"new\":1}"));
    assert_eq!(found(&one), (SAMPLE_MAX_RECORDS - 1, false, false));
}

/// Also where each list has only its part of the sample.
#[test]
fn new_records_need_room_in_the_part_of_their_list() {
    let large = Repeated::lines(r#"{"a":1}"#, 1 << 10, 1 << 20);
    let mut file = overlay_support::lines(&"[1]\n".repeat(15));
    let root = file.root();
    let has_new = |file: &Opened| {
        let laid = file.changes.overlay().over(&root);
        let lists: [(&dyn Container, &dyn Laid); 2] =
            [(&of(&large), &Untouched), (&*file.file, &*laid)];
        let profile = try_together(&lists, &Cancel::new()).expect("it reads");
        paths(&profile).contains(&"new".to_owned())
    };
    for _ in 15..LEAST {
        file.new_record(&root, None, insert("{\"new\":1}"));
    }
    assert!(has_new(&file));
    file.new_record(&root, None, insert("{\"new\":1}"));
    assert!(!has_new(&file));
}

/// Nobody can say what stands in a list that cannot be read, so the caller hears which one it is.
#[test]
fn the_list_that_fails_is_named() {
    struct Broken;
    impl ReadAt for Broken {
        fn size(&self) -> u64 {
            100
        }
        fn read_at(&self, _offset: u64, _buffer: &mut [u8]) -> Result<usize, Error> {
            Err(Error::Changed)
        }
    }
    let good = lines("{\"a\":1}\n");
    let broken = Lines::new(Arc::new(Broken), 0, None);
    let lists: [(&dyn Container, &dyn Laid); 3] = [
        (&good, &Untouched),
        (&broken, &Untouched),
        (&good, &Untouched),
    ];
    let failed = try_together(&lists, &Cancel::new()).expect_err("it cannot be read");
    assert!(matches!(failed, (1, Error::Changed)), "{failed:?}");

    let cancel = Cancel::new();
    cancel.cancel();
    let stopped = try_together(&lists[..1], &cancel).expect_err("it is stopped");
    assert!(matches!(stopped, (0, Error::Cancelled)), "{stopped:?}");
    let nothing = together(&[]);
    assert_eq!((nothing.sampled, nothing.fields.len()), (0, 0));
}
