//! The columns of a table, which the text of a query tells (Queries reference, "Tables").

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use bigjson_text::Text;

use super::tree::{Each, Expr, Item, LinkKind, Member, Method, Node, Step, StepKind, Tree};
use super::{Query, QueryError};
use crate::limits::{QUERY_COLUMN_NAMES_MAX_BYTES, QUERY_COLUMNS_MAX};

/// A column of a table: the names that lead to its value in an output.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableColumn {
    /// At least one.
    pub path: Vec<String>,
}

impl TableColumn {
    fn new(path: &[&str]) -> Self {
        let path = path.iter().map(|&name| name.to_owned()).collect();
        Self { path }
    }

    /// The name in the first line: the names with a dot between them.
    #[must_use]
    pub fn name(&self) -> String {
        self.path.join(".")
    }
}

impl Query {
    /// The columns that the text tells (Queries reference, "Tables").
    ///
    /// # Errors
    ///
    /// The text tells none, or two with one name, or more than [`QUERY_COLUMNS_MAX`], or
    /// their names have more than [`QUERY_COLUMN_NAMES_MAX_BYTES`] together.
    pub fn columns(&self) -> Result<Vec<TableColumn>, QueryError> {
        let fail = |message: String| QueryError {
            message: Text::data(message),
            span: Some(self.deciding),
        };
        let fields = fields_of(self.tree.deciding_step()).ok_or_else(|| {
            fail("A table needs a query that ends in {…} with fixed names.".to_owned())
        })?;
        let mut room = Room::default();
        let mut names = HashSet::new();
        let mut columns = Vec::new();
        walk(&fields, &mut Vec::new(), &mut |path| {
            room.take(path)
                .map_err(|message| fail(message.to_owned()))?;
            let column = TableColumn::new(path);
            let name = column.name();
            if names.contains(&name) {
                return Err(fail(format!("Two columns have the name \"{name}\"")));
            }
            names.insert(name);
            columns.push(column);
            Ok(())
        })?;
        Ok(columns)
    }
}

impl Tree {
    /// The step that tells the columns: the last one that is no filter. A filter hands on
    /// what it gets. The last one when all are filters.
    pub(super) fn deciding_step(&self) -> &Step {
        let mut from_the_end = self.steps.iter().rev();
        from_the_end
            .find(|step| step.kind != StepKind::Filter)
            .or(self.steps.last())
            .expect("a query has a step")
    }
}

fn fields_of(step: &Step) -> Option<Vec<Field<'_>>> {
    let body = &step.function.body;
    match step.kind {
        StepKind::Filter => None,
        StepKind::Map => members(body),
        StepKind::FlatMap => members(body).or_else(|| members_of_items(body)),
    }
}

/// The columns that the body of a function gives when it is a fixed object, which has at
/// least one. Only the first ones when there are more than a table can have. For the list of
/// a `flatMap` see [`shape_of_items`].
#[allow(dead_code, reason = "the completion needs it")]
pub(super) fn shape(node: &Node) -> Option<Vec<TableColumn>> {
    members(node).map(|fields| first_columns(&fields))
}

/// The same for a fixed list: the columns that each of its items has.
#[allow(dead_code, reason = "the completion needs it")]
pub(super) fn shape_of_items(node: &Node) -> Option<Vec<TableColumn>> {
    members_of_items(node).map(|fields| first_columns(&fields))
}

/// What the columns of a table have taken of its limits.
#[derive(Default)]
struct Room {
    columns: usize,
    /// Of their names, with the dots in them.
    bytes: u64,
}

impl Room {
    /// Counts a column before anything is made for it. The error is its message.
    fn take(&mut self, path: &[&str]) -> Result<(), &'static str> {
        self.columns += 1;
        if self.columns > QUERY_COLUMNS_MAX {
            return Err("A table can have at most 10,000 columns");
        }
        let names: usize = path.iter().map(|name| name.len()).sum();
        self.bytes += (names + path.len() - 1) as u64;
        if self.bytes > QUERY_COLUMN_NAMES_MAX_BYTES {
            return Err("The names of these columns are too long");
        }
        Ok(())
    }
}

