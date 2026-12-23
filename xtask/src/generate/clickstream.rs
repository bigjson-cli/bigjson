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
