//! What a profile holds while it reads a record with pending changes.

use std::sync::{Arc, Mutex, PoisonError};

use super::{profile_over, profile_over_within};
use crate::cancel::Cancel;
use crate::container::{Chunk, Container, LongRecords, Record, Walk};
use crate::error::Error;
use crate::jsonl::Lines;
use crate::limits::MIB;
use crate::overlay::{Current, Inserted, Laid, Look, Mark, Marks, Now, Splice};
use crate::record::RecordId;

/// Gives each record another text, or none, and tells when it is asked.
struct Texts<F> {
    file: Arc<dyn Container>,
    /// By the numbers of the records. `None`: as in the file.
    texts: Vec<Option<Arc<[u8]>>>,
    new: Vec<Inserted>,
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
        assert_eq!(look, Look::Whole);
        (self.asked)();
        let number = record.number.exact().ok_or(Error::Fault)?;
        let number = usize::try_from(number).expect("small");
        let span = record.text().ok_or(Error::Fault)?;
        Ok(self.texts[number - 1].as_ref().map(|text| {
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

    fn inserted(&self) -> &[Inserted] {
        &self.new
    }

    fn deleted(&self) -> u64 {
        0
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
        asked: || {
            let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
            held.push((long.taken(), alone.try_lock().is_err()));
        },
    };
    let given: Arc<Mutex<Vec<usize>>> = Arc::default();
    let log = Arc::clone(&given);
    let before = move |_, bytes, _: &LongRecords| {
        log.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(bytes);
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
    // The memory of a place is what the texts were read into: the long ones were at most
    // 6 MiB, and the large one came to its end last.
    let given = given.lock().unwrap_or_else(PoisonError::into_inner);
    let most = given.iter().max().copied();
    assert_eq!(most, Some(usize::try_from(18 * MIB).expect("small")));
}

#[test]
fn a_new_record_above_the_limit_is_only_counted() {
    let file: Arc<dyn Container> = Arc::new(Lines::new(Arc::new(b"1\n".to_vec()), 0, None));
    let new = [text(9), text(65 * MIB)].map(|text| Inserted {
        id: RecordId::Inserted {
            after: None,
            sequence: 1,
        },
        after: None,
        text: text.into(),
    });
    let laid = Texts {
        texts: vec![None],
        file: Arc::clone(&file),
        new: new.to_vec(),
        asked: || (),
    };
    let profile = profile_over(&*file, &laid, &Cancel::new()).expect("it reads");
    assert_eq!((profile.sampled, profile.whole), (3, true));
    // It is not said to be broken either.
    assert_eq!(profile.suggestions, []);
}
