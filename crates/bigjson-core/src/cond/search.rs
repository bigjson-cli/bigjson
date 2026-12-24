//! Searching a text with a regular expression, so that it can be stopped.
//!
//! The crate `regex` cannot be stopped, and the time of a search grows with the
//! length of the text times the size of the compiled expression, which can be
//! hours. So `regex` only gets searches that are short whatever happens: in a
//! short text, or in a part of a long one when a match has a greatest length. The
//! others are done here, with the parts that `regex` is made of: byte by byte, so
//! that the signal can be asked at any place.

use std::sync::{Mutex, OnceLock, PoisonError};

use regex::Regex;
use regex_automata::hybrid::dfa::{Cache, Config, DFA};
use regex_automata::nfa::thompson::{self, NFA, State, WhichCaptures};
use regex_automata::util::primitives::StateID;
use regex_automata::util::syntax;
use regex_automata::{Input, MatchKind};

use super::watch::{UNITS, Watch};

/// About the memory of one state of an automaton. At each byte of the text a
/// search looks at each state once at most.
const STATE_BYTES: usize = 16;

/// So many looks at a state are one unit of work. A search with [`UNITS`] of
/// them was measured to need at most about a third of a second.
const LOOKS_IN_UNIT: usize = 4_096;

/// The lazy automaton gives up when it was emptied so often, and since then had
/// read fewer bytes than this for each of its states. `regex` does the same.
const EMPTIED_MAX: usize = 3;
const BYTES_PER_STATE_MIN: usize = 10;

/// A regular expression that is ready to search.
pub(super) struct Search {
    regex: Regex,
    source: String,
    flags: String,
    /// The most states that are looked at for one byte.
    states: usize,
    /// The most bytes of a match. `None` when there is no limit.
    longest: Option<usize>,
    /// Made for the first long search. `None` when it cannot be made.
    slow: OnceLock<Option<Slow>>,
}

impl Search {
    /// `regex` is what `source` and `flags` give.
    pub(super) fn new(regex: Regex, source: &str, flags: &str) -> Self {
        // The automaton is not kept: most are never needed.
        let (nfa, longest) = automaton(source, flags).unzip();
        let bytes = nfa.map_or(0, |nfa| nfa.memory_usage());
        Self {
            regex,
            source: source.to_owned(),
            flags: flags.to_owned(),
            states: bytes / STATE_BYTES + 1,
            longest: longest.flatten(),
            slow: OnceLock::new(),
        }
    }

    /// Whether the expression matches anywhere in the text. When the signal is
    /// set, it can say no soon.
    pub(super) fn is_match(&self, text: &str, watch: &Watch<'_>) -> bool {
        let units = self.states.saturating_mul(text.len()) / LOOKS_IN_UNIT + 1;
        if units <= UNITS {
            return watch.go_on(units) && self.regex.is_match(text);
        }
        let piece = (UNITS * LOOKS_IN_UNIT / self.states).max(1);
        if let Some(longest) = self.longest
            // The parts that are read twice must be small beside the others.
            && longest < piece / 4
        {
            return in_windows(&self.regex, text, piece, longest, watch);
        }
        let slow = || Slow::new(&self.source, &self.flags);
        match self.slow.get_or_init(slow) {
            Some(slow) => slow.is_match(text.as_bytes(), piece, watch),
            None => self.regex.is_match(text),
        }
    }
}

/// Looks for a match that begins in the first `piece` of bytes, then for one that
/// begins in the next, and so on.
///
/// `regex` gets the text up to a place that such a match cannot reach. So nothing
/// that the expression says about the character after a place, as `$` and `\b`
/// do, sees that the text was cut. A match that begins later may be wrong; it is
/// looked for again in the next piece. What stands before a piece is seen, too.
fn in_windows(regex: &Regex, text: &str, piece: usize, longest: usize, watch: &Watch<'_>) -> bool {
    let mut start = 0;
    loop {
        if !watch.go_on(UNITS) {
            return false;
        }
        let next = text.ceil_char_boundary(start + piece);
        let end = text.ceil_char_boundary(next + longest);
        let (window, is_last) = (&text[..end], end == text.len());
        // To ask where a match is costs more, so it is only asked if there is one.
        if regex.is_match_at(window, start)
            && (is_last
                || regex
                    .find_at(window, start)
                    .is_some_and(|found| found.start() < next))
        {
            return true;
        }
        if is_last {
            return false;
        }
        start = next;
    }
}

