use bigjson_text::indexes;
use std::fs;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use proptest::prelude::*;
use sha2::{Digest, Sha256};

use super::format::{
    ASKED, Draft, LIST_MAX_BYTES, List, Piece, What, data_head, open_piece, read_data_head, seal_of,
};
use super::part::{Step, lock};
use super::test_support::*;
use super::{Room, indexed_field};
use crate::cancel::Cancel;
use crate::cond::{Link, SearchIn, compile, compile_chain};
use crate::container::{Chunk, Container};
use crate::error::Error;
use crate::jsonl::Lines;
use crate::limits::{FIELD_INDEX_MIN_CHUNKS, TESTED_RECORD_MAX_BYTES};
use crate::pass::RecordTest;
use crate::path::{ContainerPath, FieldPath, FieldStep};
use crate::saved::{IndexFolder, Seal, hash_of, name_of};
use crate::span::Span;

/// Conditions that a summary answers, that need the values, and that read a record.
const CONDITIONS: [&str; 6] = [
    "a == 3",
    "a != 3 and b contains \"1\"",
    "n >= 100123 and n < 100140",
    "a == 3 or n == 100007",
    "not (b == \"t05\") and $line % 2 == 1",
    "a == 1 and $raw contains \"t1\"",
];

const FIELDS: [&str; 3] = ["a", "b", "n"];

#[track_caller]
fn all_as_the_pass(
    workers: &Workers,
    container: &Arc<dyn Container>,
    indexes: &Arc<super::FieldIndexes>,
) {
    for condition in CONDITIONS {
        same_as_the_pass(workers, container, condition, indexes);
    }
}

// ------------------------------------------------------------- what is indexed

