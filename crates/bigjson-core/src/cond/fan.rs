//! The value of an operand: one value, or a fan, the values of a path with `[*]`
//! (Conditions reference, sections 7.3 and 14.1).
//!
//! A fan is a description. Its values are made one after the other when they are
//! asked for, and made again when they are asked for again, because two fans in a
//! calculation have as many values as there are pairs. What is held in memory
//! does not grow with that number.

use std::iter;
use std::marker::PhantomData;
use std::rc::Rc;

use super::lexer::Arithmetic;
use super::number::Number;
use super::outside::Outside;
use super::value::Val;
use super::watch::Watch;
use crate::kind::ValueKind;
use crate::path::{FieldStep, PathStep};

/// How many values are held of the one side while the other side is gone
/// through, so that the other side need not be read again for each of them. This
/// is a matter of speed only. In the tests it is small, so that short lists have
/// more values than are held.
const HELD: usize = if cfg!(test) { 3 } else { 1024 };

/// The value or the values of an operand.
pub(super) enum Values<'a> {
    One(Val<'a>),
    /// The items of an array, each followed along the steps.
    Items {
        array: Val<'a>,
        rest: &'a [FieldStep],
    },
    /// A fan, with a function applied to each value.
    Changed(Box<Values<'a>>, Change<'a>),
    Calculated(Calculation<'a>),
    /// Steps into each value of a fan. All that they lead to is one fan.
    Inside(Box<Values<'a>>, &'a [FieldStep]),
}

/// A function of one value. It gets the watch because it can scan a text.
pub(super) type Change<'a> = fn(Val<'a>, &'a Watch<'a>) -> Val<'a>;

type Iter<'v, T> = Box<dyn Iterator<Item = T> + 'v>;

impl<'a> Values<'a> {
    pub(super) fn map(self, watch: &'a Watch<'a>, change: Change<'a>) -> Self {
        match self {
            Self::One(value) => Self::One(change(value, watch)),
            fan => Self::Changed(Box::new(fan), change),
        }
    }

    /// What steps into each value lead to.
    pub(super) fn walk<O: Outside>(self, steps: &'a [FieldStep], watch: &'a Watch<'a>) -> Self {
        match self {
            Self::One(value) => walk::<O>(value, steps, watch),
            fan => Self::Inside(Box::new(fan), steps),
        }
    }

    /// The values one after the other. They may end early when the signal is set.
    pub(super) fn iter<O: Outside>(&self, watch: &'a Watch<'a>) -> Iter<'_, Val<'a>> {
        match self {
            Self::One(value) => Box::new(iter::once_with(|| value.clone())),
            Self::Items { array, rest } => Box::new(Walk::<O>::new(array, rest, watch)),
            Self::Changed(fan, change) => {
                Box::new(fan.iter::<O>(watch).map(|value| change(value, watch)))
            }
            Self::Calculated(calculation) => {
                Box::new(Results::<O>::new(calculation, HELD, watch).map(calculated))
            }
            Self::Inside(fan, steps) => {
                let steps = *steps;
                let inside = move |value| -> Iter<'a, Val<'a>> {
                    match follow::<O>(value, steps, watch) {
                        (value, None) => Box::new(iter::once(value)),
                        (array, Some(rest)) => Box::new(Walk::<O>::new(&array, rest, watch)),
                    }
                };
                Box::new(fan.iter::<O>(watch).flat_map(inside))
            }
        }
    }

