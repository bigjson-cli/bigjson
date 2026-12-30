//! Searching a text with a regular expression, so that it can be stopped.
//!
//! The crate `regex` cannot be stopped, and the time of a search grows with the
//! length of the text times the size of the compiled expression, which can be
//! hours. So `regex` only gets searches that are short whatever happens: in a
//! short text, or in a part of a long one that no match can go beyond. The others
//! are done here, with the parts that `regex` is made of: byte by byte, so that
//! the signal can be asked at any place.
//!
//! `regex` gives no match that begins or ends in the middle of a character. An
//! expression such as `(?-u:\B)` can be true there. For these `Regex::is_match`
//! takes time for the square of the length, and it overlooks matches that
//! `Regex::find` finds. So they are only searched for here, and what `find` says
//! is right.

use std::sync::{Mutex, OnceLock, PoisonError};

use regex::Regex;
use regex_automata::hybrid::dfa::{Cache, Config, DFA};
use regex_automata::nfa::thompson::{self, NFA, State, WhichCaptures};
use regex_automata::util::prefilter::Prefilter;
use regex_automata::util::primitives::StateID;
use regex_automata::util::syntax;
use regex_automata::{Input, MatchKind, Span};

use super::watch::{UNITS, Watch};
use crate::cancel::Cancel;

/// About the memory of one state of an automaton. At each byte of the text a
/// search looks at each state once at most.
const STATE_BYTES: usize = 16;

/// So many looks at a state are one unit of work. A search with [`UNITS`] of
/// them was measured to need at most about a tenth of a second.
const LOOKS_IN_UNIT: usize = 1_024;

/// The lazy automaton gives up when it was emptied so often, and since then had
/// read fewer bytes than this for each of its states. `regex` does the same.
const EMPTIED_MAX: usize = 3;
const BYTES_PER_STATE_MIN: usize = 10;

/// A regular expression that is ready to search.
pub(crate) struct Search {
    regex: Regex,
    source: String,
    flags: String,
    /// Made for the first search, so that an editor that only compiles an
    /// expression need not wait. `None` when it cannot be made.
    facts: OnceLock<Option<Facts>>,
    /// Made for the first search that needs it.
    slow: OnceLock<Option<Slow>>,
}

/// What decides how to search.
struct Facts {
    /// The most states that are looked at for one byte.
    states: usize,
    /// Whether it can match in the middle of a character.
    splits: bool,
    /// The most bytes of a match. `None` when there is no limit.
    longest: Option<usize>,
    /// The ASCII characters that are in no match.
    apart: Option<Box<[bool; 256]>>,
    /// Finds the places where a match can begin, by the texts that it can begin
    /// with.
    begins: Option<Prefilter>,
}

impl Search {
    /// `regex` is what `source` and `flags` give.
    pub(super) fn new(regex: Regex, source: &str, flags: &str) -> Self {
        Self {
            regex,
            source: source.to_owned(),
            flags: flags.to_owned(),
            facts: OnceLock::new(),
            slow: OnceLock::new(),
        }
    }

    fn facts(&self, watch: &Watch<'_>) -> Option<&Facts> {
        let make = || Facts::new(&self.source, &self.flags);
        if self.facts.get().is_none() && !watch.go_on(UNITS) {
            return None;
        }
        self.facts.get_or_init(make).as_ref()
    }

    fn slow(&self) -> Option<&Slow> {
        let make = || Slow::new(&self.source, &self.flags);
        self.slow.get_or_init(make).as_ref()
    }

    /// Whether the expression matches anywhere in the text. When the signal is
    /// set, it can say no soon.
    pub(crate) fn is_match(&self, text: &str, watch: &Watch<'_>) -> bool {
        // The automaton is made of an expression that compiles, so there are
        // facts unless the signal is set.
        let Some(facts) = self.facts(watch) else {
            return false;
        };
        if facts.splits {
            let slow = self.slow();
            return slow
                .is_some_and(|slow| with_nfa(&slow.nfa, None, text, 0, watch) == Outcome::Match);
        }
        let units = facts.states.saturating_mul(text.len()) / LOOKS_IN_UNIT + 1;
        if units <= UNITS {
            return watch.go_on(units) && self.regex.is_match(text);
        }
        let piece = (UNITS * LOOKS_IN_UNIT / facts.states).max(1);
        let Some(start) = facts.begin(text, 0) else {
            return false;
        };
        let outcome = in_windows(&self.regex, facts, text, start, piece, watch);
        let outcome = outcome.unwrap_or_else(|rest| {
            let slow = self.slow().expect("there are facts, so it can be made");
            slow.search(facts, text, rest, piece, watch)
        });
        outcome == Outcome::Match
    }
}

