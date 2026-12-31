//! Tokens to a tree, or to the one right error (Queries reference, "Grammar" and
//! "Errors").
//!
//! The reader calls itself only for the levels that
//! [`QUERY_MAX_DEPTH`] counts. A chain is read with a loop, however long it is.

use std::collections::{HashMap, HashSet};

use bigjson_text::{Text, queries};

use super::hint::{
    Called, FUNCTIONS, FunctionKind, META, METHODS, MethodKind, hint, is_group, is_kept,
    is_statement, kinds,
};
use super::lexer::{Lexeme, Lexical, Mistake, hyphened};
use super::tree::{
    Condition, Does, Each, Expr, Function, Item, Keep, Link, LinkKind, Member, Node, Part, Step,
    Test, Tree,
};
use crate::cond::inside::{self, Looks};
use crate::cond::{Arithmetic, Kind};
use crate::limits::QUERY_MAX_DEPTH;

/// Reads the tokens of `text`. The first mistake ends it.
pub(super) fn parse(text: &str, tokens: &[Lexeme]) -> Result<Tree, Mistake> {
    if let Some(mistake) = Mistake::first(tokens) {
        return Err(mistake);
    }
    let tokens = tokens.iter();
    let tokens: Vec<_> = tokens
        .filter(|token| !matches!(token.kind, Lexical::Comment))
        .collect();
    let mut parser = Parser {
        text,
        functions: functions(&tokens),
        tokens,
        at: 0,
        depth: 0,
        names: Vec::new(),
        outsides: Vec::new(),
        argument: (0, 0),
        member: None,
        conditions: 0,
    };
    parser.query().map_err(|mistake| *mistake)
}

/// Each `(` that starts the names of a function, with the `)` that ends them: a `=>` stands
/// behind that one (Queries reference, section 3). Both as numbers of tokens.
fn functions(tokens: &[&Lexeme]) -> HashMap<usize, usize> {
    let mut functions = HashMap::new();
    let mut open = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        let Lexical::Symbol(symbol) = token.kind else {
            continue;
        };
        let closing = match symbol {
            "(" => ")",
            "[" => "]",
            "{" | "${" => "}",
            // One that is not of the kind of the last open one is passed over.
            _ => {
                if let Some((_, start)) = open.pop_if(|(closing, _)| *closing == symbol)
                    && symbol == ")"
                    && let Some(next) = tokens.get(at + 1)
                    && matches!(next.kind, Lexical::Symbol("=>"))
                {
                    functions.insert(start, at);
                }
                continue;
            }
        };
        open.push((closing, at));
    }
    functions
}

struct Parser<'a> {
    text: &'a str,
    /// Without comments. None of them is bad.
    tokens: Vec<&'a Lexeme>,
    /// The next token.
    at: usize,
    functions: HashMap<usize, usize>,
    /// How many levels are open (Queries reference, section 3).
    depth: usize,
    /// The names that hold here, from the outside.
    names: Vec<&'a str>,
    /// Where the names of each function begin in `names`.
    outsides: Vec<usize>,
    /// The first and the last token of the argument that was read last.
    argument: (usize, usize),
    /// The member that was read last, for the hint about names with a hyphen.
    member: Option<LastMember>,
    /// How many conditions were read.
    conditions: usize,
}

/// `r.headers.user`, in bytes.
#[derive(Clone, Copy)]
struct LastMember {
    /// Of the value that the member is one of.
    start: usize,
    /// Of the dot before the name.
    dot: usize,
    /// Of the name.
    name: usize,
    end: usize,
}

/// How many names a function takes.
#[derive(Clone, Copy)]
enum Takes {
    /// That of a step.
    One,
    Item,
    Result,
}

/// The mistake is boxed to keep the frames of the recursion small.
type Parsed<T> = Result<T, Box<Mistake>>;

// ------------------------------------------------------------------ tokens and mistakes

impl<'a> Parser<'a> {
    fn token(&self) -> Option<&'a Lexeme> {
        self.tokens.get(self.at).copied()
    }

    fn source(&self, token: &Lexeme) -> &'a str {
        &self.text[token.start..token.end]
    }

    fn symbol_at(&self, at: usize) -> Option<&'static str> {
        match self.tokens.get(at)?.kind {
            Lexical::Symbol(symbol) => Some(symbol),
            _ => None,
        }
    }

    fn word_at(&self, at: usize) -> Option<&'a str> {
        let token = self.tokens.get(at)?;
        matches!(token.kind, Lexical::Word).then(|| self.source(token))
    }

    fn is(&self, symbol: &str) -> bool {
        self.symbol_at(self.at) == Some(symbol)
    }

    fn take(&mut self, symbol: &str) -> bool {
        let found = self.is(symbol);
        self.at += usize::from(found);
        found
    }

    fn expect(&mut self, symbol: &str) -> Parsed<()> {
        if self.take(symbol) {
            Ok(())
        } else {
            self.misfit(queries::missing(symbol))
        }
    }

    /// The place of the tokens from `first` to `last`, both included.
    fn place(&self, first: usize, last: usize) -> (usize, usize) {
        (self.tokens[first].start, self.tokens[last].end)
    }

    fn fail_at<T>(&self, message: Text, (start, end): (usize, usize)) -> Parsed<T> {
        Err(Box::new(Mistake {
            message,
            start,
            end,
        }))
    }

    /// A mistake at the next token, or at the end of the text when there is none. White
    /// space and comments at the end do not count.
    fn fail<T>(&self, message: Text) -> Parsed<T> {
        let end = self.tokens.last().map_or(0, |token| token.end);
        let place = self
            .token()
            .map_or((end, end), |token| (token.start, token.end));
        self.fail_at(message, place)
    }

    /// The same for a token that does not fit here. Some of them have a message of their own
    /// that goes before any other.
    fn misfit<T>(&self, message: Text) -> Parsed<T> {
        match (self.symbol_at(self.at), self.word_at(self.at)) {
            (Some(symbol), _) if sets(symbol) => self.fail(queries::NOTHING_IS_SET.clone()),
            (Some(symbol), _) if fits_nowhere(symbol) => self.fail(queries::unexpected(symbol)),
            (_, Some("typeof" | "instanceof")) => self.fail(queries::USE_IS_NOT_TYPEOF.clone()),
            _ => self.fail(message),
        }
    }

    /// A value must stand here, and none does.
    fn no_value<T>(&self) -> Parsed<T> {
        if let Some(word) = self.word_at(self.at)
            && is_statement(word)
        {
            return self.no_statement(word);
        }
        let before = self.tokens[self.at - 1];
        self.misfit(queries::expected_value_after(self.source(before)))
    }

    fn no_statement<T>(&self, word: &str) -> Parsed<T> {
        self.fail(queries::statement(word))
    }

    /// Goes one level deeper, with the next token, and goes behind it.
    fn enter(&mut self) -> Parsed<()> {
        if self.depth == QUERY_MAX_DEPTH {
            return self.fail(queries::NESTED_TOO_DEEPLY.clone());
        }
        self.depth += 1;
        self.at += 1;
        Ok(())
    }

    /// The end of a level.
    fn leave(&mut self, symbol: &str) -> Parsed<()> {
        self.expect(symbol)?;
        self.depth -= 1;
        Ok(())
    }

    /// A node from the token `first` up to here.
    fn node(&self, first: usize, expr: Expr) -> Node {
        let (start, end) = self.place(first, self.at - 1);
        Node { expr, start, end }
    }
}

