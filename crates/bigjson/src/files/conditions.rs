//! The compiled conditions of all open filters: each one is there once, only as
//! long as somebody uses it, and all together they have a limit.
//!
//! A compiled condition can take hundreds of megabytes. The passes keep the tests
//! of closed filters with their results, so what a test holds is only a [`Slot`],
//! which has the condition as long as a view, a window or an export holds it.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

use bigjson_core::cond::{Condition, Highlight};
use bigjson_core::limits::{GIB, KIB, MIB};

use super::lock;
use crate::failure::Failure;
use crate::protocol::ErrorCode;

/// The most memory that the conditions of all tabs may take, as far as it can be
/// guessed. Two may always be there, whatever they take: the page closes the old
/// view only when the new one is open.
const ALL_MAX_BYTES: u64 = GIB;
const ALWAYS_ALLOWED: usize = 2;

/// What a condition was measured to take at most for each byte of its text,
/// without its regular expressions.
const BYTES_FOR_TEXT_BYTE: u64 = 470;

/// What a regular expression was measured to take, rounded up: for itself, for a
/// character, for a class such as `\d`, and for one of very many characters such
/// as `\w`. The core allows none that takes more than about [`PATTERN_MAX_BYTES`].
const PATTERN_BYTES: u64 = 120 * KIB;
const CHARACTER_BYTES: u64 = KIB / 2;
const CLASS_BYTES: u64 = 25 * KIB;
const LARGE_CLASS_BYTES: u64 = 90 * KIB;
const PATTERN_MAX_BYTES: u64 = 20 * MIB;

/// The conditions that are in use, by the names of their filters.
pub(crate) struct Conditions {
    slots: Mutex<HashMap<String, Weak<Slot>>>,
    max_bytes: u64,
}

impl Default for Conditions {
    fn default() -> Self {
        Self::with_limit(ALL_MAX_BYTES)
    }
}

/// The place of a condition. Two filters with one name share it.
#[derive(Default)]
pub(crate) struct Slot {
    condition: Mutex<Weak<InPlace>>,
}

struct InPlace {
    condition: Condition,
    bytes: u64,
}

/// Keeps a condition in its place.
#[derive(Clone)]
pub(crate) struct Placed {
    slot: Arc<Slot>,
    held: Arc<InPlace>,
}

impl Conditions {
    fn with_limit(max_bytes: u64) -> Self {
        Self {
            slots: Mutex::default(),
            max_bytes,
        }
    }

    /// The condition of this name, if somebody uses it.
    pub fn find(&self, name: &str) -> Option<Placed> {
        let slot = lock(&self.slots).get(name)?.upgrade()?;
        slot.placed()
    }

    /// Puts a condition into the place for its name, or drops it when there is
    /// one already.
    ///
    /// # Errors
    ///
    /// `filter` when all conditions together would take too much. The protocol has
    /// no code of its own for this, and with this one the page keeps the old view
    /// and says it at the filter.
    pub fn place(&self, name: &str, condition: Condition) -> Result<Placed, Failure> {
        let bytes = guessed_bytes(name.len(), condition.highlights());
        let mut slots = lock(&self.slots);
        // Those that neither a view nor a kept result needs any more.
        slots.retain(|_, slot| slot.strong_count() > 0);
        let known = slots.get(name).and_then(Weak::upgrade);
        if let Some(placed) = known.as_ref().and_then(|slot| slot.placed()) {
            return Ok(placed);
        }
        let used = slots.values().filter_map(Weak::upgrade);
        let used: Vec<u64> = used
            .filter_map(|slot| slot.placed().map(|placed| placed.held.bytes))
            .collect();
        if used.len() >= ALWAYS_ALLOWED && used.iter().sum::<u64>() + bytes > self.max_bytes {
            return Err(Failure::new(
                ErrorCode::Filter,
                "The open filters need too much memory. Clear one of them first.",
            ));
        }
        let slot = known.unwrap_or_default();
        let held = Arc::new(InPlace { condition, bytes });
        *lock(&slot.condition) = Arc::downgrade(&held);
        slots.insert(name.to_owned(), Arc::downgrade(&slot));
        Ok(Placed { slot, held })
    }
}

impl Placed {
    pub fn condition(&self) -> &Condition {
        &self.held.condition
    }

