//! What can be made out of a text without making new words.

use bigjson_text::Text;

#[test]
fn a_long_text_is_cut_behind_a_whole_character() {
    let cut = |text: &str, most| Text::data(text).cut(most).to_string();
    assert_eq!(cut("éàü", 3), "éàü");
    assert_eq!(cut("éàü", 2), "éà…");
    assert_eq!(cut("", 0), "");
}

#[test]
fn a_terminal_gets_no_signs_around_a_name() {
    let text = Text::data("Save \u{2068}a\u{202e}.json\u{2069}?");
    // What else is in a name is for the door to look at.
    assert_eq!(text.for_terminal().as_str(), "Save a\u{202e}.json?");
}