    pub(super) fn some<O: Outside>(
        &self,
        watch: &'a Watch<'a>,
        mut test: impl FnMut(&Val<'a>) -> bool,
    ) -> bool {
        match self {
            Self::One(value) => test(value),
            fan => {
                let mut values = fan.iter::<O>(watch).take_while(|_| watch.go_on(1));
                values.any(|value| test(&value))
            }
        }
    }

    /// Whether some pair passes.
    pub(super) fn some_pair<O: Outside>(
        &self,
        other: &Self,
        watch: &'a Watch<'a>,
        test: impl Fn(&Val<'a>, &Val<'a>) -> bool,
    ) -> bool {
        match (self, other) {
            (Self::One(left), right) => right.some::<O>(watch, |right| test(left, right)),
            (left, Self::One(right)) => left.some::<O>(watch, |left| test(left, right)),
            (left, right) => {
                // The right side is only read again when it is longer than what
                // is held of it.
                let (short, mut first) = start_of(right.iter::<O>(watch), HELD);
                let mut left = left.iter::<O>(watch);
                loop {
                    let held: Vec<_> = left.by_ref().take(HELD).collect();
                    if held.is_empty() || !watch.go_on(1) {
                        return false;
                    }
                    let passes = |right: &Val<'a>| {
                        watch.go_on(held.len()) && held.iter().any(|left| test(left, right))
                    };
                    let found = match (&short, first.take()) {
                        (Some(short), _) => short.iter().any(passes),
                        (None, Some(mut all)) => all.any(|right| passes(&right)),
                        (None, None) => right.some::<O>(watch, passes),
                    };
                    if found {
                        return true;
                    }
                }
            }
        }
    }

    fn numbers<O: Outside>(&self, watch: &'a Watch<'a>) -> Iter<'_, Option<Number>> {
        Box::new(self.iter::<O>(watch).map(|value| as_number(&value)))
    }
}

/// Reads the start of a fan: either all of it, when it has no more than `held`
/// values, or an iterator that goes through all of it.
fn start_of<'v, T: 'v>(
    mut values: Iter<'v, T>,
    held: usize,
) -> (Option<Vec<T>>, Option<Iter<'v, T>>) {
    let mut start: Vec<_> = values.by_ref().take(held).collect();
    match values.next() {
        None => (Some(start), None),
        Some(next) => {
            start.push(next);
            (None, Some(Box::new(start.into_iter().chain(values))))
        }
    }
}

pub(super) fn as_number(value: &Val<'_>) -> Option<Number> {
    match value {
        Val::Number(number) => Some(*number),
        _ => None,
    }
}

pub(super) fn calculated<'a>(number: Option<Number>) -> Val<'a> {
    number.map_or(Val::NoNumber, Val::Number)
}

// ----------------------------------------------------------------------- paths

/// Follows the steps that the picker does not know.
pub(super) fn walk<'a, O: Outside>(
    start: Val<'a>,
    steps: &'a [FieldStep],
    watch: &'a Watch<'a>,
) -> Values<'a> {
    match follow::<O>(start, steps, watch) {
        (value, None) => Values::One(value),
        (array, Some(rest)) => Values::Items { array, rest },
    }
}

/// What steps without `[*]` lead to, as the picker would find it.
pub(super) fn inside<'a, O: Outside>(
    value: Val<'a>,
    steps: &[FieldStep],
    watch: &'a Watch<'a>,
) -> Val<'a> {
    follow::<O>(value, steps, watch).0
}

/// The same for steps that a picker takes.
pub(super) fn follow_picked<'a, O: Outside>(
    value: Val<'a>,
    steps: &[PathStep],
    watch: &'a Watch<'a>,
) -> Val<'a> {
    steps.iter().fold(value, |value, step| match step {
        PathStep::Key(name) => member::<O>(&value, name, watch),
        PathStep::Position(at) => item::<O>(&value, usize::try_from(*at).ok(), watch),
    })
}

/// Follows steps up to the first `[*]` on an array. The steps after it are given
/// back with the array.
fn follow<'a, 's, O: Outside>(
    mut value: Val<'a>,
    mut steps: &'s [FieldStep],
    watch: &'a Watch<'a>,
) -> (Val<'a>, Option<&'s [FieldStep]>) {
    while let Some((step, rest)) = steps.split_first() {
        steps = rest;
        value = match step {
            FieldStep::Each if value.kind() == Some(ValueKind::Array) => {
                return (value, Some(rest));
            }
            FieldStep::Each => nothing(&value),
            step => step_into::<O>(&value, step, watch),
        };
    }
    (value, None)
}