/// Whether a symbol of JavaScript sets something.
fn sets(symbol: &str) -> bool {
    matches!(symbol, "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "++" | "--")
}

fn fits_nowhere(symbol: &str) -> bool {
    matches!(symbol, ";" | "**" | "&" | "|" | "^" | "~" | "<<" | ">>")
}

// ------------------------------------------------------------------ steps and functions

impl<'a> Parser<'a> {
    fn query(&mut self) -> Parsed<Tree> {
        if self.word_at(0) != Some("$") {
            return self.fail(queries::EXPECTED_QUERY.clone());
        }
        self.at = 1;
        let mut steps = Vec::new();
        // Whether the next step still gets the record.
        let mut is_record = true;
        while let Some(token) = self.token() {
            if self.take(".") {
                match self.word_at(self.at) {
                    Some(name) => {
                        let looks = if is_record {
                            Looks::Record
                        } else {
                            Looks::Value
                        };
                        let step = self.step(name, looks)?;
                        is_record &= matches!(step.does, Does::Filter(_));
                        steps.push(step);
                    }
                    None => return self.fail(queries::EXPECTED_STEP.clone()),
                }
            } else if steps.is_empty() {
                break;
            } else {
                let source = self.source(token);
                return self.fail(queries::after_the_end(source));
            }
        }
        if steps.is_empty() {
            return self.fail(queries::EXPECTED_STEP.clone());
        }
        Ok(Tree { steps })
    }

    /// `looks` is what a condition looks at here.
    fn step(&mut self, name: &str, looks: Looks) -> Parsed<Step> {
        let method = METHODS.iter().find(|method| method.name == name);
        let method = method.filter(|method| {
            matches!(
                method.what,
                MethodKind::Each(_) | MethodKind::Keep(Keep::Filter)
            )
        });
        let Some(method) = method else {
            return self.fail(queries::no_step(name));
        };
        let (start, end) = self.place(self.at, self.at);
        self.at += 1;
        if !self.is("(") {
            return self.misfit(queries::missing("("));
        }
        self.enter()?;
        let does = match method.what {
            MethodKind::Each(each) => {
                let (function, _) = self.function_and_more(method, Takes::One, (start, end))?;
                match each {
                    Each::Map => Does::Map(function),
                    Each::FlatMap => Does::FlatMap(function),
                }
            }
            _ => Does::Filter(self.condition(looks)?),
        };
        Ok(Step { does, start, end })
    }

    /// The condition behind a `(`, and the `)`.
    fn condition(&mut self, looks: Looks) -> Parsed<Box<Condition>> {
        let Some(Lexeme {
            kind: Lexical::Condition(cut),
            ..
        }) = self.token()
        else {
            unreachable!("the lexer puts one behind each such bracket");
        };
        // The innermost one first. One that is hidden counts no more.
        let names: Vec<_> = self.names.iter().rev().copied().collect();
        let inner = inside::read(self.text, &cut.piece, &names, looks);
        let inner = inner.map_err(|fault| Box::new(fault.into()))?;
        self.at += 1;
        self.leave(")")?;
        self.conditions += 1;
        Ok(Box::new(Condition {
            inner,
            patterns: cut.patterns.clone(),
            index: self.conditions - 1,
            names: names.len(),
            is_of_record: looks == Looks::Record,
        }))
    }

    /// The arguments of a method whose first one is a function, and the `)`.
    fn function_and_more<T>(
        &mut self,
        method: &Called<T>,
        takes: Takes,
        name: (usize, usize),
    ) -> Parsed<(Function, Vec<Node>)> {
        let function = self.function(takes)?;
        let more = if self.take(",") {
            self.arguments()?
        } else {
            self.leave(")")?;
            Vec::new()
        };
        self.count(method, 1 + more.len(), name)?;
        Ok((function, more))
    }

    /// Arguments up to the `)`, and that one.
    fn arguments(&mut self) -> Parsed<Vec<Node>> {
        let mut arguments = Vec::new();
        while !self.is(")") {
            let first = self.at;
            arguments.push(self.value()?);
            self.argument = (first, self.at - 1);
            if !self.take(",") {
                break;
            }
        }
        self.leave(")")?;
        Ok(arguments)
    }

    fn count<T>(&self, called: &Called<T>, count: usize, name: (usize, usize)) -> Parsed<()> {
        if (called.least..=called.most).contains(&count) {
            return Ok(());
        }
        let (name_of_it, signature) = (called.name, called.signature);
        self.fail_at(queries::function_signature(name_of_it, signature), name)
    }

    fn function(&mut self, takes: Takes) -> Parsed<Function> {
        let outside = self.names.len();
        self.function_names(takes)?;
        self.outsides.push(outside);
        // The `=>`.
        self.at += 1;
        if self.is("{") {
            return self.fail(queries::OBJECT_NEEDS_PARENTHESES.clone());
        }
        let body = Box::new(self.value()?);
        let names = self.names.len() - outside;
        self.names.truncate(outside);
        self.outsides.pop();
        Ok(Function { names, body })
    }

    /// The names of a function, up to its `=>`.
    fn function_names(&mut self, takes: Takes) -> Parsed<()> {
        let outside = self.names.len();
        let mut known = HashSet::new();
        let (first, last);
        if self.functions.contains_key(&self.at) {
            self.at += 1;
            first = self.at;
            loop {
                self.function_name(&mut known)?;
                if self.is(")") {
                    break;
                }
                if !self.take(",") {
                    return self.fail(queries::PLAIN_NAMES.clone());
                }
            }
            last = self.at - 1;
            self.at += 1;
        } else if self.word_at(self.at).is_some() && self.symbol_at(self.at + 1) == Some("=>") {
            first = self.at;
            self.function_name(&mut known)?;
            last = first;
        } else {
            return self.no_function();
        }

        let (range, message) = match takes {
            Takes::One => (1..=1, &queries::TAKES_ONE_NAME),
            Takes::Item => (1..=2, &queries::TAKES_ITEM_NAMES),
            Takes::Result => (2..=3, &queries::TAKES_RESULT_NAMES),
        };
        if range.contains(&(self.names.len() - outside)) {
            Ok(())
        } else {
            let place = self.place(first, last);
            self.fail_at(message.clone(), place)
        }
    }

    fn function_name(&mut self, known: &mut HashSet<&'a str>) -> Parsed<()> {
        let word = self.word_at(self.at);
        let Some(word) = word.filter(|word| !word.contains('$')) else {
            return self.fail(queries::PLAIN_NAMES.clone());
        };
        if is_statement(word) {
            return self.no_statement(word);
        }
        if is_kept(word) {
            return self.fail(queries::kept_name(word));
        }
        if !known.insert(word) {
            return self.fail(queries::name_twice(word));
        }
        self.names.push(word);
        self.at += 1;
        Ok(())
    }

    /// A function must stand here, and none does. This goes before what is wrong with the
    /// token itself.
    fn no_function<T>(&self) -> Parsed<T> {
        if let Some(word) = self.word_at(self.at) {
            let (name, length) = self.name_of_a_function(word);
            let behind = self.at + length;
            let is_alone =
                behind == self.tokens.len() || matches!(self.symbol_at(behind), Some(")" | ","));
            if is_alone && FUNCTIONS.iter().any(|function| function.name == name) {
                let place = self.place(self.at, behind - 1);
                return self.fail_at(queries::WRITE_A_FUNCTION.clone(), place);
            }
        }
        self.fail(queries::EXPECTED_FUNCTION.clone())
    }

    /// `Number` or `Math.floor` at this place, and how many tokens it has. Also `Number.max`,
    /// which is no function.
    fn name_of_a_function(&self, word: &'a str) -> (String, usize) {
        let has_members = is_group(word) || matches!(word, "Number" | "String" | "is");
        match self.word_at(self.at + 2) {
            Some(second) if has_members && self.symbol_at(self.at + 1) == Some(".") => {
                (format!("{word}.{second}"), 3)
            }
            _ => (word.to_owned(), 1),
        }
    }
}

// ------------------------------------------------------------------ operators

/// The parts of a sum or a product, and the operators between them.
struct Chain {
    /// The number of its first token.
    first: usize,
    parts: Vec<Node>,
    operators: Vec<Arithmetic>,
}

impl Chain {
    fn new(first: usize) -> Self {
        Self {
            first,
            parts: Vec::new(),
            operators: Vec::new(),
        }
    }
}

impl Parser<'_> {
    fn value(&mut self) -> Parsed<Node> {
        let first = self.at;
        let value = self.either()?;
        if self.is("?") {
            // On its own, so that what it needs is not on the stack for other values.
            self.choice(first, value)
        } else {
            Ok(value)
        }
    }

    fn choice(&mut self, first: usize, condition: Node) -> Parsed<Node> {
        self.enter()?;
        let yes = self.value()?;
        self.expect(":")?;
        let no = self.value()?;
        self.depth -= 1;
        Ok(self.node(first, Expr::Choice(Box::new([condition, yes, no]))))
    }

    /// `??`, `||` and `&&` in one function, because every level goes through it.
    fn either(&mut self) -> Parsed<Node> {
        let first = self.at;
        let (mut first_of_any, mut first_of_all) = (first, first);
        let (mut others, mut any, mut all) = (Vec::new(), Vec::new(), Vec::new());
        let mut before = None;
        loop {
            all.push(self.comparison()?);
            let operator = self.symbol_at(self.at);
            let operator = operator.filter(|symbol| matches!(*symbol, "&&" | "||" | "??"));
            if let (Some(before), Some(operator)) = (before, operator)
                && (before == "??") != (operator == "??")
            {
                let other = if before == "??" { operator } else { before };
                return self.fail(queries::else_needs_parentheses(other));
            }
            before = operator;
            if operator != Some("&&") {
                any.push(self.join(first_of_all, &mut all, Expr::And));
                if operator != Some("||") {
                    others.push(self.join(first_of_any, &mut any, Expr::Or));
                }
            }
            if operator.is_none() {
                return Ok(self.join(first, &mut others, Expr::Else));
            }
            self.at += 1;
            if all.is_empty() {
                first_of_all = self.at;
            }
            if any.is_empty() && all.is_empty() {
                first_of_any = self.at;
            }
        }
    }

    /// One part stays as it is; several are joined. The parts are taken.
    fn join(&self, first: usize, parts: &mut Vec<Node>, join: fn(Vec<Node>) -> Expr) -> Node {
        let mut parts = std::mem::take(parts);
        match parts.pop() {
            Some(only) if parts.is_empty() => only,
            last => {
                parts.extend(last);
                self.node(first, join(parts))
            }
        }
    }

    /// `==` and `<` with their like in one function, because every level goes through it.
    /// Each of the two levels has one operator at most.
    fn comparison(&mut self) -> Parsed<Node> {
        let first = self.at;
        let mut before = None;
        loop {
            let first_of_side = self.at;
            let mut side = self.sum()?;
            if let Some(test) = self.operator(relation) {
                self.at += 1;
                let sides = Box::new([side, self.sum()?]);
                if self.operator(relation).is_some() {
                    return self.fail(queries::COMPARISONS_NEED_PARENTHESES.clone());
                }
                side = self.node(first_of_side, Expr::Test(test, sides));
            }
            let operator = self.operator(equality);
            if let Some((test, left)) = before {
                if operator.is_some() {
                    return self.fail(queries::COMPARISONS_NEED_PARENTHESES.clone());
                }
                return Ok(self.node(first, Expr::Test(test, Box::new([left, side]))));
            }
            let Some(test) = operator else {
                return Ok(side);
            };
            self.at += 1;
            before = Some((test, side));
        }
    }

    /// The operator that stands here, when it is one of those.
    fn operator<T>(&self, known: fn(&str) -> Option<T>) -> Option<T> {
        let found = self.symbol_at(self.at).or_else(|| self.word_at(self.at));
        found.and_then(known)
    }

    /// Sums and products in one function, because every level goes through it.
    fn sum(&mut self) -> Parsed<Node> {
        let mut sum = Chain::new(self.at);
        let mut product = Chain::new(self.at);
        loop {
            product.parts.push(self.unary()?);
            let operator = self.operator(arithmetic);
            let is_of_sum = matches!(operator, Some(Arithmetic::Add | Arithmetic::Subtract));
            if let Some(operator) = operator
                && !is_of_sum
            {
                self.at += 1;
                product.operators.push(operator);
                continue;
            }
            sum.parts.push(self.calculation(product));
            let Some(operator) = operator else {
                return Ok(self.calculation(sum));
            };
            self.at += 1;
            sum.operators.push(operator);
            product = Chain::new(self.at);
        }
    }

    fn calculation(&self, chain: Chain) -> Node {
        let mut parts = chain.parts.into_iter();
        let first = parts.next().expect("a chain has a part");
        if chain.operators.is_empty() {
            return first;
        }
        let others = chain.operators.into_iter().zip(parts).collect();
        self.node(chain.first, Expr::Calculation(Box::new(first), others))
    }

    fn unary(&mut self) -> Parsed<Node> {
        let outside = self.depth;
        let first = self.at;
        while self.is("!") || self.is("-") {
            self.enter()?;
        }
        let last = self.at;
        let value = self.postfix()?;
        self.depth = outside;
        Ok((first..last).rev().fold(value, |value, at| {
            let value = Box::new(value);
            let expr = if self.symbol_at(at) == Some("!") {
                Expr::Not(value)
            } else {
                Expr::Negative(value)
            };
            self.node(at, expr)
        }))
    }
}

fn equality(symbol: &str) -> Option<Test> {
    match symbol {
        "==" | "===" => Some(Test::Equal),
        "!=" | "!==" => Some(Test::NotEqual),
        _ => None,
    }
}

