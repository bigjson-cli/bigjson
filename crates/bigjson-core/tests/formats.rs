//! The names of the formats.

use bigjson_core::formats::Format;

#[test]
fn formats_have_the_names_of_the_filter_language_in_its_order() {
    assert_eq!(
        Format::ALL.map(Format::name),
        [
            "email",
            "uuid",
            "date-time",
            "date",
            "ipv4",
            "url",
            "int",
            "numeric"
        ]
    );
}