#[test]
fn the_indexed_field() {
    let field = |text: &str| indexed_field(&path(text)).map(|field| field.to_string());
    assert_eq!(field("level").as_deref(), Some("level"));
    assert_eq!(field("user.id").as_deref(), Some("user.id"));
    assert_eq!(field("items[].price").as_deref(), Some("items"));
    assert_eq!(field("a.b[0].c").as_deref(), Some("a.b"));
    assert_eq!(field("a[-1]").as_deref(), Some("a"));
    assert_eq!(
        field(r#"."user-agent""#).as_deref(),
        Some(r#"."user-agent""#)
    );
    assert_eq!(field("."), None);
    assert_eq!(indexed_field(&FieldPath(vec![FieldStep::Each])), None);
    assert_eq!(
        indexed_field(&FieldPath(vec![FieldStep::Position(0)])),
        None
    );

    let names =
        |count: usize, bytes: usize| FieldPath(vec![FieldStep::Key("n".repeat(bytes)); count]);
    for (path, is_field) in [
        (names(64, 1), true),
        (names(65, 1), false),
        (names(64, 64), true),
        (names(1, 4_096), true),
        (names(1, 4_097), false),
        // Two bytes each.
        (FieldPath(vec![FieldStep::Key("é".repeat(2_048))]), true),
        (FieldPath(vec![FieldStep::Key("é".repeat(2_049))]), false),
        (names(1, 0), true),
    ] {
        let expected = is_field.then(|| path.clone());
        assert_eq!(indexed_field(&path), expected);
    }
}

// ----------------------------------------------------------------- the bytes

fn sample_draft() -> Draft {
    let (summary, body) = (vec![5; 3], vec![6; 9]);
    Draft::new(2, Span::new(800, 1_200), 1_207, 11, summary, body).expect("it is small")
}

/// Worked out once. When one of these changes, every index on a disk is one of
/// another format: then the version goes up, and an old index is built again.
#[test]
fn the_bytes_on_the_disk_stay_the_same() {
    let hex = |bytes: &[u8]| -> String {
        let hash = Sha256::digest(bytes);
        hash.iter().map(|byte| format!("{byte:02x}")).collect()
    };
    let container = ContainerPath::File;
    let hash = hash_of(&container);
    let seal = seal_of(&Seal::new([7; 32]), &name_of(&container), &[9; 16]);

    let field = What::Field(path("user.id"));
    let head = data_head(&field, &hash, &[9; 16], &seal);
    let mut expected = b"bigjsonx".to_vec();
    expected.extend([1, 0, 0, 0]);
    expected.extend([0, 0, 0x40, 0, 0, 0, 0, 0]);
    expected.extend([64, 0, 0, 0, 0, 0, 0, 0]);
    expected.extend([9; 16]);
    expected.extend(hash);
    expected.extend([2, 0, 4, 0]);
    expected.extend(b"user");
    expected.extend([2, 0]);
    expected.extend(b"id");
    assert_eq!(head[..head.len() - 32], expected);
    assert_eq!(head[head.len() - 32..], seal.of(&expected));

    let (piece, bytes) = sample_draft().sealed(500, 0x0102, &seal);
    let mut expected = b"bjx-part".to_vec();
    for number in [2_u64, 800, 1_200, 1_207] {
        expected.extend(number.to_le_bytes());
    }
    expected.extend(11_u32.to_le_bytes());
    expected.extend(0x0102_u64.to_le_bytes());
    expected.extend(3_u32.to_le_bytes());
    expected.extend(9_u32.to_le_bytes());
    expected.extend(Sha256::digest([6; 9]));
    let sealed = seal.of(&[&expected[..], &[5; 3]].concat());
    expected.extend(sealed);
    expected.extend([5; 3]);
    expected.extend([6; 9]);
    assert_eq!(bytes, expected);
    assert_eq!((bytes.len(), piece.bytes()), (136, 136));

    let list = List {
        size: 636,
        // Windows counts in steps of 100 ns.
        built: Some(SystemTime::UNIX_EPOCH + Duration::new(3, 400)),
        pieces: vec![piece],
    };
    let bytes = list.to_bytes(&seal);
    assert_eq!(bytes.len() as u64, List::max_bytes(136));
    assert_eq!(
        [hex(&head), hex(&bytes)],
        [
            "c200c284dd06e8374da09392b5ab9eb65bc9cde3a0b62c860c52ed9bc5c2a0a0".to_owned(),
            "3edea95ee568ab907909ed5335afa0bc0760f80a8edc369105dea45068ffed9a".to_owned(),
        ]
    );

    // The names of the files.
    let site = Site::new();
    site.save_state(1);
    site.open().build(&paths(&["user.id"])).expect("it is made");
    let names: Vec<String> = site.files().into_keys().collect();
    assert_eq!(names, ["ccf30dbb.data", "records.data"]);
}

/// A file with these bytes.
fn file_of(bytes: &[u8]) -> (tempfile::NamedTempFile, fs::File) {
    let file = tempfile::NamedTempFile::new().expect("a file");
    fs::write(file.path(), bytes).expect("it writes");
    let opened = fs::File::open(file.path()).expect("it opens");
    (file, opened)
}

fn check_strange_bytes(bytes: &[u8], is_sound: bool) {
    let container = ContainerPath::File;
    let (name, hash) = (name_of(&container), hash_of(&container));
    let user = Seal::new([7; 32]);
    let seal = seal_of(&user, &name, &[9; 16]);
    let (_kept, file) = file_of(bytes);
    let length = bytes.len() as u64;
    let head = read_data_head(&file, length, &user, (&name, &hash)).expect("it reads");
    assert!(head.is_none(), "it is no data file");
    let opened = open_piece(&file, length, 0, &seal, None).expect("it reads");
    assert_eq!(opened.is_some(), is_sound);
    if let Some(opened) = opened {
        assert!(
            opened
                .body(&file)
                .expect("it reads")
                .is_none_or(|body| body == [6; 9])
        );
    }
    let known = sample_draft().sealed(0, 1, &seal).0;
    let opened = open_piece(&file, length, 0, &seal, Some(&known)).expect("it reads");
    assert_eq!(opened.is_some(), is_sound);
    // The seal of a list was checked before, so any bytes may come here.
    if let Some(list) = List::read(bytes) {
        assert!(list.pieces.len() * 60 < bytes.len());
    }
}

proptest! {
    #[test]
    fn random_bytes_are_no_part(
        random in prop::collection::vec(any::<u8>(), 0..400),
        at in any::<prop::sample::Index>(),
        byte in 1..=255_u8,
        cut in any::<prop::sample::Index>(),
    ) {
        check_strange_bytes(&random, false);
        let container = ContainerPath::File;
        let seal = seal_of(&Seal::new([7; 32]), &name_of(&container), &[9; 16]);
        let (piece, sound) = sample_draft().sealed(0, 1, &seal);
        check_strange_bytes(&sound, true);
        check_strange_bytes(&sound[..cut.index(sound.len())], false);
        let mut changed = sound.clone();
        let at = at.index(sound.len());
        changed[at] ^= byte;
        // The body has a hash of its own, which is asked for later.
        check_strange_bytes(&changed, at >= sound.len() - 9);
        // With the mark of a piece, sizes and numbers are any.
        let marked = [b"bjx-part", &random[..]].concat();
        check_strange_bytes(&marked, false);

        let list = List { size: 200, built: None, pieces: vec![piece; 3] };
        let mut bytes = list.to_bytes(&seal);
        bytes.truncate(bytes.len() - 32);
        prop_assert_eq!(List::read(&bytes), Some(list));
        prop_assert_eq!(List::read(&bytes[..cut.index(bytes.len())]), None);
        let place = at % bytes.len();
        bytes[place] ^= byte;
        check_strange_bytes(&bytes, false);
    }
}

/// Bytes that somebody else made cannot make the program take much memory: sizes are
/// compared with the file first.
#[test]
fn a_size_that_is_not_there_is_not_believed() {
    let seal = Seal::new([1; 32]);
    for (summary, body) in [(u32::MAX, 0), (0, u32::MAX), (u32::MAX, u32::MAX)] {
        let (_, mut bytes) = sample_draft().sealed(0, 1, &seal);
        bytes[52..56].copy_from_slice(&summary.to_le_bytes());
        bytes[56..60].copy_from_slice(&body.to_le_bytes());
        let (_kept, file) = file_of(&bytes);
        let length = bytes.len() as u64;
        let opened = open_piece(&file, length, 0, &seal, None).expect("it reads");
        assert!(opened.is_none());
    }
    // A count of pieces that the list does not have.
    let list = List {
        size: 1_000,
        built: None,
        pieces: Vec::new(),
    };
    let mut bytes = list.to_bytes(&seal);
    bytes.truncate(41);
    assert_eq!(List::read(&bytes), Some(list));
    bytes[33..41].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(List::read(&bytes), None);
}

/// Opens the indexes, and tells how many bytes were asked for on the way.
fn open_counted(site: &Site) -> (Arc<super::FieldIndexes>, u64) {
    ASKED.with(|asked| asked.set(0));
    let indexes = site.open();
    (indexes, ASKED.with(std::cell::Cell::get))
}

/// A damaged size says no more than it may, however large the files are. These are
/// sparse and take no space.
#[test]
fn damaged_sizes_are_not_read() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let mut site = Site::new();
    site.save_state(text.len());
    workers(1)
        .build(&site.open(), &container, &["a"])
        .expect("it builds");
    let path = site.data_of(Some("a"));
    let list = path.with_extension("list");
    let sound = fs::read(&path).expect("it reads");
    let first = usize::try_from(site.pieces_of(Some("a"))[0].at).expect("it is small");
    let extend = |path: &std::path::Path, bytes| {
        let file = fs::OpenOptions::new().write(true).open(path);
        let file = file.expect("it opens");
        file.set_len(bytes).expect("it is sparse");
    };
    let few = 64 * 1_024;

    // The size of the first summary is 1 GiB more, and lies in the file.
    let mut bytes = sound.clone();
    bytes[first + 55] ^= 0x40;
    fs::write(&path, bytes).expect("it writes");
    extend(&path, 3 << 30);
    site.start_again();
    let (indexes, asked) = open_counted(&site);
    assert_eq!(index_of(&indexes, "a").chunks, 0);
    assert!(asked > 0 && asked < few, "{asked}");

    // A list of 2 GiB, which so large a data file could have.
    fs::write(&path, &sound).expect("it writes");
    extend(&path, 8 << 30);
    fs::write(&list, b"bigjsonl").expect("it writes");
    extend(&list, 2 << 30);
    site.start_again();
    let (indexes, asked) = open_counted(&site);
    assert_eq!(index_of(&indexes, "a").chunks, 4, "they are searched");
    assert!(asked < few, "{asked}");
}

#[test]
fn a_summary_has_a_largest_size() {
    let of = |bytes| Draft::new(0, Span::new(0, 1), 1, 1, vec![0; bytes], Vec::new());
    let most = 4 << 20;
    assert!(of(most + 1).is_none());
    let seal = Seal::new([1; 32]);
    let draft = of(most).expect("it is not too large");
    let (piece, bytes) = draft.sealed(0, 1, &seal);
    let (_kept, file) = file_of(&bytes);
    for known in [None, Some(&piece)] {
        let opened = open_piece(&file, piece.end(), 0, &seal, known).expect("it reads");
        assert!(opened.is_some_and(|opened| opened.summary.len() == most));
    }
    assert_eq!(List::max_bytes(u64::MAX), LIST_MAX_BYTES);
}

/// The chunk of the list lies outside of the data file.
#[test]
fn a_list_names_only_what_is_there() {
    let seal = Seal::new([1; 32]);
    let (piece, _) = sample_draft().sealed(100, 1, &seal);
    for (at, size, is_there) in [(100, 236, true), (100, 235, false), (u64::MAX, 236, false)] {
        let list = List {
            size,
            built: None,
            pieces: vec![Piece { at, ..piece }],
        };
        let bytes = list.to_bytes(&seal);
        let read = List::read(&bytes[..bytes.len() - 32]);
        assert_eq!(read.is_some(), is_there, "{at} in {size}");
    }
}

// --------------------------------------------------------- writing and reading back

#[test]
fn pieces_come_back_in_any_order() {
    let mut site = Site::new();
    let text = numbered(0..505);
    let container = dynamic(&lines(text.clone(), TEN));
    assert_eq!(container.chunks().known, 51);
    site.save_state(text.len());
    let workers = workers(4);
    workers
        .build(&site.open(), &container, &FIELDS)
        .expect("it builds");
    for saves in [false, true] {
        site.start_again();
        let indexes = site.open();
        assert_eq!(indexes.list().len(), 3);
        for field in FIELDS {
            assert_eq!(index_of(&indexes, field).chunks, 50);
        }
        let expected: Vec<u64> = (0..50).collect();
        assert_eq!(answered(&indexes, &*container, "b matches /1/"), expected);
        all_as_the_pass(&workers, &container, &indexes);
        // The columns themselves are those that a chunk has.
        for field in [None, Some("a"), Some("b"), Some("n")] {
            let mut chunks: Vec<u64> = site
                .pieces_of(field)
                .iter()
                .map(|piece| piece.chunk)
                .collect();
            chunks.sort_unstable();
            assert_eq!(chunks, expected, "each once");
        }
        if !saves {
            indexes.save().expect("it writes");
            let lists = site
                .files()
                .into_keys()
                .filter(|name| name.ends_with(".list"));
            assert_eq!(lists.count(), 4);
        }
        assert_eq!(site.room.used(), site.on_disk());
    }
}

/// The list is used when it is there: a piece that it does not name is found only
/// behind the size in it.
#[test]
fn a_list_saves_the_search() {
    let mut site = Site::new();
    let text = numbered(0..105);
    let lines = lines(text.clone(), TEN);
    let container = dynamic(&lines);
    site.save_state(text.len());
    let indexes = site.open();
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    let cancel = Cancel::new();
    for chunk in 0..6 {
        do_chunk(&*test, &*container, chunk, &cancel).expect("it writes");
    }
    indexes.save().expect("it writes");
    for chunk in 6..8 {
        do_chunk(&*test, &*container, chunk, &cancel).expect("it writes");
    }
    // A damaged head before the size in the list stops no search.
    let path = site.data_of(Some("a"));
    let at = site.pieces_of(Some("a"))[2].at;
    let mut bytes = fs::read(&path).expect("it reads");
    bytes[usize::try_from(at).expect("it is small")] ^= 1;
    fs::write(&path, &bytes).expect("it writes");
    site.start_again();
    let indexes = site.open();
    let rest = [0, 1, 3, 4, 5, 6, 7];
    assert_eq!(answered(&indexes, &*container, "a matches /1/"), rest);
    // Without the list it does.
    site.delete_lists();
    site.start_again();
    assert_eq!(answered(&site.open(), &*container, "a matches /1/"), [0, 1]);
}

#[test]
fn a_torn_end_is_cut() {
    let text = numbered(0..65);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    indexes.save().expect("it writes");
    drop(indexes);
    let (path, pieces) = (site.data_of(Some("a")), site.pieces_of(Some("a")));
    let (whole, list) = (
        fs::read(&path).expect("it reads"),
        fs::read(path.with_extension("list")).expect("it reads"),
    );
    let last_two = pieces[pieces.len() - 2].at;
    let all: Vec<u64> = (0..6).collect();
    for with_list in [false, true] {
        for size in last_two..=whole.len() as u64 {
            fs::write(&path, &whole[..usize::try_from(size).expect("it is small")])
                .expect("it writes");
            let list_path = path.with_extension("list");
            if with_list {
                fs::write(&list_path, &list).expect("it writes");
            } else {
                let _ = fs::remove_file(&list_path);
            }
            site.start_again();
            let indexes = site.open();
            let mut before: Vec<u64> = pieces
                .iter()
                .filter(|piece| piece.end() <= size)
                .map(|piece| piece.chunk)
                .collect();
            before.sort_unstable();
            assert_eq!(answered(&indexes, &*container, "a matches /1/"), before);
            // What is added goes to where the last whole one ends, and is found again,
            // also by the old list when that is still there.
            let test = indexes.build(&paths(&["a"])).expect("it is made");
            for &chunk in &all {
                do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it writes");
            }
            assert_eq!(site.room.used(), site.on_disk());
            site.start_again();
            assert_eq!(answered(&site.open(), &*container, "a matches /1/"), all);
            assert_eq!(site.pieces_of(Some("a")).len(), 6, "nothing torn is left");
        }
    }
}

#[test]
fn a_piece_from_a_lost_growth_never_counts() {
    let workers = workers(2);
    // Three chunks and a half, two more, and others of the same lengths.
    let old = numbered(0..35);
    let grown = [&old[..], &numbered(35..55)].concat();
    let other = [&old[..], &numbered(1_035..1_055)].concat();
    assert_eq!(grown.len(), other.len());
    for with_list in [true, false] {
        let mut site = Site::new();
        let lines_then = lines(old.clone(), TEN);
        let container = dynamic(&lines_then);
        site.save_state(old.len());
        let indexes = site.open();
        workers
            .build(&indexes, &container, &FIELDS)
            .expect("it builds");
        assert_eq!(index_of(&indexes, "a").chunks, 3);
        grow(&lines_then, grown.clone());
        workers
            .build(&indexes, &container, &FIELDS)
            .expect("it builds");
        // They are on the disk, but the state is not.
        assert_eq!(site.pieces_of(Some("a")).len(), 5);
        assert_eq!(index_of(&indexes, "a").chunks, 3);
        if with_list {
            indexes.save().expect("it writes");
        }
        drop(indexes);

        let container = dynamic(&lines(other.clone(), TEN));
        for run in 2..=3 {
            site.start_again();
            let indexes = site.open();
            if run == 2 {
                site.save_state(other.len());
            }
            assert_eq!(index_of(&indexes, "a").chunks, 3, "run {run}");
            assert_eq!(
                answered(&indexes, &*container, "a matches /1/"),
                [0, 1, 2],
                "run {run}"
            );
            all_as_the_pass(&workers, &container, &indexes);
        }
        let indexes = site.open();
        workers
            .build(&indexes, &container, &FIELDS)
            .expect("it builds");
        assert_eq!(index_of(&indexes, "a").chunks, 5);
        assert_eq!(site.pieces_of(Some("a")).len(), 7);
        all_as_the_pass(&workers, &container, &indexes);
        site.start_again();
        assert_eq!(index_of(&site.open(), "a").chunks, 5);
    }
}

/// The last record of a chunk goes on behind the chunk. So the end of the chunk can
/// lie in the saved state, and that of the record in what was lost.
#[test]
fn a_line_that_goes_on_in_a_lost_growth() {
    let workers = workers(1);
    // The second line starts in the first chunk of 64 bytes and ends far behind it.
    let first = format!("{{\"a\":1,\"p\":\"{}\"}}\n", "x".repeat(30));
    for line_end in ["\n", "\r\n"] {
        let second = format!("{{\"p\":\"{}\",\"a\":1}}", "y".repeat(90));
        let grown = format!("{first}{second}{line_end}{{\"a\":3}}\n");
        let end = first.len() + second.len();
        // The saved state ends in the line, behind its text, and behind its line end.
        for saved in [70, end - 1, end, end + 1, end + 2] {
            let is_whole = saved >= end + line_end.len();
            let mut site = Site::new();
            let old = lines(&grown.as_bytes()[..saved], 64);
            let container = dynamic(&old);
            site.save_state(saved);
            let indexes = site.open();
            let test = indexes.build(&paths(&["a"])).expect("it is made");
            // The first chunk with bytes of this run, so that it has a number.
            for chunk in 0..container.chunks().known {
                do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it reads");
            }
            grow(&old, grown.clone());
            for chunk in 0..container.chunks().known {
                do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it reads");
            }
            let has_piece = site
                .pieces_of(Some("a"))
                .iter()
                .any(|piece| piece.chunk == 0);
            assert!(has_piece, "{saved}");

            // Another line, but for the bytes that were saved.
            let mut other = grown.as_bytes()[..saved].to_vec();
            other.extend(b" ,\"a\":2}\n{\"a\":2}\n{\"a\":2}\n");
            while other.len() < grown.len() {
                other.extend(b"{\"a\":2}\n");
            }
            let container = dynamic(&lines(other.clone(), 64));
            site.start_again();
            site.save_state(other.len());
            let indexes = site.open();
            for condition in ["a == 1", "a == 2", "not $valid or a == 1"] {
                same_as_the_pass(&workers, &container, condition, &indexes);
            }
            let is_answered = answered(&indexes, &*container, "a matches /1/").contains(&0);
            assert_eq!(is_answered, is_whole, "{saved} of {end}, {line_end:?}");
        }
    }
}

#[test]
fn a_piece_belongs_to_its_file() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let session = Seal::new([7; 32]).within("session", "one");
    let build = |seal: &Seal, field: &str, chunks: &[u64]| {
        let site = Site::with_seal(seal.clone());
        site.save_state(text.len());
        let test = site.open().build(&paths(&[field])).expect("it is made");
        for &chunk in chunks {
            do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it writes");
        }
        site
    };
    let own = session.within("file", "one");
    let mut site = build(&own, "a", &[0, 1]);
    let others = [
        ("a field", build(&own, "n", &[2])),
        ("a file", build(&session.within("file", "two"), "a", &[2])),
        (
            "a session",
            build(
                &Seal::new([7; 32])
                    .within("session", "two")
                    .within("file", "one"),
                "a",
                &[2],
            ),
        ),
        // The same field of the same file, in another data file.
        ("a data file", build(&own, "a", &[2])),
    ];
    let path = site.data_of(Some("a"));
    let whole = fs::read(&path).expect("it reads");
    for (name, other) in &others {
        let field = if *name == "a field" { "n" } else { "a" };
        let other_path = other.data_of(Some(field));
        let other_bytes = fs::read(&other_path).expect("it reads");
        let piece = other.pieces_of(Some(field))[0];
        let at = usize::try_from(piece.at).expect("it is small");
        // The number of the run is made to count, so that only the seal is left.
        let foreign = [&whole[..], &other_bytes[at..]].concat();
        fs::write(&path, foreign).expect("it writes");
        site.start_again();
        let indexes = site.open();
        assert_eq!(answered(&indexes, &*container, "a matches /1/"), [0, 1]);
        assert_eq!(index_of(&indexes, "a").chunks, 2, "{name}");
        drop(indexes);
        let head = site.pieces_of_start(Some("a"));
        assert_eq!(head.len(), 2, "the piece of {name} has no sound seal here");
        // A whole file in the place of this one.
        if *name != "a data file" {
            fs::write(&path, &other_bytes).expect("it writes");
            site.start_again();
            assert!(site.open().list().is_empty(), "{name}");
            assert!(!path.exists());
        }
    }
}

