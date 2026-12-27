//! Where in the file the matches lie.

use crate::limits::DENSITY_PARTS;
use crate::span::Span;

/// A pass with more spots than this makes its cells larger.
pub(super) const SPOTS_MAX: usize = 16 * DENSITY_PARTS;

/// The matches in one cell of a grid over the bytes of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spot {
    /// The number of the cell.
    cell: u64,
    count: u32,
}

/// The matches of a chunk on a grid whose cells are the parts of the file of
/// `cell` bytes. Only cells with a match are kept.
///
/// All chunks of a pass together stay at [`SPOTS_MAX`] spots, because cells grow
/// when there are more. More than that many cells hold a match only in a file of
/// more than that many cells, so a cell is at most an eighth of one of the parts
/// that are drawn, wherever the container turns out to end.
///
/// A cell is known by its number and not by its first match, because matches come and go
/// with pending changes: so the same matches make the same spots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Density {
    /// A power of two.
    cell: u64,
    spots: Vec<Spot>,
}

impl Default for Density {
    fn default() -> Self {
        Self::new(1)
    }
}

impl Density {
    pub(super) fn new(cell: u64) -> Self {
        Self {
            cell,
            spots: Vec::new(),
        }
    }

    /// A match starts at `offset`. It is quick when the offsets go up.
    #[inline]
    pub(super) fn add(&mut self, offset: u64) {
        self.push(Spot {
            cell: offset / self.cell,
            count: 1,
        });
        if self.spots.len() > SPOTS_MAX {
            self.coarsen(2 * self.cell);
        }
    }

    #[inline]
    fn push(&mut self, spot: Spot) {
        match self.spots.last_mut() {
            Some(last) if last.cell == spot.cell => last.count += spot.count,
            Some(last) if last.cell > spot.cell => self.put_between(spot),
            _ => self.spots.push(spot),
        }
    }

    fn put_between(&mut self, spot: Spot) {
        match self.spots.binary_search_by_key(&spot.cell, |one| one.cell) {
            Ok(at) => self.spots[at].count += spot.count,
            Err(at) => self.spots.insert(at, spot),
        }
    }

    /// The match that starts at `offset` is none any more. [`shrink`](Self::shrink) takes
    /// out the cells that are empty then.
    pub(super) fn remove(&mut self, offset: u64) {
        let cell = offset / self.cell;
        if let Ok(at) = self.spots.binary_search_by_key(&cell, |one| one.cell) {
            self.spots[at].count -= 1;
        }
    }

    /// Goes over to larger cells.
    pub(super) fn coarsen(&mut self, cell: u64) {
        if cell > self.cell {
            let factor = cell / self.cell;
            self.cell = cell;
            for spot in std::mem::take(&mut self.spots) {
                self.push(Spot {
                    cell: spot.cell / factor,
                    count: spot.count,
                });
            }
            self.spots.shrink_to_fit();
        }
    }

    pub(super) fn spots(&self) -> &[Spot] {
        &self.spots
    }

    /// Where each spot begins, and how many matches it has.
    pub(super) fn places(&self) -> impl Iterator<Item = (u64, u32)> {
        let place = |spot: &Spot| (spot.cell * self.cell, spot.count);
        self.spots.iter().map(place)
    }

    /// The bytes that it takes besides itself.
    pub(super) fn bytes(&self) -> u64 {
        (self.spots.capacity() * size_of::<Spot>()) as u64
    }

    /// Gives back what it does not need.
    pub(super) fn shrink(&mut self) {
        self.spots.retain(|spot| spot.count > 0);
        self.spots.shrink_to_fit();
    }
}

/// Counts the matches in [`DENSITY_PARTS`] equal parts of `extent`.
pub(super) fn draw(places: impl Iterator<Item = (u64, u32)>, extent: Span) -> Vec<u64> {
    let mut parts = vec![0; DENSITY_PARTS];
    let length = u128::from(extent.len().max(1));
    for (offset, count) in places {
        let distance = u128::from(offset.saturating_sub(extent.start));
        // In 128 bits, because the product does not fit in 64.
        let part = distance * DENSITY_PARTS as u128 / length;
        let part = usize::try_from(part).unwrap_or(usize::MAX);
        parts[part.min(DENSITY_PARTS - 1)] += u64::from(count);
    }
    parts
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn part_of(offset: u64, length: u64) -> usize {
        usize::try_from(offset * DENSITY_PARTS as u64 / length).expect("it is small")
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// A match is drawn in its own part or in the one before it, and only
        /// when it is one of many.
        #[test]
        fn a_coarse_grid_stays_near(
            gaps in prop::collection::vec(1..400_u64, 1..40_000),
            chunk in prop_oneof![1..200_000_u64, Just(u64::MAX / 4)],
        ) {
            // As a pass does it, with a chunk after the other.
            let mut chunks: Vec<Density> = Vec::new();
            let (mut cell, mut at) = (1, 0);
            let mut exact = vec![0_u64; DENSITY_PARTS];
            let length = gaps.iter().sum::<u64>() + 1;
            let mut border = 0;
            for gap in &gaps {
                at += gap;
                exact[part_of(at, length)] += 1;
                if at >= border {
                    chunks.push(Density::new(cell));
                    border = at + chunk;
                }
                chunks.last_mut().expect("there is one").add(at);
                while chunks.iter().map(|one| one.spots().len()).sum::<usize>() > SPOTS_MAX
                    && cell < chunk
                {
                    cell *= 2;
                    chunks.iter_mut().for_each(|one| one.coarsen(cell));
                }
            }
            let spots = chunks.iter().flat_map(Density::places);
            let drawn = draw(spots, Span::new(0, length));
            prop_assert_eq!(drawn.iter().sum::<u64>(), gaps.len() as u64);
            // Up to each part, at most those of its first eighth are drawn early.
            let (mut sum, mut sum_drawn) = (0, 0);
            let next = |part: usize| exact.get(part + 1).copied().unwrap_or(0);
            for part in 0..DENSITY_PARTS {
                sum += exact[part];
                sum_drawn += drawn[part];
                prop_assert!(sum_drawn >= sum, "a match is drawn late");
                prop_assert!(sum_drawn <= sum + next(part), "a match is drawn too early");
            }
        }
    }

    #[test]
    fn few_matches_are_drawn_where_they_are() {
        let mut density = Density::new(1);
        for offset in [0, 499, 500, 999] {
            density.add(offset);
        }
        let drawn = draw(density.places(), Span::new(0, 1_000));
        let ones: Vec<_> = (0..DENSITY_PARTS)
            .filter(|&part| drawn[part] == 1)
            .collect();
        assert_eq!(ones, [0, 510, 512, 1_022]);
        // Outside the container counts as its end.
        let drawn = draw(density.places(), Span::new(500, 501));
        assert_eq!((drawn[0], drawn[DENSITY_PARTS - 1]), (3, 1));
    }

    /// The same matches make the same spots, whatever came and went before.
    #[test]
    fn matches_come_and_go() {
        for cell in [1, 16] {
            let of = |offsets: &[u64]| {
                let mut density = Density::new(cell);
                offsets.iter().for_each(|&offset| density.add(offset));
                density
            };
            let mut density = of(&[3, 20, 40, 47, 90]);
            density.remove(40);
            density.remove(3);
            density.add(5);
            density.add(70);
            density.shrink();
            assert_eq!(density, of(&[5, 20, 47, 70, 90]));
            let mut coarse = density.clone();
            coarse.coarsen(64);
            let counts: Vec<_> = coarse.places().collect();
            assert_eq!(counts, [(0, 3), (64, 2)]);
        }
    }
}
