//! A condition as levels of `and` and `or`, with one test in each row: what the filter popup
//! shows as a tree. It is cut from the tokens, so the parser and its tree know nothing of it.

use std::ops::Range;

use super::TextSpan;
use super::lexer::{Arithmetic, Comparison, Keyword, Lexeme, Lexical};
use crate::limits::FORM_NODES_MAX;

/// A node of a [`form`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    /// Where it stands, with its `not` and its parentheses. [`Part::Code`] stands without
    /// them, and so does a top that has nothing else.
    pub span: TextSpan,
    /// Whether its result is turned around.
    pub not: bool,
    /// What it is.
    pub part: Part,
}

/// What a node of a form is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// Two or more nodes, joined with `or`, else with `and`. Only the top can have fewer.
    Level {
        /// Joined with `or`.
        or: bool,
        /// In the order of the text.
        nodes: Vec<Form>,
    },
    /// One field, one comparison, and what it is compared with.
    Row {
        /// As it is written.
        field: TextSpan,
        /// Its word in the reference: `==` also for `=`.
        op: &'static str,
        /// What stands at the right. None for `exists` and `missing`.
        right: Vec<Operand>,
    },
    /// Everything else, as it is written.
    Code,
}

/// One value, or the field, at the right side of a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operand {
    /// Where it stands.
    pub span: TextSpan,
    /// What it is.
    pub is: OperandKind,
    /// The text without its quotes and escapes, for a text.
    pub text: Option<String>,
}

/// What an [`Operand`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum OperandKind {
    Text,
    Number,
    Boolean,
    Null,
    Date,
    Pattern,
    Kind,
    Field,
}

type Tokens = Range<usize>;

struct Cut<'a> {
    tokens: &'a [Lexeme],
    /// For each `(` and `[` the token that closes it, and for each other one itself.
    ends: Vec<usize>,
    /// Places in UTF-16 units of the start and the end of each token.
    units: Vec<TextSpan>,
    left: usize,
}

/// The form of the tokens of a text that compiles. `None`: too many nodes.
pub(super) fn form(tokens: &[Lexeme], units: Vec<TextSpan>) -> Option<Form> {
    let mut ends: Vec<_> = (0..tokens.len()).collect();
    let mut open = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Lexical::Punctuation('(' | '[') => open.push(at),
            Lexical::Punctuation(')' | ']') => {
                if let Some(start) = open.pop() {
                    ends[start] = at;
                }
            }
            _ => {}
        }
    }
    let mut cut = Cut {
        tokens,
        ends,
        units,
        left: FORM_NODES_MAX,
    };
    let top = cut.node(0..tokens.len())?;
    Some(match top.part {
        Part::Level { .. } => top,
        _ => Form {
            span: top.span,
            not: false,
            part: Part::Level {
                or: false,
                nodes: vec![top],
            },
        },
    })
}

