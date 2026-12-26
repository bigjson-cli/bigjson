//! Numbers look the same here and in the page: `web/test/texts-values.test.ts` reads the same
//! file.

use bigjson_text::format;
use serde_json::Value;

#[test]
fn numbers_are_written_as_in_the_page() {
    let rows: Vec<Value> = serde_json::from_str(include_str!("values.json")).expect("the values");
    assert!(rows.len() > 100);
    for row in rows {
        let whole = || row["value"].as_u64().expect("a whole number");
        let share = || row["value"].as_f64().expect("a number");
        let written = match row["format"].as_str().expect("a format") {
            "number" => format::number(whole()),
            "bytes" => format::bytes(whole()),
            "seconds" => format::seconds(whole()),
            "record" => format::counted(whole(), "record", "records"),
            "percent" => format::percent(share()),
            "percent0" => format::percent0(share()),
            "percent2" => format::percent2(share()),
            other => panic!("no format {other}"),
        };
        assert_eq!(row["text"], written, "{row}");
    }
}
