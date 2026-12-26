//! The index of a container in a document, as it lies in a session (design spec,
//! section 6, "Index cache").
//!
//! A saved index holds, with all numbers little-endian:
//!
//! | Part | Bytes |
//! |---|---|
//! | [`FORMAT`], [`VERSION`] | 8 + 4 |
//! | index step, and the two sizes from which more records are kept | 8 each |
//! | SHA-256 of the container path | 32 |
//! | the identity of the file, as in the index of lines | 85 |
//! | 0 for a list and 1 for an object | 8 |
//! | where the value starts and ends, its number of records | 8 each |
//! | how many of each of the next three kinds follow | 8 each |
//! | the starts of the records 64, 128 and so on, counted from 0 | 8 each |
//! | other records: index and start | 16 each |
//! | large records: number, start, start and end of the name or 0, start and end of the text | 48 each |
//! | the seal | 32 |
//!
//! The chunks are not saved, because they follow from the rest.
//!
//! No function here fails: without a usable index it is built again.

use std::sync::Arc;

use crate::container::Record;
use crate::doc::marks::{Finished, KEEP_AFTER_BYTES, KEEP_WHOLE_ABOVE_BYTES, Marks};
use crate::kind::ContainerKind;
use crate::limits::{INDEX_STEP, SESSION_INDEX_MIN_FILE_BYTES};
use crate::path::ContainerPath;
use crate::record::RecordNumber;
use crate::saved::{self, CHECK_BYTES, IndexFolder, Unusable, identity_bytes};
use crate::source::Identity;
use crate::span::Span;

const FORMAT: &[u8; 8] = b"bigjsond";
const VERSION: u32 = 1;

/// The numbers before the marks.
const FACTS: u64 = 7;
/// The numbers of a large record.
const LARGE: usize = 6;

/// Where the indexes of one file are kept.
#[derive(Clone)]
pub(super) struct SavedIn {
    folder: IndexFolder,
    identity: Identity,
    /// The smallest container whose index is saved.
    pub(super) min_bytes: u64,
}

/// What a container that is opened knows of itself.
pub(super) struct Wanted<'a> {
    pub(super) path: &'a ContainerPath,
    pub(super) kind: ContainerKind,
    pub(super) start: u64,
    /// Its end, when it was found on the way to it.
    pub(super) end: Option<u64>,
    /// The end of the text that it lies in.
    pub(super) limit: u64,
    /// The size of the file.
    pub(super) file_bytes: u64,
}

impl SavedIn {
    pub(super) fn new(folder: IndexFolder, identity: Identity) -> Self {
        Self {
            folder,
            identity,
            min_bytes: SESSION_INDEX_MIN_FILE_BYTES,
        }
    }

    /// Whether a value of this size in a file of that size is kept here. An identity
    /// of another size is that of another file.
    fn takes(&self, bytes: u64, file_bytes: u64) -> bool {
        bytes >= self.min_bytes && file_bytes == self.identity.size
    }

    /// Saves an index whose path is known.
    pub(super) fn save(&self, index: &Finished) {
        if let Some(path) = &index.path
            && self.takes(index.span.len(), index.file_bytes)
        {
            let _ = self
                .folder
                .save_index(path, to_bytes(index, path, &self.identity));
        }
    }

    /// The saved index, if there is one that fits.
    pub(super) fn load(&self, wanted: &Wanted<'_>) -> Option<Finished> {
        let most = wanted.end.unwrap_or(wanted.limit) - wanted.start;
        if !self.takes(most, wanted.file_bytes) {
            return None;
        }
        // No index of a value of this size is larger.
        let numbers = FACTS
            + (most / INDEX_STEP + 1)
            + 2 * (most / KEEP_AFTER_BYTES + 1)
            + LARGE as u64 * (most / KEEP_WHOLE_ABOVE_BYTES + 1);
        let header = header(wanted.path, &self.identity);
        let max = header.len() as u64 + 8 * numbers + CHECK_BYTES as u64;
        let content = self.folder.read_index(wanted.path, max);
        match content.and_then(|content| read(&content, &header, wanted)) {
            Ok(index) => Some(index),
            Err(Unusable::Other) => None,
            Err(Unusable::Damaged) => {
                self.folder.remove_index(wanted.path);
                None
            }
        }
    }
}