#[test]
fn a_cleared_folder_gets_nothing_from_an_old_build() {
    let text = numbered(0..45);
    for held_at in [Step::BeforePiece, Step::BeforeList] {
        let site = Site::new();
        let container = dynamic(&lines(text.clone(), TEN));
        let workers = workers(1);
        site.save_state(text.len());
        let old = site.open();
        let gate = Gate::with(0);
        let _opens = OpenAtEnd(gate.clone());
        let at_gate = gate.clone();
        set_hook(
            &old,
            Arc::new(move |step, _| {
                if step == held_at {
                    at_gate.pass();
                }
                Ok(())
            }),
        );
        let test = old.build(&paths(&FIELDS)).expect("it is made");
        let filtered = workers.open(&container, "old", test);
        let saving = (held_at == Step::BeforeList).then(|| {
            ended(&filtered).expect("it builds");
            let old = Arc::clone(&old);
            std::thread::spawn(move || old.save())
        });
        gate.wait_for(1);

        let folder = site.folder.clear().expect("it is cleared");
        folder
            .set_identity(&identity(text.len() as u64))
            .expect("it writes");
        let new = super::FieldIndexes::open(&folder, &site.container, &site.room);
        assert!(new.list().is_empty());
        let new_workers = self::workers(2);
        new_workers
            .build(&new, &container, &["a"])
            .expect("it builds");
        new.save().expect("it writes");
        let files = site.files();
        assert_eq!(files.len(), 4);

        gate.open();
        ended(&filtered).expect("the old pass does not fail");
        if let Some(saving) = saving {
            saving.join().expect("no panic").expect("it does not fail");
        }
        old.save().expect("nothing is written");
        old.remove(&path("a")).expect("nothing is deleted");
        assert!(old.list().is_empty());
        let again = old.build(&paths(&["b"])).expect("it does nothing");
        do_chunk(&*again, &*container, 0, &Cancel::new()).expect("it does nothing");
        drop(old);
        assert_eq!(site.files(), files, "{held_at:?}");
        assert_eq!(site.room.used(), site.on_disk());
        assert_eq!(index_of(&new, "a").chunks, 4);
        all_as_the_pass(&new_workers, &container, &new);
    }
}

#[test]
fn a_full_list_of_runs_starts_anew() {
    let runs = 1_025;
    let text = numbered_wide(0..10 * runs + 5, 199);
    let container = dynamic(&lines(text.clone(), 5 * TEN));
    let mut site = Site::new();
    site.save_state(text.len());
    let mut name_before = Vec::new();
    for run in 0..runs {
        site.start_again();
        let indexes = site.open();
        if run + 1 == runs {
            assert_eq!(index_of(&indexes, "a").chunks, 1_024);
            name_before = fs::read(site.data_of(Some("a"))).expect("it reads")[28..44].to_vec();
        }
        let test = indexes.build(&paths(&["a"])).expect("it is made");
        do_chunk(&*test, &*container, run as u64, &Cancel::new()).expect("it writes");
        indexes.save().expect("it writes");
    }
    for _ in 0..2 {
        site.start_again();
        let indexes = site.open();
        assert_eq!(index_of(&indexes, "a").chunks, 1);
        assert_eq!(answered(&indexes, &*container, "a matches /1/"), [1_024]);
        assert_eq!(site.room.used(), site.on_disk());
        assert_eq!(site.pieces_of(Some("a")).len(), 1);
        assert_eq!(site.pieces_of(None).len(), 1);
        site.delete_lists();
    }
    let name = fs::read(site.data_of(Some("a"))).expect("it reads")[28..44].to_vec();
    assert_ne!(name, name_before, "it is a new file");
}

#[test]
fn one_changed_byte_costs_one_chunk() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["b"])
        .expect("it builds");
    indexes.save().expect("it writes");
    drop(indexes);
    let expected = workers.filter(&container, "b contains \"1\"", None).0;
    for field in [Some("b"), None] {
        let path = site.data_of(field);
        let whole = fs::read(&path).expect("it reads");
        let piece = site.pieces_of(field)[1];
        let others: Vec<u64> = (0..4).filter(|&chunk| chunk != piece.chunk).collect();
        for at in piece.at..piece.end() {
            let mut bytes = whole.clone();
            bytes[usize::try_from(at).expect("it is small")] ^= 0x10;
            fs::write(&path, &bytes).expect("it writes");
            site.start_again();
            let indexes = site.open();
            assert_eq!(answered(&indexes, &*container, "b contains \"1\""), others);
            assert_eq!(index_of(&indexes, "b").chunks, 3, "byte {at} of {field:?}");
            // The pass reads that chunk, and it is written again.
            if at % 16 == 0 {
                let found = workers.filter(&container, "b contains \"1\"", Some(&indexes));
                assert_eq!(found.0, expected);
                workers
                    .build(&indexes, &container, &["b"])
                    .expect("it builds");
                assert_eq!(index_of(&indexes, "b").chunks, 4);
                assert_eq!(answered(&indexes, &*container, "b contains \"1\"").len(), 4);
                // The old piece is still in the file, and the list leads past it.
                let grown = fs::metadata(&path).expect("it is there").len();
                assert_eq!(grown, whole.len() as u64 + piece.bytes());
            }
        }
        fs::write(&path, &whole).expect("it writes");
        // The list of a build above names a piece that is gone. That makes it bad.
        site.start_again();
        assert_eq!(
            answered(&site.open(), &*container, "b contains \"1\"").len(),
            4
        );
    }
}

/// Growth can bring as many chunks as damage takes, so their number tells no loss.
#[test]
fn a_lost_chunk_is_told_until_it_is_written_again() {
    for field in [Some("b"), None] {
        let container = lines(numbered(0..45), TEN);
        let all = dynamic(&container);
        let workers = workers(1);
        let site = Site::new();
        site.save_state(45 * 40);
        let indexes = site.open();
        workers.build(&indexes, &all, &["b"]).expect("it builds");
        let facts = || {
            let index = index_of(&indexes, "b");
            (index.chunks, index.lost)
        };
        let kept = facts().0;
        assert_eq!(facts().1, 0);
        let path = site.data_of(field);
        let mut bytes = fs::read(&path).expect("it reads");
        let at = usize::try_from(site.pieces_of(field)[1].at).expect("it is small");
        bytes[at] ^= 0x10;
        fs::write(&path, &bytes).expect("it writes");
        same_as_the_pass(&workers, &all, "b contains \"1\"", &indexes);
        assert_eq!(facts(), (kept - 1, 1), "{field:?}");
        if field.is_some() {
            grow(&container, numbered(0..55));
            site.save_state(55 * 40);
            let one_more = all.chunks().known - 2;
            let test = indexes.build(&paths(&["b"])).expect("it is open");
            do_chunk(&*test, &*all, one_more, &Cancel::new()).expect("it is done");
            assert_eq!(facts(), (kept, 1), "growth hides nothing");
        }
        workers.build(&indexes, &all, &["b"]).expect("it builds");
        assert_eq!(facts().1, 0);
        assert_eq!(facts().0, all.chunks().known - 1);
    }
}

/// Another program can delete a file here while bigjson runs.
#[test]
fn a_data_file_that_is_deleted_is_made_again() {
    for field in [Some("b"), None] {
        let container = lines(numbered(0..45), TEN);
        let all = dynamic(&container);
        let workers = workers(1);
        let mut site = Site::new();
        site.save_state(45 * 40);
        let indexes = site.open();
        workers.build(&indexes, &all, &["b"]).expect("it builds");
        indexes.save().expect("it writes");
        fs::remove_file(site.data_of(field)).expect("it is there");
        // Whoever has it open can still read it.
        assert_eq!(answered(&indexes, &*all, "b contains \"1\"").len(), 4);
        grow(&container, numbered(0..75));
        site.save_state(75 * 40);
        workers.build(&indexes, &all, &["b"]).expect("it builds");
        assert!(index_of(&indexes, "b").lost > 0, "{field:?}");
        same_as_the_pass(&workers, &all, "b contains \"1\"", &indexes);
        workers.build(&indexes, &all, &["b"]).expect("it builds");
        let index = index_of(&indexes, "b");
        assert_eq!((index.chunks, index.lost), (7, 0), "{field:?}");
        indexes.save().expect("it writes");
        assert_eq!(site.room.used(), site.on_disk());
        drop(indexes);
        site.start_again();
        assert_eq!(index_of(&site.open(), "b").chunks, 7);
    }
}

