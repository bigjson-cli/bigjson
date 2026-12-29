//! What stands around each token of the text before the cursor.
//!
//! That text is unfinished nearly always, so it has no tree. The brackets and the arrows
//! tell enough: which bracket is open at a place, what is called with it, and which
//! functions the place lies in. Everything here is found with loops, because the text can
//! hold any number of brackets.

use super::super::hint::{
    Called, FUNCTIONS, FunctionKind, METHODS, MethodKind, is_group, is_keyword,
};
use super::super::lexer::{Lexeme, Lexical, tokens_before};
use super::work::count;

/// The text before the cursor.
pub(super) struct Structure<'a> {
    pub(super) text: &'a str,
    /// Without comments.
    tokens: Vec<Lexeme>,
    /// Whether the cursor stands in a comment that ends with its line.
    pub(super) is_in_comment: bool,
    /// For each token, and for the place behind the last one: the innermost bracket that is
    /// open there. A closing bracket has the one that it closes.
    around: Vec<Option<usize>>,
    /// For the same places: the `=>` of the innermost function whose body the place is in.
    arrows: Vec<Option<usize>>,
    /// For each `=>` the token behind the body of its function.
    ends: Vec<Option<usize>>,
    /// For each bracket the one that belongs to it.
    partners: Vec<Option<usize>>,
    /// How many commas stand directly in the innermost open bracket.
    pub(super) commas: usize,
}

/// A bracket that is open.
struct Open {
    at: usize,
    /// The run of characters that begins a template is a bracket too: `` ` ``.
    symbol: &'static str,
    /// The innermost function that the bracket itself is in.
    outer: Option<usize>,
    /// The function that is read, or the outer one.
    arrow: Option<usize>,
    commas: usize,
}

/// What stands before a `(`.
#[derive(Clone, Copy)]
pub(super) enum Callee {
    /// `.map(` behind the `$`: whether there is such a step.
    Step(bool),
    /// `None` for one that nobody knows.
    Method(Option<&'static Called<MethodKind>>),
    Function(Option<&'static Called<FunctionKind>>),
    /// `/…/.test(`.
    Test,
    /// Nothing is called: a value in parentheses, or the names of a function.
    Nothing,
}

/// One link of a chain, seen from its end.
pub(super) enum Link<'a> {
    /// `.a` or `["a"]`.
    Member(&'a str),
    /// A method, with the place of its `(`.
    Method(&'a str, usize),
    /// `[0]`.
    Other,
}

/// What a function is given for one of its names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// The name of a step.
    Record,
    Item,
    Position,
    Result,
}

/// A name of a function.
#[derive(Clone, Copy)]
pub(super) struct Name<'a> {
    pub(super) text: &'a str,
    pub(super) role: Role,
    /// The `(` of what the function is given to.
    pub(super) call: usize,
}

impl<'a> Structure<'a> {
    pub(super) fn new(text: &'a str) -> Self {
        let mut tokens = tokens_before(text);
        let is_in_comment = tokens.last().is_some_and(|last| {
            matches!(last.kind, Lexical::Comment)
                && last.end == text.len()
                && text[last.start..].starts_with("//")
        });
        tokens.retain(|token| !matches!(token.kind, Lexical::Comment));
        let count = tokens.len();
        let mut structure = Self {
            text,
            tokens,
            is_in_comment,
            around: Vec::with_capacity(count + 1),
            arrows: Vec::with_capacity(count + 1),
            ends: vec![None; count],
            partners: vec![None; count],
            commas: 0,
        };
        structure.find_brackets();
        structure
    }

