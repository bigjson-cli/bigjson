# bigjson phase 0, part 3: Test-file generator — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `cargo xtask gen` writes synthetic JSONL and JSON test files of any size, with the records of the preview's recipe and known numbers of broken lines and other oddities (design spec, section 18 "Large files" and section 19, package 0d).

**Architecture:** The command lives in the `xtask` crate: `src/generate.rs` holds the options and the report, and the files under `src/generate/` hold the random numbers, the JSON and date text, the four data sets and the file layout. The recipe in `design/mockup/js/data.js` is ported value by value; test files that the JavaScript code itself writes prove that both give the same bytes. A record depends only on the seed and its index, and it is written into one reused text buffer.

**Tech Stack:** Rust 1.96.0 (edition 2024); clap 4.6 (derive), libm 0.2; for tests serde_json 1.0 and tempfile 3; Node 22.12 or later, to make the fixture files.

## Global Constraints

- Product and command: `bigjson`. Crates: `bigjson-core` (a library with no network and no async code) and `bigjson` (the program). `design/mockup/` holds the approved preview and is never changed.
- The design spec is the authority: `docs/superpowers/specs/2026-12-23-bigjson-design.md`. Where this plan and the spec disagree, stop and report it. Do not pick one silently.
- Rust: edition 2024, toolchain 1.96.0 as pinned in `rust-toolchain.toml`. `unsafe` code is forbidden by the workspace lints.
- Dependencies: only the crates declared in `[workspace.dependencies]` of the root `Cargo.toml`, at the versions written there. A task that needs another crate says so in its report before it adds one.
- `web/` needs Node 22.12 or later; CI uses Node 24. npm is the package manager. `Cargo.lock` and `web/package-lock.json` are committed.
- Every number that the spec fixes (a size, a count, a time) is a constant in `crates/bigjson-core/src/limits.rs`. No other Rust file repeats such a number.
- Before every commit that touches Rust, these pass: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
- Before every commit that touches `web/`, these pass, run in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.
- The files under `web/src/protocol/` are generated from the Rust protocol types and are never edited by hand.
- Text files have LF line ends (`.gitattributes`). A test file whose exact bytes matter is written by its test, or lies in a folder named `fixtures`.
- No personal data in code, tests or documents: no person's name, no e-mail address outside `example.com`-style domains, no home folder path.
- Commits: one for each step that says "Commit". The message is in the imperative with a prefix (`feat:`, `test:`, `chore:`, `docs:`) and carries no attribution trailer of any tool.
- English only, in code, comments, messages and documents.

---

All commands are run from the repository root. Part 1 of the plan is done: the workspace builds, and `xtask/src/generate.rs` is a stub that `xtask/src/main.rs` already calls.

**The recipe.** `design/mockup/js/data.js` is the source of every value here. It is never changed. The Rust code keeps one rule that is easy to break: the random numbers are drawn **in the same order** as in the JavaScript code. Do not move a line that draws a number, even if the value is written further down.

### Task 1: The random numbers

**Files:**
- Create: `xtask/src/generate/random.rs`
- Modify: `xtask/src/generate.rs` (the whole file is replaced)
- Test: `xtask/src/generate/random.rs` (unit tests at its end)

**Interfaces:**
- Consumes: the `libm` crate, already in `xtask/Cargo.toml`.
- Produces, in the module `generate::random`:
  - `pub struct Rng` with `pub fn new(seed: u64, index: u64, salt: u32) -> Self`
  - `pub fn word(&mut self) -> u32`, `float(&mut self) -> f64`, `int(&mut self, min: i64, max: i64) -> i64`
  - `pub fn pick<T: Copy>(&mut self, list: &[T]) -> T`, `chance(&mut self, share: f64) -> bool`, `weighted<T: Copy>(&mut self, table: &[(T, f64)]) -> T`
  - `pub fn skewed(&mut self, median: f64, sigma: f64, max: i64) -> i64`
  - `pub fn push_hex(&mut self, out: &mut String, length: usize)` (`length` at most 32), `push_uuid(&mut self, out: &mut String)`
  - `pub fn money(value: f64) -> f64`

- [ ] **Step 1: Write the failing tests**

The expected numbers were printed by the JavaScript code.

**File: `xtask/src/generate/random.rs`**

```rust
//! The random numbers of the recipe, as `design/mockup/js/data.js` makes them.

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
```

**File: `xtask/src/generate.rs`**

```rust
//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.

use std::process::ExitCode;

#[allow(dead_code)] // The command uses it from Task 3 on.
mod random;

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("cargo xtask gen is not written yet (phase 0, package 0d)");
    ExitCode::from(2)
}
```

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p xtask`

Expected: the build fails.

```text
error[E0433]: cannot find type `Rng` in this scope
error[E0425]: cannot find function `money` in this scope
error: could not compile `xtask` (bin "xtask" test) due to 18 previous errors; 1 warning emitted
```

- [ ] **Step 3: Write the code**

`mulberry32` works on 32-bit integers. `u32` with `wrapping_add` and `wrapping_mul` gives the same bits as `Math.imul` and `| 0` in JavaScript. `seed` 0 gives the streams of the recipe: `spread(0)` is 0.

**File: `xtask/src/generate/random.rs`**

```rust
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
```

- [ ] **Step 4: Run the tests and the checks**

Run: `cargo test -p xtask`

Expected: `test result: ok. 6 passed; 0 failed`

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

Expected: no difference, no warning, no failed test.

- [ ] **Step 5: Commit**

```bash
git add xtask/src/generate.rs xtask/src/generate/random.rs
git commit -m "feat: add the random numbers of the test-file recipe"
```

### Task 2: JSON text and time stamps

**Files:**
- Create: `xtask/src/generate/json.rs`, `xtask/src/generate/time.rs`
- Modify: `xtask/src/generate.rs` (the whole file is replaced)
- Test: the two new files (unit tests at their ends)

**Interfaces:**
- Consumes: nothing from Task 1. `serde_json` is a development dependency of `xtask`.
- Produces:
  - in `generate::json`: `pub fn push_str(out: &mut String, value: &str)` (with quotes), `push_escaped(out: &mut String, value: &str)` (without), `push_int(out: &mut String, value: i64)`, `push_number(out: &mut String, value: f64)`
  - in `generate::time`: `pub fn push_iso(out: &mut String, ms: i64)`, where `ms` counts from 1970-01-01T00:00:00Z

- [ ] **Step 1: Write the failing tests**

**File: `xtask/src/generate/json.rs`**

```rust
//! JSON text, written as `JSON.stringify` writes it.

#[cfg(test)]
mod tests {
    use super::*;

    fn text(write: impl FnOnce(&mut String)) -> String {
        let mut out = String::new();
        write(&mut out);
        out
    }

    #[test]
    fn strings_are_escaped_and_other_characters_are_kept() {
        let value = "a\"b\\c\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}é/ Hà Nội";
        let got = text(|out| push_str(out, value));
        assert_eq!(
            got,
            "\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f\u{7f}é/ Hà Nội\""
        );
        assert_eq!(serde_json::from_str::<String>(&got).unwrap(), value);
        assert_eq!(text(|out| push_str(out, "")), "\"\"");
    }

    #[test]
    fn numbers_look_as_in_javascript() {
        let number = |value| text(|out| push_number(out, value));
        assert_eq!(number(89.0), "89");
        assert_eq!(number(29.9), "29.9");
        assert_eq!(number(29.9 * 3.0), "89.69999999999999");
        assert_eq!(number(0.0), "0");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(f64::NAN), "null");
        assert_eq!(text(|out| push_int(out, -42)), "-42");
    }
}
```

**File: `xtask/src/generate/time.rs`**

```rust
//! Time stamps, written as `toISOString()` writes them.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dates_are_those_of_javascript() {
        // Each expected text was printed by `new Date(ms).toISOString()`.
        let cases = [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (951_827_696_789, "2000-02-29T12:34:56.789Z"),
            (1_796_083_200_000, "2026-12-01T00:00:00.000Z"),
            (1_835_481_599_999, "2028-02-29T23:59:59.999Z"),
            (4_107_542_399_999, "2100-02-28T23:59:59.999Z"),
            (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
        ];
        for (ms, expected) in cases {
            let mut out = String::new();
            push_iso(&mut out, ms);
            assert_eq!(out, expected, "{ms}");
        }
    }
}
```

**File: `xtask/src/generate.rs`**

```rust
//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.

use std::process::ExitCode;

// The command uses these from Task 3 on.
#[allow(dead_code)]
mod json;
#[allow(dead_code)]
mod random;
#[allow(dead_code)]
mod time;

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {}

/// Runs the command and returns its exit code.
pub fn run(_args: Args) -> ExitCode {
    eprintln!("cargo xtask gen is not written yet (phase 0, package 0d)");
    ExitCode::from(2)
}
```

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p xtask`

Expected: the build fails.

```text
error[E0425]: cannot find function `push_str` in this scope
error[E0425]: cannot find function `push_iso` in this scope
error: could not compile `xtask` (bin "xtask" test) due to 5 previous errors; 2 warnings emitted
```

- [ ] **Step 3: Write the code**

The strings are escaped as `JSON.stringify` escapes them: characters outside ASCII stay as they are.

**File: `xtask/src/generate/json.rs`**

```rust
//! JSON text, written as `JSON.stringify` writes it.

use std::fmt::Write;

/// Appends `value` as a JSON string, with its quotes.
pub fn push_str(out: &mut String, value: &str) {
    out.push('"');
    push_escaped(out, value);
    out.push('"');
}

/// Appends the inside of a JSON string. Only `"`, `\` and the control
/// characters below U+0020 are escaped; all other characters stay as they are.
pub fn push_escaped(out: &mut String, value: &str) {
    let mut plain = 0;
    for (at, byte) in value.bytes().enumerate() {
        if byte >= 0x20 && byte != b'"' && byte != b'\\' {
            continue;
        }
        out.push_str(&value[plain..at]);
        plain = at + 1;
        match byte {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            _ => {
                // Writing to a String cannot fail.
                let _ = write!(out, "\\u{byte:04x}");
            }
        }
    }
    out.push_str(&value[plain..]);
}

/// Appends a whole number.
pub fn push_int(out: &mut String, value: i64) {
    let _ = write!(out, "{value}");
}

