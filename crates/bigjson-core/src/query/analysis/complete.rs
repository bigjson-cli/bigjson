//! What can be put in at the cursor (Queries reference, 15).
//!
//! The place follows from the token before the typed part and from the bracket around it.
//! An offer that would be a mistake there is not made.

use std::cell::OnceCell;

use bigjson_text::{filter_bar, filters, queries};
use memchr::memchr2;

use super::super::hint::{FUNCTIONS, FunctionKind, METHODS, MethodKind, is_group, kinds};
use super::super::lexer::Lexical;
use super::super::tree::Method;
use super::super::{Completion, CompletionKind, Number, TextSpan};
use super::first::{from_fields, is_word};
use super::known::{Fields, Finder, Kinds, Known, note};
use super::shown;
use super::structure::{Callee, Role, Structure};
use super::work::count;
use crate::cond::inside::Looks;
use crate::cond::{KnownName, Shape, Surroundings, complete_within, quoted, share_text, type_name};
use crate::kind::ContainerKind;
use crate::limits::TOP_VALUES_MAX;
use crate::profile::{Field, Profile, Scalar};

/// The most offers for one place.
const OFFERS_MAX: usize = 100;

/// The names that are offered for a function, when they are free.
const NAMES: [&str; 3] = ["x", "y", "z"];