/// The automaton of an expression as `regex` makes it, and the most bytes of a
/// match.
fn automaton(source: &str, flags: &str) -> Option<(NFA, Option<usize>)> {
    let has = |flag: char| flags.contains(flag);
    let syntax = syntax::Config::new()
        .case_insensitive(has('i'))
        .multi_line(has('m'))
        .dot_matches_new_line(has('s'))
        .ignore_whitespace(has('x'));
    let config = thompson::Config::new().which_captures(WhichCaptures::None);
    let parsed = syntax::parse_with(source, &syntax).ok()?;
    let nfa = NFA::compiler().configure(config).build_from_hir(&parsed);
    Some((nfa.ok()?, parsed.properties().maximum_len()))
}

/// What a way to search came to.
#[derive(Debug, PartialEq)]
enum Outcome {
    Match,
    NoMatch,
    /// This way cannot tell, or not fast enough.
    GaveUp,
    Stopped,
}

struct Slow {
    nfa: NFA,
    /// Makes the states of a deterministic automaton when they are needed. That
    /// is fast for most expressions, and hopeless for some.
    dfa: Option<DFA>,
    /// The states that earlier searches made. One for each thread that searches
    /// at the same time.
    caches: Mutex<Vec<Cache>>,
}

impl Slow {
    fn new(source: &str, flags: &str) -> Option<Self> {
        let (nfa, _) = automaton(source, flags)?;
        let config = Config::new()
            .match_kind(MatchKind::LeftmostFirst)
            // For `\b` it then gives up at the first byte that is not ASCII.
            .unicode_word_boundary(true)
            .minimum_cache_clear_count(Some(EMPTIED_MAX))
            .minimum_bytes_per_state(Some(BYTES_PER_STATE_MIN));
        // It fails when a few states would already be too large.
        let dfa = DFA::builder().configure(config).build_from_nfa(nfa.clone());
        Some(Self {
            nfa,
            dfa: dfa.ok(),
            caches: Mutex::default(),
        })
    }

    /// The signal is asked after each `piece` of the text, and more often when
    /// that is not enough.
    fn is_match(&self, text: &[u8], piece: usize, watch: &Watch<'_>) -> bool {
        let caches = || self.caches.lock().unwrap_or_else(PoisonError::into_inner);
        let mut outcome = Outcome::GaveUp;
        if let Some(dfa) = &self.dfa {
            let cache = caches().pop();
            let mut cache = cache.unwrap_or_else(|| dfa.create_cache());
            outcome = with_dfa(dfa, &mut cache, text, piece, watch);
            caches().push(cache);
        }
        if outcome == Outcome::GaveUp {
            outcome = with_nfa(&self.nfa, text, watch);
        }
        outcome == Outcome::Match
    }
}

fn with_dfa(dfa: &DFA, cache: &mut Cache, text: &[u8], piece: usize, watch: &Watch<'_>) -> Outcome {
    let Ok(mut state) = dfa.start_state_forward(cache, &Input::new(text)) else {
        return Outcome::GaveUp;
    };
    let mut at = 0;
    cache.search_start(at);
    let outcome = 'text: {
        for part in text.chunks(piece) {
            if !watch.go_on(UNITS) {
                break 'text Outcome::Stopped;
            }
            for &byte in part {
                let mut next = dfa.next_state_untagged(cache, state, byte);
                if next.is_unknown() {
                    let Ok(made) = dfa.next_state(cache, state, byte) else {
                        break 'text Outcome::GaveUp;
                    };
                    next = made;
                }
                state = next;
                if state.is_tagged() {
                    if state.is_match() {
                        break 'text Outcome::Match;
                    } else if state.is_dead() {
                        break 'text Outcome::NoMatch;
                    } else if state.is_quit() {
                        break 'text Outcome::GaveUp;
                    }
                }
            }
            at += part.len();
            cache.search_update(at);
        }
        // A match is told one byte late.
        match dfa.next_eoi_state(cache, state) {
            Ok(end) if end.is_match() => Outcome::Match,
            Ok(_) => Outcome::NoMatch,
            Err(_) => Outcome::GaveUp,
        }
    };
    cache.search_finish(at);
    outcome
}

