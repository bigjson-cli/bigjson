//! Reads a schema into a tree of nodes that records are checked with (Schema reference,
//! sections 2, 3, 7, 10 and 11).
//!
//! A schema in the text is one node, however many references lead to it. The nodes are read
//! one after another from a list that grows at its end, so nothing here is as deep as the
//! schema. First come the schemas that stand in the text by the rules: they alone have names
//! and anchors. Then the references are followed, and what they find in other places is read
//! in the same way.

use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::hash_map::Entry;

use bigjson_text::{Text, filters, schema};

use super::decimal::Decimal;
use super::formats::TextFormat;
use super::names::{Key, Name, Names};
use super::tape::{Filled, Tape};
use super::{Outline, SchemaError};
use crate::cancel::Cancel;
use crate::cond::{Number, Pattern, quoted};
use crate::kind::ValueKind;
use crate::limits::{
    SCHEMA_MAX_BYTES, SCHEMA_PATTERN_MAX_BYTES, SCHEMA_PATTERNS_MAX, SCHEMA_PATTERNS_MAX_BYTES,
};
use crate::scan::text::is_name;

// ------------------------------------------------------------------ the tree

/// The place of a schema in [`Tree::nodes`].
pub(crate) type NodeId = u32;

/// The place of a value in [`Tree::tape`].
pub(crate) type ItemId = u32;

/// A schema with everything that was found out about it once.
pub(crate) struct Tree {
    /// The text of the schema, and the values in it. Whatever a node keeps as an [`ItemId`] is
    /// written there.
    pub(crate) text: Box<[u8]>,
    pub(crate) tape: Tape,
    /// The first one is the whole schema.
    pub(crate) nodes: Vec<Node>,
    /// The numbers in `enum` and `const`, also those deep inside, in the order of the text.
    numbers: Vec<(ItemId, Number)>,
    /// The schemas with a `$dynamicAnchor`: by the resource and the number of the name.
    dynamic: HashMap<(u32, u32), NodeId>,
}

impl Tree {
    pub(crate) fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id as usize]
    }

    /// A value of the schema as it is written.
    pub(crate) fn json(&self, at: ItemId) -> &[u8] {
        self.tape.json(&self.text, at)
    }

    /// A number in `enum` or `const`.
    pub(crate) fn number(&self, at: ItemId) -> Option<Number> {
        let found = self.numbers.binary_search_by_key(&at, |number| number.0);
        found.ok().map(|index| self.numbers[index].1)
    }

    /// The schema with this `$dynamicAnchor` in a resource, if it has one.
    pub(crate) fn dynamic(&self, resource: u32, name: u32) -> Option<NodeId> {
        self.dynamic.get(&(resource, name)).copied()
    }
}

/// One schema. What it does not ask is empty.
#[derive(Default)]
pub(crate) struct Node {
    /// It is `false`.
    pub(crate) is_never: bool,
    /// Empty when there is no `type`.
    pub(crate) types: Types,
    /// The number of the resource that it stands in. That of the whole text is 0.
    pub(crate) resource: u32,
    /// `const`.
    pub(crate) only: Option<ItemId>,
    /// `enum`. It can be there and empty: then nothing fits.
    pub(crate) choices: Option<Box<[ItemId]>>,
    pub(crate) texts: Option<Box<Texts>>,
    pub(crate) numbers: Option<Box<Numbers>>,
    pub(crate) arrays: Option<Box<Arrays>>,
    pub(crate) objects: Option<Box<Objects>>,
    pub(crate) joins: Option<Box<Joins>>,
}

/// The names of `type`, as one bit for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Types(u8);

impl Types {
    /// In the order in which a message lists them.
    pub(crate) const NAMES: [&str; 7] = [
        "string", "number", "integer", "boolean", "null", "array", "object",
    ];

    pub(crate) fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether this name is among them. `number` says nothing about `integer`.
    pub(crate) fn has(self, name: &str) -> bool {
        Self::bit(name).is_some_and(|bit| self.0 & bit != 0)
    }

    fn bit(name: &str) -> Option<u8> {
        let place = Self::NAMES.iter().position(|one| *one == name);
        place.map(|place| 1 << place)
    }
}

/// The keywords for texts.
#[derive(Default)]
pub(crate) struct Texts {
    pub(crate) format: Option<TextFormat>,
    pub(crate) min_length: Option<u64>,
    pub(crate) max_length: Option<u64>,
    pub(crate) pattern: Option<Expression>,
}

/// A regular expression.
pub(crate) struct Expression {
    /// The text of `pattern`, or the member of `patternProperties` whose name it is.
    pub(crate) at: ItemId,
    pub(crate) pattern: Pattern,
}

/// The keywords for numbers.
#[derive(Default)]
pub(crate) struct Numbers {
    /// In the order of the check.
    pub(crate) bounds: Vec<Bound>,
    pub(crate) step: Option<Box<Step>>,
}

/// A keyword that compares a number.
pub(crate) struct Bound {
    pub(crate) side: Side,
    pub(crate) at: ItemId,
    pub(crate) number: Number,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    /// `minimum`.
    Least,
    /// `exclusiveMinimum`.
    Above,
    /// `maximum`.
    Most,
    /// `exclusiveMaximum`.
    Below,
}

/// `multipleOf`.
pub(crate) struct Step {
    pub(crate) at: ItemId,
    pub(crate) number: Decimal,
}

/// The keywords for arrays.
#[derive(Default)]
pub(crate) struct Arrays {
    pub(crate) min_items: Option<u64>,
    pub(crate) max_items: Option<u64>,
    /// `uniqueItems` is `true`.
    pub(crate) are_unique: bool,
    /// `prefixItems`.
    pub(crate) first: Box<[NodeId]>,
    pub(crate) items: Option<NodeId>,
    pub(crate) contains: Option<NodeId>,
    pub(crate) min_contains: Option<u64>,
    pub(crate) max_contains: Option<u64>,
}