/// The offers at the end of `text`, which is the part before the cursor.
pub(super) fn complete(
    text: &str,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Vec<Completion> {
    let structure = Structure::new(text);
    if let Some(at) = structure.open_condition() {
        return within(&structure, at, container, profile);
    }
    let Some(typed) = Typed::new(&structure) else {
        return Vec::new();
    };
    let place = place(&structure, typed.place, typed.quote.is_some());
    let fields = OnceCell::new();
    let needs_fields = matches!(
        place,
        Place::Member { .. } | Place::Key { .. } | Place::Value { compared: Some(_) }
    );
    let fields = profile
        .filter(|_| needs_fields)
        .map(|profile| fields.get_or_init(|| Fields::new(profile)));
    let end = units(text);
    let offers = Offers {
        finder: Finder::new(&structure, fields),
        structure: &structure,
        replace: TextSpan {
            start: end - units(&text[typed.start..]),
            end,
        },
        needle: Needle::new(&text[typed.start..]),
        typed,
        end,
        container,
        profile,
        begins: Vec::new(),
        holds: Vec::new(),
    };
    offers.at(&place)
}

/// The offers inside of a condition, whose token is the last one: those of conditions, with what
/// is known of its value and of the names around it (Queries reference, 15.3).
fn within(
    structure: &Structure<'_>,
    at: usize,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Vec<Completion> {
    let call = at - 1;
    let looks = match structure.callee(call) {
        Callee::Step(true) if structure.gets_the_record(call) => Looks::Record,
        Callee::Step(true) => Looks::Value,
        Callee::Method(Some(_)) if is_in_a_function(structure, at) => Looks::Item,
        _ => return Vec::new(),
    };
    let fields = profile.map(Fields::new);
    let finder = Finder::new(structure, fields.as_ref());
    let shape = |known: &Known| finder.shape(known, profile);
    let mut seen = std::collections::HashSet::new();
    let names = structure
        .functions(at)
        .flat_map(|arrow| structure.names(arrow))
        // An outer one with the same name is hidden.
        .filter(|name| seen.insert(name.text));
    let around = Surroundings {
        looks,
        value: shape(&finder.item_of(call, 0)),
        record: profile.map_or(Shape::Nothing, Shape::Records),
        names: names
            .map(|name| KnownName {
                name: name.text,
                detail: detail_of(name.role),
                value: match name.role {
                    Role::Record | Role::Item => shape(&finder.item_of(name.call, 1)),
                    Role::Position | Role::Result => Shape::Nothing,
                },
            })
            .collect(),
        container,
    };
    let (before, condition) = structure.text.split_at(structure.start(at));
    let start = units(before);
    let mut offers = complete_within(condition, &around);
    offers.truncate(OFFERS_MAX);
    for offer in &mut offers {
        offer.label = shown(offer.label.chars());
        offer.replace.start += start;
        offer.replace.end += start;
    }
    offers
}

/// What stands beside a name.
fn detail_of(role: Role) -> &'static str {
    match role {
        Role::Record => queries::NAME_RECORD.as_str(),
        Role::Item => queries::NAME_ITEM.as_str(),
        Role::Position => queries::NAME_POSITION.as_str(),
        Role::Result => queries::NAME_RESULT.as_str(),
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

// --------------------------------------------------------------- the typed part

/// What is replaced and filters the offers.
struct Typed<'a> {
    text: &'a str,
    /// Where it starts, in bytes. The end of the text when nothing is typed.
    start: usize,
    /// The number of the token that it is, or of the one that would come.
    place: usize,
    /// The quote before it, when it stands inside of a text.
    quote: Option<char>,
}

impl<'a> Typed<'a> {
    /// `None` inside of what has no offers.
    fn new(structure: &Structure<'a>) -> Option<Self> {
        let text = structure.text;
        if structure.is_in_comment {
            return None;
        }
        let count = structure.len();
        let nothing = Self {
            text: "",
            start: text.len(),
            place: count,
            quote: None,
        };
        let Some(last) = count.checked_sub(1).and_then(|last| structure.token(last)) else {
            return Some(nothing);
        };
        if last.end != text.len() {
            return Some(nothing);
        }
        match &last.kind {
            Lexical::Word => Some(Self {
                text: &text[last.start..],
                start: last.start,
                place: count - 1,
                quote: None,
            }),
            Lexical::Bad(bad) if bad.is_open => {
                let quote = text[last.start..].chars().next()?;
                matches!(quote, '"' | '\'').then(|| Self {
                    text: &text[last.start + 1..],
                    start: last.start + 1,
                    place: count - 1,
                    quote: Some(quote),
                })
            }
            Lexical::Symbol(_) => Some(nothing),
            _ => None,
        }
    }
}

// -------------------------------------------------------------------- the place

#[derive(Debug, PartialEq, Eq)]
enum Place {
    Nothing,
    /// Nothing stands before it.
    Start,
    /// Behind `$.` or a step and a `.`.
    Step,
    /// Behind `x.`: the last token of `x`, and the dot.
    Member {
        of: usize,
        dot: usize,
    },
    /// Behind `Math.`.
    Group(String),
    /// Behind `/…/.`.
    Pattern,
    /// Inside of `x["`: the last token of `x`.
    Key {
        of: usize,
    },
    Value {
        /// The last token of the left side, when it is compared by `==` or `!=`.
        compared: Option<usize>,
    },
    /// The second argument of `is(`.
    Kind,
    /// A function with one name, or with two.
    Function {
        names: usize,
    },
}

/// What can stand in place of a token, or behind the last one.
fn place(structure: &Structure<'_>, at: usize, is_in_text: bool) -> Place {
    let Some(before) = at.checked_sub(1) else {
        return if is_in_text {
            Place::Nothing
        } else {
            Place::Start
        };
    };
    if structure.word(before) == Some("in") {
        let is_behind_a_value = before > 0 && structure.ends_a_value(before - 1);
        return if is_behind_a_value {
            value(structure, at, None)
        } else {
            Place::Nothing
        };
    }
    let bracket = structure.around(at);
    // Behind a dot stands a name, or a `[` when it is a `?.`.
    let is_dotted = match structure.symbol_before(before) {
        Some(".") => true,
        Some("?.") => structure.symbol(before) != Some("["),
        _ => false,
    };
    if is_dotted && structure.symbol(before).is_some() {
        return Place::Nothing;
    }
    // A sign before a value, and one between two.
    let is_behind_a_value = before
        .checked_sub(1)
        .is_some_and(|left| structure.ends_a_value(left));
    match structure.symbol(before) {
        Some("!") if is_behind_a_value => Place::Nothing,
        Some(
            "==" | "===" | "!=" | "!==" | "?" | "??" | "&&" | "||" | "+" | "*" | "/" | "%" | "<"
            | "<=" | ">" | ">=",
        ) if !is_behind_a_value => Place::Nothing,
        // Nothing but a name stands behind a dot.
        Some("." | "?.") if is_in_text => Place::Nothing,
        Some(dot @ ("." | "?.")) => behind_a_dot(structure, before, dot),
        Some("(") => first_argument(structure, before, at),
        Some("[") if is_in_text && structure.is_access(before) => structure
            .accessed(before)
            .filter(|_| is_in_a_function(structure, at))
            .map_or(Place::Nothing, |of| Place::Key { of }),
        Some(",") => match bracket.map(|bracket| (bracket, structure.symbol(bracket))) {
            Some((bracket, Some("("))) => argument(structure, bracket, at),
            Some((bracket, Some("["))) if structure.is_list(bracket) => value(structure, at, None),
            _ => Place::Nothing,
        },
        Some("...") => match bracket.map(|bracket| (bracket, structure.symbol(bracket))) {
            Some((_, Some("{"))) => value(structure, at, None),
            Some((bracket, Some("["))) if structure.is_list(bracket) => value(structure, at, None),
            _ => Place::Nothing,
        },
        Some("==" | "===" | "!=" | "!==") => value(structure, at, before.checked_sub(1)),
        Some(
            "=>" | "[" | "${" | ":" | "?" | "??" | "&&" | "||" | "!" | "+" | "-" | "*" | "/" | "%"
            | "<" | "<=" | ">" | ">=",
        ) => value(structure, at, None),
        _ => Place::Nothing,
    }
}

/// Values stand in the bodies of functions only.
fn is_in_a_function(structure: &Structure<'_>, at: usize) -> bool {
    structure.functions(at).next().is_some()
}

fn value(structure: &Structure<'_>, at: usize, compared: Option<usize>) -> Place {
    if is_in_a_function(structure, at) {
        Place::Value { compared }
    } else {
        Place::Nothing
    }
}

fn behind_a_dot(structure: &Structure<'_>, dot: usize, symbol: &str) -> Place {
    let Some(of) = dot.checked_sub(1).filter(|of| structure.ends_a_value(*of)) else {
        return Place::Nothing;
    };
    if structure.is_behind_the_start(dot) {
        let is_step = of == 0 || structure.symbol(of) == Some(")");
        return if is_step && symbol == "." {
            Place::Step
        } else {
            Place::Nothing
        };
    }
    if !is_in_a_function(structure, dot) {
        return Place::Nothing;
    }
    match structure.word(of) {
        Some(group) if is_group(group) => {
            return if symbol == "." {
                Place::Group(format!("{group}."))
            } else {
                Place::Nothing
            };
        }
        // They are no values.
        Some("is" | "Number" | "String" | "$") => return Place::Nothing,
        _ => {}
    }
    if structure
        .token(of)
        .is_some_and(|token| matches!(token.kind, Lexical::PatternLeft))
    {
        return if symbol == "." {
            Place::Pattern
        } else {
            Place::Nothing
        };
    }
    Place::Member { of, dot }
}

/// Whether the first argument of a call is a function, and how many names it needs.
fn takes_a_function(callee: Callee) -> Option<usize> {
    match callee {
        Callee::Step(true) => Some(1),
        Callee::Method(Some(method)) => match method.what {
            MethodKind::Each(_) => Some(1),
            MethodKind::Reduce => Some(2),
            MethodKind::Keep(_) | MethodKind::Plain(_) => None,
        },
        _ => None,
    }
}

fn first_argument(structure: &Structure<'_>, bracket: usize, at: usize) -> Place {
    let callee = structure.callee(bracket);
    if let Some(names) = takes_a_function(callee) {
        return Place::Function { names };
    }
    if let Callee::Nothing = callee {
        // `map((`: the names of a function.
        let outer = bracket
            .checked_sub(1)
            .filter(|outer| structure.symbol(*outer) == Some("("));
        let is_names = outer.is_some_and(|outer| {
            let callee = structure.callee(outer);
            matches!(callee, Callee::Step(_)) || takes_a_function(callee).is_some()
        });
        return if is_names {
            Place::Nothing
        } else {
            value(structure, at, None)
        };
    }
    argument(structure, bracket, at)
}

/// An argument that is no function. How many stand before it is known for the innermost
/// bracket of the text only, and that is the one that is asked for.
fn argument(structure: &Structure<'_>, bracket: usize, at: usize) -> Place {
    let most = match structure.callee(bracket) {
        Callee::Function(Some(function)) => {
            if matches!(function.what, FunctionKind::Is) && structure.commas == 1 {
                return if is_in_a_function(structure, at) {
                    Place::Kind
                } else {
                    Place::Nothing
                };
            }
            function.most
        }
        Callee::Method(Some(method)) => method.most,
        Callee::Test => 1,
        // Its name is the mistake, not what stands in it.
        Callee::Function(None) | Callee::Method(None) => usize::MAX,
        Callee::Step(_) | Callee::Nothing => 0,
    };
    if structure.commas < most {
        value(structure, at, None)
    } else {
        Place::Nothing
    }
}

// ------------------------------------------------------------------- the offers

struct Offers<'a> {
    structure: &'a Structure<'a>,
    finder: Finder<'a>,
    typed: Typed<'a>,
    needle: Needle,
    /// The typed part, in UTF-16 units.
    replace: TextSpan,
    /// The cursor, in UTF-16 units.
    end: usize,
    container: ContainerKind,
    profile: Option<&'a Profile>,
    /// Those that begin with the typed part, and those that hold it further behind.
    begins: Vec<Completion>,
    holds: Vec<Completion>,
}

/// What a completion shows and puts in.
struct Offer {
    label: String,
    insert: String,
    detail: String,
}

impl Offer {
    fn new(label: impl Into<String>, insert: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            insert: insert.into(),
            detail: detail.into(),
        }
    }

    /// One that puts in what it shows.
    fn plain(text: &str, detail: &str) -> Self {
        Self::new(text, text, detail)
    }
}