fn first_columns(fields: &[Field<'_>]) -> Vec<TableColumn> {
    let mut room = Room::default();
    let mut columns = Vec::new();
    // The error only ends the walk.
    let _ = walk(fields, &mut Vec::new(), &mut |path| {
        room.take(path)?;
        columns.push(TableColumn::new(path));
        Ok::<_, &str>(())
    });
    columns
}

/// The members that all items of a fixed list have.
fn members_of_items(node: &Node) -> Option<Vec<Field<'_>>> {
    match &node.expr {
        Expr::List(items) => {
            let mut all = None;
            for item in items {
                let Item::One(node) = item else {
                    return None;
                };
                let found = members(node)?;
                match &all {
                    None => all = Some(found),
                    Some(first) if *first == found => {}
                    Some(_) => return None,
                }
            }
            all
        }
        Expr::Chain(first, links) => {
            for link in links.iter().rev() {
                match &link.kind {
                    // They hand on some of the items.
                    LinkKind::Each(Each::Filter, _) | LinkKind::Method(Method::Slice, _) => {}
                    LinkKind::Each(Each::Map, function) => return members(&function.body),
                    LinkKind::Each(Each::FlatMap, function) => {
                        let body = &function.body;
                        return members(body).or_else(|| members_of_items(body));
                    }
                    _ => return None,
                }
            }
            members_of_items(first)
        }
        _ => None,
    }
}

/// A member of a fixed object. Two lists of them are equal when they give the same columns in
/// the same order.
#[derive(PartialEq, Eq)]
struct Field<'a> {
    name: &'a str,
    /// Its own members when it is a fixed object itself. Otherwise it is one column.
    members: Vec<Field<'a>>,
}

/// The members of a fixed object, each name once: at its first place, with its last value.
fn members(node: &Node) -> Option<Vec<Field<'_>>> {
    let mut members = Members::default();
    members.put_all(node)?;
    Some(members.fields)
}

#[derive(Default)]
struct Members<'a> {
    fields: Vec<Field<'a>>,
    /// Where each name stands in them.
    places: HashMap<&'a str, usize>,
}

impl<'a> Members<'a> {
    /// Puts in the members of an object, and those of its spreads at once: to gather them
    /// for each spread alone would copy them once for each level. `None` when the object is
    /// not fixed.
    fn put_all(&mut self, node: &'a Node) -> Option<()> {
        let Expr::Object(all) = &node.expr else {
            return None;
        };
        if all.is_empty() {
            return None;
        }
        for member in all {
            match member {
                Member::Named(name, value) => self.put(Field {
                    name,
                    members: members(value).unwrap_or_default(),
                }),
                Member::Spread(value) => self.put_all(value)?,
            }
        }
        Some(())
    }

    fn put(&mut self, field: Field<'a>) {
        match self.places.entry(field.name) {
            Entry::Occupied(place) => self.fields[*place.get()] = field,
            Entry::Vacant(place) => {
                place.insert(self.fields.len());
                self.fields.push(field);
            }
        }
    }
}