/// Names, in the order of the schema.
pub(crate) type NameList = Box<[Box<str>]>;

/// Schemas with their names, in the order of the schema.
pub(crate) type Named = Box<[(Box<str>, NodeId)]>;

/// The keywords for objects.
#[derive(Default)]
pub(crate) struct Objects {
    pub(crate) min_properties: Option<u64>,
    pub(crate) max_properties: Option<u64>,
    pub(crate) required: NameList,
    /// `dependentRequired`, in the order of the schema.
    pub(crate) required_with: Box<[(Box<str>, NameList)]>,
    /// In a box: a map takes 48 bytes, also in all the schemas that have none.
    #[expect(
        clippy::box_collection,
        reason = "it is the map itself that is large here"
    )]
    pub(crate) properties: Option<Box<HashMap<Box<str>, NodeId>>>,
    /// `patternProperties`, in the order of the schema.
    pub(crate) patterns: Box<[(Expression, NodeId)]>,
    /// `additionalProperties`.
    pub(crate) others: Option<NodeId>,
    /// `propertyNames`.
    pub(crate) names: Option<NodeId>,
    /// `dependentSchemas`.
    pub(crate) schemas: Named,
}

/// The keywords that join schemas, and those that ask about what the others left.
#[derive(Default)]
pub(crate) struct Joins {
    /// `$ref`.
    pub(crate) to: Option<NodeId>,
    pub(crate) dynamic: Option<Dynamic>,
    pub(crate) all: Box<[NodeId]>,
    pub(crate) any: Box<[NodeId]>,
    pub(crate) one: Box<[NodeId]>,
    pub(crate) not: Option<NodeId>,
    pub(crate) when: Option<When>,
    /// `unevaluatedItems`.
    pub(crate) other_items: Option<NodeId>,
    /// `unevaluatedProperties`.
    pub(crate) other_members: Option<NodeId>,
}

/// `$dynamicRef`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dynamic {
    /// Where it leads by itself.
    pub(crate) to: NodeId,
    /// The number of its name, when that is a `$dynamicAnchor` there: then
    /// [`Tree::dynamic`] is asked for the outermost resource on the way first.
    pub(crate) name: Option<u32>,
}

/// `if`, with `then` and `else`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct When {
    pub(crate) test: NodeId,
    pub(crate) then: Option<NodeId>,
    pub(crate) otherwise: Option<NodeId>,
}

// ------------------------------------------------------------------ keywords

/// The keywords that say something, with their names.
macro_rules! keywords {
    ($($word:ident $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        enum Keyword { $($word),+ }

        impl Keyword {
            const ALL: &[Self] = &[$(Self::$word),+];

            fn named(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$word),)+
                    _ => None,
                }
            }
        }
    };
}

keywords! {
    Id "$id",
    Anchor "$anchor",
    DynamicAnchor "$dynamicAnchor",
    Ref "$ref",
    DynamicRef "$dynamicRef",
    Defs "$defs",
    Definitions "definitions",
    Type "type",
    Enum "enum",
    Const "const",
    Format "format",
    MinLength "minLength",
    MaxLength "maxLength",
    Pattern "pattern",
    Minimum "minimum",
    ExclusiveMinimum "exclusiveMinimum",
    Maximum "maximum",
    ExclusiveMaximum "exclusiveMaximum",
    MultipleOf "multipleOf",
    MinItems "minItems",
    MaxItems "maxItems",
    UniqueItems "uniqueItems",
    PrefixItems "prefixItems",
    Items "items",
    Contains "contains",
    MinContains "minContains",
    MaxContains "maxContains",
    MinProperties "minProperties",
    MaxProperties "maxProperties",
    Required "required",
    DependentRequired "dependentRequired",
    Properties "properties",
    PatternProperties "patternProperties",
    AdditionalProperties "additionalProperties",
    PropertyNames "propertyNames",
    DependentSchemas "dependentSchemas",
    AllOf "allOf",
    AnyOf "anyOf",
    OneOf "oneOf",
    Not "not",
    If "if",
    Then "then",
    Else "else",
    UnevaluatedItems "unevaluatedItems",
    UnevaluatedProperties "unevaluatedProperties",
}

/// The value of each keyword in one schema. Of a name that is there twice the last one counts.
struct Words([Option<ItemId>; Keyword::ALL.len()]);

impl Words {
    fn of(tape: &Tape, text: &[u8], at: ItemId) -> Self {
        let mut words = Self([None; Keyword::ALL.len()]);
        for kid in tape.kids(at) {
            if let Some(word) = Keyword::named(&tape.name(text, kid)) {
                words.0[word as usize] = Some(kid);
            }
        }
        words
    }

    fn get(&self, word: Keyword) -> Option<ItemId> {
        self.0[word as usize]
    }
}

// ------------------------------------------------------------------ outline

type Result<T> = std::result::Result<T, SchemaError>;

/// Cuts a schema into its values.
fn cut(text: &str) -> Result<Tape> {
    let mut tape = Tape::default();
    match tape.fill(text.as_bytes(), usize::MAX, &Cancel::new()) {
        Ok(Filled::Whole) => Ok(tape),
        Ok(_) => Err(SchemaError::NotASchema {
            reason: schema::too_long(SCHEMA_MAX_BYTES),
        }),
        Err(error) => {
            let offset = usize::try_from(error.offset).unwrap_or(text.len());
            // A fault stands before a character, or at the end.
            let before = text.get(..offset).unwrap_or(text);
            let line = before.rfind('\n').map_or(0, |end| end + 1);
            Err(SchemaError::NotJson {
                reason: error.fault,
                line: before.matches('\n').count() as u64 + 1,
                column: before[line..].encode_utf16().count() as u64 + 1,
            })
        }
    }
}