impl<'a> Offers<'a> {
    fn at(mut self, place: &Place) -> Vec<Completion> {
        match place {
            Place::Nothing => {}
            Place::Start => self.queries(),
            Place::Step => {
                for step in ["map(", "filter(", "flatMap("] {
                    self.offer(CompletionKind::Method, step, || Offer::plain(step, ""));
                }
            }
            Place::Member { of, dot } => {
                let (known, _) = self.finder.value_before(*of, 0);
                self.members(&known, Some(*dot));
                self.methods(self.finder.kinds(&known));
            }
            Place::Key { of } => {
                let (known, _) = self.finder.value_before(*of, 0);
                self.members(&known, None);
            }
            Place::Group(group) => self.functions(group),
            Place::Pattern => self.offer(CompletionKind::Method, "test", || {
                Offer::new("test(s)", "test(", "")
            }),
            Place::Value { compared } => {
                if let Some(field) = compared.and_then(|last| self.compared_field(last)) {
                    self.values(field);
                }
                if self.typed.quote.is_none() {
                    self.names();
                    self.metas();
                    self.functions("");
                }
            }
            Place::Kind => {
                for kind in kinds() {
                    let label = format!("\"{kind}\"");
                    let insert = self.as_text(kind);
                    self.offer(CompletionKind::Type, kind, || Offer::new(label, insert, ""));
                }
            }
            Place::Function { names } => self.function(*names),
        }
        let mut offers = self.begins;
        offers.append(&mut self.holds);
        offers.truncate(OFFERS_MAX);
        offers
    }