fn relation(symbol: &str) -> Option<Test> {
    match symbol {
        "<" => Some(Test::Less),
        "<=" => Some(Test::LessOrEqual),
        ">" => Some(Test::Greater),
        ">=" => Some(Test::GreaterOrEqual),
        "in" => Some(Test::In),
        _ => None,
    }
}

fn arithmetic(symbol: &str) -> Option<Arithmetic> {
    match symbol {
        "+" => Some(Arithmetic::Add),
        "-" => Some(Arithmetic::Subtract),
        "*" => Some(Arithmetic::Multiply),
        "/" => Some(Arithmetic::Divide),
        "%" => Some(Arithmetic::Remainder),
        _ => None,
    }
}

// ------------------------------------------------------------------ members and methods

impl Parser<'_> {
    fn postfix(&mut self) -> Parsed<Node> {
        let first = self.at;
        let value = self.primary()?;
        let mut links = Vec::new();
        loop {
            let link = self.at;
            let Some(kind) = self.link(first)? else {
                break;
            };
            let (start, end) = self.place(link, self.at - 1);
            links.push(Link { kind, start, end });
        }
        if links.is_empty() {
            Ok(value)
        } else {
            Ok(self.node(first, Expr::Chain(Box::new(value), links)))
        }
    }

    /// The next link of a chain that starts with the token `first`.
    fn link(&mut self, first: usize) -> Parsed<Option<LinkKind>> {
        match self.symbol_at(self.at) {
            Some("[") => self.position().map(Some),
            Some("?.") if self.symbol_at(self.at + 1) == Some("[") => {
                self.at += 1;
                self.position().map(Some)
            }
            Some("." | "?.") => self.member(first).map(Some),
            _ => Ok(None),
        }
    }

    /// `[x]`. A text there is the name of a member.
    fn position(&mut self) -> Parsed<LinkKind> {
        self.enter()?;
        let position = self.value()?;
        self.leave("]")?;
        Ok(match position.expr {
            Expr::Text(name) => LinkKind::Member(name),
            Expr::Template(parts) if parts.is_empty() => LinkKind::Member(String::new()),
            Expr::Template(mut parts) if matches!(parts[..], [Part::Text(_)]) => {
                match parts.pop() {
                    Some(Part::Text(name)) => LinkKind::Member(name),
                    _ => unreachable!("it was just looked at"),
                }
            }
            expr => LinkKind::At(Node { expr, ..position }),
        })
    }

    /// `.name` or `.name(…)`.
    fn member(&mut self, first: usize) -> Parsed<LinkKind> {
        let dot = self.at;
        let Some(name) = self.word_at(dot + 1) else {
            return self.fail(queries::EXPECTED_NAME.clone());
        };
        self.at += 2;
        if self.is("(") {
            return self.method(name);
        }
        let (name_start, end) = self.place(dot + 1, dot + 1);
        self.member = Some(LastMember {
            start: self.tokens[first].start,
            dot: self.tokens[dot].start,
            name: name_start,
            end,
        });
        Ok(LinkKind::Member(name.to_owned()))
    }

    fn method(&mut self, name: &str) -> Parsed<LinkKind> {
        let place = self.place(self.at - 1, self.at - 1);
        let Some(method) = METHODS.iter().find(|method| method.name == name) else {
            let message = match hint(name, METHODS.iter().map(|method| method.name)) {
                Some(meant) => queries::unknown_method_meant(meant, name),
                None => queries::unknown_method(name),
            };
            return self.fail_at(message, place);
        };
        self.enter()?;
        match method.what {
            MethodKind::Each(each) => {
                let (function, _) = self.function_and_more(method, Takes::Item, place)?;
                Ok(LinkKind::Each(each, function))
            }
            MethodKind::Keep(keep) => {
                let condition = self.condition(Looks::Item)?;
                Ok(LinkKind::Keep(keep, condition))
            }
            MethodKind::Reduce => {
                let (function, mut more) = self.function_and_more(method, Takes::Result, place)?;
                Ok(LinkKind::Reduce(function, more.pop()))
            }
            MethodKind::Plain(plain) => {
                let arguments = self.arguments()?;
                self.count(method, arguments.len(), place)?;
                Ok(LinkKind::Method(plain, arguments))
            }
        }
    }
}

// ------------------------------------------------------------------ values

impl<'a> Parser<'a> {
    fn primary(&mut self) -> Parsed<Node> {
        let Some(token) = self.token() else {
            return self.no_value();
        };
        self.no_function_here()?;
        match &token.kind {
            Lexical::Word => self.word(self.source(token)),
            Lexical::Number(number) => Ok(self.literal(Expr::Number(*number))),
            Lexical::Text(text) => Ok(self.literal(Expr::Text(text.clone()))),
            Lexical::Characters { .. } => self.template(),
            Lexical::Pattern(_) => self.pattern(),
            Lexical::Symbol("(") => self.group(),
            Lexical::Symbol("[") => self.list(),
            Lexical::Symbol("{") => self.object(),
            _ => self.no_value(),
        }
    }

    fn literal(&mut self, expr: Expr) -> Node {
        self.at += 1;
        self.node(self.at - 1, expr)
    }

    /// A function where a value must stand.
    fn no_function_here(&self) -> Parsed<()> {
        let start = self.at;
        if let Some(&end) = self.functions.get(&start) {
            // For `()` it is the `)`.
            let place = self.place(start + 1, (end - 1).max(start + 1));
            return self.fail_at(queries::FUNCTION_ONLY_IN_SHAPING.clone(), place);
        }
        if self.word_at(start).is_some() && self.symbol_at(start + 1) == Some("=>") {
            return self.fail(queries::FUNCTION_ONLY_IN_SHAPING.clone());
        }
        Ok(())
    }

    fn group(&mut self) -> Parsed<Node> {
        self.enter()?;
        let value = self.value()?;
        self.leave(")")?;
        Ok(value)
    }

    fn list(&mut self) -> Parsed<Node> {
        let first = self.at;
        self.enter()?;
        let mut items = Vec::new();
        while !self.is("]") {
            items.push(if self.take("...") {
                Item::Spread(self.value()?)
            } else {
                Item::One(self.value()?)
            });
            if !self.take(",") {
                break;
            }
        }
        self.leave("]")?;
        Ok(self.node(first, Expr::List(items)))
    }

    fn object(&mut self) -> Parsed<Node> {
        let first = self.at;
        self.enter()?;
        let mut members = Vec::new();
        while self.token().is_some() && !self.is("}") {
            let member = if self.take("...") {
                Member::Spread(self.value()?)
            } else {
                let name = self.member_name()?;
                let value = if self.take(":") {
                    self.value()?
                } else {
                    self.short_member()?
                };
                Member::Named(name, value)
            };
            members.push(member);
            if !self.take(",") {
                break;
            }
        }
        self.leave("}")?;
        Ok(self.node(first, Expr::Object(members)))
    }

    /// The name that a member of an object begins with.
    fn member_name(&mut self) -> Parsed<String> {
        let name = match self.token().map(|token| (token, &token.kind)) {
            Some((token, Lexical::Word)) => self.source(token).to_owned(),
            Some((_, Lexical::Text(name))) => name.clone(),
            Some((_, Lexical::Symbol("["))) => {
                return self.fail(queries::FIXED_NAMES.clone());
            }
            Some((token, _)) => {
                let source = self.source(token);
                return self.misfit(queries::unexpected(source));
            }
            None => return self.expect("}").map(|()| String::new()),
        };
        self.at += 1;
        Ok(name)
    }

    /// `{a}` is `{a: a}`. The name was read, and no `:` stands behind it.
    fn short_member(&mut self) -> Parsed<Node> {
        if let Some(word) = self.word_at(self.at - 1)
            && (self.is(",") || self.is("}"))
        {
            let can_be_a_name = !word.contains('$') && !is_kept(word) && !is_statement(word);
            if can_be_a_name {
                self.at -= 1;
                return self.name(word);
            }
            if META.iter().any(|(meta, _)| *meta == word) {
                let short = &word[1..];
                self.at -= 1;
                return self.fail(queries::short_member_needs_name(short, word));
            }
            if word.starts_with('$') {
                self.at -= 1;
                // It has a message of its own.
                return self.word(word);
            }
        }
        self.expect(":")?;
        unreachable!("the caller has looked for it")
    }

    fn template(&mut self) -> Parsed<Node> {
        let first = self.at;
        let mut parts = Vec::new();
        loop {
            // `${` stands behind each run that does not close the template, and behind `}`
            // a run or the next `${`: the tokens are made so.
            if let Some(Lexeme {
                kind: Lexical::Characters { text, closes, .. },
                ..
            }) = self.token()
            {
                self.at += 1;
                if !text.is_empty() {
                    parts.push(Part::Text(text.clone()));
                }
                if *closes {
                    return Ok(self.node(first, Expr::Template(parts)));
                }
            }
            self.enter()?;
            parts.push(Part::Value(self.value()?));
            self.leave("}")?;
        }
    }

    /// `/re/.test(s)`.
    fn pattern(&mut self) -> Parsed<Node> {
        let first = self.at;
        let Lexical::Pattern(pattern) = &self.tokens[first].kind else {
            return self.no_value();
        };
        if self.symbol_at(first + 1) != Some(".")
            || self.word_at(first + 2) != Some("test")
            || self.symbol_at(first + 3) != Some("(")
        {
            return self.fail(queries::PATTERN_ONLY_IN_TEST.clone());
        }
        self.at = first + 3;
        self.enter()?;
        let mut arguments = self.arguments()?;
        let text = arguments.pop().filter(|_| arguments.is_empty());
        let Some(text) = text else {
            let place = self.place(first + 2, first + 2);
            return self.fail_at(queries::TEST_IS_WRITTEN.clone(), place);
        };
        Ok(self.node(first, Expr::Matches(pattern.clone(), Box::new(text))))
    }

    /// A word where a value must stand.
    fn word(&mut self, word: &'a str) -> Parsed<Node> {
        let expr = match word {
            "true" | "false" => Expr::Boolean(word == "true"),
            "null" => Expr::Null,
            "undefined" => Expr::Undefined,
            // They have a message of their own, or begin no value.
            "in" | "typeof" | "instanceof" => return self.no_value(),
            "$" => {
                return self.fail(queries::DOLLAR_ONLY_AT_START.clone());
            }
            _ if is_statement(word) => return self.no_value(),
            _ if word.starts_with('$') => {
                let Some((_, meta)) = META.iter().find(|(name, _)| *name == word) else {
                    let known = META.map(|(name, _)| name).join(", ");
                    return self.fail(queries::unknown_field(known, word));
                };
                Expr::Meta(*meta)
            }
            _ if is_kept(word) || self.symbol_at(self.at + 1) == Some("(") => {
                return self.call(word);
            }
            _ => return self.name(word),
        };
        Ok(self.literal(expr))
    }

