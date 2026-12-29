//! The page that is embedded in the program.

mod support;

use bigjson::assets::{asset, page};
use bigjson::protocol::Theme;
use support::server::Server;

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

/// The browser takes a font and shows a licence as what the header says, and as
/// nothing else (`nosniff`).
#[test]
fn the_program_sends_the_fonts_and_their_licences() {
    let Some(page) = support::page::built() else {
        return;
    };
    let server = Server::new();
    let cookie = server.own_cookie();
    let get = |path: &str| {
        let answer = server.get(path, &[&cookie]);
        assert_eq!(answer.status, 200, "{path}");
        answer
    };
    let style = get(linked(&page, ".css").first().expect("a style sheet")).text();
    let fonts: Vec<&str> = style
        .split("url(")
        .skip(1)
        .map(|rest| rest.split_once(')').expect("the address ends").0)
        .map(|address| address.trim_matches('"'))
        .filter(|address| address.ends_with(".woff2"))
        .collect();
    assert_eq!(fonts.len(), 3, "{fonts:?}");
    for path in fonts {
        let answer = get(path);
        assert_eq!(answer.header("content-type"), Some("font/woff2"), "{path}");
        assert!(answer.body.starts_with(b"wOF2"), "{path}");
        let policy = answer.header("content-security-policy").expect("a policy");
        assert!(policy.contains("font-src 'self';"), "{policy}");
    }
    let licences = linked(&page, ".txt");
    assert_eq!(licences.len(), 2, "{licences:?}");
    for path in licences {
        let answer = get(path);
        assert_eq!(answer.header("content-type"), Some("text/plain"), "{path}");
        assert!(answer.text().contains("SIL OPEN FONT LICENSE"), "{path}");
    }
}

/// The addresses in the `href`s of the page that end like this.
fn linked<'a>(page: &'a str, ending: &str) -> Vec<&'a str> {
    page.split("href=\"")
        .skip(1)
        .map(|rest| rest.split_once('"').expect("the attribute ends").0)
        .filter(|address| address.starts_with("/assets/") && address.ends_with(ending))
        .collect()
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
