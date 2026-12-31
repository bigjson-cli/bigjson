//! Tokens to the syntax tree (Conditions reference, sections 3, 12.2 and 12.3).

use std::cmp::min;

use bigjson_text::{Text, filters};

use super::MetaField;
use super::lexer::{Arithmetic, Keyword, Lexeme, Lexical, Mistake, is_space};
use super::moment::{DayExists, moment};
use super::number::Number;
use super::tree::{
    Function, ItemField, Kind, Literal, Origin, RECORD, TextTest, Tree, dollar_names,
};
use crate::limits::{CONDITION_MAX_DEPTH, HINT_MAX_DISTANCE};
use crate::path::FieldStep;

/// What stands around a condition.
#[derive(Clone, Copy, Default)]
pub(super) struct Around<'a> {
    /// The names that hold there, the innermost first.
    pub(super) names: &'a [&'a str],
    /// `.` is something else than the record.
    pub(super) has_value: bool,
    /// What `.` is has a place in a list.
    pub(super) is_item: bool,
}

/// Parses the tokens of `text`. The first mistake ends it.
pub(super) fn parse(text: &str, tokens: &[Lexeme], day_exists: DayExists) -> Result<Tree, Mistake> {
    let end = text.trim_end_matches(is_space).len();
    parse_within(text, tokens, (end, end), Around::default(), day_exists)
}

/// The same for a condition inside of a longer text. `end` is what a mistake at its end
/// marks.
pub(super) fn parse_within(
    text: &str,
    tokens: &[Lexeme],
    end: (usize, usize),
    around: Around<'_>,
    day_exists: DayExists,
) -> Result<Tree, Mistake> {
    if let Some(mistake) = Mistake::first(tokens) {
        return Err(mistake);
    }
    let mut parser = Parser {
        text,
        tokens,
        at: 0,
        depth: 0,
        inside: 0,
        end,
        around,
        day_exists,
    };
    let tree = parser.or().map_err(|mistake| *mistake)?;
    match parser.token() {
        None => Ok(tree),
        Some(token) => Err(parser.left_over(&tree, token)),
    }
}

struct Parser<'a> {
    text: &'a str,
    tokens: &'a [Lexeme],
    /// The next token.
    at: usize,
    /// How many parentheses, calls, `not` and unary minus are open.
    depth: usize,
    /// In how many calls that go over items this is, behind their first argument.
    inside: usize,
    end: (usize, usize),
    around: Around<'a>,
    day_exists: DayExists,
}

/// The mistake is boxed to keep the frames of the recursion small.
type Parsed<T> = Result<T, Box<Mistake>>;

