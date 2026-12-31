//! What can be put in at the cursor (Conditions reference, sections 13 and
//! 14.4). Everything is found from the tokens before the cursor, because an
//! unfinished text has no tree.

use std::borrow::Cow;
use std::collections::HashSet;
use std::fmt::Write as _;

use bigjson_text::{filter_bar, filter_syntax, filters};

use super::inside::Looks;
use super::lexer::{
    Arithmetic, Keyword, Lexeme, Lexical, Reason, follows_is, tokens_without_patterns,
};
use super::tree::{Function, ItemField, Kind, RECORD};
use super::{Completion, CompletionKind, MetaField, TextSpan};
use crate::kind::ContainerKind;
use crate::limits::{COMPLETED_FIELDS_MAX, TOP_VALUES_MAX};
use crate::path::{FieldPath, FieldStep};
use crate::profile::{Field, Profile, Scalar, SeenType};

/// The fields that are known of a value.
#[derive(Clone, Debug)]
pub(crate) enum Shape<'a> {
    Nothing,
    /// The records of a list.
    Records(&'a Profile),
    /// Each field with its path from the value on, those that belong together behind each
    /// other.
    Fields {
        fields: Vec<(Cow<'a, [FieldStep]>, About<'a>)>,
        /// Whether the shares are exact: [`Profile::whole`].
        is_whole: bool,
    },
}

/// What is known of a field beside its path.
#[derive(Clone, Copy, Debug)]
pub(crate) enum About<'a> {
    /// What the profile has: its types, its share and its values.
    Field(&'a Field),
    /// Only a note for the offer, such as "obj". It may be empty.
    Detail(&'a str),
}

impl<'a> About<'a> {
    fn field(self) -> Option<&'a Field> {
        match self {
            Self::Field(field) => Some(field),
            Self::Detail(_) => None,
        }
    }

    fn detail(self, is_whole: bool) -> String {
        match self {
            Self::Field(field) => {
                let share = share_text(field.presence, is_whole);
                format!("{} · {share}", type_name(field))
            }
            Self::Detail(detail) => detail.to_owned(),
        }
    }
}

type Fields<'s, 'a> = Box<dyn Iterator<Item = (&'s [FieldStep], About<'a>)> + 's>;

impl<'a> Shape<'a> {
    fn fields(&self) -> Fields<'_, 'a> {
        match self {
            Self::Nothing => Box::new(std::iter::empty()),
            Self::Records(profile) => {
                let profile: &'a Profile = profile;
                let fields = profile.fields.iter();
                Box::new(fields.map(|field| (&field.path.0[..], About::Field(field))))
            }
            Self::Fields { fields, .. } => {
                Box::new(fields.iter().map(|(path, field)| (&path[..], *field)))
            }
        }
    }

    fn is_whole(&self) -> bool {
        match self {
            Self::Nothing => false,
            Self::Records(profile) => profile.whole,
            Self::Fields { is_whole, .. } => *is_whole,
        }
    }
}

/// A name that holds around a condition of a query.
#[derive(Clone, Debug)]
pub(crate) struct KnownName<'a> {
    pub(crate) name: &'a str,
    /// The note beside it, such as "item".
    pub(crate) detail: &'a str,
    pub(crate) value: Shape<'a>,
}

/// What a completion knows.
#[derive(Clone, Debug)]
pub(crate) struct Surroundings<'a> {
    pub(crate) looks: Looks,
    /// What `.` is.
    pub(crate) value: Shape<'a>,
    pub(crate) record: Shape<'a>,
    /// The innermost first.
    pub(crate) names: Vec<KnownName<'a>>,
    pub(crate) container: ContainerKind,
}

/// The completions at the end of `text`, which is the part before the cursor.
pub(super) fn complete(
    text: &str,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Vec<Completion> {
    let records = profile.map_or(Shape::Nothing, Shape::Records);
    let around = Surroundings {
        looks: Looks::Record,
        value: records.clone(),
        record: records,
        names: Vec::new(),
        container,
    };
    complete_within(text, &around)
}

/// The same for a condition of a query. `text` is only its own text up to the cursor, and
/// the places of the offers count from its start.
pub(crate) fn complete_within(text: &str, around: &Surroundings<'_>) -> Vec<Completion> {
    let tokens = tokens_without_patterns(text);
    let typed = typed_part(text, &tokens);
    let before = &tokens[..typed.first];
    let place = place(before, &around.names);
    let units = |text: &str| text.encode_utf16().count();
    let end = units(text);
    let mut part = &text[typed.start..];
    if typed.in_quotes {
        // Texts are compared without their quotes.
        let quote = &part[..1];
        part = &part[1..];
        part = part.strip_suffix(quote).unwrap_or(part);
    }
    let cursor = Cursor {
        typed: part,
        replace: TextSpan {
            start: end - units(&text[typed.start..]),
            end,
        },
        scope: scope(before, &around.names),
        around,
    };
    match place {
        Place::Operand => {
            let offers = cursor.operands(in_call(before));
            if offers.is_empty() && typed.first < tokens.len() {
                cursor.operators_behind(&tokens[typed.first..])
            } else {
                offers
            }
        }
        Place::Operator(subject) => cursor.operators(&subject),
        Place::Connector => cursor.connectors(),
        Place::Kind => cursor.kinds(),
        // Steps behind a name or `$record`: only another field can be meant.
        Place::Value(_)
            if !typed.in_quotes
                && cursor.typed_root().0 != Root::Here
                && takes_an_operand(before) =>
        {
            cursor.operands(false)
        }
        Place::Value(value) => {
            let mut offers = cursor.values(&value);
            // A text in quotes is none, and a list and a pattern hold none.
            if !typed.in_quotes && takes_an_operand(before) {
                offers.extend(cursor.fields_to_compare(&value));
            }
            offers
        }
    }
}

// --------------------------------------------------------------- the typed part

/// What touches the cursor and is replaced (Conditions reference, section 13.1).
struct Typed {
    /// Where it starts, in bytes. The end of the text when nothing is typed.
    start: usize,
    /// Its first token, or the number of tokens.
    first: usize,
    /// Whether it is a text of its own, not a part of a path.
    in_quotes: bool,
}

fn typed_part(text: &str, tokens: &[Lexeme]) -> Typed {
    let nothing = Typed {
        start: text.len(),
        first: tokens.len(),
        in_quotes: false,
    };
    let Some(last) = tokens.last().filter(|last| last.end == text.len()) else {
        return nothing;
    };
    let mut in_quotes = false;
    let first = match &last.kind {
        _ if is_quoted(last) => {
            let first = path_start(tokens);
            // Quotes after a dot are a part of a path.
            in_quotes = first == tokens.len() - 1;
            first
        }
        Lexical::Number(_) => {
            let number = tokens.len() - 1;
            // A sign that belongs to the number is replaced with it.
            match number.checked_sub(1) {
                Some(sign) if is_sign(tokens, sign) && tokens[sign].end == last.start => sign,
                _ => number,
            }
        }
        // `&&`, `||` and `!` are keywords too.
        Lexical::Keyword(_) if !text[last.start..].starts_with(char::is_alphabetic) => {
            return nothing;
        }
        Lexical::Field(_)
        | Lexical::Dot
        | Lexical::Meta(_)
        | Lexical::Function(_)
        | Lexical::Keyword(_)
        | Lexical::Boolean(_)
        | Lexical::Null
        | Lexical::Kind(_) => path_start(tokens),
        _ => return nothing,
    };
    Typed {
        start: tokens[first].start,
        first,
        in_quotes,
    }
}

/// Whether a token is a text in quotes, closed or not.
fn is_quoted(token: &Lexeme) -> bool {
    match &token.kind {
        Lexical::String(_) => true,
        Lexical::Error(bad) => bad.reason == Reason::OpenQuote,
        _ => false,
    }
}

/// Whether the token at `at` is a `-` that is a sign and not a subtraction.
fn is_sign(tokens: &[Lexeme], at: usize) -> bool {
    let minus = |kind: &Lexical| matches!(kind, Lexical::Calculate(Arithmetic::Subtract));
    let before = at.checked_sub(1).map(|before| &tokens[before].kind);
    minus(&tokens[at].kind)
        && matches!(
            before,
            None | Some(
                Lexical::Compare(_)
                    | Lexical::Calculate(_)
                    | Lexical::Keyword(_)
                    | Lexical::Punctuation('(' | '[' | ',')
            )
        )
}

/// The first of the tokens at the end of the list that are one path.
fn path_start(tokens: &[Lexeme]) -> usize {
    let mut first = tokens.len() - 1;
    while first > 0 && joins(tokens, first) {
        first -= 1;
    }
    first
}

/// Whether the token at `at` goes on with the path of the one before it.
fn joins(tokens: &[Lexeme], at: usize) -> bool {
    let (before, token) = (&tokens[at - 1], &tokens[at]);
    if before.end != token.start {
        return false;
    }
    let sign = Lexical::Punctuation;
    match (&before.kind, &token.kind) {
        // `$record` is the only name with a `$` that has steps.
        (Lexical::Meta(name), Lexical::Dot | Lexical::Punctuation('[')) => name == RECORD,
        // Quotes are a part of a path only after a dot.
        (Lexical::String(_), Lexical::Dot | Lexical::Punctuation('[')) => {
            at > 1 && joins(tokens, at - 1)
        }
        (
            Lexical::Field(_) | Lexical::Punctuation(']'),
            Lexical::Dot | Lexical::Punctuation('['),
        ) => true,
        (before, Lexical::Punctuation(']')) => {
            matches!(before, Lexical::Punctuation('*' | '[') | Lexical::Number(_))
        }
        (before, Lexical::Punctuation('*') | Lexical::Calculate(Arithmetic::Subtract)) => {
            is_same(before, &sign('['))
        }
        (before, Lexical::Number(_)) => {
            is_same(before, &sign('['))
                || (matches!(before, Lexical::Calculate(Arithmetic::Subtract))
                    && at > 1
                    && joins(tokens, at - 1))
        }
        (Lexical::Dot, _) => true,
        _ => false,
    }
}

fn is_same(a: &Lexical, b: &Lexical) -> bool {
    matches!((a, b), (Lexical::Punctuation(a), Lexical::Punctuation(b)) if a == b)
}

// -------------------------------------------------------------------- the place

/// Where a path begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Root {
    /// At `.`, which is an item inside of a call.
    Here,
    Record,
    /// At a name of the query around it.
    Name(usize),
}

/// What a comparison is about.
#[derive(Clone, Debug, PartialEq)]
enum Subject {
    /// A field, from the start of the scope or of what it begins with. Positions are
    /// written as `[*]`, because the profile does not tell items apart.
    Path(Root, Vec<FieldStep>),
    Meta(MetaField),
    Item(ItemField),
    /// The result of a function, or nothing that is known.
    Other,
}

/// What may come next (Conditions reference, section 13.2).
#[derive(Debug)]
enum Place {
    Operand,
    Operator(Subject),
    Connector,
    Kind,
    Value(Expected),
}