/// The values of [`Values::Items`], with one entry for each `[*]` that is being
/// gone through.
struct Walk<'a, O> {
    open: Vec<(Iter<'a, Val<'a>>, &'a [FieldStep])>,
    watch: &'a Watch<'a>,
    outside: PhantomData<O>,
}

impl<'a, O: Outside> Walk<'a, O> {
    fn new(array: &Val<'a>, rest: &'a [FieldStep], watch: &'a Watch<'a>) -> Self {
        let mut walk = Self {
            open: Vec::new(),
            watch,
            outside: PhantomData,
        };
        walk.enter(array, rest);
        walk
    }

    fn enter(&mut self, array: &Val<'a>, rest: &'a [FieldStep]) {
        if let Some(items) = array.items::<O>(self.watch) {
            self.open.push((Box::new(items), rest));
        }
    }
}

impl<'a, O: Outside> Iterator for Walk<'a, O> {
    type Item = Val<'a>;

    fn next(&mut self) -> Option<Val<'a>> {
        loop {
            let (items, steps) = self.open.last_mut()?;
            let Some(item) = items.next() else {
                self.open.pop();
                continue;
            };
            match follow::<O>(item, steps, self.watch) {
                (value, None) => return Some(value),
                (array, Some(rest)) => self.enter(&array, rest),
            }
        }
    }
}

/// What a step leads to that does not fit the value.
fn nothing<'a>(value: &Val<'a>) -> Val<'a> {
    match value {
        Val::NoNumber => Val::NoNumber,
        _ => Val::Missing,
    }
}

fn step_into<'a, O: Outside>(value: &Val<'a>, step: &FieldStep, watch: &'a Watch<'a>) -> Val<'a> {
    match step {
        FieldStep::Key(name) => member::<O>(value, name, watch),
        FieldStep::Position(at) => {
            let from_start = match usize::try_from(*at) {
                Ok(at) => Some(at),
                // From the end. The items are counted, not kept.
                Err(_) => value.items::<O>(watch).and_then(|items| {
                    let from_end = usize::try_from(at.unsigned_abs()).ok()?;
                    items.count().checked_sub(from_end)
                }),
            };
            item::<O>(value, from_start, watch)
        }
        FieldStep::Each => nothing(value),
    }
}

fn member<'a, O: Outside>(value: &Val<'a>, name: &str, watch: &'a Watch<'a>) -> Val<'a> {
    let Some((ValueKind::Object, json)) = value.json() else {
        return nothing(value);
    };
    let is_named = |key: &[u8]| {
        // Most names have no escape, so they need not be decoded.
        let inner = &key[1..key.len() - 1];
        inner == name.as_bytes() && !inner.contains(&b'\\')
            || inner.contains(&b'\\') && O::decode(key) == *name
    };
    O::children(json, watch)
        .filter(|child| child.key.is_some_and(|key| is_named(&json[key.range()])))
        .last()
        .map_or(Val::Missing, |child| value.part(child.value))
}

/// The item at a position from the start.
fn item<'a, O: Outside>(value: &Val<'a>, at: Option<usize>, watch: &'a Watch<'a>) -> Val<'a> {
    let found = at.and_then(|at| value.items::<O>(watch)?.nth(at));
    found.unwrap_or_else(|| nothing(value))
}

// ---------------------------------------------------------------- calculations

/// A chain of operators, from left to right, with a fan somewhere in it. `None`
/// is "no number" everywhere.
pub(super) struct Calculation<'a> {
    /// What stands before the first fan.
    start: Option<Number>,
    fans: Vec<Step<'a>>,
}

