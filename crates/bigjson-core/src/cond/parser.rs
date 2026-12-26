//! Tokens to the syntax tree (Conditions reference, sections 3, 12.2 and 12.3).

use std::cmp::min;

use bigjson_text::Text;

use super::MetaField;
use super::lexer::{Arithmetic, Keyword, Lexeme, Lexical, Mistake, is_space};
use super::moment::{DayExists, moment};
use super::number::Number;
use super::tree::{Function, Kind, Literal, TextTest, Tree};
use crate::limits::{CONDITION_MAX_DEPTH, HINT_MAX_DISTANCE};
use crate::path::FieldStep;

/// Parses the tokens of `text`. The first mistake ends it.
pub(super) fn parse(text: &str, tokens: &[Lexeme], day_exists: DayExists) -> Result<Tree, Mistake> {
    if let Some(mistake) = Mistake::first(tokens) {
        return Err(mistake);
    }
    let mut parser = Parser {
        text,
        tokens,
        at: 0,
        depth: 0,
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
    fn mistake(&self, message: impl Into<String>, token: Option<&Lexeme>) -> Mistake {
        let end = self.text.trim_end_matches(is_space).len();
        Mistake {
            message: Text::data(message.into()),
            start: token.map_or(end, |token| token.start),
            end: token.map_or(end, |token| token.end),
            pattern: false,
        }
    }

    /// The same at the next token.
    fn fail<T>(&self, message: impl Into<String>) -> Parsed<T> {
        self.fail_at(message, self.token())
    }

    fn fail_at<T>(&self, message: impl Into<String>, token: Option<&Lexeme>) -> Parsed<T> {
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
            self.fail(format!("Missing \"{punctuation}\""))
        }
    }

    /// Goes one level deeper. `token` is what opens the level.
    fn enter(&mut self, token: &Lexeme) -> Parsed<()> {
        if self.depth == CONDITION_MAX_DEPTH {
            return self.fail_at("This condition is nested too deeply", Some(token));
        }
        self.depth += 1;
        Ok(())
    }

    /// The mistake of a complete condition with something behind it.
    fn left_over(&self, tree: &Tree, token: &Lexeme) -> Mistake {
        let source = self.source(token);
        let message = match token.kind {
            Lexical::Punctuation(')') => "This \")\" has no matching \"(\"".to_owned(),
            Lexical::Field(_) if ends_in_a_bare_value(tree) => {
                let hint = hint(&source.to_lowercase(), OPERATORS);
                format!("Unknown operator \"{source}\".{hint}")
            }
            Lexical::String(_) => format!("Expected \"and\" or \"or\" before {source}"),
            _ => format!("Expected \"and\" or \"or\" before \"{source}\""),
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
            return self.fail(format!(
                "\"{name}\" needs text, use \"matches\" for a pattern"
            ));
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
        self.fail_at("\"matches\" needs a pattern such as /time ?out/i", token)
    }

    fn kind_test(&mut self, value: Tree) -> Parsed<Tree> {
        let negated = self.take_keyword(Keyword::Not);
        let Some(Lexical::Kind(name)) = self.kind() else {
            let after = if negated { "is not" } else { "is" };
            return self.fail(format!("Expected a type or format after \"{after}\""));
        };
        let Some(kind) = Kind::ALL.into_iter().find(|kind| kind.name() == name) else {
            let hint = hint(name, Kind::ALL.map(Kind::name));
            return self.fail(format!("Unknown type \"{name}\".{hint}"));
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
            return self.fail("Expected a list such as [\"a\", \"b\"] after \"in\"");
        }
        let mut list = Vec::new();
        if !self.take(']') {
            loop {
                match self.literal()? {
                    Some(literal) => list.push(literal),
                    None => return self.fail("Expected a value in the list"),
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
                    None => return self.fail(format!("\"{source}\" is not a real date")),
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
            Lexical::Meta(name) => {
                let known = MetaField::ALL.into_iter();
                let Some(field) = known.clone().find(|field| field.name() == name) else {
                    let known: Vec<_> = known.map(MetaField::name).collect();
                    let source = self.source(token);
                    return self.fail(format!(
                        "Unknown field \"{source}\". Use {}",
                        known.join(", ")
                    ));
                };
                self.at += 1;
                Ok(Tree::Meta(field))
            }
            Lexical::Field(_) | Lexical::Dot => self.path().map(Tree::Path),
            _ => self.no_operand(),
        }
    }

    fn no_operand(&self) -> Parsed<Tree> {
        match self.at.checked_sub(1) {
            Some(before) => {
                let before = self.source(&self.tokens[before]);
                self.fail(format!("Expected a value after \"{before}\""))
            }
            None => self.fail("Expected a field or a value"),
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
                arguments.push(self.or()?);
                if !self.take(',') {
                    break;
                }
            }
        }
        self.depth -= 1;
        self.expect(')')?;
        self.check(function, &arguments, token)?;
        Ok(Tree::Call(function, arguments))
    }

    fn function(&self, token: &Lexeme, name: &str) -> Parsed<Function> {
        let known = Function::ALL.into_iter();
        let function = known.clone().find(|known| known.name() == name);
        function.map_or_else(
            || {
                let hint = hint(name, known.map(Function::name));
                let source = self.source(token);
                self.fail(format!("Unknown function \"{source}\".{hint}"))
            },
            Ok,
        )
    }

    fn check(&self, function: Function, arguments: &[Tree], token: &Lexeme) -> Parsed<()> {
        let name = function.name();
        let fault = if arguments.len() != function.arguments().len() {
            format!("\"{name}\" is written {}", function.signature())
        } else if function.needs_path() && !matches!(arguments[0], Tree::Path(_)) {
            format!("\"{name}\" needs a field name")
        } else {
            return Ok(());
        };
        self.fail_at(fault, Some(token))
    }

    /// The steps of a path. Its parts must touch.
    fn path(&mut self) -> Parsed<Vec<FieldStep>> {
        let mut steps = Vec::new();
        let mut end = match self.token() {
            Some(Lexeme {
                kind: Lexical::Field(name),
                end,
                ..
            }) => {
                self.at += 1;
                steps.push(FieldStep::Key(name.clone()));
                *end
            }
            Some(_) if self.name_after_dot().is_none() => {
                // `.` alone: the record or the item itself.
                self.at += 1;
                return Ok(steps);
            }
            Some(token) => token.start,
            None => return Ok(steps),
        };
        while let Some(token) = self.token().filter(|token| token.start == end) {
            match token.kind {
                Lexical::Dot => {
                    let Some((name, after)) = self.name_after_dot() else {
                        return self.fail("Expected a field name after \".\"");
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
                let mut mistake = self.mistake(NO_POSITION, first);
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
            return self.fail_at(NO_POSITION, first);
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

const NO_POSITION: &str = "Expected a position such as [0], or [*]";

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

/// ` Did you mean "len"?` when a known word is close, otherwise nothing
/// (Conditions reference, section 12.3). `word` is in lower case.
fn hint(word: &str, known: impl IntoIterator<Item = &'static str> + Clone) -> String {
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
    close
        .or_else(start)
        .map_or_else(String::new, |name| format!(" Did you mean \"{name}\"?"))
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
            Tree::Path(steps) => crate::path::FieldPath(steps.clone()).to_string(),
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
            ("level == \"error", "Missing closing quote", 9, 15),
            (
                "\"a\\qb\"",
                "This text has an escape that JSON does not allow",
                0,
                6,
            ),
            ("a matches /x", "Missing closing \"/\"", 10, 12),
            (
                "a matches /(/",
                "This regular expression is not valid",
                10,
                13,
            ),
            ("a # 1", "Unexpected \"#\"", 2, 3),
            ("a & b", "Unexpected \"&\"", 2, 3),
            (
                "user-agent == \"curl\"",
                "Write .\"user-agent\" for a field with a hyphen in its name, or put spaces around \"-\" to subtract",
                0,
                10,
            ),
            (
                "ts > 2026-12-1",
                "\"2026-12-1\" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around \"-\" to subtract",
                5,
                14,
            ),
            // 12.2, from the parser.
            ("", "Expected a field or a value", 0, 0),
            (") a", "Expected a field or a value", 0, 1),
            ("and", "Expected a field or a value", 0, 3),
            ("[0]", "Expected a field or a value", 0, 1),
            ("+5", "Expected a field or a value", 0, 1),
            ("a >  ", "Expected a value after \">\"", 3, 3),
            ("a and", "Expected a value after \"and\"", 5, 5),
            ("a && or", "Expected a value after \"&&\"", 5, 7),
            ("len(", "Expected a value after \"(\"", 4, 4),
            ("()", "Expected a value after \"(\"", 1, 2),
            ("a == not b", "Expected a value after \"==\"", 5, 8),
            ("a + ", "Expected a value after \"+\"", 3, 3),
            ("(a == 1", "Missing \")\"", 7, 7),
            ("a in [1 2]", "Missing \"]\"", 8, 9),
            ("len(a", "Missing \")\"", 5, 5),
            ("a[1", "Missing \"]\"", 3, 3),
            ("a == 1)", "This \")\" has no matching \"(\"", 6, 7),
            (
                "msg contain \"x\"",
                "Unknown operator \"contain\". Did you mean \"contains\"?",
                4,
                11,
            ),
            ("a foo.bar", "Unknown operator \"foo\".", 2, 5),
            ("a + 1 zzzzzzzz", "Unknown operator \"zzzzzzzz\".", 6, 14),
            (
                "\"a\" foo",
                "Expected \"and\" or \"or\" before \"foo\"",
                4,
                7,
            ),
            ("(a) foo", "Expected \"and\" or \"or\" before \"foo\"", 4, 7),
            ("/a/ foo", "Expected \"and\" or \"or\" before \"foo\"", 4, 7),
            (
                "a == 1 b == 2",
                "Expected \"and\" or \"or\" before \"b\"",
                7,
                8,
            ),
            ("a < b < c", "Expected \"and\" or \"or\" before \"<\"", 6, 7),
            (
                "a not contains \"x\"",
                "Expected \"and\" or \"or\" before \"not\"",
                2,
                5,
            ),
            ("a 'x'", "Expected \"and\" or \"or\" before 'x'", 2, 5),
            ("a .b", "Expected \"and\" or \"or\" before \".\"", 2, 3),
            ("a [0]", "Expected \"and\" or \"or\" before \"[\"", 2, 3),
            (".[0]", "Expected \"and\" or \"or\" before \"[\"", 1, 2),
            ("$raw[0]", "Expected \"and\" or \"or\" before \"[\"", 4, 5),
            (
                "a matches \"x\" + 1",
                "\"matches\" needs a pattern such as /time ?out/i",
                10,
                13,
            ),
            (
                "a matches (/x/)",
                "\"matches\" needs a pattern such as /time ?out/i",
                10,
                11,
            ),
            (
                "a contains /x/",
                "\"contains\" needs text, use \"matches\" for a pattern",
                11,
                14,
            ),
            (
                "a ENDSWITH /x/",
                "\"endswith\" needs text, use \"matches\" for a pattern",
                11,
                14,
            ),
            ("a is", "Expected a type or format after \"is\"", 4, 4),
            ("a is 5", "Expected a type or format after \"is\"", 5, 6),
            (
                "a is not \"x\"",
                "Expected a type or format after \"is not\"",
                9,
                12,
            ),
            (
                "a is STRNG",
                "Unknown type \"strng\". Did you mean \"string\"?",
                5,
                10,
            ),
            (
                "a in 5",
                "Expected a list such as [\"a\", \"b\"] after \"in\"",
                5,
                6,
            ),
            (
                "a not in",
                "Expected a list such as [\"a\", \"b\"] after \"in\"",
                8,
                8,
            ),
            ("a in [1, ]", "Expected a value in the list", 9, 10),
            ("a in [b]", "Expected a value in the list", 6, 7),
            ("a in [/x/]", "Expected a value in the list", 6, 9),
            ("a in [", "Expected a value in the list", 6, 6),
            ("a in [-b]", "Expected a value in the list", 6, 7),
            (
                "ts > 2026-13-40",
                "\"2026-13-40\" is not a real date",
                5,
                15,
            ),
            (
                "a in [2026-02-30]",
                "\"2026-02-30\" is not a real date",
                6,
                16,
            ),
            (
                "$Size > 1",
                "Unknown field \"$Size\". Use $line, $bytes, $valid, $raw, $key",
                0,
                5,
            ),
            (
                "$",
                "Unknown field \"$\". Use $line, $bytes, $valid, $raw, $key",
                0,
                1,
            ),
            ("Lenght(#", "Unexpected \"#\"", 7, 8),
            (
                "Lenght([) > 1",
                "Unknown function \"Lenght\". Did you mean \"len\"?",
                0,
                6,
            ),
            ("len(a, b)", "\"len\" is written len(value)", 0, 3),
            ("Any()", "\"any\" is written any(array, condition)", 0, 3),
            ("len(a, b c)", "Missing \")\"", 9, 10),
            ("exists(\"a\")", "\"exists\" needs a field name", 0, 6),
            ("exists((a))", "\"exists\" needs a field name", 0, 6),
            ("missing($line)", "\"missing\" needs a field name", 0, 7),
            ("a.", "Expected a field name after \".\"", 1, 2),
            ("a. b", "Expected a field name after \".\"", 1, 2),
            ("a.0", "Expected a field name after \".\"", 1, 2),
            ("a[x]", "Expected a position such as [0], or [*]", 2, 3),
            ("a[\"b\"]", "Expected a position such as [0], or [*]", 2, 5),
            ("a[1.5]", "Expected a position such as [0], or [*]", 2, 5),
            ("a[-1.5]", "Expected a position such as [0], or [*]", 2, 6),
            ("a[", "Expected a position such as [0], or [*]", 2, 2),
        ];
        for (text, message, start, end) in cases {
            assert_eq!(mistake(text), (message.to_owned(), start, end), "{text}");
        }
    }

    #[test]
    fn the_hints() {
        let hint_of = |text: &str| {
            let (message, ..) = mistake(text);
            message
                .split_once("Did you mean ")
                .map(|(_, hint)| hint.to_owned())
        };
        assert_eq!(hint_of("a is and").as_deref(), Some("\"int\"?"));
        assert_eq!(hint_of("lenght(a)").as_deref(), Some("\"len\"?"));
        assert_eq!(
            hint_of("msg contain \"x\"").as_deref(),
            Some("\"contains\"?")
        );
        assert_eq!(
            hint_of("msg CONTAINED \"x\"").as_deref(),
            Some("\"contains\"?")
        );
        assert_eq!(hint_of("a is something"), None);
        // As far from `in` as it is long, and the first word that is nearest.
        assert_eq!(hint_of("a zz"), None);
        assert_eq!(hint_of("a ip").as_deref(), Some("\"in\"?"));
        assert_eq!(distance("kitten", "sitting"), 3);
        assert_eq!(distance("", "abc"), 3);
    }

    #[test]
    fn two_hundred_levels() {
        let deep = "This condition is nested too deeply".to_owned();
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