/// Values that are asked for.
#[derive(Debug)]
struct Expected {
    subject: Subject,
    /// After `in`, where a whole list is missing.
    as_list: bool,
    /// After `contains` and its like.
    only_texts: bool,
    /// After `matches`.
    is_pattern: bool,
}

impl Expected {
    fn new(subject: Subject) -> Self {
        Self {
            subject,
            as_list: false,
            only_texts: false,
            is_pattern: false,
        }
    }
}

/// Finds the place from the tokens before the typed part.
fn place(before: &[Lexeme], names: &[KnownName<'_>]) -> Place {
    let Some((last, others)) = before.split_last() else {
        return Place::Operand;
    };
    if follows_is(before) {
        return Place::Kind;
    }
    if let Some(list) = open_list(before) {
        return Place::Value(Expected::new(subject_at_end(&before[..list - 1], names)));
    }
    match &last.kind {
        Lexical::Keyword(Keyword::In) => Place::Value(Expected {
            as_list: true,
            ..Expected::new(subject_at_end(others, names))
        }),
        Lexical::Compare(_) => Place::Value(Expected::new(subject_at_end(others, names))),
        Lexical::Keyword(Keyword::Matches) => Place::Value(Expected {
            is_pattern: true,
            ..Expected::new(subject_at_end(others, names))
        }),
        Lexical::Keyword(
            Keyword::Contains | Keyword::Icontains | Keyword::Startswith | Keyword::Endswith,
        ) => Place::Value(Expected {
            only_texts: true,
            ..Expected::new(subject_at_end(others, names))
        }),
        // The preview has no arithmetic. After an operator of it a value is
        // needed, as after `(`.
        Lexical::Keyword(_) | Lexical::Punctuation('(' | ',') | Lexical::Calculate(_) => {
            Place::Operand
        }
        Lexical::Punctuation(')') => match closed_call(before) {
            Some(name) if gives_a_value(name) => Place::Operator(Subject::Other),
            _ => Place::Connector,
        },
        _ => match subject_at_end(before, names) {
            _ if is_compared(before) => Place::Connector,
            // A position is typed here, and none is offered.
            _ if matches!(last.kind, Lexical::Punctuation('[')) => Place::Connector,
            subject if is_behind_json(before) => Place::Operator(subject),
            // A `$` name that does not exist is still the left side of a test.
            Subject::Other if !matches!(last.kind, Lexical::Meta(_)) => Place::Connector,
            subject => Place::Operator(subject),
        },
    }
}

/// Whether an operator can follow the call of a function. The others give true or false.
fn gives_a_value(name: &str) -> bool {
    let is_test = |function: &Function| {
        matches!(
            function,
            Function::Exists | Function::Missing | Function::Any | Function::All
        )
    };
    let mut functions = Function::ALL.into_iter();
    functions.any(|function| function.name() == name && !is_test(&function))
}

/// Whether a value can stand behind the last token, and not only a list or a pattern.
fn takes_an_operand(before: &[Lexeme]) -> bool {
    matches!(
        before.last().map(|token| &token.kind),
        Some(
            Lexical::Compare(_)
                | Lexical::Keyword(
                    Keyword::Contains
                        | Keyword::Icontains
                        | Keyword::Startswith
                        | Keyword::Endswith
                )
        )
    )
}

/// The `[` of a list after `in` that is still open.
fn open_list(tokens: &[Lexeme]) -> Option<usize> {
    let bracket = tokens
        .iter()
        .rposition(|token| matches!(token.kind, Lexical::Punctuation('[' | ']')))?;
    let after_in = matches!(
        tokens[..bracket].last().map(|token| &token.kind),
        Some(Lexical::Keyword(Keyword::In))
    );
    let is_open = matches!(tokens[bracket].kind, Lexical::Punctuation('['));
    (is_open && after_in).then_some(bracket)
}

/// The path or meta field that the tokens end with. A `not` behind it, as in
/// `level not in`, is left out.
fn subject_at_end(tokens: &[Lexeme], names: &[KnownName<'_>]) -> Subject {
    let tokens = match tokens.split_last() {
        Some((last, others)) if matches!(last.kind, Lexical::Keyword(Keyword::Not)) => others,
        _ => tokens,
    };
    // What stands in the JSON of a text is not known.
    if tokens.is_empty() || is_behind_json(tokens) {
        return Subject::Other;
    }
    let path = &tokens[path_start(tokens)..];
    if let [
        Lexeme {
            kind: Lexical::Meta(name),
            ..
        },
    ] = path
    {
        let mut meta = MetaField::ALL.into_iter();
        if let Some(field) = meta.find(|field| field.name() == name) {
            return Subject::Meta(field);
        }
        let mut item = ItemField::ALL.into_iter();
        if let Some(field) = item.find(|field| field.name() == name) {
            return Subject::Item(field);
        }
    }
    let path = steps(path, names);
    path.map_or(Subject::Other, |(root, steps)| Subject::Path(root, steps))
}

/// Whether the tokens end in steps behind the `)` of `json`.
fn is_behind_json(tokens: &[Lexeme]) -> bool {
    let start = path_start(tokens);
    start > 0
        && matches!(tokens[start].kind, Lexical::Dot | Lexical::Punctuation('['))
        && tokens[start - 1].end == tokens[start].start
        && closes(&tokens[start - 1])
        && closed_call(&tokens[..start]) == Some(Function::Json.name())
}

fn closes(token: &Lexeme) -> bool {
    matches!(token.kind, Lexical::Punctuation(')'))
}

/// Where a path begins, and its steps. `None` when the tokens are not one finished path.
fn steps(path: &[Lexeme], names: &[KnownName<'_>]) -> Option<(Root, Vec<FieldStep>)> {
    let first = path.first()?;
    let (root, path) = match &first.kind {
        Lexical::Meta(name) if name == RECORD => (Root::Record, &path[1..]),
        Lexical::Field(name) => match names.iter().position(|known| known.name == name) {
            Some(place) => (Root::Name(place), &path[1..]),
            None => (Root::Here, path),
        },
        Lexical::Dot => (Root::Here, path),
        _ => return None,
    };
    if path.is_empty() {
        return Some((root, Vec::new()));
    }
    if (path.len() > 1 || root != Root::Here) && matches!(path.last()?.kind, Lexical::Dot) {
        return None;
    }
    let mut steps = Vec::new();
    let mut in_brackets = false;
    for token in path {
        match &token.kind {
            Lexical::Field(name) | Lexical::String(name) => {
                steps.push(FieldStep::Key(name.clone()));
            }
            Lexical::Punctuation('[') => in_brackets = true,
            Lexical::Punctuation(']') => {
                in_brackets = false;
                steps.push(FieldStep::Each);
            }
            Lexical::Error(_) => return None,
            _ => {}
        }
    }
    (!in_brackets).then_some((root, steps))
}

/// Whether the path at the end stands on the right side of a comparison:
/// `a < b`, `a < b * c`.
fn is_compared(tokens: &[Lexeme]) -> bool {
    let before = &tokens[..path_start(tokens)];
    let ends_in_operator = matches!(
        before.last().map(|token| &token.kind),
        Some(Lexical::Compare(_) | Lexical::Calculate(_))
    );
    if !ends_in_operator {
        return false;
    }
    let mut depth = 0_usize;
    for token in before.iter().rev() {
        match token.kind {
            Lexical::Punctuation(')') => depth += 1,
            Lexical::Punctuation('(') if depth > 0 => depth -= 1,
            Lexical::Punctuation('(' | ',') | Lexical::Keyword(_) if depth == 0 => return false,
            Lexical::Compare(_) if depth == 0 => return true,
            _ => {}
        }
    }
    false
}

/// The name of the function that the `)` at the end closes.
fn closed_call(tokens: &[Lexeme]) -> Option<&str> {
    let mut depth = 0_usize;
    for (at, token) in tokens.iter().enumerate().rev() {
        match token.kind {
            Lexical::Punctuation(')') => depth += 1,
            Lexical::Punctuation('(') => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return function_at(tokens, at.checked_sub(1)?);
                }
            }
            _ => {}
        }
    }
    None
}

fn function_at(tokens: &[Lexeme], at: usize) -> Option<&str> {
    match &tokens[at].kind {
        Lexical::Function(name) => Some(name),
        _ => None,
    }
}

/// Whether the cursor stands directly after the `(` of a function, where a space
/// would be in the way.
fn in_call(before: &[Lexeme]) -> bool {
    match before {
        [.., name, open] => {
            matches!(name.kind, Lexical::Function(_))
                && matches!(open.kind, Lexical::Punctuation('('))
        }
        _ => false,
    }
}

/// A step from the root of a scope to the place where paths start.
#[derive(Clone, Debug, PartialEq)]
enum Way {
    Step(FieldStep),
    /// To the items of a list, or to the values of an object.
    Items,
}

/// Where paths start at the end of the tokens: in the second argument of a call that goes
/// over items, at these items.
struct Scope {
    /// `None` when these are no fields that the profile could know.
    way: Option<(Root, Vec<Way>)>,
    /// Whether it is inside of such a call.
    is_inside: bool,
}

/// The text can be nested deeper than a condition may be, so only the path of the
/// innermost place is held: each call adds its steps, and its end takes them off.
fn scope(tokens: &[Lexeme], names: &[KnownName<'_>]) -> Scope {
    /// Where the path of a place begins among the steps that are held.
    #[derive(Clone, Copy)]
    struct Begin {
        root: Root,
        first: usize,
        is_known: bool,
        is_inside: bool,
    }
    /// A `(` that is not closed yet.
    struct Open {
        /// Whether it belongs to a call that goes over items.
        goes_over_items: bool,
        /// The scope around it, and how many steps were held.
        around: (Begin, usize),
        /// Its place, until the first comma.
        start: Option<usize>,
    }
    let mut open: Vec<Open> = Vec::new();
    let mut way = Vec::new();
    let mut now = Begin {
        root: Root::Here,
        first: 0,
        is_known: true,
        is_inside: false,
    };
    let mut brackets = 0_usize;
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Lexical::Punctuation('(') => {
                let name = at.checked_sub(1).and_then(|name| function_at(tokens, name));
                let mut functions = Function::ALL.into_iter();
                let function = functions.find(|function| Some(function.name()) == name);
                open.push(Open {
                    goes_over_items: function.is_some_and(Function::goes_over_items),
                    around: (now, way.len()),
                    start: Some(at + 1),
                });
            }
            Lexical::Punctuation(')') => {
                if let Some(closed) = open.pop() {
                    now = closed.around.0;
                    way.truncate(closed.around.1);
                }
            }
            Lexical::Punctuation('[') => brackets += 1,
            Lexical::Punctuation(']') => brackets = brackets.saturating_sub(1),
            Lexical::Punctuation(',') if brackets == 0 => {
                let Some(call) = open.last_mut().filter(|call| call.goes_over_items) else {
                    continue;
                };
                if let Some(start) = call.start.take() {
                    now.is_inside = true;
                    match way_to_items(&tokens[start..at], names) {
                        Some((Root::Here, steps)) => way.extend(steps),
                        Some((root, steps)) => {
                            now = Begin {
                                root,
                                first: way.len(),
                                is_known: true,
                                is_inside: true,
                            };
                            way.extend(steps);
                        }
                        None => now.is_known = false,
                    }
                }
            }
            _ => {}
        }
    }
    let way = way.split_off(now.first);
    Scope {
        way: now.is_known.then_some((now.root, way)),
        is_inside: now.is_inside,
    }
}