struct Step<'a> {
    /// `None` when the chain starts with this fan.
    operator: Option<Arithmetic>,
    fan: Values<'a>,
    /// The single values between this fan and the next one.
    then: Vec<(Arithmetic, Option<Number>)>,
}

impl Step<'_> {
    fn apply(&self, before: Option<Number>, value: Option<Number>) -> Option<Number> {
        let start = match self.operator {
            None => value,
            Some(operator) => calculate(before, operator, value),
        };
        let mut then = self.then.iter();
        then.try_fold(start?, |result, (operator, value)| {
            calculate(Some(result), *operator, *value)
        })
    }
}

fn calculate(a: Option<Number>, operator: Arithmetic, b: Option<Number>) -> Option<Number> {
    a?.calculate(operator, b?)
}

/// Calculates from left to right. A fan on one side gives a fan, and fans on both
/// sides give one value for each pair. All values have been [read](Val::read).
pub(super) fn calculation<'a>(
    first: Values<'a>,
    others: impl Iterator<Item = (Arithmetic, Values<'a>)>,
) -> Values<'a> {
    let mut start = None;
    let mut fans: Vec<Step<'a>> = Vec::new();
    let mut add = |operator: Option<Arithmetic>, values| match (values, fans.last_mut()) {
        (Values::One(value), Some(step)) => {
            step.then
                .extend(operator.map(|operator| (operator, as_number(&value))));
        }
        (Values::One(value), None) => {
            start = match operator {
                None => as_number(&value),
                Some(operator) => calculate(start, operator, as_number(&value)),
            };
        }
        (fan, _) => fans.push(Step {
            operator,
            fan,
            then: Vec::new(),
        }),
    };
    add(None, first);
    for (operator, values) in others {
        add(Some(operator), values);
    }
    if fans.is_empty() {
        Values::One(calculated(start))
    } else {
        Values::Calculated(Calculation { start, fans })
    }
}

/// The results of a calculation, one for each choice of values from its fans.
///
/// Each fan that is being gone through holds some results of the part before it.
/// All of them together hold at most [`HELD`], or one for each fan when there are
/// more fans than that. As many values are held of the fans that have no more, so
/// that these are read only once.
struct Results<'v, 'a, O> {
    steps: &'v [Step<'a>],
    /// The fans being gone through, the last one on top.
    open: Vec<Open<'v>>,
    /// What is known of each fan that was entered before.
    known: Vec<Known>,
    /// The most results that one fan holds.
    held_each: usize,
    watch: &'a Watch<'a>,
    outside: PhantomData<O>,
}

#[derive(Clone)]
enum Known {
    Nothing,
    /// All values of a short fan.
    Short(Rc<[Option<Number>]>),
    /// It has too many values to hold them.
    Long,
}

struct Open<'v> {
    /// Results of the part before this fan. Never empty.
    before: Vec<Option<Number>>,
    /// The next one of them to be used with `value`.
    at: usize,
    value: Option<Number>,
    values: Iter<'v, Option<Number>>,
}

impl Open<'_> {
    fn next(&mut self, step: &Step<'_>) -> Option<Option<Number>> {
        if self.at == self.before.len() {
            self.value = self.values.next()?;
            self.at = 0;
        }
        self.at += 1;
        Some(step.apply(self.before[self.at - 1], self.value))
    }
}

impl<'v, 'a, O: Outside> Results<'v, 'a, O> {
    /// `held` is [`HELD`], but for tests.
    fn new(calculation: &'v Calculation<'a>, held: usize, watch: &'a Watch<'a>) -> Self {
        let steps = &calculation.fans[..];
        let mut results = Self {
            steps,
            open: Vec::new(),
            known: vec![Known::Nothing; steps.len()],
            held_each: (held / steps.len().max(1)).max(1),
            watch,
            outside: PhantomData,
        };
        results.enter(vec![calculation.start]);
        results
    }