    fn name(&mut self, word: &str) -> Parsed<Node> {
        match self.names.iter().rposition(|name| *name == word) {
            Some(at) => Ok(self.literal(Expr::Name(at))),
            None => {
                if let Some((value, name)) = self.name_with_a_hyphen() {
                    return self.fail(queries::unknown_name_hyphen(name, value, word));
                }
                // Those of the innermost function first, each in its order.
                let mut known = Vec::with_capacity(self.names.len());
                let mut end = self.names.len();
                for &outside in self.outsides.iter().rev() {
                    known.extend(&self.names[outside..end]);
                    end = outside;
                }
                self.fail(match hint(word, known.into_iter()) {
                    Some(meant) => queries::unknown_name_meant(meant, word),
                    None => queries::unknown_name(word),
                })
            }
        }
    }

    /// The value and the name of what to write for `r.user-agent`: the next token is the
    /// word `agent`.
    fn name_with_a_hyphen(&self) -> Option<(&'a str, &'a str)> {
        let hyphen = *self.tokens.get(self.at.checked_sub(1)?)?;
        let member = self.member?;
        if !matches!(hyphen.kind, Lexical::Symbol("-"))
            || hyphen.end != self.token()?.start
            || hyphen.start != member.end
        {
            return None;
        }
        // As it is typed. The name goes on over all that touches: `r.x-request-id`.
        let value = &self.text[member.start..member.dot];
        let name = hyphened(&self.text[member.name..]);
        Some((value, name))
    }

    fn call(&mut self, word: &'a str) -> Parsed<Node> {
        let first = self.at;
        let (name, length) = self.name_of_a_function(word);
        let place = self.place(first, first + length - 1);
        let Some(function) = FUNCTIONS.iter().find(|function| function.name == name) else {
            let known = FUNCTIONS.iter().map(|function| function.name);
            let message = match hint(&name, known) {
                Some(meant) => queries::unknown_function_meant(meant, &name),
                None => queries::unknown_function(&name),
            };
            return self.fail_at(message, place);
        };
        self.at += length;
        if !self.is("(") {
            return self.misfit(queries::missing("("));
        }
        self.enter()?;
        let mut arguments = self.arguments()?;
        self.count(function, arguments.len(), place)?;
        let expr = match function.what {
            FunctionKind::Call(call) => Expr::Call(call, arguments),
            FunctionKind::Is => {
                let kind = self.kind()?;
                // The second one is the text of the kind.
                arguments.truncate(1);
                let value = arguments.pop().expect("they were counted");
                Expr::Is(Box::new(value), kind)
            }
        };
        Ok(self.node(first, expr))
    }

    /// The kind that the argument read last names: exactly one text in quotes.
    fn kind(&self) -> Parsed<Kind> {
        let (first, last) = self.argument;
        let place = self.place(first, last);
        let Lexical::Text(name) = &self.tokens[first].kind else {
            return self.fail_at(queries::IS_NEEDS_TYPE.clone(), place);
        };
        if first != last {
            return self.fail_at(queries::IS_NEEDS_TYPE.clone(), place);
        }
        let kind = Kind::ALL.into_iter().find(|kind| kind.name() == name);
        kind.map_or_else(
            || {
                let message = match hint(name, kinds()) {
                    Some(meant) => queries::unknown_type_meant(meant, name),
                    None => queries::unknown_type(name),
                };
                self.fail_at(message, place)
            },
            Ok,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use bigjson_text::filters;
    use proptest::prelude::*;

    use super::super::lexer::{SYMBOLS, tokens};
    use super::*;
    use crate::cancel::Cancel;
    use crate::cond::{MetaField, Number, Pattern, STACK_BYTES};
    use crate::limits::{QUERY_MAX_BYTES, QUERY_PATTERNS_MAX};
    use crate::pass::Candidate;
    use crate::query::{QueryError, Ran, compile, is_all, line_and_column};

    /// How long a test waits before it fails.
    const PATIENCE: Duration = Duration::from_secs(60);

    /// Runs a test on a thread with the stack that a query needs, and waits for it.
    fn with_a_stack(test: impl FnOnce() + Send + 'static) {
        let (done, wait) = mpsc::channel();
        let thread = thread::Builder::new().stack_size(STACK_BYTES);
        let thread = thread.spawn(move || {
            test();
            // Nobody waits any more when this took too long.
            let _ = done.send(());
        });
        let thread = thread.expect("a thread");
        match wait.recv_timeout(PATIENCE) {
            Err(mpsc::RecvTimeoutError::Timeout) => panic!("the reader has not ended"),
            _ => {
                if let Err(panic) = thread.join() {
                    std::panic::resume_unwind(panic);
                }
            }
        }
    }

    fn tree(text: &str) -> Tree {
        parse(text, &tokens(text)).unwrap_or_else(|mistake| panic!("{text}: {mistake:?}"))
    }

    /// A value alone, with the names `a` to `i` around it.
    fn value(text: &str) -> Node {
        let query = format!("$.map(r => {text})");
        let tokens = tokens(&query);
        let tokens: Vec<_> = tokens.iter().collect();
        let mut parser = Parser {
            text: &query,
            functions: functions(&tokens),
            tokens,
            at: "$ . map ( r =>".split(' ').count(),
            depth: 1,
            names: OUTSIDE.to_vec(),
            outsides: vec![0],
            argument: (0, 0),
            member: None,
            conditions: 0,
        };
        let value = parser.value();
        let value = value.unwrap_or_else(|mistake| panic!("{text}: {mistake:?}"));
        assert!(parser.is(")"), "{text}: something is left");
        value
    }

    /// The body of the function of a step.
    fn body(tree: &Tree, step: usize) -> &Node {
        &tree.steps[step].function().expect("a function").body
    }

    const OUTSIDE: [&str; 9] = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];

    // ---------------------------------------------------------- a tree as text

    /// Writes a tree as the text of a query: with the parentheses that it needs, or with
    /// some around every operator. Two trees with the same text of the second kind are the
    /// same but for their places.
    struct Writer<'t> {
        names: Vec<String>,
        /// The texts of the conditions, by their places among them. A tree does not have them.
        conditions: &'t [String],
        all: bool,
    }

    /// How tightly a node binds, as the rows of the reference, section 3, from the end.
    fn level(node: &Node) -> usize {
        match &node.expr {
            Expr::Choice(_) => 0,
            Expr::Else(_) => 1,
            Expr::Or(_) => 2,
            Expr::And(_) => 3,
            Expr::Test(Test::Equal | Test::NotEqual, _) => 4,
            Expr::Test(..) => 5,
            Expr::Calculation(_, others) => match others[0].0 {
                Arithmetic::Add | Arithmetic::Subtract => 6,
                _ => 7,
            },
            Expr::Not(_) | Expr::Negative(_) => 8,
            // A dot behind a number would be a part of it.
            Expr::Chain(..) | Expr::Number(_) => 9,
            _ => 10,
        }
    }

    fn quoted(text: &str) -> String {
        let text = text.replace('\\', "\\\\").replace('"', "\\\"");
        format!("\"{}\"", text.replace('\n', "\\n"))
    }

    fn is_plain(name: &str) -> bool {
        matches!(
            &tokens(&format!("r.{name}"))[..],
            [
                _,
                _,
                Lexeme {
                    kind: Lexical::Word,
                    ..
                }
            ]
        )
    }

    impl<'t> Writer<'t> {
        fn new(conditions: &'t [String], all: bool) -> Self {
            Self {
                names: Vec::new(),
                conditions,
                all,
            }
        }

        fn tree(&mut self, tree: &Tree) -> String {
            let mut text = "$".to_owned();
            for step in &tree.steps {
                let (name, inside) = match &step.does {
                    Does::Filter(condition) => ("filter", self.condition(condition)),
                    Does::Map(function) => ("map", self.function(function)),
                    Does::FlatMap(function) => ("flatMap", self.function(function)),
                };
                text += &format!(".{name}({inside})");
            }
            text
        }

        /// With what it reads, when that is to be compared.
        fn condition(&self, condition: &Condition) -> String {
            let text = &self.conditions[condition.index];
            if !self.all {
                return text.clone();
            }
            let names: Vec<_> = condition.reads_of_names().collect();
            let (inner, is_of_record) = (&condition.inner, condition.is_of_record);
            let (record, value) = (inner.record_paths(), inner.value_paths());
            format!("{text} of {is_of_record} {names:?} {record:?} {value:?}")
        }

        fn function(&mut self, function: &Function) -> String {
            let outside = self.names.len();
            for at in outside..outside + function.names {
                self.names.push(format!("n{at}"));
            }
            let mut names = self.names[outside..].join(", ");
            if function.names > 1 {
                names = format!("({names})");
            }
            let mut body = self.node(&function.body, 0);
            if body.starts_with('{') {
                body = format!("({body})");
            }
            self.names.truncate(outside);
            format!("{names} => {body}")
        }

        fn nodes(&mut self, nodes: &[Node], least: usize, between: &str) -> String {
            let nodes: Vec<_> = nodes.iter().map(|node| self.node(node, least)).collect();
            nodes.join(between)
        }

        /// `least` is the level that needs no parentheses here.
        fn node(&mut self, node: &Node, least: usize) -> String {
            let level = level(node);
            let text = self.bare(node);
            if level < least || self.all && level < 9 {
                format!("({text})")
            } else {
                text
            }
        }