/// The way to the items of an array or an object, when that is a path alone.
fn way_to_items(array: &[Lexeme], names: &[KnownName<'_>]) -> Option<(Root, Vec<Way>)> {
    if array.is_empty() || path_start(array) > 0 {
        return None;
    }
    let (root, steps) = steps(array, names)?;
    // The values of a path with `[*]` are the items themselves.
    let is_fan = array.iter().enumerate().any(|(at, token)| {
        let each = matches!(token.kind, Lexical::Punctuation('*'));
        let empty = at > 0
            && matches!(token.kind, Lexical::Punctuation(']'))
            && matches!(array[at - 1].kind, Lexical::Punctuation('['));
        each || empty
    });
    let mut way: Vec<_> = steps.into_iter().map(Way::Step).collect();
    if !is_fan {
        way.push(Way::Items);
    }
    Some((root, way))
}

/// What is left of a path behind the way to a place, when it leads there.
fn behind<'p>(path: &'p [FieldStep], way: &[Way]) -> Option<&'p [FieldStep]> {
    let (start, rest) = path.split_at_checked(way.len())?;
    let mut pairs = start.iter().zip(way);
    let leads = pairs.all(|(step, way)| match way {
        Way::Step(other) => step == other,
        Way::Items => matches!(step, FieldStep::Each | FieldStep::Key(_)),
    });
    leads.then_some(rest)
}

/// Whether a word is read as a name. A word of the language, such as `and`, stays that.
fn is_one_name(word: &str) -> bool {
    matches!(&tokens_without_patterns(word)[..], [token] if matches!(token.kind, Lexical::Field(_)))
}

/// A path without the dot of the record itself, which only stands before a bracket: `[].a`.
fn text_behind(path: &[FieldStep]) -> String {
    let text = FieldPath(path.to_vec()).to_string();
    match text.strip_prefix('.') {
        Some(steps) if steps.starts_with('[') => steps.to_owned(),
        _ => text,
    }
}

/// A path as it is written behind something else: `$record.a`, `r."a b"`, `r[]`.
fn written_behind(start: &str, path: &str) -> String {
    let dot = if path.starts_with(['.', '[']) {
        ""
    } else {
        "."
    };
    format!("{start}{dot}{path}")
}

/// How a field fits what is typed. The better one comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Start,
    /// A part of it behind a dot.
    Part,
}

/// Both are in small letters.
fn fit(path: &str, typed: &str) -> Option<Fit> {
    if path.starts_with(typed) {
        Some(Fit::Start)
    } else {
        let mut parts = path.split('.');
        parts
            .any(|part| part.starts_with(typed))
            .then_some(Fit::Part)
    }
}

// ------------------------------------------------------------------- the offers

struct Cursor<'a> {
    /// The typed part, as typed, but a text without its quotes.
    typed: &'a str,
    replace: TextSpan,
    scope: Scope,
    around: &'a Surroundings<'a>,
}

/// A field that can be named at a place.
struct Named<'s, 'a> {
    /// Its path from there.
    path: &'s [FieldStep],
    about: About<'a>,
}

impl<'a> Cursor<'a> {
    fn offer(
        &self,
        kind: CompletionKind,
        label: impl Into<String>,
        insert: impl Into<String>,
        detail: impl Into<String>,
    ) -> Completion {
        Completion {
            label: label.into(),
            kind,
            detail: detail.into(),
            insert: insert.into(),
            replace: self.replace,
        }
    }

    /// Whether a word goes on after the typed part.
    fn continues(&self, word: &str) -> bool {
        let typed = self.typed.to_lowercase();
        word.starts_with(&typed) && word != typed
    }

    /// Fields, functions and meta fields.
    fn operands(&self, in_call: bool) -> Vec<Completion> {
        let space = if in_call { "" } else { " " };
        let typed = self.typed.to_lowercase().replace("[*]", "[]");
        let (root, start) = self.typed_root();
        let typed = typed.get(start.len()..).unwrap_or_default();
        let needle = typed.strip_prefix('.').unwrap_or(typed);

        let mut offers = Vec::new();
        if root == Root::Here && !typed.starts_with('.') {
            offers.extend(self.names(needle, space));
        }
        let mut later = Vec::new();
        let is_whole = self.from(root).is_some_and(|(shape, _)| shape.is_whole());
        for Named { path, about } in self.fields(root) {
            let label = text_behind(path);
            let lower = label.to_lowercase();
            if lower == needle || lower == typed {
                continue;
            }
            let label = self.written(root, start, path, label);
            let offer = self.offer(
                CompletionKind::Field,
                &*label,
                format!("{label}{space}"),
                about.detail(is_whole),
            );
            match fit(&lower, needle) {
                Some(Fit::Start) => offers.push(offer),
                Some(Fit::Part) => later.push(offer),
                None => {}
            }
        }
        offers.append(&mut later);
        if root != Root::Here {
            // Only steps can follow.
            return offers;
        }

        let functions = Function::ALL.into_iter();
        let functions = functions.filter(|function| function.name().starts_with(needle));
        offers.extend(functions.map(|function| {
            let insert = format!("{}(", function.name());
            let detail = function_detail(function);
            self.offer(
                CompletionKind::Function,
                function.signature(),
                insert,
                detail,
            )
        }));

        let dollar = self.dollar_names(space).into_iter();
        offers.extend(dollar.filter_map(|(name, space, detail)| {
            let fits = name.starts_with(needle) || name[1..].starts_with(needle);
            let insert = format!("{name}{space}");
            (fits && name != needle)
                .then(|| self.offer(CompletionKind::Record, name, insert, detail))
        }));
        offers
    }

    /// The fields that a value can be compared with, those of its type first (Conditions
    /// reference, section 13.3).
    fn fields_to_compare(&self, expected: &Expected) -> Vec<Completion> {
        let typed = self.typed.to_lowercase().replace("[*]", "[]");
        let needle = typed.strip_prefix('.').unwrap_or(&typed);
        let types = self.types_beside(expected);
        let left = match &expected.subject {
            // Where `.` is the record, both are the same.
            Subject::Path(Root::Record, steps) if self.is_at_the_record() => {
                Some((Root::Here, steps))
            }
            Subject::Path(root, steps) => Some((*root, steps)),
            _ => None,
        };
        // A path that begins with a dot is one of the item.
        let other = left.map(|(root, _)| root);
        let other = other.filter(|root| *root != Root::Here && !typed.starts_with('.'));

        let mut offers = Vec::new();
        for root in [Root::Here].into_iter().chain(other) {
            let start = match root {
                Root::Here => "",
                Root::Record => RECORD,
                Root::Name(place) => self.around.names[place].name,
            };
            let is_whole = self.from(root).is_some_and(|(shape, _)| shape.is_whole());
            for Named { path, about } in self.fields(root) {
                let label = text_behind(path);
                let lower = label.to_lowercase();
                let is_left = left.is_some_and(|(of, steps)| of == root && steps == path);
                let Some(fit) = fit(&lower, needle).filter(|_| lower != needle && !is_left) else {
                    continue;
                };
                let seen = about.field().map_or(&[][..], |field| &field.types);
                let is_alike = seen.iter().any(|(seen, _)| types.contains(seen));
                let label = self.written(root, start, path, label);
                let insert = format!("{label} ");
                let detail = about.detail(is_whole);
                let offer = self.offer(CompletionKind::Field, label, insert, detail);
                offers.push(((!is_alike, fit), offer));
            }
        }
        // It keeps the order of those that are equal.
        offers.sort_by_key(|(rank, _)| *rank);
        let offers = offers.into_iter().map(|(_, offer)| offer);
        offers.take(COMPLETED_FIELDS_MAX).collect()
    }

    /// The types that a value can have that is compared here. None when nothing is known.
    fn types_beside(&self, expected: &Expected) -> Vec<SeenType> {
        const NUMBERS: [SeenType; 2] = [SeenType::Integer, SeenType::Number];
        match &expected.subject {
            _ if expected.only_texts => vec![SeenType::String],
            Subject::Meta(MetaField::Line | MetaField::Bytes) | Subject::Item(ItemField::Index) => {
                NUMBERS.to_vec()
            }
            Subject::Meta(MetaField::Valid) => vec![SeenType::Boolean],
            Subject::Meta(MetaField::Raw | MetaField::Key) | Subject::Item(ItemField::Name) => {
                vec![SeenType::String]
            }
            Subject::Path(root, steps) => {
                let types = self
                    .field(*root, steps)
                    .map_or(&[][..], |field| &field.types);
                let types = types.iter().map(|(seen, _)| *seen);
                let mut types: Vec<_> = types.filter(|seen| *seen != SeenType::Null).collect();
                if types.iter().any(|seen| NUMBERS.contains(seen)) {
                    types.extend(NUMBERS);
                }
                types
            }
            Subject::Other => Vec::new(),
        }
    }

    /// Whether `.` is the record.
    fn is_at_the_record(&self) -> bool {
        self.around.looks == Looks::Record && !self.scope.is_inside
    }

    /// A path from a root on as it is written. `start` is what stands for the root.
    fn written(&self, root: Root, start: &str, path: &[FieldStep], label: String) -> String {
        match root {
            // Without its dot it would be the name.
            Root::Here if self.is_behind_a_name(path) => written_behind("", &label),
            // The items of the item: a path does not begin with a bracket.
            Root::Here if label.starts_with('[') => format!(".{label}"),
            Root::Here => label,
            _ => written_behind(start, &label),
        }
    }

    /// Whether a path of the item begins with a word that is a name here.
    fn is_behind_a_name(&self, path: &[FieldStep]) -> bool {
        let Some(FieldStep::Key(first)) = path.first() else {
            return false;
        };
        self.around.names.iter().any(|known| known.name == first)
    }

