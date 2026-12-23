//! Finding a name among the names that the paths of a
//! [`Picker`](super::Picker) have at one place.

use std::hash::{BuildHasher, RandomState};

use super::text::decode_string;

/// Up to so many names are compared one after the other, which costs less than
/// a hash.
const FEW: usize = 8;

/// Names, each with the node that it leads to.
#[derive(Default)]
pub(super) struct Names {
    entries: Vec<Entry>,
    /// The length of the longest one in bytes.
    longest: usize,
    /// One bit for each length that occurs. The last one is for all lengths from
    /// 63 on.
    lengths: u64,
    /// Used from more than [`FEW`] names on: the places in `entries`, by the
    /// hashes of the names. At most half of it is in use.
    ///
    /// It holds nothing of a file, and its key is random. So neither names that
    /// a file chose nor names that a condition chose can make it slow.
    table: Vec<Option<u32>>,
    key: u64,
}

struct Entry {
    /// [`last_word`] of the name.
    word: u64,
    name: Box<[u8]>,
    child: usize,
}

impl Names {
    /// Adds a name that is not there yet.
    pub(super) fn add(&mut self, name: &str, child: usize) {
        let name = name.as_bytes();
        self.longest = self.longest.max(name.len());
        self.lengths |= length_bit(name);
        self.entries.push(Entry {
            word: last_word(name),
            name: name.into(),
            child,
        });
        let count = self.entries.len();
        if 2 * count > self.table.len() && count > FEW {
            self.key = RandomState::new().hash_one(count) | 1;
            self.table = vec![None; (4 * count).next_power_of_two()];
            for at in 0..count {
                self.enter(at);
            }
        } else if count > FEW {
            self.enter(count - 1);
        }
    }

    /// Puts an entry into the table.
    fn enter(&mut self, at: usize) {
        let mut slot = self.slot(&self.entries[at].name);
        while self.table[slot].is_some() {
            slot = (slot + 1) % self.table.len();
        }
        self.table[slot] = Some(u32::try_from(at).expect("a condition has fewer names"));
    }

    /// What the name of a member leads to. `literal` is the name as it is
    /// written, with its quotes. `is_plain` says that it has no escape and is
    /// UTF-8, so that it is written as it reads.
    #[inline]
    pub(super) fn find(&self, literal: &[u8], is_plain: bool) -> Option<usize> {
        let written = &literal[1..literal.len() - 1];
        if is_plain {
            return self.find_text(written);
        }
        // The longest way to write a letter has 6 bytes: `\u0061`.
        if written.len() > 6 * self.longest {
            return None;
        }
        self.find_text(decode_string(literal).as_bytes())
    }

    /// The same for the text that a name stands for.
    #[inline]
    pub(super) fn find_text(&self, name: &[u8]) -> Option<usize> {
        if self.lengths & length_bit(name) == 0 {
            return None;
        }
        let word = last_word(name);
        let is_it = |entry: &&Entry| entry.word == word && *entry.name == *name;
        if self.table.is_empty() {
            return self.entries.iter().find(is_it).map(|entry| entry.child);
        }
        let mut slot = self.slot(name);
        while let Some(at) = self.table[slot] {
            let entry = &self.entries[at as usize];
            if is_it(&entry) {
                return Some(entry.child);
            }
            slot = (slot + 1) % self.table.len();
        }
        None
    }

    /// Where the search for a name begins in the table.
    fn slot(&self, name: &[u8]) -> usize {
        let mix = |hash: u64, word: u64| {
            let product = u128::from(hash ^ word) * u128::from(self.key);
            (product ^ (product >> 64)) as u64
        };
        let mut words = name.chunks_exact(8);
        let mut hash = mix(!self.key, name.len() as u64);
        for word in &mut words {
            hash = mix(hash, last_word(word));
        }
        hash = mix(hash, last_word(words.remainder()));
        (hash % self.table.len() as u64) as usize
    }
}

fn length_bit(name: &[u8]) -> u64 {
    1 << name.len().min(63)
}

/// The last 8 bytes as a number. A shorter text gives a number that no other
/// text of its length gives. Names differ more often at the end than at the
/// start.
#[inline]
fn last_word(text: &[u8]) -> u64 {
    if let Some(word) = text.last_chunk::<8>() {
        return u64::from_le_bytes(*word);
    }
    if let (Some(first), Some(last)) = (text.first_chunk::<4>(), text.last_chunk::<4>()) {
        return u64::from(u32::from_le_bytes(*first)) << 32 | u64::from(u32::from_le_bytes(*last));
    }
    text.iter()
        .fold(0, |word, &byte| word << 8 | u64::from(byte))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::super::text::{decode_string, is_name};
    use super::*;

    /// As it was done before there was a table: each name is compared.
    fn plain_find(names: &[String], literal: &[u8]) -> Option<usize> {
        names.iter().position(|name| is_name(literal, name))
    }

    fn is_plain(literal: &[u8]) -> bool {
        !literal.contains(&b'\\') && std::str::from_utf8(literal).is_ok()
    }

    fn check(names: &[String], literal: &[u8]) -> Option<usize> {
        let mut all = Names::default();
        for (at, name) in names.iter().enumerate() {
            all.add(name, at);
        }
        let found = all.find(literal, is_plain(literal));
        assert_eq!(
            found,
            plain_find(names, literal),
            "{literal:?} in {names:?}"
        );
        found
    }

    #[test]
    fn a_name_that_is_not_utf8_matches_its_shown_form() {
        for more in [0, 100] {
            let mut names = vec!["a\u{fffd}b".to_owned(), "\u{fffd}".to_owned()];
            names.extend((0..more).map(|at| format!("n{at}")));
            assert_eq!(check(&names, b"\"a\xffb\""), Some(0));
            assert_eq!(check(&names, b"\"\xff\""), Some(1));
            assert_eq!(check(&names, b"\"\xff\xff\""), None);
            assert_eq!(check(&names, "\"\u{fffd}\"".as_bytes()), Some(1));
            assert_eq!(check(&names, b"\"\\ud800\""), Some(1));
        }
    }

    #[test]
    fn a_name_is_as_long_as_it_likes() {
        let names: Vec<_> = (0..100).map(|length| "é".repeat(length)).collect();
        for (at, name) in names.iter().enumerate() {
            assert_eq!(check(&names, format!("\"{name}\"").as_bytes()), Some(at));
            let escaped = format!("\"{}\"", "\\u00e9".repeat(at));
            assert_eq!(check(&names, escaped.as_bytes()), Some(at));
            assert_eq!(check(&names, format!("\"{name}x\"").as_bytes()), None);
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn finding_equals_comparing_each(
            names in prop::collection::hash_set("[ab\\\\u0061é]{0,3}|[a-c]{7,10}", 0..40),
            others in prop::collection::vec(prop_oneof![
                "(a|b|\\\\\\\\|\\\\u0061|\\\\u00e9|é){0,4}|[a-c]{7,10}"
                    .prop_map(String::into_bytes),
                prop::collection::vec(prop::sample::select(b"ab\xff\xc3".to_vec()), 0..4),
            ], 0..10),
        ) {
            let names: Vec<_> = names.into_iter().collect();
            let known = names.iter().map(|name| {
                let written = serde_json::to_string(name).expect("a text");
                assert_eq!(decode_string(written.as_bytes()), **name);
                written.into_bytes()
            });
            let others = others.into_iter().map(|name| [b"\"", &name[..], b"\""].concat());
            for literal in known.chain(others) {
                check(&names, &literal);
            }
        }
    }
}