#[test]
fn an_index_of_somebody_else_is_deleted() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    // What makes it another one, given the head without its seal, and whether the seal
    // is made again as bigjson would.
    type Change = fn(&mut Vec<u8>);
    let cases: [(&str, Change, bool); 6] = [
        (
            "another field",
            |head| *head.last_mut().expect("a name") = b'b',
            false,
        ),
        ("a newer version", |head| head[8] = 2, true),
        ("other chunks", |head| head[14] = 0x80, true),
        ("another step", |head| head[20] = 65, true),
        ("another container", |head| head[44] ^= 1, true),
        ("another format", |head| head[0] = b'x', true),
    ];
    for (name, change, is_sealed) in cases {
        let mut site = Site::new();
        site.save_state(text.len());
        workers
            .build(&site.open(), &container, &["a"])
            .expect("it builds");
        site.open().save().expect("it writes");
        let path = site.data_of(Some("a"));
        let mut bytes = fs::read(&path).expect("it reads");
        let end = usize::try_from(site.pieces_of(Some("a"))[0].at).expect("it is small") - 32;
        let mut head = bytes[..end].to_vec();
        change(&mut head);
        bytes[..end].copy_from_slice(&head);
        if is_sealed {
            let random = bytes[28..44].try_into().expect("16 bytes");
            let seal = seal_of(&site.seal, &name_of(&site.container), &random);
            bytes[end..end + 32].copy_from_slice(&seal.of(&head));
        }
        fs::write(&path, bytes).expect("it writes");
        site.start_again();
        let indexes = site.open();
        assert!(indexes.list().is_empty(), "{name}");
        let left: Vec<String> = site.files().into_keys().collect();
        assert!(
            left.iter().all(|name| name.starts_with("records.")),
            "{name}"
        );
        assert_eq!(site.room.used(), site.on_disk());
        workers
            .build(&indexes, &container, &["a"])
            .expect("it builds");
        all_as_the_pass(&workers, &container, &indexes);
    }

    // Another secret.
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &FIELDS)
        .expect("it builds");
    indexes.save().expect("it writes");
    let room = Room::new(u64::MAX, site.on_disk());
    let folder = IndexFolder::new(site.path.clone(), Seal::new([8; 32]));
    let theirs = super::FieldIndexes::open(&folder, &site.container, &room);
    assert!(theirs.list().is_empty());
    assert!(site.files().is_empty());
    assert_eq!(room.used(), 0);
}

#[test]
fn leftovers_are_deleted() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let mut site = Site::new();
    site.save_state(text.len());
    workers(1)
        .build(&site.open(), &container, &["a"])
        .expect("it builds");
    let files = site.files();
    let folder = site.files_path();
    let bytes = site.on_disk();
    for name in [
        "records.data.0123456789abcdef.tmp",
        "records.list.tmp",
        "01234567.list",
        "76543210.data",
    ] {
        fs::write(folder.join(name), b"half").expect("it writes");
    }
    let notes = ["notes.txt", "notes.tmp", "0123.data", "records.txt"];
    for name in notes {
        fs::write(folder.join(name), b"note").expect("it writes");
    }
    fs::create_dir(folder.join("89abcdef.data")).expect("it is made");
    site.start_again();
    assert_eq!(index_of(&site.open(), "a").chunks, 4);
    assert_eq!(site.on_disk(), bytes + 4 * notes.len() as u64);
    assert_eq!(site.room.used(), site.on_disk());
    let left = site.files();
    assert_eq!(left.len(), files.len() + notes.len() + 1);
    assert!(
        files
            .iter()
            .all(|(name, bytes)| left.get(name) == Some(bytes))
    );
}

#[cfg(unix)]
#[test]
fn links_are_not_followed() {
    use std::os::unix::fs::symlink;
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    let outside = tempfile::tempdir().expect("a folder");
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    indexes.save().expect("it writes");
    drop(indexes);

    // A list, and then a data file, each with sound bytes behind the link.
    for end in ["list", "data"] {
        let path = site.data_of(Some("a")).with_extension(end);
        let target = outside.path().join(end);
        fs::rename(&path, &target).expect("it moves");
        let bytes = fs::read(&target).expect("it reads");
        symlink(&target, &path).expect("a link");
        site.start_again();
        let indexes = site.open();
        assert_eq!(indexes.list().len(), usize::from(end == "list"));
        workers
            .build(&indexes, &container, &["a"])
            .expect("it builds");
        indexes.save().expect("it writes");
        assert_eq!(index_of(&indexes, "a").chunks, 4);
        assert_eq!(fs::read(&target).expect("it reads"), bytes);
        assert!(path.symlink_metadata().expect("it is there").is_file());
        assert_eq!(site.room.used(), site.on_disk());
    }

    // The folder of the container.
    let folder = site.files_path();
    let target = outside.path().join("folder");
    fs::rename(&folder, &target).expect("it moves");
    symlink(&target, &folder).expect("a link");
    let before = fs::read_dir(&target).expect("it reads").count();
    site.start_again();
    let indexes = site.open();
    assert!(indexes.list().is_empty());
    let refused = indexes.build(&paths(&["a"])).err().expect("it is refused");
    assert!(matches!(refused, Error::Write { .. }), "{refused}");
    assert_eq!(fs::read_dir(&target).expect("it reads").count(), before);
}

#[test]
fn a_full_disk_ends_the_build() {
    let text = numbered(0..85);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let pieces = AtomicUsize::new(0);
    set_hook(
        &indexes,
        Arc::new(move |step, stem| {
            let is_piece = step == Step::Piece && stem != "records";
            if is_piece && pieces.fetch_add(1, Ordering::SeqCst) == 2 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            Ok(())
        }),
    );
    let error = workers
        .build(&indexes, &container, &["a"])
        .expect_err("the disk is full");
    assert!(matches!(error, Error::NoSpace { .. }), "{error}");
    assert_eq!(index_of(&indexes, "a").chunks, 2);
    assert_eq!(answered(&indexes, &*container, "a matches /1/").len(), 2);
    assert_eq!(site.room.used(), site.on_disk());
    assert_eq!(index_of(&indexes, "a").built, None);
    all_as_the_pass(&workers, &container, &indexes);
    workers
        .build(&indexes, &container, &["a"])
        .expect("there is space again");
    assert_eq!(index_of(&indexes, "a").chunks, 8);
    assert_eq!(site.pieces_of(Some("a")).len(), 8);
}

/// Whatever is wrong in a list, the pieces are searched then.
#[test]
fn a_damaged_list_is_not_used() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers(1)
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    indexes.save().expect("it writes");
    drop(indexes);
    site.start_again();
    assert!(index_of(&site.open(), "a").built.is_some());
    let path = site.data_of(Some("a")).with_extension("list");
    let sound = fs::read(&path).expect("it reads");
    for at in 0..=sound.len() {
        let mut bytes = sound.clone();
        match bytes.get_mut(at) {
            Some(byte) => *byte ^= 1,
            None => bytes.push(0),
        }
        fs::write(&path, bytes).expect("it writes");
        site.start_again();
        let index = index_of(&site.open(), "a");
        assert_eq!((index.chunks, index.built), (4, None), "byte {at}");
    }
}

/// The list has a sound seal, but it does not fit the data file, as when another
/// program has changed that one. What it leads to is compared with what it says.
#[test]
fn a_list_that_leads_to_another_piece_is_not_believed() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["b"])
        .expect("it builds");
    drop(indexes);
    let mut pieces = site.pieces_of(Some("b"));
    let (one, other) = (pieces[1], pieces[2]);
    assert_eq!(one.bytes(), other.bytes());
    (pieces[1].at, pieces[2].at) = (other.at, one.at);
    let path = site.data_of(Some("b"));
    let random = fs::read(&path).expect("it reads")[28..44].try_into();
    let seal = seal_of(
        &site.seal,
        &name_of(&site.container),
        &random.expect("16 bytes"),
    );
    let list = List {
        size: pieces.last().expect("there are some").end(),
        built: None,
        pieces,
    };
    fs::write(path.with_extension("list"), list.to_bytes(&seal)).expect("it writes");
    site.start_again();
    let indexes = site.open();
    assert_eq!(index_of(&indexes, "b").chunks, 4, "nobody has looked yet");
    let left = answered(&indexes, &*container, "b matches /1/");
    assert_eq!(left.len(), 2);
    all_as_the_pass(&workers, &container, &indexes);
    workers
        .build(&indexes, &container, &["b"])
        .expect("it builds");
    assert_eq!(answered(&indexes, &*container, "b matches /1/").len(), 4);
}

/// The room for what nobody has open.
#[test]
fn room_is_given_back() {
    let room = Room::new(1_000, 700);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| (0..100).for_each(|_| room.freed(1)));
        }
    });
    assert_eq!(room.used(), 300);
    room.take(700).expect("there is room");
    assert!(matches!(room.take(1), Err(Error::IndexRefused { .. })));
    assert_eq!(room.used(), 1_000, "nothing is taken then");
    room.freed(1_001);
    assert_eq!(room.used(), 0);
    room.freed(u64::MAX);
    assert_eq!(room.used(), 0);
    room.take(1_000).expect("all of it is free");
    assert!(matches!(
        room.take(u64::MAX),
        Err(Error::IndexRefused { .. })
    ));
}

/// The folder is cleared after its indexes were dropped, and before. The room is given
/// back once each time.
#[test]
fn room_of_a_cleared_folder() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    for is_open in [true, false] {
        let site = Site::new();
        site.save_state(text.len());
        let indexes = site.open();
        workers(1)
            .build(&indexes, &container, &["a"])
            .expect("it builds");
        let bytes = site.folder.sizes().1;
        assert_eq!(site.room.used(), bytes);
        if is_open {
            site.folder.clear().expect("it is cleared");
            drop(indexes);
        } else {
            drop(indexes);
            site.folder.clear().expect("it is cleared");
            assert_eq!(site.room.used(), bytes);
            site.room.freed(bytes);
        }
        assert_eq!(site.room.used(), 0);
    }
}

// ------------------------------------------------------------------ building

