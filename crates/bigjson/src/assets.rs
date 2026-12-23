//! The UI files built from `web/`, embedded in the program.
//!
//! A debug build reads them from `web/dist` when they are asked for.

use std::borrow::Cow;

use rust_embed::RustEmbed;

use crate::protocol::Theme;

/// The result of `npm run build` in `web/`. The program can also be built
/// without it.
#[derive(RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../../web/dist"]
#[allow_missing = true]
struct Built;

/// The tag that gets the theme. It is in `web/index.html` exactly once.
const ROOT_TAG: &str = "<html lang=\"en\">";

/// `index.html` with `data-theme` set, or as it is without a theme. `None`
/// when the program was built without `web/dist`.
#[must_use]
pub fn page(theme: Option<Theme>) -> Option<String> {
    let file = Built::get("index.html")?;
    let page = String::from_utf8_lossy(&file.data).into_owned();
    let name = match theme {
        None => return Some(page),
        Some(Theme::Dark) => "dark",
        Some(Theme::Light) => "light",
    };
    let tag = format!("<html lang=\"en\" data-theme=\"{name}\">");
    Some(page.replacen(ROOT_TAG, &tag, 1))
}

/// A file by its path below `/assets/`. `None` when there is none.
#[must_use]
pub fn asset(path: &str) -> Option<Asset> {
    // A debug build looks for the path on the disk, so nothing that could lead
    // out of the folder gets that far.
    let is_plain = path.split('/').all(|part| {
        !part.is_empty() && !part.starts_with('.') && !part.contains(['\\', ':', '\0'])
    });
    if !is_plain {
        return None;
    }
    let file = Built::get(&format!("assets/{path}"))?;
    Some(Asset {
        media_type: file.metadata.mimetype().to_owned(),
        bytes: file.data,
    })
}

/// A file of the page.
#[derive(Clone, Debug)]
pub struct Asset {
    pub bytes: Cow<'static, [u8]>,
    pub media_type: String,
}