    fn find_brackets(&mut self) {
        // The whole text is the outermost bracket.
        let mut top = Open::new(0, "", None);
        let mut open: Vec<Open> = Vec::new();
        // How many of them are `{` and `${`.
        let mut braces = 0;
        for at in 0..self.tokens.len() {
            count(1);
            let is_top = open.is_empty();
            let inner = open.last_mut().unwrap_or(&mut top);
            self.around.push((!is_top).then_some(inner.at));
            self.arrows.push(inner.arrow);
            let outer = inner.arrow;
            let is_in_template = inner.symbol == "`";
            let Some(symbol) = self.symbol(at) else {
                if is_in_template || self.source(at).starts_with('`') {
                    let is_first = !is_in_template;
                    match (is_first, self.ends_template(at, is_first)) {
                        (true, false) => open.push(Open::new(at, "`", outer)),
                        (false, true) => self.close(&mut open),
                        _ => {}
                    }
                }
                continue;
            };
            match symbol {
                "(" | "[" | "{" | "${" => {
                    braces += usize::from(matches!(symbol, "{" | "${"));
                    open.push(Open::new(at, symbol, outer));
                }
                ")" if inner.symbol == "(" => self.close(&mut open),
                "]" if inner.symbol == "[" => self.close(&mut open),
                // As the lexer has it: it ends the last `{` or `${`, whatever is open in it.
                // Nothing is looked for when there is none: each bracket is passed once.
                "}" if braces > 0 => {
                    braces -= 1;
                    while open
                        .pop_if(|open| !matches!(open.symbol, "{" | "${"))
                        .is_some()
                    {
                        count(1);
                    }
                    self.around[at] = open.last().map(|brace| brace.at);
                    self.close(&mut open);
                }
                "=>" if self.names_before(at).is_some() => inner.arrow = Some(at),
                "," => {
                    if inner.arrow != inner.outer
                        && let Some(arrow) = inner.arrow
                    {
                        self.ends[arrow] = Some(at);
                    }
                    inner.arrow = inner.outer;
                    inner.commas += 1;
                }
                _ => {}
            }
        }
        let inner = open.last().unwrap_or(&top);
        self.around.push((!open.is_empty()).then_some(inner.at));
        self.arrows.push(inner.arrow);
        self.commas = inner.commas;
    }

    /// The token whose place is asked for closes the last open bracket.
    fn close(&mut self, open: &mut Vec<Open>) {
        let closing = self.around.len() - 1;
        if let Some(open) = open.pop() {
            self.partners[open.at] = Some(closing);
            self.partners[closing] = Some(open.at);
            if open.arrow != open.outer
                && let Some(arrow) = open.arrow
            {
                self.ends[arrow] = Some(closing);
            }
        }
    }

    /// Whether a run of characters is the last one of its template.
    fn ends_template(&self, at: usize, is_first: bool) -> bool {
        if let Lexical::Characters { closes, .. } = self.tokens[at].kind {
            return closes;
        }
        // One with an escape that is not known, or no run at all: a template that is open
        // stays so.
        let mut bytes = self.source(at).bytes().skip(usize::from(is_first));
        while let Some(byte) = bytes.next() {
            match byte {
                b'\\' => {
                    bytes.next();
                }
                b'`' => return true,
                _ => {}
            }
        }
        false
    }

    // ----------------------------------------------------------------- tokens

    /// The number of tokens, which is also the place of the cursor.
    pub(super) fn len(&self) -> usize {
        self.tokens.len()
    }

    /// The condition that the text ends in: its token, which stands behind its `(`.
    pub(super) fn open_condition(&self) -> Option<usize> {
        let last = self.tokens.len().checked_sub(1)?;
        matches!(self.tokens[last].kind, Lexical::Condition(_)).then_some(last)
    }

    /// Where a token begins, in bytes.
    pub(super) fn start(&self, at: usize) -> usize {
        self.tokens[at].start
    }

    pub(super) fn token(&self, at: usize) -> Option<&Lexeme> {
        self.tokens.get(at)
    }

    pub(super) fn source(&self, at: usize) -> &'a str {
        let token = &self.tokens[at];
        &self.text[token.start..token.end]
    }