/// A piece about a chunk with another span is written anew.
#[test]
fn a_piece_with_another_span_is_replaced() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let wide = dynamic(&lines(text.clone(), 2 * TEN));
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    do_chunk(&*test, &*wide, 0, &Cancel::new()).expect("it writes");
    do_chunk(&*test, &*container, 0, &Cancel::new()).expect("it writes");
    assert_eq!(site.pieces_of(Some("a")).len(), 2);
    assert_eq!(answered(&indexes, &*container, "a matches /1/"), [0]);
    same_as_the_pass(&workers(1), &container, "a == 3", &indexes);
}

#[test]
fn a_stopped_build_goes_on() {
    let text = numbered(0..205);
    let mut spy = Spy::new(dynamic(&lines(text.clone(), TEN)));
    let gate = Gate::with(5);
    let _opens = OpenAtEnd(gate.clone());
    let at_gate = gate.clone();
    spy.on_walk = Box::new(move |_| at_gate.pass());
    let spy = Arc::new(spy);
    let container = dynamic(&spy);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    {
        let workers = workers(1);
        let test = indexes.build(&paths(&["a", "b"])).expect("it is made");
        let filtered = workers.open(&container, "build", test);
        gate.wait_for(1);
        // The sixth chunk is stopped before its walk.
        drop(filtered);
        gate.open();
    }
    assert_eq!(index_of(&indexes, "a").chunks, 5);
    assert_eq!(index_of(&indexes, "a").built, None);
    assert_eq!(spy.walked().len(), 6);
    let workers = workers(2);
    workers
        .build(&indexes, &container, &["a", "b"])
        .expect("it builds");
    let walked = spy.walked();
    assert_eq!(walked, (5..20).collect::<Vec<_>>());
    assert_eq!(index_of(&indexes, "b").chunks, 20);
    assert!(index_of(&indexes, "b").built.is_some());
    // Once more there is nothing to do.
    workers
        .build(&indexes, &container, &["a", "b"])
        .expect("it builds");
    assert!(spy.walked().is_empty());
}

#[test]
fn two_builds_write_each_part_once() {
    let text = numbered(0..605);
    let spy = Arc::new(Spy::new(dynamic(&lines(text.clone(), TEN))));
    let container = dynamic(&spy);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let workers = workers(4);
    for (one, other) in [(["a", "b"], ["b", "n"]), (["$x", "a"], ["$x", "n"])] {
        let fields = |names: [&str; 2]| paths(&names.map(|name| name.trim_start_matches('$')));
        let tests = [one, other].map(|names| indexes.build(&fields(names)).expect("it is made"));
        let [one, other] = tests;
        let one = workers.open(&container, "one", one);
        let other = workers.open(&container, "other", other);
        ended(&one).expect("it builds");
        ended(&other).expect("it builds");
    }
    for field in [None, Some("a"), Some("b"), Some("n"), Some("x")] {
        let mut chunks: Vec<u64> = site.pieces_of(field).iter().map(|one| one.chunk).collect();
        chunks.sort_unstable();
        assert_eq!(chunks, (0..60).collect::<Vec<_>>(), "{field:?}");
    }
    all_as_the_pass(&workers, &container, &indexes);
}

/// Both want the same parts of one chunk. The second waits, and reads nothing.
#[test]
fn a_chunk_that_somebody_works_on_is_not_read_twice() {
    let text = numbered(0..15);
    let mut spy = Spy::new(dynamic(&lines(text.clone(), TEN)));
    let gate = Gate::with(0);
    let _opens = OpenAtEnd(gate.clone());
    let at_gate = gate.clone();
    spy.on_walk = Box::new(move |_| at_gate.pass());
    let spy = Arc::new(spy);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    std::thread::scope(|scope| {
        let start = |fields: &[&str], cancel: &Cancel| {
            let test = indexes.build(&paths(fields)).expect("it is made");
            let (spy, cancel) = (Arc::clone(&spy), cancel.clone());
            scope.spawn(move || do_chunk(&*test, &*spy, 0, &cancel))
        };
        let never = Cancel::new();
        let first = start(&["a"], &never);
        gate.wait_for(1);
        // This one waits for nothing but its signal, and holds nothing.
        let stopped = Cancel::new();
        let waits = start(&["a"], &stopped);
        // This one has a part of its own to do.
        let second = start(&["a", "b"], &never);
        gate.wait_for(2);
        stopped.cancel();
        let answer = waits.join().expect("no panic");
        assert!(matches!(answer, Err(Error::Cancelled)));
        gate.open();
        for build in [first, second] {
            assert_eq!(
                build.join().expect("no panic").expect("it builds").records,
                10
            );
        }
    });
    assert_eq!(spy.walked(), [0, 0]);
    for field in [None, Some("a"), Some("b")] {
        assert_eq!(site.pieces_of(field).len(), 1);
    }
}

/// Another build writes the chunk after this one has seen what is missing.
#[test]
fn what_was_written_meanwhile_is_not_written_again() {
    let text = numbered(0..15);
    let spy = Arc::new(Spy::new(dynamic(&lines(text.clone(), TEN))));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let gate = Gate::with(0);
    let _opens = OpenAtEnd(gate.clone());
    let at_gate = gate.clone();
    set_hook(
        &indexes,
        Arc::new(move |step, _| {
            if step == Step::BeforeTaking {
                at_gate.pass();
            }
            Ok(())
        }),
    );
    let build = || indexes.build(&paths(&["a"])).expect("it is made");
    std::thread::scope(|scope| {
        let (late, its_spy) = (build(), Arc::clone(&spy));
        let late = scope.spawn(move || do_chunk(&*late, &*its_spy, 0, &Cancel::new()));
        gate.wait_for(1);
        *lock(&indexes.place.hook) = None;
        do_chunk(&*build(), &*spy, 0, &Cancel::new()).expect("it writes");
        gate.open();
        late.join().expect("no panic").expect("it does nothing");
    });
    assert_eq!(spy.walked(), [0]);
    assert_eq!(site.pieces_of(Some("a")).len(), 1);
}

#[test]
fn a_cancelled_walk_writes_nothing() {
    let text = numbered(0..45);
    let site = Site::new();
    site.save_state(text.len());
    for at in 0..10 {
        let cancel = Cancel::new();
        let mut spy = Spy::new(dynamic(&lines(text.clone(), TEN)));
        let signal = cancel.clone();
        spy.on_record = Box::new(move |walked| {
            if walked.position == at {
                signal.cancel();
            }
        });
        let indexes = site.open();
        let test = indexes.build(&paths(&["a"])).expect("it is made");
        let stopped = do_chunk(&*test, &spy, 1, &cancel);
        assert!(matches!(stopped, Err(Error::Cancelled)), "record {at}");
        assert_eq!(site.pieces_of(Some("a")).len(), 0);
        assert_eq!(site.pieces_of(None).len(), 0);
    }
}

#[test]
fn a_file_that_grows_during_the_walk() {
    let whole = numbered(0..60);
    // It grows before the walk takes hold of the file, or behind that: then the walk
    // sees the end of the old file.
    //
    // With chunks of 402 bytes the last line of the third one goes on behind it, so that
    // this chunk is full while half of the line is missing.
    let cases = [1_190, 1_199, 1_200, 1_230]
        .map(|size| (TEN, size, 1_160))
        .into_iter()
        .chain([1_207, 1_215, 1_227, 1_239].map(|size| (402, size, 1_200)));
    // When it has grown to its end, the pass goes on behind the index, or before it. Then
    // the walk reads its chunk for the index too.
    let cases = cases.flat_map(|case| {
        [(true, true), (true, false), (false, true), (false, false)].map(|how| (case, how))
    });
    for ((chunk_bytes, size, last), (is_before, is_read)) in cases {
        let lines = lines(&whole[..size], chunk_bytes);
        let mut spy = Spy::new(dynamic(&lines));
        let grows = Arc::clone(&lines);
        let grown = whole.clone();
        if is_before {
            spy.on_walk = Box::new(move |chunk| {
                if chunk == 2 {
                    grow(&grows, grown.clone());
                }
            });
        } else {
            spy.on_record = Box::new(move |walked| {
                if walked.record.start == last {
                    // The index would wait for this walk, when it reads the chunk for it.
                    grow_unread(&grows, grown.clone());
                }
            });
        }
        let container = dynamic(&Arc::new(spy));
        let site = Site::new();
        site.save_state(size);
        let indexes = site.open();
        let workers = workers(1);
        let test = indexes.build(&paths(&FIELDS)).expect("it is made");
        let filtered = workers.open(&container, "build", test);
        ended(&filtered).expect("it builds");
        // In some cases nothing was read before the file has grown.
        grow_unread(&lines, whole.clone());
        if is_read {
            read_index(&*lines);
        }
        workers.passes.grown(&container);
        ended(&filtered).expect("it builds");
        read_index(&*lines);
        site.save_state(whole.len());
        assert_eq!(index_of(&indexes, "a").chunks, 5, "{size}");
        all_as_the_pass(&workers, &container, &indexes);
    }
}

#[test]
fn a_number_that_stops_counting() {
    let text = numbered(0..65);
    let grown = [&text[..], &numbered(65..125)].concat();
    let lines = lines(text.clone(), TEN);
    let container = dynamic(&lines);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    let step = |chunks: std::ops::Range<u64>| {
        for chunk in chunks {
            do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it writes");
        }
    };
    step(0..3);
    let old = site.folder.stamp().expect("it is there");
    grow(&lines, grown.clone());
    step(3..8);
    // Another state than the one from which the file has grown is in the folder, so
    // all numbers go.
    let size = grown.len() as u64;
    let nobody = identity(3);
    site.folder
        .set_grown_identity(&identity(size), &nobody)
        .expect("it writes");
    assert!(!site.folder.believes(old, 0));
    assert_eq!(index_of(&indexes, "a").chunks, 0);
    // What this run has written with the old number is not taken for its own.
    step(3..5);
    assert_eq!(index_of(&indexes, "a").chunks, 2);
    step(8..12);
    assert_ne!(site.folder.stamp().expect("it is there"), old);
    assert_eq!(index_of(&indexes, "a").chunks, 6);
    // Those before are written anew, and in a new file.
    step(0..12);
    assert_eq!(index_of(&indexes, "a").chunks, 12);
    assert_eq!(site.pieces_of(Some("a")).len(), 12);
    all_as_the_pass(&workers(1), &container, &indexes);
}

/// What this run has written is not written twice while the grown state is not saved,
/// and is not used either.
#[test]
fn what_is_not_saved_yet_is_not_written_twice() {
    let text = numbered(0..35);
    let grown = [&text[..], &numbered(35..85)].concat();
    let lines = lines(text.clone(), TEN);
    let spy = Arc::new(Spy::new(dynamic(&lines)));
    let container = dynamic(&spy);
    let workers = workers(2);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    grow(&lines, grown.clone());
    for _ in 0..3 {
        workers
            .build(&indexes, &container, &["a"])
            .expect("it builds");
        assert_eq!(site.pieces_of(Some("a")).len(), 8);
        assert_eq!(index_of(&indexes, "a").chunks, 3);
        assert_eq!(answered(&indexes, &*container, "a matches /1/"), [0, 1, 2]);
    }
    site.save_state(grown.len());
    assert_eq!(index_of(&indexes, "a").chunks, 8);
    all_as_the_pass(&workers, &container, &indexes);
}