        fn bare(&mut self, node: &Node) -> String {
            match &node.expr {
                Expr::Undefined => "undefined".to_owned(),
                Expr::Null => "null".to_owned(),
                Expr::Boolean(value) => value.to_string(),
                Expr::Number(number) => number.to_json(),
                Expr::Text(text) => quoted(text),
                Expr::Template(parts) => {
                    let parts: Vec<_> = parts.iter().map(|part| self.part(part)).collect();
                    format!("`{}`", parts.concat())
                }
                Expr::List(items) => {
                    let mut item = |item: &Item| match item {
                        Item::One(node) => self.node(node, 0),
                        Item::Spread(node) => format!("...{}", self.node(node, 0)),
                    };
                    let items: Vec<_> = items.iter().map(&mut item).collect();
                    format!("[{}]", items.join(", "))
                }
                Expr::Object(members) => {
                    let members: Vec<_> =
                        members.iter().map(|member| self.member(member)).collect();
                    format!("{{{}}}", members.join(", "))
                }
                Expr::Meta(meta) => {
                    let known = META.iter().find(|(_, known)| known == meta);
                    known.expect("a known one").0.to_owned()
                }
                Expr::Name(at) => self.names[*at].clone(),
                Expr::Chain(first, links) => {
                    let mut text = self.node(first, 10);
                    for link in links {
                        text += &self.link(link);
                    }
                    text
                }
                Expr::Not(node) => format!("!{}", self.node(node, 8)),
                Expr::Negative(node) => {
                    let node = self.node(node, 8);
                    let blank = if node.starts_with('-') { " " } else { "" };
                    format!("-{blank}{node}")
                }
                Expr::Calculation(first, others) => {
                    let least = level(node) + 1;
                    let mut text = self.node(first, least);
                    for (operator, other) in others {
                        let operator = match operator {
                            Arithmetic::Add => "+",
                            Arithmetic::Subtract => "-",
                            Arithmetic::Multiply => "*",
                            Arithmetic::Divide => "/",
                            Arithmetic::Remainder => "%",
                        };
                        text += &format!(" {operator} {}", self.node(other, least));
                    }
                    text
                }
                Expr::Test(test, sides) => {
                    let test = match test {
                        Test::Equal => " == ",
                        Test::NotEqual => " != ",
                        Test::Less => " < ",
                        Test::LessOrEqual => " <= ",
                        Test::Greater => " > ",
                        Test::GreaterOrEqual => " >= ",
                        Test::In => " in ",
                    };
                    self.nodes(&sides[..], level(node) + 1, test)
                }
                Expr::And(parts) => self.nodes(parts, 4, " && "),
                Expr::Or(parts) => self.nodes(parts, 3, " || "),
                Expr::Else(parts) => self.nodes(parts, 4, " ?? "),
                Expr::Choice(parts) => {
                    let condition = self.node(&parts[0], 1);
                    format!("{condition} ? {}", self.nodes(&parts[1..], 0, " : "))
                }
                Expr::Call(call, arguments) => {
                    let known = FUNCTIONS.iter().find(
                        |known| matches!(known.what, FunctionKind::Call(known) if known == *call),
                    );
                    let name = known.expect("a known one").name;
                    format!("{name}({})", self.nodes(arguments, 0, ", "))
                }
                Expr::Is(node, kind) => format!("is({}, \"{}\")", self.node(node, 0), kind.name()),
                Expr::Matches(pattern, node) => {
                    format!("{pattern:?}.test({})", self.node(node, 0))
                }
            }
        }

        fn part(&mut self, part: &Part) -> String {
            match part {
                Part::Text(text) => {
                    let text = text.replace('\\', "\\\\").replace('`', "\\`");
                    text.replace('$', "\\$")
                }
                Part::Value(node) => format!("${{{}}}", self.node(node, 0)),
            }
        }

        fn member(&mut self, member: &Member) -> String {
            match member {
                Member::Named(name, node) => {
                    let value = self.node(node, 0);
                    if value == *name && matches!(node.expr, Expr::Name(_)) {
                        value
                    } else if is_plain(name) {
                        format!("{name}: {value}")
                    } else {
                        format!("{}: {value}", quoted(name))
                    }
                }
                Member::Spread(node) => format!("...{}", self.node(node, 0)),
            }
        }

        fn link(&mut self, link: &Link) -> String {
            let name_of = |wanted: &dyn Fn(MethodKind) -> bool| {
                let known = METHODS.iter().find(|method| wanted(method.what));
                known.expect("a known one").name
            };
            match &link.kind {
                LinkKind::Member(name) if is_plain(name) => format!(".{name}"),
                LinkKind::Member(name) => format!("[{}]", quoted(name)),
                LinkKind::At(node) => format!("[{}]", self.node(node, 0)),
                LinkKind::Method(method, arguments) => {
                    let name =
                        name_of(&|kind| matches!(kind, MethodKind::Plain(kind) if kind == *method));
                    format!(".{name}({})", self.nodes(arguments, 0, ", "))
                }
                LinkKind::Each(each, function) => {
                    let name =
                        name_of(&|kind| matches!(kind, MethodKind::Each(kind) if kind == *each));
                    format!(".{name}({})", self.function(function))
                }
                LinkKind::Keep(keep, condition) => {
                    let name =
                        name_of(&|kind| matches!(kind, MethodKind::Keep(kind) if kind == *keep));
                    format!(".{name}({})", self.condition(condition))
                }
                LinkKind::Reduce(function, start) => {
                    let start = start.as_ref().map(|start| self.node(start, 0));
                    let start = start.map_or_else(String::new, |start| format!(", {start}"));
                    format!(".reduce({}{start})", self.function(function))
                }
            }
        }
    }

    // ---------------------------------------------------------- random trees

    /// Choices for a random tree. When there are no more, the first one is always taken, and
    /// that one ends the tree.
    struct Dice {
        choices: std::vec::IntoIter<u8>,
        /// The texts of the conditions so far.
        conditions: Vec<String>,
    }

    impl Dice {
        fn below(&mut self, count: usize) -> usize {
            usize::from(self.choices.next().unwrap_or(0)) % count
        }

        fn of<T: Copy>(&mut self, all: &[T]) -> T {
            all[self.below(all.len())]
        }

        fn many<T>(&mut self, least: usize, mut one: impl FnMut(&mut Self) -> T) -> Vec<T> {
            let count = least + self.below(3);
            (0..count).map(|_| one(self)).collect()
        }

        fn tree(&mut self) -> Tree {
            let mut looks = Looks::Record;
            let steps = self.many(1, |dice| {
                let does = match dice.below(3) {
                    0 => Does::Map(dice.function(1, 0, 4)),
                    1 => Does::Filter(Box::new(dice.condition(0, looks))),
                    _ => Does::FlatMap(dice.function(1, 0, 4)),
                };
                if !matches!(does, Does::Filter(_)) {
                    looks = Looks::Value;
                }
                Step {
                    does,
                    start: 0,
                    end: 0,
                }
            });
            Tree { steps }
        }

        /// One that sees so many names.
        fn condition(&mut self, names: usize, looks: Looks) -> Condition {
            let text = self.of(&[
                "a",
                "n0.a == n1",
                " any(n1[0], . > n0 and n2.b[*] == 1) ",
                "\")\" or not ((.n0) == 1)",
                "$record.n0 == n3.\"é\" and $line == 1",
                "n0",
            ]);
            // The names that the writer gives, the innermost first.
            let around: Vec<_> = (0..names).rev().map(|at| format!("n{at}")).collect();
            let around: Vec<_> = around.iter().map(String::as_str).collect();
            let whole = format!("({text})");
            let piece = inside::cut(&whole, 1, &mut Pattern::new);
            let inner = inside::read(&whole, &piece, &around, looks);
            self.conditions.push(text.to_owned());
            Condition {
                inner: inner.unwrap_or_else(|fault| panic!("{text}: {fault:?}")),
                patterns: Vec::new(),
                index: self.conditions.len() - 1,
                names,
                is_of_record: looks == Looks::Record,
            }
        }

        fn function(&mut self, own: usize, names: usize, depth: usize) -> Function {
            Function {
                names: own,
                body: Box::new(self.node(names + own, depth)),
            }
        }

        fn nodes(&mut self, least: usize, names: usize, depth: usize) -> Vec<Node> {
            self.many(least, |dice| dice.node(names, depth))
        }

        /// A node that sees so many names, with at most so many levels of others in it.
        fn node(&mut self, names: usize, depth: usize) -> Node {
            let expr = if depth == 0 {
                self.leaf(names)
            } else {
                self.expr(names, depth - 1)
            };
            Node {
                expr,
                start: 0,
                end: 0,
            }
        }

        fn leaf(&mut self, names: usize) -> Expr {
            match self.below(8) {
                0..=2 => Expr::Name(self.below(names)),
                3 => Expr::Number(Number::written(self.of(&["0", "7", "0.5", "1e21", "12"]))),
                4 => Expr::Text(
                    self.of(&["", "a", "é\"\\\n", "`${b}`", "string"])
                        .to_owned(),
                ),
                5 => self.of(&META.map(|(_, meta)| meta)).into(),
                6 => Expr::Boolean(self.below(2) == 0),
                _ if self.below(2) == 0 => Expr::Null,
                _ => Expr::Undefined,
            }
        }

        fn expr(&mut self, names: usize, depth: usize) -> Expr {
            use Arithmetic::{Add, Divide, Multiply, Remainder, Subtract};
            let member_names = ["a", "in", "$b", "n0", "map", "", "a b", "é"];
            match self.below(18) {
                0 => self.leaf(names),
                1 => {
                    let texts = ["a", "`", "$", "${", "\\", "\n\"'"];
                    let mut parts = Vec::new();
                    for _ in 0..self.below(4) {
                        if self.below(2) == 0 {
                            parts.push(Part::Text(self.of(&texts).to_owned()));
                        }
                        parts.push(Part::Value(self.node(names, depth)));
                    }
                    Expr::Template(parts)
                }
                2 => Expr::List(self.many(0, |dice| {
                    let node = dice.node(names, depth);
                    if dice.below(3) == 0 {
                        Item::Spread(node)
                    } else {
                        Item::One(node)
                    }
                })),
                3 => Expr::Object(self.many(0, |dice| {
                    let node = dice.node(names, depth);
                    if dice.below(3) == 0 {
                        Member::Spread(node)
                    } else {
                        Member::Named(dice.of(&member_names).to_owned(), node)
                    }
                })),
                4 => Expr::Not(Box::new(self.node(names, depth))),
                5 => Expr::Negative(Box::new(self.node(names, depth))),
                kind @ (6 | 7) => {
                    let operators: &[_] = if kind == 6 {
                        &[Add, Subtract]
                    } else {
                        &[Multiply, Divide, Remainder]
                    };
                    let first = Box::new(self.node(names, depth));
                    let others = self.many(1, |dice| (dice.of(operators), dice.node(names, depth)));
                    Expr::Calculation(first, others)
                }
                8 | 9 => {
                    let test = self.of(&[
                        Test::Equal,
                        Test::NotEqual,
                        Test::Less,
                        Test::LessOrEqual,
                        Test::Greater,
                        Test::GreaterOrEqual,
                        Test::In,
                    ]);
                    let sides = [self.node(names, depth), self.node(names, depth)];
                    Expr::Test(test, Box::new(sides))
                }
                10 => Expr::And(self.nodes(2, names, depth)),
                11 => Expr::Or(self.nodes(2, names, depth)),
                12 => Expr::Else(self.nodes(2, names, depth)),
                13 => Expr::Choice(Box::new([
                    self.node(names, depth),
                    self.node(names, depth),
                    self.node(names, depth),
                ])),
                14 => match self.of(&FUNCTIONS).what {
                    FunctionKind::Is => {
                        Expr::Is(Box::new(self.node(names, depth)), self.of(&Kind::ALL))
                    }
                    FunctionKind::Call(
                        call @ (super::super::tree::Call::MathMax
                        | super::super::tree::Call::MathMin),
                    ) => Expr::Call(call, self.nodes(1, names, depth)),
                    FunctionKind::Call(call) => Expr::Call(call, vec![self.node(names, depth)]),
                },
                15 => {
                    let source = self.of(&["a", "[/]\\/", "^\\d+$"]);
                    let pattern = Pattern::new(source, self.of(&["", "i", "ms"]));
                    let node = Box::new(self.node(names, depth));
                    Expr::Matches(pattern.expect("a pattern"), node)
                }
                _ => {
                    let first = Box::new(self.node(names, depth));
                    let links = self.many(1, |dice| Link {
                        kind: dice.link(names, depth, &member_names),
                        start: 0,
                        end: 0,
                    });
                    Expr::Chain(first, links)
                }
            }
        }

