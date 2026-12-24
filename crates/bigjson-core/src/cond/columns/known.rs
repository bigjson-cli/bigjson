//! What the summary of a column says about a test (design spec, section 8a, "How a
//! filter uses it", point 2).

use super::plan::Served;
use crate::column::Summary;
use crate::cond::figures::key_of;
use crate::cond::lexer::Comparison;
use crate::cond::program::{Operand, TestKind};
use crate::cond::tree::Literal;
use crate::kind::ValueKind;

/// A test that a summary can answer: one side is an indexed field, exactly, and the
/// other side is a literal.
pub(super) struct Question<'a> {
    pub(super) field: usize,
    asks: Asks<'a>,
}

enum Asks<'a> {
    Compare(Comparison, &'a Literal),
    In { negated: bool, list: &'a [Literal] },
}

/// The field, when the operand is one and nothing inside it. What lies in a value a
/// summary does not know.
fn exact_field<P>(operand: &Operand<P>, paths: &[Option<Served>]) -> Option<usize> {
    let Operand::Path { start, rest } = operand else {
        return None;
    };
    let served = paths.get(*start)?.as_ref()?;
    (rest.is_empty() && served.rest.is_empty()).then_some(served.field)
}

impl<'a> Question<'a> {
    pub(super) fn of<P>(test: &'a TestKind<P>, paths: &[Option<Served>]) -> Option<Self> {
        let (value, asks) = match test {
            TestKind::Compare(comparison, value, Operand::Literal(literal)) => {
                (value, Asks::Compare(*comparison, literal))
            }
            TestKind::Compare(comparison, Operand::Literal(literal), value) => {
                (value, Asks::Compare(turned(*comparison), literal))
            }
            TestKind::In {
                value,
                negated,
                list,
            } => (
                value,
                Asks::In {
                    negated: *negated,
                    list,
                },
            ),
            _ => return None,
        };
        let field = exact_field(value, paths)?;
        Some(Self { field, asks })
    }

    /// The result for all valid records whose value was kept or is missing, when it is
    /// the same for all of them and the summary shows it.
    pub(super) fn answer(&self, summary: &Summary) -> Option<bool> {
        match self.asks {
            Asks::Compare(Comparison::Equal, literal) => equals(summary, literal),
            Asks::Compare(Comparison::NotEqual, literal) => {
                equals(summary, literal).map(|equal| !equal)
            }
            Asks::Compare(comparison, literal) => orders(summary, comparison, literal),
            Asks::In { negated, list } => {
                let mut all_known = true;
                for literal in list {
                    match equals(summary, literal) {
                        Some(true) => return Some(!negated),
                        Some(false) => {}
                        None => all_known = false,
                    }
                }
                all_known.then_some(negated)
            }
        }
    }
}

/// The comparison that says the same with its sides exchanged.
fn turned(comparison: Comparison) -> Comparison {
    match comparison {
        Comparison::Greater => Comparison::Less,
        Comparison::GreaterOrEqual => Comparison::LessOrEqual,
        Comparison::Less => Comparison::Greater,
        Comparison::LessOrEqual => Comparison::GreaterOrEqual,
        same @ (Comparison::Equal | Comparison::NotEqual) => same,
    }
}

/// Whether every valid record has a text that names a moment.
fn has_only_moments(summary: &Summary) -> bool {
    summary.has_only(ValueKind::String) && !summary.other_texts && !summary.missing
}

fn equals(summary: &Summary, literal: &Literal) -> Option<bool> {
    let Literal::Moment(moment) = literal else {
        let may_be_there = key_of(literal).is_none_or(|key| summary.may_hold(key));
        return (!may_be_there).then_some(false);
    };
    // One moment is written in many ways, so the filter is not asked.
    match summary.moments {
        Some((first, last)) if (first..=last).contains(moment) => {
            (first == last && has_only_moments(summary)).then_some(true)
        }
        _ => Some(false),
    }
}

fn orders(summary: &Summary, comparison: Comparison, literal: &Literal) -> Option<bool> {
    match literal {
        // Two integers can be equal as doubles without being equal. So the border
        // itself decides nothing.
        Literal::Number(number) => {
            let only = summary.has_only(ValueKind::Number) && !summary.missing;
            let decided = range(summary.numbers, comparison, &number.as_double(), false);
            decided.filter(|&all| only || !all)
        }
        Literal::Moment(moment) => {
            let decided = range(summary.moments, comparison, moment, true);
            decided.filter(|&all| has_only_moments(summary) || !all)
        }
        // Of texts there is no smallest and no largest one here.
        Literal::String(_) | Literal::Boolean(_) | Literal::Null => None,
    }
}

/// Whether all values between the ends, or none of them, pass. `is_exact`: two
/// values that are equal here are equal.
fn range<T: PartialOrd>(
    ends: Option<(T, T)>,
    comparison: Comparison,
    border: &T,
    is_exact: bool,
) -> Option<bool> {
    let Some((low, high)) = ends else {
        return Some(false);
    };
    let (low, high) = (&low, &high);
    let (all, none) = match comparison {
        Comparison::Greater => (low > border, high < border || is_exact && high <= border),
        Comparison::GreaterOrEqual => (low > border || is_exact && low >= border, high < border),
        Comparison::Less => (high < border, low > border || is_exact && low >= border),
        Comparison::LessOrEqual => (high < border || is_exact && high <= border, low > border),
        Comparison::Equal | Comparison::NotEqual => (false, false),
    };
    (all || none).then_some(all)
}
