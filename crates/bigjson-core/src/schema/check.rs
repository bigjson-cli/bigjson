//! Checks a record (Schema reference, sections 1, 3.5, 4, 6 and 10).
//!
//! The record is cut into its values, and the schema looks at those that it names, in the
//! order of section 4. A kind, a path and a message are made only for a violation that is
//! told: what a branch of `anyOf` would say is never made.
//!
//! All work is noted in a [`Watch`] with a limit, as section 10 counts it. Whatever ends a
//! check early goes up as [`Stop`], so nothing is ever concluded from half an answer.

mod found;
mod marks;

use std::borrow::Cow;
use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher as _, RandomState};

use bigjson_text::{Text, schema_reasons as reasons};

use self::found::{Found, Place, expected_types, short_value};
use self::marks::Marks;
use super::decimal::Decimal;
use super::formats::TextFormat;
use super::read::{
    Arrays, Dynamic, Expression, ItemId, Joins, Node, NodeId, Numbers, Objects, Side, Texts, Tree,
    Types, short_name,
};
use super::tape::{Filled, Tape};
use super::{Checked, Schema};
use crate::cancel::Cancel;
use crate::cond::{Number, Searches, Val, Watch, is_unique};
use crate::error::Error;
use crate::kind::ValueKind;
use crate::limits::{
    KIB, SCHEMA_CHECK_MAX_DEPTH, SCHEMA_MAX_STEPS, SCHEMA_REGEX_FORMAT_STEPS,
    SCHEMA_SEARCH_MAX_UNITS, SCHEMA_STEPS_PER_VALUE, SCHEMA_VALUES_MAX, TESTED_RECORD_MAX_BYTES,
};
use crate::scan::decode_string;

/// What stands in a kind for `false` in place of a schema, which is no keyword.
// not a text: a kind is a name in the protocol and in the state of a session
const NOT_ALLOWED: &str = "not allowed";

/// So much of a text or of a number is gone through in one step.
const STEP_BYTES: usize = KIB as usize;

/// So much of a number is read in one step.
const NUMBER_STEP_BYTES: usize = 64;

/// Each item under `uniqueItems` is so many steps, because it is kept meanwhile.
const UNIQUE_ITEM_STEPS: usize = 20;

/// So many items of an array are counted in one step.
const COUNTED_IN_A_STEP: usize = 8;

/// So many schemas on the way are asked for a `$dynamicAnchor` in one step.
const ASKED_IN_A_STEP: usize = 8;

/// So many units of a search count like one step for several records together.
const UNITS_LIKE_A_STEP: u64 = SCHEMA_SEARCH_MAX_UNITS / SCHEMA_MAX_STEPS;

/// After a record with more values than this the thread gives its room back. A list that
/// grows takes at most twice what is in it, so less than 1 MiB is kept.
const KEPT_VALUES_MAX: usize = 16_384;

thread_local! {
    /// The room of the last record, so that a pass does not ask for it for each one.
    static TAPE: RefCell<Tape> = RefCell::default();
}

impl Schema {
    /// Checks one record; no violation is described. Needs the stack of
    /// [`STACK_BYTES`](crate::cond::STACK_BYTES).
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] soon after `cancel` is set.
    pub fn check(&self, text: &[u8], cancel: &Cancel) -> Result<Checked, Error> {
        self.explain(text, 0, &mut { u64::MAX }, cancel)
    }

    /// The same, with the first `most` violations. `steps` is what may still be done for
    /// several records together; it goes down by the work on this one. When it is not enough,
    /// the answer is [`Checked::Untested`].
    ///
    /// # Errors
    ///
    /// As [`check`](Self::check).
    pub fn explain(
        &self,
        text: &[u8],
        most: usize,
        steps: &mut u64,
        cancel: &Cancel,
    ) -> Result<Checked, Error> {
        if text.len() as u64 > TESTED_RECORD_MAX_BYTES {
            return Ok(Checked::Untested);
        }
        TAPE.with_borrow_mut(|tape| {
            let checked = self.look_at(text, tape, most, steps, cancel);
            if tape.len() > KEPT_VALUES_MAX {
                *tape = Tape::default();
            }
            checked
        })
    }

    fn look_at(
        &self,
        text: &[u8],
        tape: &mut Tape,
        most: usize,
        steps: &mut u64,
        cancel: &Cancel,
    ) -> Result<Checked, Error> {
        match tape.fill(text, SCHEMA_VALUES_MAX, cancel) {
            Ok(Filled::Whole) => {}
            Ok(Filled::TooMany) => return Ok(Checked::Untested),
            Ok(Filled::Cancelled) => return Err(Error::Cancelled),
            Err(_) => return Ok(Checked::Broken),
        }
        let allowed = SCHEMA_MAX_STEPS + SCHEMA_STEPS_PER_VALUE * tape.len() as u64;
        let allowed = allowed.min(*steps);
        let watch = Watch::limited(cancel, allowed);
        let units = search_units(*steps);
        let searches = RefCell::new(Searches::new(cancel, units));
        let mut run = Run {
            tree: &self.tree,
            text,
            tape,
            watch: &watch,
            resources: Vec::new(),
            depth: 0,
            found: Some(Found::new(most)),
            marks: Vec::new(),
            searches: &searches,
        };
        let fits = run.check(0, 0, &Place::record(), false);
        let found = run.found.take();
        let searched = units - searches.borrow().units_left();
        let done = allowed - watch.units_left() + searched.div_ceil(UNITS_LIKE_A_STEP);
        let is_enough = done <= *steps;
        *steps = steps.saturating_sub(done);
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(match fits {
            _ if watch.is_spent() || !is_enough => Checked::Untested,
            Err(Stop) => Checked::Untested,
            Ok(true) => Checked::Fits,
            Ok(false) => {
                let found = found.expect("it is put back after each branch");
                Checked::Breaks(found.finish(tape, text))
            }
        })
    }
}