#[test]
fn a_last_line_without_an_end_is_not_kept() {
    // A line can begin in one chunk and end with the file many chunks later.
    let mut text = numbered(0..15);
    text.extend(b"{\"a\":1,\"p\":\"");
    text.extend("x".repeat(2_000).bytes());
    let end = text.len();
    text.extend(b"\",\"a\":2}\n{\"a\":2}\n");
    text.extend(numbered(0..12));
    let workers = workers(2);
    for size in [end, end + 8, end + 9, end + 10] {
        let lines = lines(&text[..size], TEN);
        let container = dynamic(&lines);
        let site = Site::new();
        site.save_state(size);
        let indexes = site.open();
        let test = indexes.build(&paths(&["a"])).expect("it is made");
        let filtered = workers.open(&container, "build", test);
        ended(&filtered).expect("it builds");
        // The chunk in which it begins counts only when its line end is there.
        let begins = answered(&indexes, &*container, "a matches /1/").contains(&1);
        assert_eq!(begins, size > end + 8, "{size}");
        assert!(index_of(&indexes, "a").built.is_some());
        grow(&lines, text.clone());
        workers.passes.grown(&container);
        ended(&filtered).expect("it builds");
        site.save_state(text.len());
        let chunks = container.chunks().known;
        assert_eq!(index_of(&indexes, "a").chunks, chunks - 1, "{size}");
        for condition in ["a == 1", "a == 2", "not $valid"] {
            same_as_the_pass(&workers, &container, condition, &indexes);
        }
    }
}

#[test]
fn an_index_as_large_as_the_file_is_given_up() {
    let text = |lines: usize| -> Vec<u8> {
        let line = |n: usize| {
            let mut value = String::new();
            while value.len() < 200 {
                let hash = Sha256::digest((n * 1_000 + value.len()).to_le_bytes());
                value.extend(hash.iter().map(|byte| format!("{byte:02x}")));
            }
            format!("{{\"a\":\"{}\",\"b\":1}}\n", &value[..200])
        };
        (0..lines).map(line).collect::<String>().into_bytes()
    };
    let workers = workers(3);
    // About ten of them make a chunk.
    let chunk = 2_140;
    for (lines_in_all, is_given_up) in [(400, false), (900, true)] {
        let text = text(lines_in_all);
        let container = dynamic(&lines(text.clone(), chunk));
        let known = container.chunks().known;
        assert_eq!(known > FIELD_INDEX_MIN_CHUNKS, is_given_up);
        let site = Site::new();
        site.save_state(text.len());
        let indexes = site.open();
        let built = workers.build(&indexes, &container, &["b", "a"]);
        if is_given_up {
            let error = built.expect_err("it is too large");
            assert!(matches!(error, Error::IndexRefused { .. }));
            assert_eq!(error.to_string(), indexes::too_large_for_file("a").as_str());
            let left: Vec<String> = indexes
                .list()
                .iter()
                .map(|index| index.field.to_string())
                .collect();
            assert_eq!(left, ["b"]);
            assert_eq!(site.files().len(), 2, "its files are gone");
            workers
                .build(&indexes, &container, &["b"])
                .expect("the other one goes on");
            assert_eq!(index_of(&indexes, "b").chunks, known - 1);
        } else {
            built.expect("too few chunks to tell");
            assert_eq!(index_of(&indexes, "a").chunks, known - 1);
        }
        assert_eq!(site.room.used(), site.on_disk());
        same_as_the_pass(&workers, &container, "a startswith \"1\"", &indexes);
    }
}

#[test]
fn broken_and_large_records_are_unknown() {
    let lines_of = |n: usize| -> Vec<u8> {
        match n % 11 {
            1 => b"\n".to_vec(),
            2 => b"{\"a\":1\n".to_vec(),
            3 => b"{\"a\":\"\xff\"}\n".to_vec(),
            4 => b"{\"a\":1}]\r\n".to_vec(),
            5 => b"[1]\r\n".to_vec(),
            6 => b"{\"a\":1,\"a\":2}\n".to_vec(),
            7 => format!("{{\"a\":\"{}\"}}\n", "z".repeat(1_100)).into_bytes(),
            8 => b"  {\"a\":  1  } \t\n".to_vec(),
            9 => b"{\"\\u0061\":1e0}\r\n".to_vec(),
            _ => format!("{{\"a\":{}}}\n", n % 3).into_bytes(),
        }
    };
    let mut text: Vec<u8> = (0..120).flat_map(lines_of).collect();
    // One that is too large to be tested, among others.
    let size = usize::try_from(TESTED_RECORD_MAX_BYTES).expect("it fits");
    text.extend(b"{\"a\":\"");
    text.resize(text.len() + size, b'x');
    text.extend(b"\"}\n");
    text.extend((0..120).flat_map(lines_of));
    let lines = Lines::with_chunks(Arc::new(text.clone()), 0, 1 << 20, 1 << 18);
    read_index(&lines);
    let container = dynamic(&Arc::new(lines));
    let workers = workers(2);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    assert!(index_of(&indexes, "a").chunks > 60);
    for condition in [
        "a == 1",
        "a != 1",
        "missing(a)",
        "exists(a)",
        "not (a == 1)",
        "$valid",
        "not $valid or a == 2",
        "a == 1 or $bytes > 12",
        "a startswith \"zz\"",
        "$bytes > 60000000 and a != 5",
    ] {
        let share = same_as_the_pass(&workers, &container, condition, &indexes);
        assert!(share > 0.9 || condition == "$valid", "{condition}: {share}");
    }
}

#[test]
fn the_time_of_completion() {
    let text = numbered(0..45);
    let grown = [&text[..], &numbered(45..85)].concat();
    let lines = lines(text.clone(), TEN);
    let container = dynamic(&lines);
    let workers = workers(2);
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    for chunk in 0..4 {
        do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it writes");
        assert_eq!(
            index_of(&indexes, "a").built,
            None,
            "the last one was not asked"
        );
    }
    do_chunk(&*test, &*container, 4, &Cancel::new()).expect("it writes");
    let first = index_of(&indexes, "a").built.expect("it is complete");
    // Nothing new was written.
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    assert_eq!(index_of(&indexes, "a").built, Some(first));
    indexes.save().expect("it writes");
    site.start_again();
    let indexes = site.open();
    assert_eq!(index_of(&indexes, "a").built, Some(first));
    // The chunk that was the last one is asked for at the end.
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    do_chunk(&*test, &*container, 4, &Cancel::new()).expect("it can still change");
    grow(&lines, grown);
    for chunk in [0, 1, 2, 3, 5, 6, 7, 8] {
        do_chunk(&*test, &*container, chunk, &Cancel::new()).expect("it writes");
        assert_eq!(index_of(&indexes, "a").built, Some(first));
    }
    do_chunk(&*test, &*container, 4, &Cancel::new()).expect("it writes");
    // Two times of the clock can be equal, but the list has to be written again.
    assert!(index_of(&indexes, "a").built >= Some(first));
    let before = site.files();
    indexes.save().expect("it writes");
    assert_ne!(site.files(), before);
    let before = site.files();
    indexes.save().expect("it writes");
    assert_eq!(site.files(), before, "nothing is new");
}

/// The head of a piece says another number than its body has.
#[test]
fn a_head_with_another_number_is_not_believed() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let workers = workers(1);
    for is_records in [true, false] {
        workers
            .build(&indexes, &container, &["a"])
            .expect("it builds");
        assert_eq!(answered(&indexes, &*container, "missing(a)").len(), 4);
        let mut records = crate::column::Records::new(400);
        let mut column = crate::column::ColumnBuilder::new();
        for at in 0..9 {
            records.add(400 + 40 * at, 39, crate::column::RecordState::Valid);
            column.add(None);
        }
        let (part, summary, body) = {
            let parts = lock(&indexes.parts);
            if is_records {
                (parts.records.clone(), Vec::new(), records.to_bytes())
            } else {
                let (summary, column) = column.finish();
                let part = Some(Arc::clone(&parts.fields[0]));
                (part, summary.to_bytes(), column.to_bytes())
            }
        };
        let draft = Draft::new(1, Span::new(400, 800), 800, 10, summary, body);
        let stamp = site.folder.stamp().expect("it is there");
        part.expect("it is there")
            .append(&indexes.place, &draft.expect("it is small"), stamp)
            .expect("it writes");
        assert_eq!(index_of(&indexes, "a").chunks, 4, "the heads agree");
        for condition in ["missing(a)", "a == 1 or a == 2", "$bytes > 1 and a >= 0"] {
            same_as_the_pass(&workers, &container, condition, &indexes);
        }
        assert_eq!(index_of(&indexes, "a").chunks, 3);
    }
}

/// A later piece takes the place of an earlier one only when it counts.
#[test]
fn a_later_piece_that_does_not_count() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers(1)
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    let part = Arc::clone(&lock(&indexes.parts).fields[0]);
    let column = crate::column::ColumnBuilder::new().finish();
    let (summary, body) = (column.0.to_bytes(), column.1.to_bytes());
    let draft = Draft::new(1, Span::new(400, 800), 800, 0, summary, body);
    part.append(&indexes.place, &draft.expect("it is small"), 12_345)
        .expect("it writes");
    drop((part, indexes));
    assert_eq!(site.pieces_of(Some("a")).len(), 5);
    site.start_again();
    let indexes = site.open();
    assert_eq!(index_of(&indexes, "a").chunks, 4);
    all_as_the_pass(&workers(1), &container, &indexes);
}

#[test]
fn numbers_of_records_must_agree() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let workers = workers(1);
    let mut site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    let stamp = site.folder.stamp().expect("it is there");
    // A piece with sound seals about one record less.
    let add = |indexes: &super::FieldIndexes| {
        let part = Arc::clone(&lock(&indexes.parts).fields[0]);
        let mut column = crate::column::ColumnBuilder::new();
        for _ in 0..9 {
            column.add(None);
        }
        let (summary, column) = column.finish();
        let (summary, body) = (summary.to_bytes(), column.to_bytes());
        let draft = Draft::new(1, Span::new(400, 800), 800, 9, summary, body);
        part.append(&indexes.place, &draft.expect("it is small"), stamp)
            .expect("it writes");
    };
    add(&indexes);
    assert_eq!(index_of(&indexes, "a").chunks, 3);
    // Nothing of it is used: `a` is there in each record.
    let share = same_as_the_pass(&workers, &container, "missing(a)", &indexes);
    assert!(share < 0.8, "{share}");
    same_as_the_pass(&workers, &container, "a == 3 or $bytes > 3", &indexes);
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    assert_eq!(index_of(&indexes, "a").chunks, 4);
    // Also when no filter has met it.
    add(&indexes);
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    assert_eq!(index_of(&indexes, "a").chunks, 4);
    site.start_again();
    let indexes = site.open();
    assert_eq!(index_of(&indexes, "a").chunks, 4, "the last piece counts");
    all_as_the_pass(&workers, &container, &indexes);
}

