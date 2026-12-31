//! What a view with a filter tests: the search and the stages above, and the text of the bar.

use bigjson_core::cond::{self, ChainError, Condition, Link, compile_chain};
use bigjson_core::limits::{STAGE_DEPTH_MAX, STAGE_TEXTS_MAX_BYTES};
use bigjson_core::path::{FieldPath, FieldStep};
use bigjson_text::stages;

use super::filter::{is_blank, trimmed};
use super::message::bad_request;
use crate::failure::Failure;
use crate::prefs::check_length;
use crate::protocol::{BulkWhere, ErrorCode, SearchIn, StageFilter};

/// At least one link. A search in it is not blank.
pub(crate) struct Chain {
    links: Vec<StageFilter>,
    /// Which links of `within` are in it, by their places there. The one behind them is the
    /// text of the bar.
    places: Vec<usize>,
}

impl Chain {
    /// `None` when all records are to be shown.
    ///
    /// # Errors
    ///
    /// `bad_request`: a value to search and no search. `stage_refused`: too many stages.
    /// `filter`: too long, alone or together.
    pub fn of(text: String, within: Vec<StageFilter>) -> Result<Option<Self>, Failure> {
        check_length(&text)?;
        if (within.iter()).any(|link| link.search_in.is_some() && !link.search) {
            // not a text: no page of ours asks for it
            return Err(bad_request("a filter has no `in`"));
        }
        if within.len() > STAGE_DEPTH_MAX {
            let message = stages::chain_too_deep(STAGE_DEPTH_MAX as u64);
            return Err(Failure::said(ErrorCode::StageRefused, message));
        }
        let bytes: usize = within.iter().map(bytes_of).sum();
        if bytes as u64 > STAGE_TEXTS_MAX_BYTES {
            let message = stages::FILTERS_TOO_LONG_TOGETHER.clone();
            return Err(Failure::said(ErrorCode::Filter, message));
        }
        // Blanks alone are no search: they would leave out the records without one.
        let is_link = |(_, link): &(usize, StageFilter)| !(link.search && is_blank(&link.text));
        let (places, mut links): (Vec<_>, Vec<_>) =
            within.into_iter().enumerate().filter(is_link).unzip();
        if !is_blank(&text) {
            links.push(StageFilter {
                text,
                rest: false,
                search: false,
                search_in: None,
            });
        }
        Ok((!links.is_empty()).then_some(Self { links, places }))
    }

    /// The same chain for the lists beside an object. No record of a list has a key, so a search
    /// in the value of one looks in the field of that name. The page writes that path in the same
    /// way for the view of a list, so both have one name. `None`: no search looks in a key.
    pub fn for_lists(&self) -> Option<Self> {
        let mut links = self.links.clone();
        let mut has_key = false;
        for link in &mut links {
            if let Some(SearchIn::Key(key)) = &mut link.search_in {
                let path = FieldPath(vec![FieldStep::Key(std::mem::take(key))]);
                link.search_in = Some(SearchIn::Path(path.to_string()));
                has_key = true;
            }
        }
        let places = self.places.clone();
        has_key.then_some(Self { links, places })
    }

    /// Two chains with one name have the same records. A filter that has become a stage
    /// keeps its name, and with it the result of its pass.
    pub fn name(&self) -> String {
        if let [
            StageFilter {
                text,
                rest: false,
                search: false,
                search_in: None,
            },
        ] = &self.links[..]
        {
            return format!("filter:{}", trimmed(text));
        }
        let links = self.links.iter().map(|link| {
            // Every blank of a search counts.
            let text = if link.search {
                link.text.as_str()
            } else {
                trimmed(&link.text)
            };
            (text, link.rest, link.search, &link.search_in)
        });
        let links: Vec<_> = links.collect();
        format!("stages:{}", serde_json::json!(links))
    }

    /// As the page has sent it: the text of the bar, and the stages above.
    pub fn scope(&self) -> BulkWhere {
        let (within, bar) = self.links.split_at(self.places.len());
        BulkWhere::Filter {
            text: bar
                .first()
                .map(|link| link.text.clone())
                .unwrap_or_default(),
            within: within.to_vec(),
        }
    }

    pub fn links(&self) -> impl Iterator<Item = &StageFilter> {
        self.links.iter()
    }