pub(super) fn outline(text: &str) -> Result<Outline> {
    let tape = cut(text)?;
    let bytes = text.as_bytes();
    let mut patterns = Vec::new();
    // A longer one is refused by its length.
    let can_be_compiled = |source: &Cow<'_, str>| source.len() as u64 <= SCHEMA_PATTERN_MAX_BYTES;
    // Any object can be a schema when a reference leads there, and references are not followed
    // here. So a text in an `enum` can be named, too.
    for (at, item) in (0..).zip(tape.items()) {
        if item.kind != ValueKind::Object {
            continue;
        }
        for kid in tape.kids(at) {
            match Keyword::named(&tape.name(bytes, kid)) {
                Some(Keyword::Pattern) => {
                    patterns.extend(tape.text(bytes, kid).filter(can_be_compiled));
                }
                Some(Keyword::PatternProperties) if tape.kind(kid) == ValueKind::Object => {
                    let names = tape.kids(kid).map(|one| tape.name(bytes, one));
                    patterns.extend(names.filter(can_be_compiled));
                }
                _ => {}
            }
        }
    }
    Ok(Outline {
        patterns: patterns.into_iter().map(Cow::into_owned).collect(),
        values: tape.len() as u64,
    })
}

// ------------------------------------------------------------------ reading

/// Objects and lists with more values than this get a table when a reference goes through
/// them. A table for each small one would take more memory than all else.
const LOOKED_THROUGH_MAX: usize = 8;