impl Facts {
    fn new(source: &str, flags: &str) -> Option<Self> {
        let Automaton {
            nfa,
            longest,
            begins,
        } = Automaton::new(source, flags)?;
        // What an empty match in the middle of a character depends on is the same
        // in each one of the same length.
        let mut states = States::new(&nfa);
        let splits = ["é", "漢", "😀"].iter().any(|text| {
            states.added.fill(0);
            (1..text.len()).any(|at| states.add(&nfa, nfa.start_anchored(), text.as_bytes(), at))
        });
        Some(Self {
            states: nfa.memory_usage() / STATE_BYTES + 1,
            splits,
            longest,
            apart: apart(&nfa),
            begins,
        })
    }

    /// The first place from `from` on where a match can begin.
    fn begin(&self, text: &str, from: usize) -> Option<usize> {
        match &self.begins {
            Some(begins) => {
                let found = begins.find(text.as_bytes(), Span::from(from..text.len()));
                found.map(|found| text.floor_char_boundary(found.start).max(from))
            }
            None => Some(from),
        }
    }
}

/// The ASCII characters that no state reads, but for the one that goes to where a
/// match begins. `None` when there are none.
fn apart(nfa: &NFA) -> Option<Box<[bool; 256]>> {
    let mut apart = Box::new([false; 256]);
    apart[..128].fill(true);
    let mut seen = vec![false; nfa.states().len()];
    let mut open = vec![nfa.start_anchored()];
    while let Some(id) = open.pop() {
        if std::mem::replace(&mut seen[id.as_usize()], true) {
            continue;
        }
        match nfa.state(id) {
            State::ByteRange { trans } => {
                apart[usize::from(trans.start)..=usize::from(trans.end)].fill(false);
                open.push(trans.next);
            }
            State::Sparse(sparse) => {
                for trans in &sparse.transitions {
                    apart[usize::from(trans.start)..=usize::from(trans.end)].fill(false);
                    open.push(trans.next);
                }
            }
            State::Dense(dense) => {
                for byte in 0..=u8::MAX {
                    if let Some(next) = dense.matches_byte(byte) {
                        apart[usize::from(byte)] = false;
                        open.push(next);
                    }
                }
            }
            State::Look { next, .. } | State::Capture { next, .. } => open.push(*next),
            State::Union { alternates } => open.extend(alternates.iter()),
            State::BinaryUnion { alt1, alt2 } => open.extend([*alt1, *alt2]),
            State::Fail | State::Match { .. } => {}
        }
    }
    apart.contains(&true).then_some(apart)
}

/// Looks for a match that begins in the first `piece` of bytes or so, then for one
/// that begins in the next, and so on. `Err` when there is no good place to end a
/// piece: from there on another way is needed.
///
/// `regex` gets the text up to a place that such a match cannot reach. So nothing
/// that the expression says about the character after a place, as `$` and `\b`
/// do, sees that the text was cut. A match that begins later may be wrong; it is
/// looked for again in the next piece. What stands before a piece is seen, too.
fn in_windows(
    regex: &Regex,
    facts: &Facts,
    text: &str,
    mut start: usize,
    piece: usize,
    watch: &Watch<'_>,
) -> Result<Outcome, usize> {
    // The parts that are read twice must be small beside the others.
    let longest = facts.longest.filter(|&longest| longest <= piece / 4);
    loop {
        if !watch.go_on(UNITS) {
            return Ok(Outcome::Stopped);
        }
        let (next, end) = if text.len() - start <= piece {
            (text.len(), text.len())
        } else if let Some(longest) = longest {
            let next = text.ceil_char_boundary(start + piece);
            (next, text.ceil_char_boundary(next + longest))
        } else if let Some(apart) = &facts.apart {
            // No match goes over such a character, but one can end before it and
            // look at it.
            let from = start + piece / 2;
            let ends = &text.as_bytes()[from..=start + piece];
            let Some(at) = ends.iter().position(|&byte| apart[usize::from(byte)]) else {
                return Err(start);
            };
            (from + at + 1, from + at + 1)
        } else {
            return Err(start);
        };
        let (window, is_last) = (&text[..end], end == text.len());
        // To ask where a match is costs more, so it is only asked if there is one.
        if regex.is_match_at(window, start)
            && (is_last
                || regex
                    .find_at(window, start)
                    .is_some_and(|found| found.start() < next))
        {
            return Ok(Outcome::Match);
        }
        if is_last || next >= text.len() {
            return Ok(Outcome::NoMatch);
        }
        start = next;
    }
}

