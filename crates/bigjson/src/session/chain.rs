//! What a view with a filter tests: the search and the stages above, and the text of the bar.

use bigjson_core::cond::{ChainError, Condition, Link, compile_chain};
use bigjson_core::limits::{STAGE_DEPTH_MAX, STAGE_TEXTS_MAX_BYTES};
use bigjson_text::stages;

use super::filter::{is_blank, trimmed};
use crate::failure::Failure;
use crate::prefs::check_length;
use crate::protocol::{BulkWhere, ErrorCode, StageFilter};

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
    /// `stage_refused`: too many stages. `filter`: too long, alone or together.
    pub fn of(text: String, within: Vec<StageFilter>) -> Result<Option<Self>, Failure> {
        check_length(&text)?;
        if within.len() > STAGE_DEPTH_MAX {
            let message = stages::chain_too_deep(STAGE_DEPTH_MAX as u64);
            return Err(Failure::said(ErrorCode::StageRefused, message));
        }
        let bytes: usize = within.iter().map(|link| link.text.len()).sum();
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
            });
        }
        Ok((!links.is_empty()).then_some(Self { links, places }))
    }

    /// Two chains with one name have the same records. A filter that has become a stage
    /// keeps its name, and with it the result of its pass.
    pub fn name(&self) -> String {
        if let [
            StageFilter {
                text,
                rest: false,
                search: false,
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
            (text, link.rest, link.search)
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
        });
        let links: Vec<_> = links.collect();
        compile_chain(&links).map_err(|ChainError { link, error }| {
            let place = self.places.get(link).map(|place| *place as u64);
            Failure::from(error).with_link(place)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(text: &str, rest: bool) -> StageFilter {
        StageFilter {
            text: text.to_owned(),
            rest,
            search: false,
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
