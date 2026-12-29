//! Works out the parts of a query for one record (Queries reference, sections 4 to 9).
//!
//! It calls itself only for the levels of the text, of which there are at most
//! [`QUERY_MAX_DEPTH`](crate::limits::QUERY_MAX_DEPTH), and goes over chains with a loop.
//! Each kind of node has a function of its own, so that a level takes little of the stack.

use std::borrow::Cow;
use std::rc::Rc;

use super::got::{Got, Names};
use super::places::Places;
use super::read::{
    self, add_items, each_once, from_number, is_empty, is_object, is_true, item, member, number,
    text,
};
use super::work::{Res, Work};
use crate::cond::{MetaField, Number, Pattern};
use crate::kind::ValueKind;
use crate::pass::Candidate;
use crate::query::tree::{Expr, Function, Item, Link, LinkKind, Member, Node, Part};
use crate::query::{Raw, Value};
use crate::scan;

/// What is known of the record that a query runs on.
pub(super) struct Run<'r, 'a> {
    pub(super) places: &'a Places,
    /// See [`plain_objects`](super::places::plain_objects).
    pub(super) plain_objects: &'a [usize],
    pub(super) record: &'r Candidate<'a>,
    pub(super) text: &'a [u8],
    /// What the paths of `places` lead to.
    pub(super) found: &'r [Option<scan::Value>],
    pub(super) work: &'r Work<'a>,
}

/// The names around a node, as [`Names`].
pub(super) type Scope<'f, 'e, 'a> = &'f Names<'f, 'e, 'a>;