    /// Adds an offer when its `key` fits the typed part. The offer is made only when there is
    /// room for it: a profile can have 10,000 fields.
    fn offer(&mut self, kind: CompletionKind, key: &str, make: impl FnOnce() -> Offer) {
        let Some(fit) = self.fit(key) else {
            return;
        };
        let Offer {
            label,
            insert,
            detail,
        } = make();
        let is_typed = if self.typed.quote.is_some() {
            key == self.typed.text
        } else {
            insert == self.typed.text
        };
        if !is_typed {
            let list = match fit {
                Fit::Begins => &mut self.begins,
                Fit::Holds => &mut self.holds,
            };
            list.push(Completion {
                label: shown(label.chars()),
                kind,
                detail,
                insert,
                replace: self.replace,
            });
        }
    }

    /// How a key fits, when there is room for one more that fits so.
    fn fit(&self, key: &str) -> Option<Fit> {
        if self.needle.begins(key) {
            (self.begins.len() < OFFERS_MAX).then_some(Fit::Begins)
        } else {
            let is_open = self.holds.len() < OFFERS_MAX;
            (is_open && self.needle.is_held(key)).then_some(Fit::Holds)
        }
    }

    /// The whole queries.
    fn queries(&mut self) {
        let first = self.profile.and_then(|profile| from_fields(profile).ok());
        if let Some(query) = first {
            let label = queries::START_FROM_FIELDS.as_str();
            self.offer(CompletionKind::Query, label, || {
                Offer::new(label, query, "")
            });
        }
        for start in ["$.map(r => ", "$.filter("] {
            self.offer(CompletionKind::Query, start, || Offer::plain(start, ""));
        }
    }

