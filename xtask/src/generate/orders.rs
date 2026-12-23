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