    pub fn slot(&self) -> Arc<Slot> {
        Arc::clone(&self.slot)
    }
}

thread_local! {
    /// The condition that this thread uses for the chunk that it is testing. All
    /// threads would otherwise count the same number up and down for each record.
    static AT_WORK: RefCell<Option<Placed>> = const { RefCell::new(None) };
}

/// Lets go of the condition of a chunk at the end of the chunk, also by a panic.
pub(crate) struct ChunkEnd;

impl Drop for ChunkEnd {
    fn drop(&mut self) {
        let used = AT_WORK.take();
        drop(used);
    }
}

impl Slot {
    fn placed(self: &Arc<Self>) -> Option<Placed> {
        let held = lock(&self.condition).upgrade()?;
        Some(Placed {
            slot: Arc::clone(self),
            held,
        })
    }

    /// Asks the condition about a record. `None` when nobody uses it any more:
    /// then the pass was stopped, too. Until the end of the chunk the thread keeps
    /// the condition: see [`ChunkEnd`].
    pub fn with<T>(self: &Arc<Self>, question: impl FnOnce(&Condition) -> T) -> Option<T> {
        AT_WORK.with_borrow_mut(|used| {
            if !used
                .as_ref()
                .is_some_and(|used| Arc::ptr_eq(&used.slot, self))
            {
                *used = self.placed();
            }
            Some(question(used.as_ref()?.condition()))
        })
    }
}

/// About how much memory a condition takes. The core does not tell it.
fn guessed_bytes(text_bytes: usize, highlights: &[Highlight]) -> u64 {
    let patterns = highlights.iter().map(|highlight| match highlight {
        Highlight::Pattern { pattern, .. } => pattern_bytes(pattern),
        Highlight::Text { .. } => 0,
    });
    patterns.fold(text_bytes as u64 * BYTES_FOR_TEXT_BYTE, u64::saturating_add)
}

/// The same for a regular expression that compiles: what is repeated counts as
/// often as it is repeated.
fn pattern_bytes(pattern: &str) -> u64 {
    // For each open group what is in it so far, and at last what is outside.
    let mut groups = vec![0_u64];
    let mut last = 0_u64;
    let mut rest = pattern;
    while let Some(character) = rest.chars().next() {
        let mut length = character.len_utf8();
        let mut part = CHARACTER_BYTES * length as u64;
        match character {
            '(' => {
                groups.push(0);
                part = 0;
            }
            ')' => {
                part = if groups.len() > 1 {
                    groups.pop().unwrap_or(0)
                } else {
                    0
                }
            }
            '{' => {
                length = rest.find('}').map_or(rest.len(), |end| end + 1);
                let counts = rest[1..length].split(|other: char| !other.is_ascii_digit());
                let most = counts.filter_map(|count| count.parse::<u64>().ok()).max();
                // It was counted once.
                part = last.saturating_mul(most.unwrap_or(1).saturating_sub(1));
            }
            '\\' => (length, part) = escaped(rest),
            '[' => {
                (length, part) = class(rest);
            }
            _ => {}
        }
        if let Some(group) = groups.last_mut() {
            *group = group.saturating_add(part);
        }
        last = part;
        rest = &rest[length..];
    }
    let all = groups.into_iter().fold(PATTERN_BYTES, u64::saturating_add);
    all.min(PATTERN_MAX_BYTES)
}

/// The length and the memory of what begins with a backslash.
fn escaped(text: &str) -> (usize, u64) {
    let Some(kind) = text[1..].chars().next() else {
        return (text.len(), 0);
    };
    let mut length = 1 + kind.len_utf8();
    // `\p{Greek}`, `\x{e9}`: this is no repetition.
    if "pPxuU".contains(kind) && text[length..].starts_with('{') {
        length += text[length..].find('}').map_or(0, |end| end + 1);
    }
    let bytes = match kind {
        'w' | 'W' | 'p' | 'P' => LARGE_CLASS_BYTES,
        'd' | 'D' | 's' | 'S' | 'b' | 'B' => CLASS_BYTES,
        _ => CHARACTER_BYTES,
    };
    (length, bytes)
}