    /// The members of a value, behind a dot or inside of `["`.
    fn members(&mut self, known: &Known, dot: Option<usize>) {
        // Where the dot is that is replaced with a name that is no word. A `?.` stays:
        // `?.["user-agent"]`.
        let dotted = dot
            .filter(|dot| self.structure.symbol(*dot) == Some("."))
            .and_then(|dot| self.structure.token(dot))
            .map(|dot| self.end - units(&self.structure.text[dot.start..]));
        for (name, source) in self.finder.members(known) {
            if self.begins.len() == OFFERS_MAX {
                break;
            }
            // Finding out more is dear, and most do not fit.
            if self.fit(name).is_none() {
                continue;
            }
            let known = self.finder.known_from(source, 1);
            if known == Known::Unsure {
                continue;
            }
            let detail = self.describe(&known);
            if dot.is_none() {
                let insert = format!("{}]", self.as_text(name));
                self.offer(CompletionKind::Field, name, || {
                    Offer::new(name, insert, detail)
                });
            } else if is_word(name) {
                self.offer(CompletionKind::Field, name, || Offer::plain(name, &detail));
            } else {
                self.in_brackets(name, detail, dotted);
            }
        }
    }

    /// `["user-agent"]` in place of `.us`.
    fn in_brackets(&mut self, name: &str, detail: String, dotted: Option<usize>) {
        let replace = self.replace;
        self.replace.start = dotted.unwrap_or(replace.start);
        self.offer(CompletionKind::Field, name, || {
            Offer::new(name, format!("[{}]", quoted(name)), detail)
        });
        self.replace = replace;
    }

    /// The type of a value, and how many records have it when the profile tells that.
    fn describe(&self, known: &Known) -> String {
        match known {
            Known::Field(node) => {
                let field = self.finder.fields.and_then(|fields| fields.field(*node));
                field.map_or_else(String::new, |field| {
                    format!("{} · {}", type_name(field), self.share(field.presence))
                })
            }
            known => note(known).to_owned(),
        }
    }

    fn share(&self, share: f64) -> String {
        share_text(share, self.profile.is_some_and(|profile| profile.whole))
    }

    /// The methods that fit a value. All of them when nothing is known of it.
    fn methods(&mut self, kinds: Option<Kinds>) {
        for method in &METHODS {
            let fits = kinds.is_none_or(|kinds| {
                let (on_a_list, on_a_text) = works_on(method.what);
                kinds.is_list && on_a_list || kinds.is_text && on_a_text
            });
            if fits {
                self.called(CompletionKind::Method, method.name, method.signature);
            }
        }
    }

    /// The functions whose name goes on behind `group`, which is not written again.
    fn functions(&mut self, group: &str) {
        for function in &FUNCTIONS {
            if let Some(name) = function.name.strip_prefix(group) {
                self.offer(CompletionKind::Function, name, || {
                    Offer::new(function.signature, format!("{name}("), "")
                });
            }
        }
    }

