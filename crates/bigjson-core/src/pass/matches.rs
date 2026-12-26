//! Which records of a chunk match.

/// The matches of a chunk, as positions from 0.
///
/// The smaller one of two forms: a list, or one bit for each record. None and all
/// take nothing. So it never takes more than a bit for each record, besides the
/// value itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Matches {
    None,
    /// All of so many records.
    All(u32),
    /// The positions, which go up.
    List(Box<[u32]>),
    /// The bits of eight records in each byte, the lowest one first.
    Bits(Box<[u8]>),
}

/// Takes the matches of a chunk one after the other.
#[derive(Default)]
pub(super) struct Collector {
    bits: Vec<u8>,
    count: u32,
}

impl Collector {
    /// The record at `position` matches. The positions go up.
    pub(super) fn add(&mut self, position: u32) {
        let (byte, bit) = place_of(position);
        self.bits.resize(byte + 1, 0);
        self.bits[byte] |= bit;
        self.count += 1;
    }

    pub(super) fn count(&self) -> u32 {
        self.count
    }

    /// The matches among so many records.
    pub(super) fn finish(mut self, records: u32) -> Matches {
        if self.count == 0 {
            return Matches::None;
        }
        if self.count == records {
            return Matches::All(records);
        }
        let as_bits = in_memory(records.div_ceil(8));
        let as_list = size_of::<u32>() * in_memory(self.count);
        if as_list < as_bits {
            Matches::List(ones(&self.bits, 0).collect())
        } else {
            self.bits.resize(as_bits, 0);
            Matches::Bits(self.bits.into())
        }
    }
}

impl Matches {
    /// The bytes that it takes besides itself.
    pub(crate) fn bytes(&self) -> u64 {
        let bytes = match self {
            Self::None | Self::All(_) => 0,
            Self::List(positions) => size_of_val(&**positions),
            Self::Bits(bits) => bits.len(),
        };
        bytes as u64
    }

    /// The matches from a position on, in the order of the file.
    pub(super) fn from(&self, position: u32) -> Box<dyn Iterator<Item = u32> + '_> {
        match self {
            Self::None => Box::new(std::iter::empty()),
            Self::All(records) => Box::new(position..*records),
            Self::List(positions) => {
                let first = positions.partition_point(|&at| at < position);
                Box::new(positions[first..].iter().copied())
            }
            Self::Bits(bits) => Box::new(ones(bits, position)),
        }
    }

    /// The matches before a position, from the last one to the first one.
    pub(super) fn before(&self, position: u32) -> Box<dyn Iterator<Item = u32> + '_> {
        match self {
            Self::None => Box::new(std::iter::empty()),
            Self::All(records) => Box::new((0..position.min(*records)).rev()),
            Self::List(positions) => {
                let end = positions.partition_point(|&at| at < position);
                Box::new(positions[..end].iter().rev().copied())
            }
            Self::Bits(bits) => {
                let bytes = in_memory(position.div_ceil(8)).min(bits.len());
                let bits = (0..position.div_ceil(8)).zip(&bits[..bytes]).rev();
                let all = bits.flat_map(|(at, &byte)| {
                    (0..8)
                        .rev()
                        .filter(move |bit| byte & (1 << bit) != 0)
                        .map(move |bit| 8 * at + bit)
                });
                Box::new(all.skip_while(move |&at| at >= position))
            }
        }
    }

    /// How many there are from a position on.
    pub(super) fn count_from(&self, position: u32) -> usize {
        self.count_before(u32::MAX) - self.count_before(position)
    }

    /// How many there are before a position.
    pub(super) fn count_before(&self, position: u32) -> usize {
        match self {
            Self::None => 0,
            Self::All(records) => in_memory(position.min(*records)),
            Self::List(positions) => positions.partition_point(|&at| at < position),
            Self::Bits(bits) => {
                let (byte, bit) = place_of(position);
                let (whole, rest) = bits.split_at(byte.min(bits.len()));
                let ones = |byte: u8| byte.count_ones() as usize;
                let rest = rest.first().map_or(0, |last| ones(last & (bit - 1)));
                whole.iter().map(|&byte| ones(byte)).sum::<usize>() + rest
            }
        }
    }
}

/// The byte and the bit of a position.
fn place_of(position: u32) -> (usize, u8) {
    (in_memory(position / 8), 1 << (position % 8))
}

/// The positions of the bits that are set, from a position on.
fn ones(bits: &[u8], from: u32) -> impl Iterator<Item = u32> {
    let bytes = bits.iter().zip(0..).skip(in_memory(from / 8));
    let all = bytes.flat_map(|(&byte, at)| {
        (0..8)
            .filter(move |bit| byte & (1 << bit) != 0)
            .map(move |bit| 8 * at + bit)
    });
    all.skip_while(move |&at| at < from)
}

fn in_memory(count: u32) -> usize {
    usize::try_from(count).expect("a processor of 32 bits or more")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use proptest::prelude::*;

    use super::*;

    /// Some records, and which of them match.
    fn chosen() -> impl Strategy<Value = (u32, BTreeSet<u32>)> {
        let records = prop_oneof![0..70_u32, 0..=100_000_u32];
        (records, 0..=4_u32, any::<u64>()).prop_map(|(records, kind, seed)| {
            // A cheap random number for each record.
            let number = |at: u32| {
                let mixed = (seed ^ u64::from(at)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                (mixed >> 32) % 100
            };
            let share = [0, 1, 4, 50, 100][kind as usize];
            let matched = (0..records).filter(|&at| number(at) < share);
            (records, matched.collect())
        })
    }

    fn collected(records: u32, chosen: &BTreeSet<u32>) -> Matches {
        let mut collector = Collector::default();
        for &position in chosen {
            collector.add(position);
        }
        assert_eq!(collector.count() as usize, chosen.len());
        collector.finish(records)
    }

    proptest! {
        #[test]
        fn a_result_gives_back_its_positions((records, chosen) in chosen()) {
            let matches = collected(records, &chosen);
            let all: Vec<u32> = matches.from(0).collect();
            prop_assert!(all.iter().eq(&chosen), "{all:?}");
            prop_assert!(matches.before(u32::MAX).eq(chosen.iter().rev().copied()));
            prop_assert!(matches.bytes() <= u64::from(records) / 8 + 1);
            let whole = matches.bytes() + size_of::<Matches>() as u64;
            prop_assert!(whole <= u64::from(records) / 8 + 32);
            // The smaller one of the two forms.
            let smaller = (4 * chosen.len()).min(records.div_ceil(8) as usize) as u64;
            let is_simple = chosen.is_empty() || chosen.len() == records as usize;
            prop_assert_eq!(matches.bytes(), if is_simple { 0 } else { smaller });
        }

        #[test]
        fn parts_of_a_result((records, chosen) in chosen(), at in 0..100_010_u32) {
            let matches = collected(records, &chosen);
            for at in [at, at % (records + 1), at % 9, records.saturating_sub(at % 9)] {
                let from: Vec<_> = chosen.range(at..).copied().collect();
                prop_assert_eq!(matches.count_from(at), from.len());
                prop_assert_eq!(matches.from(at).take(20).collect::<Vec<_>>(), &from[..from.len().min(20)]);
                let before: Vec<_> = chosen.range(..at).rev().copied().collect();
                prop_assert_eq!(matches.count_before(at), before.len());
                prop_assert_eq!(matches.before(at).take(20).collect::<Vec<_>>(), &before[..before.len().min(20)]);
            }
        }
    }
}