/// Appends a number that may have decimals. Rust and JavaScript both print the
/// shortest digits that give the same number back. They differ only for -0 and
/// for values outside 1e-6 to 1e21, which the recipe does not make.
pub fn push_number(out: &mut String, value: f64) {
    if !value.is_finite() {
        out.push_str("null");
    } else if value == 0.0 {
        out.push('0');
    } else {
        debug_assert!((1e-6..1e21).contains(&value.abs()));
        let _ = write!(out, "{value}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(write: impl FnOnce(&mut String)) -> String {
        let mut out = String::new();
        write(&mut out);
        out
    }

    #[test]
    fn strings_are_escaped_and_other_characters_are_kept() {
        let value = "a\"b\\c\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}é/ Hà Nội";
        let got = text(|out| push_str(out, value));
        assert_eq!(
            got,
            "\"a\\\"b\\\\c\\n\\r\\t\\b\\f\\u0001\\u001f\u{7f}é/ Hà Nội\""
        );
        assert_eq!(serde_json::from_str::<String>(&got).unwrap(), value);
        assert_eq!(text(|out| push_str(out, "")), "\"\"");
    }

    #[test]
    fn numbers_look_as_in_javascript() {
        let number = |value| text(|out| push_number(out, value));
        assert_eq!(number(89.0), "89");
        assert_eq!(number(29.9), "29.9");
        assert_eq!(number(29.9 * 3.0), "89.69999999999999");
        assert_eq!(number(0.0), "0");
        assert_eq!(number(-0.0), "0");
        assert_eq!(number(f64::NAN), "null");
        assert_eq!(text(|out| push_int(out, -42)), "-42");
    }
}
```

**File: `xtask/src/generate/time.rs`**

```rust
//! Time stamps, written as `toISOString()` writes them. There is no date crate.

use std::fmt::Write;

/// Milliseconds in one day.
const DAY: i64 = 86_400_000;

/// Appends the UTC time `ms` milliseconds after the start of 1970, in the form
/// `2026-12-01T00:00:00.000Z`. A year after 9999 has a sign and six digits.
pub fn push_iso(out: &mut String, ms: i64) {
    let (year, month, day) = date(ms.div_euclid(DAY));
    let time = ms.rem_euclid(DAY);
    let (hour, minute) = (time / 3_600_000, time / 60_000 % 60);
    let (second, milli) = (time / 1000 % 60, time % 1000);
    // Writing to a String cannot fail.
    let _ = if (0..=9999).contains(&year) {
        write!(out, "{year:04}")
    } else {
        write!(out, "{year:+07}")
    };
    let _ = write!(
        out,
        "-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z"
    );
}

/// The date (year, month, day) that is `days` days after 1970-01-01, in the
/// Gregorian calendar. The method is Howard Hinnant's `civil_from_days`: it
/// counts in eras of 400 years that begin on 1 March.
fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468; // from 0000-03-01
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    // 0 is March.
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dates_are_those_of_javascript() {
        // Each expected text was printed by `new Date(ms).toISOString()`.
        let cases = [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (951_827_696_789, "2000-02-29T12:34:56.789Z"),
            (1_796_083_200_000, "2026-12-01T00:00:00.000Z"),
            (1_835_481_599_999, "2028-02-29T23:59:59.999Z"),
            (4_107_542_399_999, "2100-02-28T23:59:59.999Z"),
            (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
        ];
        for (ms, expected) in cases {
            let mut out = String::new();
            push_iso(&mut out, ms);
            assert_eq!(out, expected, "{ms}");
        }
    }
}
```

- [ ] **Step 4: Run the tests and the checks**

Run: `cargo test -p xtask`

Expected: `test result: ok. 9 passed; 0 failed`

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

Expected: no difference, no warning, no failed test.

- [ ] **Step 5: Commit**

```bash
git add xtask/src/generate.rs xtask/src/generate/json.rs xtask/src/generate/time.rs
git commit -m "feat: write JSON text and time stamps as JavaScript does"
```

### Task 3: The four data sets

After this task `cargo xtask gen --dataset <name> --records <N>` writes a file and prints what is in it. `--size` comes in Task 4.

**Files:**
- Create: `xtask/tests/make-fixtures.mjs`, `xtask/tests/support/mod.rs`
- Create: `xtask/src/generate/vocabulary.rs`, `xtask/src/generate/report.rs`, `xtask/src/generate/events.rs`, `xtask/src/generate/orders.rs`, `xtask/src/generate/users.rs`, `xtask/src/generate/clickstream.rs`, `xtask/src/generate/output.rs`
- Create by command: `xtask/tests/fixtures/` (8 files, committed)
- Modify: `xtask/src/generate.rs` (the whole file is replaced)
- Test: `xtask/tests/recipe.rs`, `xtask/tests/command.rs`

**Interfaces:**
- Consumes: Task 1 (`Rng`, `money`), Task 2 (`push_str`, `push_escaped`, `push_int`, `push_number`, `push_iso`).
- Produces:
  - in `generate::report`: `pub struct Marks { broken, missing_user_id, bad_email, latency_as_text, long_notes }` (all `bool`), `pub struct Tally` (`bytes`, `records` and the five counts, all `u64`) with `pub fn add(&mut self, marks: Marks)`
  - in each of `generate::{events, orders, users, clickstream}`: `pub fn record(seed: u64, index: u64, out: &mut String) -> Marks`, which appends one record without a line end
  - in `generate::output`: `pub fn write(dataset: Dataset, seed: u64, count: u64, out: &mut impl Write) -> io::Result<Tally>` (Task 4 changes `count` into a `Limit`)
  - in `generate`: `enum Dataset { Events, Orders, Users, Clickstream }`; `Args` and `run` keep their names and signature
  - in the tests: `support::{xtask_gen, generate, order_lines}`
  - **the command's output**, one line each: `path: <path>`, `bytes: <n>`, `records: <n>`, `broken: <n>`, then the oddities of the data set. Later packages use these names.

**The oddities.** An oddity is a branch of the recipe that breaks the usual shape of a record with a chance below 2%. A broken line is counted only as `broken`: nothing inside it can be read.

| Name | Data set | Chance | What the record has |
|---|---|---|---|
| `broken` (always printed) | `events` | 0.05% | a line cut inside the `path` string |
| `missing-user-id` | `events` | 1.2% | `user` without `id` |
| `bad-email` | `events` | 0.4% | `user.email` is `n/a`, `bob@` or empty |
| `latency-as-text` | `events` | 0.3% | `latency_ms` is a string |
| `long-notes` | `orders` | 0.4% | `notes` holds 20 to 240 sentences |

`users` and `clickstream` have none.

**The layout of the `orders` document.** It is one JSON object with `generated_at`, `meta` and `orders`, in that order. The first three lines hold `generated_at`, `meta` and `"orders":[`. Then each order has its own line, which starts with `{"id":`, with a comma after all but the last. The last line is `]}`. Each line ends with `\n`.

- [ ] **Step 1: Write the script that makes the fixture files**

The script runs the recipe itself. Besides the first 200 records it keeps rarer ones, because 200 records hardly ever show a broken line or a long note.

**File: `xtask/tests/make-fixtures.mjs`**

```js
#!/usr/bin/env node
// Writes the files under xtask/tests/fixtures/ with the recipe itself, the
// preview's design/mockup/js/data.js. The Rust generator must write exactly the
// same lines. Run from the repository root:
//
//   node xtask/tests/make-fixtures.mjs
//
// <dataset>.jsonl     the records 0 to 199, one on each line
// <dataset>.rare.tsv  rarer records, as "<index><tab><record>": the first three
//                     of each kind below, and a few fixed places
import { mkdirSync, writeFileSync } from 'node:fs';
import { containerAt, datasetById } from '../../design/mockup/js/data.js';
import { FORMATS } from '../../design/mockup/js/formats.js';

const FIRST = 200;
const EACH = 3;
const SEARCHED = 100_000;

const RARE = {
  events: {
    fixed: [99_999],
    kinds: [
      (record) => !record.valid,
      (record) => record.valid && !('id' in record.value.user),
      (record) => record.valid && !FORMATS.email(record.value.user.email),
      (record) => record.valid && typeof record.value.latency_ms === 'string',
      (record) => record.valid && record.value.level === 'debug',
    ],
  },
  orders: {
    fixed: [99_999],
    kinds: [(record) => (record.value.notes?.length ?? 0) > 200],
  },
  // From about record 49,000 on, the recipe's last_seen is before created_at.
  users: { fixed: [48_209, 60_000, 99_999], kinds: [] },
  clickstream: { fixed: [99_999], kinds: [(record) => record.value.event === 'purchase'] },
};

const folder = new URL('fixtures/', import.meta.url);
mkdirSync(folder, { recursive: true });

for (const [id, rare] of Object.entries(RARE)) {
  const records = containerAt(datasetById(id), id === 'orders' ? 'orders' : '');
  const first = Array.from({ length: FIRST }, (_, i) => `${records.get(i).text}\n`);
  writeFileSync(new URL(`${id}.jsonl`, folder), first.join(''));

  const indexes = new Set(rare.fixed);
  for (const kind of rare.kinds) {
    let found = 0;
    for (let i = 0; i < SEARCHED && found < EACH; i++) {
      if (!kind(records.get(i))) continue;
      indexes.add(i);
      found += 1;
    }
    if (found < EACH) throw new Error(`${id}: fewer than ${EACH} records of a rare kind`);
  }
  const lines = [...indexes].sort((a, b) => a - b).map((i) => `${i}\t${records.get(i).text}\n`);
  writeFileSync(new URL(`${id}.rare.tsv`, folder), lines.join(''));
  console.log(`${id}: ${FIRST} first records, ${lines.length} rare records`);
}
```

- [ ] **Step 2: Make the fixture files**

Run: `node xtask/tests/make-fixtures.mjs`

Expected:

```text
events: 200 first records, 16 rare records
orders: 200 first records, 4 rare records
users: 200 first records, 3 rare records
clickstream: 200 first records, 4 rare records
```

The 8 files in `xtask/tests/fixtures/` are committed. `.gitattributes` keeps their bytes as they are. Run the script again only when the recipe changes.

- [ ] **Step 3: Write the failing tests**

**File: `xtask/tests/support/mod.rs`**

```rust
//! Runs `xtask gen` for the tests in this folder.

use std::path::Path;
use std::process::{Command, Output};

/// Runs `xtask gen` with `args`, with `folder` as the current folder.
pub fn xtask_gen(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("gen")
        .args(args)
        .current_dir(folder)
        .output()
        .expect("xtask starts")
}

/// Writes a file with `args` into a new folder. Returns the lines that the
/// command printed and the text of the file.
pub fn generate(args: &[&str]) -> (Vec<String>, String) {
    let folder = tempfile::tempdir().unwrap();
    let mut args = args.to_vec();
    args.extend(["--out", "file"]);
    let output = xtask_gen(folder.path(), &args);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8(output.stdout).unwrap();
    let file = std::fs::read_to_string(folder.path().join("file")).unwrap();
    (printed.lines().map(str::to_owned).collect(), file)
}

/// The order lines of a generated `orders` document, without the commas.
pub fn order_lines(document: &str) -> Vec<&str> {
    document
        .lines()
        .skip_while(|line| *line != "\"orders\":[")
        .skip(1)
        .take_while(|line| *line != "]}")
        .map(|line| line.strip_suffix(',').unwrap_or(line))
        .collect()
}
```

**File: `xtask/tests/recipe.rs`**

```rust
//! The records are those of the recipe, `design/mockup/js/data.js`. The files
//! under `fixtures/` were written by `make-fixtures.mjs`.

mod support;

use support::{generate, order_lines};

/// The first 200 records of the recipe, and some rarer ones further on.
fn check(dataset: &str, first: &str, rare: &str) {
    let rare: Vec<(usize, &str)> = rare
        .lines()
        .map(|line| {
            let (index, record) = line.split_once('\t').unwrap();
            (index.parse().unwrap(), record)
        })
        .collect();
    let records = rare.iter().map(|(index, _)| index + 1).max().unwrap();
    let (_, file) = generate(&["--dataset", dataset, "--records", &records.to_string()]);
    assert!(file.ends_with('\n') && !file.contains('\r'));
    let got: Vec<&str> = if dataset == "orders" {
        order_lines(&file)
    } else {
        file.lines().collect()
    };
    assert_eq!(got.len(), records);

    assert_eq!(first.lines().count(), 200);
    for (index, expected) in first.lines().enumerate() {
        assert_eq!(got[index], expected, "{dataset}, record {index}");
    }
    for (index, expected) in rare {
        assert_eq!(got[index], expected, "{dataset}, record {index}");
    }
}

#[test]
fn events_are_those_of_the_recipe() {
    check(
        "events",
        include_str!("fixtures/events.jsonl"),
        include_str!("fixtures/events.rare.tsv"),
    );
}

#[test]
fn orders_are_those_of_the_recipe() {
    check(
        "orders",
        include_str!("fixtures/orders.jsonl"),
        include_str!("fixtures/orders.rare.tsv"),
    );
}

#[test]
fn users_are_those_of_the_recipe() {
    check(
        "users",
        include_str!("fixtures/users.jsonl"),
        include_str!("fixtures/users.rare.tsv"),
    );
}

#[test]
fn clicks_are_those_of_the_recipe() {
    check(
        "clickstream",
        include_str!("fixtures/clickstream.jsonl"),
        include_str!("fixtures/clickstream.rare.tsv"),
    );
}
```

**File: `xtask/tests/command.rs`**

```rust
//! What `xtask gen` prints and writes.

mod support;

use serde_json::Value;
use support::{generate, order_lines, xtask_gen};

/// The number printed after `name: `.
fn number(printed: &[String], name: &str) -> u64 {
    let prefix = format!("{name}: ");
    let line = printed.iter().find_map(|line| line.strip_prefix(&prefix));
    line.unwrap_or_else(|| panic!("no line for {name} in {printed:?}"))
        .parse()
        .unwrap()
}

/// The names before the colons, in the order printed.
fn names(printed: &[String]) -> Vec<&str> {
    printed
        .iter()
        .map(|line| line.split_once(':').unwrap().0)
        .collect()
}

fn count(records: &[Value], test: impl Fn(&Value) -> bool) -> u64 {
    records.iter().filter(|record| test(record)).count() as u64
}

/// The records of a JSONL text that are valid JSON, and the number of others.
fn parse(file: &str) -> (Vec<Value>, u64) {
    let mut valid = Vec::new();
    let mut broken = 0;
    for line in file.lines() {
        match serde_json::from_str(line) {
            Ok(value) => valid.push(value),
            Err(_) => broken += 1,
        }
    }
    (valid, broken)
}

#[test]
fn the_numbers_of_events_are_those_of_the_file() {
    let (printed, file) = generate(&["--records", "50000"]);
    assert_eq!(
        names(&printed),
        [
            "path",
            "bytes",
            "records",
            "broken",
            "missing-user-id",
            "bad-email",
            "latency-as-text"
        ]
    );
    assert_eq!(printed[0], "path: file");
    assert_eq!(number(&printed, "bytes"), file.len() as u64);
    assert_eq!(number(&printed, "records"), file.lines().count() as u64);

    let (records, broken) = parse(&file);
    assert_eq!(number(&printed, "broken"), broken);
    let missing_id = count(&records, |r| r["user"].get("id").is_none());
    assert_eq!(number(&printed, "missing-user-id"), missing_id);
    // A good address has an "@" and, after it, a dot.
    let bad_email = count(&records, |r| {
        let email = r["user"]["email"].as_str().unwrap();
        !email
            .split_once('@')
            .is_some_and(|(_, host)| host.contains('.'))
    });
    assert_eq!(number(&printed, "bad-email"), bad_email);
    let latency_text = count(&records, |r| r["latency_ms"].is_string());
    assert_eq!(number(&printed, "latency-as-text"), latency_text);
    assert!(broken > 0 && missing_id > 0 && bad_email > 0 && latency_text > 0);
}

#[test]
fn the_numbers_of_orders_are_those_of_the_file() {
    let (printed, file) = generate(&["--dataset", "orders", "--records", "3000"]);
    assert_eq!(
        names(&printed),
        ["path", "bytes", "records", "broken", "long-notes"]
    );
    assert_eq!(number(&printed, "bytes"), file.len() as u64);
    assert_eq!(number(&printed, "records"), 3000);
    assert_eq!(number(&printed, "broken"), 0);

    let document: Value = serde_json::from_str(&file).unwrap();
    let orders = document["orders"].as_array().unwrap();
    // The longest single note has fewer than 100 characters.
    let long = count(orders, |order| {
        order["notes"]
            .as_str()
            .is_some_and(|notes| notes.len() > 200)
    });
    assert_eq!(number(&printed, "long-notes"), long);
    assert!(long > 0);
}

#[test]
fn users_and_clicks_have_no_oddities() {
    for dataset in ["users", "clickstream"] {
        let (printed, file) = generate(&["--dataset", dataset, "--records", "500"]);
        assert_eq!(names(&printed), ["path", "bytes", "records", "broken"]);
        assert_eq!(number(&printed, "records"), 500);
        assert_eq!(number(&printed, "broken"), 0);
        assert_eq!(parse(&file).1, 0);
    }
}

#[test]
fn the_document_is_shaped_like_orders_json() {
    let (_, file) = generate(&["--dataset", "orders", "--records", "3"]);
    let lines: Vec<&str> = file.lines().collect();
    assert_eq!(
        lines[..3],
        [
            r#"{"generated_at":"2026-12-20T02:15:00Z","#,
            r#""meta":{"source":"shop-db","currency":"USD","count":3,"schema_version":3},"#,
            r#""orders":["#,
        ]
    );
    assert_eq!(lines.len(), 7);
    assert_eq!(lines[6], "]}");
    assert!(
        order_lines(&file)
            .iter()
            .all(|line| line.starts_with(r#"{"id":7000"#) && line.ends_with('}'))
    );
    let document: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(
        document["meta"]["count"].as_u64().unwrap(),
        document["orders"].as_array().unwrap().len() as u64
    );
}

#[test]
fn zero_records_give_an_empty_file_or_an_empty_list() {
    let (printed, file) = generate(&["--records", "0"]);
    assert_eq!(file, "");
    assert_eq!(number(&printed, "records"), 0);

    let (_, file) = generate(&["--dataset", "orders", "--records", "0"]);
    let document: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(document["meta"]["count"], 0);
    assert_eq!(document["orders"], Value::Array(Vec::new()));
}

#[test]
fn the_same_options_give_the_same_bytes_and_another_seed_does_not() {
    for dataset in ["events", "orders", "users", "clickstream"] {
        let args = ["--dataset", dataset, "--records", "100"];
        let (_, first) = generate(&args);
        assert_eq!(generate(&args).1, first, "{dataset}");
        let with_seed = |seed| generate(&[&args[..], &["--seed", seed]].concat()).1;
        assert_eq!(with_seed("0"), first, "{dataset}");
        assert_ne!(with_seed("1"), first, "{dataset}");
        assert_eq!(with_seed("1"), with_seed("1"), "{dataset}");
    }
}

#[test]
fn the_default_path_is_under_target_gen() {
    let folder = tempfile::tempdir().unwrap();
    for (dataset, path) in [
        ("events", "target/gen/events.jsonl"),
        ("orders", "target/gen/orders.json"),
        ("users", "target/gen/users.jsonl"),
        ("clickstream", "target/gen/clickstream.jsonl"),
    ] {
        let output = xtask_gen(folder.path(), &["--dataset", dataset, "--records", "1"]);
        assert!(output.status.success());
        let printed = String::from_utf8(output.stdout).unwrap();
        assert!(printed.starts_with(&format!("path: {path}\n")), "{printed}");
        assert!(folder.path().join(path).is_file());
    }
}

#[test]
fn a_file_that_cannot_be_written_exits_with_1() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("plain"), "").unwrap();
    // "plain" is a file, so there can be no folder of that name.
    let output = xtask_gen(folder.path(), &["--records", "1", "--out", "plain/file"]);
    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8(output.stderr).unwrap();
    assert!(
        message.starts_with("cannot write plain/file: "),
        "{message}"
    );
    assert!(output.stdout.is_empty());
}

#[test]
fn wrong_options_exit_with_2() {
    let folder = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["--records", "many"],
        &["--records", "1", "--dataset", "nothing"],
    ] {
        let output = xtask_gen(folder.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}
```

- [ ] **Step 4: Run the tests and see them fail**

Run: `cargo test -p xtask --no-fail-fast`

Expected: the 9 unit tests pass. All 4 tests of `recipe.rs` fail, and 8 of the 9 tests of `command.rs` (`wrong_options_exit_with_2` already passes, because the stub exits with 2).

```text
error: unexpected argument '--dataset' found
error: unexpected argument '--records' found
test result: FAILED. 0 passed; 4 failed
test result: FAILED. 1 passed; 8 failed
```

- [ ] **Step 5: Write the tables of values and the counts**

The tables are those of `data.js`, in its order. The order matters: a random number chooses a position.

**File: `xtask/src/generate/vocabulary.rs`**

```rust
//! The tables of values of the recipe, in its order. A table of
//! (value, weight) pairs has weights that add up to 1.

/// (name, the name in e-mail addresses)
pub const PEOPLE: [(&str, &str); 24] = [
    ("Mai Tran", "mai.tran"),
    ("Lucía Fernández", "lucia.fernandez"),
    ("Jonas Weber", "jonas.weber"),
    ("Aisha Bello", "aisha.bello"),
    ("Kenji Watanabe", "kenji.watanabe"),
    ("Priya Nair", "priya.nair"),
    ("Søren Holm", "soren.holm"),
    ("Chloé Martin", "chloe.martin"),
    ("Oleksandr Kovalenko", "o.kovalenko"),
    ("Fatima Zahra", "fatima.zahra"),
    ("Diego Ramos", "diego.ramos"),
    ("Hannah Cohen", "hannah.cohen"),
    ("Nguyễn Minh Anh", "minhanh.nguyen"),
    ("Tomás Silva", "tomas.silva"),
    ("Ingrid Larsen", "ingrid.larsen"),
    ("Yusuf Demir", "yusuf.demir"),
    ("Wei Zhang", "wei.zhang"),
    ("Amelia Clarke", "amelia.clarke"),
    ("Kwame Mensah", "kwame.mensah"),
    ("Zofia Nowak", "zofia.nowak"),
    ("Ravi Patel", "ravi.patel"),
    ("Elena Popescu", "elena.popescu"),
    ("Matteo Ricci", "matteo.ricci"),
    ("Noor Haddad", "noor.haddad"),
];

pub const MAIL_HOSTS: [&str; 4] = [
    "example.com",
    "example.org",
    "mail.example.net",
    "shop.example",
];

pub const TAGS: [&str; 10] = [
    "checkout", "mobile", "web", "beta", "promo", "retry", "cached", "eu", "apac", "internal",
];

pub const SKUS: [&str; 10] = [
    "TS-0142", "MUG-0031", "BAG-2210", "CAP-0077", "LMP-1903", "NBK-0450", "SOX-0018", "CHR-3301",
    "USB-0911", "PEN-0006",
];

/// The product names, in the order of `SKUS`.
pub const PRODUCTS: [&str; 10] = [
    "Linen shirt",
    "Stoneware mug",
    "Canvas backpack",
    "Wool cap",
    "Desk lamp",
    "Dotted notebook",
    "Merino socks",
    "Oak chair",
    "USB-C cable",
    "Gel pen",
];

/// The prices, in the order of `SKUS`.
pub const PRICES: [f64; 10] = [29.9, 14.5, 89.0, 24.0, 64.95, 12.8, 16.0, 349.0, 9.99, 2.4];

/// (city, country, postal code)
pub const PLACES: [(&str, &str, &str); 12] = [
    ("Hà Nội", "VN", "100000"),
    ("Berlin", "DE", "10115"),
    ("São Paulo", "BR", "01310-100"),
    ("Lyon", "FR", "69002"),
    ("Osaka", "JP", "530-0001"),
    ("Lagos", "NG", "101241"),
    ("Austin", "US", "78701"),
    ("Leeds", "GB", "LS1 4DY"),
    ("Kraków", "PL", "31-008"),
    ("Pune", "IN", "411001"),
    ("Bergen", "NO", "5003"),
    ("Toronto", "CA", "M5V 2T6"),
];

/// (code, message)
pub const ERRORS: [(&str, &str); 5] = [
    ("ECONNRESET", "connection reset by peer"),
    ("ETIMEDOUT", "upstream timed out"),
    ("DB_DEADLOCK", "deadlock detected"),
    ("EPOOL", "connection pool exhausted"),
    ("PAYMENT_DECLINED", "payment provider returned 502"),
];

pub const INFO_MESSAGES: [(&str, f64); 4] = [
    ("request completed", 0.72),
    ("cache hit", 0.12),
    ("session refreshed", 0.09),
    ("job finished", 0.07),
];

pub const WARN_MESSAGES: [&str; 5] = [
    "slow query on orders",
    "rate limit nearly reached",
    "timed out waiting for lock, retrying",
    "deprecated client version",
    "retrying upstream call",
];

/// Notes on orders. Each is shorter than 100 characters.
pub const NOTES: [&str; 8] = [
    "Leave with the neighbour at number 12 if nobody answers.",
    "Gift: please do not include the invoice.",
    "Customer asked to combine this with the previous order.",
    "Call before delivery, the bell is broken.",
    "Address checked by phone.",
    "Second delivery attempt after the first one failed.",
    "Refund the shipping cost if this arrives after the weekend.",
    "Fragile items, pack separately.",
];

pub const LEVELS: [(&str, f64); 4] = [
    ("info", 0.914),
    ("warn", 0.054),
    ("error", 0.031),
    ("debug", 0.001),
];

/// The services of requests that are not orders.
pub const SERVICES: [(&str, f64); 5] = [
    ("api", 0.46),
    ("auth", 0.19),
    ("search", 0.17),
    ("worker", 0.1),
    ("billing", 0.08),
];

pub const METHODS: [(&str, f64); 4] = [
    ("GET", 0.68),
    ("POST", 0.22),
    ("PUT", 0.06),
    ("DELETE", 0.04),
];

pub const OK_STATUS: [(i64, f64); 5] = [
    (200, 0.83),
    (201, 0.07),
    (204, 0.05),
    (301, 0.02),
    (404, 0.03),
];

pub const WARN_STATUS: [(i64, f64); 6] = [
    (200, 0.3),
    (429, 0.25),
    (404, 0.15),
    (400, 0.12),
    (401, 0.1),
    (403, 0.08),
];

pub const ERROR_STATUS: [(i64, f64); 3] = [(500, 0.5), (502, 0.27), (503, 0.23)];
```

**File: `xtask/src/generate/report.rs`**

```rust
//! What the command prints: the sizes and the counts of the written file.

/// What is unusual in one record. A broken record has no other mark: nothing
/// inside it can be read.
#[derive(Clone, Copy, Default)]
pub struct Marks {
    /// The line is cut and is not valid JSON.
    pub broken: bool,
    /// An event whose `user` has no `id`.
    pub missing_user_id: bool,
    /// An event whose `user.email` is not an address.
    pub bad_email: bool,
    /// An event whose `latency_ms` is a number written as text.
    pub latency_as_text: bool,
    /// An order whose `notes` are 20 to 240 sentences long.
    pub long_notes: bool,
}

/// The counts over all records of a file.
#[derive(Default)]
pub struct Tally {
    pub bytes: u64,
    pub records: u64,
    pub broken: u64,
    pub missing_user_id: u64,
    pub bad_email: u64,
    pub latency_as_text: u64,
    pub long_notes: u64,
}

impl Tally {
    /// Counts one record.
    pub fn add(&mut self, marks: Marks) {
        self.records += 1;
        self.broken += u64::from(marks.broken);
        self.missing_user_id += u64::from(marks.missing_user_id);
        self.bad_email += u64::from(marks.bad_email);
        self.latency_as_text += u64::from(marks.latency_as_text);
        self.long_notes += u64::from(marks.long_notes);
    }
}
```

- [ ] **Step 6: Write the four data sets**

Each function draws the numbers in the order of its JavaScript twin (`makeEvent`, `makeOrder`, `makeUser`, `makeClick`).

**File: `xtask/src/generate/events.rs`**

```rust
//! The `events` data set: one request of a web shop on each line.
//!
//! The numbers are drawn in the order in which the recipe draws them, so a
//! line must not be moved.

use super::json::{push_int, push_number, push_str};
use super::random::Rng;
use super::report::Marks;
use super::time::push_iso;
use super::vocabulary::{
    ERROR_STATUS, ERRORS, INFO_MESSAGES, LEVELS, MAIL_HOSTS, METHODS, OK_STATUS, PEOPLE, PRICES,
    SERVICES, SKUS, TAGS, WARN_MESSAGES, WARN_STATUS,
};

/// 2026-12-01T00:00:00Z, in milliseconds.
const START: i64 = 1_796_083_200_000;
/// The time between two events. The random part stays below it, so `ts` never
/// goes back.
const STEP: i64 = 2600;

/// Appends record `index` to `out`.
pub fn record(seed: u64, index: u64, out: &mut String) -> Marks {
    let start = out.len();
    let mut marks = Marks::default();
    let mut rng = Rng::new(seed, index, 0x1f83_d9ab);
    let level = rng.weighted(&LEVELS);
    let is_order = rng.chance(0.1);
    let service = if is_order {
        rng.pick(&["api", "billing"])
    } else {
        rng.weighted(&SERVICES)
    };
    let latency = if level == "error" {
        rng.skewed(900.0, 1.2, 30_000)
    } else {
        rng.skewed(37.0, 1.75, 30_000)
    };

    out.push_str(r#"{"ts":""#);
    push_iso(out, START + index as i64 * STEP + rng.int(0, STEP - 1));
    out.push_str(r#"","level":"#);
    push_str(out, level);
    out.push_str(r#","service":"#);
    push_str(out, service);
    out.push_str(r#","method":"#);
    push_str(out, rng.weighted(&METHODS));
    out.push_str(r#","path":""#);
    if is_order {
        out.push_str("/v1/orders/");
        push_int(out, rng.int(1000, 99_999));
    } else {
        push_path(&mut rng, out, service);
    }
    out.push_str(r#"","status":"#);
    let status = match level {
        "error" => rng.weighted(&ERROR_STATUS),
        "warn" => rng.weighted(&WARN_STATUS),
        _ => rng.weighted(&OK_STATUS),
    };
    push_int(out, status);
    out.push_str(r#","latency_ms":"#);
    if rng.chance(0.003) {
        marks.latency_as_text = true;
        out.push('"');
        push_int(out, latency);
        out.push('"');
    } else {
        push_int(out, latency);
    }
    out.push_str(r#","bytes":"#);
    push_int(out, rng.skewed(1900.0, 0.9, 900_000));
    out.push_str(r#","user":"#);
    push_user(seed, &mut rng, out, &mut marks);
    if !rng.chance(0.17) {
        out.push_str(r#","trace_id":""#);
        rng.push_hex(out, 16);
        out.push('"');
    }
    out.push_str(r#","tags":"#);
    push_tags(&mut rng, out);
    if is_order {
        out.push_str(r#","items":"#);
        push_items(&mut rng, out);
    }
    if level == "error" {
        let (code, message) = rng.pick(&ERRORS);
        out.push_str(r#","error":{"code":"#);
        push_str(out, code);
        out.push_str(r#","message":"#);
        push_str(out, message);
        out.push_str(r#"},"msg":"request failed: "#);
        out.push_str(message); // no character of a message needs an escape
        out.push_str(r#""}"#);
    } else {
        let message = if level == "warn" {
            rng.pick(&WARN_MESSAGES)
        } else {
            rng.weighted(&INFO_MESSAGES)
        };
        out.push_str(r#","msg":"#);
        push_str(out, message);
        out.push('}');
    }

    if !rng.chance(0.0005) {
        return marks;
    }
    // A broken line is cut inside the path string. All text up to there is
    // ASCII, so the positions of the recipe are byte positions.
    if let Some(path) = out[start..].find(r#""path":""#) {
        let cut = start + path + 10 + rng.int(0, 4) as usize;
        out.truncate(cut);
    }
    Marks {
        broken: true,
        ..Marks::default()
    }
}

/// The path of a request that is not an order.
fn push_path(rng: &mut Rng, out: &mut String, service: &str) {
    match service {
        "api" => match rng.int(0, 3) {
            0 => {
                out.push_str("/v1/products/");
                push_int(out, rng.int(1, 9999));
            }
            1 => out.push_str("/v1/cart"),
            2 => out.push_str("/v1/users/me"),
            _ => {
                out.push_str("/v1/categories/");
                out.push_str(rng.pick(&["home", "desk", "wear", "gifts"]));
            }
        },
        "auth" => out.push_str(rng.pick(&[
            "/v1/login",
            "/v1/logout",
            "/oauth/token",
            "/v1/sessions/refresh",
        ])),
        "billing" => match rng.int(0, 2) {
            0 => {
                out.push_str("/v1/invoices/");
                push_int(out, rng.int(1000, 99_999));
            }
            1 => out.push_str("/v1/payments"),
            _ => {
                out.push_str("/v1/refunds/");
                push_int(out, rng.int(100, 9999));
            }
        },
        "search" => match rng.int(0, 1) {
            0 => {
                out.push_str("/v1/search?q=");
                out.push_str(rng.pick(&["lamp", "wool+cap", "usb-c", "mug", "chair"]));
            }
            _ => out.push_str("/v1/suggest"),
        },
        _ => out.push_str(rng.pick(&["/jobs/send-receipt", "/jobs/resize-image", "/jobs/reindex"])),
    }
}

/// The `user` object. One of 20,000 users, each made from its own stream, so
/// the events of one user agree. Then this event may spoil the copy.
fn push_user(seed: u64, rng: &mut Rng, out: &mut String, marks: &mut Marks) {
    let number = rng.int(0, 19_999);
    let mut own = Rng::new(seed, number as u64, 0x5bd1_e995);
    let mut id = String::new();
    own.push_uuid(&mut id);
    let name = own.pick(&PEOPLE).1;
    let host = own.pick(&MAIL_HOSTS);
    let plans = [
        (Some("free"), 0.55),
        (Some("pro"), 0.27),
        (Some("team"), 0.1),
        (None, 0.08),
    ];
    let plan = own.weighted(&plans);

    marks.missing_user_id = rng.chance(0.012);
    let bad_email = rng.chance(0.004).then(|| rng.pick(&["n/a", "bob@", ""]));
    marks.bad_email = bad_email.is_some();

    out.push('{');
    if !marks.missing_user_id {
        out.push_str(r#""id":"#);
        push_str(out, &id);
        out.push(',');
    }
    out.push_str(r#""email":""#);
    match bad_email {
        Some(text) => out.push_str(text),
        None => {
            out.push_str(name);
            if number % 5 != 0 {
                push_int(out, number % 97);
            }
            out.push('@');
            out.push_str(host);
        }
    }
    out.push_str(r#"","plan":"#);
    match plan {
        Some(plan) => push_str(out, plan),
        None => out.push_str("null"),
    }
    out.push('}');
}

/// The `tags` array: up to four different tags.
fn push_tags(rng: &mut Rng, out: &mut String) {
    let count = rng.weighted(&[(0, 0.22), (1, 0.3), (2, 0.28), (3, 0.14), (4, 0.06)]);
    let start = rng.int(0, TAGS.len() as i64 - 1) as usize;
    let step = rng.pick(&[1, 3, 7]); // coprime with 10, so tags never repeat
    out.push('[');
    for i in 0..count {
        if i > 0 {
            out.push(',');
        }
        push_str(out, TAGS[(start + i * step) % TAGS.len()]);
    }
    out.push(']');
}

/// The `items` array of an event about an order.
fn push_items(rng: &mut Rng, out: &mut String) {
    let count = rng.int(1, 5);
    out.push('[');
    for i in 0..count {
        if i > 0 {
            out.push(',');
        }
        let n = rng.int(0, SKUS.len() as i64 - 1) as usize;
        out.push_str(r#"{"sku":"#);
        push_str(out, SKUS[n]);
        out.push_str(r#","qty":"#);
        push_int(
            out,
            rng.weighted(&[(1, 0.7), (2, 0.2), (3, 0.07), (6, 0.03)]),
        );
        out.push_str(r#","price":"#);
        push_number(out, PRICES[n]);
        out.push('}');
    }
    out.push(']');
}
```

**File: `xtask/src/generate/orders.rs`**

```rust
//! The `orders` data set: the orders of a shop.
//!
//! The numbers are drawn in the order in which the recipe draws them, so a
//! line must not be moved.

use super::json::{push_escaped, push_int, push_number, push_str};
use super::random::{Rng, money};
use super::report::Marks;
use super::time::push_iso;
use super::vocabulary::{NOTES, PEOPLE, PLACES, PRICES, PRODUCTS, SKUS};

/// 2026-01-01T00:00:00Z, in milliseconds.
const START: i64 = 1_767_225_600_000;
/// The time between two orders.
const STEP: i64 = 122_000;
/// The longest list of sentences in a note.
const MOST_NOTES: usize = 240;

/// Appends order `index` to `out`.
pub fn record(seed: u64, index: u64, out: &mut String) -> Marks {
    let mut rng = Rng::new(seed, index, 0x3c6e_f372);
    let (city, country, zip) = rng.pick(&PLACES);

    // The lines and the notes are drawn first and written further down.
    let line_count = rng.int(1, 4) as usize;
    let mut lines = [(0, 0); 4]; // (product, quantity)
    for line in &mut lines[..line_count] {
        let product = rng.int(0, SKUS.len() as i64 - 1) as usize;
        *line = (product, rng.int(1, 3));
    }
    let lines = &lines[..line_count];
    let mut notes = [""; MOST_NOTES];
    let mut note_count = 0;
    if rng.chance(0.14) {
        notes[0] = rng.pick(&NOTES);
        note_count = 1;
    }
    let long_notes = rng.chance(0.004);
    if long_notes {
        note_count = rng.int(20, MOST_NOTES as i64) as usize;
        for note in &mut notes[..note_count] {
            *note = rng.pick(&NOTES);
        }
    }

    out.push_str(r#"{"id":"#);
    push_int(out, 700_000 + index as i64);
    out.push_str(r#","created_at":""#);
    push_iso(out, START + index as i64 * STEP + rng.int(0, 121_000));
    out.push_str(r#"","customer":{"id":"#);
    push_int(out, rng.int(1, 48_210));
    out.push_str(r#","name":"#);
    push_str(out, rng.pick(&PEOPLE).0);
    out.push_str(r#","country":"#);
    push_str(out, country);
    out.push_str(r#"},"status":"#);
    let statuses = [
        ("shipped", 0.62),
        ("paid", 0.27),
        ("cancelled", 0.07),
        ("refunded", 0.04),
    ];
    push_str(out, rng.weighted(&statuses));
    out.push_str(r#","total":"#);
    let total = lines.iter().fold(0.0, |sum, &(product, qty)| {
        sum + qty as f64 * PRICES[product]
    });
    push_number(out, money(total));
    out.push_str(r#","currency":"USD","lines":["#);
    for (i, &(product, qty)) in lines.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(r#"{"sku":"#);
        push_str(out, SKUS[product]);
        out.push_str(r#","name":"#);
        push_str(out, PRODUCTS[product]);
        out.push_str(r#","qty":"#);
        push_int(out, qty);
        out.push_str(r#","unit_price":"#);
        push_number(out, PRICES[product]);
        out.push('}');
    }
    out.push_str(r#"],"shipping":{"method":"#);
    let methods = [("standard", 0.7), ("express", 0.24), ("pickup", 0.06)];
    push_str(out, rng.weighted(&methods));
    out.push_str(r#","address":{"city":"#);
    push_str(out, city);
    out.push_str(r#","country":"#);
    push_str(out, country);
    out.push_str(r#","zip":"#);
    push_str(out, zip);
    out.push_str(r#"}},"notes":"#);
    if note_count == 0 {
        out.push_str("null");
    } else {
        out.push('"');
        for (i, note) in notes[..note_count].iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            push_escaped(out, note);
        }
        out.push('"');
    }
    out.push('}');

    Marks {
        long_notes,
        ..Marks::default()
    }
}
```

**File: `xtask/src/generate/users.rs`**

```rust
//! The `users` data set: one account on each line.
//!
//! The numbers are drawn in the order in which the recipe draws them, so a
//! line must not be moved.

use super::json::{push_int, push_str};
use super::random::Rng;
use super::report::Marks;
use super::time::push_iso;
use super::vocabulary::{MAIL_HOSTS, PEOPLE, PLACES};

/// 2022-01-01T00:00:00Z, in milliseconds.
const START: i64 = 1_640_995_200_000;
/// The time between two new accounts.
const STEP: i64 = 3_200_000;
/// 2026-12-20T00:00:00Z: no user was seen after it. From about record 49,000
/// on, `created_at` is later than this, and the recipe then puts `last_seen`
/// before `created_at`.
const NOW: i64 = 1_797_724_800_000;

/// Appends user `index` to `out`.
pub fn record(seed: u64, index: u64, out: &mut String) -> Marks {
    let mut rng = Rng::new(seed, index, 0x510e_527f);
    let (name, slug) = rng.pick(&PEOPLE);
    let created = START + index as i64 * STEP + rng.int(0, 3_000_000);

    out.push_str(r#"{"id":"#);
    push_int(out, index as i64 + 1);
    out.push_str(r#","name":"#);
    push_str(out, name);
    out.push_str(r#","email":""#);
    out.push_str(slug);
    push_int(out, index as i64);
    out.push('@');
    out.push_str(rng.pick(&MAIL_HOSTS));
    out.push_str(r#"","country":"#);
    push_str(out, rng.pick(&PLACES).1);
    out.push_str(r#","created_at":""#);
    push_iso(out, created);
    out.push_str(r#"","last_seen":"#);
    if rng.chance(0.11) {
        out.push_str("null");
    } else {
        let since = (rng.float() * (NOW - created) as f64).floor() as i64;
        out.push('"');
        push_iso(out, created + since);
        out.push('"');
    }
    out.push_str(r#","logins":"#);
    let logins = if rng.chance(0.06) {
        0
    } else {
        rng.skewed(24.0, 1.3, 9000)
    };
    push_int(out, logins);
    out.push_str(if rng.chance(0.08) {
        r#","flags":{"beta":true"#
    } else {
        r#","flags":{"beta":false"#
    });
    out.push_str(if rng.chance(0.41) {
        r#","newsletter":true}"#
    } else {
        r#","newsletter":false}"#
    });
    if !rng.chance(0.6) {
        out.push_str(r#","referrer":"#);
        let referrers = ["google", "newsletter", "friend", "instagram", "partner"];
        push_str(out, rng.pick(&referrers));
    }
    out.push('}');
    Marks::default()
}
```

**File: `xtask/src/generate/clickstream.rs`**

```rust
//! The `clickstream` data set: one event of a browser on each line.
//!
//! The numbers are drawn in the order in which the recipe draws them, so a
//! line must not be moved.

use super::json::{push_int, push_str};
use super::random::Rng;
use super::report::Marks;
use super::time::push_iso;

/// 2026-01-01T00:00:00Z, in milliseconds.
const START: i64 = 1_767_225_600_000;
/// The time between two events. It spreads 1.2 billion of them over 2026.
const STEP: i64 = 26;

/// Appends event `index` to `out`.
pub fn record(seed: u64, index: u64, out: &mut String) -> Marks {
    let mut rng = Rng::new(seed, index, 0x2b3e_6c1f);
    let event = rng.weighted(&[
        ("view", 0.55),
        ("scroll", 0.27),
        ("click", 0.172),
        ("purchase", 0.008),
    ]);

    out.push_str(r#"{"ts":""#);
    push_iso(out, START + index as i64 * STEP + rng.int(0, STEP - 1));
    out.push_str(r#"","session":""#);
    rng.push_hex(out, 12);
    out.push_str(r#"","user_id":"#);
    if rng.chance(0.38) {
        out.push_str("null");
    } else {
        push_int(out, rng.int(1, 48_210));
    }
    out.push_str(r#","event":"#);
    push_str(out, event);
    out.push_str(r#","url":"#);
    let url = if event == "purchase" {
        "/checkout/done"
    } else {
        rng.pick(&[
            "/",
            "/p/desk-lamp",
            "/p/oak-chair",
            "/c/home",
            "/cart",
            "/search?q=mug",
            "/p/wool-cap",
            "/help/returns",
        ])
    };
    push_str(out, url);
    out.push_str(r#","x":"#);
    push_int(out, rng.int(0, 1919));
    out.push_str(r#","y":"#);
    push_int(out, rng.int(0, 1079));
    out.push_str(r#","ms":"#);
    push_int(out, rng.skewed(1400.0, 1.0, 600_000));
    out.push('}');
    Marks::default()
}
```

- [ ] **Step 7: Write the file layout and the command**

**File: `xtask/src/generate/output.rs`**

```rust
//! Lays the records out in a file.
//!
//! A JSONL file has one record on each line, and every line ends with `\n`.
//!
//! The `orders` document is one JSON object with one order on each line:
//!
//! ```text
//! {"generated_at":"2026-12-20T02:15:00Z",
//! "meta":{"source":"shop-db","currency":"USD","count":2,"schema_version":3},
//! "orders":[
//! {"id":700000,...},
//! {"id":700001,...}
//! ]}
//! ```

use std::io::{self, Write};

use super::Dataset;
use super::report::Tally;

/// The end of the document.
const FOOT: &str = "]}\n";

/// The start of the document, up to the first order.
fn head(count: u64) -> String {
    format!(
        "{{\"generated_at\":\"2026-12-20T02:15:00Z\",\n\
         \"meta\":{{\"source\":\"shop-db\",\"currency\":\"USD\",\"count\":{count},\
         \"schema_version\":3}},\n\
         \"orders\":[\n"
    )
}

/// Writes `count` records of a data set and returns what it wrote.
pub fn write(dataset: Dataset, seed: u64, count: u64, out: &mut impl Write) -> io::Result<Tally> {
    let document = dataset.is_document();
    let mut tally = Tally::default();
    let mut text = String::new(); // one record; its space is used again
    if document {
        let head = head(count);
        out.write_all(head.as_bytes())?;
        tally.bytes += head.len() as u64;
    }
    for index in 0..count {
        text.clear();
        let marks = dataset.record(seed, index, &mut text);
        if document && index + 1 < count {
            text.push(',');
        }
        text.push('\n');
        out.write_all(text.as_bytes())?;
        tally.bytes += text.len() as u64;
        tally.add(marks);
    }
    if document {
        out.write_all(FOOT.as_bytes())?;
        tally.bytes += FOOT.len() as u64;
    }
    Ok(tally)
}
```

**File: `xtask/src/generate.rs`**

```rust
//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.
//!
//! The records are those of the preview's sample data, the recipe in
//! `design/mockup/js/data.js`. A record depends only on the seed and on its
//! index, so the same options give the same bytes on every system.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod clickstream;
mod events;
mod json;
mod orders;
mod output;
mod random;
mod report;
mod time;
mod users;
mod vocabulary;

use report::{Marks, Tally};

/// The data sets of the recipe.
#[derive(Clone, Copy, clap::ValueEnum)]
enum Dataset {
    /// Requests of a web shop, as JSONL
    Events,
    /// Orders, as one JSON document
    Orders,
    /// User accounts, as JSONL
    Users,
    /// Events of a browser, as JSONL
    Clickstream,
}

impl Dataset {
    /// True for one JSON document, false for JSONL.
    fn is_document(self) -> bool {
        matches!(self, Self::Orders)
    }

    /// Where the file goes without `--out`.
    fn default_path(self) -> PathBuf {
        PathBuf::from(match self {
            Self::Events => "target/gen/events.jsonl",
            Self::Orders => "target/gen/orders.json",
            Self::Users => "target/gen/users.jsonl",
            Self::Clickstream => "target/gen/clickstream.jsonl",
        })
    }

    /// Appends record `index` to `out`.
    fn record(self, seed: u64, index: u64, out: &mut String) -> Marks {
        let make = match self {
            Self::Events => events::record,
            Self::Orders => orders::record,
            Self::Users => users::record,
            Self::Clickstream => clickstream::record,
        };
        make(seed, index, out)
    }

    /// The names and counts of the oddities that this data set can have.
    fn oddities(self, tally: &Tally) -> Vec<(&'static str, u64)> {
        match self {
            Self::Events => vec![
                ("missing-user-id", tally.missing_user_id),
                ("bad-email", tally.bad_email),
                ("latency-as-text", tally.latency_as_text),
            ],
            Self::Orders => vec![("long-notes", tally.long_notes)],
            Self::Users | Self::Clickstream => Vec::new(),
        }
    }
}

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {
    /// The data set to write
    #[arg(long, value_enum, default_value_t = Dataset::Events)]
    dataset: Dataset,
    /// The number of records
    #[arg(long, value_name = "N")]
    records: u64,
    /// Another seed gives other records; 0 gives those of the preview
    #[arg(long, value_name = "N", default_value_t = 0)]
    seed: u64,
    /// The file to write [default: target/gen/DATASET.jsonl, or .json for
    /// orders, under the current folder]
    #[arg(long, value_name = "PATH")]
    out: Option<PathBuf>,
}

/// Runs the command and returns its exit code.
pub fn run(args: Args) -> ExitCode {
    let path = args
        .out
        .clone()
        .unwrap_or_else(|| args.dataset.default_path());
    match write_file(&args, &path) {
        Ok(tally) => {
            print(args.dataset, &path, &tally);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot write {}: {error}", path.display());
            ExitCode::FAILURE
        }
    }
}

/// Creates the file and its folders, and writes the records.
fn write_file(args: &Args, path: &Path) -> io::Result<Tally> {
    if let Some(folder) = path.parent() {
        // The parent of a bare file name is the empty path.
        if !folder.as_os_str().is_empty() {
            fs::create_dir_all(folder)?;
        }
    }
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
    let tally = output::write(args.dataset, args.seed, args.records, &mut out)?;
    // Dropping the writer would hide an error of the last write.
    out.flush()?;
    Ok(tally)
}

/// Prints the path, the size and the counts.
fn print(dataset: Dataset, path: &Path, tally: &Tally) {
    println!("path: {}", path.display());
    println!("bytes: {}", tally.bytes);
    println!("records: {}", tally.records);
    println!("broken: {}", tally.broken);
    for (name, count) in dataset.oddities(tally) {
        println!("{name}: {count}");
    }
}
```

- [ ] **Step 8: Run the tests and the checks**

Run: `cargo test -p xtask`

Expected: three times `test result: ok.`: 9 passed (unit tests), 9 passed (`command.rs`), 4 passed (`recipe.rs`).

If a record differs from its fixture only in the last digit of a number that comes from `ln`, `exp` or `cos` (`latency_ms`, `bytes`, `logins`, `ms`), stop and report it. Do not change the test or the fixtures.

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

Expected: no difference, no warning, no failed test.

- [ ] **Step 9: Commit**

```bash
git add xtask/src/generate.rs \
  xtask/src/generate/vocabulary.rs \
  xtask/src/generate/report.rs \
  xtask/src/generate/events.rs \
  xtask/src/generate/orders.rs \
  xtask/src/generate/users.rs \
  xtask/src/generate/clickstream.rs \
  xtask/src/generate/output.rs \
  xtask/tests/make-fixtures.mjs \
  xtask/tests/support/mod.rs \
  xtask/tests/recipe.rs \
  xtask/tests/command.rs \
  xtask/tests/fixtures/events.jsonl \
  xtask/tests/fixtures/events.rare.tsv \
  xtask/tests/fixtures/orders.jsonl \
  xtask/tests/fixtures/orders.rare.tsv \
  xtask/tests/fixtures/users.jsonl \
  xtask/tests/fixtures/users.rare.tsv \
  xtask/tests/fixtures/clickstream.jsonl \
  xtask/tests/fixtures/clickstream.rare.tsv
git commit -m "feat: write the four data sets with cargo xtask gen"
```

### Task 4: `--size` and the acceptance run

**Files:**
- Create: `xtask/src/generate/size.rs`
- Modify: `xtask/src/generate/output.rs` (the whole file is replaced)
- Modify: `xtask/src/generate.rs` (the whole file is replaced)
- Test: `xtask/tests/size.rs`, and unit tests at the end of `size.rs`

**Interfaces:**
- Consumes: Task 3 (`output::write`, `Dataset`, `support::{xtask_gen, generate, order_lines}`).
- Produces:
  - in `generate::size`: `pub fn parse(text: &str) -> Result<u64, String>`, the bytes that a text such as `1.5GB` names
  - in `generate::output`: `pub enum Limit { Records(u64), Size(u64) }` and `pub fn write(dataset: Dataset, seed: u64, limit: Limit, out: &mut impl Write) -> io::Result<Tally>`
  - the command `cargo xtask gen [--dataset events|orders|users|clickstream] (--size <SIZE> | --records <N>) [--seed <N>] [--out <PATH>]`; exit code 0, 1 (a file cannot be written) or 2 (wrong options)

**What `--size` means.** Whole records are added until the file is at least that large. So the file can be larger than the size by part of one record. A size of 0 gives no record. For `orders` the size counts the whole document; a size below that of the empty document gives no order.

- [ ] **Step 1: Write the failing tests**

**File: `xtask/tests/size.rs`**

```rust
//! `--size`: whole records are added until the file is at least that large.

mod support;

use serde_json::Value;
use support::{generate, order_lines, xtask_gen};

/// The bytes of a JSONL file made with `--size size`.
fn jsonl(size: &str) -> String {
    generate(&["--dataset", "users", "--size", size]).1
}

/// The file without its last line.
fn without_last(file: &str) -> usize {
    file.len() - (file.lines().last().unwrap().len() + 1)
}

#[test]
fn the_file_stops_at_the_first_record_that_reaches_the_size() {
    for (size, bytes) in [
        ("100KB", 100_000),
        ("100KiB", 102_400),
        ("1MB", 1_000_000),
        ("1MiB", 1_048_576),
        ("0.5MB", 500_000),
    ] {
        let file = jsonl(size);
        assert!(file.len() >= bytes, "{size}: {}", file.len());
        assert!(without_last(&file) < bytes, "{size}: {}", file.len());
    }
}

#[test]
fn a_size_at_the_end_of_a_record_takes_that_record_and_no_more() {
    let three = generate(&["--dataset", "users", "--records", "3"]).1;
    let exactly = format!("{}KB", three.len() as f64 / 1000.0);
    assert_eq!(jsonl(&exactly), three);
    let one_more = format!("{}KB", (three.len() + 1) as f64 / 1000.0);
    assert_eq!(jsonl(&one_more).lines().count(), 4);
}

#[test]
fn a_size_of_zero_gives_no_record_and_a_small_size_gives_one() {
    assert_eq!(jsonl("0KB"), "");
    assert_eq!(jsonl("0.001KB").lines().count(), 1);

    let (printed, document) = generate(&["--dataset", "orders", "--size", "0GiB"]);
    assert_eq!(printed[2], "records: 0");
    let document: Value = serde_json::from_str(&document).unwrap();
    assert_eq!(document["meta"]["count"], 0);
}

#[test]
fn the_size_of_a_document_counts_the_whole_file() {
    let document = |args: &[&str]| generate(&[&["--dataset", "orders"], args].concat()).1;
    // The empty document is already larger than these.
    assert_eq!(
        document(&["--size", "0.001KB"]),
        document(&["--records", "0"])
    );

    let file = document(&["--size", "100KB"]);
    let orders = order_lines(&file).len();
    assert!(file.len() >= 100_000);
    assert_eq!(file, document(&["--records", &orders.to_string()]));
    let one_less = document(&["--records", &(orders - 1).to_string()]);
    assert!(one_less.len() < 100_000);
    let parsed: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(parsed["meta"]["count"].as_u64(), Some(orders as u64));
}

#[test]
fn exactly_one_of_size_and_records_with_a_known_unit() {
    let folder = tempfile::tempdir().unwrap();
    for args in [
        &[][..],
        &["--size", "1MB", "--records", "1"],
        &["--size", "1000"],
        &["--size", "1B"],
        &["--size", "1kb"],
        &["--size", "1TB"],
        &["--size", "MB"],
        &["--size", "1 MB"],
        &["--size", "1.MB"],
        &["--size", ".5MB"],
        &["--size", "-1MB"],
        &["--size", "1.0000000001GB"],
        &["--size", "99999999999999999999KB"],
        &["--size", "99999999999GB"],
    ] {
        let output = xtask_gen(folder.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
    }
}

#[test]
fn the_help_says_what_size_means() {
    let folder = tempfile::tempdir().unwrap();
    let output = xtask_gen(folder.path(), &["--help"]);
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(
        help.contains("until the file is at least this large"),
        "{help}"
    );
}
```

- [ ] **Step 2: Run the tests and see them fail**

Run: `cargo test -p xtask --test size`

Expected: 5 of 6 tests fail (`exactly_one_of_size_and_records_with_a_known_unit` already passes, because every `--size` is still refused).

```text
error: unexpected argument '--size' found
test result: FAILED. 1 passed; 5 failed
```

- [ ] **Step 3: Write the code**

The `orders` document names the number of its orders before the first one. With `--size`, `orders_for` therefore finds that number first, by making the orders once without writing them.

**File: `xtask/src/generate/size.rs`**

```rust
//! The value of `--size`: a number and a unit, such as `1.5GB` or `10MiB`.

/// The units and their bytes. `KB`, `MB`, `GB` are powers of 1000; `KiB`,
/// `MiB`, `GiB` are powers of 1024.
const UNITS: [(&str, u64); 6] = [
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("KB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
];

/// The most digits after the point.
const MOST_DECIMALS: usize = 9;

/// The number of bytes that `text` names. A part of a byte is dropped.
pub fn parse(text: &str) -> Result<u64, String> {
    let wrong = || {
        "a size is a number and one of KB, MB, GB, KiB, MiB, GiB, such as 1.5GB or 10MiB".to_owned()
    };
    let (number, unit) = UNITS
        .iter()
        .find_map(|&(name, bytes)| Some((text.strip_suffix(name)?, bytes)))
        .ok_or_else(wrong)?;
    let (whole, decimals) = match number.split_once('.') {
        Some((whole, decimals)) if !decimals.is_empty() => (whole, decimals),
        Some(_) => return Err(wrong()),
        None => (number, ""),
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(decimals) || decimals.len() > MOST_DECIMALS {
        return Err(wrong());
    }
    let too_large = || "the size is too large".to_owned();
    let whole: u64 = whole.parse().map_err(|_| too_large())?;
    // At most nine digits times 2^30 fits into a u64.
    let part = decimals.parse::<u64>().unwrap_or(0) * unit / 10_u64.pow(decimals.len() as u32);
    whole
        .checked_mul(unit)
        .and_then(|bytes| bytes.checked_add(part))
        .ok_or_else(too_large)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_of_1000_and_of_1024() {
        assert_eq!(parse("7KB"), Ok(7_000));
        assert_eq!(parse("7MB"), Ok(7_000_000));
        assert_eq!(parse("7GB"), Ok(7_000_000_000));
        assert_eq!(parse("7KiB"), Ok(7 * 1024));
        assert_eq!(parse("7MiB"), Ok(7 * 1024 * 1024));
        assert_eq!(parse("1GiB"), Ok(1_073_741_824));
        assert_eq!(parse("1.5KB"), Ok(1_500));
        assert_eq!(parse("0.999999999GiB"), Ok(1_073_741_822));
        assert_eq!(parse("0KB"), Ok(0));
    }
}
```

**File: `xtask/src/generate/output.rs`**

```rust
//! Lays the records out in a file.
//!
//! A JSONL file has one record on each line, and every line ends with `\n`.
//!
//! The `orders` document is one JSON object with one order on each line:
//!
//! ```text
//! {"generated_at":"2026-12-20T02:15:00Z",
//! "meta":{"source":"shop-db","currency":"USD","count":2,"schema_version":3},
//! "orders":[
//! {"id":700000,...},
//! {"id":700001,...}
//! ]}
//! ```
//!
//! With `--size`, records are added until the file is at least that large. The
//! document names the number of its orders before the first one, so that number
//! is found first, by making the orders once without writing them.

use std::io::{self, Write};

use super::Dataset;
use super::report::Tally;

/// The end of the document.
const FOOT: &str = "]}\n";

/// The start of the document, up to the first order.
fn head(count: u64) -> String {
    format!(
        "{{\"generated_at\":\"2026-12-20T02:15:00Z\",\n\
         \"meta\":{{\"source\":\"shop-db\",\"currency\":\"USD\",\"count\":{count},\
         \"schema_version\":3}},\n\
         \"orders\":[\n"
    )
}

/// How much to write.
#[derive(Clone, Copy)]
pub enum Limit {
    /// This number of records.
    Records(u64),
    /// Whole records until the file has at least this number of bytes.
    Size(u64),
}

/// The number of orders of a document of at least `size` bytes.
fn orders_for(dataset: Dataset, seed: u64, size: u64) -> u64 {
    let mut count = 0;
    let mut records = 0; // the bytes of the orders without their line ends
    let mut text = String::new();
    loop {
        // A comma and a `\n` follow each order, but no comma the last one.
        let ends = (2 * count).max(1) - 1;
        let bytes = head(count).len() as u64 + records + ends + FOOT.len() as u64;
        if bytes >= size {
            return count;
        }
        text.clear();
        dataset.record(seed, count, &mut text);
        records += text.len() as u64;
        count += 1;
    }
}

/// Writes records of a data set and returns what it wrote.
pub fn write(dataset: Dataset, seed: u64, limit: Limit, out: &mut impl Write) -> io::Result<Tally> {
    let document = dataset.is_document();
    // The number of records, where it is known before the first one.
    let count = match limit {
        Limit::Records(count) => Some(count),
        Limit::Size(size) if document => Some(orders_for(dataset, seed, size)),
        Limit::Size(_) => None,
    };
    let mut tally = Tally::default();
    let mut text = String::new(); // one record; its space is used again
    if document {
        let head = head(count.unwrap_or_default());
        out.write_all(head.as_bytes())?;
        tally.bytes += head.len() as u64;
    }
    loop {
        let done = match (count, limit) {
            (Some(count), _) => tally.records >= count,
            (None, Limit::Size(size)) => tally.bytes >= size,
            (None, Limit::Records(_)) => true, // `count` holds this number
        };
        if done {
            break;
        }
        text.clear();
        let marks = dataset.record(seed, tally.records, &mut text);
        if document && Some(tally.records + 1) != count {
            text.push(',');
        }
        text.push('\n');
        out.write_all(text.as_bytes())?;
        tally.bytes += text.len() as u64;
        tally.add(marks);
    }
    if document {
        out.write_all(FOOT.as_bytes())?;
        tally.bytes += FOOT.len() as u64;
    }
    Ok(tally)
}
```

**File: `xtask/src/generate.rs`**

```rust
//! `cargo xtask gen`: writes synthetic test files. Written in phase 0, package 0d.
//!
//! The records are those of the preview's sample data, the recipe in
//! `design/mockup/js/data.js`. A record depends only on the seed and on its
//! index, so the same options give the same bytes on every system.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod clickstream;
mod events;
mod json;
mod orders;
mod output;
mod random;
mod report;
mod size;
mod time;
mod users;
mod vocabulary;

use output::Limit;
use report::{Marks, Tally};

/// The data sets of the recipe.
#[derive(Clone, Copy, clap::ValueEnum)]
enum Dataset {
    /// Requests of a web shop, as JSONL
    Events,
    /// Orders, as one JSON document
    Orders,
    /// User accounts, as JSONL
    Users,
    /// Events of a browser, as JSONL
    Clickstream,
}

impl Dataset {
    /// True for one JSON document, false for JSONL.
    fn is_document(self) -> bool {
        matches!(self, Self::Orders)
    }

    /// Where the file goes without `--out`.
    fn default_path(self) -> PathBuf {
        PathBuf::from(match self {
            Self::Events => "target/gen/events.jsonl",
            Self::Orders => "target/gen/orders.json",
            Self::Users => "target/gen/users.jsonl",
            Self::Clickstream => "target/gen/clickstream.jsonl",
        })
    }

    /// Appends record `index` to `out`.
    fn record(self, seed: u64, index: u64, out: &mut String) -> Marks {
        let make = match self {
            Self::Events => events::record,
            Self::Orders => orders::record,
            Self::Users => users::record,
            Self::Clickstream => clickstream::record,
        };
        make(seed, index, out)
    }

    /// The names and counts of the oddities that this data set can have.
    fn oddities(self, tally: &Tally) -> Vec<(&'static str, u64)> {
        match self {
            Self::Events => vec![
                ("missing-user-id", tally.missing_user_id),
                ("bad-email", tally.bad_email),
                ("latency-as-text", tally.latency_as_text),
            ],
            Self::Orders => vec![("long-notes", tally.long_notes)],
            Self::Users | Self::Clickstream => Vec::new(),
        }
    }
}

/// How much to write: exactly one of the two.
#[derive(clap::Args)]
#[group(required = true, multiple = false)]
struct Amount {
    /// The size of the file, such as 500MB or 1GiB (KB, MB, GB: powers of
    /// 1000; KiB, MiB, GiB: powers of 1024). Whole records are added until the
    /// file is at least this large, so it can be larger by part of a record.
    /// 0KB gives no record. For orders, the size counts the whole document
    #[arg(long, value_parser = size::parse)]
    size: Option<u64>,
    /// The number of records
    #[arg(long, value_name = "N")]
    records: Option<u64>,
}

/// Options of `cargo xtask gen`.
#[derive(clap::Args)]
pub struct Args {
    /// The data set to write
    #[arg(long, value_enum, default_value_t = Dataset::Events)]
    dataset: Dataset,
    #[command(flatten)]
    amount: Amount,
    /// Another seed gives other records; 0 gives those of the preview
    #[arg(long, value_name = "N", default_value_t = 0)]
    seed: u64,
    /// The file to write [default: target/gen/DATASET.jsonl, or .json for
    /// orders, under the current folder]
    #[arg(long, value_name = "PATH")]
    out: Option<PathBuf>,
}

/// Runs the command and returns its exit code.
pub fn run(args: Args) -> ExitCode {
    let path = args
        .out
        .clone()
        .unwrap_or_else(|| args.dataset.default_path());
    match write_file(&args, &path) {
        Ok(tally) => {
            print(args.dataset, &path, &tally);
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("cannot write {}: {error}", path.display());
            ExitCode::FAILURE
        }
    }
}

/// Creates the file and its folders, and writes the records.
fn write_file(args: &Args, path: &Path) -> io::Result<Tally> {
    if let Some(folder) = path.parent() {
        // The parent of a bare file name is the empty path.
        if !folder.as_os_str().is_empty() {
            fs::create_dir_all(folder)?;
        }
    }
    let mut out = BufWriter::with_capacity(1 << 20, File::create(path)?);
    let limit = match args.amount.size {
        Some(size) => Limit::Size(size),
        // clap lets exactly one of the two through.
        None => Limit::Records(args.amount.records.unwrap_or_default()),
    };
    let tally = output::write(args.dataset, args.seed, limit, &mut out)?;
    // Dropping the writer would hide an error of the last write.
    out.flush()?;
    Ok(tally)
}

/// Prints the path, the size and the counts.
fn print(dataset: Dataset, path: &Path, tally: &Tally) {
    println!("path: {}", path.display());
    println!("bytes: {}", tally.bytes);
    println!("records: {}", tally.records);
    println!("broken: {}", tally.broken);
    for (name, count) in dataset.oddities(tally) {
        println!("{name}: {count}");
    }
}
```

- [ ] **Step 4: Run the tests and the checks**

Run: `cargo test -p xtask`

Expected: four times `test result: ok.`: 10 passed (unit tests), 9 passed (`command.rs`), 4 passed (`recipe.rs`), 6 passed (`size.rs`).

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`

Expected: no difference, no warning, no failed test.

- [ ] **Step 5: Make the 1 GiB file (design spec, section 19, phase 0, acceptance point 3)**

The command needs about 1.1 GB of free disk space. The alias `cargo xtask` builds in release mode.

Run: `cargo xtask gen --dataset events --size 1GiB`

Expected output, the same on every system:

```text
path: target/gen/events.jsonl
bytes: 1073742067
records: 3170754
broken: 1634
missing-user-id: 38178
bad-email: 12631
latency-as-text: 9469
```

On an Apple M2 it took 3.3 to 4.2 seconds, which is more than 250 MB a second. The goal is at least 100 MB a second, so at most 10 seconds on a comparable computer. To measure it, put `time` before the command and run it a second time, when the build is done.

- [ ] **Step 6: Count the file a second time, without the generator**

Run: `wc -l < target/gen/events.jsonl`

Expected: `3170754`

Run:

```bash
node --input-type=module - <<'END'
import { createReadStream } from 'node:fs';
import { createInterface } from 'node:readline';
let records = 0, broken = 0, noId = 0, badEmail = 0, asText = 0;
const input = createReadStream('target/gen/events.jsonl');
for await (const line of createInterface({ input, crlfDelay: Infinity })) {
  records++;
  try {
    const record = JSON.parse(line);
    if (!('id' in record.user)) noId++;
    if (!/@.*\./.test(record.user.email)) badEmail++;
    if (typeof record.latency_ms === 'string') asText++;
  } catch {
    broken++;
  }
}
console.log(JSON.stringify({ records, broken, noId, badEmail, asText }));
END
```

Expected:

```text
{"records":3170754,"broken":1634,"noId":38178,"badEmail":12631,"asText":9469}
```

Run: `shasum -a 256 target/gen/events.jsonl`

Expected:

```text
9227c6aa81f3175e5668084699d750c07e10b3f79bdfa04e7e7ee65c087b7e04  target/gen/events.jsonl
```

- [ ] **Step 7: Delete the file**

Run: `rm target/gen/events.jsonl`

- [ ] **Step 8: Commit**

```bash
git add xtask/src/generate.rs xtask/src/generate/size.rs xtask/src/generate/output.rs xtask/tests/size.rs
git commit -m "feat: add --size to cargo xtask gen"
```

## Decisions made in this part

- `--size` is a lower bound: the file ends with the first record that reaches it. The reason: "at least 1 GB" is what the acceptance run and the large-file job need, and a record is never cut.
- A size is digits, an optional point with 1 to 9 digits, and the unit, with no space and in exactly the spelling `KB`, `MB`, `GB`, `KiB`, `MiB`, `GiB`. The reason: one clear form; a part of a byte is dropped.
- `--seed` is mixed into the state of every random stream with the last step of `splitmix64`, which turns 0 into 0. The reason: seed 0 stays the recipe without a special case.
- Oddities are the five in the table of Task 3. A `debug` level (0.1%) and a `purchase` click (0.8%) are not oddities: they are rare values of an unchanged shape.
- A broken record counts only as `broken`. The reason: its other marks cannot be seen in the file, and a schema check reports one violation for it (design spec, section 9).
- The output lines are `path:` and `bytes:`, then `records:`, `broken:` and the oddities of the data set, also when a count is 0. Data sets without oddities print no extra line.
- The default path is relative to the current folder. An existing file is replaced. After a failed write the incomplete file stays.
- One order on each line of the document. The reason: a test finds each order without a JSON parser.
- `generated_at` and `meta` (`source`, `currency`, `schema_version`) have the values of the recipe; `meta.count` is the number of orders in the file.
- Above the preview's numbers of records the same formulas go on. So from about record 49,000 of `users`, `last_seen` is before `created_at`, as the recipe computes it.
- The random streams use the low 32 bits of the index, as the recipe does.
- The fixtures hold rarer records too (`*.rare.tsv`), so that the cut of a broken line and the long notes are compared with the recipe.

## Checked

Run on the finished scratch folder:

- `cargo fmt --all --check`: no difference.
- `cargo clippy --workspace --all-targets -- -D warnings`: no warning.
- `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`: no warning.
- `cargo test --workspace`: no failure; `xtask` has 29 tests (10 unit, 9 `command.rs`, 4 `recipe.rs`, 6 `size.rs`).
- The files of Tasks 1 to 4 were put into a fresh copy of the skeleton in order; each failing run failed as written, and each passing state passed format, lint and tests.
- All 800 first records and the 27 rarer records are equal to those of the recipe. In a longer comparison, not part of the plan, 2,000,000 events, 500,000 orders, 300,000 users and 2,000,000 clicks were equal, record by record.
- The acceptance run of Task 4, with a second count in Node.
- 1 GB each of `orders`, `users` and `clickstream` took 3.0 to 3.9 seconds.

Not checked: Linux and Windows. The same bytes there follow from the `libm` crate and integer arithmetic; CI (part 5) runs the fixture tests on all three systems.