/// The check is over without an answer: it is above a limit, or the signal is set.
struct Stop;

/// Whether a value fits.
type Asked = Result<bool, Stop>;

/// A member of an object. Of a name that is there twice only the last one is left.
struct Member<'a> {
    name: Cow<'a, str>,
    at: ItemId,
}

/// The check of one record, or of one name in it.
struct Run<'a, 's> {
    tree: &'s Tree,
    text: &'a [u8],
    tape: &'a Tape,
    watch: &'a Watch<'a>,
    /// The resources on the way, for `$dynamicRef`: the outermost one first.
    resources: Vec<u32>,
    /// How many schemas are being applied inside one another.
    depth: usize,
    /// Where violations are told. `None` while it is only asked whether a value fits: then a
    /// schema is done with its first violation.
    found: Option<Found>,
    /// What was looked at in the values that are being checked, the innermost one last. Only
    /// schemas with `unevaluatedItems` or `unevaluatedProperties` add one.
    marks: Vec<Marks>,
    /// The searches with regular expressions, which have an allowance of their own.
    searches: &'a RefCell<Searches<'s>>,
}

impl<'a, 's> Run<'a, 's> {
    // -------------------------------------------------------------- work

    fn steps(&self, steps: usize) -> Result<(), Stop> {
        #[cfg(test)]
        tests::before_steps(self.watch);
        if self.watch.go_on(steps) {
            Ok(())
        } else {
            Err(Stop)
        }
    }

    /// A text or a number is about to be gone through.
    fn reads(&self, text: &[u8]) -> Result<(), Stop> {
        self.steps(text.len() / STEP_BYTES + 1)
    }

    // -------------------------------------------------------------- violations

    fn is_quiet(&self) -> bool {
        self.found.is_none()
    }

    fn tell(&mut self, at: ItemId, place: &Place<'_>, keyword: &str, message: impl Fn() -> Text) {
        if let Some(found) = &mut self.found {
            found.add(at, place, None, keyword, &message);
        }
    }

    /// The same for a key that is missing: it is a part of the kind.
    fn tell_missing(
        &mut self,
        at: ItemId,
        place: &Place<'_>,
        name: &str,
        keyword: &str,
        message: impl Fn() -> Text,
    ) {
        if let Some(found) = &mut self.found {
            found.add(at, place, Some(name), keyword, &message);
        }
    }

    // -------------------------------------------------------------- one schema

    /// Goes into a schema, which looks at a value.
    fn enter(&mut self) -> Result<(), Stop> {
        self.steps(1)?;
        if self.depth == SCHEMA_CHECK_MAX_DEPTH {
            return Err(Stop);
        }
        self.depth += 1;
        Ok(())
    }

    /// Whether the value fits the schema, and tells what does not. With `marks` it is noted
    /// what the schema has looked at: whoever asks for that takes it back when the value does
    /// not fit.
    fn check(&mut self, id: NodeId, at: ItemId, place: &Place<'_>, marks: bool) -> Asked {
        self.enter()?;
        let tree = self.tree;
        let node = tree.node(id);
        let is_other = self.resources.last() != Some(&node.resource);
        if is_other {
            self.resources.push(node.resource);
        }
        let fits = self.check_node(node, at, place, marks)?;
        if is_other {
            self.resources.pop();
        }
        self.depth -= 1;
        Ok(fits)
    }

    fn check_node(&mut self, node: &'s Node, at: ItemId, place: &Place<'_>, marks: bool) -> Asked {
        let kind = self.tape.kind(at);
        if !self.is_right_kind(node, at, kind, place)? {
            return Ok(false);
        }
        let Some(joins) = node.joins.as_deref() else {
            return self.check_inside(node, at, kind, place, marks);
        };
        let rest = match kind {
            ValueKind::Array => joins.other_items,
            ValueKind::Object => joins.other_members,
            _ => None,
        };
        let Some(rest) = rest else {
            return self.check_inside(node, at, kind, place, marks);
        };
        self.marks.push(Marks::default());
        let fits = self.check_inside(node, at, kind, place, true)?;
        let own = self.marks.pop().unwrap_or_default();
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        let fits = self.check_rest(rest, at, kind, &own, place)? && fits;
        if marks {
            self.mark(Marks::mark_all);
        }
        Ok(fits)
    }

