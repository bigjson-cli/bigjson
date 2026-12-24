//! Lists of numbers and bits, as they lie in the bytes of a column.

/// Reads bytes from the start. Every answer is `None` when there are too few.
pub(super) struct Reader<'a>(pub(super) &'a [u8]);

impl<'a> Reader<'a> {
    pub(super) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    /// `count` pieces of `width` bytes each.
    pub(super) fn pieces(&mut self, count: usize, width: usize) -> Option<&'a [u8]> {
        self.take(count.checked_mul(width)?)
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub(super) fn byte(&mut self) -> Option<u8> {
        self.array().map(|[byte]| byte)
    }

    pub(super) fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub(super) fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }

    /// What `made` holds, when nothing is left.
    pub(super) fn end<T>(&self, made: T) -> Option<T> {
        self.0.is_empty().then_some(made)
    }
}

/// How the numbers of a list are written.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sameness {
    /// Once, when all of them are equal. Such bytes do not say by their number how
    /// long the list is, so something else must.
    Once,
    /// Each by itself.
    Each,
}

/// Writes the width of the numbers and the numbers. Width 0: all have the value
/// that follows.
pub(super) fn write(
    numbers: impl Iterator<Item = u64> + Clone,
    sameness: Sameness,
    bytes: &mut Vec<u8>,
) {
    let mut others = numbers.clone();
    if sameness == Sameness::Once
        && let Some(first) = others.next()
        && others.all(|number| number == first)
    {
        bytes.push(0);
        bytes.extend(first.to_le_bytes());
        return;
    }
    let all = numbers.clone().fold(0, |all, number| all | number);
    let width: u8 = match all {
        0..=0xff => 1,
        0x100..=0xffff => 2,
        0x1_0000..=0xffff_ffff => 4,
        _ => 8,
    };
    bytes.push(width);
    for number in numbers {
        bytes.extend(&number.to_le_bytes()[..usize::from(width)]);
    }
}

/// The list of `count` numbers that [`write`] wrote, before memory is taken for
/// it.
pub(super) enum List<'a> {
    Equal(u64),
    Bytes(&'a [u8], usize),
}

impl<'a> List<'a> {
    pub(super) fn read(reader: &mut Reader<'a>, count: usize, sameness: Sameness) -> Option<Self> {
        match reader.byte()? {
            0 if sameness == Sameness::Once => reader.u64().map(Self::Equal),
            width @ (1 | 2 | 4 | 8) => {
                let width = usize::from(width);
                Some(Self::Bytes(reader.pieces(count, width)?, width))
            }
            _ => None,
        }
    }

    pub(super) fn numbers(&self, count: usize) -> Vec<u64> {
        fn wide<const N: usize>(bytes: &[u8]) -> Vec<u64> {
            let (pieces, _) = bytes.as_chunks::<N>();
            let number = |piece: &[u8; N]| {
                let mut number = [0; 8];
                number[..N].copy_from_slice(piece);
                u64::from_le_bytes(number)
            };
            pieces.iter().map(number).collect()
        }
        match self {
            Self::Equal(number) => vec![*number; count],
            Self::Bytes(bytes, 1) => wide::<1>(bytes),
            Self::Bytes(bytes, 2) => wide::<2>(bytes),
            Self::Bytes(bytes, 4) => wide::<4>(bytes),
            Self::Bytes(bytes, _) => wide::<8>(bytes),
        }
    }
}