/// The same for `[…]`, with the classes in it.
fn class(text: &str) -> (usize, u64) {
    let (mut depth, mut length, mut bytes) = (0_usize, 0, CHARACTER_BYTES);
    while let Some(character) = text[length..].chars().next() {
        let (step, part) = match character {
            '\\' => escaped(&text[length..]),
            other => (other.len_utf8(), CHARACTER_BYTES),
        };
        // They become one class.
        bytes = bytes.max(part);
        // A `]` that comes first stands for itself.
        let is_first = text[1..length.max(1)].chars().all(|other| other == '^');
        length += step;
        match character {
            '[' => depth += 1,
            ']' if !(depth == 1 && is_first) => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            break;
        }
    }
    (length, bytes)
}

#[cfg(test)]
mod tests {
    use bigjson_core::cond::compile;

    use super::*;

    fn place(conditions: &Conditions, name: &str, patterns: &str) -> Result<Placed, Failure> {
        let condition = compile(patterns).expect("it compiles");
        conditions.place(name, condition)
    }

    /// Guessed at more than half of `LIMIT`.
    const LARGE: &str = r"a matches /\w{10}/";
    const LIMIT: u64 = 3 * MIB / 2;

    #[test]
    fn open_filters_have_a_limit_together() {
        assert!(pattern_bytes(r"\w{10}") > LIMIT / 2);
        let conditions = Conditions::with_limit(LIMIT);
        // The page opens the new one before it closes the old one.
        let first = place(&conditions, "1", LARGE).expect("the first");
        let second = place(&conditions, "2", LARGE).expect("the second");
        for _ in 0..2 {
            let failure = place(&conditions, "3", LARGE).err().expect("no room");
            assert_eq!(failure.code, ErrorCode::Filter);
            assert!(failure.message.contains("memory"), "{failure}");
        }
        // One that is open takes no more memory for another view.
        assert!(place(&conditions, "2", "a = 1").is_ok());
        assert!(conditions.find("2").is_some() && conditions.find("3").is_none());
        drop(first);
        // The slot of the first one stays, as with a kept result.
        let kept = second.slot();
        drop(second);
        assert!(conditions.find("2").is_none());
        let small: Vec<_> = (0..5)
            .map(|name| place(&conditions, &format!("s{name}"), "a matches /^x\\d+/i"))
            .collect();
        assert!(small.iter().all(Result::is_ok));
        let again = place(&conditions, "2", "a = 1").expect("there is room");
        assert!(Arc::ptr_eq(&again.slot(), &kept));
    }

    /// The memory was measured for 40 such expressions each, after three threads
    /// had used them.
    #[test]
    fn a_guess_is_not_below_what_was_measured() {
        for (pattern, measured) in [
            ("time out", 64_000),
            ("foo|bar|baz", 57_000),
            (r"\w+", 129_000),
            (r"\w{40}", 3_220_000),
            (r"\W{10}", 824_000),
            (".{10}", 72_000),
            (".*x.*y", 107_000),
            (r"\d{10}", 231_000),
            (r"\p{L}{10}", 759_000),
            (r"\p{Greek}{40}", 387_000),
            (r"[\w\p{L}]{40}x{50}\p{Greek}{40}", 2_781_000),
            ("x{1000}", 272_000),
            ("[a-z]{1000}", 466_000),
            (r"(\w{5}){5}", 2_073_000),
            (r"(\w{20}){9}", 11_350_000),
            (r"\bword\b", 70_000),
            ("^[a-z0-9]+(-[a-z0-9]+)*$", 115_000),
            (r"[\p{L}\p{N}\p{S}]{10}", 917_000),
            ("(a{0,20}){0,20}", 119_000),
        ] {
            let guessed = pattern_bytes(pattern);
            assert!(guessed >= measured, "{pattern}: {guessed}");
            // Nor far above it, or everyday filters would be refused.
            assert!(guessed <= 10 * measured, "{pattern}: {guessed}");
        }
        assert_eq!(pattern_bytes(r"(\w{1000}){1000}"), PATTERN_MAX_BYTES);
        // Whatever is in it, it ends.
        for pattern in [
            "",
            "[]a]",
            "[^]]{3}",
            "[[a]&&[b]]",
            r"\",
            "a{",
            "é{2}",
            ")",
            "[",
            r"\p{",
            "{3}",
        ] {
            assert!(pattern_bytes(pattern) < MIB, "{pattern}");
        }
    }
}