    /// `false` in place of a schema, and `type`: when it does not fit, nothing else is asked.
    fn is_right_kind(
        &mut self,
        node: &'s Node,
        at: ItemId,
        kind: ValueKind,
        place: &Place<'_>,
    ) -> Asked {
        if node.is_never {
            self.tell(at, place, NOT_ALLOWED, || reasons::NOTHING_ALLOWED.clone());
            return Ok(false);
        }
        if node.types.is_empty() || node.types.has(kind.name()) {
            return Ok(true);
        }
        if kind == ValueKind::Number && node.types.has("integer") && self.number(at)?.is_whole() {
            return Ok(true);
        }
        let types: Types = node.types;
        self.tell(at, place, "type", || {
            reasons::wrong_type(kind.name(), expected_types(types))
        });
        Ok(false)
    }

    /// All that is asked behind `type` and before the items and keys that are left.
    fn check_inside(
        &mut self,
        node: &'s Node,
        at: ItemId,
        kind: ValueKind,
        place: &Place<'_>,
        marks: bool,
    ) -> Asked {
        let mut fits = true;
        if node.choices.is_some() || node.only.is_some() {
            fits = self.check_equal(node, at, kind, place)?;
        }
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        fits &= match kind {
            ValueKind::String => match &node.texts {
                Some(texts) => self.check_text(texts, at, place)?,
                None => true,
            },
            ValueKind::Number => match &node.numbers {
                Some(numbers) => self.check_number(numbers, at, place)?,
                None => true,
            },
            ValueKind::Array => match &node.arrays {
                Some(arrays) => self.check_array(arrays, at, place, marks)?,
                None => true,
            },
            ValueKind::Object => match &node.objects {
                Some(objects) => self.check_object(objects, at, place, marks)?,
                None => true,
            },
            ValueKind::Boolean | ValueKind::Null => true,
        };
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if let Some(joins) = &node.joins {
            fits &= self.check_joins(joins, at, place, marks)?;
        }
        Ok(fits)
    }

    // -------------------------------------------------------------- enum and const

    #[inline(never)]
    fn check_equal(
        &mut self,
        node: &'s Node,
        at: ItemId,
        kind: ValueKind,
        place: &Place<'_>,
    ) -> Asked {
        let value = Compared {
            at,
            kind,
            json: self.tape.json(self.text, at),
            number: match kind {
                ValueKind::Number => Some(self.number(at)?),
                _ => None,
            },
            has_escape: match kind {
                ValueKind::String => {
                    let json = self.tape.json(self.text, at);
                    self.reads(json)?;
                    memchr::memchr(b'\\', json).is_some()
                }
                _ => false,
            },
        };
        let tree = self.tree;
        let mut fits = true;
        if let Some(choices) = &node.choices {
            let mut is_one = false;
            for &choice in choices {
                self.steps(1)?;
                if self.is_equal(choice, &value)? {
                    is_one = true;
                    break;
                }
            }
            if !is_one {
                self.tell(at, place, "enum", || found::none_of(tree, choices));
                fits = false;
                if self.is_quiet() {
                    return Ok(false);
                }
            }
        }
        if let Some(only) = node.only
            && !self.is_equal(only, &value)?
        {
            self.tell(at, place, "const", || {
                reasons::other_value(short_value(tree, only))
            });
            fits = false;
        }
        Ok(fits)
    }

    /// Whether a value of the schema and one of the record are equal.
    fn is_equal(&self, other: ItemId, value: &Compared<'_>) -> Asked {
        let tree = self.tree;
        if tree.tape.kind(other) != value.kind {
            return Ok(false);
        }
        let json = tree.json(other);
        Ok(match value.kind {
            ValueKind::Null => true,
            ValueKind::Boolean => json == value.json,
            ValueKind::Number => tree.number(other).zip(value.number).is_some_and(equals),
            ValueKind::String => self.is_equal_text(json, value.json, value.has_escape)?,
            ValueKind::Array | ValueKind::Object => self.is_equal_inside(other, value.at)?,
        })
    }

    /// Two texts as they are written. Whether the second one has an escape is known.
    fn is_equal_text(&self, json: &[u8], other: &[u8], other_has_escape: bool) -> Asked {
        if json.len() == other.len() {
            self.steps(json.len() / STEP_BYTES)?;
            if json == other {
                return Ok(true);
            }
        }
        if !other_has_escape {
            // An escape is longer than what it stands for.
            if json.len() <= other.len() {
                return Ok(false);
            }
            self.steps(json.len() / STEP_BYTES)?;
            if memchr::memchr(b'\\', json).is_none() {
                return Ok(false);
            }
        }
        self.steps((json.len() + other.len()) / STEP_BYTES)?;
        Ok(decode_string(json) == decode_string(other))
    }