    /// Starts to go through the next fan.
    fn enter(&mut self, before: Vec<Option<Number>>) {
        let level = self.open.len();
        let fan = &self.steps[level].fan;
        let values = match &self.known[level] {
            Known::Short(values) => all_of(values.clone()),
            Known::Long => fan.numbers::<O>(self.watch),
            Known::Nothing => match start_of(fan.numbers::<O>(self.watch), self.held_each) {
                (Some(short), _) if short.is_empty() => {
                    // Without a value here there is no result at all.
                    self.open.clear();
                    return;
                }
                (Some(short), _) => {
                    let short: Rc<[_]> = short.into();
                    self.known[level] = Known::Short(short.clone());
                    all_of(short)
                }
                (None, all) => {
                    self.known[level] = Known::Long;
                    all.unwrap_or_else(|| fan.numbers::<O>(self.watch))
                }
            },
        };
        self.open.push(Open {
            at: before.len(),
            before,
            value: None,
            values,
        });
    }
}

fn all_of<'v>(values: Rc<[Option<Number>]>) -> Iter<'v, Option<Number>> {
    Box::new((0..values.len()).map(move |at| values[at]))
}

impl<O: Outside> Iterator for Results<'_, '_, O> {
    type Item = Option<Number>;

    fn next(&mut self) -> Option<Option<Number>> {
        loop {
            if !self.watch.go_on(1) {
                return None;
            }
            let level = self.open.len().checked_sub(1)?;
            let (step, open) = (&self.steps[level], &mut self.open[level]);
            if level + 1 == self.steps.len() {
                if let Some(result) = open.next(step) {
                    return Some(result);
                }
                self.open.pop();
                continue;
            }
            let results = iter::from_fn(|| open.next(step));
            let before: Vec<_> = results.take(self.held_each).collect();
            if before.is_empty() {
                self.open.pop();
            } else {
                self.enter(before);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::cond::stand_in::StandIn;

    const EACH: [FieldStep; 1] = [FieldStep::Each];

    /// One that never stops, for as long as a test may need it.
    fn watch() -> &'static Watch<'static> {
        Box::leak(Box::new(Watch::new(Box::leak(Box::default()))))
    }

    fn read<'a>(value: Val<'a>, watch: &'a Watch<'a>) -> Val<'a> {
        value.read::<StandIn>(watch)
    }

    /// As in the product.
    const HELD_HERE: usize = 1024;

    #[test]
    fn what_a_calculation_holds_does_not_grow_with_its_pairs() {
        let list = format!("[{}2]", "1,".repeat(4_999));
        let fan = || walk::<StandIn>(Val::Json(ValueKind::Array, list.as_bytes()), &EACH, watch());
        for fans in [2, 3, 50] {
            let others = (1..fans).map(|_| (Arithmetic::Add, fan().map(watch(), read)));
            let sum = calculation(fan().map(watch(), read), others);
            let Values::Calculated(sum) = sum else {
                panic!("a fan");
            };
            let mut results = Results::<StandIn>::new(&sum, HELD_HERE, watch());
            for _ in 0..100_000 {
                assert!(results.next().is_some());
                let before = results.open.iter().map(|open| open.before.capacity());
                let known = results.known.iter().map(|known| match known {
                    Known::Short(values) => values.len(),
                    _ => 0,
                });
                let held: usize = before.chain(known).sum();
                assert!(held <= 2 * HELD_HERE, "{held} with {fans} fans");
            }
        }
    }

    /// To read a fan again can mean to go through a whole record again.
    #[test]
    fn a_short_fan_is_read_once() {
        thread_local! {
            static READ: Cell<usize> = const { Cell::new(0) };
        }
        let list = |length: usize| format!("[{}1]", "1,".repeat(length - 1));
        let (long, short, longer) = (list(20 * HELD), list(HELD), list(HELD + 1));
        let fan = |list: &'static str| {
            let array = Val::Json(ValueKind::Array, list.as_bytes());
            walk::<StandIn>(array, &EACH, watch()).map(watch(), |value, watch| {
                READ.set(READ.get() + 1);
                value.read::<StandIn>(watch)
            })
        };
        let leak = |list: String| -> &'static str { Box::leak(list.into_boxed_str()) };
        let (long, short, longer) = (leak(long), leak(short), leak(longer));
        let reads = |test: &dyn Fn()| {
            READ.set(0);
            test();
            READ.get()
        };

        let pairs = |left, right| {
            assert!(!fan(left).some_pair::<StandIn>(&fan(right), watch(), |_, _| false));
        };
        assert_eq!(reads(&|| pairs(long, short)), 21 * HELD);
        assert_eq!(reads(&|| pairs(short, long)), 21 * HELD);
        // A longer one is read once for each part of the other one.
        let parts = 20 * (HELD + 1);
        assert_eq!(reads(&|| pairs(long, longer)), 20 * HELD + parts);

        let sum = |left, right| {
            let sum = calculation(fan(left), [(Arithmetic::Add, fan(right))].into_iter());
            assert!(!sum.some::<StandIn>(watch(), |_| false));
        };
        assert_eq!(reads(&|| sum(long, "[1]")), 20 * HELD + 1);
        assert!(reads(&|| sum(long, "[]")) <= HELD);
    }

