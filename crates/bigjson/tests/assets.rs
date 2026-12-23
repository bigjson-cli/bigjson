//! The page that is embedded in the program.

mod support;

use bigjson::assets::{asset, page};
use bigjson::protocol::Theme;

#[test]
fn the_page_is_embedded() {
    let Some(page) = support::page::built() else {
        return;
    };
    assert_eq!(page.matches("<html lang=\"en\">").count(), 1);
}

#[test]
fn the_theme_is_written_into_the_page() {
    if support::page::built().is_none() {
        return;
    }
    for (theme, tag) in [
        (Theme::Dark, "<html lang=\"en\" data-theme=\"dark\">"),
        (Theme::Light, "<html lang=\"en\" data-theme=\"light\">"),
    ] {
        let page = page(Some(theme)).expect("the page is there");
        assert_eq!(page.matches(tag).count(), 1);
    }
}

#[test]
fn assets_have_their_type() {
    let Some(page) = support::page::built() else {
        return;
    };
    let script = asset(support::page::script(&page)).expect("the script is there");
    assert_eq!(script.media_type, "text/javascript");
    assert!(!script.bytes.is_empty());
}

#[test]
fn no_path_leads_out() {
    for path in [
        "../index.html",
        "/etc/hosts",
        "",
        ".",
        "..",
        "./../index.html",
        "..\\index.html",
        "//etc/hosts",
        "C:\\x",
        "none.js",
        "a\0b",
    ] {
        assert!(asset(path).is_none(), "{path}");
    }
}
