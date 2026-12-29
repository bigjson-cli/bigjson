//! What a profile holds while it reads a record with pending changes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use super::{SeenType, profile_over, profile_over_within};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, LongRecords, Record, Use, Walk};
use crate::doc::Containers;
use crate::error::Error;
use crate::jsonl::Lines;
use crate::limits::{LISTED_MEMBERS_MAX, LONG_RECORDS_AT_ONCE, MIB};
use crate::overlay::{Current, Inserted, Laid, Look, Mark, Marks, Now, Splice};
use crate::record::RecordId;

/// Gives each record another text, or none, and tells when it is asked.
struct Texts<F> {
    file: Arc<dyn Container>,
    /// By the numbers of the records. `None`: as in the file.
    texts: Vec<Option<Arc<[u8]>>>,
    new: Vec<Inserted>,
    deleted: u64,
    /// This one, by its number, has more changes than can be looked at.
    crowded: Option<usize>,
    asked: F,
}

impl<F: Fn() + Send + Sync> Laid for Texts<F> {
    fn is_empty(&self) -> bool {
        false
    }

    fn marks(&self, _: &Chunk, _: &Cancel) -> Result<Option<Arc<Marks>>, Error> {
        Err(Error::Fault)
    }

    fn now(&self, record: &Record, look: Look, _: &Cancel) -> Result<Option<Now>, Error> {
        (self.asked)();
        let number = record.number.exact().ok_or(Error::Fault)?;
        let number = usize::try_from(number).expect("small");
        if self.crowded == Some(number) && look == Look::Whole {
            return Err(Error::TooLarge { bytes: 9, limit: 8 });
        }
        let span = record.text().ok_or(Error::Fault)?;
        Ok(self
            .texts
            .get(number - 1)
            .and_then(Option::as_ref)
            .map(|text| {
                let splice = Splice {
                    span,
                    text: Arc::clone(text),
                };
                Now {
                    mark: Mark::Edited,
                    text: Current::new(self.file.bytes(), span, [splice].into()),
                    key: None,
                    changed: Vec::new(),
                }
            }))
    }

    fn inserted(&self, _: &Cancel) -> Result<&[Inserted], Error> {
        Ok(&self.new)
    }

    fn deleted(&self) -> u64 {
        self.deleted
    }
}

fn text(bytes: u64) -> Vec<u8> {
    let mut text = vec![b'x'; usize::try_from(bytes).expect("small")];
    let last = text.len() - 1;
    (text[0], text[last]) = (b'"', b'"');
    text
}

/// A place is there before anybody reads a long record, also before a bulk change does that.
/// One that is longer now gets a larger one, and never a second.
#[test]
fn a_changed_record_of_a_profile_has_a_place() {
    let in_file = [9, 5 * MIB, 17 * MIB, 9, 5 * MIB, 5 * MIB, 9];
    let now = [
        Some(8),
        Some(5 * MIB + 1),
        Some(9),
        Some(6 * MIB),
        Some(18 * MIB),
        None,
        Some(65 * MIB),
    ];
    let bytes = in_file.map(text).join(&b'\n');
    let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    let (alone, long) = (Mutex::new(()), LongRecords::default());
    let held = Mutex::new(Vec::new());
    let laid = Texts {
        texts: now
            .map(|bytes| bytes.map(|bytes| text(bytes).into()))
            .to_vec(),
        file: Arc::clone(&file),
        new: Vec::new(),
        deleted: 0,
        crowded: None,
        asked: || {
            let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
            held.push((long.taken(), alone.try_lock().is_err()));
        },
    };
    let given: Arc<Mutex<Vec<(Use, usize)>>> = Arc::default();
    let log = Arc::clone(&given);
    let before = move |usage, bytes, _: &LongRecords| {
        let mut given = log.lock().unwrap_or_else(PoisonError::into_inner);
        given.push((usage, bytes));
    };
    assert!(long.before_giving.0.set(Box::new(before)).is_ok());
    let how = Walk {
        cancel: &Cancel::new(),
        alone: &alone,
        long: &long,
    };
    let profile = profile_over_within(&*file, &laid, how).expect("it reads");
    assert_eq!((profile.sampled, profile.whole), (7, true));
    let held = held.into_inner().unwrap_or_else(PoisonError::into_inner);
    let (none, long_one, large) = ((0, false), (1, false), (1, true));
    assert_eq!(
        held,
        [none, long_one, large, none, long_one, long_one, none]
    );
    assert_eq!((long.taken(), long.awake()), (0, 0));
    // What the texts were read into, and no other memory.
    let given = given.lock().unwrap_or_else(PoisonError::into_inner);
    let most = |wanted| {
        let given = given.iter().filter(|(usage, _)| *usage == wanted);
        given.map(|(_, bytes)| *bytes as u64).max()
    };
    assert_eq!(most(Use::Long), Some(6 * MIB));
    assert_eq!(most(Use::Large), Some(18 * MIB));
}

