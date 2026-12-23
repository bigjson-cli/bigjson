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
