//! Counts of a view on a very large file.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::PATIENCE;
use super::tab::Tab;

/// The next `view.count` of a view that `fits`, and those before it are dropped. On a busy
/// machine a debug build can take longer than others wait until there is any news of it: a
/// bulk change is told in pieces, and one of them takes 15 seconds there with nothing beside it.
pub fn late_count_that(tab: &mut Tab, view: &Value, fits: impl Fn(&Value) -> bool) -> Value {
    let mut until = Instant::now() + 15 * PATIENCE;
    let is_of_view =
        |message: &Value| message["ev"] == "view.count" && message["view"] == view["id"];
    loop {
        while let Some(at) = tab.waiting.iter().position(is_of_view) {
            let count = tab.waiting.remove(at).expect("it was just there");
            if fits(&count) {
                return count;
            }
            // It goes on.
            until = Instant::now() + 15 * PATIENCE;
        }
        assert!(
            Instant::now() < until,
            "no count in time. In line: {:?}",
            tab.names()
        );
        tab.listen(Duration::from_millis(20));
    }
}
