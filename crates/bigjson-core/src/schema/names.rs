//! The names of schemas inside a schema: `$id`, and the addresses of references (Schema
//! reference, sections 3.1 and 3.2).
//!
//! The rules are written for texts, and a text cannot be kept for each name: 40,000 schemas
//! with an `$id` below one of 500 KB would take 20 GB. So a name is a chain with a link for
//! each part of its path, it goes on from the chain of the name around it, and it is compared
//! by a hash of the whole chain. The work is that of the texts that are written.

use sha2::{Digest, Sha256};

/// A link of a chain, by its place in [`Names::links`]. There are fewer than bytes in the
/// text.
type Link = u32;

/// The chain without a link.
const NOTHING: Link = 0;

/// What tells a whole name from every other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key([u8; 16]);

/// A name with its parts, so that an address can be resolved against it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Name {
    /// `https:`, or [`NOTHING`].
    scheme: Link,
    /// `https://example.com`; the same as `scheme` without a host.
    host: Link,
    /// Whether the path begins with a `/`.
    is_rooted: bool,
    /// Before the first part of the path.
    floor: Link,
    /// The path up to and with its last `/`.
    folder: Link,
    /// The whole path. What stands behind a `?` is only in the key.
    last: Link,
    key: Key,
}

impl Name {
    pub(super) fn key(&self) -> Key {
        self.key
    }
}

/// All chains.
pub(super) struct Names {
    /// The link before it, and the hash of all up to it.
    links: Vec<(Link, Key)>,
}

/// Where the scheme of an address ends: at the `:` behind it.
fn scheme_end(address: &str) -> Option<usize> {
    let is_inside = |byte: &u8| byte.is_ascii_alphanumeric() || b"+-.".contains(byte);
    let length = address.bytes().take_while(is_inside).count();
    let begins = address.starts_with(|first: char| first.is_ascii_alphabetic());
    (begins && address.as_bytes().get(length) == Some(&b':')).then_some(length)
}

impl Names {
    /// With the name of a text that has none.
    pub(super) fn new() -> (Self, Name) {
        let mut names = Self {
            links: vec![(NOTHING, Key([0; 16]))],
        };
        let none = names.finish((NOTHING, NOTHING), "", "");
        (names, none)
    }

    fn link(&mut self, before: Link, part: &str) -> Link {
        let mut hash = Sha256::new();
        hash.update(self.key(before).0);
        hash.update(part);
        let mut key = [0; 16];
        key.copy_from_slice(&hash.finalize()[..16]);
        self.links.push((before, Key(key)));
        Link::try_from(self.links.len() - 1).expect("there are fewer links than bytes")
    }

    /// The hash of a chain.
    fn key(&self, last: Link) -> Key {
        self.links[last as usize].1
    }

    /// What `address` names inside of the resource `base`. Everything from a `#` on was left
    /// out before, and it is not empty.
    pub(super) fn resolve(&mut self, base: &Name, address: &str) -> Name {
        let (address, query) = address.split_at(address.find('?').unwrap_or(address.len()));
        let (mut origin, mut rest) = ((base.scheme, base.host), address);
        // What stays of the path of the base.
        let mut folder = None;
        if let Some(end) = scheme_end(address) {
            let (scheme, behind) = address.split_at(end + 1);
            let scheme = self.link(NOTHING, scheme);
            (origin, rest) = self.host((scheme, scheme), behind);
        } else if address.starts_with("//") {
            (origin, rest) = self.host((base.scheme, base.scheme), address);
        } else if address.is_empty() {
            return self.with_query(*base, query);
        } else if !address.starts_with('/') {
            folder = Some(base.folder);
        }
        let has_host = origin.0 != origin.1;
        let is_rooted = match folder {
            Some(_) => base.is_rooted || has_host,
            None => rest.starts_with('/'),
        };
        let path = match folder {
            Some(_) => rest,
            None => rest.strip_prefix('/').unwrap_or(rest),
        };

        let mut parts: Vec<&str> = Vec::with_capacity(path.matches('/').count() + 1);
        let mut above = folder.unwrap_or(base.floor);
        let mut is_folder = false;
        for part in path.split('/') {
            is_folder = matches!(part, "." | "..");
            match part {
                "." => {}
                ".." => {
                    if parts.pop().is_none() && above != base.floor {
                        above = self.links[above as usize].0;
                    }
                }
                _ => parts.push(part),
            }
        }
        if is_folder {
            parts.push("");
        }
        if above == base.floor {
            // Nothing of the base is left in the path, and without the points the rest can
            // read in another way: `./a:b` becomes `a:b`, which has a scheme, and `.//b`
            // becomes `/b`.
            let slash = if is_rooted { "/" } else { "" };
            let path = format!("{slash}{}", parts.join("/"));
            drop(parts);
            if origin == (NOTHING, NOTHING) && scheme_end(&path).is_some() {
                return self.resolve(base, &(path + query));
            }
            return self.finish(origin, &path, query);
        }
        let place = (is_rooted, base.floor, above);
        self.path(origin, place, parts.into_iter(), query)
    }