    fn called(&mut self, kind: CompletionKind, name: &str, signature: &str) {
        self.offer(kind, name, || {
            let takes_nothing = signature.ends_with("()");
            let insert = if takes_nothing {
                signature.to_owned()
            } else {
                format!("{name}(")
            };
            Offer::new(signature, insert, "")
        });
    }

    /// The names that hold here, the inner ones first. An outer one with the same name is
    /// hidden.
    fn names(&mut self) {
        let mut seen = std::collections::HashSet::new();
        let structure = self.structure;
        for arrow in structure.functions(self.typed.place) {
            if self.begins.len() == OFFERS_MAX {
                break;
            }
            for name in structure.names(arrow) {
                if seen.insert(name.text) {
                    let detail = detail_of(name.role);
                    self.offer(CompletionKind::Field, name.text, || {
                        Offer::plain(name.text, detail)
                    });
                }
            }
        }
    }

    /// The fields of the record itself, in the words of the filter bar.
    fn metas(&mut self) {
        for (name, detail) in [
            ("$line", filter_bar::RECORD_NUMBER.as_str()),
            ("$bytes", filter_bar::SIZE_OF_RECORD.as_str()),
            ("$key", filters::MEMBER_NAME.as_str()),
        ] {
            if name != "$key" || self.container == ContainerKind::Object {
                self.offer(CompletionKind::Record, name, || Offer::plain(name, detail));
            }
        }
    }

    /// `x => `, or `(x, y) => `, with names that are free.
    fn function(&mut self, count: usize) {
        let structure = self.structure;
        let taken: Vec<_> = structure
            .functions(self.typed.place)
            .flat_map(|arrow| structure.names(arrow))
            .map(|name| name.text)
            .filter(|name| NAMES.contains(name))
            .collect();
        let free = NAMES.into_iter().filter(|name| !taken.contains(name));
        let names: Vec<_> = free.take(count).collect();
        let text = match &names[..] {
            _ if names.len() < count || self.typed.quote.is_some() => return,
            [name] => format!("{name} => "),
            names => format!("({}) => ", names.join(", ")),
        };
        self.offer(CompletionKind::Query, &text, || Offer::plain(&text, ""));
    }

    // --------------------------------------------------------------- the values

    /// The field on the left side of a comparison. `last` is the last token of that side.
    fn compared_field(&self, last: usize) -> Option<&'a Field> {
        let (known, start) = self.finder.value_before(last, 0);
        // In `1 + r.a == ` and in `!r.a == ` the left side is another value.
        let is_whole = !matches!(
            self.structure.symbol_before(start),
            Some("!" | "+" | "-" | "*" | "/" | "%" | "<" | "<=" | ">" | ">=" | "." | "?.")
        ) && start
            .checked_sub(1)
            .is_none_or(|before| self.structure.word(before) != Some("in"));
        match known {
            Known::Field(node) if is_whole => self.finder.fields?.field(node),
            _ => None,
        }
    }

    /// The values that a field has, the most frequent first. For numbers that are too many
    /// to be listed, some to start from.
    fn values(&mut self, field: &Field) {
        let figures = field.numbers.as_ref();
        let figures = figures.filter(|_| field.values.is_empty() && self.typed.text.is_empty());
        if let Some(numbers) = figures
            && self.typed.quote.is_none()
        {
            for (number, detail) in [
                (&numbers.minimum, filters::MINIMUM.as_str()),
                (&numbers.median, filters::MEDIAN.as_str()),
                (&numbers.p95, filters::P95.as_str()),
                (&numbers.maximum, filters::MAXIMUM.as_str()),
            ] {
                self.number(number, detail);
            }
        }
        for seen in field.values.iter().take(TOP_VALUES_MAX) {
            let detail = self.share(seen.share);
            match &seen.value {
                Scalar::String(text) => {
                    let insert = self.as_text(text);
                    self.offer(CompletionKind::Value, text, || {
                        Offer::new(quoted(text), insert, detail)
                    });
                }
                _ if self.typed.quote.is_some() => {}
                Scalar::Number(number) => self.number(number, &detail),
                Scalar::Boolean(value) => {
                    let value = value.to_string();
                    self.offer(CompletionKind::Value, &value, || {
                        Offer::plain(&value, &detail)
                    });
                }
                Scalar::Null => {
                    self.offer(CompletionKind::Value, "null", || {
                        Offer::plain("null", &detail)
                    });
                }
            }
        }
    }

    /// A number of a file can be too large for one of a query.
    fn number(&mut self, number: &str, detail: &str) {
        if Number::written(number).as_double().is_finite() {
            self.offer(CompletionKind::Value, number, || {
                Offer::plain(number, detail)
            });
        }
    }

    /// A text as it is put in: with its quotes, or behind the quote that is typed.
    fn as_text(&self, text: &str) -> String {
        let whole = quoted(text);
        match self.typed.quote {
            None => whole,
            Some('\'') => {
                let inside = &whole[1..whole.len() - 1];
                let inside = inside.replace("\\\"", "\"").replace('\'', "\\'");
                format!("{inside}'")
            }
            Some(_) => whole[1..].to_owned(),
        }
    }
}