#[test]
fn a_build_needs_the_state_of_the_file() {
    let site = Site::new();
    let error = site.open().build(&paths(&["a"])).err().expect("no state");
    assert!(matches!(error, Error::Write { .. }), "{error}");
    site.save_state(1);
    let error = site.open().build(&paths(&["a[0]"])).err().expect("no name");
    assert_eq!(error.to_string(), indexes::not_a_field("a[0]").as_str());
}

// ----------------------------------------------------------------- answering

#[test]
fn a_removed_index_is_no_fault() {
    let text = numbered(0..205);
    let mut spy = Spy::new(dynamic(&lines(text.clone(), TEN)));
    let gate = Gate::with(usize::MAX);
    let _opens = OpenAtEnd(gate.clone());
    spy.on_walk = Box::new(|_| ());
    let container = dynamic(&Arc::new(spy));
    let workers = workers(2);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a", "b"])
        .expect("it builds");
    let used = site.room.used();
    let condition = "a contains \"3\" or a == 3";
    let expected = workers.filter(&container, condition, None).0;

    // Held in the middle of an answer, behind the first summaries.
    let gate = Gate::with(5);
    let _opens = OpenAtEnd(gate.clone());
    let at_gate = gate.clone();
    set_hook(
        &indexes,
        Arc::new(move |step, stem| {
            if step == Step::Body && stem != "records" {
                at_gate.pass();
            }
            Ok(())
        }),
    );
    let compiled = compile(condition).expect("it compiles");
    let reader = indexes.reader(&compiled);
    let test = Arc::new(Filter {
        condition: compiled,
        reader,
    });
    let filtered = workers.open(&container, "filter", test);
    gate.wait_for(1);
    indexes.remove(&path("a")).expect("it is deleted");
    gate.open();
    let (found, share) = outcome(&filtered);
    assert_eq!(found, expected);
    assert!(share > 0.2 && share < 0.5, "{share}");
    assert_eq!(indexes.list().len(), 1);
    assert!(site.room.used() < used);
    assert_eq!(site.room.used(), site.on_disk());
    assert!(
        indexes
            .reader(&compile(condition).expect("it compiles"))
            .is_none()
    );
    indexes.remove(&path("a")).expect("it was deleted before");
    // The last one takes the records parts and the folder along.
    indexes.remove(&path("b")).expect("it is deleted");
    assert_eq!(site.room.used(), 0);
    assert!(!site.files_path().exists());
    // And all can be built again.
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    all_as_the_pass(&workers, &container, &indexes);
}

/// A build under way does not bring back what was deleted.
#[test]
fn a_removed_index_does_not_come_back() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let test = indexes.build(&paths(&["a", "b"])).expect("it is made");
    do_chunk(&*test, &*container, 0, &Cancel::new()).expect("it writes");
    indexes.remove(&path("a")).expect("it is deleted");
    do_chunk(&*test, &*container, 1, &Cancel::new()).expect("it writes");
    assert_eq!(site.files().len(), 2);
    assert_eq!(index_of(&indexes, "b").chunks, 2);
    indexes.remove(&path("b")).expect("it is deleted");
    do_chunk(&*test, &*container, 2, &Cancel::new()).expect("it does nothing");
    assert!(site.files().is_empty());

    // Also when it is deleted just before a piece is written.
    let test = indexes.build(&paths(&["a", "b"])).expect("it is made");
    let (weak, field) = (Arc::downgrade(&indexes), path("b"));
    set_hook(
        &indexes,
        Arc::new(move |step, _| {
            if step == Step::BeforePiece
                && let Some(indexes) = weak.upgrade()
            {
                indexes.remove(&field).expect("it is deleted");
            }
            Ok(())
        }),
    );
    do_chunk(&*test, &*container, 0, &Cancel::new()).expect("it writes");
    assert_eq!(site.files().len(), 2);
    assert_eq!(index_of(&indexes, "a").chunks, 1);
    assert_eq!(site.room.used(), site.on_disk());
}

#[test]
fn an_index_on_a_list_or_an_object() {
    let line = |n: usize| {
        let tags = [
            "[]",
            "[\"x\"]",
            "[\"x\",\"y\"]",
            "\"x\"",
            "null",
            "[1,[\"x\"]]",
        ][n % 6];
        let user = [
            "{\"id\":1}",
            "{\"id\":\"1\",\"id\":2}",
            "{\"name\":\"x\"}",
            "{}",
            "[{\"id\":1}]",
        ][n % 5];
        match n % 13 {
            0 => format!("{{\"tags\":{tags}}}\n"),
            1 => format!("{{\"user\":{user}\n"),
            _ => format!("{{\"tags\":{tags},\"user\":{user}}}\n"),
        }
    };
    // Chunks with one to three records, and with many.
    for (lines_in_all, chunk) in [(100, 60), (400, 3_000)] {
        let text: String = (0..lines_in_all).map(line).collect();
        let container = dynamic(&lines(text.clone(), chunk));
        let workers = workers(2);
        let site = Site::new();
        site.save_state(text.len());
        let indexes = site.open();
        workers
            .build(&indexes, &container, &["tags", "user"])
            .expect("it builds");
        for condition in [
            "tags == \"x\"",
            "tags[*] == \"x\"",
            "tags[0] == \"x\"",
            "tags[-1] == \"y\"",
            "tags[*] in [\"x\", \"q\"]",
            "len(tags) == 2",
            "len(tags) > 0",
            "user.id == 1",
            "user.id != 1",
            "user.id >= 2",
            "missing(user.id)",
            "user is object",
            "any(tags, \"x\")",
            "any(tags, . == \"y\")",
            "all(tags, . == \"x\")",
            "count(tags, exists(.)) == 2",
            "not (user.name == \"x\") or tags is null",
        ] {
            let share = same_as_the_pass(&workers, &container, condition, &indexes);
            assert!(share > 0.7, "{condition}: {share}");
        }
    }
}

#[test]
fn an_index_before_growth_is_right_after_it() {
    let workers = workers(2);
    let text = numbered(0..45);
    for more in ["\n".as_bytes(), &numbered(45..105)[..], b"{\"a\":3"] {
        let mut site = Site::new();
        site.save_state(text.len());
        workers
            .build(&site.open(), &dynamic(&lines(text.clone(), TEN)), &FIELDS)
            .expect("it builds");
        site.start_again();
        let grown = lines(text.clone(), TEN);
        grow(&grown, [&text[..], more].concat());
        let container = dynamic(&grown);
        let indexes = site.open();
        assert_eq!(
            answered(&indexes, &*container, "a matches /1/"),
            [0, 1, 2, 3]
        );
        all_as_the_pass(&workers, &container, &indexes);
    }
}

#[test]
fn the_summary_is_read_first() {
    let text = numbered_wide(0..1_005, 199);
    let spy = Arc::new(Spy::new(dynamic(&lines(text.clone(), 5 * TEN))));
    let container = dynamic(&spy);
    let workers = workers(2);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["n", "a"])
        .expect("it builds");
    spy.walked();
    let steps = watch(&indexes);
    let condition = "n >= 100503 and n < 100507";
    let (found, share) = workers.filter(&container, condition, Some(&indexes));
    assert_eq!(found.matched, 4);
    assert!(share > 0.99);
    assert_eq!(spy.walked(), [100], "only the last chunk is read");
    // The records that match are looked up, and no others.
    assert!(lock(&spy.picked).iter().all(|&(chunk, _)| chunk == 50));
    // The records parts are read for each chunk, because a summary speaks only of
    // valid records.
    let (records, fields) = count_steps(&steps, Step::Summary);
    assert_eq!((records, fields), (100, 100));
    let (records, fields) = count_steps(&steps, Step::Body);
    assert_eq!((records, fields), (100, 1));
}

#[test]
fn a_document_and_an_object() {
    let order = |n: usize| {
        format!(
            "{{\"customer\": {{\"id\": {}}}, \"n\": {n}}}",
            ["7", "\"seven\"", "8.0", "[7]"][n % 4]
        )
    };
    let orders: Vec<String> = (0..200).map(order).collect();
    let members: Vec<String> = (0..200)
        .map(|n| format!("\"k{n}\\n\" : {{\"id\":{}}}", n % 5))
        .collect();
    let text = format!(
        "{{\"orders\": [{}], \"members\": {{{}}}}}",
        orders.join(", "),
        members.join(",")
    );
    let workers = workers(2);
    let (containers, root) = document(text.as_bytes(), 500);
    let mut parts = Vec::new();
    for name in ["orders", "members"] {
        let path = containers.find(&*root, &[name.to_owned()], &Cancel::new());
        let path = path.expect("it is there");
        let container = containers.open(&*root, &path, &Cancel::new());
        let container = container.expect("it opens");
        read_index(&*container);
        parts.push((path, container));
    }
    let mut site = Site::new();
    site.save_state(text.len());
    for ((path, container), (field, conditions)) in parts.into_iter().zip([
        (
            "customer.id",
            vec![
                "customer.id == 7",
                "customer.id is string",
                "customer.id[0] == 7 or $line == 3",
                "customer.id >= 8 and n > 100",
            ],
        ),
        (
            "id",
            vec![
                "id == 3",
                "id == 3 and $key contains \"1\"",
                "id != 3 and $bytes == 8",
                "$key == \"k5\\n\" or id == 9",
            ],
        ),
    ]) {
        site.container = path;
        let indexes = site.open();
        assert!(indexes.list().is_empty(), "each container has its own");
        workers
            .build(&indexes, &container, &[field])
            .expect("it builds");
        // The index is complete, so all chunks can be held.
        assert_eq!(index_of(&indexes, field).chunks, container.chunks().known);
        assert!(container.chunks().known > 3);
        for condition in conditions {
            let share = same_as_the_pass(&workers, &container, condition, &indexes);
            assert!(share > 0.9, "{condition}: {share}");
        }
    }

    // Documents whose last byte is the end of the last chunk.
    for text in [
        "[{\"a\":1},{\"a\":2}]",
        "[{\"a\":1},{\"a\":2}]\n",
        "{\"x\":{\"a\":1},\"y\":{\"a\":2}}",
        "{\"x\":{\"a\":1}}\n\n",
        "[]",
        "{\"a\":1",
        "[{\"a\":1},\n",
        "5",
    ] {
        let (_containers, root) = document(text.as_bytes(), 500);
        let site = Site::new();
        site.save_state(text.len());
        let indexes = site.open();
        workers.build(&indexes, &root, &["a"]).expect("it builds");
        let is_whole = text.trim_end().ends_with([']', '}']) && text.len() > 2;
        if is_whole {
            assert_eq!(index_of(&indexes, "a").chunks, 1, "{text}");
        }
        for condition in ["a == 1", "missing(a)", "not (a == 1)"] {
            same_as_the_pass(&workers, &root, condition, &indexes);
        }
    }
}