    /// The signal is asked at least once for every 4,096 pairs, also when the
    /// values are held and nothing is scanned.
    #[test]
    fn pairs_count_as_work() {
        let cancel = crate::cancel::Cancel::new();
        cancel.cancel();
        let list = format!("[{}1]", "1,".repeat(2_999));
        let fan = |list: &'static str, watch| {
            let array = Val::Json(ValueKind::Array, list.as_bytes());
            walk::<StandIn>(array, &EACH, watch).map(watch, read)
        };
        let list: &'static str = Box::leak(list.into_boxed_str());
        for other in [list, "[1,2]"] {
            let watch: &'static Watch<'static> =
                Box::leak(Box::new(Watch::new(Box::leak(Box::new(cancel.clone())))));
            let pairs = Cell::new(0);
            let never = |_: &Val<'_>, _: &Val<'_>| {
                pairs.set(pairs.get() + 1);
                false
            };
            assert!(!fan(list, watch).some_pair::<StandIn>(&fan(other, watch), watch, never));
            assert!((1..=4_096).contains(&pairs.get()), "{} pairs", pairs.get());

            let watch: &'static Watch<'static> =
                Box::leak(Box::new(Watch::new(Box::leak(Box::new(cancel.clone())))));
            let others = [(Arithmetic::Add, fan(other, watch))];
            let sum = calculation(fan(list, watch), others.into_iter());
            let results = sum.numbers::<StandIn>(watch).take(10_000).count();
            assert!((1..=4_096).contains(&results), "{results} results");
        }
    }

    #[test]
    fn every_choice_of_values_is_made_once() {
        // More values than are held at once, so that each fan is gone through
        // several times.
        let numbers = |step: usize| {
            let numbers: Vec<_> = (0..70).map(|at| (at * step).to_string()).collect();
            format!("[{}]", numbers.join(","))
        };
        let lists = [numbers(1), numbers(100), numbers(10_000)];
        let fan = |at: usize| {
            let array = Val::Json(ValueKind::Array, lists[at].as_bytes());
            walk::<StandIn>(array, &EACH, watch()).map(watch(), read)
        };
        let others = [(Arithmetic::Add, fan(1)), (Arithmetic::Add, fan(2))];
        let sum = calculation(fan(0), others.into_iter());
        let results = sum.numbers::<StandIn>(watch());
        let mut sums: Vec<_> = results.map(|sum| sum.map(Number::to_json)).collect();
        assert_eq!(sums.len(), 70 * 70 * 70);
        sums.sort();
        sums.dedup();
        assert_eq!(sums.len(), 70 * 70 * 70);
    }
}