impl<'a> Run<'_, 'a> {
    /// What the picker has found for a path.
    pub(super) fn picked(&self, path: usize) -> Option<(ValueKind, &'a [u8])> {
        let value = self.found.get(path).copied().flatten()?;
        Some((value.kind, &self.text[value.span.range()]))
    }

    /// The same as a value.
    pub(super) fn picked_value(&self, path: usize) -> Value<'a> {
        let picked = self.picked(path);
        picked.map_or(Value::Missing, |(kind, json)| {
            Value::Json(kind, Raw::Record(json))
        })
    }

    /// Runs a function with the values that it can have. It takes as many as it has names.
    pub(super) fn call<'e>(
        &self,
        function: &'a Function,
        outer: Option<Scope<'_, 'e, 'a>>,
        values: &[(&'e Value<'a>, usize)],
    ) -> Res<Got<'e, 'a>> {
        let body = &function.body;
        let first = Names::new(values[0], outer);
        if function.names == 1 {
            return self.node(body, &first);
        }
        let second = Names::new(values[1], Some(&first));
        if function.names == 2 {
            return self.node(body, &second);
        }
        self.node(body, &Names::new(values[2], Some(&second)))
    }

    pub(super) fn node<'e>(&self, node: &'a Node, names: Scope<'_, 'e, 'a>) -> Res<Got<'e, 'a>> {
        self.work.spend(1)?;
        match &node.expr {
            Expr::Undefined => Ok(Got::missing()),
            Expr::Null => Ok(Got::flat(Value::Null)),
            Expr::Boolean(value) => Ok(Got::boolean(*value)),
            Expr::Number(value) => Ok(Got::flat(Value::Number(*value))),
            Expr::Text(text) => Ok(Got::flat(Value::Text(Cow::Borrowed(text)))),
            Expr::Name(index) => Ok(names.get(*index)),
            Expr::Meta(field) => Ok(self.meta(*field)),
            Expr::Chain(first, links) => self.chain(first, links, names),
            Expr::Template(parts) => self.template(parts, names),
            Expr::List(items) => self.list(items, names),
            Expr::Object(members) => self.object(node.start, members, names),
            Expr::Not(value) => self.not(value, names),
            Expr::Negative(value) => self.negative(value, names),
            Expr::Calculation(first, others) => self.calculation(first, others, names),
            Expr::Test(test, sides) => self.test(*test, sides, names),
            Expr::And(parts) => self.first_of(parts, names, |value, work| is_empty(value, work)),
            Expr::Or(parts) => {
                self.first_of(parts, names, |value, work| Ok(!is_empty(value, work)?))
            }
            Expr::Else(parts) => self.first_of(parts, names, |value, _| Ok(!is_nothing(value))),
            Expr::Choice(parts) => self.choice(parts, names),
            Expr::Call(call, arguments) => self.function(*call, arguments, names),
            Expr::Is(value, kind) => self.is(value, *kind, names),
            Expr::Matches(pattern, value) => self.matches(pattern, value, names),
        }
    }

    fn meta<'e>(&self, field: MetaField) -> Got<'e, 'a> {
        let count = |count| Value::Number(Number::count(count));
        Got::flat(match field {
            MetaField::Line => self.record.number.map_or(Value::Missing, count),
            MetaField::Bytes => count(self.record.bytes),
            MetaField::Key => match self.record.key {
                Some(key) => Value::Text(Cow::Borrowed(key)),
                None => Value::Missing,
            },
            // No query has these.
            MetaField::Valid | MetaField::Raw => Value::Missing,
        })
    }

    #[inline(never)]
    fn chain<'e>(
        &self,
        first: &'a Node,
        links: &'a [Link],
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let (mut got, links) = match self.places.find(links) {
            None => (self.node(first, names)?, links),
            Some(place) => {
                self.work.spend_each(1 + place.links)?;
                let value = self.picked_value(place.path);
                match place.before {
                    Some((path, count)) if matches!(value, Value::Missing) => {
                        (Got::flat(self.picked_value(path)), &links[count..])
                    }
                    _ => (Got::flat(value), &links[place.links..]),
                }
            }
        };
        for link in links {
            self.work.spend(1)?;
            got = self.link(got, link, names)?;
        }
        Ok(got)
    }

    fn link<'e>(
        &self,
        got: Got<'e, 'a>,
        link: &'a Link,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        match &link.kind {
            LinkKind::Member(name) => member(got, name, self.work),
            LinkKind::At(position) => self.at(got, position, names),
            LinkKind::Method(method, arguments) => self.method(got, *method, arguments, names),
            LinkKind::Each(each, function) => self.each(got, *each, function, names),
            LinkKind::Keep(keep, condition) => self.keep(got, *keep, condition, names),
            LinkKind::Reduce(function, start) => self.reduce(got, function, start.as_ref(), names),
        }
    }

    /// `v[x]`
    #[inline(never)]
    fn at<'e>(
        &self,
        got: Got<'e, 'a>,
        position: &'a Node,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let position = self.node(position, names)?;
        if let Some(name) = text(&position, self.work)? {
            return member(got, &name, self.work);
        }
        let position = number(&position, self.work)?.and_then(Number::position);
        match position.map(usize::try_from) {
            Some(Ok(position)) if !is_object(&got) => item(got, position, self.work),
            _ => Ok(Got::missing()),
        }
    }

    #[inline(never)]
    fn template<'e>(&self, parts: &'a [Part], names: Scope<'_, 'e, 'a>) -> Res<Got<'e, 'a>> {
        let mut made = String::new();
        for part in parts {
            match part {
                Part::Text(text) => {
                    self.work.text(text.len())?;
                    made.push_str(text);
                }
                Part::Value(node) => {
                    let value = self.node(node, names)?;
                    let Some(text) = self.as_text(&value)? else {
                        return Ok(Got::missing());
                    };
                    self.work.text(text.len())?;
                    made.push_str(&text);
                }
            }
        }
        Ok(Got::flat(Value::Text(Cow::Owned(made))))
    }

    /// A value as `String` gives it. `None` for one that is not there.
    pub(super) fn as_text<'t>(&self, value: &'t Value<'a>) -> Res<Option<read::Text<'t, 'a>>> {
        use read::Text::{Long, Own, Short};
        Ok(Some(match value {
            Value::Missing => return Ok(None),
            Value::Null | Value::Json(ValueKind::Null, _) => Long("null"),
            Value::Boolean(_) | Value::Json(ValueKind::Boolean, _) => {
                Long(if is_true(value) { "true" } else { "false" })
            }
            Value::Number(number) => Own(number.to_json()),
            Value::Json(ValueKind::Number, raw) => {
                Short(std::str::from_utf8(raw.bytes()).unwrap_or_default())
            }
            Value::Text(_) | Value::Json(ValueKind::String, _) => return text(value, self.work),
            _ => return Ok(self.work.json(value)?.map(Own)),
        }))
    }

    #[inline(never)]
    fn list<'e>(&self, items: &'a [Item], names: Scope<'_, 'e, 'a>) -> Res<Got<'e, 'a>> {
        let mut made = Vec::with_capacity(items.len());
        let mut inside = 0;
        for item in items {
            match item {
                Item::One(node) => {
                    let got = self.node(node, names)?;
                    inside = inside.max(got.levels);
                    self.work.items(1)?;
                    made.push(got.into_value(self.work)?);
                }
                Item::Spread(node) => {
                    let got = self.node(node, names)?;
                    if read::is_list(&got) {
                        inside = inside.max(got.inside());
                        add_items(&mut made, got.held, self.work)?;
                    }
                }
            }
        }
        self.made_list(made, inside)
    }

    pub(super) fn made_list<'e>(&self, items: Vec<Value<'a>>, inside: usize) -> Res<Got<'e, 'a>> {
        Got::made(Value::List(Rc::new(items)), inside, self.work)
    }

    #[inline(never)]
    fn object<'e>(
        &self,
        start: usize,
        members: &'a [Member],
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let mut made = Vec::with_capacity(members.len());
        let mut inside = 0;
        for member in members {
            match member {
                Member::Named(name, node) => {
                    let got = self.node(node, names)?;
                    inside = inside.max(got.levels);
                    self.work.items(2)?;
                    made.push((Cow::Borrowed(name.as_str()), got.into_value(self.work)?));
                }
                Member::Spread(node) => {
                    let got = self.node(node, names)?;
                    if let Some(more) = read::members(&got, self.work)? {
                        inside = inside.max(got.inside());
                        if made.is_empty() {
                            made = more;
                        } else {
                            made.extend(more);
                        }
                    }
                }
            }
        }
        if self.plain_objects.binary_search(&start).is_err() {
            made = each_once(made, self.work)?;
        }
        Got::made(Value::Object(Rc::new(made)), inside, self.work)
    }

    #[inline(never)]
    fn not<'e>(&self, value: &'a Node, names: Scope<'_, 'e, 'a>) -> Res<Got<'e, 'a>> {
        let value = self.node(value, names)?;
        Ok(Got::boolean(is_empty(&value, self.work)?))
    }

    #[inline(never)]
    fn negative<'e>(&self, value: &'a Node, names: Scope<'_, 'e, 'a>) -> Res<Got<'e, 'a>> {
        let number = number(&*self.node(value, names)?, self.work)?;
        Ok(Got::flat(from_number(number.and_then(Number::negative))))
    }

    /// The first value that decides, or the last one.
    #[inline(never)]
    fn first_of<'e>(
        &self,
        parts: &'a [Node],
        names: Scope<'_, 'e, 'a>,
        decides: fn(&Value<'a>, &Work<'_>) -> Res<bool>,
    ) -> Res<Got<'e, 'a>> {
        let mut value = Got::missing();
        for part in parts {
            value = self.node(part, names)?;
            if decides(&value, self.work)? {
                break;
            }
        }
        Ok(value)
    }

    #[inline(never)]
    fn choice<'e>(&self, parts: &'a [Node; 3], names: Scope<'_, 'e, 'a>) -> Res<Got<'e, 'a>> {
        let [condition, yes, no] = parts;
        let is_no = is_empty(&*self.node(condition, names)?, self.work)?;
        self.node(if is_no { no } else { yes }, names)
    }

    #[inline(never)]
    fn matches<'e>(
        &self,
        pattern: &'a Pattern,
        value: &'a Node,
        names: Scope<'_, 'e, 'a>,
    ) -> Res<Got<'e, 'a>> {
        let value = self.node(value, names)?;
        let Some(text) = text(&value, self.work)? else {
            return Ok(Got::boolean(false));
        };
        // A search notes nothing for a text in which no match can begin.
        self.work.read(text.len())?;
        let is_match = pattern.search.is_match(&text, self.work.watch());
        // It says no when there is no work left.
        self.work.check()?;
        Ok(Got::boolean(is_match))
    }
}

/// Not there, or `null`.
pub(super) fn is_nothing(value: &Value<'_>) -> bool {
    matches!(
        value,
        Value::Missing | Value::Null | Value::Json(ValueKind::Null, _)
    )
}