/// What `regex` makes of an expression.
struct Automaton {
    nfa: NFA,
    /// As in [`Facts`].
    longest: Option<usize>,
    begins: Option<Prefilter>,
}

impl Automaton {
    fn new(source: &str, flags: &str) -> Option<Self> {
        let has = |flag: char| flags.contains(flag);
        let syntax = syntax::Config::new()
            .case_insensitive(has('i'))
            .multi_line(has('m'))
            .dot_matches_new_line(has('s'))
            .ignore_whitespace(has('x'));
        let config = thompson::Config::new().which_captures(WhichCaptures::None);
        let parsed = syntax::parse_with(source, &syntax).ok()?;
        let nfa = NFA::compiler().configure(config).build_from_hir(&parsed);
        Some(Self {
            nfa: nfa.ok()?,
            longest: parsed.properties().maximum_len(),
            begins: Prefilter::from_hir_prefix(MatchKind::LeftmostFirst, &parsed),
        })
    }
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

/// The ways for texts that cannot be cut.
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
        let nfa = Automaton::new(source, flags)?.nfa;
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

    /// One that no other thread uses, with what is left of earlier searches.
    fn take_cache(&self, dfa: &DFA) -> Cache {
        let cache = self
            .caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop();
        cache.unwrap_or_else(|| dfa.create_cache())
    }

    fn give_back(&self, cache: Cache) {
        let mut caches = self.caches.lock().unwrap_or_else(PoisonError::into_inner);
        caches.push(cache);
    }

    /// Looks for a match that begins at `start` or later. Not for an expression
    /// that [`splits`](Facts::splits) characters.
    fn search(
        &self,
        facts: &Facts,
        text: &str,
        start: usize,
        piece: usize,
        watch: &Watch<'_>,
    ) -> Outcome {
        let mut outcome = Outcome::GaveUp;
        if let Some(dfa) = &self.dfa {
            let mut cache = self.take_cache(dfa);
            outcome = with_dfa(dfa, &mut cache, text, start, piece, watch);
            self.give_back(cache);
        }
        if outcome == Outcome::GaveUp {
            outcome = with_nfa(&self.nfa, Some(facts), text, start, watch);
        }
        outcome
    }
}

/// The signal is asked after each `piece` of the text.
fn with_dfa(
    dfa: &DFA,
    cache: &mut Cache,
    text: &str,
    start: usize,
    piece: usize,
    watch: &Watch<'_>,
) -> Outcome {
    let input = Input::new(text).range(start..);
    let Ok(mut state) = dfa.start_state_forward(cache, &input) else {
        return Outcome::GaveUp;
    };
    let mut at = start;
    cache.search_start(at);
    let outcome = 'text: {
        for part in text.as_bytes()[start..].chunks(piece) {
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

/// The searches in one record of a schema check. They have an allowance together, and the same
/// ones take the same work each time, whatever was searched before.
///
/// Most records take little. For them the most that a search can take is counted, and `regex`
/// does it. When that is much together, the work is counted as it is done from then on: in an
/// automaton that forgets at the first search what other records have left in it.
pub(crate) struct Searches<'a> {
    watch: Watch<'a>,
    /// What is left for searches that are counted by the most that they can take.
    quick: usize,
    caches: Vec<Used<'a>>,
}

/// The cache of one expression in a record.
struct Used<'a> {
    of: &'a Search,
    cache: Cache,
    /// The most bytes that were in it. It can be emptied meanwhile and still holds its room.
    most_bytes: usize,
}

/// A larger cache is not kept for the next record: there can be one for each expression and
/// each thread.
const CACHE_KEPT_MAX_BYTES: usize = 256 * 1_024;

/// So many units at most are counted by the most that a search can take.
const QUICK_UNITS: usize = 16 * UNITS;

impl<'a> Searches<'a> {
    pub(crate) fn new(cancel: &'a Cancel, units: u64) -> Self {
        Self {
            watch: Watch::limited(cancel, units),
            quick: QUICK_UNITS,
            caches: Vec::new(),
        }
    }

    /// The units that are left.
    pub(crate) fn units_left(&self) -> u64 {
        self.watch.units_left()
    }