    pub(super) fn symbol(&self, at: usize) -> Option<&'static str> {
        match self.tokens.get(at)?.kind {
            Lexical::Symbol(symbol) => Some(symbol),
            _ => None,
        }
    }

    /// The symbol before a token.
    pub(super) fn symbol_before(&self, at: usize) -> Option<&'static str> {
        self.symbol(at.checked_sub(1)?)
    }

    /// The word at a place, unless it is a member.
    pub(super) fn word(&self, at: usize) -> Option<&'a str> {
        let is_word = matches!(self.tokens.get(at)?.kind, Lexical::Word);
        (is_word && !self.is_behind_a_dot(at)).then(|| self.source(at))
    }

    pub(super) fn is_behind_a_dot(&self, at: usize) -> bool {
        matches!(self.symbol_before(at), Some("." | "?."))
    }

    pub(super) fn partner(&self, at: usize) -> Option<usize> {
        self.partners[at]
    }

    /// The innermost bracket that is open before a token.
    pub(super) fn around(&self, at: usize) -> Option<usize> {
        self.around[at]
    }

    /// Whether a token ends a value, so that something can be done with it.
    pub(super) fn ends_a_value(&self, at: usize) -> bool {
        let Some(token) = self.tokens.get(at) else {
            return false;
        };
        match &token.kind {
            Lexical::Word => self.word(at).is_none_or(|word| !is_keyword(word)),
            Lexical::Number(_) | Lexical::Text(_) | Lexical::Pattern(_) | Lexical::PatternLeft => {
                true
            }
            Lexical::Characters { closes, .. } => *closes,
            Lexical::Symbol(symbol) => matches!(*symbol, ")" | "]" | "}"),
            Lexical::Comment | Lexical::Condition(_) | Lexical::Bad(_) => false,
        }
    }

    /// The name that a member of an object begins with.
    pub(super) fn name_in_object(&'a self, at: usize) -> Option<&'a str> {
        match &self.tokens.get(at)?.kind {
            Lexical::Word => Some(self.source(at)),
            Lexical::Text(name) => Some(name),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ calls

    /// Whether the text begins with `$` and a place is outside of every bracket: what is
    /// called there is a step.
    pub(super) fn is_behind_the_start(&self, at: usize) -> bool {
        self.around(at).is_none() && at > 0 && self.word(0) == Some("$")
    }

    /// Whether the step that is called at a place gets the record: whether all steps before it
    /// are filters.
    pub(super) fn gets_the_record(&self, call: usize) -> bool {
        let mut names = (0..call - 1).filter(|at| self.around(*at).is_none());
        names.all(|at| !self.is_behind_a_dot(at) || self.source(at) == "filter")
    }

    /// Whether a `[` begins a list. Behind a `.` it is nothing: a name is missing there.
    pub(super) fn is_list(&self, bracket: usize) -> bool {
        self.symbol(bracket) == Some("[")
            && !self.is_access(bracket)
            && self.symbol_before(bracket) != Some(".")
    }

    /// Whether a `[` reaches into a value and does not begin a list.
    pub(super) fn is_access(&self, bracket: usize) -> bool {
        self.symbol(bracket) == Some("[")
            && bracket > 0
            && (self.symbol(bracket - 1) == Some("?.") || self.ends_a_value(bracket - 1))
    }

    /// The last token of the value that a `[` reaches into.
    pub(super) fn accessed(&self, bracket: usize) -> Option<usize> {
        let before = bracket.checked_sub(1)?;
        if self.symbol(before) == Some("?.") {
            before.checked_sub(1)
        } else {
            Some(before)
        }
    }

    /// What is called with a `(`.
    pub(super) fn callee(&self, bracket: usize) -> Callee {
        let Some(name) = bracket.checked_sub(1) else {
            return Callee::Nothing;
        };
        if let Some(word) = self.word(name) {
            return if is_keyword(word) {
                Callee::Nothing
            } else {
                Callee::Function(function(word))
            };
        }
        if !matches!(self.tokens[name].kind, Lexical::Word) {
            // `(…)(` is nothing that can be called.
            return if self.ends_a_value(name) {
                Callee::Function(None)
            } else {
                Callee::Nothing
            };
        }
        let word = self.source(name);
        if self.is_behind_the_start(bracket) {
            return Callee::Step(matches!(word, "map" | "filter" | "flatMap"));
        }
        // Behind a dot.
        let Some(receiver) = name.checked_sub(2) else {
            return Callee::Method(None);
        };
        if let Some(group) = self.word(receiver).filter(|word| is_group(word)) {
            return Callee::Function(function_of(group, word));
        }
        if matches!(self.tokens[receiver].kind, Lexical::PatternLeft) {
            return Callee::Test;
        }
        Callee::Method(METHODS.iter().find(|method| method.name == word))
    }

    /// The link that a chain ends with, and the last token of what stands before it.
    /// `None` when the token ends something that is no link.
    pub(super) fn link(&'a self, last: usize) -> Option<(Link<'a>, usize)> {
        let token = &self.tokens[last];
        match token.kind {
            Lexical::Word if self.is_behind_a_dot(last) => {
                Some((Link::Member(self.source(last)), last.checked_sub(2)?))
            }
            Lexical::Symbol(")") => {
                let bracket = self.partner(last)?;
                let name = bracket.checked_sub(1)?;
                let is_method =
                    matches!(self.tokens[name].kind, Lexical::Word) && self.is_behind_a_dot(name);
                let receiver = name.checked_sub(2)?;
                is_method.then(|| (Link::Method(self.source(name), bracket), receiver))
            }
            Lexical::Symbol("]") => {
                let bracket = self.partner(last)?;
                if !self.is_access(bracket) {
                    return None;
                }
                let link = match &self.tokens[bracket + 1].kind {
                    Lexical::Text(name)
                    | Lexical::Characters {
                        text: name,
                        opens: true,
                        closes: true,
                    } if bracket + 2 == last => Link::Member(name),
                    _ => Link::Other,
                };
                Some((link, self.accessed(bracket)?))
            }
            _ => None,
        }
    }

    // -------------------------------------------------------------- functions

    /// The places of the first and behind the last token of the names before a `=>`, without
    /// their parentheses. `None` when there are none, or too many.
    fn names_before(&self, arrow: usize) -> Option<(usize, usize)> {
        let last = arrow.checked_sub(1)?;
        if self.word(last).is_some() {
            return Some((last, arrow));
        }
        let first = self.partner(last)?;
        let is_name = |at: usize| self.word(at).is_some() || self.symbol(at) == Some(",");
        // No function takes more than three, which have two commas between them.
        let is_names = self.symbol(first) == Some("(") && (2..=6).contains(&(last - first));
        (is_names && (first + 1..last).all(is_name)).then_some((first + 1, last))
    }

    /// The `=>` of the functions that a place is in, from the inside.
    pub(super) fn functions(&self, at: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(self.arrows[at], |arrow| {
            count(1);
            self.arrows[self.around(*arrow)?]
        })
    }

    /// The names of a function, in their order.
    pub(super) fn names(&self, arrow: usize) -> impl Iterator<Item = Name<'a>> {
        let names = self.names_before(arrow).zip(self.around(arrow));
        names.into_iter().flat_map(move |((first, end), call)| {
            use Role::{Item, Position, Record, Result};
            let roles: &'static [Role] = match self.callee(call) {
                Callee::Step(_) => &[Record],
                Callee::Method(Some(method)) => match method.what {
                    MethodKind::Each(_) => &[Item, Position],
                    MethodKind::Keep(_) => &[],
                    MethodKind::Reduce => &[Result, Item, Position],
                    MethodKind::Plain(_) => &[],
                },
                _ => &[],
            };
            // Only the first argument is a function.
            let is_first = first == call + 1 || first == call + 2;
            let roles = if is_first { roles } else { &[] };
            let names = (first..end).filter_map(|at| self.word(at));
            names
                .zip(roles)
                .map(move |(text, &role)| Name { text, role, call })
        })
    }

    /// The tokens of the body of the function that a call has as its first argument.
    pub(super) fn body(&self, call: usize) -> Option<(usize, usize)> {
        self.partner(call)?;
        let first = call + 1;
        let arrow = match self.partner(first) {
            Some(last) if self.symbol(first) == Some("(") => last + 1,
            _ => first + 1,
        };
        // One that has names and an end.
        Some((arrow + 1, (*self.ends.get(arrow)?)?))
    }

    /// Where the part of an object ends that begins at a token: at the next comma that stands
    /// directly in it, or at `end`. And how many tokens were looked at: what stands in inner
    /// brackets is passed over.
    pub(super) fn end_of_part(&self, first: usize, end: usize) -> (usize, usize) {
        let (mut at, mut steps) = (first, 0);
        while at < end && self.symbol(at) != Some(",") {
            count(1);
            steps += 1;
            at = self.partner(at).filter(|close| *close > at).unwrap_or(at) + 1;
        }
        (at.min(end), steps)
    }
}

impl Open {
    fn new(at: usize, symbol: &'static str, outer: Option<usize>) -> Self {
        Self {
            at,
            symbol,
            outer,
            arrow: outer,
            commas: 0,
        }
    }
}

fn function(name: &str) -> Option<&'static Called<FunctionKind>> {
    FUNCTIONS.iter().find(|function| function.name == name)
}

/// `Math` and `max`. The word can be as long as the text, so it is not copied.
fn function_of(group: &str, word: &str) -> Option<&'static Called<FunctionKind>> {
    FUNCTIONS.iter().find(|function| {
        let names = function.name.split_once('.');
        names == Some((group, word))
    })
}