impl<'a> Parser<'a> {
    fn token(&self) -> Option<&'a Lexeme> {
        self.tokens.get(self.at)
    }

    fn kind(&self) -> Option<&'a Lexical> {
        self.token().map(|token| &token.kind)
    }

    fn source(&self, token: &Lexeme) -> &'a str {
        &self.text[token.start..token.end]
    }

    /// A mistake at a token, or at the end of the text when there is none.
    fn mistake(&self, message: Text, token: Option<&Lexeme>) -> Mistake {
        let (start, end) = token.map_or(self.end, |token| (token.start, token.end));
        Mistake {
            message,
            start,
            end,
            pattern: false,
        }
    }

    /// The same at the next token.
    fn fail<T>(&self, message: Text) -> Parsed<T> {
        self.fail_at(message, self.token())
    }

    fn fail_at<T>(&self, message: Text, token: Option<&Lexeme>) -> Parsed<T> {
        Err(Box::new(self.mistake(message, token)))
    }

    fn take_keyword(&mut self, keyword: Keyword) -> bool {
        let found = matches!(self.kind(), Some(Lexical::Keyword(found)) if *found == keyword);
        self.at += usize::from(found);
        found
    }

    fn take(&mut self, punctuation: char) -> bool {
        let found =
            matches!(self.kind(), Some(Lexical::Punctuation(found)) if *found == punctuation);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, punctuation: char) -> Parsed<()> {
        if self.take(punctuation) {
            Ok(())
        } else {
            self.fail(filters::missing(punctuation))
        }
    }

    /// Goes one level deeper. `token` is what opens the level.
    fn enter(&mut self, token: &Lexeme) -> Parsed<()> {
        if self.depth == CONDITION_MAX_DEPTH {
            return self.fail_at(filters::NESTED_TOO_DEEPLY.clone(), Some(token));
        }
        self.depth += 1;
        Ok(())
    }

    /// The mistake of a complete condition with something behind it.
    fn left_over(&self, tree: &Tree, token: &Lexeme) -> Mistake {
        let source = self.source(token);
        let message = match token.kind {
            Lexical::Punctuation(')') => filters::UNMATCHED_PARENTHESIS.clone(),
            Lexical::Field(_) if ends_in_a_bare_value(tree) => {
                match hint(&source.to_lowercase(), OPERATORS) {
                    Some(meant) => filters::unknown_operator_meant(meant, source),
                    None => filters::unknown_operator(source),
                }
            }
            Lexical::String(_) => filters::expected_and_or_before(source),
            _ => filters::expected_and_or_before_quoted(source),
        };
        self.mistake(message, Some(token))
    }

    /// A whole condition: `or`, `and` and `not` in one function, because every
    /// level of parentheses goes through it.
    fn or(&mut self) -> Parsed<Tree> {
        let mut any = Vec::new();
        let mut all = Vec::new();
        loop {
            let outside = self.depth;
            while let Some(token) = self.token()
                && self.take_keyword(Keyword::Not)
            {
                self.enter(token)?;
            }
            let test = self.test()?;
            let test = (outside..self.depth).fold(test, |test, _| Tree::Not(Box::new(test)));
            self.depth = outside;
            all.push(test);
            if self.take_keyword(Keyword::And) {
                continue;
            }
            any.push(join(std::mem::take(&mut all), Tree::And));
            if !self.take_keyword(Keyword::Or) {
                return Ok(join(any, Tree::Or));
            }
        }
    }

    fn test(&mut self) -> Parsed<Tree> {
        let value = self.operand()?;
        // On its own, so that what it needs is not on the stack while the
        // operand is read, which can be nested deeply.
        self.test_of(value)
    }

    /// What follows the first operand of a test, or the operand alone.
    fn test_of(&mut self, value: Tree) -> Parsed<Tree> {
        let keyword = match self.kind() {
            Some(Lexical::Compare(comparison)) => {
                self.at += 1;
                let right = self.operand()?;
                return Ok(Tree::Compare(*comparison, Box::new(value), Box::new(right)));
            }
            Some(Lexical::Keyword(keyword)) => *keyword,
            _ => return Ok(value),
        };
        let test = match keyword {
            Keyword::Not => {
                let next = self.tokens.get(self.at + 1).map(|token| &token.kind);
                if !matches!(next, Some(Lexical::Keyword(Keyword::In))) {
                    return Ok(value);
                }
                self.at += 2;
                return self.membership(value, true);
            }
            Keyword::In => {
                self.at += 1;
                return self.membership(value, false);
            }
            Keyword::Is => {
                self.at += 1;
                return self.kind_test(value);
            }
            Keyword::Matches => {
                self.at += 1;
                return self.pattern_test(value);
            }
            Keyword::And | Keyword::Or => return Ok(value),
            Keyword::Contains => TextTest::Contains,
            Keyword::Icontains => TextTest::Icontains,
            Keyword::Startswith => TextTest::Startswith,
            Keyword::Endswith => TextTest::Endswith,
        };
        self.at += 1;
        if matches!(self.kind(), Some(Lexical::Regex(_))) {
            let name = format!("{test:?}").to_lowercase();
            return self.fail(filters::needs_text_not_pattern(name));
        }
        let right = self.operand()?;
        Ok(Tree::Text(test, Box::new(value), Box::new(right)))
    }

    fn pattern_test(&mut self, value: Tree) -> Parsed<Tree> {
        let token = self.token();
        if let Some(Lexical::Regex(pattern)) = self.kind() {
            self.at += 1;
            return Ok(Tree::Matches(Box::new(value), Box::new(pattern.clone())));
        }
        self.operand()?;
        self.fail_at(filters::MATCHES_NEEDS_PATTERN.clone(), token)
    }

    fn kind_test(&mut self, value: Tree) -> Parsed<Tree> {
        let negated = self.take_keyword(Keyword::Not);
        let Some(Lexical::Kind(name)) = self.kind() else {
            // not a text: the syntax of a filter
            let after = if negated { "is not" } else { "is" };
            return self.fail(filters::expected_kind_after(after));
        };
        let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.name() == name) else {
            return self.fail(match hint(name, Kind::ALL.map(Kind::name)) {
                Some(meant) => filters::unknown_type_meant(meant, name),
                None => filters::unknown_type(name),
            });
        };
        self.at += 1;
        Ok(Tree::Is {
            value: Box::new(value),
            negated,
            kind,
        })
    }

    fn membership(&mut self, value: Tree, negated: bool) -> Parsed<Tree> {
        if !self.take('[') {
            return self.fail(filters::EXPECTED_LIST.clone());
        }
        let mut list = Vec::new();
        if !self.take(']') {
            loop {
                match self.literal()? {
                    Some(literal) => list.push(literal),
                    None => return self.fail(filters::EXPECTED_VALUE_IN_LIST.clone()),
                }
                if !self.take(',') {
                    break;
                }
            }
            self.expect(']')?;
        }
        Ok(Tree::In {
            value: Box::new(value),
            negated,
            list,
        })
    }

    /// A literal, or `-` and a number. `None` when something else stands here.
    fn literal(&mut self) -> Parsed<Option<Literal>> {
        if let Some((number, _)) = self.negative_number() {
            return Ok(Some(Literal::Number(number)));
        }
        let Some(token) = self.token() else {
            return Ok(None);
        };
        let literal = match &token.kind {
            Lexical::String(value) => Literal::String(value.clone()),
            Lexical::Number(value) => Literal::Number(*value),
            Lexical::Boolean(value) => Literal::Boolean(*value),
            Lexical::Null => Literal::Null,
            Lexical::Date => {
                let source = self.source(token);
                match moment(source, self.day_exists) {
                    Some(moment) => Literal::Moment(moment),
                    None => return self.fail(filters::not_a_real_date(source)),
                }
            }
            _ => return Ok(None),
        };
        self.at += 1;
        Ok(Some(literal))
    }

    /// Takes `-` and a number behind it. The sign is there before the type of
    /// the number is chosen, so the smallest 64-bit integer stays exact. Gives
    /// the number token too.
    fn negative_number(&mut self) -> Option<(Number, &'a Lexeme)> {
        let minus = matches!(self.kind(), Some(Lexical::Calculate(Arithmetic::Subtract)));
        let number = self.tokens.get(self.at + 1).filter(|_| minus)?;
        if !matches!(number.kind, Lexical::Number(_)) {
            return None;
        }
        self.at += 2;
        let value = Number::written(&format!("-{}", self.source(number)));
        Some((value, number))
    }

    /// A calculation: sums, products and the unary minus in one function,
    /// because every level of parentheses goes through it.
    fn operand(&mut self) -> Parsed<Tree> {
        let mut sum = Chain::default();
        let mut product = Chain::default();
        loop {
            let outside = self.depth;
            let mut part = None;
            while let Some(token) = self.token()
                && matches!(token.kind, Lexical::Calculate(Arithmetic::Subtract))
            {
                self.enter(token)?;
                part = self.negative_number();
                if part.is_some() {
                    break;
                }
                self.at += 1;
            }
            // The sign of a number literal is a part of it already.
            let signs = self.depth - outside - usize::from(part.is_some());
            let part = match part {
                Some((number, _)) => Tree::Literal(Literal::Number(number)),
                None => self.primary()?,
            };
            self.depth = outside;
            product.push((0..signs).fold(part, |part, _| Tree::Negative(Box::new(part))));

            let Some(Lexical::Calculate(operator)) = self.kind() else {
                sum.push(product.finish());
                return Ok(sum.finish());
            };
            self.at += 1;
            if matches!(operator, Arithmetic::Add | Arithmetic::Subtract) {
                sum.push(std::mem::take(&mut product).finish());
                sum.operators.push(*operator);
            } else {
                product.operators.push(*operator);
            }
        }
    }

    fn primary(&mut self) -> Parsed<Tree> {
        let Some(token) = self.token() else {
            return self.no_operand();
        };
        match &token.kind {
            Lexical::Function(name) => self.call(token, name),
            Lexical::Punctuation('(') => {
                self.at += 1;
                self.enter(token)?;
                let inner = Box::new(self.or()?);
                self.depth -= 1;
                self.expect(')')?;
                Ok(Tree::Group(inner))
            }
            _ => self.simple(token),
        }
    }

    /// An operand that holds no other.
    fn simple(&mut self, token: &Lexeme) -> Parsed<Tree> {
        if let Some(literal) = self.literal()? {
            return Ok(Tree::Literal(literal));
        }
        match &token.kind {
            Lexical::Regex(pattern) => {
                self.at += 1;
                Ok(Tree::Regex(Box::new(pattern.clone())))
            }
            Lexical::Meta(name) => self.dollar_name(token, name),
            Lexical::Field(_) | Lexical::Dot => self.path(token),
            _ => self.no_operand(),
        }
    }

    fn dollar_name(&mut self, token: &Lexeme, name: &str) -> Parsed<Tree> {
        if name == RECORD {
            self.at += 1;
            let steps = self.steps(Vec::new(), token.end)?;
            // Where `.` is the record, both are the same path.
            let is_far = self.inside > 0 || self.around.has_value;
            let origin = if is_far { Origin::Record } else { Origin::Item };
            return Ok(Tree::Path(origin, steps));
        }
        let mut meta = MetaField::ALL.into_iter();
        if let Some(field) = meta.find(|field| field.name() == name) {
            self.at += 1;
            return Ok(Tree::Meta(field));
        }
        let mut item = ItemField::ALL.into_iter();
        if let Some(field) = item.find(|field| field.name() == name) {
            if self.inside == 0 && !self.around.is_item {
                let over_items = Function::ALL.into_iter();
                let over_items = over_items.filter(|function| function.goes_over_items());
                let mut functions: Vec<_> = over_items.map(Function::name).collect();
                let last = functions.pop().unwrap_or_default();
                let functions = functions.join(", ");
                return self.fail(filters::only_in_items(functions, last, field.name()));
            }
            self.at += 1;
            return Ok(Tree::Item(field));
        }
        let known: Vec<_> = dollar_names().collect();
        self.fail(filters::unknown_field(known.join(", "), self.source(token)))
    }

    fn no_operand(&self) -> Parsed<Tree> {
        match self.at.checked_sub(1) {
            Some(before) => {
                let before = self.source(&self.tokens[before]);
                self.fail(filters::expected_value_after(before))
            }
            None => self.fail(filters::EXPECTED_FIELD_OR_VALUE.clone()),
        }
    }

    fn call(&mut self, token: &Lexeme, name: &str) -> Parsed<Tree> {
        let function = self.function(token, name)?;
        self.at += 1;
        self.expect('(')?;
        self.enter(token)?;
        let mut arguments = Vec::new();
        if !matches!(self.kind(), Some(Lexical::Punctuation(')'))) {
            loop {
                let is_inside = function.goes_over_items() && !arguments.is_empty();
                self.inside += usize::from(is_inside);
                arguments.push(self.or()?);
                self.inside -= usize::from(is_inside);
                if !self.take(',') {
                    break;
                }
            }
        }
        self.depth -= 1;
        self.expect(')')?;
        self.check(function, &arguments, token)?;
        let call = Tree::Call(function, arguments);
        if function != Function::Json {
            return Ok(call);
        }
        let steps = self.steps(Vec::new(), self.tokens[self.at - 1].end)?;
        Ok(if steps.is_empty() {
            call
        } else {
            Tree::Path(Origin::Json(Box::new(call)), steps)
        })
    }

    fn function(&self, token: &Lexeme, name: &str) -> Parsed<Function> {
        let known = Function::ALL.into_iter();
        let function = known.clone().find(|known| known.name() == name);
        function.map_or_else(
            || {
                let source = self.source(token);
                self.fail(match hint(name, known.map(Function::name)) {
                    Some(meant) => filters::unknown_function_meant(meant, source),
                    None => filters::unknown_function(source),
                })
            },
            Ok,
        )
    }

    fn check(&self, function: Function, arguments: &[Tree], token: &Lexeme) -> Parsed<()> {
        let name = function.name();
        let fault = if arguments.len() != function.arguments().len() {
            filters::function_signature(name, function.signature())
        } else if function.needs_path() && !arguments[0].is_path() {
            filters::needs_field_name(name)
        } else {
            return Ok(());
        };
        self.fail_at(fault, Some(token))
    }

    /// A path that begins with a name or with a `.`.
    fn path(&mut self, first: &Lexeme) -> Parsed<Tree> {
        let mut origin = Origin::Item;
        let steps = if let Lexical::Field(name) = &first.kind {
            self.at += 1;
            let mut names = self.around.names.iter();
            let steps = match names.position(|other| other == name) {
                Some(place) => {
                    origin = Origin::Name(place);
                    Vec::new()
                }
                None => vec![FieldStep::Key(name.clone())],
            };
            self.steps(steps, first.end)?
        } else if self.name_after_dot().is_some() {
            self.steps(Vec::new(), first.start)?
        } else {
            // `.` alone: the record or the item itself. Of steps only `[` can follow it.
            self.at += 1;
            match self.kind() {
                Some(Lexical::Punctuation('[')) => self.steps(Vec::new(), first.end)?,
                _ => Vec::new(),
            }
        };
        Ok(Tree::Path(origin, steps))
    }

    /// More steps of a path that has come up to the place `end`. Its parts must touch.
    fn steps(&mut self, mut steps: Vec<FieldStep>, mut end: usize) -> Parsed<Vec<FieldStep>> {
        while let Some(token) = self.token().filter(|token| token.start == end) {
            match token.kind {
                Lexical::Dot => {
                    let Some((name, after)) = self.name_after_dot() else {
                        return self.fail(filters::EXPECTED_FIELD_NAME.clone());
                    };
                    steps.push(FieldStep::Key(name.to_owned()));
                    end = after;
                    self.at += 2;
                }
                Lexical::Punctuation('[') => {
                    self.at += 1;
                    steps.push(self.position()?);
                    end = self.tokens[self.at - 1].end;
                }
                _ => break,
            }
        }
        Ok(steps)
    }

    /// The name that touches the `.` at the current place, and where it ends.
    fn name_after_dot(&self) -> Option<(&'a str, usize)> {
        let dot = self.token()?;
        let name = self.tokens.get(self.at + 1)?;
        match &name.kind {
            Lexical::Field(value) | Lexical::String(value) if name.start == dot.end => {
                Some((value, name.end))
            }
            _ => None,
        }
    }

    /// What stands in the brackets of a path, and the bracket that closes them.
    fn position(&mut self) -> Parsed<FieldStep> {
        if self.take(']') {
            return Ok(FieldStep::Each);
        }
        let first = self.token();
        let step = if self.take('*') {
            Some(FieldStep::Each)
        } else if let Some((number, last)) = self.negative_number() {
            let step = number.position().map(FieldStep::Position);
            if step.is_none() {
                let mut mistake = self.mistake(filters::EXPECTED_POSITION.clone(), first);
                mistake.end = last.end;
                return Err(Box::new(mistake));
            }
            step
        } else if let Some(Lexical::Number(number)) = self.kind() {
            self.at += 1;
            number.position().map(FieldStep::Position)
        } else {
            None
        };
        let Some(step) = step else {
            return self.fail_at(filters::EXPECTED_POSITION.clone(), first);
        };
        self.expect(']')?;
        Ok(step)
    }
}

