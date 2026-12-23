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