/// Goes through the text with all states at once that a match could be in.
/// Slow, and it always comes to an end.
fn with_nfa(nfa: &NFA, text: &[u8], watch: &Watch<'_>) -> Outcome {
    let mut now = States::new(nfa);
    let mut next = States::new(nfa);
    if now.add(nfa, nfa.start_anchored(), text, 0) {
        return Outcome::Match;
    }
    for (at, &byte) in text.iter().enumerate() {
        for &state in &now.reading {
            let found = match nfa.state(state) {
                State::ByteRange { trans } if trans.matches_byte(byte) => Some(trans.next),
                State::Sparse(sparse) => sparse.matches_byte(byte),
                State::Dense(dense) => dense.matches_byte(byte),
                _ => None,
            };
            if found.is_some_and(|found| next.add(nfa, found, text, at + 1)) {
                return Outcome::Match;
            }
        }
        // A match can begin at each place, unless there is a `^` for the text.
        if !nfa.is_always_start_anchored() {
            if next.add(nfa, nfa.start_anchored(), text, at + 1) {
                return Outcome::Match;
            }
        } else if next.reading.is_empty() {
            return Outcome::NoMatch;
        }
        now.looks += now.reading.len();
        now.reading.clear();
        std::mem::swap(&mut now, &mut next);
        let looks = now.looks + next.looks;
        if looks >= LOOKS_IN_UNIT {
            (now.looks, next.looks) = (0, 0);
            if !watch.go_on(looks / LOOKS_IN_UNIT) {
                return Outcome::Stopped;
            }
        }
    }
    Outcome::NoMatch
}

/// The states at one place of the text.
struct States {
    /// Those that read a byte, each once.
    reading: Vec<StateID>,
    /// For each state the last place where it was added, plus one.
    added: Vec<usize>,
    /// Those that are still to be followed.
    open: Vec<StateID>,
    /// How many states were looked at.
    looks: usize,
}

impl States {
    fn new(nfa: &NFA) -> Self {
        Self {
            reading: Vec::new(),
            added: vec![0; nfa.states().len()],
            open: Vec::new(),
            looks: 0,
        }
    }