/// The parts of a sum or a product, and the operators between them.
#[derive(Default)]
struct Chain {
    parts: Vec<Tree>,
    operators: Vec<Arithmetic>,
}

impl Chain {
    fn push(&mut self, part: Tree) {
        self.parts.push(part);
    }

    fn finish(self) -> Tree {
        let mut parts = self.parts.into_iter();
        let first = parts.next().expect("a chain has a part");
        if self.operators.is_empty() {
            first
        } else {
            let others = self.operators.into_iter().zip(parts).collect();
            Tree::Calculation(Box::new(first), others)
        }
    }
}

/// One part stays as it is; several are joined.
fn join(mut parts: Vec<Tree>, join: fn(Vec<Tree>) -> Tree) -> Tree {
    match parts.pop() {
        Some(only) if parts.is_empty() => only,
        Some(last) => {
            parts.push(last);
            join(parts)
        }
        None => join(parts),
    }
}

/// Whether the last part of a condition is a value alone, so that a word behind
/// it must be meant as an operator.
fn ends_in_a_bare_value(tree: &Tree) -> bool {
    match tree {
        Tree::Or(parts) | Tree::And(parts) => parts.last().is_some_and(ends_in_a_bare_value),
        Tree::Not(inner) => ends_in_a_bare_value(inner),
        Tree::Literal(Literal::String(_)) | Tree::Regex(_) | Tree::Group(_) => false,
        other => other.is_value(),
    }
}