    /// Two arrays or two objects: one of the schema, one of the record. They can be nested in
    /// any way, so this does not use the call stack for it.
    fn is_equal_inside(&self, of_schema: ItemId, of_record: ItemId) -> Asked {
        let tree = self.tree;
        let mut open = vec![(of_schema, of_record)];
        while let Some((left, right)) = open.pop() {
            self.steps(1)?;
            if tree.tape.kind(left) == ValueKind::Array {
                let mut others = self.tape.kids(right);
                for item in tree.tape.kids(left) {
                    let Some(other) = others.next() else {
                        return Ok(false);
                    };
                    if !self.is_equal_or_open(item, other, &mut open)? {
                        return Ok(false);
                    }
                }
                if others.next().is_some() {
                    return Ok(false);
                }
                continue;
            }
            let members = self.members(&tree.tape, &tree.text, left)?;
            let others = self.members(self.tape, self.text, right)?;
            if members.len() != others.len() {
                return Ok(false);
            }
            let is_same_order = members.iter().zip(&others).all(|(a, b)| a.name == b.name);
            let by_name: HashMap<&str, ItemId> = if is_same_order {
                HashMap::new()
            } else {
                others
                    .iter()
                    .map(|other| (&*other.name, other.at))
                    .collect()
            };
            for (member, beside) in members.iter().zip(&others) {
                let other = if is_same_order {
                    beside.at
                } else {
                    match by_name.get(&*member.name) {
                        Some(&other) => other,
                        None => return Ok(false),
                    }
                };
                if !self.is_equal_or_open(member.at, other, &mut open)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    /// Compares two values inside others; two arrays or objects are left for later.
    fn is_equal_or_open(
        &self,
        of_schema: ItemId,
        of_record: ItemId,
        open: &mut Vec<(ItemId, ItemId)>,
    ) -> Asked {
        self.steps(1)?;
        let kind = self.tape.kind(of_record);
        if self.tree.tape.kind(of_schema) != kind {
            return Ok(false);
        }
        if matches!(kind, ValueKind::Array | ValueKind::Object) {
            open.push((of_schema, of_record));
            return Ok(true);
        }
        let value = Compared {
            at: of_record,
            kind,
            json: self.tape.json(self.text, of_record),
            number: match kind {
                ValueKind::Number => Some(self.number(of_record)?),
                _ => None,
            },
            // Said without a look: then both are decoded.
            has_escape: true,
        };
        self.is_equal(of_schema, &value)
    }

    // -------------------------------------------------------------- texts and numbers

    #[inline(never)]
    fn check_text(&mut self, texts: &'s Texts, at: ItemId, place: &Place<'_>) -> Asked {
        let json = self.tape.json(self.text, at);
        self.reads(json)?;
        let text = decode_string(json);
        let mut fits = true;
        if let Some(format) = texts.format {
            self.steps(format_steps(format, text.len()))?;
            if !format.matches(&text) {
                self.tell(at, place, "format", || reasons::wrong_format(format.name()));
                fits = false;
            }
        }
        if texts.min_length.is_some() || texts.max_length.is_some() {
            let length = text.chars().count() as u64;
            if let Some(least) = texts.min_length.filter(|&least| length < least) {
                self.tell(at, place, "minLength", || reasons::too_short(least));
                fits = false;
            }
            if let Some(most) = texts.max_length.filter(|&most| length > most) {
                self.tell(at, place, "maxLength", || reasons::too_long(most));
                fits = false;
            }
        }
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if let Some(expression) = &texts.pattern
            && !self.finds(expression, &text)?
        {
            let tree = self.tree;
            self.tell(at, place, "pattern", || {
                let source = tree.tape.text(&tree.text, expression.at);
                reasons::no_match(source.unwrap_or_default())
            });
            fits = false;
        }
        Ok(fits)
    }

    /// Whether a regular expression finds something.
    fn finds(&self, expression: &'s Expression, text: &str) -> Asked {
        let mut searches = self.searches.borrow_mut();
        let found = searches.is_match(&expression.pattern.search, text);
        found.ok_or(Stop)
    }

    fn number_text(&self, at: ItemId) -> Result<&'a str, Stop> {
        let json = self.tape.json(self.text, at);
        // A short one is a part of the step in which a schema looks at it. A long one can stand
        // just between two doubles, and then it takes long to tell to which it belongs.
        self.steps(json.len() / NUMBER_STEP_BYTES)?;
        Ok(std::str::from_utf8(json).unwrap_or_default())
    }

    fn number(&self, at: ItemId) -> Result<Number, Stop> {
        self.number_text(at).map(Number::written)
    }

    #[inline(never)]
    fn check_number(&mut self, numbers: &'s Numbers, at: ItemId, place: &Place<'_>) -> Asked {
        let tree = self.tree;
        let mut fits = true;
        if !numbers.bounds.is_empty() {
            let number = self.number(at)?;
            for bound in &numbers.bounds {
                let order = number.order(bound.number);
                let (is_inside, keyword) = match bound.side {
                    Side::Least => (order != Some(Ordering::Less), "minimum"),
                    Side::Above => (order == Some(Ordering::Greater), "exclusiveMinimum"),
                    Side::Most => (order != Some(Ordering::Greater), "maximum"),
                    Side::Below => (order == Some(Ordering::Less), "exclusiveMaximum"),
                };
                if is_inside {
                    continue;
                }
                self.tell(at, place, keyword, || {
                    let number = short_value(tree, bound.at);
                    match bound.side {
                        Side::Least => reasons::below_minimum(number),
                        Side::Above => reasons::at_most_minimum(number),
                        Side::Most => reasons::above_maximum(number),
                        Side::Below => reasons::at_least_maximum(number),
                    }
                });
                fits = false;
            }
        }
        if let Some(step) = &numbers.step
            && (fits || !self.is_quiet())
            && !self.is_multiple_of(at, step.number)?
        {
            self.tell(at, place, "multipleOf", || {
                reasons::no_multiple(short_value(tree, step.at))
            });
            fits = false;
        }
        Ok(fits)
    }

    fn is_multiple_of(&self, at: ItemId, step: Decimal) -> Asked {
        /// So many powers of ten are divided in one step.
        const POWERS_IN_A_STEP: i64 = 8;
        let value = Decimal::written(self.number_text(at)?);
        let powers = value.power.saturating_sub(step.power).clamp(0, POWER_MAX);
        self.steps(usize::try_from(powers / POWERS_IN_A_STEP).unwrap_or_default())?;
        Ok(is_multiple(value, step))
    }

    // -------------------------------------------------------------- arrays

    #[inline(never)]
    fn check_array(
        &mut self,
        arrays: &'s Arrays,
        at: ItemId,
        place: &Place<'_>,
        marks: bool,
    ) -> Asked {
        let mut fits = self.check_size(arrays, at, place)?;
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if marks && arrays.items.is_some() {
            self.mark(Marks::mark_all);
        }
        if !arrays.first.is_empty() || arrays.items.is_some() {
            let tape = self.tape;
            for (position, item) in tape.kids(at).enumerate() {
                let first = arrays.first.get(position);
                let Some(id) = first.copied().or(arrays.items) else {
                    break;
                };
                if marks {
                    self.mark(|marks| marks.mark(position));
                }
                if !self.check(id, item, place, false)? {
                    fits = false;
                    if self.is_quiet() {
                        return Ok(false);
                    }
                }
            }
        }
        if let Some(id) = arrays.contains {
            fits &= self.check_contains(arrays, id, at, place, marks)?;
        }
        Ok(fits)
    }

    /// `minItems`, `maxItems` and `uniqueItems`.
    #[inline(never)]
    fn check_size(&mut self, arrays: &'s Arrays, at: ItemId, place: &Place<'_>) -> Asked {
        let mut fits = true;
        if arrays.min_items.is_none() && arrays.max_items.is_none() && !arrays.are_unique {
            return Ok(true);
        }
        let mut count = 0;
        for _ in self.tape.kids(at) {
            count += 1;
            if count % COUNTED_IN_A_STEP == 0 {
                self.steps(1)?;
            }
        }
        if let Some(least) = arrays.min_items.filter(|&least| (count as u64) < least) {
            self.tell(at, place, "minItems", || reasons::too_few_items(least));
            fits = false;
        }
        if let Some(most) = arrays.max_items.filter(|&most| count as u64 > most) {
            self.tell(at, place, "maxItems", || reasons::too_many_items(most));
            fits = false;
        }
        if arrays.are_unique && (fits || !self.is_quiet()) && !self.has_unique_items(at, count)? {
            self.tell(at, place, "uniqueItems", || reasons::SAME_ITEMS.clone());
            fits = false;
        }
        Ok(fits)
    }

    fn has_unique_items(&self, at: ItemId, count: usize) -> Asked {
        let json = self.tape.json(self.text, at);
        let least = count * UNIQUE_ITEM_STEPS + json.len() / NUMBER_STEP_BYTES;
        // Asked before anything is kept.
        let left = self.watch.units_left();
        if least as u64 > left {
            self.steps(least)?;
        }
        // It counts what it does in its own way: that can be more, when items are large or look
        // alike, and never less than the reference says.
        let own = Watch::limited(self.watch.cancel(), left);
        let is_unique = is_unique(&Val::Json(ValueKind::Array, json), &own);
        let done = if own.is_spent() {
            usize::MAX
        } else {
            in_memory(left - own.units_left())
        };
        self.steps(done.max(least))?;
        Ok(is_unique)
    }

    /// `contains`, with `minContains` and `maxContains`.
    #[inline(never)]
    fn check_contains(
        &mut self,
        arrays: &'s Arrays,
        id: NodeId,
        at: ItemId,
        place: &Place<'_>,
        marks: bool,
    ) -> Asked {
        let least = arrays.min_contains.unwrap_or(1);
        let most = arrays.max_contains;
        let mut count = 0;
        let tape = self.tape;
        for (position, item) in tape.kids(at).enumerate() {
            let is_known = count >= least && most.is_none_or(|most| count > most);
            if is_known && !marks {
                break;
            }
            if self.asks(id, item, false)? {
                count += 1;
                if marks {
                    self.mark(|marks| marks.mark(position));
                }
            }
        }
        let mut fits = true;
        if count < least {
            let keyword = match arrays.min_contains {
                Some(_) => "minContains",
                None => "contains",
            };
            self.tell(at, place, keyword, || reasons::too_few_fit(least));
            fits = false;
        }
        if let Some(most) = most.filter(|&most| count > most) {
            self.tell(at, place, "maxContains", || reasons::too_many_fit(most));
            fits = false;
        }
        Ok(fits)
    }

    // -------------------------------------------------------------- objects

    /// The members of an object, each name once: the last one with it, at its place.
    fn members<'t>(
        &self,
        tape: &Tape,
        text: &'t [u8],
        at: ItemId,
    ) -> Result<Vec<Member<'t>>, Stop> {
        /// Up to so many names each is compared with each other.
        const COMPARED_MAX: usize = 8;
        let mut members = Vec::new();
        for kid in tape.kids(at) {
            let key = tape.key(text, kid);
            self.reads(key)?;
            members.push(Member {
                name: decode_string(key),
                at: kid,
            });
        }
        if members.len() > COMPARED_MAX {
            // Nobody who writes a file knows which names have the same hash.
            let keys = RandomState::new();
            leave_out_hidden(&mut members, |name| keys.hash_one(name));
            return Ok(members);
        }
        let mut at = 0;
        while at < members.len() {
            let (member, behind) = (&members[at], &members[at + 1..]);
            if behind.iter().any(|other| other.name == member.name) {
                members.remove(at);
            } else {
                at += 1;
            }
        }
        Ok(members)
    }