/// Whether a method works on lists, and whether on texts (Queries reference, 8).
fn works_on(method: MethodKind) -> (bool, bool) {
    match method {
        MethodKind::Each(_) | MethodKind::Keep(_) | MethodKind::Reduce => (true, false),
        MethodKind::Plain(method) => match method {
            Method::Includes | Method::At | Method::Slice => (true, true),
            Method::Concat | Method::Join => (true, false),
            Method::EndsWith
            | Method::PadStart
            | Method::ReplaceAll
            | Method::Split
            | Method::StartsWith
            | Method::ToLowerCase
            | Method::ToUpperCase
            | Method::Trim => (false, true),
        },
    }
}

// ------------------------------------------------------------------- the filter

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fit {
    Begins,
    /// Behind a `_`, a `-`, or where a small letter stands before a capital one.
    Holds,
}

/// What is typed, in lower case.
struct Needle {
    letters: Vec<char>,
    /// For each place in it: how many letters before it are also its first ones. So a letter
    /// of a name is not looked at again when the next ones differ.
    again: Vec<usize>,
}

impl Needle {
    fn new(typed: &str) -> Self {
        let letters: Vec<_> = typed.chars().flat_map(char::to_lowercase).collect();
        let mut again = vec![0; letters.len()];
        let mut same = 0;
        for at in 1..letters.len() {
            count(1);
            while same > 0 && letters[at] != letters[same] {
                same = again[same - 1];
            }
            same += usize::from(letters[at] == letters[same]);
            again[at] = same;
        }
        Self { letters, again }
    }

    fn begins(&self, word: &str) -> bool {
        let mut letters = word.chars().flat_map(char::to_lowercase);
        self.letters.iter().all(|letter| {
            count(1);
            letters.next() == Some(*letter)
        })
    }

    /// Whether a part of a word begins with it that is not the first one.
    fn is_held(&self, word: &str) -> bool {
        // A profile can have 40 MB of names. The many that lack a letter of the typed part are
        // passed over at the speed of the memory.
        let some = [
            self.letters.last(),
            self.letters.get(self.letters.len() / 2),
        ];
        if some
            .into_iter()
            .flatten()
            .any(|letter| lacks(word, *letter))
        {
            return false;
        }
        if word.is_ascii() {
            return self.is_held_in_ascii(word.as_bytes());
        }
        // It is shorter than the word. A letter has at most four times the bytes in lower case.
        if self.letters.is_empty() || self.letters.len() > 4 * word.len() {
            return false;
        }
        // For each letter whether a part begins there.
        let mut parts = Vec::with_capacity(word.len());
        let mut before = None;
        let mut same = 0;
        for character in word.chars() {
            let mut is_part = match before {
                Some('_' | '-') => true,
                Some(before) => char::is_lowercase(before) && character.is_uppercase(),
                None => false,
            };
            before = Some(character);
            for letter in character.to_lowercase() {
                count(1);
                parts.push(std::mem::take(&mut is_part));
                while same > 0 && self.letters[same] != letter {
                    same = self.again[same - 1];
                }
                same += usize::from(self.letters[same] == letter);
                if same == self.letters.len() {
                    if parts[parts.len() - same] {
                        return true;
                    }
                    same = self.again[same - 1];
                }
            }
        }
        false
    }

