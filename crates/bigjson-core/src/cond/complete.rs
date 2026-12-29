//! What can be put in at the cursor (Conditions reference, sections 13 and
//! 14.4). Everything is found from the tokens before the cursor, because an
//! unfinished text has no tree.

use std::fmt::Write as _;

use bigjson_text::{filter_bar, filters};

use super::lexer::{
    Arithmetic, Keyword, Lexeme, Lexical, Reason, follows_is, tokens_without_patterns,
};
use super::tree::{Function, Kind};
use super::{Completion, CompletionKind, MetaField, TextSpan};
use crate::kind::ContainerKind;
use crate::limits::TOP_VALUES_MAX;
use crate::path::{FieldPath, FieldStep};
use crate::profile::{Field, Profile, Scalar, SeenType};

/// The completions at the end of `text`, which is the part before the cursor.
pub(super) fn complete(
    text: &str,
    container: ContainerKind,
    profile: Option<&Profile>,
) -> Vec<Completion> {
    let tokens = tokens_without_patterns(text);
    let typed = typed_part(text, &tokens);
    let before = &tokens[..typed.first];
    let place = place(before);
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
        scope: scope(before),
        container,
        profile,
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
        Place::Value(value) => cursor.values(&value),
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

/// What a comparison is about.
#[derive(Clone, Debug, PartialEq)]
enum Subject {
    /// A field, from the start of the scope. Positions are written as `[*]`,
    /// because the profile does not tell items apart.
    Path(Vec<FieldStep>),
    Meta(MetaField),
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
fn place(before: &[Lexeme]) -> Place {
    let Some((last, others)) = before.split_last() else {
        return Place::Operand;
    };
    if follows_is(before) {
        return Place::Kind;
    }
    if let Some(list) = open_list(before) {
        return Place::Value(Expected::new(subject_at_end(&before[..list - 1])));
    }
    match &last.kind {
        Lexical::Keyword(Keyword::In) => Place::Value(Expected {
            as_list: true,
            ..Expected::new(subject_at_end(others))
        }),
        Lexical::Compare(_) => Place::Value(Expected::new(subject_at_end(others))),
        Lexical::Keyword(Keyword::Matches) => Place::Value(Expected {
            is_pattern: true,
            ..Expected::new(subject_at_end(others))
        }),
        Lexical::Keyword(
            Keyword::Contains | Keyword::Icontains | Keyword::Startswith | Keyword::Endswith,
        ) => Place::Value(Expected {
            only_texts: true,
            ..Expected::new(subject_at_end(others))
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
        _ => match subject_at_end(before) {
            _ if is_compared(before) => Place::Connector,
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
fn subject_at_end(tokens: &[Lexeme]) -> Subject {
    let tokens = match tokens.split_last() {
        Some((last, others)) if matches!(last.kind, Lexical::Keyword(Keyword::Not)) => others,
        _ => tokens,
    };
    if tokens.is_empty() {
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
        let field = MetaField::ALL
            .into_iter()
            .find(|field| field.name() == name);
        return field.map_or(Subject::Other, Subject::Meta);
    }
    steps(path).map_or(Subject::Other, Subject::Path)
}

/// The steps of a path. `None` when the tokens are not one finished path.
fn steps(path: &[Lexeme]) -> Option<Vec<FieldStep>> {
    if !matches!(path.first()?.kind, Lexical::Field(_) | Lexical::Dot) {
        return None;
    }
    if path.len() > 1 && matches!(path.last()?.kind, Lexical::Dot) {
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
    (!in_brackets).then_some(steps)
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
                depth -= 1;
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

/// Where paths start at the end of the tokens: inside the condition of `any`,
/// `all` and `count` at the items of their array. `None` when these are no
/// fields that the profile could know.
///
/// The text can be nested deeper than a condition may be, so only the path of the
/// innermost place is held: each call adds its steps, and its end takes them off.
fn scope(tokens: &[Lexeme]) -> Option<Vec<FieldStep>> {
    /// A `(` that is not closed yet.
    struct Open {
        /// Whether it belongs to `any`, `all` or `count`.
        tests_items: bool,
        /// How many steps the scope around it has, and whether it is known.
        around: (usize, bool),
        /// Its place, until the first comma.
        start: Option<usize>,
    }
    let mut open: Vec<Open> = Vec::new();
    let mut scope = Vec::new();
    let mut is_known = true;
    let mut brackets = 0_usize;
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Lexical::Punctuation('(') => {
                let name = at.checked_sub(1).and_then(|name| function_at(tokens, name));
                open.push(Open {
                    tests_items: matches!(name, Some("any" | "all" | "count" | "sum")),
                    around: (scope.len(), is_known),
                    start: Some(at + 1),
                });
            }
            Lexical::Punctuation(')') => {
                if let Some(closed) = open.pop() {
                    scope.truncate(closed.around.0);
                    is_known = closed.around.1;
                }
            }
            Lexical::Punctuation('[') => brackets += 1,
            Lexical::Punctuation(']') => brackets = brackets.saturating_sub(1),
            Lexical::Punctuation(',') if brackets == 0 => {
                let Some(call) = open.last_mut().filter(|call| call.tests_items) else {
                    continue;
                };
                if let Some(start) = call.start.take() {
                    match steps_to_items(&tokens[start..at]) {
                        Some(steps) => scope.extend(steps),
                        None => is_known = false,
                    }
                }
            }
            _ => {}
        }
    }
    is_known.then_some(scope)
}

/// The steps to the items of an array, when the array is a path alone.
fn steps_to_items(array: &[Lexeme]) -> Option<Vec<FieldStep>> {
    if array.is_empty() || path_start(array) > 0 {
        return None;
    }
    let mut steps = steps(array)?;
    // The values of a path with `[*]` are the items themselves.
    let is_fan = array.iter().enumerate().any(|(at, token)| {
        let each = matches!(token.kind, Lexical::Punctuation('*'));
        let empty = at > 0
            && matches!(token.kind, Lexical::Punctuation(']'))
            && matches!(array[at - 1].kind, Lexical::Punctuation('['));
        each || empty
    });
    if !is_fan {
        steps.push(FieldStep::Each);
    }
    Some(steps)
}

// ------------------------------------------------------------------- the offers

struct Cursor<'a> {
    /// The typed part, as typed, but a text without its quotes.
    typed: &'a str,
    replace: TextSpan,
    scope: Option<Vec<FieldStep>>,
    container: ContainerKind,
    profile: Option<&'a Profile>,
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
        let needle = typed.strip_prefix('.').unwrap_or(&typed);

        let mut offers = Vec::new();
        let mut later = Vec::new();
        for (path, field) in self.fields() {
            let label = path.to_string();
            let lower = label.to_lowercase();
            if lower == needle || lower == typed {
                continue;
            }
            let detail = format!("{} · {}", type_name(field), self.share(field.presence));
            let offer = self.offer(
                CompletionKind::Field,
                &*label,
                format!("{label}{space}"),
                detail,
            );
            if lower.starts_with(needle) {
                offers.push(offer);
            } else if lower.split('.').any(|part| part.starts_with(needle)) {
                later.push(offer);
            }
        }
        offers.append(&mut later);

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

        let fields = MetaField::ALL.into_iter().filter(|field| {
            let name = field.name();
            let is_there = *field != MetaField::Key || self.container == ContainerKind::Object;
            is_there
                && name != needle
                && (name.starts_with(needle) || name[1..].starts_with(needle))
        });
        offers.extend(fields.map(|field| {
            let insert = format!("{}{space}", field.name());
            self.offer(
                CompletionKind::Record,
                field.name(),
                insert,
                meta_detail(field),
            )
        }));
        offers
    }

    /// The fields that can be named here, with their paths from the scope on.
    fn fields(&self) -> impl Iterator<Item = (FieldPath, &'a Field)> {
        let fields = self.profile.map_or(&[][..], |profile| &profile.fields);
        let scope = self.scope.as_ref();
        fields.iter().filter_map(move |field| {
            let scope = scope?;
            let rest = field.path.0.strip_prefix(&scope[..])?;
            // Inside a call only the members of the items are offered.
            let is_member = scope.is_empty() || matches!(rest.first(), Some(FieldStep::Key(_)));
            (is_member && !rest.is_empty()).then(|| (FieldPath(rest.to_vec()), field))
        })
    }

    fn field(&self, steps: &[FieldStep]) -> Option<&'a Field> {
        let path = [self.scope.as_ref()?, steps].concat();
        let fields = &self.profile?.fields;
        fields.iter().find(|field| field.path.0 == path)
    }

    fn share(&self, share: f64) -> String {
        share_text(share, self.profile.is_some_and(|profile| profile.whole))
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
        let Some(steps) = steps(typed).filter(|steps| self.field(steps).is_some()) else {
            return Vec::new();
        };
        let end = self.replace.end;
        let operators = self.operators_for(&Subject::Path(steps)).into_iter();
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
            Subject::Meta(MetaField::Line | MetaField::Bytes) => {
                return vec![">", ">=", "<", "<=", "==", "!=", "in"];
            }
            Subject::Meta(MetaField::Raw) => {
                return vec!["contains", "matches", "startswith", "endswith"];
            }
            Subject::Meta(MetaField::Key) => {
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
            Subject::Path(steps) => self.field(steps).map(|field| &field.types),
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
        let steps = match &expected.subject {
            _ if expected.is_pattern => return Vec::new(),
            Subject::Meta(MetaField::Valid) => {
                return vec![
                    (Scalar::Boolean(false), filter_bar::BROKEN_LINES.to_string()),
                    (Scalar::Boolean(true), filters::READABLE_RECORDS.to_string()),
                ];
            }
            Subject::Path(steps) => steps,
            _ => return Vec::new(),
        };
        let Some(field) = self.field(steps) else {
            return Vec::new();
        };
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
            .map(|seen| (seen.value.clone(), self.share(seen.share)))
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
        "==" => filter_bar::EQUALS.as_str(),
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
            // A comparison, and a test on text.
            ("level == ", vec!["\"info\"", "\"error\""]),
            ("level contains ", vec!["\"info\"", "\"error\""]),
            ("level matches ", vec![]),
            ("code startswith ", vec![]),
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
        assert!(
            scope(&tokens_without_patterns(&text)).is_some_and(|scope| scope.len() == 2 * levels)
        );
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
    fn the_details_are_those_of_the_reference() {
        let details = |text: &str| -> Vec<String> {
            at_end(text).into_iter().map(|offer| offer.detail).collect()
        };
        assert_eq!(details("lev"), [format!("{} · 100%", filters::TYPE_STR)]);
        assert_eq!(details("lat"), [format!("{} · ≈>99.9%", filters::TYPE_MIX)]);
        assert_eq!(details("cod"), [format!("{} · ≈<0.1%", filters::TYPE_INT)]);
        assert_eq!(details("code == "), ["≈50%", "≈25%", "≈6.3%"]);
        assert_eq!(details("any(tags, . == "), ["≈150%"]);
        assert_eq!(
            details("latency > "),
            [
                &filters::MINIMUM,
                &filters::MEDIAN,
                &filters::P95,
                &filters::MAXIMUM
            ]
            .map(|text| text.as_str())
        );
        assert_eq!(inserts("latency > "), ["-3", "40", "800", "9e3"]);
        assert!(details("latency > 4").is_empty());
        assert_eq!(
            details("$valid == "),
            [
                filter_bar::BROKEN_LINES.as_str(),
                filters::READABLE_RECORDS.as_str()
            ]
        );
        assert_eq!(labels("$valid == "), ["false", "true"]);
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