/// Shows the way to each column, in their order, until `see` fails. A way is no more than
/// names of the query until it is kept: together they can be gigabytes long.
fn walk<'a, E>(
    fields: &[Field<'a>],
    path: &mut Vec<&'a str>,
    see: &mut dyn FnMut(&[&'a str]) -> Result<(), E>,
) -> Result<(), E> {
    for field in fields {
        path.push(field.name);
        if field.members.is_empty() {
            see(path)?;
        } else {
            walk(&field.members, path, see)?;
        }
        path.pop();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{TextSpan, compile};

    #[test]
    fn a_column_has_all_its_names() {
        for (path, name) in [
            (&["id"][..], "id"),
            (&["who", "id"], "who.id"),
            (&["a.b", ""], "a.b."),
        ] {
            let path = path.iter().map(|&name| name.to_owned()).collect();
            assert_eq!(TableColumn { path }.name(), name);
        }
    }

    #[test]
    fn the_text_tells_the_columns() {
        for (text, expected) in [
            // The examples of the reference, 12.1.
            ("$.map(r => ({a: r.a, b: {c: r.c}}))", Ok("a, b.c")),
            ("$.map(r => ({a: r.a})).filter(x => x.a > 1)", Ok("a")),
            (
                "$.flatMap(r => r.items.map(i => ({id: r.id, sku: i.sku})))",
                Ok("id, sku"),
            ),
            ("$.flatMap(r => [{a: 1, b: 2}, {a: 3, b: 4}])", Ok("a, b")),
            ("$.map(r => ({a: 1, ...{b: 2, a: 3}}))", Ok("a, b")),
            ("$.«map»(r => r)", Err("")),
            ("$.«filter»(r => r.a == 1)", Err("")),
            ("$.«map»(r => ({...r, x: 1}))", Err("")),
            ("$.«map»(r => r.ok == true ? {a: 1} : {a: 2})", Err("")),
            ("$.map(r => ({a: r.ok == true ? 1 : 2}))", Ok("a")),
            ("$.«map»(r => ({\"a.b\": 1, a: {b: 2}}))", Err("a.b")),
            // Rule 1: the last step that is no filter decides.
            (
                "$.map(r => r).filter(r => r).map(r => ({b: 1})).filter(r => r).filter(r => r)",
                Ok("b"),
            ),
            ("$.map(r => ({b: 1})).«map»(r => r).filter(r => r)", Err("")),
            ("$.filter(r => ({a: 1})).«filter»(r => ({a: 1}))", Err("")),
            // Rule 2: a list for `flatMap` only.
            ("$.flatMap(r => ({a: 1}))", Ok("a")),
            ("$.«map»(r => [{a: 1}])", Err("")),
            // Rule 3.
            ("$.map(r => ((({a: 1}))))", Ok("a")),
            ("$.«map»(r => ({}))", Err("")),
            ("$.«map»(r => ({a: 1, ...{}}))", Err("")),
            ("$.«map»(r => ({a: 1, ...(r ? {b: 1} : {b: 2})}))", Err("")),
            (
                "$.map(r => ({a: {}, b: {...r}, c: [{d: 1}], e: ({f: {g: 1}})}))",
                Ok("a, b, c, e.f.g"),
            ),
            (
                "$.map(r => ({...{...{b: 1}}, a: {...{c: 1}, d: 2}}))",
                Ok("b, a.c, a.d"),
            ),
            ("$.map(r => ({a: {b: 1}, c: 1, a: 2}))", Ok("a, c")),
            ("$.map(r => ({a: 1, c: 1, ...{a: {b: 1}}}))", Ok("a.b, c")),
            ("$.map(r => ({r, 'x y': 1, \"\": 2}))", Ok("r, x y, ")),
            // Rule 4.
            ("$.flatMap(r => ([({a: 1})]))", Ok("a")),
            ("$.«flatMap»(r => [])", Err("")),
            ("$.«flatMap»(r => [{a: 1, b: 2}, {b: 1, a: 2}])", Err("")),
            ("$.«flatMap»(r => [{a: 1}, 1])", Err("")),
            ("$.«flatMap»(r => [...[{a: 1}]])", Err("")),
            ("$.«flatMap»(r => [[{a: 1}]])", Err("")),
            ("$.flatMap(r => r.l.flatMap(x => ({a: 1})))", Ok("a")),
            (
                "$.flatMap(r => r.l.flatMap(x => x.m.map(y => ({a: 1}))))",
                Ok("a"),
            ),
            ("$.«flatMap»(r => r.l.map(x => [{a: 1}]))", Err("")),
            (
                "$.flatMap(r => ([{a: 1}].filter(x => x)).slice(1).filter(x => x))",
                Ok("a"),
            ),
            ("$.flatMap(r => (r.l.map(x => ({a: x}))).slice(1))", Ok("a")),
            ("$.«flatMap»(r => [{a: 1}].concat([{a: 2}]))", Err("")),
            ("$.«flatMap»(r => r.l.map(x => ({a: x}))[0])", Err("")),
            ("$.«flatMap»(r => r.l.filter(x => ({a: x})))", Err("")),
            ("$.«flatMap»(r => ({a: 1}).slice(0))", Err("")),
            // Rule 5.
            (
                "$.«map»(r => ({a: {b: {c: 1}}, \"a.b\": {c: 1}}))",
                Err("a.b.c"),
            ),
            ("$.map(r => ({\"a.b\": 1, a: {c: 2}}))", Ok("a.b, a.c")),
            (
                "/* 😀 */ $.«flatMap»(r => [{\"a.b\": 1, a: {b: 2}}])",
                Err("a.b"),
            ),
        ] {
            let place = text.split_once('«').map(|(before, rest)| {
                let start = before.encode_utf16().count();
                let (inside, _) = rest.split_once('»').expect("its end");
                TextSpan {
                    start,
                    end: start + inside.len(),
                }
            });
            let query = text.replace(['«', '»'], "");
            let query = compile(&query).unwrap_or_else(|error| panic!("{text}: {error:?}"));
            let found = query.columns().map(|columns| {
                let names: Vec<_> = columns.iter().map(TableColumn::name).collect();
                names.join(", ")
            });
            let expected = expected.map(str::to_owned).map_err(|twice| QueryError {
                message: Text::data(if twice.is_empty() {
                    "A table needs a query that ends in {…} with fixed names.".to_owned()
                } else {
                    format!("Two columns have the name \"{twice}\"")
                }),
                span: place,
            });
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn a_table_has_a_limit() {
        assert_eq!(QUERY_COLUMNS_MAX, 10_000);
        let members =
            |count: usize| -> String { (0..count).map(|at| format!("c{at}:1,")).collect() };
        let error = |text: &str| {
            let query = compile(text).unwrap_or_else(|error| panic!("{error:?}"));
            let error = query.columns().expect_err("it is refused");
            (
                String::from(error.message),
                error.span.map(|span| (span.start, span.end)),
            )
        };
        let too_many = "A table can have at most 10,000 columns".to_owned();
        let (most, more) = (members(10_000), members(10_001));
        for (before, after, place) in [
            ("$.map(r=>({", "}))", (2, 5)),
            ("$.map(r=>({a:{", "}}))", (2, 5)),
            ("$.map(r=>({...{", "}}))", (2, 5)),
            ("$.flatMap(r=>r.l.map(x=>({", "})))", (2, 9)),
            // The step that decides, and no filter behind it.
            (
                "$.map(r => r).map(r => ({",
                "})).filter(r => true)",
                (14, 17),
            ),
        ] {
            let query = compile(&format!("{before}{most}{after}")).expect("it is read");
            assert_eq!(query.columns().expect("they fit").len(), 10_000, "{before}");
            let text = format!("{before}{more}{after}");
            assert_eq!(error(&text), (too_many.clone(), Some(place)), "{before}");
        }
        // A name that comes again is one column, and so are those of several objects.
        for text in [
            format!("$.map(r=>({{{most}{most}}}))"),
            format!("$.flatMap(r=>[{{{most}}},{{{most}}}])"),
        ] {
            let query = compile(&text).expect("it is read");
            assert_eq!(query.columns().expect("they fit").len(), 10_000);
        }
        // What the walk over the columns meets first.
        let twice = "\"a.b\":1,a:{b:2},";
        let place = Some((2, 5));
        let doubled = ("Two columns have the name \"a.b\"".to_owned(), place);
        assert_eq!(error(&format!("$.map(r=>({{{twice}{more}}}))")), doubled);
        assert_eq!(
            error(&format!("$.map(r=>({{{more}{twice}}}))")),
            (too_many.clone(), place)
        );
        // The 10,001st column has a name that is there: there are too many first.
        let nearly = members(9_999);
        let last = format!("$.map(r=>({{\"a.b\":1,{nearly}a:{{b:2}}}}))");
        assert_eq!(error(&last), (too_many, place));
        // Other columns side by side are none, however many they are.
        let none = "A table needs a query that ends in {…} with fixed names.";
        let text = format!("$.flatMap(r=>[{{{more}}},{{a:1}}])");
        assert_eq!(error(&text), (none.to_owned(), Some((2, 9))));
    }

    #[test]
    fn the_names_of_a_table_have_a_limit() {
        assert_eq!(QUERY_COLUMN_NAMES_MAX_BYTES, 4 * 1024 * 1024);
        // 64 columns with names of 64 KiB each, the dot included: 4 MiB. The limit counts
        // bytes, and an `é` has two.
        let object = format!("{}k", "é".repeat(32_766));
        let names: Vec<_> = (0..64).map(|at| format!("c{at:02}")).collect();
        let object = &object[..object.len() - 1];
        assert_eq!(object.len() + 1 + names[0].len(), 65_536);
        let text = |before: &str, names: &[String], after: &str| {
            let members: Vec<_> = names.iter().map(|name| format!("{name}:1")).collect();
            format!(
                "$.map(r=>({{{before}{object}:{{{}}}{after}}}))",
                members.join(",")
            )
        };
        let columns = |text: &str| {
            let query = compile(text).unwrap_or_else(|error| panic!("{error:?}"));
            query
                .columns()
                .map(|columns| columns.len())
                .map_err(|error| {
                    let span = error.span.expect("it has a place");
                    (String::from(error.message), span.start, span.end)
                })
        };
        let too_long = Err(("The names of these columns are too long".to_owned(), 2, 5));
        assert_eq!(columns(&text("", &names, "")), Ok(64));
        // One byte more, in a name of its own and in the last one.
        assert_eq!(columns(&text("", &names, ",a:1")), too_long);
        let mut longer = names.clone();
        longer[63].push('x');
        assert_eq!(columns(&text("", &longer, "")), too_long);
        // What the walk meets first, here and for the number of columns.
        let doubled = "\"a.b\":1,a:{b:2}";
        let twice = Err(("Two columns have the name \"a.b\"".to_owned(), 2, 5));
        assert_eq!(columns(&text(&format!("{doubled},"), &names, "")), twice);
        assert_eq!(columns(&text("", &names, &format!(",{doubled}"))), too_long);
        let many: String = (0..10_001).map(|at| format!("d{at}:1,")).collect();
        let too_many = Err(("A table can have at most 10,000 columns".to_owned(), 2, 5));
        assert_eq!(columns(&text(&many, &names, "")), too_many);
        assert_eq!(columns(&text("", &names, &format!(",{many}"))), too_long);
    }

    /// Nothing is made for a column before it is counted: the ways of these are 1.7 GB long.
    #[test]
    fn long_ways_are_not_built() {
        let object = "k".repeat(900);
        let members: String = (0..10_000).map(|at| format!("c{at}:1,")).collect();
        let (open, close) = (format!("{{{object}:").repeat(190), "}".repeat(190));
        for (before, after, place) in [
            ("$.map(r=>(", "))", (2, 5)),
            ("$.flatMap(r=>[", "])", (2, 9)),
        ] {
            let text = format!("{before}{open}{{{members}}}{close}{after}");
            let query = compile(&text).unwrap_or_else(|error| panic!("{error:?}"));
            let error = query.columns().expect_err("it is refused");
            assert_eq!(
                error.message.as_str(),
                "The names of these columns are too long"
            );
            assert_eq!(error.span.map(|span| (span.start, span.end)), Some(place));
            let body = &query.tree.steps[0].function.body;
            let columns = shape(body).or_else(|| shape_of_items(body));
            let columns = columns.expect("it is a fixed object or list");
            // As many as fit: each name has 190 times 901 bytes and its own two.
            assert_eq!(columns.len(), 24);
        }
    }

    /// Each member is put into the outermost object once, however deep it stands.
    #[test]
    fn spreads_in_spreads_are_one_object() {
        let spreads = |inside: &str| {
            format!(
                "$.map(r=>({}{inside}{}))",
                "{z:1,...".repeat(190),
                "}".repeat(190)
            )
        };
        let query = compile(&spreads("{a:1,z:{b:1},c:1}")).expect("it is read");
        let columns = query.columns().expect("it has columns");
        let names: Vec<_> = columns.iter().map(TableColumn::name).collect();
        assert_eq!(names, ["z.b", "a", "c"]);
        for inside in ["{}", "r", "{a:1,...r}"] {
            let query = compile(&spreads(inside)).expect("it is read");
            assert!(query.columns().is_err(), "{inside}");
        }
    }

    #[test]
    fn a_column_knows_its_way() {
        let query = compile("$.map(r => ({a: {\"b.c\": 1}}))").expect("it is read");
        let columns = query.columns().expect("it has columns");
        assert_eq!(columns[0].path, ["a", "b.c"]);
    }
}
