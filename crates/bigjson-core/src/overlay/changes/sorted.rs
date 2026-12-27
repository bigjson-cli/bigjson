//! A sorted set that is changed by making a new one. The two share all blocks in which
//! nothing is another one, so a step costs a list of blocks and the block that it changes.

use std::sync::Arc;

/// Most entries of a block.
const BLOCK_ENTRIES: usize = 256;

/// Something with a place in the file.
pub(super) trait Placed {
    type Key: Ord + Copy;

    /// No two entries of a set have the same.
    fn key(&self) -> Self::Key;

    /// Where it ends.
    fn end(&self) -> u64;
}

struct Block<T> {
    /// Never empty.
    entries: Box<[Arc<T>]>,
    /// The largest end of them.
    end: u64,
}

pub(super) struct Sorted<T> {
    blocks: Arc<[Arc<Block<T>>]>,
    len: usize,
}

impl<T> Clone for Sorted<T> {
    fn clone(&self) -> Self {
        Self {
            blocks: Arc::clone(&self.blocks),
            len: self.len,
        }
    }
}

impl<T> Default for Sorted<T> {
    fn default() -> Self {
        Self {
            blocks: Arc::new([]),
            len: 0,
        }
    }
}

impl<T: Placed> Sorted<T> {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The bytes that its blocks take, about, without the entries.
    pub fn bytes(&self) -> u64 {
        let block = size_of::<Block<T>>() + 3 * super::ALLOCATED_BYTES + 8;
        (self.blocks.len() * block + self.len * size_of::<Arc<T>>()) as u64
    }

    /// The first block that can hold an entry from `key` on.
    fn block_of(&self, key: T::Key) -> usize {
        let after = self
            .blocks
            .partition_point(|block| block.entries[0].key() <= key);
        after.saturating_sub(1)
    }