/// Words that a wrong operator is compared with.
const OPERATORS: [&str; 9] = [
    "in",
    "is",
    "and",
    "or",
    "contains",
    "icontains",
    "startswith",
    "endswith",
    "matches",
];

/// The word of ` Did you mean "len"?` when a known one is close, otherwise `None`
/// (Conditions reference, section 12.3). `word` is in lower case.
fn hint(word: &str, known: impl IntoIterator<Item = &'static str> + Clone) -> Option<&'static str> {
    let distances = known
        .clone()
        .into_iter()
        .map(|name| (distance(word, name), name));
    // The first of several with the same distance.
    let nearest = distances.min_by_key(|(distance, _)| *distance);
    let close = nearest
        .filter(|(distance, name)| *distance <= HINT_MAX_DISTANCE && *distance < name.len())
        .map(|(_, name)| name);
    let start = || {
        known
            .into_iter()
            .find(|name| name.len() > 2 && word.starts_with(name))
    };
    close.or_else(start)
}

/// How many characters must be put in, taken out or replaced to turn one word
/// into the other.
fn distance(from: &str, to: &str) -> usize {
    let mut row: Vec<usize> = (0..=to.chars().count()).collect();
    for (line, a) in from.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = line + 1;
        for (at, b) in to.chars().enumerate() {
            let replaced = diagonal + usize::from(a != b);
            diagonal = row[at + 1];
            row[at + 1] = min(replaced, min(row[at], row[at + 1]) + 1);
        }
    }
    row.last().copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cond::lexer::tokens;
    use crate::cond::stand_in::day_exists;

    fn tree(text: &str) -> Tree {
        parse(text, &tokens(text), day_exists)
            .unwrap_or_else(|mistake| panic!("{text}: {}", mistake.message))
    }

    /// Message and span of the first mistake.
    fn mistake(text: &str) -> (String, usize, usize) {
        let mistake = parse(text, &tokens(text), day_exists)
            .err()
            .unwrap_or_else(|| panic!("{text} must not compile"));
        let error = mistake.into_error(text);
        (error.to_string(), error.span().start, error.span().end)
    }

    /// The tree with a pair of parentheses around every node that has parts.
    fn shown(tree: &Tree) -> String {
        let all = |parts: &[Tree], between: &str| {
            let parts: Vec<_> = parts.iter().map(shown).collect();
            format!("({})", parts.join(between))
        };
        match tree {
            Tree::Or(parts) => all(parts, " or "),
            Tree::And(parts) => all(parts, " and "),
            Tree::Not(inner) => format!("(not {})", shown(inner)),
            Tree::Compare(comparison, left, right) => {
                format!("({} {comparison:?} {})", shown(left), shown(right))
            }
            Tree::Literal(Literal::Number(number)) => number.as_double().to_string(),
            Tree::Path(origin, steps) => {
                let path = crate::path::FieldPath(steps.clone());
                match origin {
                    Origin::Item => path.to_string(),
                    Origin::Record => format!("$record {path}"),
                    Origin::Name(place) => format!("name {place} {path}"),
                    Origin::Json(call) => format!("{} {path}", shown(call)),
                }
            }
            Tree::Call(function, arguments) => {
                format!("{}{}", function.name(), all(arguments, ", "))
            }
            Tree::Calculation(first, others) => {
                others.iter().fold(shown(first), |left, (operator, right)| {
                    format!("({left} {operator:?} {})", shown(right))
                })
            }
            Tree::Negative(inner) => format!("(- {})", shown(inner)),
            Tree::Group(inner) => format!("[{}]", shown(inner)),
            other => format!("{other:?}"),
        }
    }

    const DOLLAR_NAMES: &str = "$line, $bytes, $valid, $raw, $key, $record, $index, $name";

    /// Where a path begins, and what stands where nothing is known.
    #[test]
    fn the_beginning_of_a_path() {
        for (text, expected) in [
            // Outside of the calls `$record` is the same as `.`.
            ("$record.a", "a"),
            ("$record", "."),
            ("$RECORD[0]", ".[0]"),
            ("any($record.a, .b)", "any(a, b)"),
            ("any(a, $record.b)", "any(a, $record b)"),
            ("any(a, any($record.b, c))", "any(a, any($record b, c))"),
            ("any(a, any(b, c)) or $record.d", "(any(a, any(b, c)) or d)"),
            ("sum(a, $record.b)", "sum(a, $record b)"),
            ("any(a, len($record))", "any(a, len($record .))"),
            ("json(a).b[0]", "json(a) b[0]"),
            ("json(a)[*]", "json(a) .[]"),
            ("json(json(a).b).c", "json(json(a) b) c"),
            ("json(a)", "json(a)"),
            (".[0].a", ".[0].a"),
            (".[ -1 ]", ".[-1]"),
            (".[]", ".[]"),
        ] {
            assert_eq!(shown(&tree(text)), expected, "{text}");
        }
    }

    #[test]
    fn names_around_a_condition() {
        let inside = |text: &str, names: &[&str], has_value: bool, is_item: bool| {
            let around = Around {
                names,
                has_value,
                is_item,
            };
            let end = (text.len(), text.len());
            parse_within(text, &tokens(text), end, around, day_exists)
        };
        let names = ["x", "r", "x", "in", "len"];
        for (text, expected) in [
            // The inner one of two.
            ("x.a", "name 0 a"),
            ("r", "name 1 ."),
            ("r[*].a", "name 1 .[].a"),
            (".r", "r"),
            (".\"r\"", "r"),
            ("a.r", "a.r"),
            ("any(r.a, r.b)", "any(name 1 a, name 1 b)"),
            ("len(len)", "len(name 4 .)"),
            ("$record.r", "$record r"),
            ("$index", "Item(Index)"),
            ("$name", "Item(Name)"),
        ] {
            let tree = inside(text, &names, true, true);
            let tree = tree.unwrap_or_else(|mistake| panic!("{text}: {}", mistake.message));
            assert_eq!(shown(&tree), expected, "{text}");
        }
        assert!(inside("in == 1", &names, true, true).is_err());
        for text in ["$index == 0", "$name == 0"] {
            let mistake = inside(text, &names, true, false).expect_err(text);
            assert_eq!((mistake.start, mistake.end), (0, text.len() - 5), "{text}");
        }
    }

    /// The whole sentences, because a value can stand at another place than it should.
    #[test]
    fn the_sentences_of_the_new_forms() {
        for (text, message, start, end) in [
            (
                "$INDEX == 0",
                "\"$index\" stands only inside any, all, count and sum",
                0,
                6,
            ),
            (
                "any($name, true)",
                "\"$name\" stands only inside any, all, count and sum",
                4,
                9,
            ),
            (
                "any(a, any(b, $index)) and $index",
                "\"$index\" stands only inside any, all, count and sum",
                27,
                33,
            ),
            (
                "$recor.a",
                "Unknown field \"$recor\". Use $line, $bytes, $valid, $raw, $key, $record, $index, $name.",
                0,
                6,
            ),
            ("sum(a)", "\"sum\" is written sum(array, value)", 0, 3),
            (
                "jsn(a)",
                "Unknown function \"jsn\". Did you mean \"json\"?",
                0,
                3,
            ),
        ] {
            assert_eq!(mistake(text), (message.to_owned(), start, end), "{text}");
        }
        for text in [
            "$record .a",
            "$record.",
            "json(a) .b",
            "json(a).",
            "len(a).b",
            "text(a)[0]",
            "(json(a)).b",
            "$index[0]",
            "any(a, $index.b)",
            "any(a, exists($index))",
            "exists(text(a))",
            "exists((json(a)))",
            ".[a]",
            "..[0]",
        ] {
            mistake(text);
        }
    }

    #[test]
    fn precedence() {
        for (text, expected) in [
            ("not a == 1 and b or c", "(((not (a Equal 1)) and b) or c)"),
            ("-2 * 3 + 4 == -2", "(((-2 Multiply 3) Add 4) Equal -2)"),
            ("10 - 1 - 3 == 6", "(((10 Subtract 1) Subtract 3) Equal 6)"),
            ("a or b and not c or d", "(a or (b and (not c)) or d)"),
            ("a + b * 2", "(a Add (b Multiply 2))"),
            ("- a * - - 5", "((- a) Multiply (- -5))"),
            ("(a + b) / 2 % 3", "(([(a Add b)] Divide 2) Remainder 3)"),
            ("a > b + 1", "(a Greater (b Add 1))"),
        ] {
            assert_eq!(shown(&tree(text)), expected, "{text}");
        }
    }

    #[test]
    fn paths_have_these_forms() {
        for (text, path) in [
            ("level", "level"),
            (".level", "level"),
            ("user.email", "user.email"),
            ("headers.\"user-agent\"", "headers.\"user-agent\""),
            (".'user-agent'", ".\"user-agent\""),
            (".\"a b\".c", ".\"a b\".c"),
            ("items[0]", "items[0]"),
            ("items[ - 1 ].x", "items[-1].x"),
            ("items[*].a[]", "items[].a[]"),
            ("a[1.0]", "a[1]"),
            (".", "."),
            (".true", ".true"),
            ("date-time", ".\"date-time\""),
        ] {
            assert_eq!(shown(&tree(text)), path, "{text}");
        }
    }

    #[test]
    fn every_message_of_section_12() {
        let cases = [
            // 12.1, from the lexer.
            ("level == \"error", filters::MISSING_QUOTE.clone(), 9, 15),
            ("\"a\\qb\"", filters::BAD_ESCAPE.clone(), 0, 6),
            ("a matches /x", filters::MISSING_SLASH.clone(), 10, 12),
            ("a matches /(/", filters::PATTERN_NOT_VALID.clone(), 10, 13),
            ("a # 1", filters::unexpected("#"), 2, 3),
            ("a & b", filters::unexpected("&"), 2, 3),
            (
                "user-agent == \"curl\"",
                filters::hyphen_in_name("user-agent"),
                0,
                10,
            ),
            (
                "ts > 2026-12-1",
                filters::not_a_date_or_number("2026-12-1"),
                5,
                14,
            ),
            // 12.2, from the parser.
            ("", filters::EXPECTED_FIELD_OR_VALUE.clone(), 0, 0),
            (") a", filters::EXPECTED_FIELD_OR_VALUE.clone(), 0, 1),
            ("and", filters::EXPECTED_FIELD_OR_VALUE.clone(), 0, 3),
            ("[0]", filters::EXPECTED_FIELD_OR_VALUE.clone(), 0, 1),
            (". [0]", filters::expected_and_or_before_quoted("["), 2, 3),
            ("..a", filters::expected_and_or_before_quoted("."), 1, 2),
            ("+5", filters::EXPECTED_FIELD_OR_VALUE.clone(), 0, 1),
            ("a >  ", filters::expected_value_after(">"), 3, 3),
            ("a and", filters::expected_value_after("and"), 5, 5),
            ("a && or", filters::expected_value_after("&&"), 5, 7),
            ("len(", filters::expected_value_after("("), 4, 4),
            ("()", filters::expected_value_after("("), 1, 2),
            ("a == not b", filters::expected_value_after("=="), 5, 8),
            ("a + ", filters::expected_value_after("+"), 3, 3),
            ("(a == 1", filters::missing(")"), 7, 7),
            ("a in [1 2]", filters::missing("]"), 8, 9),
            ("len(a", filters::missing(")"), 5, 5),
            ("a[1", filters::missing("]"), 3, 3),
            ("a == 1)", filters::UNMATCHED_PARENTHESIS.clone(), 6, 7),
            (
                "msg contain \"x\"",
                filters::unknown_operator_meant("contains", "contain"),
                4,
                11,
            ),
            ("a foo.bar", filters::unknown_operator("foo"), 2, 5),
            (
                "a + 1 zzzzzzzz",
                filters::unknown_operator("zzzzzzzz"),
                6,
                14,
            ),
            (
                "\"a\" foo",
                filters::expected_and_or_before_quoted("foo"),
                4,
                7,
            ),
            (
                "(a) foo",
                filters::expected_and_or_before_quoted("foo"),
                4,
                7,
            ),
            (
                "/a/ foo",
                filters::expected_and_or_before_quoted("foo"),
                4,
                7,
            ),
            (
                "a == 1 b == 2",
                filters::expected_and_or_before_quoted("b"),
                7,
                8,
            ),
            (
                "a < b < c",
                filters::expected_and_or_before_quoted("<"),
                6,
                7,
            ),
            (
                "a not contains \"x\"",
                filters::expected_and_or_before_quoted("not"),
                2,
                5,
            ),
            ("a 'x'", filters::expected_and_or_before("'x'"), 2, 5),
            ("a .b", filters::expected_and_or_before_quoted("."), 2, 3),
            ("a [0]", filters::expected_and_or_before_quoted("["), 2, 3),
            ("$raw[0]", filters::expected_and_or_before_quoted("["), 4, 5),
            (
                "a matches \"x\" + 1",
                filters::MATCHES_NEEDS_PATTERN.clone(),
                10,
                13,
            ),
            (
                "a matches (/x/)",
                filters::MATCHES_NEEDS_PATTERN.clone(),
                10,
                11,
            ),
            (
                "a contains /x/",
                filters::needs_text_not_pattern("contains"),
                11,
                14,
            ),
            (
                "a ENDSWITH /x/",
                filters::needs_text_not_pattern("endswith"),
                11,
                14,
            ),
            ("a is", filters::expected_kind_after("is"), 4, 4),
            ("a is 5", filters::expected_kind_after("is"), 5, 6),
            (
                "a is not \"x\"",
                filters::expected_kind_after("is not"),
                9,
                12,
            ),
            (
                "a is STRNG",
                filters::unknown_type_meant("string", "strng"),
                5,
                10,
            ),
            ("a in 5", filters::EXPECTED_LIST.clone(), 5, 6),
            ("a not in", filters::EXPECTED_LIST.clone(), 8, 8),
            ("a in [1, ]", filters::EXPECTED_VALUE_IN_LIST.clone(), 9, 10),
            ("a in [b]", filters::EXPECTED_VALUE_IN_LIST.clone(), 6, 7),
            ("a in [/x/]", filters::EXPECTED_VALUE_IN_LIST.clone(), 6, 9),
            ("a in [", filters::EXPECTED_VALUE_IN_LIST.clone(), 6, 6),
            ("a in [-b]", filters::EXPECTED_VALUE_IN_LIST.clone(), 6, 7),
            (
                "ts > 2026-13-40",
                filters::not_a_real_date("2026-13-40"),
                5,
                15,
            ),
            (
                "a in [2026-02-30]",
                filters::not_a_real_date("2026-02-30"),
                6,
                16,
            ),
            (
                "$Size > 1",
                filters::unknown_field(DOLLAR_NAMES, "$Size"),
                0,
                5,
            ),
            ("$", filters::unknown_field(DOLLAR_NAMES, "$"), 0, 1),
            ("Lenght(#", filters::unexpected("#"), 7, 8),
            (
                "Lenght([) > 1",
                filters::unknown_function_meant("len", "Lenght"),
                0,
                6,
            ),
            (
                "len(a, b)",
                filters::function_signature("len", "len(value)"),
                0,
                3,
            ),
            (
                "Any()",
                filters::function_signature("any", "any(array, condition)"),
                0,
                3,
            ),
            ("len(a, b c)", filters::missing(")"), 9, 10),
            ("exists(\"a\")", filters::needs_field_name("exists"), 0, 6),
            ("exists((a))", filters::needs_field_name("exists"), 0, 6),
            ("missing($line)", filters::needs_field_name("missing"), 0, 7),
            ("a.", filters::EXPECTED_FIELD_NAME.clone(), 1, 2),
            ("a. b", filters::EXPECTED_FIELD_NAME.clone(), 1, 2),
            ("a.0", filters::EXPECTED_FIELD_NAME.clone(), 1, 2),
            ("a[x]", filters::EXPECTED_POSITION.clone(), 2, 3),
            ("a[\"b\"]", filters::EXPECTED_POSITION.clone(), 2, 5),
            ("a[1.5]", filters::EXPECTED_POSITION.clone(), 2, 5),
            ("a[-1.5]", filters::EXPECTED_POSITION.clone(), 2, 6),
            ("a[", filters::EXPECTED_POSITION.clone(), 2, 2),
        ];
        for (text, message, start, end) in cases {
            assert_eq!(mistake(text), (message.to_string(), start, end), "{text}");
        }
    }

    #[test]
    fn the_hints() {
        let is_told = |text: &str, message: Text| {
            assert_eq!(mistake(text).0, message.to_string(), "{text}");
        };
        is_told("a is and", filters::unknown_type_meant("int", "and"));
        is_told(
            "lenght(a)",
            filters::unknown_function_meant("len", "lenght"),
        );
        is_told(
            "msg contain \"x\"",
            filters::unknown_operator_meant("contains", "contain"),
        );
        is_told(
            "msg CONTAINED \"x\"",
            filters::unknown_operator_meant("contains", "CONTAINED"),
        );
        is_told("a is something", filters::unknown_type("something"));
        // As far from `in` as it is long, and the first word that is nearest.
        is_told("a zz", filters::unknown_operator("zz"));
        is_told("a ip", filters::unknown_operator_meant("in", "ip"));
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("", "abc"), 3);
    }

    #[test]
    fn two_hundred_levels() {
        let deep = filters::NESTED_TOO_DEEPLY.to_string();
        for (open, inner, close) in [
            ("(", "a", ")"),
            ("len(", "a", ")"),
            ("not ", "a", ""),
            ("- ", "a", ""),
        ] {
            let nested = |levels| format!("{}{inner}{}", open.repeat(levels), close.repeat(levels));
            tree(&nested(200));
            let start = 200 * open.len();
            let end = start + open.trim_end_matches([' ', '(']).len().max(1);
            assert_eq!(mistake(&nested(201)), (deep.clone(), start, end), "{open}");
            assert_eq!(mistake(&nested(20_000)).0, deep, "{open}");
        }
    }

    #[test]
    fn a_long_chain_is_not_nested() {
        for between in [" + ", " * ", " and ", " or "] {
            tree(&["a"; 100_000].join(between));
        }
        tree(&format!("a{}", "[*]".repeat(100_000)));
    }

    #[test]
    fn the_smallest_integer_is_exact() {
        for text in ["-9223372036854775808", "- 9223372036854775808"] {
            let Tree::Literal(Literal::Number(number)) = tree(text) else {
                panic!("{text} is a number");
            };
            assert_eq!(number.position(), Some(i64::MIN), "{text}");
            assert!(!number.equals(Number::written("-9223372036854775807")));
        }
    }

    #[test]
    fn tests_that_the_preview_accepts_too() {
        for text in [
            "a !in [1]",
            "a is !string",
            "a in []",
            "x in [-5, 'a', true, null, 2026-12-15]",
            "a == (not b)",
            "type(a > 1) == \"boolean\"",
            "\"a\" == level",
            "/x/ and b",
            "(a > 1) == true",
            "a matches // or b",
            "exists(.)",
        ] {
            tree(text);
        }
    }
}