    /// The same for nearly all names, without a list of their parts.
    fn is_held_in_ascii(&self, word: &[u8]) -> bool {
        let length = self.letters.len();
        if length == 0 || length >= word.len() {
            return false;
        }
        let mut same = 0;
        for (at, byte) in word.iter().enumerate() {
            count(1);
            let letter = char::from(byte.to_ascii_lowercase());
            while same > 0 && self.letters[same] != letter {
                same = self.again[same - 1];
            }
            same += usize::from(self.letters[same] == letter);
            if same == length {
                // Where it begins, and what stands before that.
                let start = at + 1 - length;
                let before = start.checked_sub(1).map(|before| word[before]);
                let is_part = before.is_some_and(|before| {
                    matches!(before, b'_' | b'-')
                        || before.is_ascii_lowercase() && word[start].is_ascii_uppercase()
                });
                if is_part {
                    return true;
                }
                same = self.again[same - 1];
            }
        }
        false
    }
}

/// Whether a word surely lacks a letter, which is in lower case. `false` says nothing.
fn lacks(word: &str, letter: char) -> bool {
    match u8::try_from(letter) {
        // `K` for Kelvin and `İ` have these in lower case, and are not ASCII.
        Ok(b'k' | b'i') if !word.is_ascii() => false,
        Ok(byte) if byte.is_ascii() => {
            memchr2(byte, byte.to_ascii_uppercase(), word.as_bytes()).is_none()
        }
        _ => word.is_ascii(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_other_letter_is_ascii_in_lower_case() {
        let others = ('\u{80}'..=char::MAX).filter(|letter| {
            let mut lower = letter.to_lowercase();
            lower.any(|letter| letter.is_ascii())
        });
        assert_eq!(others.collect::<String>(), "\u{130}\u{212a}");
    }

    #[test]
    fn a_word_fits_at_its_parts() {
        for (word, typed, expected) in [
            ("user", "", Some(Fit::Begins)),
            ("user", "us", Some(Fit::Begins)),
            ("User", "us", Some(Fit::Begins)),
            ("user_agent", "ag", Some(Fit::Holds)),
            ("user-agent", "ag", Some(Fit::Holds)),
            ("userAgent", "ag", Some(Fit::Holds)),
            ("userAgent", "agents", None),
            ("user.agent", "ag", None),
            ("USERAGENT", "ag", None),
            ("user", "ser", None),
            ("größeÄra", "är", Some(Fit::Holds)),
            ("", "a", None),
            // What is typed holds its own beginning.
            ("x_a_a_a_b", "a_a_b", Some(Fit::Holds)),
            ("xa_a_ab", "a_ab", Some(Fit::Holds)),
            ("aa-aab", "aab", Some(Fit::Holds)),
            ("x_aaab", "aab", None),
            ("a_KEY", "key", Some(Fit::Holds)),
            ("aKEY-é", "key", Some(Fit::Holds)),
            ("aKEY", "ey", None),
            ("a_b", "é", None),
            // The Kelvin sign is a `k` in lower case.
            ("a_\u{212a}b", "kb", Some(Fit::Holds)),
            ("a_kb", "\u{212a}b", Some(Fit::Holds)),
            ("é_b\u{212a}", "bk", Some(Fit::Holds)),
            ("é_b\u{212a}", "bx", None),
            ("é_B", "b", Some(Fit::Holds)),
            // Two letters in lower case.
            ("a_İb", "i̇b", Some(Fit::Holds)),
        ] {
            let needle = Needle::new(typed);
            let found = if needle.begins(word) {
                Some(Fit::Begins)
            } else {
                needle.is_held(word).then_some(Fit::Holds)
            };
            assert_eq!(found, expected, "{word} {typed}");
        }
    }
}