    /// Adds a state, and all that it leads to without reading a byte. Says
    /// whether one of them is the end of a match.
    fn add(&mut self, nfa: &NFA, state: StateID, text: &[u8], at: usize) -> bool {
        self.open.push(state);
        while let Some(state) = self.open.pop() {
            self.looks += 1;
            let added = &mut self.added[state.as_usize()];
            if std::mem::replace(added, at + 1) == at + 1 {
                continue;
            }
            match nfa.state(state) {
                State::ByteRange { .. } | State::Sparse(_) | State::Dense(_) => {
                    self.reading.push(state);
                }
                State::Look { look, next } => {
                    if nfa.look_matcher().matches(*look, text, at) {
                        self.open.push(*next);
                    }
                }
                State::Union { alternates } => self.open.extend(alternates.iter()),
                State::BinaryUnion { alt1, alt2 } => self.open.extend([*alt1, *alt2]),
                State::Capture { next, .. } => self.open.push(*next),
                State::Fail => {}
                State::Match { .. } => return true,
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use proptest::prelude::*;
    use proptest::sample::select;

    use super::super::pattern::Pattern;
    use super::super::watch::ASKED;
    use super::*;
    use crate::cancel::Cancel;

    /// All ways to search say the same as `regex`. `None` when the expression
    /// does not compile, and otherwise whether the lazy automaton could tell.
    fn check(source: &str, flags: &str, text: &str) -> Option<bool> {
        let pattern = Pattern::new(source, flags).ok()?;
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        let slow = Slow::new(source, flags).expect("it compiles");
        let expected = pattern.search.regex.is_match(text);
        let shown = format!("/{source}/{flags} on {text:?}");
        let outcome = if expected {
            Outcome::Match
        } else {
            Outcome::NoMatch
        };
        assert_eq!(
            with_nfa(&slow.nfa, text.as_bytes(), &watch),
            outcome,
            "{shown}"
        );
        for piece in [1, 3, 1_000] {
            assert_eq!(
                slow.is_match(text.as_bytes(), piece, &watch),
                expected,
                "{shown}"
            );
        }
        if let Some(longest) = pattern.search.longest {
            for piece in [1, 2, 5] {
                let found = in_windows(&pattern.search.regex, text, piece, longest, &watch);
                assert_eq!(found, expected, "{shown} in pieces of {piece}");
            }
        }
        let dfa = slow.dfa.as_ref().expect("it is small");
        let found = with_dfa(dfa, &mut dfa.create_cache(), text.as_bytes(), 2, &watch);
        assert!(
            found == outcome || found == Outcome::GaveUp,
            "{shown}: {found:?}"
        );
        Some(found == outcome)
    }

    #[test]
    fn the_fixed_expressions_equal_the_crate() {
        let texts = [
            "", "a", "é", "aé b", "a\nb", "\n", "a\n", "\r\n", "AB", "ſk", "K", "ab12", "12",
            "漢😀", "_-_",
        ];
        for source in [
            "",
            "a",
            "^",
            "$",
            "^$",
            r"\b",
            r"\B",
            r"\bé\b",
            r"\b{start}",
            r"\b{end-half}",
            r"\A",
            r"\z",
            "^a",
            "a$",
            "^.$",
            r"^\d+$",
            r"\w",
            r"\W",
            r"\pL",
            "[^a]",
            "a|",
            "(a|b)*c?$",
            "(?i)k",
            "a.b",
            "(?m)^b",
            "(?s).$",
            "(?R)a$",
            r"(?-u:\b)a",
            "[a-z]{2}",
            "(a?){3}b",
            r"\x{e9}",
            ".{2}",
        ] {
            for flags in ["", "i", "m", "s", "x", "imsx"] {
                for text in texts {
                    assert!(check(source, flags, text).is_some(), "{source}");
                }
            }
        }
        // Only for this it needs the other way.
        assert_eq!(check(r"\bb", "", "a b"), Some(true));
        assert_eq!(check(r"\bb", "", "é b"), Some(false));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(5_000))]

        #[test]
        fn every_way_to_search_equals_the_crate(
            source in prop::collection::vec(select(&[
                "a", "b", "é", "k", ".", "[a-c]", "[^a]", r"\w", r"\W", r"\d", r"\s", r"\b", r"\B", "^", "$",
                r"\z", r"\pL", "(", ")", "(?:", ")", "|", "*", "+", "?", "??", "{2}", "{0,3}", "{2,}", "(?i)", "(?m)",
            ][..]), 0..9),
            flags in select(&["", "i", "m", "s", "ms"][..]),
            text in prop::collection::vec(
                select(&["a", "b", "c", "é", "K", "\u{212a}", "1", " ", "\n", "\r", "_", "😀"][..]), 0..12),
        ) {
            check(&source.concat(), flags, &text.concat());
        }
    }

    /// The signal is set before, and a search that nobody asks needs hours here.
    #[test]
    fn a_search_can_be_stopped() {
        for source in [
            "[a-m].{1000}[0-9]",
            "(?:(?:a{0,20}){0,20}){0,200}[^ -~]",
            r"(?:\b[a-m]?){20000}[^ -~]",
            // In windows.
            "[a-m].{20}[0-9]",
        ] {
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let pattern = Pattern::new(source, "").expect("it compiles");
                let cancel = Cancel::new();
                cancel.cancel();
                let watch = Watch::new(&cancel);
                let text = "abcdefgh ijklm".repeat(1 << 20);
                let found = pattern.search.is_match(&text, &watch);
                // Also when the lazy automaton has given up already.
                let slow = Slow::new(source, "").expect("it compiles");
                let outcome = with_nfa(&slow.nfa, text.as_bytes(), &watch);
                let _ = sender.send((found, outcome));
            });
            let found = receiver.recv_timeout(Duration::from_secs(20));
            assert_eq!(found, Ok((false, Outcome::Stopped)), "{source}");
        }
    }

    #[test]
    fn windows_ask_the_signal() {
        let regex = Regex::new("b").expect("it is valid");
        let cancel = Cancel::new();
        let found = |watch: &Watch<'_>| in_windows(&regex, "aaaaaaab", 1, 1, watch);
        assert!(found(&Watch::new(&cancel)));
        cancel.cancel();
        assert!(!found(&Watch::new(&cancel)), "it goes on");
    }

    /// Many short searches are as much work as a long one.
    #[test]
    fn a_search_counts_the_size_of_its_expression() {
        let cancel = Cancel::new();
        let asked = |source: &str, text: &str| {
            let pattern = Pattern::new(source, "").expect("it compiles");
            let watch = Watch::new(&cancel);
            let before = ASKED.get();
            for _ in 0..100 {
                assert!(!pattern.search.is_match(text, &watch));
            }
            ASKED.get() - before
        };
        assert_eq!(asked("[0-9]", "abc"), 0);
        assert!(asked("(?:[ab]?){20000}[^ -~]", "abab") > 0);
    }
}