    /// The names with a `$` that can stand here: each with what is put in behind it, and
    /// its detail.
    fn dollar_names<'s>(&self, space: &'s str) -> Vec<(&'static str, &'s str, &'static str)> {
        /// Something has to follow it, so there is no space.
        const RECORD_AND_MORE: &str = "$record.";
        let is_inside = self.scope.is_inside;
        let mut names = Vec::new();
        if is_inside || self.around.looks != Looks::Record {
            names.push((RECORD_AND_MORE, "", filters::WHOLE_RECORD.as_str()));
        }
        if is_inside || self.around.looks == Looks::Item {
            let detail = filters::POSITION_FROM_0.as_str();
            names.push((ItemField::Index.name(), space, detail));
        }
        if self.is_over_an_object() {
            names.push((ItemField::Name.name(), space, filters::MEMBER_NAME.as_str()));
        }
        let is_there = |field: &MetaField| {
            *field != MetaField::Key || self.around.container == ContainerKind::Object
        };
        let meta = MetaField::ALL.into_iter().filter(is_there);
        names.extend(meta.map(|field| (field.name(), space, meta_detail(field))));
        names
    }

    /// The names of the query around it that begin with what is typed.
    fn names(&self, needle: &str, space: &str) -> Vec<Completion> {
        let mut seen = HashSet::new();
        let names = self.around.names.iter();
        let names = names.filter(|known| {
            let lower = known.name.to_lowercase();
            seen.insert(known.name)
                && lower.starts_with(needle)
                && lower != needle
                && is_one_name(known.name)
        });
        let offer = |known: &KnownName<'_>| {
            let insert = format!("{}{space}", known.name);
            self.offer(CompletionKind::Field, known.name, insert, known.detail)
        };
        names.map(offer).collect()
    }

    /// What the typed part begins with, when steps have begun behind it, and that as it is
    /// typed.
    fn typed_root(&self) -> (Root, &'a str) {
        let Some(end) = self.typed.find(['.', '[']) else {
            return (Root::Here, "");
        };
        let start = &self.typed[..end];
        if start.eq_ignore_ascii_case(RECORD) {
            return (Root::Record, start);
        }
        let mut names = self.around.names.iter();
        match names.position(|known| known.name == start) {
            Some(place) => (Root::Name(place), start),
            None => (Root::Here, ""),
        }
    }

    fn shape(&self, root: Root) -> &'a Shape<'a> {
        match root {
            Root::Here => &self.around.value,
            Root::Record => &self.around.record,
            Root::Name(place) => &self.around.names[place].value,
        }
    }

    /// What is known at a place, and the way there. `None` when it is not known.
    fn from(&self, root: Root) -> Option<(&'a Shape<'a>, &[Way])> {
        match (root, &self.scope.way) {
            (Root::Here, None) => None,
            (Root::Here, Some((root, way))) => Some((self.shape(*root), way)),
            _ => Some((self.shape(root), &[])),
        }
    }

    /// Whether the innermost call goes over the members of an object, as far as the fields
    /// tell.
    fn is_over_an_object(&self) -> bool {
        let Some((shape, [way @ .., Way::Items])) = self.from(Root::Here) else {
            return false;
        };
        let mut fields = shape.fields();
        fields.any(|(path, about)| match behind(path, way) {
            Some([FieldStep::Key(_), ..]) => true,
            Some([]) => about.field().is_some_and(|field| {
                let mut types = field.types.iter();
                types.any(|(seen, _)| *seen == SeenType::Object)
            }),
            _ => false,
        })
    }

    /// The fields that can be named behind a beginning. The members of an object can have
    /// the same ones: each path is there once, where it comes first.
    fn fields(&self, root: Root) -> impl Iterator<Item = Named<'_, 'a>> {
        let (shape, way) = self.from(root).unwrap_or((&Shape::Nothing, &[]));
        let mut seen = HashSet::new();
        let has_twins = way.contains(&Way::Items);
        shape.fields().filter_map(move |(path, about)| {
            let path = behind(path, way)?;
            // Inside a call only the members of the items are offered.
            let is_member = way.is_empty() || matches!(path.first(), Some(FieldStep::Key(_)));
            let is_new = is_member && !path.is_empty() && (!has_twins || seen.insert(path));
            is_new.then_some(Named { path, about })
        })
    }

    fn field(&self, root: Root, steps: &[FieldStep]) -> Option<&'a Field> {
        let (shape, way) = self.from(root)?;
        let mut fields = shape.fields();
        let found = fields.find(|(path, _)| behind(path, way) == Some(steps));
        found.and_then(|(_, about)| about.field())
    }

    fn operators(&self, subject: &Subject) -> Vec<Completion> {
        let operators = self.operators_for(subject).into_iter();
        let operators = operators.filter(|operator| self.continues(operator));
        operators
            .map(|operator| {
                let insert = format!("{operator} ");
                let detail = operator_detail(operator);
                self.offer(CompletionKind::Operator, operator, insert, detail)
            })
            .collect()
    }

    /// When the typed part is the whole name of a field, its operators, to be
    /// put in behind it.
    fn operators_behind(&self, typed: &[Lexeme]) -> Vec<Completion> {
        let typed = steps(typed, &self.around.names);
        let typed = typed.filter(|(root, steps)| self.field(*root, steps).is_some());
        let Some((root, steps)) = typed else {
            return Vec::new();
        };
        let end = self.replace.end;
        let operators = self.operators_for(&Subject::Path(root, steps)).into_iter();
        operators
            .map(|operator| Completion {
                label: operator.to_owned(),
                kind: CompletionKind::Operator,
                detail: operator_detail(operator).to_owned(),
                insert: format!(" {operator} "),
                replace: TextSpan { start: end, end },
            })
            .collect()
    }

    /// Operators that fit the left side (Conditions reference, sections 13.4 and
    /// 14.4).
    fn operators_for(&self, subject: &Subject) -> Vec<&'static str> {
        let types = match subject {
            Subject::Meta(MetaField::Valid) => return vec!["==", "!="],
            Subject::Meta(MetaField::Line | MetaField::Bytes) | Subject::Item(ItemField::Index) => {
                return vec![">", ">=", "<", "<=", "==", "!=", "in"];
            }
            Subject::Meta(MetaField::Raw) => {
                return vec!["contains", "matches", "startswith", "endswith"];
            }
            Subject::Meta(MetaField::Key) | Subject::Item(ItemField::Name) => {
                return vec![
                    "==",
                    "!=",
                    "contains",
                    "startswith",
                    "endswith",
                    "matches",
                    "in",
                ];
            }
            Subject::Path(root, steps) => self.field(*root, steps).map(|field| &field.types),
            Subject::Other => None,
        };
        // An unknown field is treated as one with texts and numbers.
        let has = |wanted: &[SeenType], unknown: bool| {
            types.map_or(unknown, |types| {
                types.iter().any(|(seen, _)| wanted.contains(seen))
            })
        };
        let numbers = has(&[SeenType::Integer, SeenType::Number], true);
        let texts = has(&[SeenType::String], true);
        let arrays = has(&[SeenType::Array], false);
        let mut operators = vec!["==", "!="];
        if numbers {
            operators.extend([">", ">=", "<", "<="]);
        }
        if texts || arrays {
            operators.push("contains");
        }
        if texts {
            operators.extend(["startswith", "endswith", "matches"]);
        }
        if texts || numbers {
            operators.push("in");
        }
        operators.extend(["is", "== null"]);
        operators
    }

    /// `and` and `or`, but only when something is typed: otherwise `Enter` shall
    /// apply the filter.
    fn connectors(&self) -> Vec<Completion> {
        let words = [
            ("and", filters::BOTH_MUST_PASS.as_str()),
            ("or", filters::EITHER_MAY_PASS.as_str()),
        ];
        words
            .into_iter()
            .filter(|(word, _)| !self.typed.is_empty() && self.continues(word))
            .map(|(word, detail)| {
                self.offer(CompletionKind::Operator, word, format!("{word} "), detail)
            })
            .collect()
    }

    fn kinds(&self) -> Vec<Completion> {
        let names = Kind::ALL.into_iter().map(Kind::name);
        names
            .filter(|name| self.continues(name))
            .map(|name| self.offer(CompletionKind::Type, name, name, ""))
            .collect()
    }

    fn values(&self, expected: &Expected) -> Vec<Completion> {
        let needle = self.typed.to_lowercase();
        let values = self.known_values(expected);
        values
            .into_iter()
            .filter_map(|(value, detail)| {
                let (json, text) = match value {
                    Scalar::String(text) => (quoted(&text), text),
                    _ if expected.only_texts => return None,
                    Scalar::Number(number) => (number.clone(), number),
                    Scalar::Boolean(value) => (value.to_string(), value.to_string()),
                    Scalar::Null => ("null".to_owned(), "null".to_owned()),
                };
                if text == self.typed || !text.to_lowercase().contains(&needle) {
                    return None;
                }
                let insert = if expected.as_list {
                    format!("[{json}]")
                } else {
                    json.clone()
                };
                Some(self.offer(CompletionKind::Value, json, insert, detail))
            })
            .collect()
    }

    /// Values with their details.
    fn known_values(&self, expected: &Expected) -> Vec<(Scalar, String)> {
        let (root, steps) = match &expected.subject {
            _ if expected.is_pattern => return Vec::new(),
            Subject::Meta(MetaField::Valid) => {
                return vec![
                    (Scalar::Boolean(false), filter_bar::BROKEN_LINES.to_string()),
                    (Scalar::Boolean(true), filters::READABLE_RECORDS.to_string()),
                ];
            }
            Subject::Path(root, steps) => (*root, steps),
            _ => return Vec::new(),
        };
        let Some(field) = self.field(root, steps) else {
            return Vec::new();
        };
        let is_whole = self.from(root).is_some_and(|(shape, _)| shape.is_whole());
        if let Some(numbers) = field
            .numbers
            .as_ref()
            .filter(|_| self.typed.is_empty() && field.values.is_empty())
        {
            // Places to start from. They would be in the way of a typed number.
            return [
                (&numbers.minimum, filters::MINIMUM.as_str()),
                (&numbers.median, filters::MEDIAN.as_str()),
                (&numbers.p95, filters::P95.as_str()),
                (&numbers.maximum, filters::MAXIMUM.as_str()),
            ]
            .map(|(number, detail)| (Scalar::Number(number.clone()), detail.to_owned()))
            .into();
        }
        let values = field.values.iter().take(TOP_VALUES_MAX);
        values
            .map(|seen| (seen.value.clone(), share_text(seen.share, is_whole)))
            .collect()
    }
}

// --------------------------------------------------------------------- wording

/// The three-letter type of a field, or `mix` when it has several types besides
/// null.
pub(crate) fn type_name(field: &Field) -> &'static str {
    let mut real = field
        .types
        .iter()
        .map(|(seen, _)| *seen)
        .filter(|seen| *seen != SeenType::Null);
    match (real.next(), real.next()) {
        (Some(_), Some(_)) => filters::TYPE_MIX.as_str(),
        (Some(SeenType::String), None) => filters::TYPE_STR.as_str(),
        (Some(SeenType::Integer), None) => filters::TYPE_INT.as_str(),
        (Some(SeenType::Number), None) => filters::TYPE_NUM.as_str(),
        (Some(SeenType::Boolean), None) => filters::TYPE_BOOL.as_str(),
        (Some(SeenType::Array), None) => filters::TYPE_ARR.as_str(),
        (Some(SeenType::Object), None) => filters::TYPE_OBJ.as_str(),
        _ => filters::TYPE_NULL.as_str(),
    }
}

/// `0.0312` is `3.1%`. A rare share is never rounded to 0, and a share that is
/// not whole never to 100.
pub(crate) fn percent(share: f64) -> String {
    let percent = share * 100.0;
    if percent > 0.0 && percent < 0.1 {
        return "<0.1%".to_owned();
    }
    if percent > 99.9 && percent < 100.0 {
        return ">99.9%".to_owned();
    }
    // Halves are rounded up, as everywhere in the page. Only x.x5 with a finite
    // binary form is one: .25 and .75.
    let half = if (percent * 4.0) % 2.0 == 1.0 {
        0.01
    } else {
        0.0
    };
    let digits = format!("{:.1}", percent + half);
    format!("{}%", digits.strip_suffix(".0").unwrap_or(&digits))
}