#[cfg(test)]
thread_local! {
    /// How many values were looked at to follow references.
    static LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn note_lookups(_count: usize) {
    #[cfg(test)]
    LOOKUPS.set(LOOKUPS.get() + _count);
}

/// What is inside of an object or a list that a reference went through.
enum Table<'t> {
    /// Sorted, and of two equal ones the last one behind the other. A map would take twice the
    /// room, beside that of `properties`.
    Names(Vec<(Cow<'t, str>, ItemId)>),
    Items(Vec<ItemId>),
}

/// A schema with a name, and what is in it up to the next ones.
struct Resource {
    at: ItemId,
    name: Name,
}

/// `$ref` or `$dynamicRef`, before it is followed.
struct Reference {
    from: NodeId,
    at: ItemId,
    is_dynamic: bool,
}

/// No node.
const NONE: NodeId = NodeId::MAX;

struct Reader<'t> {
    text: &'t [u8],
    tape: Tape,
    nodes: Vec<Node>,
    /// The value that each node was read from.
    places: Vec<ItemId>,
    /// The node of each value, or [`NONE`].
    node_of: Vec<NodeId>,
    numbers: Vec<(ItemId, Number)>,
    /// Whether the numbers in a value are among them.
    is_kept: Vec<bool>,
    resources: Vec<Resource>,
    names: Names,
    /// The name of a text that has none. No address finds it.
    nameless: Key,
    /// The resource with a name. Of two the one that stands first in the text.
    by_name: HashMap<Key, u32>,
    /// The schema with an `$anchor` or a `$dynamicAnchor` in a resource. Of two the first.
    anchors: HashMap<(u32, Cow<'t, str>), ItemId>,
    /// Those with a `$dynamicAnchor` alone.
    dynamic_anchors: HashMap<(u32, Cow<'t, str>), ItemId>,
    /// The number of each name that a `$dynamicRef` has.
    dynamic_names: HashMap<Cow<'t, str>, u32>,
    references: Vec<Reference>,
    tables: HashMap<ItemId, Table<'t>>,
    /// The regular expressions so far, and their bytes.
    patterns: usize,
    pattern_bytes: u64,
}

pub(super) fn read(text: &str) -> Result<Tree> {
    let tape = cut(text)?;
    if !is_schema(tape.kind(0)) {
        return Err(SchemaError::NotASchema {
            reason: schema::NOT_AN_OBJECT.clone(),
        });
    }
    Reader::new(text.as_bytes(), tape).read()
}

/// Whether a value of this kind can be a schema.
fn is_schema(kind: ValueKind) -> bool {
    matches!(kind, ValueKind::Object | ValueKind::Boolean)
}

impl<'t> Reader<'t> {
    fn new(text: &'t [u8], tape: Tape) -> Self {
        // There are never more, so none of the lists is ever made longer: that would take its
        // room twice.
        let count = |is: fn(ValueKind) -> bool| {
            let items = tape.items().iter();
            items.filter(|item| is(item.kind)).count()
        };
        let nodes = count(is_schema);
        let numbers = count(|kind| kind == ValueKind::Number);
        let (names, none) = Names::new();
        Self {
            text,
            nodes: Vec::with_capacity(nodes),
            places: Vec::with_capacity(nodes),
            node_of: vec![NONE; tape.len()],
            numbers: Vec::with_capacity(numbers),
            is_kept: vec![false; tape.len()],
            tape,
            resources: vec![Resource { at: 0, name: none }],
            nameless: none.key(),
            names,
            by_name: HashMap::new(),
            anchors: HashMap::new(),
            dynamic_anchors: HashMap::new(),
            dynamic_names: HashMap::new(),
            references: Vec::new(),
            tables: HashMap::new(),
            patterns: 0,
            pattern_bytes: 0,
        }
    }

    fn read(mut self) -> Result<Tree> {
        self.node(0, 0)?;
        let mut done = 0;
        while done < self.nodes.len() {
            self.read_node(done, true)?;
            done += 1;
        }
        // The names are all known now. What is read from here on has none.
        let mut followed = 0;
        while let Some(&Reference {
            from,
            at,
            is_dynamic,
        }) = self.references.get(followed)
        {
            self.follow(from, at, is_dynamic)?;
            followed += 1;
            while done < self.nodes.len() {
                self.read_node(done, false)?;
                done += 1;
            }
        }
        self.leads_nowhere_back()?;

        let anchors = self.dynamic_anchors.iter();
        let dynamic = anchors
            .filter_map(|((resource, name), &at)| {
                // A name that no `$dynamicRef` has is never asked for.
                let number = *self.dynamic_names.get(name)?;
                Some(((*resource, number), self.node_of[at as usize]))
            })
            .collect();
        self.nodes.shrink_to_fit();
        self.numbers.shrink_to_fit();
        self.numbers.sort_unstable_by_key(|number| number.0);
        Ok(Tree {
            text: self.text.into(),
            tape: self.tape,
            nodes: self.nodes,
            numbers: self.numbers,
            dynamic,
        })
    }

    /// The node of a value. It is read later, when it is new.
    fn node(&mut self, at: ItemId, resource: u32) -> Result<NodeId> {
        let known = self.node_of[at as usize];
        if known != NONE {
            return Ok(known);
        }
        if !is_schema(self.tape.kind(at)) {
            return Err(self.wrong(at, schema::needs_schema));
        }
        let id = NodeId::try_from(self.nodes.len()).expect("there are fewer nodes than bytes");
        self.node_of[at as usize] = id;
        self.places.push(at);
        self.nodes.push(Node {
            resource,
            ..Node::default()
        });
        Ok(id)
    }

    // -------------------------------------------------------------- faults

    /// Where a value stands, as a JSON pointer. The way is looked for from the top, once for
    /// each schema that is refused.
    fn place(&self, at: ItemId) -> String {
        const PLACE_MAX_BYTES: usize = 200;
        let mut place = String::from("#");
        let mut here = 0;
        while here != at && place.len() <= PLACE_MAX_BYTES {
            let is_list = self.tape.kind(here) == ValueKind::Array;
            let is_around = |&(_, kid): &(usize, ItemId)| at < self.tape.item(kid).next;
            let Some((position, kid)) = self.tape.kids(here).enumerate().find(is_around) else {
                break;
            };
            place.push('/');
            if is_list {
                place.push_str(&position.to_string());
            } else {
                let name = self.tape.name(self.text, kid);
                place.push_str(&name.replace('~', "~0").replace('/', "~1"));
            }
            here = kid;
        }
        if place.len() > PLACE_MAX_BYTES {
            place.truncate(place.floor_char_boundary(PLACE_MAX_BYTES));
            place.push('…');
        }
        place
    }

    fn wrong(&self, at: ItemId, message: impl FnOnce(String) -> Text) -> SchemaError {
        SchemaError::NotASchema {
            reason: message(self.place(at)),
        }
    }

    // -------------------------------------------------------------- values of keywords

    fn string(&self, at: ItemId) -> Result<Cow<'t, str>> {
        let text = self.tape.text(self.text, at);
        text.ok_or_else(|| self.wrong(at, schema::needs_text))
    }

    /// A number as it is written.
    fn written(&self, at: ItemId) -> Option<&'t str> {
        // The kind first: this is asked about lists in lists, and each is read as often as it is
        // deep otherwise.
        let is_number = self.tape.kind(at) == ValueKind::Number;
        is_number
            .then(|| std::str::from_utf8(self.tape.json(self.text, at)).ok())
            .flatten()
    }

    fn bound(&self, at: ItemId, side: Side) -> Result<Bound> {
        let written = self.written(at);
        let written = written.ok_or_else(|| self.wrong(at, schema::needs_number))?;
        Ok(Bound {
            side,
            at,
            number: Number::written(written),
        })
    }

    fn step(&self, at: ItemId) -> Result<Step> {
        let number = self.written(at).map(Decimal::written);
        let number = number.filter(|number| number.is_above_zero());
        let number = number.ok_or_else(|| self.wrong(at, schema::needs_number_above_zero))?;
        Ok(Step { at, number })
    }

    fn count(&self, at: ItemId) -> Result<u64> {
        /// The largest whole number up to which a double has all of them.
        const COUNT_MAX: u64 = (1 << 53) - 1;
        let position = self
            .written(at)
            .and_then(|written| Number::written(written).position());
        let count = position.and_then(|position| u64::try_from(position).ok());
        let count = count.ok_or_else(|| self.wrong(at, schema::needs_whole_number))?;
        Ok(count.min(COUNT_MAX))
    }

    fn types(&self, at: ItemId) -> Result<Types> {
        let is_list = self.tape.kind(at) == ValueKind::Array;
        let names: Option<Vec<Cow<'_, str>>> = if is_list {
            let names = self.tape.kids(at);
            names.map(|kid| self.tape.text(self.text, kid)).collect()
        } else {
            self.tape.text(self.text, at).map(|name| vec![name])
        };
        let names = names.filter(|names| !names.is_empty());
        let names = names.ok_or_else(|| self.wrong(at, schema::needs_type))?;
        let mut types = Types::default();
        for name in names {
            let bit = Types::bit(&name).ok_or_else(|| {
                self.wrong(at, |place| schema::unknown_type(short_name(&name), place))
            })?;
            types.0 |= bit;
        }
        Ok(types)
    }

    /// The texts of a list, in their order.
    fn texts(&self, at: ItemId) -> Result<NameList> {
        let texts: Option<Vec<Box<str>>> = (self.tape.kind(at) == ValueKind::Array)
            .then(|| {
                let texts = self.tape.kids(at);
                texts
                    .map(|kid| self.tape.text(self.text, kid).map(Box::from))
                    .collect()
            })
            .flatten();
        let texts = texts.ok_or_else(|| self.wrong(at, schema::needs_list_of_texts))?;
        Ok(texts.into())
    }

    /// The members of an object with their names, in the order of the text. A name that is
    /// there twice stands where the last one is.
    fn members(&self, at: ItemId) -> Vec<(Cow<'t, str>, ItemId)> {
        let kids = self.tape.kids(at);
        let mut members: Vec<_> = kids
            .map(|kid| (self.tape.name(self.text, kid), kid))
            .collect();
        if members.len() < 2 {
            return members;
        }
        let mut last: HashMap<&str, ItemId> = HashMap::with_capacity(members.len());
        for (name, kid) in &members {
            last.insert(name, *kid);
        }
        if last.len() < members.len() {
            let mut last: Vec<ItemId> = last.into_values().collect();
            last.sort_unstable();
            members.retain(|(_, kid)| last.binary_search(kid).is_ok());
        }
        members
    }

    fn schemas(&mut self, at: ItemId, resource: u32) -> Result<Box<[NodeId]>> {
        let is_list = self.tape.kind(at) == ValueKind::Array;
        let kids: Vec<ItemId> = if is_list {
            self.tape.kids(at).collect()
        } else {
            Vec::new()
        };
        if kids.is_empty() {
            return Err(self.wrong(at, schema::needs_list_of_schemas));
        }
        kids.into_iter()
            .map(|kid| self.node(kid, resource))
            .collect()
    }

    /// The members of an object of schemas: name, value and node.
    fn named(&mut self, at: ItemId, resource: u32) -> Result<Vec<(Cow<'t, str>, ItemId, NodeId)>> {
        if self.tape.kind(at) != ValueKind::Object {
            return Err(self.wrong(at, schema::needs_object_of_schemas));
        }
        let members = self.members(at).into_iter();
        members
            .map(|(name, kid)| Ok((name, kid, self.node(kid, resource)?)))
            .collect()
    }

    /// Compiles a regular expression, after its length was looked at: what it takes to read
    /// one has no limit in the crate.
    fn expression(&mut self, at: ItemId, source: &str) -> Result<Expression> {
        self.patterns += 1;
        if self.patterns > SCHEMA_PATTERNS_MAX {
            let max = SCHEMA_PATTERNS_MAX as u64;
            return Err(self.wrong(at, |place| schema::too_many_patterns(max, place)));
        }
        let bytes = source.len() as u64;
        if bytes > SCHEMA_PATTERN_MAX_BYTES {
            return Err(self.wrong(at, schema::pattern_too_large));
        }
        self.pattern_bytes += bytes;
        if self.pattern_bytes > SCHEMA_PATTERNS_MAX_BYTES {
            let max = SCHEMA_PATTERNS_MAX_BYTES;
            return Err(self.wrong(at, |place| schema::patterns_too_long(max, place)));
        }
        let pattern = Pattern::new(source, "").map_err(|refused| {
            // Which message of the filter it is, and not what it says.
            let is = |message: &Text| refused == *message;
            if is(&filters::PATTERN_TOO_LARGE) {
                self.wrong(at, schema::pattern_too_large)
            } else if is(&filters::LOOK_AROUND) {
                self.wrong(at, schema::look_around)
            } else if is(&filters::BACK_REFERENCES) {
                self.wrong(at, schema::back_references)
            } else {
                self.wrong(at, schema::pattern_not_valid)
            }
        })?;
        Ok(Expression { at, pattern })
    }

    /// Keeps the numbers of a value of `enum` or `const`, so that each is worked out once. A
    /// reference can lead into such a value and to another `const` there, so what was kept
    /// before is left out.
    fn keep_numbers(&mut self, at: ItemId) {
        let end = self.tape.item(at).next;
        let mut inside = at;
        while inside < end {
            if std::mem::replace(&mut self.is_kept[inside as usize], true) {
                inside = self.tape.item(inside).next;
                continue;
            }
            if let Some(written) = self.written(inside) {
                self.numbers.push((inside, Number::written(written)));
            }
            inside += 1;
        }
    }

    // -------------------------------------------------------------- one schema

    /// Reads the schema of a node. `has_name` says whether its `$id` and its anchors count.
    fn read_node(&mut self, index: usize, has_name: bool) -> Result<()> {
        let at = self.places[index];
        if self.tape.kind(at) == ValueKind::Boolean {
            self.nodes[index].is_never = self.tape.json(self.text, at) == b"false";
            return Ok(());
        }
        let words = Words::of(&self.tape, self.text, at);
        let resource = self.resource(at, &words, self.nodes[index].resource, has_name)?;
        let id = self.node_of[at as usize];
        for (word, is_dynamic) in [(Keyword::Ref, false), (Keyword::DynamicRef, true)] {
            if let Some(at) = words.get(word) {
                self.string(at)?;
                self.references.push(Reference {
                    from: id,
                    at,
                    is_dynamic,
                });
            }
        }
        for word in [Keyword::Defs, Keyword::Definitions] {
            if let Some(at) = words.get(word) {
                self.named(at, resource)?;
            }
        }
        let types = words.get(Keyword::Type).map(|at| self.types(at));
        let node = Node {
            is_never: false,
            types: types.transpose()?.unwrap_or_default(),
            resource,
            only: words.get(Keyword::Const),
            choices: self.choices(&words)?,
            texts: self.for_texts(&words)?,
            numbers: self.for_numbers(&words)?,
            arrays: self.for_arrays(&words, resource)?,
            objects: self.for_objects(&words, resource)?,
            joins: self.for_joins(&words, resource)?,
        };
        if let Some(only) = node.only {
            self.keep_numbers(only);
        }
        self.nodes[index] = node;
        Ok(())
    }

    /// The resource that a schema stands in, after its `$id` was looked at. Its anchors are
    /// noted.
    fn resource(&mut self, at: ItemId, words: &Words, around: u32, has_name: bool) -> Result<u32> {
        let mut resource = around;
        if let Some(id) = words.get(Keyword::Id) {
            let id = self.string(id)?;
            let address = before_fragment(&id);
            if has_name && !address.is_empty() {
                let base = self.resources[around as usize].name;
                let name = self.names.resolve(&base, address);
                if at == 0 {
                    self.resources[0].name = name;
                } else {
                    resource = u32::try_from(self.resources.len())
                        .expect("there are fewer resources than bytes");
                    self.resources.push(Resource { at, name });
                }
                if name.key() != self.nameless {
                    let resources = &self.resources;
                    let first = self.by_name.entry(name.key()).or_insert(resource);
                    if at < resources[*first as usize].at {
                        *first = resource;
                    }
                }
            }
        }
        for (word, is_dynamic) in [(Keyword::Anchor, false), (Keyword::DynamicAnchor, true)] {
            let Some(anchor) = words.get(word) else {
                continue;
            };
            let name = self.string(anchor)?;
            if !has_name {
                continue;
            }
            let key = (resource, name);
            if is_dynamic {
                let first = self.dynamic_anchors.entry(key.clone()).or_insert(at);
                *first = at.min(*first);
            }
            let first = self.anchors.entry(key).or_insert(at);
            *first = at.min(*first);
        }
        Ok(resource)
    }

    fn choices(&mut self, words: &Words) -> Result<Option<Box<[ItemId]>>> {
        let Some(at) = words.get(Keyword::Enum) else {
            return Ok(None);
        };
        if self.tape.kind(at) != ValueKind::Array {
            return Err(self.wrong(at, schema::needs_list));
        }
        self.keep_numbers(at);
        Ok(Some(self.tape.kids(at).collect()))
    }

    fn count_of(&self, words: &Words, word: Keyword) -> Result<Option<u64>> {
        words.get(word).map(|at| self.count(at)).transpose()
    }

    fn node_for(&mut self, words: &Words, word: Keyword, resource: u32) -> Result<Option<NodeId>> {
        let node = words.get(word).map(|at| self.node(at, resource));
        node.transpose()
    }

    fn nodes_for(&mut self, words: &Words, word: Keyword, resource: u32) -> Result<Box<[NodeId]>> {
        let nodes = words.get(word).map(|at| self.schemas(at, resource));
        Ok(nodes.transpose()?.unwrap_or_default())
    }

    fn for_texts(&mut self, words: &Words) -> Result<Option<Box<Texts>>> {
        let format = match words.get(Keyword::Format) {
            Some(at) => TextFormat::named(&self.string(at)?),
            None => None,
        };
        let pattern = match words.get(Keyword::Pattern) {
            Some(at) => {
                let source = self.string(at)?;
                Some(self.expression(at, &source)?)
            }
            None => None,
        };
        let texts = Texts {
            format,
            min_length: self.count_of(words, Keyword::MinLength)?,
            max_length: self.count_of(words, Keyword::MaxLength)?,
            pattern,
        };
        let is_there = texts.format.is_some()
            || texts.min_length.is_some()
            || texts.max_length.is_some()
            || texts.pattern.is_some();
        Ok(is_there.then(|| Box::new(texts)))
    }

    fn for_numbers(&mut self, words: &Words) -> Result<Option<Box<Numbers>>> {
        let sides = [
            (Keyword::Minimum, Side::Least),
            (Keyword::ExclusiveMinimum, Side::Above),
            (Keyword::Maximum, Side::Most),
            (Keyword::ExclusiveMaximum, Side::Below),
        ];
        let mut bounds = Vec::new();
        for (word, side) in sides {
            if let Some(at) = words.get(word) {
                bounds.push(self.bound(at, side)?);
            }
        }
        bounds.shrink_to_fit();
        let step = words.get(Keyword::MultipleOf).map(|at| self.step(at));
        let step = step.transpose()?.map(Box::new);
        let is_there = !bounds.is_empty() || step.is_some();
        Ok(is_there.then(|| Box::new(Numbers { bounds, step })))
    }

    fn for_arrays(&mut self, words: &Words, resource: u32) -> Result<Option<Box<Arrays>>> {
        const WORDS: [Keyword; 8] = [
            Keyword::MinItems,
            Keyword::MaxItems,
            Keyword::UniqueItems,
            Keyword::PrefixItems,
            Keyword::Items,
            Keyword::Contains,
            Keyword::MinContains,
            Keyword::MaxContains,
        ];
        if WORDS.iter().all(|&word| words.get(word).is_none()) {
            return Ok(None);
        }
        let are_unique = match words.get(Keyword::UniqueItems) {
            Some(at) if self.tape.kind(at) != ValueKind::Boolean => {
                // The words of JSON.
                let needs = |place| schema::needs_true_or_false(false, place, true);
                return Err(self.wrong(at, needs));
            }
            Some(at) => self.tape.json(self.text, at) == b"true",
            None => false,
        };
        Ok(Some(Box::new(Arrays {
            min_items: self.count_of(words, Keyword::MinItems)?,
            max_items: self.count_of(words, Keyword::MaxItems)?,
            are_unique,
            first: self.nodes_for(words, Keyword::PrefixItems, resource)?,
            items: self.node_for(words, Keyword::Items, resource)?,
            contains: self.node_for(words, Keyword::Contains, resource)?,
            min_contains: self.count_of(words, Keyword::MinContains)?,
            max_contains: self.count_of(words, Keyword::MaxContains)?,
        })))
    }

    fn for_objects(&mut self, words: &Words, resource: u32) -> Result<Option<Box<Objects>>> {
        const WORDS: [Keyword; 9] = [
            Keyword::MinProperties,
            Keyword::MaxProperties,
            Keyword::Required,
            Keyword::DependentRequired,
            Keyword::Properties,
            Keyword::PatternProperties,
            Keyword::AdditionalProperties,
            Keyword::PropertyNames,
            Keyword::DependentSchemas,
        ];
        if WORDS.iter().all(|&word| words.get(word).is_none()) {
            return Ok(None);
        }
        let mut objects = Objects {
            min_properties: self.count_of(words, Keyword::MinProperties)?,
            max_properties: self.count_of(words, Keyword::MaxProperties)?,
            others: self.node_for(words, Keyword::AdditionalProperties, resource)?,
            names: self.node_for(words, Keyword::PropertyNames, resource)?,
            ..Objects::default()
        };
        if let Some(at) = words.get(Keyword::Required) {
            objects.required = self.texts(at)?;
        }
        if let Some(at) = words.get(Keyword::DependentRequired) {
            if self.tape.kind(at) != ValueKind::Object {
                return Err(self.wrong(at, schema::needs_object));
            }
            let members = self.members(at).into_iter();
            objects.required_with = members
                .map(|(name, kid)| Ok((name.into(), self.texts(kid)?)))
                .collect::<Result<_>>()?;
        }
        if let Some(at) = words.get(Keyword::Properties) {
            let named = self.named(at, resource)?.into_iter();
            let named = named.map(|(name, _, node)| (name.into(), node));
            objects.properties = Some(Box::new(named.collect()));
        }
        if let Some(at) = words.get(Keyword::PatternProperties) {
            let named = self.named(at, resource)?.into_iter();
            objects.patterns = named
                .map(|(source, kid, node)| Ok((self.expression(kid, &source)?, node)))
                .collect::<Result<_>>()?;
        }
        if let Some(at) = words.get(Keyword::DependentSchemas) {
            let named = self.named(at, resource)?.into_iter();
            objects.schemas = named.map(|(name, _, node)| (name.into(), node)).collect();
        }
        Ok(Some(Box::new(objects)))
    }

    /// Where the references lead is put there later.
    fn for_joins(&mut self, words: &Words, resource: u32) -> Result<Option<Box<Joins>>> {
        const WORDS: [Keyword; 9] = [
            Keyword::Ref,
            Keyword::DynamicRef,
            Keyword::AllOf,
            Keyword::AnyOf,
            Keyword::OneOf,
            Keyword::Not,
            Keyword::If,
            Keyword::UnevaluatedItems,
            Keyword::UnevaluatedProperties,
        ];
        // Without `if` these two ask nothing, but they have to be schemas.
        let then = self.node_for(words, Keyword::Then, resource)?;
        let otherwise = self.node_for(words, Keyword::Else, resource)?;
        if WORDS.iter().all(|&word| words.get(word).is_none()) {
            return Ok(None);
        }
        let test = self.node_for(words, Keyword::If, resource)?;
        Ok(Some(Box::new(Joins {
            to: None,
            dynamic: None,
            all: self.nodes_for(words, Keyword::AllOf, resource)?,
            any: self.nodes_for(words, Keyword::AnyOf, resource)?,
            one: self.nodes_for(words, Keyword::OneOf, resource)?,
            not: self.node_for(words, Keyword::Not, resource)?,
            when: test.map(|test| When {
                test,
                then,
                otherwise,
            }),
            other_items: self.node_for(words, Keyword::UnevaluatedItems, resource)?,
            other_members: self.node_for(words, Keyword::UnevaluatedProperties, resource)?,
        })))
    }

    // -------------------------------------------------------------- references

    fn follow(&mut self, from: NodeId, at: ItemId, is_dynamic: bool) -> Result<()> {
        let reference = self.string(at)?;
        let (address, fragment) = reference.split_once('#').unwrap_or((&reference, ""));
        let around = self.nodes[from as usize].resource;
        let resource = if address.is_empty() {
            around
        } else {
            let base = self.resources[around as usize].name;
            let key = self.names.resolve(&base, address).key();
            let found = self.by_name.get(&key).copied();
            found.ok_or_else(|| SchemaError::Outside {
                reference: short_reference(&reference),
            })?
        };
        let root = self.resources[resource as usize].at;
        let fragment = without_percents(fragment);
        let mut name = None;
        let (target, resource) = if fragment.is_empty() {
            Some((root, resource))
        } else if let Some(pointer) = fragment.strip_prefix('/') {
            self.at_pointer(root, resource, pointer)
        } else {
            let key = (resource, Cow::Owned(fragment.into_owned()));
            let dynamic = self.dynamic_anchors.get(&key).filter(|_| is_dynamic);
            name = dynamic.map(|_| key.1.clone());
            let anchor = dynamic.or_else(|| self.anchors.get(&key)).copied();
            anchor.map(|anchor| (anchor, resource))
        }
        .ok_or_else(|| self.wrong(at, schema::leads_to_nothing))?;
        let to = self.node(target, resource)?;
        let name = name.map(|name| {
            let next = u32::try_from(self.dynamic_names.len()).unwrap_or(u32::MAX);
            *self.dynamic_names.entry(name).or_insert(next)
        });
        let joins = self.nodes[from as usize].joins.get_or_insert_default();
        if is_dynamic {
            joins.dynamic = Some(Dynamic { to, name });
        } else {
            joins.to = Some(to);
        }
        Ok(())
    }

    /// The value at a JSON pointer without its first `/`, and the resource that it stands in.
    fn at_pointer(
        &mut self,
        root: ItemId,
        mut resource: u32,
        pointer: &str,
    ) -> Option<(ItemId, u32)> {
        let mut here = root;
        for step in pointer.split('/') {
            let step = step.replace("~1", "/").replace("~0", "~");
            here = self.inside(here, &step)?;
            // On the way it can come into other resources.
            let node = self.node_of[here as usize];
            if node != NONE {
                resource = self.nodes[node as usize].resource;
            }
        }
        Some((here, resource))
    }

    /// The member with this name, or the item at this position.
    fn inside(&mut self, of: ItemId, step: &str) -> Option<ItemId> {
        let is_list = match self.tape.kind(of) {
            ValueKind::Array => true,
            ValueKind::Object => false,
            _ => return None,
        };
        let position = if is_list { Some(position(step)?) } else { None };
        note_lookups(1);
        if let Entry::Vacant(place) = self.tables.entry(of) {
            let kids = self.tape.kids(of);
            if kids.clone().nth(LOOKED_THROUGH_MAX).is_none() {
                note_lookups(kids.clone().count());
                // It reads no name that is too long to be this one, so a few long names cost
                // nothing for each of many references.
                let is_named = |&kid: &ItemId| is_name(self.tape.key(self.text, kid), step);
                return match position {
                    Some(position) => kids.clone().nth(position),
                    // The last one with this name.
                    None => kids.filter(is_named).last(),
                };
            }
            place.insert(if is_list {
                let mut items = Vec::with_capacity(kids.clone().count());
                items.extend(kids);
                note_lookups(items.len());
                Table::Items(items)
            } else {
                let mut names = Vec::with_capacity(kids.clone().count());
                names.extend(kids.map(|kid| (self.tape.name(self.text, kid), kid)));
                note_lookups(names.len());
                names.sort_unstable();
                Table::Names(names)
            });
        }
        match self.tables.get(&of)? {
            Table::Names(names) => {
                note_lookups(names.len().ilog2() as usize);
                let behind = names.partition_point(|(name, _)| **name <= *step);
                let (name, kid) = names[..behind].last()?;
                (*name == step).then_some(*kid)
            }
            Table::Items(items) => items.get(position?).copied(),
        }
    }

    // -------------------------------------------------------------- circles

    /// Refuses a schema that comes back to itself and looks at the same value again: it says
    /// nothing about anything, and a check of it never ends.
    fn leads_nowhere_back(&self) -> Result<()> {
        /// How far a schema was looked at.
        #[derive(Clone, Copy, PartialEq)]
        enum Seen {
            Not,
            /// It is on the way.
            Open,
            Done,
        }
        let mut seen = vec![Seen::Not; self.nodes.len()];
        for (start, _) in (0..).zip(&self.nodes) {
            if seen[start as usize] != Seen::Not {
                continue;
            }
            seen[start as usize] = Seen::Open;
            // The way from `start`, and how far each schema on it was looked at.
            let mut way: Vec<(NodeId, u32)> = vec![(start, 0)];
            while let Some((id, place)) = way.last_mut() {
                let Some(next) = same_value(&self.nodes[*id as usize], place) else {
                    seen[*id as usize] = Seen::Done;
                    way.pop();
                    continue;
                };
                match seen[next as usize] {
                    Seen::Done => {}
                    Seen::Not => {
                        seen[next as usize] = Seen::Open;
                        way.push((next, 0));
                    }
                    Seen::Open => {
                        let circle = way.iter().rev().map(|(id, _)| *id);
                        let behind = circle.take_while(|id| *id != next);
                        let places = behind.chain([next]).map(|id| self.places[id as usize]);
                        let first = places.min().unwrap_or_default();
                        return Err(self.wrong(first, schema::leads_back));
                    }
                }
            }
        }
        Ok(())
    }
}

