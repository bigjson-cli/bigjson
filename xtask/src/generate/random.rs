//! The random numbers of the recipe, as `design/mockup/js/data.js` makes them.
//!
//! The integer arithmetic is that of the JavaScript code: `mulberry32`, with
//! 32-bit wrapping where JavaScript has `Math.imul` and `| 0`. `ln`, `cos` and
//! `exp` come from the `libm` crate, so every system computes the same.

use std::f64::consts::PI;

const HEX: &[u8; 16] = b"0123456789abcdef";

/// One stream of random numbers: the state of `mulberry32`.
pub struct Rng(u32);

impl Rng {
    /// The stream of one record. It depends on nothing but its arguments.
    /// Seed 0 gives the streams of the recipe.
    pub fn new(seed: u64, index: u64, salt: u32) -> Self {
        // The recipe takes the low 32 bits of the index.
        let h = (index as u32 ^ salt).wrapping_mul(0x9e37_79b1);
        let h = (h ^ (h >> 16)).wrapping_mul(0x85eb_ca6b);
        Self(h ^ (h >> 13) ^ spread(seed))
    }

    /// One step: the next 32 random bits.
    pub fn word(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        t ^ (t >> 14)
    }

    /// `rnd()`: uniform in [0, 1).
    pub fn float(&mut self) -> f64 {
        f64::from(self.word()) / 4_294_967_296.0
    }

    /// `int(min, max)`: a whole number from `min` to `max`, both included.
    pub fn int(&mut self, min: i64, max: i64) -> i64 {
        min + (self.float() * (max - min + 1) as f64).floor() as i64
    }

    /// `pick(list)`: one entry, all with the same chance. The list has entries.
    pub fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[(self.float() * list.len() as f64).floor() as usize]
    }

    /// `chance(share)`: true with the probability `share`.
    pub fn chance(&mut self, share: f64) -> bool {
        self.float() < share
    }

    /// `weighted(table)`: one value of (value, weight) pairs; the weights add
    /// up to 1.
    pub fn weighted<T: Copy>(&mut self, table: &[(T, f64)]) -> T {
        let mut r = self.float();
        for &(value, weight) in table {
            r -= weight;
            if r < 0.0 {
                return value;
            }
        }
        table[0].0
    }

    /// `skewed(median, sigma, max)`: a log-normal whole number from 1 to `max`.
    pub fn skewed(&mut self, median: f64, sigma: f64, max: i64) -> i64 {
        // Two numbers are drawn, in this order.
        let radius = (-2.0 * libm::log(1.0 - self.float())).sqrt();
        let z = radius * libm::cos(2.0 * PI * self.float());
        let value = round(median * libm::exp(sigma * z)) as i64;
        value.clamp(1, max)
    }

    /// Fills `digits` as `hex(length)` does: eight digits from each step.
    fn fill_hex(&mut self, digits: &mut [u8]) {
        for group in digits.chunks_mut(8) {
            let word = self.word();
            for (i, digit) in group.iter_mut().enumerate() {
                *digit = HEX[(word >> (28 - 4 * i) & 15) as usize];
            }
        }
    }

    /// Appends `hex(length)`. `length` is at most 32.
    pub fn push_hex(&mut self, out: &mut String, length: usize) {
        let mut digits = [0; 32];
        self.fill_hex(&mut digits[..length]);
        out.extend(digits[..length].iter().map(|&digit| char::from(digit)));
    }

    /// Appends `uuid()`.
    pub fn push_uuid(&mut self, out: &mut String) {
        let mut digits = [0; 32];
        self.fill_hex(&mut digits);
        let variant = self.pick(b"89ab");
        for (i, &digit) in digits.iter().enumerate() {
            if matches!(i, 8 | 12 | 16 | 20) {
                out.push('-');
            }
            out.push(char::from(match i {
                12 => b'4',
                16 => variant,
                _ => digit,
            }));
        }
    }
}

/// Turns the seed of the command into 32 bits that are mixed into every stream.
/// It is the last step of `splitmix64`, which turns 0 into 0.
fn spread(seed: u64) -> u32 {
    let z = (seed ^ (seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 32) as u32
}

/// `Math.round` for numbers that are not negative: halves go up.
fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `money(value)`: rounded to two decimals.
pub fn money(value: f64) -> f64 {
    round(value * 100.0) / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every expected value was printed by the JavaScript code.

    fn words(mut rng: Rng) -> [u32; 4] {
        std::array::from_fn(|_| rng.word())
    }

    #[test]
    fn the_stream_is_mulberry32() {
        assert_eq!(
            words(Rng::new(0, 0, 0x1f83_d9ab)),
            [1_659_412_163, 3_807_710_061, 2_937_504_951, 1_205_945_034]
        );
        assert_eq!(
            words(Rng::new(0, 1, 0x1f83_d9ab)),
            [2_598_743_169, 427_993_072, 3_744_392_459, 1_661_547_580]
        );
        assert_eq!(
            words(Rng::new(0, 123_456, 0x3c6e_f372)),
            [2_689_842_286, 3_027_897_095, 3_957_966_852, 3_008_981_559]
        );
    }

    #[test]
    fn another_seed_gives_another_stream() {
        let salt = 0x1f83_d9ab;
        assert_ne!(words(Rng::new(1, 0, salt)), words(Rng::new(0, 0, salt)));
        assert_ne!(words(Rng::new(1, 0, salt)), words(Rng::new(2, 0, salt)));
        // Also a seed whose low 32 bits are all zero.
        assert_ne!(
            words(Rng::new(1 << 32, 0, salt)),
            words(Rng::new(0, 0, salt))
        );
    }

    #[test]
    fn whole_numbers_and_skewed_numbers() {
        let mut rng = Rng::new(0, 7, 0x510e_527f);
        let six: [i64; 6] = std::array::from_fn(|_| rng.int(1, 6));
        assert_eq!(six, [2, 4, 3, 5, 5, 5]);

        let mut rng = Rng::new(0, 7, 0x510e_527f);
        assert_eq!(rng.skewed(37.0, 1.75, 30_000), 8);
        assert_eq!(rng.skewed(900.0, 1.2, 30_000), 983);
        assert_eq!(rng.skewed(1900.0, 0.9, 900_000), 1656);
        assert_eq!(rng.skewed(24.0, 1.3, 9000), 47);
    }

    #[test]
    fn hex_digits_and_uuids() {
        let mut rng = Rng::new(0, 7, 0x510e_527f);
        let mut text = String::new();
        rng.push_hex(&mut text, 12);
        text.push(' ');
        rng.push_hex(&mut text, 16);
        assert_eq!(text, "5463486f8cad 7a4fa4a5c2a3049d");

        let mut rng = Rng::new(0, 7, 0x510e_527f);
        let mut text = String::new();
        rng.push_uuid(&mut text);
        assert_eq!(text, "5463486f-8cad-438c-aa4f-a4a5c2a3049d");
    }

    #[test]
    fn choices_follow_their_weights() {
        let mut rng = Rng::new(0, 0, 1);
        for _ in 0..100 {
            assert_eq!(rng.weighted(&[("never", 0.0), ("always", 1.0)]), "always");
            assert!(rng.chance(1.0));
            assert!(!rng.chance(0.0));
            assert!([1, 2, 3].contains(&rng.pick(&[1, 2, 3])));
        }
    }

    #[test]
    fn money_has_two_decimals() {
        assert_eq!(money(29.9 * 3.0), 89.7);
        assert_eq!(money(64.95 + 12.8), 77.75);
        assert_eq!(money(0.125), 0.13);
    }
}