/// A share in a detail. One of a sample gets a sign, but for 100%.
pub(crate) fn share_text(share: f64, is_exact: bool) -> String {
    let sign = if is_exact || share == 1.0 { "" } else { "≈" };
    format!("{sign}{}", percent(share))
}

/// A text as a string literal of a condition, which is also JSON.
pub(crate) fn quoted(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\u{8}' => quoted.push_str("\\b"),
            '\u{c}' => quoted.push_str("\\f"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            control if control < ' ' => {
                // Writing to a `String` cannot fail.
                let _ = write!(quoted, "\\u{:04x}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

fn function_detail(function: Function) -> &'static str {
    match function {
        Function::Exists => filters::FIELD_PRESENT.as_str(),
        Function::Missing => filters::FIELD_ABSENT.as_str(),
        Function::Len => filters::LENGTH_OF.as_str(),
        Function::Type => filters::JSON_TYPE_NAME.as_str(),
        Function::Lower => filters::LOWER_CASE.as_str(),
        Function::Upper => filters::UPPER_CASE.as_str(),
        Function::Any => filters::SOME_ELEMENT.as_str(),
        Function::All => filters::EVERY_ELEMENT.as_str(),
        Function::Count => filters::HOW_MANY_ELEMENTS.as_str(),
        Function::Sum => filters::ADDS_UP.as_str(),
        Function::Number => filters::TEXT_AS_NUMBER.as_str(),
        Function::Text => filters::VALUE_AS_TEXT.as_str(),
        Function::Json => filters::JSON_IN_TEXT.as_str(),
    }
}

fn meta_detail(field: MetaField) -> &'static str {
    match field {
        MetaField::Line => filter_bar::RECORD_NUMBER.as_str(),
        MetaField::Bytes => filter_bar::SIZE_OF_RECORD.as_str(),
        MetaField::Valid => filters::FALSE_FOR_BROKEN.as_str(),
        MetaField::Raw => filter_bar::RAW_TEXT.as_str(),
        MetaField::Key => filters::MEMBER_NAME.as_str(),
    }
}

fn operator_detail(operator: &str) -> &'static str {
    match operator {
        "==" => filter_syntax::WORD_EQUAL.as_str(),
        "!=" => filters::OP_IS_NOT.as_str(),
        ">" => filters::OP_GREATER.as_str(),
        ">=" => filters::OP_AT_LEAST.as_str(),
        "<" => filters::OP_LESS.as_str(),
        "<=" => filters::OP_AT_MOST.as_str(),
        "in" => filters::OP_IS_ONE_OF.as_str(),
        "contains" => filters::OP_HOLDS.as_str(),
        "startswith" => filters::OP_BEGINS_WITH.as_str(),
        "endswith" => filters::OP_ENDS_WITH.as_str(),
        "matches" => filter_bar::REGULAR_EXPRESSION.as_str(),
        "is" => filters::OP_TYPE_OR_FORMAT.as_str(),
        "== null" => filters::OP_IS_NULL.as_str(),
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::lexer::tokens;
    use crate::cond::parser::{Around as ParserAround, parse_within};
    use crate::cond::stand_in::day_exists;
    use crate::cond::tree::{Origin, Tree};
    use crate::profile::{Numbers, SeenValue};

    fn key(name: &str) -> FieldStep {
        FieldStep::Key(name.to_owned())
    }

    fn field(path: Vec<FieldStep>, presence: f64, types: &[SeenType]) -> Field {
        Field {
            path: FieldPath(path),
            presence,
            types: types.iter().map(|seen| (*seen, 0.5)).collect(),
            values: Vec::new(),
            numbers: None,
            format: None,
        }
    }

    fn values(values: &[(Scalar, f64)]) -> Vec<SeenValue> {
        let values = values.iter().cloned();
        values
            .map(|(value, share)| SeenValue { value, share })
            .collect()
    }

    fn text(value: &str) -> Scalar {
        Scalar::String(value.to_owned())
    }

    fn profile() -> Profile {
        use SeenType::{Array, Boolean, Integer, Null, Object, String};
        let each = || FieldStep::Each;
        let mut level = field(vec![key("level")], 1.0, &[String]);
        level.values = values(&[(text("info"), 0.914), (text("error"), 0.031)]);
        let mut latency = field(vec![key("latency")], 0.9996, &[Integer, String, Null]);
        latency.numbers = Some(Numbers {
            minimum: "-3".to_owned(),
            median: "40".to_owned(),
            p95: "800".to_owned(),
            maximum: "9e3".to_owned(),
            estimated: false,
        });
        let mut code = field(vec![key("code")], 0.0004, &[Integer]);
        let seen = |number: &str| Scalar::Number(number.to_owned());
        code.values = values(&[
            (seen("-5"), 0.5),
            (Scalar::Null, 0.25),
            (seen("-53"), 0.0625),
        ]);
        let mut tag = field(vec![key("tags"), each()], 1.0, &[String]);
        tag.values = values(&[(text("beta"), 1.5)]);
        Profile {
            sampled: 1000,
            fields: vec![
                level,
                latency,
                code,
                field(vec![key("ok")], 0.5, &[Boolean]),
                field(vec![key("user")], 0.5, &[Object]),
                field(vec![key("user"), key("email")], 0.5, &[String]),
                field(vec![key("user-agent")], 0.5, &[String]),
                field(vec![key("tags")], 0.5, &[Array]),
                tag,
                field(vec![key("items")], 0.1, &[Array]),
                field(vec![key("items"), each(), key("price")], 1.0, &[Integer]),
                field(vec![key("items"), each(), key("in")], 1.0, &[Integer]),
                field(vec![key("items"), each(), key("parts")], 1.0, &[Array]),
                field(
                    vec![key("items"), each(), key("parts"), each(), key("size")],
                    1.0,
                    &[Integer],
                ),
            ],
            ..Profile::default()
        }
    }

    fn at_end(text: &str) -> Vec<Completion> {
        complete(text, ContainerKind::List, Some(&profile()))
    }

    fn labels(text: &str) -> Vec<String> {
        at_end(text).into_iter().map(|offer| offer.label).collect()
    }

    fn inserts(text: &str) -> Vec<String> {
        at_end(text).into_iter().map(|offer| offer.insert).collect()
    }

    /// The text after the first offer was put in.
    fn accepted(text: &str) -> String {
        let offer = &at_end(text)[0];
        let units: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(offer.replace.end, units.len());
        let kept = String::from_utf16(&units[..offer.replace.start]).expect("whole characters");
        kept + &offer.insert
    }

    const COMPARED: [&str; 7] = [
        "==",
        "!=",
        "contains",
        "startswith",
        "endswith",
        "matches",
        "in",
    ];

    fn of_a_text() -> Vec<&'static str> {
        [&COMPARED[..], &["is", "== null"]].concat()
    }

    #[test]
    fn every_place_of_section_13() {
        let kinds: Vec<_> = Kind::ALL.iter().map(|kind| kind.name()).collect();
        let operand = labels("");
        assert_eq!(operand[0], "level");
        assert_eq!(operand.len(), 14 + 13 + 4, "fields, functions, meta fields");
        assert_eq!(operand.last().map(String::as_str), Some("$raw"));

        for (text, offers) in [
            // `is` or `is not`.
            ("level is ", kinds.clone()),
            ("level is not ", kinds),
            // An open list.
            ("level in [", vec!["\"info\"", "\"error\""]),
            ("level not in [\"x\", ", vec!["\"info\"", "\"error\""]),
            // `in`.
            ("level in ", vec!["\"info\"", "\"error\""]),
            // A comparison, and a test on text: `fields_come_behind_the_values`.
            ("level matches ", vec![]),
            // `)` of a function that gives a value, and of another one.
            (
                "len(level) ",
                vec![
                    "==",
                    "!=",
                    ">",
                    ">=",
                    "<",
                    "<=",
                    "contains",
                    "startswith",
                    "endswith",
                    "matches",
                    "in",
                    "is",
                    "== null",
                ],
            ),
            ("exists(level) ", vec![]),
            ("(level) ", vec![]),
            // A literal, a regular expression, a kind.
            ("level == \"info\" ", vec![]),
            ("5 ", vec![]),
            ("level matches /x/ ", vec![]),
            ("level is string ", vec![]),
            // A path on the right side of a comparison, and any other path.
            ("level == code ", vec![]),
            ("level == code * ok ", vec![]),
            ("level ", of_a_text()),
            ("$valid ", vec!["==", "!="]),
            // Anything else.
            ("level == 1] ", vec![]),
            ("level # ", vec![]),
        ] {
            assert_eq!(labels(text), offers, "{text}");
        }
        for text in [
            "not ",
            "level and ",
            "a || ",
            "(",
            "len(",
            "any(items, len(",
            "1 + ",
            "-",
        ] {
            assert!(labels(text).contains(&"len(value)".to_owned()), "{text}");
        }
        // A connector is offered when something of it is typed.
        assert_eq!(labels("level == \"error\" a"), ["and"]);
        assert_eq!(inserts("exists(level) O"), ["or "]);
    }

    #[test]
    fn the_typed_part_is_replaced() {
        for (text, result) in [
            ("lev", "level "),
            ("LEV", "level "),
            ("ok and .lev", "ok and level "),
            ("em", "user.email "),
            ("user.", "user.email "),
            ("😀 and em", "😀 and user.email "),
            (".\"us", ".\"user-agent\" "),
            ("missing(lev", "missing(level"),
            ("mis", "missing("),
            ("$b", "$bytes "),
            ("li", "$line "),
            ("level sta", "level startswith "),
            ("level is u", "level is uuid"),
            ("level == \"err", "level == \"error\""),
            ("level == 'err", "level == \"error\""),
            ("level == err", "level == \"error\""),
            ("level ==", "level ==\"info\""),
            ("level in ", "level in [\"info\"]"),
            ("level in [\"warn\", \"err", "level in [\"warn\", \"error\""),
            ("code == -5", "code == -53"),
            ("items[*].pr", "items[].price "),
            // The whole name of a field: its operators come behind it.
            ("level", "level == "),
            (".level", ".level == "),
            ("items[*].price", "items[*].price == "),
            (".\"user-agent\"", ".\"user-agent\" == "),
        ] {
            assert_eq!(accepted(text), result, "{text}");
        }
        for text in [
            "zzz",
            "level &&",
            "level == \"info\"",
            "user-ag",
            "level == /x",
        ] {
            let offers = labels(text);
            assert!(
                offers.is_empty() || text.ends_with("&&"),
                "{text}: {offers:?}"
            );
        }
    }

    #[test]
    fn inside_a_call_the_fields_are_those_of_the_items() {
        assert_eq!(labels("any(items, p"), ["price", "parts", "parts[].size"]);
        assert_eq!(
            labels("any(items[*], p"),
            ["price", "parts", "parts[].size"]
        );
        assert_eq!(labels("any(items, any(parts, s")[0], "size");
        assert_eq!(inserts("any(items, i")[0], ".in ");
        assert_eq!(labels("any(tags, . == "), ["\"beta\""]);
        assert_eq!(labels("any(items, price in [1, 2] and pr"), ["price"]);
        assert_eq!(labels("any(items, price > 1) and lev"), ["level"]);
        assert!(labels("any(items, price ").contains(&">".to_owned()));
        assert!(labels("any(items, lev").is_empty());
        assert!(labels("any(lower(tags), pr").is_empty());
    }

    #[test]
    fn a_scope_can_be_as_deep_as_the_text() {
        // The path of each level is added to the one around it. Held once for
        // each level, the paths of this text would need 100 GB.
        let levels = 50_000;
        let text = "any(items,".repeat(levels);
        let deep = scope(&tokens_without_patterns(&text), &[]).way;
        assert!(deep.is_some_and(|(_, way)| way.len() == 2 * levels));
        // One that begins at the record again and again holds as little.
        let again = "any($record.items,".repeat(levels);
        let again = scope(&tokens_without_patterns(&again), &[]).way;
        assert!(again.is_some_and(|(root, way)| root == Root::Record && way.len() == 2));
        assert_eq!(labels(&format!("{text} pri")), Vec::<String>::new());
        let closed = format!("{text}{} lev", " a) and".repeat(levels));
        assert_eq!(labels(&closed), ["level"]);
        let unknown = format!(
            "any(items, any(lower(parts), {}pr",
            "any(items,".repeat(levels)
        );
        assert_eq!(labels(&unknown), Vec::<String>::new());
        assert_eq!(labels("any(items, any(lower(parts), a) and pr"), ["price"]);
    }

    /// Objects whose members have the same fields, beside a list.
    fn with_objects() -> Profile {
        use SeenType::{Array, Integer, Object, String};
        let mut age = field(vec![key("users"), key("u1"), key("age")], 0.5, &[Integer]);
        age.values = values(&[(Scalar::Number("40".to_owned()), 0.25)]);
        let mut price = field(vec![key("prices"), key("a")], 0.25, &[Integer]);
        price.values = values(&[(Scalar::Number("7".to_owned()), 0.5)]);
        Profile {
            fields: vec![
                field(vec![key("level")], 1.0, &[String]),
                field(vec![key("users")], 1.0, &[Object]),
                field(vec![key("users"), key("u1")], 0.5, &[Object]),
                age,
                field(vec![key("users"), key("u1"), key("a b")], 0.5, &[String]),
                field(vec![key("users"), key("u2")], 0.5, &[Object]),
                field(vec![key("users"), key("u2"), key("age")], 0.25, &[String]),
                field(vec![key("users"), key("u2"), key("mail")], 0.25, &[String]),
                field(vec![key("prices")], 1.0, &[Object]),
                price,
                field(vec![key("tags")], 1.0, &[Array]),
                field(vec![key("tags"), FieldStep::Each], 1.0, &[String]),
                field(vec![key("empty")], 1.0, &[Object]),
            ],
            ..Profile::default()
        }
    }

    #[test]
    fn over_an_object_the_fields_are_those_of_its_members() {
        let profile = with_objects();
        let offers = |text: &str| complete(text, ContainerKind::List, Some(&profile));
        let labels = |text: &str| -> Vec<String> {
            offers(text).into_iter().map(|offer| offer.label).collect()
        };
        // Each path once, with what is known of the first one.
        let all = labels("any(users, ");
        assert_eq!(all[..4], ["age", ".\"a b\"", "mail", "exists(path)"]);
        let detail = &offers("any(users, ag")[0].detail;
        assert_eq!(*detail, format!("{} · ≈50%", filters::TYPE_INT));
        assert_eq!(labels("sum(users, a")[0], "age");
        assert_eq!(labels("any(users, age == "), ["40", ".\"a b\"", "mail"]);
        assert_eq!(labels("any(prices, . == "), ["7"]);
        // `[*]` opens lists only.
        assert!(!labels("any(users[*], ").contains(&"age".to_owned()));

        let dollar = |text: &str| -> Vec<String> {
            let labels = labels(text).into_iter();
            labels.filter(|label| label.starts_with('$')).collect()
        };
        let meta = ["$line", "$bytes", "$valid", "$raw"];
        let inside = [&["$record.", "$index", "$name"][..], &meta].concat();
        for text in [
            "any(users, ",
            "all(empty, ",
            "count(., ",
            "sum(prices, 1 + ",
            "any(tags, any($record.users, ",
        ] {
            assert_eq!(dollar(text), inside, "{text}");
        }
        for text in [
            "any(tags, ",
            "any(users[*], ",
            "any(users, any(tags, ",
            "any(json(level), ",
            "any(level, ",
        ] {
            assert_eq!(dollar(text), [&inside[..2], &meta].concat(), "{text}");
        }
        for text in ["", "any(", "any(users, age) and ", "len(users, ", "any(us"] {
            let found = dollar(text);
            assert!(found.is_empty() || found == meta, "{text}: {found:?}");
        }
    }

    #[test]
    fn the_names_of_an_item() {
        for (text, result) in [
            ("any(items, $rec", "any(items, $record."),
            ("any(items, rec", "any(items, $record."),
            ("any(items, $record", "any(items, $record."),
            ("any(items, $i", "any(items, $index "),
            ("any(items, missing($rec", "any(items, missing($record."),
            // The fields of the record, everywhere.
            (
                "any(items, price > $record.lat",
                "any(items, price > $record.latency ",
            ),
            ("any(items, price > $rec", "any(items, price > $rec"),
            ("price in $record.lat", "price in $record.lat"),
            ("price in [$record.lat", "price in [$record.lat"),
            ("level matches $record.lat", "level matches $record.lat"),
            (
                "level contains $record.lev",
                "level contains $record.level ",
            ),
            ("any(items, $record.lat", "any(items, $record.latency "),
            ("any(items, $RECORD.em", "any(items, $RECORD.user.email "),
            (
                "any(items, $record.\"us",
                "any(items, $record.\"user-agent\" ",
            ),
            ("$record.lev", "$record.level "),
            ("exists($record.lev", "exists($record.level"),
            ("$record.level", "$record.level == "),
            (
                "any(items, $record.items[*].pr",
                "any(items, $record.items[].price ",
            ),
            (
                "any(items, $record.level == ",
                "any(items, $record.level == \"info\"",
            ),
            ("any($record.items, pr", "any($record.items, price "),
            (
                "any(items, any($record.items, pr",
                "any(items, any($record.items, price ",
            ),
            (
                "any(items, any($record.items, price) and pr",
                "any(items, any($record.items, price) and price ",
            ),
        ] {
            let found = if labels(text).is_empty() {
                text.to_owned()
            } else {
                accepted(text)
            };
            assert_eq!(found, result, "{text}");
        }
        let of_a_position = [">", ">=", "<", "<=", "==", "!=", "in"];
        assert_eq!(labels("any(items, $index "), of_a_position);
        assert_eq!(labels("any(user, $name "), COMPARED);
        assert!(labels("any(items, $record.ok ").contains(&"== null".to_owned()));
        assert!(!labels("any(items, $record.ok ").contains(&">".to_owned()));

        let details = |text: &str| -> Vec<String> {
            at_end(text).into_iter().map(|offer| offer.detail).collect()
        };
        assert_eq!(details("any(user, $rec"), ["the whole record"]);
        assert_eq!(details("any(user, $ind"), ["position, from 0"]);
        assert_eq!(details("any(user, $nam"), ["the key, in an object"]);
        assert_eq!(details("sum"), [filters::ADDS_UP.as_str()]);
        assert_eq!(details("numb"), ["a text as a number"]);
        assert_eq!(details("tex"), ["a value as text"]);
        assert_eq!(details("jso"), ["the JSON inside a text"]);
    }

    /// Nothing is known of what stands in a text. The fields of the record can have the same
    /// names.
    #[test]
    fn behind_json_nothing_is_known() {
        for text in [
            "json(level).",
            "json(level).lev",
            "json(level).user.em",
            "json(level)[0].lev",
            "json(level).level in ",
            "any(json(level).items, pr",
        ] {
            assert_eq!(labels(text), Vec::<String>::new(), "{text}");
        }
        for text in ["json(level) ", "json(level).ok ", "json(level)[0].ok[1] "] {
            assert_eq!(
                labels(text).len(),
                13,
                "{text}: as a field that is not known"
            );
        }
        for text in ["sum(items, price) ", "number(level) ", "text(level) "] {
            assert_eq!(labels(text).len(), 13, "{text}");
        }
        // A path that touches no call.
        assert_eq!(labels("exists(level) .ok "), ["==", "!=", "is", "== null"]);
    }

    /// Whatever is offered can be put in: what comes of it is read, and a field and a name
    /// are what their details say. So the names here are those of fields, words of the
    /// language, and texts that are no words.
    #[test]
    fn every_offer_is_read_as_what_it_says() {
        const WORDS: [&str; 22] = [
            "x", "price", "and", "OR", "not", "in", "is", "contains", "matches", "true", "null",
            "len", "any", "json", "string", "date", "record", "index", "é", "a b", "$record",
            "q\"\\",
        ];
        let key = |name: &str| FieldStep::Key(name.to_owned());
        // The detail is the path itself.
        let note = |root: &str, path: &[FieldStep]| -> &'static str {
            Box::leak(format!("{root}{path:?}").into_boxed_str())
        };
        let shape = |root: &str, starts: &[Vec<FieldStep>]| {
            let mut fields = Vec::new();
            for start in starts {
                for word in WORDS {
                    let path = [&start[..], &[key(word)]].concat();
                    let about = About::Detail(note(root, &path));
                    fields.push((Cow::Owned(path), about));
                }
            }
            Shape::Fields {
                fields,
                is_whole: true,
            }
        };
        let each = FieldStep::Each;
        let value = shape(
            "Item",
            &[vec![], vec![key("x")], vec![key("l"), each.clone()]],
        );
        let list = shape("Item", &[vec![each.clone()], vec![each.clone(), key("x")]]);
        let record = shape(
            "Record",
            &[vec![], vec![each.clone()], vec![key("l"), each]],
        );
        // A query cannot have the last two as names.
        let words = &WORDS[..WORDS.len() - 3];
        let names = words.iter().enumerate().map(|(place, name)| KnownName {
            name,
            detail: note(&format!("Name({place})"), &[]),
            value: shape(&format!("Name({place})"), &[vec![]]),
        });
        let names: Vec<_> = names.collect();

        let place = |looks| ParserAround {
            names: if looks == Looks::Item { words } else { &[] },
            has_value: looks != Looks::Record,
            is_item: looks == Looks::Item,
        };
        let read = |text: &str, looks| {
            let end = (text.len(), text.len());
            parse_within(text, &tokens(text), end, place(looks), day_exists)
        };
        let mut seen = 0;
        let mut faults = Vec::new();
        for (looks, value) in [
            (Looks::Record, &value),
            (Looks::Value, &value),
            (Looks::Item, &value),
            (Looks::Item, &list),
        ] {
            let around = Surroundings {
                looks,
                value: value.clone(),
                record: record.clone(),
                names: if looks == Looks::Item {
                    names.clone()
                } else {
                    Vec::new()
                },
                container: ContainerKind::Object,
            };
            for (before, after) in [
                ("", ""),
                ("not ", ""),
                ("1 + ", ""),
                ("exists(", ")"),
                ("any(.l, ", ")"),
                ("any(x, ", ")"),
                ("sum($record.l, ", ") > 1"),
                ("any(.l[*], any(.x, ", "))"),
                ("json(.x).a == 1 and ", ""),
                ("any(.l, $index + ", ")"),
            ] {
                let mut typed = vec!["", ".", "x", ".x", "p", ".pr", "a", ".a", "$", "$record."];
                typed.extend([
                    "$record.x",
                    "$record.\"a",
                    "x.",
                    "x.p",
                    "price.i",
                    "x == 1 and .",
                    "[",
                    ".[",
                ]);
                typed.extend(["x[", "json(.x)[", "json(.x).a[", "json(.x).", "json(.x) "]);
                typed.extend([
                    "x ",
                    ".x ",
                    "$record.x ",
                    ". ",
                    "x == $record.p",
                    "x == x.p",
                    "x == ",
                    "x != p",
                    ".x contains ",
                    "$record.x > ",
                    "$record.x > a",
                    "x.x < ",
                    "x.x == .",
                    "x in [",
                    "x is ",
                ]);
                for typed in typed {
                    let text = format!("{before}{typed}");
                    for offer in complete_within(&text, &around) {
                        let units: Vec<u16> = text.encode_utf16().collect();
                        let kept = String::from_utf16(&units[..offer.replace.start]);
                        let filled = kept.expect("whole characters") + &offer.insert;
                        let end = match offer.kind {
                            CompletionKind::Field | CompletionKind::Type => "",
                            CompletionKind::Record if offer.insert.ends_with('.') => "a",
                            CompletionKind::Function if offer.label.contains(", ") => ".a, .a)",
                            CompletionKind::Function => ".a)",
                            CompletionKind::Operator => match offer.label.as_str() {
                                "in" => "[1]",
                                "is" => "string",
                                "matches" => "/a/",
                                "== null" => "",
                                _ => "1",
                            },
                            _ => "",
                        };
                        // Only a path stands in `exists`.
                        let is_path = offer.kind == CompletionKind::Field && !typed.contains(' ');
                        if before == "exists(" && !is_path {
                            continue;
                        }
                        let whole = format!("{filled}{end}{after}");
                        if let Err(mistake) = read(&whole, looks) {
                            faults.push(format!(
                                "{text}| offers {}: {whole}: {}",
                                offer.label, mistake.message
                            ));
                            continue;
                        }
                        seen += 1;
                        if offer.kind != CompletionKind::Field {
                            continue;
                        }
                        // Behind the comma of a call, so that `$record` is another path.
                        let alone = format!("any(.l, {})", offer.insert);
                        let tree = read(&alone, looks).expect("it was read above");
                        let Tree::Call(_, arguments) = tree else {
                            panic!("{alone} is a call");
                        };
                        let Tree::Path(origin, steps) = &arguments[1] else {
                            panic!("{text}| offers {}, which is no path", offer.label);
                        };
                        let detail = &offer.detail;
                        // In a call the path in the detail has that of the items before it.
                        let steps = format!("{steps:?}");
                        let is_same = detail.ends_with(&steps[1..]);
                        let is_there = match origin {
                            Origin::Item => !detail.starts_with("Name"),
                            origin => detail.starts_with(&format!("{origin:?}[")),
                        };
                        if !(is_same && is_there) {
                            faults.push(format!("{text}| offers {}: {detail}", offer.label));
                        }
                    }
                }
            }
        }
        let first: Vec<_> = faults.iter().take(20).collect();
        assert!(faults.is_empty(), "{} of {seen}: {first:#?}", faults.len());
        assert!(seen > 10_000, "{seen}");
    }

    #[test]
    fn a_name_and_a_field_of_the_same_name() {
        let shape = |name: &str| Shape::Fields {
            fields: vec![(vec![key(name)].into(), About::Detail("num"))],
            is_whole: true,
        };
        let known = |name, value| KnownName {
            name,
            detail: "record",
            value,
        };
        let mut around = Surroundings {
            looks: Looks::Item,
            value: shape("price"),
            record: Shape::Nothing,
            names: vec![known("price", shape("a")), known("and", shape("a"))],
            container: ContainerKind::List,
        };
        let inserts = |around: &Surroundings<'_>, text: &str| -> Vec<String> {
            let offers = complete_within(text, around).into_iter();
            let fields = offers.filter(|offer| offer.kind != CompletionKind::Function);
            fields.map(|offer| offer.insert).collect()
        };
        assert_eq!(inserts(&around, "pr"), ["price ", ".price "]);
        assert_eq!(inserts(&around, ".pr"), [".price "]);
        assert_eq!(inserts(&around, ".price"), Vec::<String>::new());
        assert_eq!(inserts(&around, "any(l, pr"), ["price "]);
        assert_eq!(
            inserts(&around, "an"),
            Vec::<String>::new(),
            "`and` is no name here"
        );
        around.names.clear();
        assert_eq!(inserts(&around, "pr"), ["price "]);
        for text in ["json(p)[", "json(p).a[", "price[", "$record[", ".["] {
            assert_eq!(inserts(&around, text), Vec::<String>::new(), "{text}");
        }
    }

    #[test]
    fn a_condition_of_a_query() {
        let profile = profile();
        let items: Vec<_> = profile.fields[10..]
            .iter()
            .map(|field| (Cow::Borrowed(&field.path.0[2..]), About::Field(field)))
            .collect();
        let made = Shape::Fields {
            fields: vec![(vec![key("n")].into(), About::Detail("obj"))],
            is_whole: true,
        };
        let known = |name, detail, value: &Shape<'static>| KnownName {
            name,
            detail,
            value: value.clone(),
        };
        let profile: &'static Profile = Box::leak(Box::new(super::tests::profile()));
        let record = Shape::Records(profile);
        let mut around = Surroundings {
            looks: Looks::Item,
            value: Shape::Fields {
                fields: items,
                is_whole: false,
            },
            record: record.clone(),
            names: vec![
                known("x", "item", &made),
                known("r", "record", &record),
                known("x", "record", &record),
            ],
            container: ContainerKind::List,
        };
        let labels = |around: &Surroundings<'_>, text: &str| -> Vec<String> {
            let offers = complete_within(text, around).into_iter();
            offers.map(|offer| offer.label).collect()
        };
        let all = labels(&around, "");
        assert_eq!(all[..5], ["x", "r", "price", ".in", "parts"]);
        assert!(all.contains(&"$record.".to_owned()) && all.contains(&"$index".to_owned()));
        assert!(!all.contains(&"$name".to_owned()));
        for (text, expected) in [
            ("price > r.la", &["r.latency"][..]),
            ("r.level in [", &["\"info\"", "\"error\""]),
            ("x.", &["x.n"]),
            ("$record.lev", &["$record.level"]),
            ("lev", &[]),
            (".x", &[]),
            ("any(r.items, pr", &["price"]),
            ("any(parts, si", &["size"]),
        ] {
            assert_eq!(labels(&around, text), expected, "{text}");
        }
        assert!(labels(&around, "r.ok ").contains(&"== null".to_owned()));
        let offers = complete_within("(", &around);
        assert_eq!((&*offers[0].insert, &*offers[0].detail), ("x ", "item"));
        assert_eq!(complete_within("x.", &around)[0].detail, "obj");

        // A path that begins with a dot of its own.
        let mut agent = field(vec![key("user-agent")], 1.0, &[SeenType::String]);
        agent.values = values(&[(text("curl"), 0.5)]);
        let mut and = field(vec![key("and")], 1.0, &[SeenType::String]);
        and.values = values(&[(text("x"), 0.5)]);
        let odd = Profile {
            fields: vec![agent, and],
            ..Profile::default()
        };
        let odd = Shape::Records(&odd);
        let odd = Surroundings {
            looks: Looks::Item,
            value: odd.clone(),
            record: odd.clone(),
            names: vec![KnownName {
                name: "r",
                detail: "record",
                value: odd.clone(),
            }],
            container: ContainerKind::List,
        };
        for start in ["$record", "r", ""] {
            let offered = [".\"user-agent\"", ".and"].map(|path| format!("{start}{path}"));
            if !start.is_empty() {
                assert_eq!(labels(&odd, &format!("{start}.")), offered);
            }
            let [agent, and] = offered;
            // The value, and then the other field.
            assert_eq!(labels(&odd, &format!("{agent} == "))[0], "\"curl\"");
            assert_eq!(labels(&odd, &format!("{and} == "))[0], "\"x\"");
            assert!(labels(&odd, &format!("{agent} == ")).contains(&and));
            assert!(labels(&odd, &format!("{and} == ")).contains(&agent));
        }

        around.looks = Looks::Value;
        let all = labels(&around, "$");
        assert_eq!(all[..2], ["$record.", "$line"]);
        around.value = Shape::Nothing;
        assert!(labels(&around, "pr").is_empty());
    }

    #[test]
    fn operators_fit_the_field() {
        let of_a_number = ["==", "!=", ">", ">=", "<", "<=", "in", "is", "== null"];
        let of_a_position = [">", ">=", "<", "<=", "==", "!=", "in"];
        let of_both = [
            "==",
            "!=",
            ">",
            ">=",
            "<",
            "<=",
            "contains",
            "startswith",
            "endswith",
            "matches",
            "in",
            "is",
            "== null",
        ];
        for (text, operators) in [
            ("$valid ", &["==", "!="][..]),
            ("$line ", &of_a_position),
            ("$bytes ", &of_a_position),
            ("$raw ", &["contains", "matches", "startswith", "endswith"]),
            ("$key ", &COMPARED),
            ("level ", &of_a_text()),
            ("code ", &of_a_number),
            ("latency ", &of_both),
            ("tags ", &["==", "!=", "contains", "is", "== null"]),
            ("ok ", &["==", "!=", "is", "== null"]),
            ("items[0].price ", &of_a_number),
            ("unknown ", &of_both),
            ("lower(level) ", &of_both),
            ("$b ", &of_both),
            ("ok and $lines ", &of_both),
            ("level == $b ", &[]),
        ] {
            assert_eq!(labels(text), operators, "{text}");
        }
    }

    #[test]
    fn fields_come_behind_the_values() {
        let texts = [
            "level",
            "latency",
            "user.email",
            ".\"user-agent\"",
            "tags[]",
        ];
        let others = [
            "code",
            "ok",
            "user",
            "tags",
            "items",
            "items[].price",
            "items[].in",
            "items[].parts",
            "items[].parts[].size",
        ];
        let without = |names: &[&'static str], left: &str| -> Vec<&'static str> {
            let names = names.iter().copied();
            names.filter(|name| *name != left).collect()
        };
        let of_level = without(&texts, "level");
        let numbers = ["items[].price", "items[].in", "items[].parts[].size"];
        for (text, values, fields) in [
            // Numbers of both kinds, and the texts that were seen there too.
            (
                "latency > ",
                &["-3", "40", "800", "9e3"][..],
                [
                    &["level", "code", "user.email", ".\"user-agent\"", "tags[]"][..],
                    &numbers,
                    &["ok", "user", "tags", "items", "items[].parts"],
                ]
                .concat(),
            ),
            (
                "level == ",
                &["\"info\"", "\"error\""],
                [&of_level[..], &others].concat(),
            ),
            (
                "level contains ",
                &["\"info\"", "\"error\""],
                [&of_level[..], &others].concat(),
            ),
            // A test on text looks for texts, whatever stands at its left.
            (
                "code startswith ",
                &[],
                [&texts[..], &without(&others, "code")].concat(),
            ),
            (
                "ok == ",
                &[],
                vec![
                    "level",
                    "latency",
                    "code",
                    "user",
                    "user.email",
                    ".\"user-agent\"",
                    "tags",
                    "tags[]",
                    "items",
                    "items[].price",
                    "items[].in",
                    "items[].parts",
                    "items[].parts[].size",
                ],
            ),
            (
                "$line >= ",
                &[],
                [
                    &["latency", "code"][..],
                    &numbers,
                    &[
                        "level",
                        "ok",
                        "user",
                        "user.email",
                        ".\"user-agent\"",
                        "tags",
                        "tags[]",
                    ],
                    &["items", "items[].parts"],
                ]
                .concat(),
            ),
            // None in a list, for a pattern and for a kind, and in quotes.
            ("level in ", &["\"info\"", "\"error\""], vec![]),
            ("level in [", &["\"info\"", "\"error\""], vec![]),
            ("level not in [\"x\", ", &["\"info\"", "\"error\""], vec![]),
            ("code in [l", &["null"], vec![]),
            ("level matches ", &[], vec![]),
            ("level == \"", &["\"info\"", "\"error\""], vec![]),
            ("code == \"l", &["null"], vec![]),
            // With a word typed: the types come first, then those that begin with it.
            ("level == e", &["\"error\""], vec!["user.email"]),
            ("code == la", &[], vec!["latency"]),
            (
                "code == i",
                &[],
                vec![
                    "items[].price",
                    "items[].in",
                    "items[].parts[].size",
                    "items",
                    "items[].parts",
                ],
            ),
            ("code == LEV", &[], vec!["level"]),
            ("code == .us", &[], vec!["user", "user.email"]),
            (
                "code == items[*].p",
                &[],
                vec!["items[].price", "items[].parts[].size", "items[].parts"],
            ),
            ("code == zz", &[], vec![]),
            ("latency > 4", &[], vec![]),
            // What stands there whole is not offered.
            ("code == user", &[], vec!["user.email"]),
            // Of the items, inside of a call.
            (
                "any(items, price > ",
                &[],
                vec![".in", "parts[].size", "parts"],
            ),
            // From the record on it is the same field.
            ("$record.level == lev", &[], vec![]),
        ] {
            let found = labels(text);
            let (first, behind) = found.split_at(values.len().min(found.len()));
            assert_eq!(first, values, "{text}");
            assert_eq!(behind, fields, "{text}");
        }
        assert!(labels("level is ").iter().all(|label| label != "code"));
        assert_eq!(accepted("code == lat"), "code == latency ");
        let offer = &at_end("code == lat")[0];
        assert_eq!(offer.kind, CompletionKind::Field);
        assert_eq!(offer.detail, format!("{} · ≈>99.9%", filters::TYPE_MIX));
    }

    /// The fields from where the left side begins come too, behind those of the item.
    #[test]
    fn fields_are_offered_from_where_the_left_side_begins() {
        let shape = |names: &[(&'static str, SeenType)]| {
            let fields = names
                .iter()
                .map(|(name, seen)| field(vec![key(name)], 1.0, &[*seen]));
            Shape::Records(Box::leak(Box::new(Profile {
                fields: fields.collect(),
                ..Profile::default()
            })))
        };
        use SeenType::{Integer, Number, String};
        let around = Surroundings {
            looks: Looks::Item,
            value: shape(&[("name", String), ("qty", Integer), ("r", Integer)]),
            record: shape(&[("limit", Number), ("owner", String)]),
            names: vec![KnownName {
                name: "r",
                detail: "record",
                value: shape(&[("total", Integer), ("city", String), ("rate", Number)]),
            }],
            container: ContainerKind::List,
        };
        for (text, expected) in [
            ("qty > ", &[".r", "name"][..]),
            ("r.total > ", &["qty", ".r", "r.rate", "name", "r.city"]),
            // `r` alone is typed whole.
            ("r.total > r", &["r.rate"]),
            ("r.total > .r", &[]),
            ("$record.owner == ", &["name", "qty", ".r", "$record.limit"]),
            ("$record.limit < l", &[]),
            ("r.city == c", &[]),
            ("r.city == t", &["r.total"]),
            // Steps behind a name are its own, as before.
            ("qty > r.t", &["r.total"]),
        ] {
            let offers = complete_within(text, &around).into_iter();
            let labels: Vec<_> = offers.map(|offer| offer.label).collect();
            assert_eq!(labels, expected, "{text}");
        }
    }

    /// Which types count as those of the left side, and what comes first among them.
    #[test]
    fn the_same_type_comes_first() {
        use SeenType::{Array, Boolean, Integer, Null, String};
        let profile = Profile {
            fields: vec![
                field(vec![key("z")], 1.0, &[Null]),
                field(vec![key("n")], 1.0, &[Integer]),
                field(vec![key("a"), key("xb")], 1.0, &[Integer]),
                field(vec![key("xa")], 1.0, &[Integer]),
                field(vec![key("s")], 1.0, &[Null, String]),
                field(vec![key("t")], 1.0, &[String]),
                field(vec![key("ok")], 1.0, &[Boolean]),
                field(vec![key("l")], 1.0, &[Array]),
                field(vec![key("l"), FieldStep::Each, key("q")], 1.0, &[Integer]),
            ],
            ..Profile::default()
        };
        let labels = |text: &str| -> Vec<std::string::String> {
            let offers = complete(text, ContainerKind::Object, Some(&profile)).into_iter();
            let fields = offers.filter(|offer| offer.kind == CompletionKind::Field);
            fields.map(|offer| offer.label).collect()
        };
        assert_eq!(labels("n > x"), ["xa", "a.xb"], "the beginning first");
        assert_eq!(labels("s == ")[..2], ["t", "z"], "null is no type");
        assert_eq!(labels("$valid == ")[..2], ["ok", "z"]);
        assert_eq!(labels("$key == ")[..3], ["s", "t", "z"]);
        assert_eq!(labels("$raw != ")[..3], ["s", "t", "z"]);
        assert_eq!(labels("any(l, $index < ")[..1], ["q"]);
        // Inside of a call `$record` is something else than `.`.
        let both = [
            "q",
            "$record.a.xb",
            "$record.xa",
            "$record.l[].q",
            "$record.z",
        ];
        assert_eq!(labels("any(l, $record.n > ")[..5], both);
        assert_eq!(labels("$record.n > ")[..3], ["a.xb", "xa", "l[].q"]);
    }

    #[test]
    fn fifty_fields_are_offered_at_most() {
        let named = |seen: SeenType, start: &str| {
            let names = (0..60).map(|at| format!("{start}{at}"));
            let fields = names.map(|name| field(vec![key(&name)], 1.0, &[seen]));
            fields.collect::<Vec<_>>()
        };
        let mut fields = named(SeenType::Boolean, "b");
        fields.extend(named(SeenType::Integer, "n"));
        fields[60].values = values(&[(Scalar::Number("7".to_owned()), 1.0)]);
        let profile = Profile {
            fields,
            ..Profile::default()
        };
        let offers = complete("n0 > ", ContainerKind::List, Some(&profile));
        assert_eq!(COMPLETED_FIELDS_MAX, 50);
        // A value takes no place of a field.
        assert_eq!(offers.len(), 1 + COMPLETED_FIELDS_MAX);
        assert_eq!([&*offers[1].label, &*offers[50].label], ["n1", "n50"]);
    }

    #[test]
    fn the_details_are_those_of_the_reference() {
        let details = |text: &str| -> Vec<String> {
            at_end(text).into_iter().map(|offer| offer.detail).collect()
        };
        assert_eq!(details("lev"), [format!("{} · 100%", filters::TYPE_STR)]);
        assert_eq!(details("lat"), [format!("{} · ≈>99.9%", filters::TYPE_MIX)]);
        assert_eq!(details("cod"), [format!("{} · ≈<0.1%", filters::TYPE_INT)]);
        assert_eq!(details("code == ")[..3], ["≈50%", "≈25%", "≈6.3%"]);
        assert_eq!(details("any(tags, . == "), ["≈150%"]);
        assert_eq!(
            details("latency > ")[..4],
            [
                &filters::MINIMUM,
                &filters::MEDIAN,
                &filters::P95,
                &filters::MAXIMUM
            ]
            .map(|text| text.as_str())
        );
        assert_eq!(inserts("latency > ")[..4], ["-3", "40", "800", "9e3"]);
        assert!(details("latency > 4").is_empty());
        assert_eq!(
            details("$valid == ")[..2],
            [
                filter_bar::BROKEN_LINES.as_str(),
                filters::READABLE_RECORDS.as_str()
            ]
        );
        assert_eq!(labels("$valid == ")[..2], ["false", "true"]);
        assert_eq!(details("level is em"), ["", ""], "email and empty");
        assert_eq!(details("len"), [filters::LENGTH_OF.as_str()]);
    }

    #[test]
    fn a_whole_profile_has_exact_shares() {
        let profile = Profile {
            whole: true,
            ..profile()
        };
        for (text, detail) in [
            ("lev", format!("{} · 100%", filters::TYPE_STR)),
            ("cod", format!("{} · <0.1%", filters::TYPE_INT)),
            ("level == ", "91.4%".to_owned()),
            ("ok and us", format!("{} · 50%", filters::TYPE_OBJ)),
        ] {
            let offers = complete(text, ContainerKind::List, Some(&profile));
            assert_eq!(offers[0].detail, detail, "{text}");
            assert!(offers.iter().all(|offer| !offer.detail.contains('≈')));
        }
    }

    #[test]
    fn the_name_of_the_member_is_offered_in_an_object() {
        let offers = |container| complete("$", container, None);
        let list = offers(ContainerKind::List);
        assert_eq!(list.len(), 4);
        let object = offers(ContainerKind::Object);
        assert_eq!(object[..4], list);
        assert_eq!(
            (object[4].label.as_str(), object[4].detail.as_str()),
            ("$key", filters::MEMBER_NAME.as_str())
        );
    }

    #[test]
    fn a_value_is_written_as_json() {
        assert_eq!(quoted("a\"\\\u{1}\n\u{c}é"), r#""a\"\\\u0001\n\fé""#);
    }
}