/// The next schema that a schema asks about the same value. `place` says how far the last
/// call came; it begins with 0.
fn same_value(node: &Node, place: &mut u32) -> Option<NodeId> {
    let joins = node.joins.as_deref();
    let when = joins.and_then(|joins| joins.when);
    let dynamic = joins.and_then(|joins| joins.dynamic);
    let single = [
        joins.and_then(|joins| joins.to),
        dynamic.map(|dynamic| dynamic.to),
        joins.and_then(|joins| joins.not),
        when.map(|when| when.test),
        when.and_then(|when| when.then),
        when.and_then(|when| when.otherwise),
    ];
    while let Some(next) = single.get(*place as usize) {
        *place += 1;
        if next.is_some() {
            return *next;
        }
    }
    let mut rest = *place as usize - single.len();
    *place += 1;
    if let Some(joins) = joins {
        for list in [&joins.all, &joins.any, &joins.one] {
            if let Some(next) = list.get(rest) {
                return Some(*next);
            }
            rest -= list.len();
        }
    }
    let schemas = &node.objects.as_deref()?.schemas;
    schemas.get(rest).map(|(_, id)| *id)
}

// ------------------------------------------------------------------ texts

/// What stands before the first `#`.
fn before_fragment(address: &str) -> &str {
    address.split('#').next().unwrap_or_default()
}