/// Everything before the numbers. A saved index is for this state of the file and
/// this container exactly when this is equal.
fn header(path: &ContainerPath, identity: &Identity) -> Vec<u8> {
    let mut bytes = FORMAT.to_vec();
    bytes.extend(VERSION.to_le_bytes());
    for number in [INDEX_STEP, KEEP_AFTER_BYTES, KEEP_WHOLE_ABOVE_BYTES] {
        bytes.extend(number.to_le_bytes());
    }
    bytes.extend(saved::hash_of(path));
    bytes.extend(identity_bytes(identity));
    bytes
}

fn to_bytes(index: &Finished, path: &ContainerPath, identity: &Identity) -> Vec<u8> {
    let marks = &*index.marks;
    let facts = [
        u64::from(index.kind == ContainerKind::Object),
        index.span.start,
        index.span.end,
        index.count,
        marks.steps.len() as u64,
        marks.between.len() as u64,
        marks.large.len() as u64,
    ];
    let between = marks
        .between
        .iter()
        .flat_map(|&(index, start)| [index, start]);
    let large = marks.large.iter().flat_map(|record| {
        let key = record.key.unwrap_or(Span::new(0, 0));
        [
            record.number.exact().unwrap_or(0),
            record.start,
            key.start,
            key.end,
            record.text_start,
            record.text_end.unwrap_or(0),
        ]
    });
    let numbers = facts.into_iter().chain(marks.steps.iter().copied());
    let mut bytes = header(path, identity);
    bytes.extend(
        numbers
            .chain(between)
            .chain(large)
            .flat_map(u64::to_le_bytes),
    );
    bytes
}

fn read(content: &[u8], header: &[u8], wanted: &Wanted<'_>) -> Result<Finished, Unusable> {
    let Some(numbers) = content.strip_prefix(header) else {
        let same_format = FORMAT.len() + size_of_val(&VERSION);
        return Err(if content.starts_with(&header[..same_format]) {
            Unusable::Other
        } else {
            Unusable::Damaged
        });
    };
    let (numbers, []) = numbers.as_chunks::<8>() else {
        return Err(Unusable::Damaged);
    };
    let index = read_numbers(numbers, wanted).ok_or(Unusable::Damaged)?;
    if index.span.start != wanted.start {
        // Of two members with one name, a path leads to one. This is the other one.
        return Err(Unusable::Other);
    }
    if is_sound(&index, wanted) {
        Ok(index)
    } else {
        Err(Unusable::Damaged)
    }
}

/// `None` when there are not as many numbers as they say.
fn read_numbers(numbers: &[[u8; 8]], wanted: &Wanted<'_>) -> Option<Finished> {
    let (facts, marks) = numbers.split_first_chunk::<{ FACTS as usize }>()?;
    let number = |bytes: &[u8; 8]| u64::from_le_bytes(*bytes);
    let [kind, start, end, count, steps, between, large] = facts.map(|bytes| number(&bytes));
    let kind = match kind {
        0 => ContainerKind::List,
        1 => ContainerKind::Object,
        _ => return None,
    };
    // Each is compared with what is there before anything is made of that size.
    let (steps, rest) = marks.split_at_checked(usize::try_from(steps).ok()?)?;
    let between = usize::try_from(between).ok()?.checked_mul(2)?;
    let (between, rest) = rest.split_at_checked(between)?;
    if usize::try_from(large).ok()?.checked_mul(LARGE)? != rest.len() {
        return None;
    }
    let (between, _) = between.as_chunks::<2>();
    let (large, _) = rest.as_chunks::<LARGE>();
    let large = large.iter().map(|record| {
        let [place, start, key_start, key_end, text_start, text_end] = record.map(|n| number(&n));
        // A span never ends before it starts.
        let is_whole = key_start <= key_end && text_start <= text_end;
        is_whole.then(|| Record {
            start,
            number: RecordNumber::Exact(place),
            key: (key_end > 0).then(|| Span::new(key_start, key_end)),
            text_start,
            text_end: Some(text_end),
        })
    });
    let marks = Marks {
        steps: steps.iter().map(number).collect(),
        between: between
            .iter()
            .map(|[index, start]| (number(index), number(start)))
            .collect(),
        large: large.collect::<Option<_>>()?,
    };
    (start <= end).then(|| Finished {
        path: Some(wanted.path.clone()),
        file_bytes: wanted.file_bytes,
        span: Span::new(start, end),
        kind,
        count,
        marks: Arc::new(marks),
    })
}