        fn link(&mut self, names: usize, depth: usize, member_names: &[&str]) -> LinkKind {
            match self.below(3) {
                0 => LinkKind::Member(self.of(member_names).to_owned()),
                1 => {
                    let conditions = self.conditions.len();
                    let node = self.node(names, depth);
                    match node.expr {
                        // These two are members.
                        Expr::Text(name) => LinkKind::Member(name),
                        Expr::Template(_) => {
                            // Its conditions go with it.
                            self.conditions.truncate(conditions);
                            LinkKind::Member("a".to_owned())
                        }
                        _ => LinkKind::At(node),
                    }
                }
                _ => {
                    let method = self.of(&METHODS);
                    match method.what {
                        MethodKind::Each(each) => {
                            let own = 1 + self.below(2);
                            LinkKind::Each(each, self.function(own, names, depth))
                        }
                        MethodKind::Keep(keep) => {
                            LinkKind::Keep(keep, Box::new(self.condition(names, Looks::Item)))
                        }
                        MethodKind::Reduce => {
                            let own = 2 + self.below(2);
                            let function = self.function(own, names, depth);
                            let start = (self.below(2) == 0).then(|| self.node(names, depth));
                            LinkKind::Reduce(function, start)
                        }
                        MethodKind::Plain(plain) => {
                            let most = method.most.min(3);
                            let count = method.least + self.below(most - method.least + 1);
                            let arguments = (0..count).map(|_| self.node(names, depth)).collect();
                            LinkKind::Method(plain, arguments)
                        }
                    }
                }
            }
        }
    }

    impl From<MetaField> for Expr {
        fn from(meta: MetaField) -> Self {
            Self::Meta(meta)
        }
    }

    fn check_a_random_tree(choices: Vec<u8>) -> Result<(), TestCaseError> {
        let mut dice = Dice {
            choices: choices.into_iter(),
            conditions: Vec::new(),
        };
        let made = dice.tree();
        let conditions = dice.conditions;
        let text = Writer::new(&conditions, false).tree(&made);
        let read = parse(&text, &tokens(&text));
        let read = read.map_err(|mistake| TestCaseError::fail(format!("{text}: {mistake:?}")))?;
        let [made, read] = [made, read].map(|tree| Writer::new(&conditions, true).tree(&tree));
        prop_assert_eq!(made, read, "{}", text);
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        // Four levels fit on the stack of any thread.
        #[test]
        fn what_is_written_back_is_read_again(choices in prop::collection::vec(any::<u8>(), 0..200)) {
            check_a_random_tree(choices)?;
        }
    }

    // ---------------------------------------------------------- the grammar

    #[test]
    fn operators_bind_as_in_javascript() {
        for (text, expected) in [
            ("a ?? (b && c)", "(a ?? (b && c))"),
            ("!a == b", "((!a) == b)"),
            (
                "-a * b + c < d == e && f || g",
                "(((((((-a) * b) + c) < d) == e) && f) || g)",
            ),
            ("a ? b : c ? d : e", "(a ? b : (c ? d : e))"),
            // Added.
            ("a ? b ? c : d : e", "(a ? (b ? c : d) : e)"),
            ("a - b - c + d", "(a - b - c + d)"),
            ("a / b * c % d", "(a / b * c % d)"),
            ("a - (b - c)", "(a - (b - c))"),
            ("a || b && c || d", "(a || (b && c) || d)"),
            ("a ?? b ?? c ? d : e", "((a ?? b ?? c) ? d : e)"),
            ("(a === b) !== c", "((a == b) != c)"),
            ("a < b !== c >= d", "((a < b) != (c >= d))"),
            ("\"k\" in a && b", "((\"k\" in a) && b)"),
            ("- - !a.b", "(-(-(!a.b)))"),
            ("a -b", "(a - b)"),
            ("a*-b", "(a * (-b))"),
            ("(((a)))", "a"),
        ] {
            let value = value(text);
            let mut writer = Writer {
                names: OUTSIDE.map(str::to_owned).to_vec(),
                conditions: &[],
                all: true,
            };
            assert_eq!(writer.node(&value, 0), expected, "{text}");
        }
    }

    #[test]
    fn a_node_has_its_place() {
        let text = "$ .map( r => [(r.a) + 1 , -r?.b [0] ] ) // é";
        let tree = tree(text);
        let step = &tree.steps[0];
        let source = |start: usize, end: usize| &text[start..end];
        assert_eq!(source(step.start, step.end), "map");
        let body = body(&tree, 0);
        assert_eq!(source(body.start, body.end), "[(r.a) + 1 , -r?.b [0] ]");
        fn walk(node: &Node, places: &mut Vec<(usize, usize)>) {
            places.push((node.start, node.end));
            if let Expr::Chain(_, links) = &node.expr {
                places.extend(links.iter().map(|link| (link.start, link.end)));
            }
            node.each_child(&mut |child| walk(child, places));
        }
        let mut places = Vec::new();
        walk(body, &mut places);
        let places: Vec<_> = places
            .into_iter()
            .map(|(start, end)| source(start, end))
            .collect();
        assert_eq!(
            places[1..],
            [
                "(r.a) + 1",
                "r.a",
                ".a",
                "r",
                "1",
                "-r?.b [0]",
                "r?.b [0]",
                "?.b",
                "[0]",
                "r",
                "0",
            ]
        );
    }

    #[test]
    fn names_are_found_from_the_inside() {
        fn names(node: &Node, found: &mut Vec<usize>) {
            if let Expr::Name(at) = node.expr {
                found.push(at);
            }
            node.each_child(&mut |child| names(child, found));
        }
        for (text, expected) in [
            (
                "$.map(r => r.a.map(r => r.b.map((x, i) => [r, x, i])))",
                &[0, 1, 1, 2, 3][..],
            ),
            // Behind the inner function the outer name holds again.
            ("$.map(r => [r.a.map(r => r), r])", &[0, 1, 0]),
            (
                "$.map(r => r.a.reduce((r, x, i) => [r, x, i], r))",
                &[0, 1, 2, 3, 0],
            ),
            ("$.map(a => a).map(b => ({b}))", &[0, 0]),
        ] {
            let mut found = Vec::new();
            for function in tree(text).steps.iter().filter_map(Step::function) {
                names(&function.body, &mut found);
            }
            assert_eq!(found, expected, "{text}");
        }
    }

    #[test]
    fn a_name_in_brackets_is_a_member() {
        for (text, member) in [
            ("a[\"a\"]", Some("a")),
            ("a['a']", Some("a")),
            ("a[`a`]", Some("a")),
            ("a[b]", None),
            ("a?.[\"a\"]", Some("a")),
            ("a?.a", Some("a")),
            // Added.
            ("a[``]", Some("")),
            ("a[\"\"]", Some("")),
            ("a[`${b}`]", None),
            ("a[0]", None),
            ("a[-1]", None),
            ("a.length", Some("length")),
            ("a.map", Some("map")),
            ("a.in", Some("in")),
            ("a.$line", Some("$line")),
        ] {
            let value = value(text);
            let Expr::Chain(_, links) = &value.expr else {
                panic!("{text} is no chain");
            };
            let found = match &links[..] {
                [
                    Link {
                        kind: LinkKind::Member(name),
                        ..
                    },
                ] => Some(&**name),
                [
                    Link {
                        kind: LinkKind::At(_),
                        ..
                    },
                ] => None,
                _ => panic!("{text} is something else"),
            };
            assert_eq!(found, member, "{text}");
        }
    }

    #[test]
    fn every_method_and_function_is_read() {
        /// The name of what stands in the tree, as `Debug` writes it.
        fn found(tree: &Tree) -> String {
            match &body(tree, 0).expr {
                Expr::Call(call, _) => format!("{call:?}"),
                Expr::Chain(_, links) => match &links[0].kind {
                    LinkKind::Method(method, _) => format!("{method:?}"),
                    LinkKind::Each(each, _) => format!("{each:?}"),
                    LinkKind::Keep(keep, _) => format!("{keep:?}"),
                    LinkKind::Reduce(..) => "Reduce".to_owned(),
                    _ => panic!("no method"),
                },
                _ => panic!("no call"),
            }
        }
        fn check<T>(called: &Called<T>, before: &str, first: &str) {
            let (name, least, most) = (called.name, called.least, called.most);
            // With the names that the writer gives.
            let text = |count: usize| {
                let mut arguments = vec![first];
                arguments.resize(count, "1");
                format!("$.map(n0 => {before}{name}({}))", arguments.join(", "))
            };
            for count in least..=most.min(5) {
                let tree = tree(&text(count));
                let conditions = [first.to_owned()];
                assert_eq!(Writer::new(&conditions, false).tree(&tree), text(count));
                let known = found(&tree);
                assert!(
                    known.eq_ignore_ascii_case(&name.replace('.', "")),
                    "{name}: {known}"
                );
            }
            // A comma may stand behind the last one.
            if most > 0 {
                tree(&text(most.min(5)).replace("))", ",))"));
            }
            let start = "$.map(n0 => ".len() + before.len();
            let place = Some((start, start + name.len()));
            let message = queries::function_signature(name, called.signature);
            let expected = (message.to_string(), place);
            if least > 0 && !first.contains("=>") {
                assert_eq!(error(&text(0)), expected);
            }
            if most < usize::MAX {
                assert_eq!(error(&text(most + 1)), expected);
            }
        }
        for method in &METHODS {
            let first = match method.what {
                MethodKind::Each(_) => "n1 => n1",
                // What does not fit there is a mistake of the condition.
                MethodKind::Keep(_) => continue,
                MethodKind::Reduce => "(n1, n2) => n1",
                MethodKind::Plain(_) => "n0",
            };
            check(method, "n0.", first);
        }
        for function in &FUNCTIONS {
            if matches!(function.what, FunctionKind::Call(_)) {
                check(function, "", "n0");
            }
        }
        for (name, keep) in [
            ("filter", Keep::Filter),
            ("some", Keep::Some),
            ("every", Keep::Every),
            ("find", Keep::Find),
        ] {
            let text = format!("$.map(n0 => n0.{name}(a == \")\"))");
            let tree = tree(&text);
            assert_eq!(found(&tree), format!("{keep:?}"));
            let conditions = ["a == \")\"".to_owned()];
            assert_eq!(Writer::new(&conditions, false).tree(&tree), text);
        }
        for kind in kinds() {
            let text = format!("$.map(n0 => is(n0, \"{kind}\"))");
            assert_eq!(Writer::new(&[], false).tree(&tree(&text)), text);
        }
    }

