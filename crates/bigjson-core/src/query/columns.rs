//! The columns of a table, which the text of a query tells (Queries reference, "Tables").

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use super::tree::{Each, Expr, Item, LinkKind, Member, Method, Node, Step, StepKind, Tree};
use super::{Query, QueryError};

/// A column of a table: the names that lead to its value in an output.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TableColumn {
    /// At least one.
    pub path: Vec<String>,
}

impl TableColumn {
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
    /// The text tells none, or two with one name.
    pub fn columns(&self) -> Result<Vec<TableColumn>, QueryError> {
        let fail = |message: String| QueryError {
            message,
            span: Some(self.deciding),
        };
        let columns = columns_of(self.tree.deciding_step()).ok_or_else(|| {
            fail("A table needs a query that ends in {…} with fixed names.".to_owned())
        })?;
        let mut names = HashSet::with_capacity(columns.len());
        for column in &columns {
            let name = column.name();
            if names.contains(&name) {
                return Err(fail(format!("Two columns have the name \"{name}\"")));
            }
            names.insert(name);
        }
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

fn columns_of(step: &Step) -> Option<Vec<TableColumn>> {
    let body = &step.function.body;
    match step.kind {
        StepKind::Filter => None,
        StepKind::Map => shape(body),
        StepKind::FlatMap => shape(body).or_else(|| shape_of_items(body)),
    }
}

/// The columns that the body of a function gives when it is a fixed object, which has at
/// least one. For the list of a `flatMap` see [`shape_of_items`].
pub(super) fn shape(node: &Node) -> Option<Vec<TableColumn>> {
    let mut columns = Vec::new();
    add(&members(node)?, &mut Vec::new(), &mut columns);
    Some(columns)
}

/// The columns that each item of a fixed list has.
pub(super) fn shape_of_items(node: &Node) -> Option<Vec<TableColumn>> {
    match &node.expr {
        Expr::List(items) => {
            let mut columns = None;
            for item in items {
                let Item::One(node) = item else {
                    return None;
                };
                let found = shape(node)?;
                if *columns.get_or_insert_with(|| found.clone()) != found {
                    return None;
                }
            }
            columns
        }
        Expr::Chain(first, links) => {
            for link in links.iter().rev() {
                match &link.kind {
                    // They hand on some of the items.
                    LinkKind::Each(Each::Filter, _) | LinkKind::Method(Method::Slice, _) => {}
                    LinkKind::Each(Each::Map, function) => return shape(&function.body),
                    LinkKind::Each(Each::FlatMap, function) => {
                        let body = &function.body;
                        return shape(body).or_else(|| shape_of_items(body));
                    }
                    _ => return None,
                }
            }
            shape_of_items(first)
        }
        _ => None,
    }
}

/// A member of a fixed object.
struct Field<'a> {
    name: &'a str,
    /// Its own members when it is a fixed object itself. Otherwise it is one column.
    members: Vec<Field<'a>>,
}

/// The members of a fixed object, each name once: at its first place, with its last value.
fn members<'a>(node: &'a Node) -> Option<Vec<Field<'a>>> {
    let Expr::Object(all) = &node.expr else {
        return None;
    };
    let mut fields = Vec::new();
    let mut places = HashMap::new();
    let mut put = |field: Field<'a>| match places.entry(field.name) {
        Entry::Occupied(place) => fields[*place.get()] = field,
        Entry::Vacant(place) => {
            place.insert(fields.len());
            fields.push(field);
        }
    };
    for member in all {
        match member {
            Member::Named(name, value) => put(Field {
                name,
                members: members(value).unwrap_or_default(),
            }),
            Member::Spread(value) => members(value)?.into_iter().for_each(&mut put),
        }
    }
    (!fields.is_empty()).then_some(fields)
}

fn add(fields: &[Field<'_>], path: &mut Vec<String>, columns: &mut Vec<TableColumn>) {
    for field in fields {
        path.push(field.name.to_owned());
        if field.members.is_empty() {
            columns.push(TableColumn { path: path.clone() });
        } else {
            add(&field.members, path, columns);
        }
        path.pop();
    }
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
                message: if twice.is_empty() {
                    "A table needs a query that ends in {…} with fixed names.".to_owned()
                } else {
                    format!("Two columns have the name \"{twice}\"")
                },
                span: place,
            });
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn a_column_knows_its_way() {
        let query = compile("$.map(r => ({a: {\"b.c\": 1}}))").expect("it is read");
        let columns = query.columns().expect("it has columns");
        assert_eq!(columns[0].path, ["a", "b.c"]);
    }
}