    #[inline(never)]
    fn check_object(
        &mut self,
        objects: &'s Objects,
        at: ItemId,
        place: &Place<'_>,
        marks: bool,
    ) -> Asked {
        let (tape, text) = (self.tape, self.text);
        let members = self.members(tape, text, at)?;
        let (mut fits, schemas) = self.check_names(objects, &members, at, place)?;
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if marks && objects.others.is_some() {
            self.mark(Marks::mark_all);
        }
        if objects.properties.is_some() || !objects.patterns.is_empty() || objects.others.is_some()
        {
            for (index, member) in members.iter().enumerate() {
                if !self.check_member(objects, member, index, place, marks)? {
                    fits = false;
                    if self.is_quiet() {
                        return Ok(false);
                    }
                }
            }
        }
        if let Some(id) = objects.names {
            fits &= self.check_property_names(id, &members, place)?;
            if !fits && self.is_quiet() {
                return Ok(false);
            }
        }
        // These look at the same object again, so its members are not kept meanwhile.
        drop(members);
        for id in schemas {
            if !self.joined(id, at, place, marks)? {
                fits = false;
                if self.is_quiet() {
                    return Ok(false);
                }
            }
        }
        Ok(fits)
    }

    /// What is asked about the names alone: `minProperties`, `maxProperties`, `required` and
    /// `dependentRequired`. Gives back which schemas of `dependentSchemas` apply, too.
    #[inline(never)]
    fn check_names(
        &mut self,
        objects: &'s Objects,
        members: &[Member<'_>],
        at: ItemId,
        place: &Place<'_>,
    ) -> Result<(bool, Vec<NodeId>), Stop> {
        let mut fits = true;
        let count = members.len() as u64;
        if let Some(least) = objects.min_properties.filter(|&least| count < least) {
            self.tell(at, place, "minProperties", || reasons::too_few_keys(least));
            fits = false;
        }
        if let Some(most) = objects.max_properties.filter(|&most| count > most) {
            self.tell(at, place, "maxProperties", || reasons::too_many_keys(most));
            fits = false;
        }
        let mut names = Names::new(members);
        for name in &objects.required {
            self.steps(1)?;
            if !names.has(name) {
                self.tell_missing(at, place, name, "required", || {
                    reasons::missing_key(short_name(name))
                });
                fits = false;
                if self.is_quiet() {
                    return Ok((false, Vec::new()));
                }
            }
        }
        for (name, others) in &objects.required_with {
            self.steps(1)?;
            if !names.has(name) {
                continue;
            }
            for other in others {
                self.steps(1)?;
                if !names.has(other) {
                    self.tell_missing(at, place, other, "dependentRequired", || {
                        reasons::missing_key_beside(short_name(other), short_name(name))
                    });
                    fits = false;
                    if self.is_quiet() {
                        return Ok((false, Vec::new()));
                    }
                }
            }
        }
        let mut schemas = Vec::new();
        for (name, id) in &objects.schemas {
            self.steps(1)?;
            if names.has(name) {
                schemas.push(*id);
            }
        }
        Ok((fits, schemas))
    }

    /// `properties`, `patternProperties` and `additionalProperties` for one member.
    #[inline(never)]
    fn check_member(
        &mut self,
        objects: &'s Objects,
        member: &Member<'_>,
        index: usize,
        place: &Place<'_>,
        marks: bool,
    ) -> Asked {
        let mut fits = true;
        let mut is_known = false;
        let properties = objects.properties.as_deref();
        if let Some(&id) = properties.and_then(|known| known.get(&*member.name)) {
            is_known = true;
            fits = self.check(id, member.at, &place.below(&member.name), false)?;
        }
        for (expression, id) in &objects.patterns {
            if !fits && self.is_quiet() {
                return Ok(false);
            }
            self.steps(1)?;
            if self.finds(expression, &member.name)? {
                is_known = true;
                fits &= self.check(*id, member.at, &place.any_name(), false)?;
            }
        }
        if is_known {
            if marks {
                self.mark(|marks| marks.mark(index));
            }
            return Ok(fits);
        }
        match objects.others {
            Some(id) => self.check_other_member(id, member, place, "additionalProperties"),
            None => Ok(true),
        }
    }

    /// A member that nothing knows, under `additionalProperties` or `unevaluatedProperties`.
    fn check_other_member(
        &mut self,
        id: NodeId,
        member: &Member<'_>,
        place: &Place<'_>,
        keyword: &str,
    ) -> Asked {
        if !self.tree.node(id).is_never {
            return self.check(id, member.at, &place.any_name(), false);
        }
        self.enter()?;
        self.depth -= 1;
        self.tell(member.at, place, keyword, || {
            reasons::unexpected_key(short_name(&member.name))
        });
        Ok(false)
    }

    /// Each name is a text of its own, in a check of its own.
    #[inline(never)]
    fn check_property_names(
        &mut self,
        id: NodeId,
        members: &[Member<'_>],
        place: &Place<'_>,
    ) -> Asked {
        let mut fits = true;
        let mut tape = Tape::default();
        for member in members {
            let key = self.tape.key(self.text, member.at);
            if !matches!(tape.fill(key, 1, self.watch.cancel()), Ok(Filled::Whole)) {
                return Err(Stop);
            }
            let mut run = Run {
                tree: self.tree,
                text: key,
                tape: &tape,
                watch: self.watch,
                resources: std::mem::take(&mut self.resources),
                depth: self.depth,
                found: None,
                marks: Vec::new(),
                searches: self.searches,
            };
            let is_allowed = run.check(id, 0, &Place::record(), false)?;
            self.resources = run.resources;
            if !is_allowed {
                self.tell(member.at, place, "propertyNames", || {
                    reasons::key_not_allowed(short_name(&member.name))
                });
                fits = false;
                if self.is_quiet() {
                    return Ok(false);
                }
            }
        }
        Ok(fits)
    }

    // -------------------------------------------------------------- joined schemas

    /// A schema that looks at the same value for another one. What it has looked at counts only
    /// when the value fits it.
    fn joined(&mut self, id: NodeId, at: ItemId, place: &Place<'_>, marks: bool) -> Asked {
        let before = if marks {
            self.marks.last().map(Marks::len)
        } else {
            None
        };
        let fits = self.check(id, at, place, marks)?;
        if !fits && let Some(before) = before {
            self.mark(|marks| marks.take_back(before));
        }
        Ok(fits)
    }

    /// The same, without telling why not.
    fn asks(&mut self, id: NodeId, at: ItemId, marks: bool) -> Asked {
        let found = self.found.take();
        let fits = self.joined(id, at, &Place::record(), marks);
        self.found = found;
        fits
    }

    #[inline(never)]
    fn check_joins(
        &mut self,
        joins: &'s Joins,
        at: ItemId,
        place: &Place<'_>,
        marks: bool,
    ) -> Asked {
        let mut fits = true;
        let dynamic = joins.dynamic.map(|dynamic| self.outermost(dynamic));
        let first = joins.to.into_iter().chain(dynamic.transpose()?);
        for id in first.chain(joins.all.iter().copied()) {
            if !self.joined(id, at, place, marks)? {
                fits = false;
                if self.is_quiet() {
                    return Ok(false);
                }
            }
        }
        if !joins.any.is_empty() && self.count_fitting(&joins.any, 1, at, marks)? == 0 {
            self.tell(at, place, "anyOf", || reasons::FITS_NONE_OF_ANY.clone());
            fits = false;
        }
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if !joins.one.is_empty() {
            let count = self.count_fitting(&joins.one, 2, at, marks)?;
            if count != 1 {
                self.tell(at, place, "oneOf", || match count {
                    0 => reasons::FITS_NONE_OF_ONE.clone(),
                    _ => reasons::FITS_SEVERAL.clone(),
                });
                fits = false;
            }
        }
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if let Some(id) = joins.not
            && self.asks(id, at, false)?
        {
            self.tell(at, place, "not", || reasons::FITS_NOT.clone());
            fits = false;
        }
        if !fits && self.is_quiet() {
            return Ok(false);
        }
        if let Some(when) = joins.when {
            // It is asked also when nothing follows: it can have looked at something.
            let next = if self.asks(when.test, at, marks)? {
                when.then
            } else {
                when.otherwise
            };
            if let Some(id) = next {
                fits &= self.joined(id, at, place, marks)?;
            }
        }
        Ok(fits)
    }

    /// How many of these schemas the value fits. It ends at `enough`, but for marks: then all
    /// of them count.
    fn count_fitting(
        &mut self,
        ids: &[NodeId],
        enough: usize,
        at: ItemId,
        marks: bool,
    ) -> Result<usize, Stop> {
        let mut count = 0;
        for &id in ids {
            if self.asks(id, at, marks)? {
                count += 1;
                if count == enough && !marks {
                    break;
                }
            }
        }
        Ok(count)
    }

    /// Where a `$dynamicRef` leads: to the anchor of this name in the outermost resource on the
    /// way that has one.
    fn outermost(&self, dynamic: Dynamic) -> Result<NodeId, Stop> {
        let Some(name) = dynamic.name else {
            return Ok(dynamic.to);
        };
        for some in self.resources.chunks(ASKED_IN_A_STEP) {
            self.steps(1)?;
            let mut found = some.iter();
            if let Some(id) = found.find_map(|&one| self.tree.dynamic(one, name)) {
                return Ok(id);
            }
        }
        Ok(dynamic.to)
    }

    // -------------------------------------------------------------- what is left

    /// Notes something in the innermost value whose schema asks what was looked at.
    fn mark(&mut self, note: impl FnOnce(&mut Marks)) {
        if let Some(marks) = self.marks.last_mut() {
            note(marks);
        }
    }

    /// `unevaluatedItems` or `unevaluatedProperties`.
    #[inline(never)]
    fn check_rest(
        &mut self,
        id: NodeId,
        at: ItemId,
        kind: ValueKind,
        seen: &Marks,
        place: &Place<'_>,
    ) -> Asked {
        if seen.has_all() {
            return Ok(true);
        }
        let (tape, text) = (self.tape, self.text);
        let mut fits = true;
        if kind == ValueKind::Object {
            let members = self.members(tape, text, at)?;
            for (index, member) in members.iter().enumerate() {
                if !seen.has(index)
                    && !self.check_other_member(id, member, place, "unevaluatedProperties")?
                {
                    fits = false;
                    if self.is_quiet() {
                        return Ok(false);
                    }
                }
            }
            return Ok(fits);
        }
        for (position, item) in tape.kids(at).enumerate() {
            if seen.has(position) {
                continue;
            }
            if !self.check_other_item(id, item, place)? {
                fits = false;
                if self.is_quiet() {
                    return Ok(false);
                }
            }
        }
        Ok(fits)
    }

    fn check_other_item(&mut self, id: NodeId, item: ItemId, place: &Place<'_>) -> Asked {
        if !self.tree.node(id).is_never {
            return self.check(id, item, place, false);
        }
        self.enter()?;
        self.depth -= 1;
        self.tell(item, place, "unevaluatedItems", || {
            reasons::UNEXPECTED_ITEM.clone()
        });
        Ok(false)
    }
}

/// A value of the record, with what is found out about it once for all entries of an `enum`.
struct Compared<'a> {
    at: ItemId,
    kind: ValueKind,
    json: &'a [u8],
    number: Option<Number>,
    has_escape: bool,
}

fn equals((one, other): (Number, Number)) -> bool {
    one.equals(other)
}

/// Leaves out each member whose name comes again behind it.
fn leave_out_hidden(members: &mut Vec<Member<'_>>, hash: impl Fn(&str) -> u64) {
    let hashes = members.iter().map(|member| hash(&member.name));
    let mut hashes: Vec<(u64, u32)> = hashes.zip(0..).collect();
    hashes.sort_unstable();
    let mut hidden = Vec::new();
    for alike in hashes.chunk_by(|a, b| a.0 == b.0) {
        // Nearly always there is one, and otherwise they have one name.
        let mut last: Vec<&str> = Vec::new();
        for &(_, index) in alike.iter().rev().filter(|_| alike.len() > 1) {
            let name = &*members[index as usize].name;
            if last.contains(&name) {
                hidden.push(index);
            } else {
                last.push(name);
            }
        }
    }
    drop(hashes);
    if hidden.is_empty() {
        return;
    }
    hidden.sort_unstable();
    let mut hidden = hidden.into_iter().peekable();
    let mut index = 0;
    members.retain(|_| {
        let is_hidden = hidden.next_if_eq(&index).is_some();
        index += 1;
        !is_hidden
    });
}

/// The allowance of the searches in one record. What is left for several records together holds
/// for them, too.
fn search_units(steps: u64) -> u64 {
    SCHEMA_SEARCH_MAX_UNITS.min(steps.saturating_mul(UNITS_LIKE_A_STEP))
}

/// The names of an object. They get a table when many are asked for.
struct Names<'m> {
    members: &'m [Member<'m>],
    asked: usize,
    table: Option<HashSet<&'m str>>,
}