    /// Whether the expression matches anywhere in the text. `None` when the allowance is used
    /// up or the signal is set.
    pub(crate) fn is_match(&mut self, search: &'a Search, text: &str) -> Option<bool> {
        if search.facts.get().is_none() && self.watch.cancel().is_cancelled() {
            return None;
        }
        // Made once for all records, so it counts for none.
        let make = || Facts::new(&search.source, &search.flags);
        let facts = search.facts.get_or_init(make).as_ref()?;
        let most = facts.states.saturating_mul(text.len()) / LOOKS_IN_UNIT + 1;
        if !facts.splits && most <= self.quick.min(UNITS) {
            self.quick -= most;
            return self.watch.go_on(most).then(|| search.regex.is_match(text));
        }
        match self.counted(search, facts, text) {
            Outcome::Match => Some(true),
            Outcome::NoMatch => Some(false),
            Outcome::GaveUp | Outcome::Stopped => None,
        }
    }

    fn counted(&mut self, search: &'a Search, facts: &Facts, text: &str) -> Outcome {
        if !self.watch.go_on(text.len() / LOOKS_IN_UNIT + 1) {
            return Outcome::Stopped;
        }
        let Some(slow) = search.slow() else {
            return Outcome::GaveUp;
        };
        let start = if facts.splits {
            0
        } else {
            match facts.begin(text, 0) {
                Some(start) => start,
                None => return Outcome::NoMatch,
            }
        };
        if let Some(dfa) = slow.dfa.as_ref().filter(|_| !facts.splits) {
            let known = self
                .caches
                .iter()
                .position(|used| std::ptr::eq(used.of, search));
            let at = known.unwrap_or_else(|| {
                let mut cache = slow.take_cache(dfa);
                dfa.reset_cache(&mut cache);
                let most_bytes = cache.memory_usage();
                self.caches.push(Used {
                    of: search,
                    cache,
                    most_bytes,
                });
                self.caches.len() - 1
            });
            let used = &mut self.caches[at];
            let states = facts.states;
            let outcome = with_counted_dfa(dfa, used, text, start, states, &self.watch);
            if outcome != Outcome::GaveUp {
                return outcome;
            }
        }
        // It makes a list of all states before it begins.
        if !self
            .watch
            .go_on(slow.nfa.states().len() / LOOKS_IN_UNIT + 1)
        {
            return Outcome::Stopped;
        }
        let facts = (!facts.splits).then_some(facts);
        with_nfa(&slow.nfa, facts, text, start, &self.watch)
    }
}

impl Drop for Searches<'_> {
    fn drop(&mut self) {
        for used in self.caches.drain(..) {
            let is_small = used.most_bytes < CACHE_KEPT_MAX_BYTES;
            if let Some(slow) = used.of.slow().filter(|_| is_small) {
                slow.give_back(used.cache);
            }
        }
    }
}