    /// The name of a scheme and a host with a path that has no points any more.
    fn finish(&mut self, origin: (Link, Link), path: &str, query: &str) -> Name {
        let has_host = origin.0 != origin.1;
        let (origin, rest) = if has_host {
            (origin, path)
        } else {
            self.host(origin, path)
        };
        let path = rest.strip_prefix('/');
        let floor = self.link(origin.1, if path.is_some() { "/" } else { "" });
        let place = (path.is_some(), floor, floor);
        if rest.is_empty() {
            return self.path(origin, place, std::iter::empty(), query);
        }
        self.links.reserve(rest.matches('/').count() + 2);
        self.path(origin, place, path.unwrap_or(rest).split('/'), query)
    }

    /// Takes a host from the start of a text, when it begins with `//`.
    fn host<'a>(&mut self, origin: (Link, Link), text: &'a str) -> ((Link, Link), &'a str) {
        let Some(behind) = text.strip_prefix("//") else {
            return (origin, text);
        };
        let end = 2 + behind.find('/').unwrap_or(behind.len());
        let host = self.link(origin.0, &text[..end]);
        ((origin.0, host), &text[end..])
    }

    /// `place`: whether the path begins with a `/`, and the links before its first part and
    /// before `parts`.
    fn path<'a>(
        &mut self,
        (scheme, host): (Link, Link),
        (is_rooted, floor, above): (bool, Link, Link),
        parts: impl Iterator<Item = &'a str>,
        query: &str,
    ) -> Name {
        let mut last = above;
        let mut folder = above;
        for part in parts {
            folder = last;
            last = self.link(last, part);
        }
        let name = Name {
            scheme,
            host,
            is_rooted,
            floor,
            folder,
            last,
            key: self.key(last),
        };
        self.with_query(name, query)
    }

    /// `query` begins with a `?`, or it is empty.
    fn with_query(&mut self, name: Name, query: &str) -> Name {
        if query.is_empty() {
            return name;
        }
        let link = self.link(name.last, query);
        let key = self.key(link);
        Name { key, ..name }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The table of section 3.2, on texts and word for word.
    fn plain(base: &str, address: &str) -> String {
        let base = base.split('?').next().unwrap_or_default();
        let scheme = scheme_end(base).map_or("", |end| &base[..=end]);
        let behind = &base[scheme.len()..];
        let host = match behind.strip_prefix("//") {
            Some(rest) => &behind[..2 + rest.find('/').unwrap_or(rest.len())],
            None => "",
        };
        let path = &behind[host.len()..];
        if address.is_empty() {
            return base.to_owned();
        }
        if address.starts_with('?') {
            return format!("{base}{address}");
        }
        let whole = if scheme_end(address).is_some() {
            address.to_owned()
        } else if address.starts_with("//") {
            format!("{scheme}{address}")
        } else if address.starts_with('/') {
            format!("{scheme}{host}{address}")
        } else {
            let folder = match path.rfind('/') {
                Some(last) => &path[..=last],
                None if !host.is_empty() => "/",
                None => "",
            };
            // The parts of the result are known here, so they are not looked for in its text.
            let (address, query) = address.split_at(address.find('?').unwrap_or(address.len()));
            let path = without_points(&format!("{folder}{address}"));
            if scheme.is_empty() && host.is_empty() && scheme_end(&path).is_some() {
                return plain("", &(path + query));
            }
            return format!("{scheme}{host}{path}{query}");
        };
        let (whole, query) = whole.split_at(whole.find('?').unwrap_or(whole.len()));
        let scheme = scheme_end(whole).map_or("", |end| &whole[..=end]);
        let behind = &whole[scheme.len()..];
        let host = match behind.strip_prefix("//") {
            Some(rest) => &behind[..2 + rest.find('/').unwrap_or(rest.len())],
            None => "",
        };
        let path = without_points(&behind[host.len()..]);
        format!("{scheme}{host}{path}{query}")
    }

    fn without_points(path: &str) -> String {
        let (slash, path) = path
            .strip_prefix('/')
            .map_or(("", path), |path| ("/", path));
        let mut parts: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "." => {}
                ".." => {
                    parts.pop();
                }
                _ => parts.push(part),
            }
        }
        if path.ends_with("/.") || path.ends_with("/..") || path == "." || path == ".." {
            parts.push("");
        }
        format!("{slash}{}", parts.join("/"))
    }

    /// The key of what a chain of addresses leads to, each resolved against the one before,
    /// and its text.
    fn both(names: &mut Names, none: &Name, addresses: &[String]) -> (Key, String) {
        let start = (*none, String::new());
        let (name, text) = addresses.iter().fold(start, |(name, text), address| {
            let next = names.resolve(&name, address);
            (next, plain(&text, address))
        });
        (name.key(), text)
    }

    #[test]
    fn the_examples_of_the_reference() {
        let cases = [
            (
                "https://example.com/a/root.json",
                "item.json",
                "https://example.com/a/item.json",
            ),
            (
                "https://example.com/a/root.json",
                "../x/./item.json",
                "https://example.com/x/item.json",
            ),
            (
                "https://example.com",
                "item.json",
                "https://example.com/item.json",
            ),
            ("item", "item.json", "item.json"),
            ("folder/outer.json", "inner.json", "folder/inner.json"),
            ("urn:example:a", "urn:example:b", "urn:example:b"),
            ("a", "https://example.com/a/../b", "https://example.com/b"),
            (
                "https://example.com/a/b?c=/d",
                "?e/../f",
                "https://example.com/a/b?e/../f",
            ),
            (
                "https://example.com/a/b",
                "//example.org/c",
                "https://example.org/c",
            ),
            ("https://example.com/a/b", "/c", "https://example.com/c"),
            ("https://example.com/a/b/c", "..", "https://example.com/a/"),
            ("https://example.com/a/b/c", ".", "https://example.com/a/b/"),
            (
                "https://example.com/a",
                "../../../b",
                "https://example.com/b",
            ),
            ("urn:example:a", "b", "urn:b"),
            ("x", "./a:b", "a:b"),
        ];
        for (base, address, result) in cases {
            assert_eq!(plain(&plain("", base), address), result);
            let (mut names, none) = Names::new();
            let base = names.resolve(&none, base);
            let one = names.resolve(&base, address).key();
            assert_eq!(one, names.resolve(&none, result).key(), "{address}");
        }
    }

    #[test]
    fn letters_and_signs_are_told_apart() {
        let (mut names, none) = Names::new();
        let mut keys = std::collections::HashSet::new();
        let all = [
            "https://example.com/a",
            "https://EXAMPLE.com/a",
            "https://example.com/A",
            "https://example.com/%61",
            "http://example.com/a",
            "https://example.com/a?",
            "https://example.com/a/",
            "https://example.com//a",
            "https://example.com",
            "https://example.com/",
            "example.com/a",
            "/example.com/a",
            "//example.com/a",
        ];
        for one in all {
            assert!(keys.insert(names.resolve(&none, one).key()), "{one}");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1_500))]
        #[test]
        fn names_are_equal_when_their_texts_are(
            one in prop::collection::vec("(a:|b:|//|/|\\.|\\.\\.|a|b|\\?){1,7}", 1..4),
            other in prop::collection::vec("(a:|b:|//|/|\\.|\\.\\.|a|b|\\?){1,7}", 1..4),
        ) {
            let (mut names, none) = Names::new();
            let (key, text) = both(&mut names, &none, &one);
            // Against another way, and against the text itself.
            let (other_key, other_text) = both(&mut names, &none, &other);
            prop_assert_eq!(key == other_key, text == other_text, "{} {}", text, other_text);
            let is_settled = !text.is_empty() && plain("", &text) == text;
            if is_settled {
                prop_assert_eq!(names.resolve(&none, &text).key(), key, "{}", text);
            }
        }
    }
}