/// Whether this can be the index of such a container. The seal was right, so only a
/// fault in the program that wrote it can cause `false`. What a record says is not
/// read here.
fn is_sound(index: &Finished, wanted: &Wanted<'_>) -> bool {
    let (span, count, marks) = (index.span, index.count, &*index.marks);
    let is_the_same = index.kind == wanted.kind
        && span.end <= wanted.limit
        && wanted.end.is_none_or(|end| end == span.end)
        && count <= span.len();
    let is_complete = marks.steps.len() as u64 == count.saturating_sub(1) / INDEX_STEP;
    is_the_same
        && is_complete
        // A record takes at least a byte.
        && marks
            .steps
            .first()
            .is_none_or(|&first| first >= span.start + INDEX_STEP)
        && marks.steps.iter().all(|&start| span.contains(start))
        && marks
            .steps
            .is_sorted_by(|one, next| one < next && next - one >= INDEX_STEP)
        && marks.between.is_sorted_by(|one, next| one < next)
        && marks.between.iter().all(|&(at, start)| {
            let is_other = at < count && !at.is_multiple_of(INDEX_STEP);
            is_other && span.contains(start) && lies_between(marks, at, start, start)
        })
        && marks.large.is_sorted_by(|one, next| {
            one.number.exact() < next.number.exact() && one.text_end <= Some(next.start)
        })
        && marks.large.iter().all(|record| {
            is_sound_record(record, index)
                && record.number.exact().is_some_and(|number| {
                    let end = record.text_end.unwrap_or(record.start);
                    lies_between(marks, number - 1, record.start, end)
                })
        })
}

/// Whether a record with this index can go from `start` to `end`, by the other kept
/// ones.
fn lies_between(marks: &Marks, index: u64, start: u64, end: u64) -> bool {
    let fits_before = marks.up_to_index(index).is_none_or(|(known, known_start)| {
        if known == index {
            known_start == start
        } else {
            known_start < start
        }
    });
    let after = marks.after_index(index);
    fits_before && after.is_none_or(|next| next > start && next >= end)
}