    /// Each name is looked for among those before it, and there can be tens of thousands.
    #[test]
    fn a_function_with_many_names_is_read_fast() {
        let names: Vec<_> = (0..38_000).map(|at| format!("a{at:x}Z")).collect();
        let all = names.join(",");
        with_a_stack(move || {
            let place = Some((7, 7 + all.len()));
            let one = queries::TAKES_ONE_NAME.to_string();
            assert_eq!(error(&format!("$.map(({all})=>1)")), (one, place));
            // A name that comes twice goes before their number.
            let twice = queries::name_twice("a0Z").to_string();
            let place = Some((8 + all.len(), 11 + all.len()));
            assert_eq!(error(&format!("$.map(({all},a0Z)=>1)")), (twice, place));
        });
    }

    // ---------------------------------------------------------- limits

    /// The message and the place of the error in a text, in UTF-16 units.
    fn error(text: &str) -> (String, Option<(usize, usize)>) {
        let error = compile(text).err();
        let QueryError { message, span } =
            error.unwrap_or_else(|| panic!("{text} must not be read"));
        (message.into(), span.map(|span| (span.start, span.end)))
    }

    const TOO_DEEP: &Text = &queries::NESTED_TOO_DEEPLY;

    #[test]
    fn a_deep_query_fits_the_stack() {
        with_a_stack(|| {
            for (open, inside, close, token) in [
                ("(", "r", ")", 0..1),
                ("[", "r", "]", 0..1),
                // An object needs parentheses behind `=>`, which are a level too.
                ("{a:", "r", "}", 0..1),
                ("!", "r", "", 0..1),
                ("`${", "r", "}`", 1..3),
                ("r.map(x => ", "r", ")", 5..6),
                // Added.
                ("r.some(true).map(x => ", "r", ")", 6..7),
                ("- ", "r", "", 0..1),
                ("r ? r : ", "r", "", 2..3),
                ("r ? ", "r", " : r", 2..3),
                ("r[", "r", "]", 1..2),
                ("Math.max(r, ", "r", ")", 8..9),
            ] {
                let is_object = open == "{a:";
                let (before, after, outside) = if is_object {
                    ("$.map(r => (", "))", 2)
                } else {
                    ("$.map(r => ", ")", 1)
                };
                let text = |levels: usize| {
                    let count = levels - outside;
                    format!(
                        "{before}{}{inside}{}{after}",
                        open.repeat(count),
                        close.repeat(count)
                    )
                };
                let query = compile(&text(200)).unwrap_or_else(|error| panic!("{open}: {error:?}"));
                let _ = query.columns();
                drop(query);
                let start = before.len() + open.len() * (200 - outside);
                let expected = Some((start + token.start, start + token.end));
                assert_eq!(
                    error(&text(201)),
                    (TOO_DEEP.to_string(), expected),
                    "{open}"
                );
                assert_eq!(
                    error(&text(5_000)),
                    (TOO_DEEP.to_string(), expected),
                    "{open}"
                );
            }
        });
    }

    /// A condition has levels of its own, and all of its call is one level of the query.
    #[test]
    fn a_deep_condition_in_a_deep_query_fits_the_stack() {
        with_a_stack(|| {
            // The step is the first level, and the call of the method the last one.
            let (open, close) = ("(".repeat(198), ")".repeat(198));
            let query = |condition: &str| format!("$.map(r => {open}[r].some({condition}){close})");
            for (open, inside, close) in [
                ("(", "a", ")"),
                ("not ", "a", ""),
                ("any(., ", "a", ")"),
                ("json(", "a", ")"),
                ("- ", "a", ""),
            ] {
                let deep = |levels: usize| {
                    let (open, close) = (open.repeat(levels), close.repeat(levels));
                    query(&format!("{open}{inside}{close}"))
                };
                let read = compile(&deep(200)).unwrap_or_else(|error| panic!("{open}: {error:?}"));
                let text = format!("{}1{}", "[".repeat(300), "]".repeat(300));
                let record = Candidate {
                    text: Some(text.as_bytes()),
                    bytes: text.len() as u64,
                    number: None,
                    key: None,
                };
                let ran = read.run(&record, &mut |_| Ok(()), &Cancel::new());
                assert!(matches!(ran, Ok(Ran::Done)), "{open}");
                let (message, place) = error(&deep(201));
                assert_eq!(message, filters::NESTED_TOO_DEEPLY.to_string(), "{open}");
                let start = query("").len() - "))".len() - 198 + 200 * open.len();
                assert_eq!(place.map(|place| place.0), Some(start), "{open}");
            }
        });
    }

    #[test]
    fn a_long_chain_is_flat() {
        const LONGEST: usize = 256 * 1024;
        for (before, link, after) in [
            ("$.map(r=>r", "+r", ")"),
            ("$.map(r=>r", "&&r", ")"),
            ("$.map(r=>r", "||r", ")"),
            ("$.map(r=>r", "??r", ")"),
            ("$.map(r=>r", ".a", ")"),
            ("$.map(r=>r", "[0]", ")"),
            ("$.map(r=>r", ".trim()", ")"),
            ("$", ".map(r=>r)", ""),
            ("$.map(r=>`", "${r}", "`)"),
            // Added.
            ("$.map(r=>r", "*r", ")"),
            ("$.map(r=>[r", ",r", "])"),
            ("$.map(r=>({a:r", ",a:r", "}))"),
            ("$.flatMap(r=>[{a:r}", ",{a:r}", "])"),
            ("$.flatMap(r=>[{a:r}]", ".slice()", ")"),
            ("$", ".filter(a)", ""),
            ("$.map(r=>r", ".filter(a)", ")"),
            ("$.map(r=>r.some(a", " and a", "))"),
        ] {
            let count = (LONGEST - before.len() - after.len()) / link.len();
            let text = format!("{before}{}{after}", link.repeat(count));
            with_a_stack(move || {
                let query = compile(&text).unwrap_or_else(|error| panic!("{link}: {error:?}"));
                let _ = (query.columns(), query.needs_whole_record());
                drop(query);
            });
        }
    }

    #[test]
    fn a_query_has_limits() {
        let longest = usize::try_from(QUERY_MAX_BYTES).expect("it is small");
        assert_eq!(longest, 256 * 1024);
        let query = "$.map(r => r)";
        // The limit counts bytes: an `é` has two.
        let text = format!("{query}//{}", "é".repeat((longest - query.len() - 2) / 2));
        let text = format!("{text}{}", " ".repeat(longest - text.len()));
        assert_eq!(text.len(), longest);
        assert!(compile(&text).is_ok());
        assert_eq!(
            error(&format!("{text} ")),
            (queries::TOO_LONG.to_string(), None)
        );

        let text = |count: usize| format!("$.map(r => [{}])", "/a/.test(r),".repeat(count));
        assert!(compile(&text(QUERY_PATTERNS_MAX)).is_ok());
        let start = "$.map(r => [".len() + 16 * "/a/.test(r),".len();
        let expected = queries::too_many_patterns(16).to_string();
        assert_eq!(error(&text(17)), (expected, Some((start, start + 3))));
    }

    // ---------------------------------------------------------- random text

    const QUERIES: [&str; 7] = [
        "$.map(r => r.id)",
        "$.filter(a == \"é😀\" and b matches /a+/i).map(r => ({...r, a: 1.5}))",
        "$.map(r => r.l.filter(any(., $index > r.n) or \"(\") ?.some( user.id == \")\" ))",
        "$.flatMap(r => r.items.map((i, n) => ({id: r.id, sku: i.sku, sum: i.qty * -n})))",
        "$.map(r => r.l.reduce((a, x) => a + x, 0) ?? `a${r.b ? \"}\" : 'c'}\\n`)",
        "$.map(r => [Math.max(1, 2, r.l[0]), is(r.a, \"string\"), $line, r?.[\"a\"]?.[0]])",
        "// a\n$ /* b */ .map(r => ({\"a b\": !r.a, r, c: Object.keys(r).length}))",
    ];