    /// On a thread with the stack for it.
    pub fn compile(&self) -> Result<Condition, Failure> {
        let links = self.links.iter().map(|link| Link {
            text: &link.text,
            is_rest: link.rest,
            is_search: link.search,
            search_in: link.search_in.as_ref().map(|place| match place {
                SearchIn::Path(path) => cond::SearchIn::Path(path),
                SearchIn::Key(key) => cond::SearchIn::Key(key),
            }),
        });
        let links: Vec<_> = links.collect();
        compile_chain(&links).map_err(|ChainError { link, error }| {
            let place = self.places.get(link).map(|place| *place as u64);
            Failure::from(error).with_link(place)
        })
    }
}

/// What the user has written in a link.
fn bytes_of(link: &StageFilter) -> usize {
    let place = link.search_in.as_ref().map_or("", SearchIn::text);
    link.text.len() + place.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str, rest: bool) -> StageFilter {
        StageFilter {
            text: text.to_owned(),
            rest,
            search: false,
            search_in: None,
        }
    }

    fn chain(within: &[StageFilter], text: &str) -> Chain {
        let chain = Chain::of(text.to_owned(), within.to_vec());
        chain.expect("it is short").expect("a condition")
    }

    /// A kept result is found by the name, so another chain must never have it.
    #[test]
    fn chains_with_one_name_have_the_same_links() {
        let (a, b, not_a) = (link("a", false), link("b", false), link("a", true));
        let name = |within: &[StageFilter], text: &str| chain(within, text).name();
        assert_eq!(name(&[], " a\u{feff}"), "filter:a");
        assert_eq!(name(std::slice::from_ref(&a), ""), "filter:a");
        let both = name(&[a.clone(), b.clone()], "");
        assert_eq!(name(std::slice::from_ref(&a), "\tb "), both);
        let others = [
            name(&[], "a"),
            both,
            name(std::slice::from_ref(&not_a), ""),
            name(&[not_a.clone(), b.clone()], ""),
            name(&[a.clone(), link("b", true)], ""),
            name(&[b, a.clone()], ""),
            name(&[a.clone(), a], ""),
            name(&[], r#"[["a",false],["b",false]]"#),
            name(&[link(r#"a",false],["b"#, false)], "x"),
        ];
        let different: std::collections::HashSet<_> = others.iter().collect();
        assert_eq!(different.len(), others.len(), "{others:?}");
    }

    fn search(text: &str) -> StageFilter {
        StageFilter {
            search: true,
            ..link(text, false)
        }
    }

    #[test]
    fn two_searches_have_two_names() {
        let name = |within: &[StageFilter], text: &str| chain(within, text).name();
        let names = [
            name(&[search("a")], ""),
            name(&[search("A")], ""),
            name(&[search(" a")], ""),
            name(&[search("a ")], ""),
            name(&[search("a\u{feff}")], ""),
            name(&[link("a", false)], ""),
            name(&[link("a", true)], ""),
            name(&[search("a"), link("a", false)], ""),
            name(&[link("a", false), search("a")], ""),
        ];
        let different: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(different.len(), names.len(), "{names:?}");
        assert_eq!(name(&[search("a")], " a "), names[7]);
    }

    fn search_at(place: SearchIn, text: &str) -> StageFilter {
        StageFilter {
            search_in: Some(place),
            ..search(text)
        }
    }

    #[test]
    fn a_search_in_one_value_has_its_own_name() {
        let path = |path: &str| SearchIn::Path(path.to_owned());
        let key = |key: &str| SearchIn::Key(key.to_owned());
        let name = |link: StageFilter| chain(&[link], "").name();
        let names = [
            name(search("a")),
            name(search_at(path("b"), "a")),
            name(search_at(path("c"), "a")),
            name(search_at(key("b"), "a")),
            name(search_at(path("b"), "c")),
        ];
        let different: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(different.len(), names.len(), "{names:?}");
    }

    #[test]
    fn a_key_is_a_field_of_a_list() {
        let key = |key: &str| search_at(SearchIn::Key(key.to_owned()), "a");
        let path = |path: &str| search_at(SearchIn::Path(path.to_owned()), "a");
        for (name, written) in [
            ("b", "b"),
            ("b.c", ".\"b.c\""),
            ("in", ".in"),
            ("", ".\"\""),
        ] {
            let of_lists = chain(&[link("x", true), key(name)], "y").for_lists();
            let of_lists = of_lists.expect("it has a key");
            let wanted = chain(&[link("x", true), path(written)], "y");
            assert_eq!(of_lists.name(), wanted.name());
            assert!(of_lists.compile().is_ok(), "{name}");
        }
        assert!(chain(&[path("b"), search("a")], "y").for_lists().is_none());
    }

    #[test]
    fn a_value_to_search_needs_a_search() {
        let odd = StageFilter {
            search: false,
            ..search_at(SearchIn::Path("a".to_owned()), "b")
        };
        for within in [vec![odd.clone()], vec![link("a", false), odd]] {
            let refused = Chain::of("a".to_owned(), within).err();
            let code = refused.map(|failure| failure.code());
            assert_eq!(code, Some(ErrorCode::BadRequest));
        }
    }

    #[test]
    fn a_path_counts_as_a_text() {
        let most = usize::try_from(STAGE_TEXTS_MAX_BYTES).expect("it fits");
        for place in [SearchIn::Path, SearchIn::Key] {
            let of = |bytes| {
                let link = search_at(place("a".repeat(bytes)), "b");
                Chain::of(String::new(), vec![link]).err()
            };
            assert!(of(most - 1).is_none());
            let message = stages::FILTERS_TOO_LONG_TOGETHER.to_string();
            let refused = of(most).expect("it is refused");
            assert_eq!(
                (refused.code(), refused.message().to_owned()),
                (ErrorCode::Filter, message)
            );
        }
        let wrong = chain(
            &[
                link("a", false),
                search_at(SearchIn::Path("a ==".into()), "b"),
            ],
            "",
        );
        let failure = wrong.compile().err().expect("it is no path");
        assert_eq!(
            (failure.code(), failure.link()),
            (ErrorCode::Filter, Some(1))
        );
    }

    #[test]
    fn blanks_alone_are_no_search() {
        for blank in ["", " ", "\t\n\u{feff}"] {
            let of = |text: &str| Chain::of(text.to_owned(), vec![search(blank)]);
            assert!(matches!(of(""), Ok(None)), "{blank:?}");
            let filter = of("a").expect("it is short").expect("a condition");
            assert_eq!(filter.name(), "filter:a");
        }
        // A link that is wrong has the place that the page knows.
        let wrong = chain(&[search(" "), link("a ==", false)], "b");
        let failure = wrong.compile().err().expect("it is wrong");
        assert_eq!(failure.link(), Some(1));
        let wrong = chain(&[search(" "), link("a", false)], "b ==");
        let failure = wrong.compile().err().expect("it is wrong");
        assert_eq!(failure.link(), None);
    }

    #[test]
    fn long_chains_are_refused() {
        let refused = |within: Vec<StageFilter>, text: &str| {
            let refused = Chain::of(text.to_owned(), within).err();
            refused.map(|failure| (failure.code(), failure.message().to_owned()))
        };
        assert!(matches!(Chain::of(" ".to_owned(), Vec::new()), Ok(None)));
        let links = |count: usize| vec![link("a", false); count];
        assert_eq!(refused(links(STAGE_DEPTH_MAX), "a"), None);
        let message = String::from(stages::chain_too_deep(20));
        let expected = Some((ErrorCode::StageRefused, message));
        assert_eq!(refused(links(STAGE_DEPTH_MAX + 1), ""), expected);

        let most = usize::try_from(STAGE_TEXTS_MAX_BYTES).expect("it fits");
        let long = |bytes: usize| link(&"a".repeat(bytes), false);
        assert_eq!(refused(vec![long(1), long(most - 1)], "a"), None);
        let message = stages::FILTERS_TOO_LONG_TOGETHER.to_string();
        let expected = Some((ErrorCode::Filter, message));
        assert_eq!(refused(vec![long(1), long(most)], ""), expected);
        let message = bigjson_text::filters::TOO_LONG.to_string();
        let expected = Some((ErrorCode::Filter, message));
        assert_eq!(refused(Vec::new(), &"a".repeat(most + 1)), expected);
    }
}