fn is_sound_record(record: &Record, index: &Finished) -> bool {
    let number = record.number.exact().unwrap_or(0);
    let end = record.text_end.unwrap_or(0);
    let is_named_right = match (index.kind, record.key) {
        (ContainerKind::List, None) => record.text_start == record.start,
        (ContainerKind::Object, Some(key)) => {
            key.start == record.start && key.end <= record.text_start
        }
        _ => false,
    };
    (1..=index.count).contains(&number)
        && is_named_right
        && record.start >= index.span.start
        && end <= index.span.end
        // A walk takes every other record for a smaller one.
        && end - record.start > KEEP_WHOLE_ABOVE_BYTES
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::SystemTime;

    use proptest::prelude::*;
    use tempfile::TempDir;

    use super::*;
    use crate::cancel::Cancel;
    use crate::container::{Chunk, Container, Direction, Found, LongRecords, Place, Query, Walk};
    use crate::doc::Containers;
    use crate::doc::value::Sizes;
    use crate::generated::{self, Json, json, spaces};
    use crate::path::PathStep;
    use crate::saved::Seal;

    fn identity(bytes: &[u8]) -> Identity {
        Identity {
            size: bytes.len() as u64,
            modified: SystemTime::UNIX_EPOCH,
            head: [1; 32],
            tail: [2; 32],
        }
    }

    fn folder(place: &TempDir) -> IndexFolder {
        IndexFolder::new(place.path().join("9c1e5b0a77d2f413"), Seal::new([1; 32]))
    }

    /// One record after the other: as many facts about each as a walk gives.
    type Walks = Vec<(Record, u32, Option<String>, Option<Vec<u8>>)>;

    fn walk(container: &dyn Container, chunk: &Chunk) -> Walks {
        let (cancel, alone) = (Cancel::new(), Mutex::new(()));
        let how = Walk {
            cancel: &cancel,
            alone: &alone,
            long: &LongRecords::default(),
        };
        let mut found = Vec::new();
        let count = container.walk(chunk, how, &mut |walked| {
            let key = walked.key.map(|key| key.into_owned());
            let text = walked.text.map(<[u8]>::to_vec);
            found.push((walked.record, walked.position, key, text));
            Ok(())
        });
        assert_eq!(count.expect("it reads") as usize, found.len());
        found
    }

    fn ask(container: &dyn Container, from: Place, direction: Direction) -> Result<Found, String> {
        let query = Query {
            from,
            direction,
            count: 3,
            inclusive: true,
        };
        let found = container.records(&query, &Cancel::new());
        found.map_err(|error| error.to_string())
    }

    /// Every answer of a container with a saved index is that of the one whose index
    /// was just built.
    fn assert_same(saved: &dyn Container, new: &dyn Container) {
        assert_eq!(saved.kind(), new.kind());
        assert_eq!(saved.extent(), new.extent());
        assert_eq!(saved.progress(), new.progress());
        assert_eq!(saved.syntax_error(), new.syntax_error());
        assert_eq!(saved.chunks(), new.chunks());
        for index in 0..=new.chunks().known {
            let chunk = new.chunk(index);
            assert_eq!(saved.chunk(index), chunk);
            let Some(chunk) = chunk else { continue };
            let walked = walk(new, &chunk);
            assert_eq!(walk(saved, &chunk), walked);
            let positions: Vec<u32> = (0..walked.len() as u32).step_by(7).collect();
            let pick = |from: &dyn Container| from.pick(&chunk, &positions, &Cancel::new());
            assert_eq!(pick(saved).expect("it reads"), pick(new).expect("it reads"));
        }
        let extent = new.extent().span;
        let step = usize::try_from(extent.len() / 20).expect("it is small") + 1;
        for offset in (extent.start..extent.end + 2).step_by(step) {
            assert_eq!(saved.chunk_at(offset), new.chunk_at(offset));
            for from in [
                Place::Offset(offset),
                Place::Record(offset),
                Place::Number(offset),
            ] {
                for direction in [Direction::Forward, Direction::Backward] {
                    assert_eq!(ask(saved, from, direction), ask(new, from, direction));
                }
            }
        }
    }

    fn many() -> impl Strategy<Value = Json> {
        prop_oneof![
            2 => prop::collection::vec(json(), 0..200).prop_map(Json::List),
            2 => prop::collection::vec((generated::string(), json()), 0..200)
                .prop_map(Json::Object),
            1 => json(),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

        #[test]
        fn saved_equals_new_in_small_chunks(
            value in many(),
            spaces in spaces(),
            chunk_bytes in 1..600_u64,
            read_bytes in 1..100_u64,
        ) {
            let place = tempfile::tempdir().expect("a folder");
            let text = Arc::new(value.spaced(&spaces).into_bytes());
            let sizes = Sizes { chunk_bytes, read_bytes };
            let open = || {
                let kept = folder(&place);
                let containers = Containers::saved_with_sizes(sizes, kept, identity(&text), 0);
                let root = containers.document(text.clone(), 0).expect("it opens");
                (containers, root)
            };
            let (_, new) = open();
            prop_assert!(!new.progress().done);
            new.index(&Cancel::new()).expect("it reads");
            let (containers, saved) = open();
            prop_assert!(saved.progress().done);
            assert_same(&*saved, &*new);

            // The first container inside it.
            let records = ask(&*new, Place::Number(1), Direction::Forward).expect("it reads");
            let Some(first) = records.records.first() else { return Ok(()) };
            let inside = ContainerPath::Inside { record: first.start, steps: vec![] };
            if let Ok(new) = containers.open(&*saved, &inside, &Cancel::new()) {
                prop_assert!(!new.progress().done);
                new.index(&Cancel::new()).expect("it reads");
                let (containers, root) = open();
                let saved = containers.open(&*root, &inside, &Cancel::new()).expect("it opens");
                prop_assert!(saved.progress().done);
                assert_same(&*saved, &*new);
            }
        }
    }

    /// A list or an object with records that are kept for each of the three reasons.
    fn varied(is_object: bool) -> Vec<u8> {
        let small = std::iter::repeat_n(1, 100);
        let large = [300 << 10];
        let middle = std::iter::repeat_n(200 << 10, 12);
        let sizes = small.clone().chain(large).chain(middle).chain(small);
        let records = sizes.enumerate().map(|(at, size)| {
            let value = format!("\"{}\"", "x".repeat(size));
            if is_object {
                format!("\"m{at}\":{value}")
            } else {
                value
            }
        });
        let records = records.collect::<Vec<_>>().join(",");
        let text = if is_object {
            format!("{{{records}}}")
        } else {
            format!("[{records}]")
        };
        text.into_bytes()
    }

    #[test]
    fn a_wrong_index_is_not_believed() {
        type Change = fn(&mut Finished, &mut Marks);
        // Each of them has the right seal.
        let changes: [(&str, Change); 25] = [
            ("another kind", |index, _| {
                index.kind = match index.kind {
                    ContainerKind::List => ContainerKind::Object,
                    ContainerKind::Object => ContainerKind::List,
                };
            }),
            ("an end behind the file", |index, _| index.span.end += 1),
            ("an early end", |index, _| {
                index.span.end = index.span.start + 10
            }),
            ("more records than steps", |index, _| index.count += 64),
            ("fewer records than steps", |index, _| index.count -= 64),
            ("more records than bytes", |index, marks| {
                index.count = 64 * index.span.end;
                marks.steps.clear();
            }),
            ("a step too few", |_, marks| marks.steps.truncate(2)),
            ("steps that go down", |_, marks| marks.steps.swap(0, 1)),
            ("two equal steps", |_, marks| {
                marks.steps[1] = marks.steps[0]
            }),
            ("steps too near", |_, marks| {
                marks.steps[2] = marks.steps[1] + 63
            }),
            ("a step too near to the start", |_, marks| {
                marks.steps[0] = 63
            }),
            ("a step behind the value", |index, marks| {
                *marks.steps.last_mut().expect("there is one") = index.span.end;
            }),
            ("another record at a step", |_, marks| {
                marks.between[0].0 = 128
            }),
            ("another record behind the last", |index, marks| {
                marks.between.last_mut().expect("there is one").0 = index.count;
            }),
            ("another record before its step", |_, marks| {
                marks.between[0].1 = marks.steps[0];
            }),
            ("another record behind the next step", |_, marks| {
                marks.between.last_mut().expect("there is one").1 = marks.steps[1] + 1;
            }),
            ("other records that go down", |_, marks| {
                marks.between.swap(0, 1)
            }),
            ("a large record that is small", |_, marks| {
                let record = &mut marks.large[0];
                record.text_end = Some(record.text_start + 1);
            }),
            ("a large record behind the end", |index, marks| {
                marks.large[0].text_end = Some(index.span.end + 1);
            }),
            ("a large record over the next ones", |index, marks| {
                marks.large[0].text_end = Some(index.span.end - 10);
            }),
            ("a large record without a number", |_, marks| {
                marks.large[0].number = RecordNumber::Exact(0);
            }),
            ("a large record behind the last", |index, marks| {
                marks.large[0].number = RecordNumber::Exact(index.count + 1);
            }),
            ("a large record with a wrong name", |_, marks| {
                let record = &mut marks.large[0];
                record.key = match record.key {
                    Some(_) => None,
                    None => Some(Span::new(record.start, record.start + 1)),
                };
            }),
            ("a large record that starts elsewhere", |_, marks| {
                marks.large[0].text_start += 1;
                marks.large[0].start += 300;
            }),
            ("a large record twice", |_, marks| {
                let record = marks.large[0];
                marks.large.push(record);
            }),
        ];
        for is_object in [false, true] {
            let place = tempfile::tempdir().expect("a folder");
            let text = Arc::new(varied(is_object));
            let open = || {
                let containers = Containers::saved_in(folder(&place), identity(&text));
                containers.document(text.clone(), 0).expect("it opens")
            };
            let new = open();
            new.index(&Cancel::new()).expect("it reads");
            let size = text.len() as u64;
            let wanted = Wanted {
                path: &ContainerPath::File,
                kind: new.kind(),
                start: 0,
                end: None,
                limit: size,
                file_bytes: size,
            };
            let kept = SavedIn::new(folder(&place), identity(&text));
            let sound = || kept.load(&wanted).expect("it was saved");
            let marks = sound().marks;
            assert_eq!(
                (marks.steps.len(), marks.between.len(), marks.large.len()),
                (3, 2, 1),
                "every kind is there"
            );
            let save = |content: Vec<u8>| {
                let saved = folder(&place).save_index(&ContainerPath::File, content);
                assert_eq!(saved.expect("it writes"), Some(()));
            };
            let is_built_again = |what: &str| {
                let root = open();
                assert!(!root.progress().done, "{what} is believed");
                root.index(&Cancel::new()).expect("it reads");
                assert_eq!(root.progress(), new.progress());
                assert!(open().progress().done, "it is not saved after {what}");
            };
            for (what, change) in &changes {
                let mut index = sound();
                let mut marks = (*index.marks).clone();
                change(&mut index, &mut marks);
                index.marks = Arc::new(marks);
                save(to_bytes(&index, &ContainerPath::File, &identity(&text)));
                is_built_again(what);
            }

            let content = to_bytes(&sound(), &ContainerPath::File, &identity(&text));
            let numbers = header(&ContainerPath::File, &identity(&text)).len();
            for (what, length) in [("less", 8), ("a part of a number less", 1)] {
                save(content[..content.len() - length].to_vec());
                is_built_again(what);
            }
            save([&content[..], &[0; 8]].concat());
            is_built_again("more");
            // Each count, and the kind.
            for number in [0, 3, 4, 5, 6] {
                for value in [u64::MAX, 1 << 61, 1 << 40] {
                    let mut content = content.clone();
                    let at = numbers + 8 * number;
                    content[at..at + 8].copy_from_slice(&value.to_le_bytes());
                    save(content);
                    is_built_again("a wrong count");
                }
            }
            let mut other_version = content.clone();
            other_version[8] += 1;
            save(other_version);
            is_built_again("another version");
        }
    }

    #[test]
    fn an_identity_of_another_size_saves_nothing() {
        let place = tempfile::tempdir().expect("a folder");
        let text = Arc::new(varied(false));
        let containers = Containers::new();
        let root = containers.document(text.clone(), 0).expect("it opens");
        root.index(&Cancel::new()).expect("it reads");
        let mut larger = identity(&text);
        larger.size += 1;
        let folder = folder(&place);
        containers.keep_in(folder.clone(), larger);
        assert_eq!(folder.record_index(&ContainerPath::File), None);
        containers.keep_in(folder.clone(), identity(&text));
        assert!(folder.record_index(&ContainerPath::File).is_some());
    }

    #[test]
    fn two_members_with_one_name_do_not_mix() {
        let place = tempfile::tempdir().expect("a folder");
        // A path takes the last one. The saved index is that of the first one, as if
        // a pass had met it on its way.
        let text = Arc::new(br#"{"r":{"a":[1,2,3],"a":[4,5]}}"#.to_vec());
        let path = |name: &str| ContainerPath::Inside {
            record: 1,
            steps: vec![PathStep::Key(name.to_owned())],
        };
        let mut kept = SavedIn::new(folder(&place), identity(&text));
        kept.min_bytes = 0;
        kept.save(&Finished {
            path: Some(path("a")),
            file_bytes: text.len() as u64,
            span: Span::new(10, 17),
            kind: ContainerKind::List,
            count: 3,
            marks: Arc::default(),
        });
        // The end of a member of a very large object is not known when it is opened.
        let load = |start| {
            let index = kept.load(&Wanted {
                path: &path("a"),
                kind: ContainerKind::List,
                start,
                end: None,
                limit: text.len() as u64,
                file_bytes: text.len() as u64,
            });
            index.map(|index| index.count)
        };
        assert_eq!(load(22), None);
        // It is sound, so it is not deleted.
        assert_eq!(load(10), Some(3));
        let open = || {
            let containers =
                Containers::saved_with_sizes(Sizes::default(), folder(&place), identity(&text), 0);
            let root = containers.document(text.clone(), 0).expect("it opens");
            root.index(&Cancel::new()).expect("it reads");
            containers
                .open(&*root, &path("a"), &Cancel::new())
                .expect("it opens")
        };
        let list = open();
        assert!(!list.progress().done);
        list.index(&Cancel::new()).expect("it reads");
        assert_eq!(list.progress().records, 2);
        assert!(open().progress().done);
        assert_eq!(open().progress().records, 2);
    }
}