    fn check_any_text(text: &str) -> Result<(), TestCaseError> {
        let Err(QueryError { message, span }) = compile(text) else {
            return Ok(());
        };
        prop_assert!(!message.as_str().is_empty());
        let span = span.expect("it has a place");
        let units = text.encode_utf16().count();
        prop_assert!(
            span.start <= span.end && span.end <= units,
            "{text}: {span:?}"
        );
        let (line, column) = line_and_column(text, span.start);
        prop_assert!(line >= 1 && column >= 1);
        let _ = is_all(text);
        Ok(())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4_000))]

        #[test]
        fn nothing_ends_the_reader(
            pieces in prop::collection::vec(prop_oneof![
                4 => prop::sample::select(SYMBOLS).prop_map(str::to_owned),
                4 => prop::sample::select(&WORDS[..]).prop_map(str::to_owned),
                1 => any::<char>().prop_map(String::from),
            ], 0..25),
            at in any::<prop::sample::Index>(),
            query in prop::sample::select(&QUERIES[..]),
            put_in in prop::option::of(prop::sample::select(&['(', ')', '"', '`', '{', '}', ',', '.', '=', ' ', '/', 'x', '1', '$', '\\'][..])),
        ) {
            // Any text, the same as the body of a function, and a query with one character
            // that is another one or is not there.
            let any = pieces.join(" ");
            check_any_text(&any)?;
            check_any_text(&format!("$.map(r => {any})"))?;
            let characters: Vec<_> = query.chars().collect();
            let at = at.index(characters.len());
            let changed = characters[..at].iter().chain(put_in.iter()).chain(&characters[at + 1..]);
            check_any_text(&changed.collect::<String>())?;
        }
    }

    const WORDS: [&str; 28] = [
        ".filter(",
        ".some(",
        "a ==",
        "any(l,",
        "$index",
        "and",
        "$",
        "$.map(r =>",
        "r",
        "a",
        "x =>",
        "(a, b) =>",
        "(",
        ")",
        ".map(",
        ".reduce(",
        "is(",
        "Math.max(",
        "Number",
        "in",
        "typeof",
        "let",
        "null",
        "$line",
        "\"string\"",
        "`a${",
        "}`",
        "/a/.test(",
    ];

    // ---------------------------------------------------------- errors

    /// What the cases leave out. The place is that of the first `«…»`, which is taken out of
    /// the text; `«»` at the end is the end of the text.
    #[test]
    fn errors_that_no_case_shows() {
        let steps = queries::EXPECTED_STEP.as_str();
        let no_function = queries::EXPECTED_FUNCTION.as_str();
        let plain_names = queries::PLAIN_NAMES.as_str();
        let only = queries::FUNCTION_ONLY_IN_SHAPING.as_str();
        let set = queries::NOTHING_IS_SET.as_str();
        let kind_of = queries::USE_IS_NOT_TYPEOF.as_str();
        let pattern = queries::PATTERN_ONLY_IN_TEST.as_str();
        let no_statements = |word: &str| queries::statement(word).to_string();
        let hyphen = |word: &str, value: &str, name: &str| {
            queries::unknown_name_hyphen(name, value, word).to_string()
        };
        for (text, message) in [
            // Steps.
            ("«$line».map(r => r)", queries::EXPECTED_QUERY.as_str()),
            ("$«?.»map(r => r)", steps),
            ("$.«(»r => r)", steps),
            ("$.«$»(r => r)", queries::no_step("$").as_str()),
            (
                "$.map(r => r)«?.»map(r => r)",
                queries::after_the_end("?.").as_str(),
            ),
            ("$.map(r => r) «=» 1", queries::after_the_end("=").as_str()),
            ("$.map«;»", queries::unexpected(";").as_str()),
            ("$.map«|»", queries::unexpected("|").as_str()),
            ("$.map «=» r", set),
            ("$.map «r»", queries::missing("(").as_str()),
            ("$.map «typeof»", kind_of),
            ("$.map(«»", no_function),
            // Functions.
            ("$.map(«function» (r) { return r })", no_function),
            ("$.map(«let» => 1)", &no_statements("let")),
            ("$.map(«Number» + 1)", no_function),
            ("$.map(«Number».max)", no_function),
            (
                "$.map(r => «Number.max»)",
                queries::unknown_function_meant("Number", "Number.max").as_str(),
            ),
            (
                "$.map(r => «is.a»)",
                queries::unknown_function("is.a").as_str(),
            ),
            ("$.map(r => r.l.map(«async» x => x))", no_function),
            ("$.map(«Number»(1))", no_function),
            ("$.map(«Math».pow)", no_function),
            ("$.map(«...»f)", no_function),
            ("$.map(«typeof» r)", no_function),
            ("$.map(«is»)", queries::WRITE_A_FUNCTION.as_str()),
            (
                "$.map(r => r.l.reduce(«Math.max», 0))",
                queries::WRITE_A_FUNCTION.as_str(),
            ),
            ("$.map(r => r.l.map(«=» 1))", no_function),
            ("$.map(«$» => 1)", plain_names),
            ("$.map((r, «)» => 1)", plain_names),
            ("$.map(r => r.l.map((x«;» i) => 1))", plain_names),
            ("$.map(r => r.l.map((x«=»1) => x))", plain_names),
            ("$.map((r, «if») => 1)", &no_statements("if")),
            (
                "$.map(r => r.l.reduce((«a, b, c, d») => a))",
                queries::TAKES_RESULT_NAMES.as_str(),
            ),
            ("$.map(r => («)» => 1)", only),
            ("$.map(r => 1 + «x» => x)", only),
            (
                "$.map(r => «{»a} => 1)",
                queries::OBJECT_NEEDS_PARENTHESES.as_str(),
            ),
            ("$.map(r => Number(«x» => x))", only),
            // Operators.
            (
                "$.map(r => 1 < 2 «in» r)",
                queries::COMPARISONS_NEED_PARENTHESES.as_str(),
            ),
            (
                "$.map(r => r || r && r «??» r)",
                queries::else_needs_parentheses("&&").as_str(),
            ),
            (
                "$.map(r => r.a -«»",
                queries::expected_value_after("-").as_str(),
            ),
            (
                "$.map(r => «in» r)",
                queries::expected_value_after("=>").as_str(),
            ),
            ("$.map(r => r.a «--» r.b)", set),
            ("$.map(r => «=» 1)", set),
            ("$.map(r => r ? 1 «=» 2)", set),
            ("$.map(r => r«.»= 1)", queries::EXPECTED_NAME.as_str()),
            ("$.map(r => [1 «|» 2])", queries::unexpected("|").as_str()),
            ("$.map(r => r.a + «;»)", queries::unexpected(";").as_str()),
            ("$.map(r => (r.a «typeof»))", kind_of),
            ("$.map(r => `${r «instanceof» Array}`)", kind_of),
            ("$.map(r => r.a «if» r.b)", queries::missing(")").as_str()),
            (
                "$.map(r => r.a ? «:» 1)",
                queries::expected_value_after("?").as_str(),
            ),
            // Members and methods.
            ("$.map(r => r«?.»(1))", queries::EXPECTED_NAME.as_str()),
            ("$.map(r => r«.»[0])", queries::EXPECTED_NAME.as_str()),
            (
                "$.map(r => r[«»",
                queries::expected_value_after("[").as_str(),
            ),
            ("$.map(r => r[0«)»)", queries::missing("]").as_str()),
            // Texts and patterns.
            ("$.map(r => `${r«:»1}`)", queries::missing("}").as_str()),
            ("$.map(r => «/a/i»)", pattern),
            ("$.map(r => «/a/»?.test(r))", pattern),
            ("$.map(r => «/a/».exec(r))", pattern),
            ("$.map(r => «/a/».test)", pattern),
            (
                "$.map(r => /a/.«test»(r, 1))",
                queries::TEST_IS_WRITTEN.as_str(),
            ),
            // Lists and objects.
            (
                "$.map(r => [...«]»)",
                queries::expected_value_after("...").as_str(),
            ),
            (
                "$.map(r => [«»",
                queries::expected_value_after("[").as_str(),
            ),
            (
                "$.map(r => ({a: «}»))",
                queries::expected_value_after(":").as_str(),
            ),
            ("$.map(r => ({a «=» 1}))", set),
            ("$.map(r => ({«=» 1}))", set),
            ("$.map(r => ({a«(»b) {}}))", queries::missing(":").as_str()),
            ("$.map(r => ({«x»}))", queries::unknown_name("x").as_str()),
            (
                "$.map(r => ({«$foo»}))",
                queries::unknown_field("$line, $key, $bytes", "$foo").as_str(),
            ),
            (
                "$.map(r => ({\"$line\"«}»))",
                queries::missing(":").as_str(),
            ),
            ("$.map(r => ({let«,» r}))", queries::missing(":").as_str()),
            ("$.map(r => ({a: 1«»", queries::missing("}").as_str()),
            (
                "$.map(r => ({«/a/»: 1}))",
                queries::unexpected("/a/").as_str(),
            ),
            // Words.
            (
                "$.map(r => «r»(1))",
                queries::unknown_function("r").as_str(),
            ),
            (
                "$.map(r => «$foo»(1))",
                queries::unknown_field("$line, $key, $bytes", "$foo").as_str(),
            ),
            ("$.map(r => Number«[»0])", queries::missing("(").as_str()),
            (
                "$.map(r => «Math»?.floor(1))",
                queries::unknown_function("Math").as_str(),
            ),
            (
                "$.map(r => is(r, «`string`»))",
                queries::IS_NEEDS_TYPE.as_str(),
            ),
            ("$.map(r => is(«x» => 1, 2, 3))", only),
            (
                "$.map(r => is(r.a, «(\"string\")»))",
                queries::IS_NEEDS_TYPE.as_str(),
            ),
            (
                "$.map(r => is(r.a, «\"a\" + r.b»))",
                queries::IS_NEEDS_TYPE.as_str(),
            ),
            (
                "$.map(r => is([is(r, \"string\")], «\"strin\"»))",
                queries::unknown_type_meant("string", "strin").as_str(),
            ),
            ("$.map(r => («{a}») => 1)", only),
            ("$.map(r => r.trim()«(»1))", queries::missing(")").as_str()),
            // Names with a hyphen.
            (
                "$.map(r => r.x-«request»-id-2 + 1)",
                &hyphen("request", "r", "x-request-id-2"),
            ),
            ("$.map(r => r.l[0]?.a-«b»)", &hyphen("b", "r.l[0]", "a-b")),
            (
                "$.map(r => (r.a)\n .b-«c» -d)",
                &hyphen("c", "(r.a)\n ", "b-c"),
            ),
            (
                "$.map(r => r.trim()-«b»)",
                queries::unknown_name("b").as_str(),
            ),
            ("$.map(r => r.a-«b»-1.5)", &hyphen("b", "r", "a-b-1")),
            ("$.map(r => r .a-«b»- 1)", &hyphen("b", "r ", "a-b")),
            ("$.map(r => r-«b»)", queries::unknown_name("b").as_str()),
            ("$.map(r => r.a- «b»)", queries::unknown_name("b").as_str()),
        ] {
            let (before, rest) = text.split_once('«').expect("a place");
            let (inside, after) = rest.split_once('»').expect("its end");
            let start = before.encode_utf16().count();
            let place = Some((start, start + inside.encode_utf16().count()));
            let query = format!("{before}{inside}{after}");
            assert_eq!(error(&query), (message.to_owned(), place), "{query}");
        }
    }

    #[test]
    fn the_sound_queries_are_sound() {
        for query in QUERIES {
            assert!(compile(query).is_ok(), "{query}");
        }
    }
}