impl Cut<'_> {
    fn is(&self, at: usize, keyword: Keyword) -> bool {
        matches!(self.tokens[at].kind, Lexical::Keyword(found) if found == keyword)
    }

    fn span(&self, tokens: &Tokens) -> TextSpan {
        TextSpan {
            start: self.units[tokens.start].start,
            end: self.units[tokens.end - 1].end,
        }
    }

    /// The parts between a keyword that stands in no bracket.
    fn split(&self, all: &Tokens, keyword: Keyword) -> Vec<Tokens> {
        let mut parts = Vec::new();
        let (mut start, mut at) = (all.start, all.start);
        while at < all.end {
            if self.is(at, keyword) {
                parts.push(start..at);
                start = at + 1;
            }
            at = self.ends[at] + 1;
        }
        parts.push(start..all.end);
        parts
    }

    fn node(&mut self, all: Tokens) -> Option<Form> {
        let span = self.span(&all);
        for (keyword, or) in [(Keyword::Or, true), (Keyword::And, false)] {
            let parts = self.split(&all, keyword);
            if parts.len() > 1 {
                self.count()?;
                let mut nodes = Vec::with_capacity(parts.len().min(FORM_NODES_MAX));
                for part in parts {
                    let node = self.node(part)?;
                    match node.part {
                        // Parentheses that change nothing.
                        Part::Level {
                            or: inner,
                            nodes: more,
                        } if inner == or && !node.not => {
                            nodes.extend(more);
                        }
                        _ => nodes.push(node),
                    }
                }
                let part = Part::Level { or, nodes };
                return Some(Form {
                    span,
                    not: false,
                    part,
                });
            }
        }
        let mut inner = all;
        let mut not = false;
        while self.is(inner.start, Keyword::Not) {
            inner.start += 1;
            not = !not;
        }
        let is_group = matches!(self.tokens[inner.start].kind, Lexical::Punctuation('('))
            && self.ends[inner.start] == inner.end - 1;
        if is_group {
            let node = self.node(inner.start + 1..inner.end - 1)?;
            // Code is what stands behind its `not` and inside of its parentheses.
            let span = if node.part == Part::Code {
                node.span
            } else {
                span
            };
            return Some(Form {
                span,
                not: node.not != not,
                ..node
            });
        }
        self.count()?;
        let part = self.row(&inner).unwrap_or(Part::Code);
        // The code of a `not` is what stands behind it.
        let span = if part == Part::Code {
            self.span(&inner)
        } else {
            span
        };
        Some(Form { span, not, part })
    }

    fn count(&mut self) -> Option<()> {
        self.left = self.left.checked_sub(1)?;
        Some(())
    }

    fn row(&self, all: &Tokens) -> Option<Part> {
        let first = &self.tokens[all.start].kind;
        if let Lexical::Function(name) = first {
            let op = match name.as_str() {
                "exists" => Some("exists"),
                "missing" => Some("missing"),
                _ => None,
            };
            if let Some(op) = op {
                // No path when something follows the call.
                let field = all.start + 2..all.end - 1;
                return self.is_path(&field).then(|| Part::Row {
                    field: self.span(&field),
                    op,
                    right: Vec::new(),
                });
            }
        }
        let mut at = all.start;
        let (op, width) = loop {
            if at >= all.end {
                return None;
            }
            if let Some(found) = self.operator(at) {
                break found;
            }
            at = self.ends[at] + 1;
        };
        let (field, right) = (all.start..at, at + width..all.end);
        if !self.is_field(&field) {
            return None;
        }
        let right = if op.ends_with("in") {
            self.list(&right)?
        } else {
            vec![self.operand(&right)?]
        };
        let field = self.span(&field);
        Some(Part::Row { field, op, right })
    }

    fn operator(&self, at: usize) -> Option<(&'static str, usize)> {
        let next = |keyword| at + 1 < self.tokens.len() && self.is(at + 1, keyword);
        Some(match self.tokens[at].kind {
            Lexical::Compare(comparison) => {
                let op = match comparison {
                    Comparison::Equal => "==",
                    Comparison::NotEqual => "!=",
                    Comparison::Greater => ">",
                    Comparison::GreaterOrEqual => ">=",
                    Comparison::Less => "<",
                    Comparison::LessOrEqual => "<=",
                };
                (op, 1)
            }
            Lexical::Keyword(Keyword::Not) if next(Keyword::In) => ("not in", 2), // not a text: the language
            Lexical::Keyword(Keyword::Is) if next(Keyword::Not) => ("is not", 2), // not a text: the language
            Lexical::Keyword(keyword) => {
                let op = match keyword {
                    Keyword::In => "in",
                    Keyword::Is => "is",
                    Keyword::Contains => "contains",
                    Keyword::Icontains => "icontains",
                    Keyword::Startswith => "startswith",
                    Keyword::Endswith => "endswith",
                    Keyword::Matches => "matches",
                    Keyword::And | Keyword::Or | Keyword::Not => return None,
                };
                (op, 1)
            }
            _ => return None,
        })
    }

    /// A path, a name with a `$`, or one function around one of them.
    fn is_field(&self, all: &Tokens) -> bool {
        if all.is_empty() {
            return false;
        }
        if let Lexical::Function(name) = &self.tokens[all.start].kind {
            // One with two arguments, or with something behind it, holds no path alone.
            return !matches!(name.as_str(), "exists" | "missing")
                && self.is_path(&(all.start + 2..all.end - 1));
        }
        self.is_path(all)
    }

    /// Whether the tokens are one path: nothing but names, dots and brackets that touch.
    fn is_path(&self, all: &Tokens) -> bool {
        let Some(first) = self.tokens.get(all.start).filter(|_| !all.is_empty()) else {
            return false;
        };
        matches!(
            first.kind,
            Lexical::Field(_) | Lexical::Dot | Lexical::Meta(_)
        ) && all.clone().skip(1).all(|at| {
            let in_brackets = matches!(
                self.tokens[at].kind,
                Lexical::Punctuation('*' | '[' | ']')
                    | Lexical::Number(_)
                    | Lexical::Calculate(Arithmetic::Subtract)
            );
            in_brackets
                || matches!(
                    self.tokens[at].kind,
                    Lexical::Field(_) | Lexical::Dot | Lexical::String(_)
                )
        }) && !all.clone().any(|at| {
            // A sign or a number outside of brackets is a calculation.
            let is_sign = matches!(self.tokens[at].kind, Lexical::Calculate(_));
            is_sign && !matches!(self.tokens[at - 1].kind, Lexical::Punctuation('['))
        })
    }

    fn list(&self, all: &Tokens) -> Option<Vec<Operand>> {
        let inner = all.start + 1..all.end - 1;
        let mut items = Vec::new();
        let mut start = inner.start;
        for at in inner.clone() {
            if matches!(self.tokens[at].kind, Lexical::Punctuation(',')) {
                items.push(self.operand(&(start..at))?);
                start = at + 1;
            }
        }
        if !inner.is_empty() {
            items.push(self.operand(&(start..inner.end))?);
        }
        Some(items)
    }

    fn operand(&self, all: &Tokens) -> Option<Operand> {
        let span = self.span(all);
        let one = &self.tokens[all.end - 1].kind;
        let is_signed = all.len() == 2
            && matches!(
                self.tokens[all.start].kind,
                Lexical::Calculate(Arithmetic::Subtract)
            );
        let is = match one {
            Lexical::Number(_) if is_signed || all.len() == 1 => OperandKind::Number,
            Lexical::String(_) if all.len() == 1 => OperandKind::Text,
            Lexical::Boolean(_) if all.len() == 1 => OperandKind::Boolean,
            Lexical::Null if all.len() == 1 => OperandKind::Null,
            Lexical::Date if all.len() == 1 => OperandKind::Date,
            Lexical::Regex(_) if all.len() == 1 => OperandKind::Pattern,
            Lexical::Kind(_) if all.len() == 1 => OperandKind::Kind,
            _ if self.is_field(all) => OperandKind::Field,
            _ => return None,
        };
        let text = match one {
            Lexical::String(text) if is == OperandKind::Text => Some(text.clone()),
            _ => None,
        };
        Some(Operand { span, is, text })
    }
}
