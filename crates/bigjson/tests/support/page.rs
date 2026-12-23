//! The built page, for the tests that need it.

use bigjson::assets;

/// Set in CI, where the page is built before the tests run.
const REQUIRED: &str = "BIGJSON_REQUIRE_PAGE";

/// The page. `None`, with a note, when `web/` was not built.
///
/// # Panics
///
/// When the page is missing although it is required.
pub fn built() -> Option<String> {
    let page = assets::page(None);
    if page.is_none() {
        assert!(
            std::env::var_os(REQUIRED).is_none(),
            "{REQUIRED} is set, but web/dist is missing"
        );
        eprintln!("left out: web/dist is missing. Run `npm run build` in web/.");
    }
    page
}

/// The path of the page's script below `/assets/`.
pub fn script(page: &str) -> &str {
    let (_, rest) = page
        .split_once("src=\"/assets/")
        .expect("the page has a script");
    rest.split_once('"').expect("the attribute ends").0
}