/// As [`with_dfa`], and counts what is done: a look for each byte, and for each state that has
/// to be made as many as the expression has states.
fn with_counted_dfa(
    dfa: &DFA,
    used: &mut Used<'_>,
    text: &str,
    start: usize,
    states: usize,
    watch: &Watch<'_>,
) -> Outcome {
    let Used {
        cache, most_bytes, ..
    } = used;
    let made = states / LOOKS_IN_UNIT + 1;
    let input = Input::new(text).range(start..);
    let Ok(mut state) = dfa.start_state_forward(cache, &input) else {
        return Outcome::GaveUp;
    };
    let mut at = start;
    cache.search_start(at);
    let outcome = 'text: {
        for part in text.as_bytes()[start..].chunks(LOOKS_IN_UNIT) {
            if !watch.go_on(1) {
                break 'text Outcome::Stopped;
            }
            for &byte in part {
                let mut next = dfa.next_state_untagged(cache, state, byte);
                if next.is_unknown() {
                    if !watch.go_on(made) {
                        break 'text Outcome::Stopped;
                    }
                    let Ok(new) = dfa.next_state(cache, state, byte) else {
                        break 'text Outcome::GaveUp;
                    };
                    next = new;
                    *most_bytes = cache.memory_usage().max(*most_bytes);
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
/// Slow, and it always comes to an end. `facts` let it leave out places where no
/// match begins.
fn with_nfa(
    nfa: &NFA,
    facts: Option<&Facts>,
    text: &str,
    start: usize,
    watch: &Watch<'_>,
) -> Outcome {
    let bytes = text.as_bytes();
    let mut now = States::new(nfa);
    let mut next = States::new(nfa);
    let mut at = start;
    // A match can begin at each place, unless there is a `^` for the text.
    let mut is_match = now.add(nfa, nfa.start_anchored(), bytes, at);
    loop {
        if is_match && text.is_char_boundary(at) {
            return Outcome::Match;
        }
        let Some(&byte) = bytes.get(at) else {
            return Outcome::NoMatch;
        };
        at += 1;
        is_match = false;
        for &state in &now.reading {
            let found = match nfa.state(state) {
                State::ByteRange { trans } if trans.matches_byte(byte) => Some(trans.next),
                State::Sparse(sparse) => sparse.matches_byte(byte),
                State::Dense(dense) => dense.matches_byte(byte),
                _ => None,
            };
            if let Some(found) = found {
                is_match |= next.add(nfa, found, bytes, at);
            }
        }
        now.looks += now.reading.len();
        now.reading.clear();
        if nfa.is_always_start_anchored() {
            if next.reading.is_empty() && !is_match {
                return Outcome::NoMatch;
            }
        } else {
            if next.reading.is_empty() && !is_match && text.is_char_boundary(at) {
                // No match has begun, so the next one can be looked for.
                match facts.map_or(Some(at), |facts| facts.begin(text, at)) {
                    Some(begin) => at = begin,
                    None => return Outcome::NoMatch,
                }
            }
            is_match |= next.add(nfa, nfa.start_anchored(), bytes, at);
        }
        std::mem::swap(&mut now, &mut next);
        let looks = now.looks + next.looks;
        if looks >= LOOKS_IN_UNIT {
            (now.looks, next.looks) = (0, 0);
            if !watch.go_on(looks / LOOKS_IN_UNIT) {
                return Outcome::Stopped;
            }
        }
    }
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
        let mut is_match = false;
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
                State::Match { .. } => is_match = true,
            }
        }
        is_match
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use proptest::sample::select;

    use super::super::pattern::Pattern;
    use super::super::watch::{ASKED, SET_AFTER};
    use super::*;

    /// All ways to search say the same as `regex`, and the search itself does.
    /// Says whether the lazy automaton could tell. `None` when the expression
    /// does not compile.
    fn check(source: &str, flags: &str, text: &str) -> Option<bool> {
        let pattern = Pattern::new(source, flags).ok()?;
        let (search, cancel) = (&pattern.search, Cancel::new());
        let watch = Watch::new(&cancel);
        let (facts, slow) = (search.facts(&watch)?, search.slow()?);
        let shown = format!("/{source}/{flags} on {text:?}");
        let expected = search.regex.find(text).is_some();
        let outcome = if expected {
            Outcome::Match
        } else {
            Outcome::NoMatch
        };
        assert_eq!(search.is_match(text, &watch), expected, "{shown}");
        for quick in [QUICK_UNITS, 0] {
            let mut searches = Searches::new(&cancel, 1 << 30);
            searches.quick = quick;
            for _ in 0..2 {
                let found = searches.is_match(search, text);
                assert_eq!(found, Some(expected), "{shown}: counted, {quick}");
            }
        }
        let found = with_nfa(&slow.nfa, None, text, 0, &watch);
        assert_eq!(found, outcome, "{shown}: all states");
        if facts.splits {
            return Some(true);
        }
        assert_eq!(search.regex.is_match(text), expected, "{shown}: the crate");
        let Some(start) = facts.begin(text, 0) else {
            assert!(!expected, "{shown}: no beginning");
            return Some(true);
        };
        let found = with_nfa(&slow.nfa, Some(facts), text, start, &watch);
        assert_eq!(found, outcome, "{shown}: all states, with leaps");
        for piece in [1, 2, 3, 5, 8, 20] {
            let found = in_windows(&search.regex, facts, text, start, piece, &watch);
            let found = found.unwrap_or_else(|rest| slow.search(facts, text, rest, piece, &watch));
            assert_eq!(found, outcome, "{shown}: windows of {piece}");
        }
        let dfa = slow.dfa.as_ref().expect("it is small");
        let found = with_dfa(dfa, &mut dfa.create_cache(), text, start, 2, &watch);
        assert!(
            found == outcome || found == Outcome::GaveUp,
            "{shown}: {found:?}"
        );
        Some(found == outcome)
    }

    #[test]
    fn the_fixed_expressions_equal_the_crate() {
        let texts = [
            "", "a", "é", "aé b", "aéa", "xéy", "éa", "a\nb", "\n", "a\n", "\r\n", "AB", "ſk", "K",
            "ab12", "12", "漢😀", "_-_", "a b,c", "xx y",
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
            r"x\w*$",
            r"\w+$",
            r"a\w*\b",
            r"(?-u:\B)",
            r"(?-u:\B)|x\w*y",
            r"(?-u:\B)|x[0-9]*y",
            r"(?-u:\B)a",
            r"(?-u:\b{start-half})",
            r"(?-u:\b{end-half})",
            r"(?-u:\b{end-half})$",
            r"é(?-u:\B)",
            r"(?-u:\b{end-half}\B)\b",
        ] {
            for flags in ["", "i", "m", "s", "x", "imsx"] {
                for text in texts {
                    assert!(check(source, flags, text).is_some(), "{source}");
                }
            }
        }
        // Only for this it needs the other way.
        assert_eq!(check(r"\bb", "", "a b"), Some(true));
        assert_eq!(check(r"\bb.*x", "", "b é"), Some(false));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(5_000))]

        #[test]
        fn every_way_to_search_equals_the_crate(
            source in prop::collection::vec(select(&[
                "a", "b", "x", "é", "k", ".", "[a-c]", "[^a]", r"\w", r"\w*", r"\W", r"\d", r"\s", r"\b", r"\B",
                "^", "$", r"\z", r"\A", r"\pL", "(", ")", "(?:", ")", "|", "|", "|", "*", "+", "?", "??", "{2}",
                "{0,3}", "{2,}", "(?i)", "(?m)", "(?s)", r"(?-u:\B)", r"(?-u:\B)", r"(?-u:\b)",
                r"(?-u:\b{start-half})", r"(?-u:\b{end-half})", r"\b{start-half}", r"\b{end-half}",
                r"\b{start}", r"(?-u:\b{end})",
            ][..]), 0..9),
            flags in select(&["", "i", "m", "s", "ms"][..]),
            text in prop::collection::vec(
                select(&["a", "b", "c", "x", "é", "é", "漢", "K", "\u{212a}", "1", " ", ",", "\n", "\r", "_", "😀"][..]),
                0..14),
        ) {
            check(&source.concat(), flags, &text.concat());
        }
    }

    /// The length of a text decides how it is searched, and not what is found.
    #[test]
    fn a_match_in_a_character_is_none_at_any_length() {
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        for source in [r"(?-u:\B)|x\w*y", r"(?-u:\B)|x[0-9]*y"] {
            let pattern = Pattern::new(source, "").expect("it compiles");
            for times in [4, 7_000, 350_000] {
                let text = "aé".repeat(times) + "a";
                assert!(!pattern.search.is_match(&text, &watch), "{source}, {times}");
                let text = text + "é";
                assert!(pattern.search.is_match(&text, &watch), "{source}, {times}");
            }
        }
    }

    /// The signal says "stop" when it is asked for the third time in a search.
    fn stops(source: &str, text: &str, way: impl Fn(&Search, &Watch<'_>) -> Option<Outcome>) {
        let pattern = Pattern::new(source, "").expect("it compiles");
        let cancel = Cancel::new();
        let watch = Watch::new(&cancel);
        // What is made only once is not the search.
        pattern.search.facts(&watch).expect("it compiles");
        pattern.search.slow().expect("it compiles");
        let before = ASKED.get();
        SET_AFTER.set(Some(3));
        let outcome = way(&pattern.search, &watch);
        SET_AFTER.set(None);
        assert!(
            cancel.is_cancelled(),
            "{source}: {} questions",
            ASKED.get() - before
        );
        assert_eq!(ASKED.get() - before, 3, "{source}: it goes on");
        assert_eq!(
            outcome.unwrap_or(Outcome::Stopped),
            Outcome::Stopped,
            "{source}"
        );
        assert!(text.len() > 1 << 16);
    }

    #[test]
    fn every_way_to_search_can_be_stopped() {
        let words = "abcdefgh ijklm, nöp ".repeat(1 << 16);
        let letters = "abcdefghijklm".repeat(1 << 16);
        let split = "aé".repeat(1 << 20) + "a";
        let piece = 1 << 10;
        // Which way it goes is as a filter has it.
        for (source, text) in [
            ("[a-m].{20}[0-9]", &words),
            (r"\w+@\w+", &words),
            (r"\bab.*7", &words),
            ("[a-m].{1000}[0-9]", &letters),
            ("(?:(?:a{0,20}){0,20}){0,100}[^ -~]", &letters),
            (r"(?-u:\B)|7", &split),
        ] {
            stops(source, text, |search, watch| {
                assert!(!search.is_match(text, watch));
                None
            });
        }
        // Each way by itself.
        stops("[a-m]{2}[0-9]", &words, |search, watch| {
            let facts = search.facts(watch)?;
            in_windows(&search.regex, facts, &words, 0, piece, watch).ok()
        });
        stops("[a-m]+[0-9]", &words, |search, watch| {
            let facts = search.facts(watch)?;
            in_windows(&search.regex, facts, &words, 0, piece, watch).ok()
        });
        stops("[a-m]+[0-9]", &letters, |search, watch| {
            let dfa = search.slow()?.dfa.as_ref()?;
            Some(with_dfa(
                dfa,
                &mut dfa.create_cache(),
                &letters,
                0,
                piece,
                watch,
            ))
        });
        stops("[a-m]{1,20}[0-9]", &letters, |search, watch| {
            Some(with_nfa(&search.slow()?.nfa, None, &letters, 0, watch))
        });
    }

    /// The lazy automaton needs a new state for each byte here. That it gives up
    /// says nothing about the text.
    #[test]
    fn a_match_is_found_after_the_lazy_automaton_gave_up() {
        let mut random = 88_172_645_463_325_252_u64;
        let mut letter = || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            char::from(b'a' + (random >> 20) as u8 % 20)
        };
        let text: String = (0..100_000).map(|_| letter()).collect();
        let pattern = Pattern::new(".*[a-m][a-z]{300}[0-9]", "").expect("it compiles");
        let (search, cancel) = (&pattern.search, Cancel::new());
        let watch = Watch::new(&cancel);
        let slow = search.slow().expect("it compiles");
        for (text, is_match) in [
            (text.clone() + "a" + &"b".repeat(300) + "7", true),
            (text, false),
        ] {
            let dfa = slow.dfa.as_ref().expect("it is small enough");
            let found = with_dfa(dfa, &mut dfa.create_cache(), &text, 0, 1_000, &watch);
            assert_eq!(found, Outcome::GaveUp);
            let facts = search.facts(&watch).expect("it compiles");
            let outcome = slow.search(facts, &text, 0, 1_000, &watch);
            assert_eq!(outcome == Outcome::Match, is_match);
            assert_eq!(search.is_match(&text, &watch), is_match);
        }
    }

    /// Many short searches are as much work as a long one.
    #[test]
    fn a_search_counts_the_size_of_its_expression() {
        let cancel = Cancel::new();
        let asked = |source: &str, text: &str| {
            let pattern = Pattern::new(source, "").expect("it compiles");
            let watch = Watch::new(&cancel);
            assert!(!pattern.search.is_match(text, &watch));
            let before = ASKED.get();
            for _ in 0..100 {
                assert!(!pattern.search.is_match(text, &watch));
            }
            ASKED.get() - before
        };
        assert!(asked("[0-9]", "abc") <= 1);
        assert!(asked("(?:[ab]?){20000}[^ -~]", "abab") > 3);
    }

    /// The units that some searches of one record take, or `None` when they are too many.
    fn taken(search: &Search, texts: &[&str], units: u64) -> Option<u64> {
        let cancel = Cancel::new();
        let mut searches = Searches::new(&cancel, units);
        for text in texts {
            searches.is_match(search, text)?;
        }
        Some(units - searches.units_left())
    }

    #[test]
    fn counted_searches_take_the_same_each_time_and_no_more_than_allowed() {
        let mut random = 88_172_645_463_325_252_u64;
        let mut letter = || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            if random >> 20 & 1 == 0 { 'a' } else { 'b' }
        };
        let hard: String = (0..60_000).map(|_| letter()).collect();
        let easy = "ab".repeat(30_000);
        let source = r"(?s)a.*b[a-z]{30}q|[\pL--a-z]{150}#";
        let pattern = Pattern::new(source, "").expect("it compiles");
        let search = &pattern.search;
        let most = 1 << 40;
        let first = taken(search, &[&hard, &easy, &hard], most).expect("it is enough");
        // Nearly all of it is for the states that are made: without them it is below 10,000.
        assert!(first > 1_000_000, "{first}");
        for _ in 0..3 {
            taken(search, &[&easy], most).expect("it is enough");
            assert_eq!(taken(search, &[&hard, &easy, &hard], most), Some(first));
        }
        assert_eq!(taken(search, &[&hard, &easy, &hard], first), Some(first));
        assert_eq!(taken(search, &[&hard, &easy, &hard], first - 1), None);
        // The signal is heard, also when it was set before the first search.
        let cancel = Cancel::new();
        cancel.cancel();
        let fresh = Pattern::new(source, "").expect("it compiles").search;
        assert_eq!(Searches::new(&cancel, most).is_match(&fresh, &hard), None);
        assert!(fresh.facts.get().is_none(), "nothing is made any more");
    }

    /// A cache can grow to 2 MiB, and there can be one for each expression and thread.
    #[test]
    fn only_a_small_cache_is_kept_for_the_next_record() {
        let mut random = 88_172_645_463_325_252_u64;
        let mut letter = || {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            if random >> 20 & 1 == 0 { 'a' } else { 'b' }
        };
        let hard: String = (0..26_000).map(|_| letter()).collect();
        let pattern = Pattern::new("[ab]*a[ab]{20}c0", "").expect("it compiles");
        let slow = pattern.search.slow().expect("it compiles");
        let kept = || -> Vec<usize> {
            let caches = slow.caches.lock().unwrap();
            caches.iter().map(Cache::memory_usage).collect()
        };
        let cancel = Cancel::new();
        let search = |text: &str| {
            let mut searches = Searches::new(&cancel, 1 << 40);
            searches.quick = 0;
            assert_eq!(searches.is_match(&pattern.search, text), Some(false));
            searches.caches[0].cache.memory_usage()
        };
        let small = search("ab");
        assert!(small < CACHE_KEPT_MAX_BYTES, "{small}");
        assert_eq!(kept(), [small], "the next record gets it");
        // Of all these lengths some end just after the cache was emptied.
        let ends = (20_000..hard.len()).step_by(500);
        let ends: Vec<usize> = ends.map(|end| search(&hard[..end])).collect();
        assert!(
            ends.iter().any(|&bytes| bytes < CACHE_KEPT_MAX_BYTES),
            "{ends:?}"
        );
        assert!(
            ends.iter().any(|&bytes| bytes >= CACHE_KEPT_MAX_BYTES),
            "{ends:?}"
        );
        assert_eq!(kept(), [0; 0], "all of them had it full");
        search("ab");
        assert_eq!(kept(), [small]);
    }

    /// What is counted beside the states that are made: each KiB of a text, once before the
    /// search and once in it, and the list of all states where the automaton cannot tell.
    #[test]
    fn texts_and_lists_of_states_are_counted() {
        const KIB: usize = 1_024;
        let cancel = Cancel::new();
        let units = |source: &str, text: &str| {
            let pattern = Pattern::new(source, "").expect("it compiles");
            let mut searches = Searches::new(&cancel, 1 << 40);
            searches.quick = 0;
            assert!(searches.is_match(&pattern.search, text).is_some());
            let states = pattern.search.slow().expect("it compiles").nfa.states();
            ((1 << 40) - searches.units_left(), states.len() as u64)
        };
        let text = |kib: usize| "ab".repeat(kib * KIB / 2);
        let (short, _) = units("[ab]+c", &text(100));
        let (long, _) = units("[ab]+c", &text(300));
        assert_eq!(long - short, 2 * 200);

        // It matches in the middle of a character, so all states are looked at.
        let (taken, states) = units(r"(?-u:\B)|y[a-z]{20000}", "");
        assert!(states > 20_000, "{states}");
        let list = states / KIB as u64 + 1;
        assert!((list + 1..list + 5).contains(&taken), "{taken} and {list}");
    }

    /// Thousands of searches that take little are never counted by the most that they could.
    #[test]
    fn many_easy_searches_are_little_work() {
        let pattern = Pattern::new(r"^\w{1,50}$", "").expect("it compiles");
        let texts = vec!["ab_c1defg_hijk"; 100_000];
        let taken = taken(&pattern.search, &texts, 1 << 40).expect("it is enough");
        assert!(taken < 1_000_000, "{taken}");
    }

    #[test]
    fn an_expression_that_only_compiles_costs_no_more() {
        let pattern = Pattern::new(r"\w{1,20}", "").expect("it compiles");
        assert!(pattern.search.facts.get().is_none());
        assert!(pattern.search.slow.get().is_none());
    }
}