/// Reads `%2F` and the like. A `%` without two digits stays, and bytes that are no UTF-8
/// become U+FFFD.
fn without_percents(text: &str) -> Cow<'_, str> {
    if !text.contains('%') {
        return Cow::Borrowed(text);
    }
    let digit = |byte: Option<&u8>| byte.and_then(|&byte| char::from(byte).to_digit(16));
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let digits = digit(bytes.get(at + 1)).zip(digit(bytes.get(at + 2)));
        match digits {
            Some((high, low)) if byte == b'%' => {
                decoded.extend(u8::try_from(high * 16 + low));
                at += 3;
            }
            _ => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    Cow::Owned(String::from_utf8_lossy(&decoded).into_owned())
}

/// A position in a JSON pointer: `0`, or digits that do not begin with `0`.
fn position(step: &str) -> Option<usize> {
    let is_written = step.bytes().all(|byte| byte.is_ascii_digit());
    let has_zero = step.len() > 1 && step.starts_with('0');
    step.parse().ok().filter(|_| is_written && !has_zero)
}

/// A name in quotes for a message, with the escapes of JSON. Of a longer one than 60
/// characters the first ones stay, and no escape is cut.
pub(crate) fn short_name(name: &str) -> String {
    const NAME_MAX_CHARS: usize = 60;
    // Each character has at least one in quotes, so what is behind is never shown.
    let end = name.char_indices().nth(NAME_MAX_CHARS + 1);
    let name = quoted(end.map_or(name, |(end, _)| &name[..end]));
    if name.chars().count() <= NAME_MAX_CHARS {
        return name;
    }
    let mut count = 0;
    let mut end = 0;
    while let Some(first) = name[end..].chars().next() {
        let length = match &name.as_bytes()[end..] {
            [b'\\', b'u', ..] => 6,
            [b'\\', ..] => 2,
            _ => 1,
        };
        if count + length > NAME_MAX_CHARS {
            break;
        }
        count += length;
        // An escape is ASCII.
        end += if length == 1 {
            first.len_utf8()
        } else {
            length
        };
    }
    format!("{}…", &name[..end])
}

fn short_reference(reference: &str) -> String {
    const REFERENCE_MAX_CHARS: usize = 200;
    match reference.char_indices().nth(REFERENCE_MAX_CHARS) {
        Some((end, _)) => format!("{}…", &reference[..end]),
        None => reference.to_owned(),
    }
}

#[cfg(test)]
mod tests;