/// No index has the keys, so a member that only its key can match is tested by itself.
#[test]
fn a_search_finds_keys_beside_an_index() {
    let members: Vec<String> = (0..200)
        .map(|n| format!("\"Order{n}\":{{\"id\":{}}}", n % 5))
        .collect();
    let text = format!("{{{}}}", members.join(","));
    let workers = workers(2);
    let (_containers, root) = document(text.as_bytes(), 500);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers.build(&indexes, &root, &["id"]).expect("it builds");
    let filter = |text| Link {
        text,
        is_rest: false,
        is_search: false,
        search_in: None,
    };
    let search = |text| Link {
        is_search: true,
        ..filter(text)
    };
    for (links, matched, least_share) in [
        (&[search("ORDER"), filter("id == 3")][..], 40, 0.9),
        (&[filter("id == 3"), search("order13")], 3, 0.9),
        (&[search("order13"), filter("id == 4")], 2, 0.9),
        (&[search("order7")], 11, 0.0),
    ] {
        let filter = |indexes| {
            let condition = compile_chain(links).expect("it compiles");
            workers.filter_by(&root, condition, indexes)
        };
        let ((expected, _), (found, share)) = (filter(None), filter(Some(&indexes)));
        assert_eq!(expected.matched, matched, "{links:?}");
        assert_eq!(found, expected, "{links:?}");
        assert!(share >= least_share, "{links:?}: {share}");
    }
}

/// A column has each value as it is written, so it answers for a search in its field.
#[test]
fn a_search_in_one_field() {
    let colours = [
        r#""Dark red""#,
        r#""caf\u00e9""#,
        r#"["red",{"red":1}]"#,
        r#"{"a.b":"x\ny"}"#,
        "null",
        "1.50",
    ];
    let members: Vec<String> = (0..300)
        .map(|n| match n % 7 {
            6 => format!(r#""m{n}":{{"title":"red"}}"#),
            at => format!(r#""m{n}":{{"colour":{},"title":"red"}}"#, colours[at]),
        })
        .collect();
    let text = format!("{{{}}}", members.join(","));
    let workers = workers(2);
    let (_containers, root) = document(text.as_bytes(), 1000);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &root, &["colour"])
        .expect("it builds");
    for (path, text, matched, least_share) in [
        ("colour", "RED", 43 + 43, 0.9),
        ("colour", "É", 43, 0.9),
        ("colour", r"\u00E9", 43, 0.9),
        ("colour", "x\ny", 43, 0.9),
        ("colour", "1.50", 42 + 1, 0.9),
        ("colour", "nul", 43, 0.9),
        ("colour", "nowhere", 0, 0.9),
        ("colour[*]", "red", 43, 0.9),
        ("colour[1].red", "1", 43, 0.9),
        ("title", "red", 300, 0.0),
    ] {
        let link = Link {
            text,
            is_rest: false,
            is_search: true,
            search_in: Some(SearchIn::Path(path)),
        };
        let filter = |indexes| {
            let condition = compile_chain(&[link]).expect("it compiles");
            workers.filter_by(&root, condition, indexes)
        };
        let ((expected, _), (found, share)) = (filter(None), filter(Some(&indexes)));
        assert_eq!(expected.matched, matched, "{link:?}");
        assert_eq!(found, expected, "{link:?}");
        assert!(share >= least_share, "{link:?}: {share}");
    }
}

/// A document tells of chunks before its index is complete. They stay as they are.
#[test]
fn a_document_that_is_still_read() {
    let items: Vec<String> = (0..2_000).map(|n| format!("{{\"a\":{}}}", n % 7)).collect();
    let text = format!("[{}]", items.join(","));
    let workers = workers(2);
    let (containers, _) = document(b"[]", 500);
    let root = containers.document(Arc::new(text.clone().into_bytes()), 0);
    let root = root.expect("it opens");
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    let filtered = workers.open(&root, "build", test);
    read_index(&*root);
    ended(&filtered).expect("it builds");
    let known = root.chunks().known;
    assert_eq!(index_of(&indexes, "a").chunks, known);
    assert!(index_of(&indexes, "a").built.is_some());
    same_as_the_pass(&workers, &root, "a == 3", &indexes);
}

#[test]
fn many_different_values() {
    // One, two and four bytes for each number of a value.
    let text: String = (0..70_000 + 300)
        .map(|n| format!("{{\"id\":{n},\"few\":{},\"b\":{}}}\n", n % 300, n % 5))
        .collect();
    let container = dynamic(&lines(text.clone(), 1_900_000));
    let workers = workers(2);
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["id", "few", "b"])
        .expect("it builds");
    for condition in [
        "id == 65537",
        "id > 65530 and id <= 65540",
        "few == 299 and b == 4",
        "few != 7",
        "id contains \"999\" or b == 1",
        "id % 1000 == few",
    ] {
        let share = same_as_the_pass(&workers, &container, condition, &indexes);
        assert!(share > 0.5, "{condition}: {share}");
    }
}

/// Half a million values in one chunk, each with a number of four bytes. No chunk of
/// 4 MiB has so many, so this one is wider.
#[test]
fn half_a_million_values() {
    let line = |n: usize| format!("{{\"a\":{n}}}\n");
    let text: String = (0..500_100).map(line).collect();
    let chunk = text.find("{\"a\":499999}").expect("it is there") as u64;
    let source = Arc::new(text.into_bytes());
    let size = source.len();
    let container = dynamic(&Arc::new(Lines::with_chunks(source, 0, chunk, 1 << 18)));
    read_index(&*container);
    let workers = workers(2);
    let site = Site::new();
    site.save_state(size);
    let indexes = site.open();
    workers
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    assert_eq!(site.pieces_of(Some("a"))[0].records, 499_999);
    for condition in ["a == 499998", "a == 65533 or a > 499990"] {
        let share = same_as_the_pass(&workers, &container, condition, &indexes);
        assert!(share > 0.9, "{condition}: {share}");
    }
}

/// The end of the last record against that of the container, as the pass asks it.
#[test]
fn what_an_answer_says_about_the_end() {
    // One value is its only record and ends with the document.
    let (_one, value) = document(b"5\n", 500);
    let (_other, list) = document(b"[5]\n", 500);
    let lines = dynamic(&lines(numbered(0..45), TEN));
    for (container, is_open_ended) in [(value, true), (list, false), (lines, false)] {
        let site = Site::new();
        site.save_state(1_800);
        let indexes = site.open();
        workers(1)
            .build(&indexes, &container, &["a"])
            .expect("it builds");
        let condition = compile("missing(a)").expect("it compiles");
        let reader = indexes.reader(&condition).expect("it helps");
        let chunk = container.chunk(0).expect("it is there");
        let answer = reader.answer(&condition, &*container, &chunk, &Cancel::new());
        let answer = answer.expect("it does not fail").expect("it is there");
        assert_eq!(answer.is_open_ended, is_open_ended);
    }
}

#[test]
fn another_condition_is_a_fault() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers(1)
        .build(&indexes, &container, &["a", "b"])
        .expect("it builds");
    let of = |text: &str| compile(text).expect("it compiles");
    let reader = indexes.reader(&of("a == 1")).expect("it helps");
    let chunk = container.chunk(0).expect("it is there");
    let answer = reader.answer(&of("b == 1"), &*container, &chunk, &Cancel::new());
    assert!(matches!(answer, Err(Error::Fault)));
    assert!(indexes.reader(&of("n == 1")).is_none());

    let cancel = Cancel::new();
    cancel.cancel();
    let answer = reader.answer(&of("a == 1"), &*container, &chunk, &cancel);
    assert!(matches!(answer, Err(Error::Cancelled)));
}

/// A chunk whose span is another one now is not answered.
#[test]
fn a_chunk_with_another_span_is_not_answered() {
    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    workers(1)
        .build(&indexes, &container, &["a"])
        .expect("it builds");
    let condition = compile("a == 1").expect("it compiles");
    let reader = indexes.reader(&condition).expect("it helps");
    let chunk = container.chunk(1).expect("it is there");
    let ask = |chunk: Chunk| {
        let answer = reader.answer(&condition, &*container, &chunk, &Cancel::new());
        answer.expect("it does not fail").is_some()
    };
    assert!(ask(chunk));
    for span in [
        Span::new(400, 799),
        Span::new(401, 800),
        Span::new(400, 1_200),
    ] {
        assert!(!ask(Chunk { span, ..chunk }));
    }
}

/// A build says nothing about the records, and asks to be asked again.
#[test]
fn what_a_build_answers() {
    let text = numbered(0..45);
    let lines = lines(text.clone(), TEN);
    let site = Site::new();
    site.save_state(text.len());
    let test: Arc<dyn RecordTest> = site.open().build(&paths(&["a"])).expect("it is made");
    assert!(!test.is_kept());
    assert!(!test.needs_number());
    let first = do_chunk(&*test, &*lines, 0, &Cancel::new()).expect("it writes");
    assert_eq!((first.records, first.is_open_ended), (10, false));
    assert_eq!((first.matches, first.open), (vec![0], vec![0]));
    let last = do_chunk(&*test, &*lines, 4, &Cancel::new()).expect("it writes");
    assert!(last.is_open_ended);
    assert_eq!(lines.bytes().size(), 1_800);
}

/// As a virus scanner does, which allows nobody to replace the file meanwhile.
#[test]
#[cfg(windows)]
fn a_list_that_another_program_reads_for_a_moment_is_replaced() {
    use std::os::windows::fs::OpenOptionsExt as _;
    const READ_BESIDE: u32 = 1;

    let text = numbered(0..45);
    let container = dynamic(&lines(text.clone(), TEN));
    let site = Site::new();
    site.save_state(text.len());
    let indexes = site.open();
    let test = indexes.build(&paths(&["a"])).expect("it is made");
    do_chunk(&*test, &*container, 0, &Cancel::new()).expect("it writes");
    indexes.save().expect("it writes");
    let list = site.data_of(Some("a")).with_extension("list");
    let before = fs::read(&list).expect("it is there");
    do_chunk(&*test, &*container, 1, &Cancel::new()).expect("it writes");
    let mut alone = fs::OpenOptions::new();
    let held = alone.read(true).share_mode(READ_BESIDE).open(&list);
    let held = held.expect("it is there");
    let reader = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(held);
    });
    indexes.save().expect("it waits, and writes");
    reader.join().expect("it ends");
    assert_ne!(fs::read(&list).expect("it is there"), before);
}