impl<'m> Names<'m> {
    fn new(members: &'m [Member<'m>]) -> Self {
        Self {
            members,
            asked: 0,
            table: None,
        }
    }

    fn has(&mut self, name: &str) -> bool {
        /// So many names are looked for in the list of the members, however long it is.
        const LOOKED_FOR_MAX: usize = 8;
        /// In an object with so few members it is always the list.
        const SMALL: usize = 32;
        if let Some(table) = &self.table {
            return table.contains(name);
        }
        self.asked += 1;
        if self.asked > LOOKED_FOR_MAX && self.members.len() > SMALL {
            let table = self.members.iter().map(|member| &*member.name).collect();
            return self.table.insert(table).contains(name);
        }
        self.members.iter().any(|member| member.name == name)
    }
}

/// The steps that a format takes beside reading the text. One look at each text of the longest
/// record is always allowed, but the same texts cannot be looked at a hundred times.
fn format_steps(format: TextFormat, length: usize) -> usize {
    match format {
        TextFormat::Regex => in_memory(SCHEMA_REGEX_FORMAT_STEPS),
        // Measured: about 3 ns for each byte.
        _ => length / 64,
    }
}

/// A higher power of ten changes nothing: a step has fewer factors of 2 and of 5.
const POWER_MAX: i64 = 100;

/// Whether a number is a multiple of the step of `multipleOf` (Schema reference, section 6).
fn is_multiple(value: Decimal, step: Decimal) -> bool {
    if value.digits == Some(0) {
        return true;
    }
    let (Some(digits), Some(step_digits)) = (value.digits, step.digits) else {
        let times = value.double / step.double;
        return times.is_infinite() || times.fract() == 0.0;
    };
    let power = value.power.saturating_sub(step.power);
    // The digits do not end with a zero.
    if power < 0 {
        return false;
    }
    let first = digits % step_digits;
    (0..power.min(POWER_MAX)).fold(first, |rest, _| rest * 10 % step_digits) == 0
}

/// It fits: a program has no more memory than its addresses.
fn in_memory(number: u64) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests;