    /// The entries with this key and higher ones, in order.
    pub fn from(&self, key: T::Key) -> impl Iterator<Item = &Arc<T>> {
        let blocks = &self.blocks[self.block_of(key)..];
        let mut skip = blocks.first().map_or(0, |block| {
            block.entries.partition_point(|entry| entry.key() < key)
        });
        blocks
            .iter()
            .flat_map(move |block| &block.entries[std::mem::take(&mut skip)..])
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<T>> {
        self.blocks.iter().flat_map(|block| &block.entries)
    }

    pub fn get(&self, key: T::Key) -> Option<&Arc<T>> {
        self.from(key).next().filter(|entry| entry.key() == key)
    }

    /// Whether one of the entries before `key` ends behind `offset`. Entries can lie in one
    /// another, so the last one before `key` does not tell it.
    pub fn is_over(&self, key: T::Key, offset: u64) -> bool {
        self.has_before(key, offset, |_| true)
    }

    /// The same for one of a kind.
    pub fn has_before(&self, key: T::Key, offset: u64, is_it: impl Fn(&T) -> bool) -> bool {
        self.blocks
            .iter()
            .take_while(|block| block.entries[0].key() < key)
            .filter(|block| block.end > offset)
            .flat_map(|block| &block.entries)
            .take_while(|entry| entry.key() < key)
            .any(|entry| entry.end() > offset && is_it(entry))
    }

    /// The set without the entries with the keys of `out`, and with those of `put`. Both are
    /// in order, and all of `out` are there.
    pub fn with(&self, out: &[Arc<T>], put: &[Arc<T>]) -> Self {
        if out.is_empty() && put.is_empty() {
            return self.clone();
        }
        let mut blocks: Vec<Arc<Block<T>>> = Vec::with_capacity(self.blocks.len() + 1);
        let (mut out, mut put) = (out, put);
        let mut len = 0;
        for index in 0..self.blocks.len().max(1) {
            let next = self.blocks.get(index + 1).map(|next| next.entries[0].key());
            let upto = |entries: &[Arc<T>]| {
                next.map_or(entries.len(), |next| {
                    entries.partition_point(|entry| entry.key() < next)
                })
            };
            let (gone, out_after) = out.split_at(upto(out));
            let (new, put_after) = put.split_at(upto(put));
            (out, put) = (out_after, put_after);
            let block = self.blocks.get(index);
            if gone.is_empty() && new.is_empty() {
                blocks.extend(block.cloned());
                len += block.map_or(0, |block| block.entries.len());
                continue;
            }
            let old = block.map_or(&[][..], |block| &block.entries);
            let merged = merge(old, gone, new);
            len += merged.len();
            // Two halves, so that the next entries find room in them.
            let most = if merged.len() > BLOCK_ENTRIES {
                BLOCK_ENTRIES / 2
            } else {
                BLOCK_ENTRIES
            };
            for entries in merged.chunks(most) {
                blocks.push(Arc::new(Block {
                    end: entries.iter().map(|entry| entry.end()).max().unwrap_or(0),
                    entries: entries.into(),
                }));
            }
        }
        Self {
            blocks: blocks.into(),
            len,
        }
    }
}

fn merge<T: Placed>(old: &[Arc<T>], out: &[Arc<T>], put: &[Arc<T>]) -> Vec<Arc<T>> {
    let mut merged = Vec::with_capacity(old.len() + put.len() - out.len().min(old.len()));
    let mut out = out.iter().map(|entry| entry.key()).peekable();
    let mut put = put.iter().peekable();
    for entry in old {
        if out.next_if_eq(&entry.key()).is_some() {
            continue;
        }
        while let Some(new) = put.next_if(|new| new.key() < entry.key()) {
            merged.push(Arc::clone(new));
        }
        merged.push(Arc::clone(entry));
    }
    debug_assert!(out.next().is_none(), "an entry that goes is not there");
    merged.extend(put.cloned());
    merged
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[derive(Debug, PartialEq)]
    struct Run(u64, u64);

    impl Placed for Run {
        type Key = u64;

        fn key(&self) -> u64 {
            self.0
        }

        fn end(&self) -> u64 {
            self.1
        }
    }

    /// Every answer is that of a map, whatever goes and comes, and the older sets stay.
    #[test]
    fn a_sorted_set_is_a_map() {
        let mut state = 11_u64;
        let mut next = move |below: u64| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below
        };
        let mut set = Sorted::default();
        let mut map: BTreeMap<u64, Arc<Run>> = BTreeMap::new();
        let mut older = Vec::new();
        for round in 0..150 {
            let mut out: Vec<Arc<Run>> = Vec::new();
            let goes = [1, 3, 9][round % 3];
            for entry in map.values() {
                if next(10) + 1 < goes && round > 40 {
                    out.push(Arc::clone(entry));
                }
            }
            for entry in &out {
                map.remove(&entry.0);
            }
            let mut put = BTreeMap::new();
            for _ in 0..next(300) {
                let start = next(5_000);
                if !map.contains_key(&start) {
                    put.insert(start, Arc::new(Run(start, start + next(40))));
                }
            }
            map.extend(put.clone());
            let put: Vec<Arc<Run>> = put.into_values().collect();
            let before = set.clone();
            set = set.with(&out, &put);
            assert!(set.iter().eq(map.values()), "round {round}");
            assert_eq!((set.len, set.is_empty()), (map.len(), map.is_empty()));
            assert!(
                set.blocks
                    .iter()
                    .all(|block| { (1..=BLOCK_ENTRIES).contains(&block.entries.len()) })
            );
            for _ in 0..20 {
                let (key, offset) = (next(5_100), next(5_100));
                assert!(set.from(key).eq(map.range(key..).map(|(_, run)| run)));
                assert_eq!(set.get(key), map.get(&key));
                let is_over = map.range(..key).any(|(_, run)| run.1 > offset);
                assert_eq!(set.is_over(key, offset), is_over);
            }
            older.push((before, map.clone(), out, put));
        }
        // Backwards: what a step put in goes, and what it took out comes.
        for (before, _, out, put) in older.iter().rev() {
            set = set.with(put, out);
            assert!(set.iter().eq(before.iter()));
        }
    }

    /// One new entry copies one block of a large set.
    #[test]
    fn a_large_set_shares_its_blocks() {
        let all: Vec<_> = (0..100_000).map(|at| Arc::new(Run(2 * at, 0))).collect();
        let set = Sorted::default().with(&[], &all);
        let more = set.with(&[], &[Arc::new(Run(50_001, 0))]);
        let shared = more
            .blocks
            .iter()
            .filter(|block| Arc::strong_count(block) == 2)
            .count();
        assert!(set.blocks.len() - shared <= 1, "{shared}");
        assert!(more.blocks.len() < 1_000);
    }
}