/// Others have all places but one.
#[test]
fn a_changed_record_of_a_profile_waits_for_no_second_place() {
    let bytes = text(5 * MIB);
    let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(bytes), 0, None));
    let laid = Texts {
        texts: vec![Some(text(17 * MIB).into())],
        file: Arc::clone(&file),
        new: Vec::new(),
        deleted: 0,
        crowded: None,
        asked: || (),
    };
    let shared = (Cancel::new(), Mutex::new(()), LongRecords::default());
    let (cancel, alone, long) = &shared;
    let how = Walk {
        cancel,
        alone,
        long,
    };
    let _places = [(); LONG_RECORDS_AT_ONCE - 1].map(|()| how.hold_long().expect("a place"));
    let ended = AtomicBool::new(false);
    let profile = thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            while !ended.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(20) {
                thread::sleep(Duration::from_millis(1));
            }
            // So that this test fails and does not hang.
            cancel.cancel();
        });
        let profile = profile_over_within(&*file, &laid, how);
        ended.store(true, Ordering::SeqCst);
        profile
    });
    assert_eq!(profile.expect("it does not wait").sampled, 1);
}

fn document(text: String) -> Arc<dyn Container> {
    let root = Containers::new().document(Arc::new(text.into_bytes()), 0);
    root.expect("it opens")
}

/// A bulk change reads a member for the sample, and once more for the list of members. The
/// place is back before the type of a number asks for one.
#[test]
fn a_changed_member_of_a_profile_has_a_place() {
    let digits = "7".repeat(usize::try_from(5 * MIB).expect("small"));
    let file = document(format!("{{\"a\":{digits},\"b\":1}}"));
    let shared = (Cancel::new(), Mutex::new(()), LongRecords::default());
    let (cancel, alone, long) = &shared;
    let held = Mutex::new(Vec::new());
    let laid = Texts {
        texts: vec![Some(digits.clone().into_bytes().into()), None],
        file: Arc::clone(&file),
        new: Vec::new(),
        deleted: 0,
        crowded: None,
        asked: || {
            let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
            held.push(long.taken());
        },
    };
    let how = Walk {
        cancel,
        alone,
        long,
    };
    let _places = [(); LONG_RECORDS_AT_ONCE - 1].map(|()| how.hold_long().expect("a place"));
    let ended = AtomicBool::new(false);
    let profile = thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            while !ended.load(Ordering::SeqCst) && started.elapsed() < Duration::from_secs(20) {
                thread::sleep(Duration::from_millis(1));
            }
            // So that this test fails and does not hang.
            cancel.cancel();
        });
        let profile = profile_over_within(&*file, &laid, how);
        ended.store(true, Ordering::SeqCst);
        profile
    });
    let members = profile.expect("it does not wait").members;
    let seen = members
        .expect("an object")
        .iter()
        .map(|one| one.seen)
        .collect::<Vec<_>>();
    assert_eq!(seen, [SeenType::Integer; 2]);
    let held = held.into_inner().unwrap_or_else(PoisonError::into_inner);
    let (others, all) = (LONG_RECORDS_AT_ONCE - 1, LONG_RECORDS_AT_ONCE);
    assert_eq!(held, [all, others, all, others]);
}

/// The number of the deleted ones can be about more records than were found so far.
#[test]
fn no_more_members_than_are_listed() {
    let members: Vec<_> = (0..=LISTED_MEMBERS_MAX)
        .map(|at| format!("\"{at}\":1"))
        .collect();
    let file = document(format!("{{{}}}", members.join(",")));
    let laid = Texts {
        texts: Vec::new(),
        file: Arc::clone(&file),
        new: Vec::new(),
        deleted: 1,
        crowded: None,
        asked: || (),
    };
    let profile = profile_over(&*file, &laid, &Cancel::new()).expect("it reads");
    assert_eq!(profile.members, None);
}

/// It is like a record that is too large: only its beginning tells what it is.
#[test]
fn a_member_with_too_many_changes() {
    let file = document(r#"{"a":[1,2],"b":[{"c":1}]}"#.to_owned());
    let laid = Texts {
        texts: vec![None, Some((*b"[7,8,9]").into())],
        file: Arc::clone(&file),
        new: Vec::new(),
        deleted: 0,
        crowded: Some(2),
        asked: || (),
    };
    let profile = profile_over(&*file, &laid, &Cancel::new()).expect("it reads");
    let members = profile.members.expect("an object");
    let seen = members.iter().map(|member| (member.seen, member.children));
    let expected = [(SeenType::Array, Some(2)), (SeenType::Array, None)];
    assert_eq!(seen.collect::<Vec<_>>(), expected);
    assert_eq!((profile.sampled, profile.whole), (2, true));
    // Half of them in the one that was read.
    assert_eq!(profile.fields[0].values[0].share, 1.0);
}

#[test]
fn a_text_above_the_limit_is_only_counted() {
    let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(b"1\n".to_vec()), 0, None));
    let mut large = text(65 * MIB);
    large.splice(..1, *b"[\"");
    large.push(b']');
    // The same in the place of the only record.
    let texts = vec![Some(large.clone().into())];
    let new = [text(9), large].map(|text| Inserted {
        id: RecordId::Inserted {
            after: None,
            sequence: 1,
        },
        after: None,
        text: text.into(),
    });
    let laid = Texts {
        texts,
        file: Arc::clone(&file),
        new: new.to_vec(),
        deleted: 0,
        crowded: None,
        asked: || (),
    };
    let profile = profile_over(&*file, &laid, &Cancel::new()).expect("it reads");
    assert_eq!((profile.sampled, profile.whole), (3, true));
    // Nobody has looked into them, and they are not said to be broken.
    assert_eq!(profile.fields, []);
    assert_eq!(profile.suggestions, []);
}
