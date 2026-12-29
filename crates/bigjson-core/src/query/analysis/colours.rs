//! The colour of each token (Queries reference, 2.2).

use std::ops::Range;

use super::super::hint::{is_group, is_keyword};
use super::super::lexer::{Lexeme, Lexical};
use super::super::{TextSpan, Token, TokenKind};

/// The tokens for the editor, with their places in UTF-16 units. The kind of each follows
/// from those around it alone, so a text that cannot be read has colours too.
pub(super) fn colours(text: &str, tokens: &[Lexeme]) -> Vec<Token> {
    let mut units = 0;
    let mut at = 0;
    let mut units_to = |end: usize| {
        units += text[at..end].encode_utf16().count();
        at = end;
        units
    };
    let is_comment = |token: &&Lexeme| matches!(token.kind, Lexical::Comment);
    let mut behind = tokens.iter().filter(|token| !is_comment(token)).peekable();
    let mut before = None;
    // Every closing bracket ends the last open one, whatever its kind is.
    let mut open = Vec::new();
    let mut coloured = Vec::with_capacity(tokens.len());
    let mut put = |place: Range<usize>, kind| {
        coloured.push(Token {
            span: TextSpan {
                start: units_to(place.start),
                end: units_to(place.end),
            },
            kind,
        });
    };
    for token in tokens {
        let kind = if is_comment(&token) {
            TokenKind::Comment
        } else {
            behind.next();
            let around = Around {
                before,
                behind: behind.peek().and_then(|token| symbol(token)),
                bracket: open.last().copied(),
            };
            before = symbol(token);
            match before {
                Some(bracket @ ("(" | "[" | "{" | "${")) => open.push(bracket),
                Some(")" | "]" | "}") => {
                    open.pop();
                }
                _ => {}
            }
            colour(&text[token.start..token.end], &token.kind, &around)
        };
        if let Lexical::Condition(cut) = &token.kind {
            // Those that conditions have.
            for (place, kind) in cut.piece.colours() {
                put(place, kind);
            }
        } else {
            put(token.start..token.end, kind);
        }
    }
    coloured
}

fn symbol(token: &Lexeme) -> Option<&'static str> {
    match token.kind {
        Lexical::Symbol(symbol) => Some(symbol),
        _ => None,
    }
}

/// The symbols beside a token, and the innermost open bracket.
struct Around {
    before: Option<&'static str>,
    behind: Option<&'static str>,
    bracket: Option<&'static str>,
}

fn colour(source: &str, kind: &Lexical, around: &Around) -> TokenKind {
    match kind {
        // Nobody asks for that of a condition.
        Lexical::Bad(_) | Lexical::Condition(_) => TokenKind::Error,
        Lexical::Comment => TokenKind::Comment,
        Lexical::Number(_) => TokenKind::Number,
        Lexical::Text(_) | Lexical::Characters { .. } => TokenKind::String,
        Lexical::Pattern(_) | Lexical::PatternLeft => TokenKind::Regex,
        Lexical::Symbol("." | "?.") => TokenKind::Dot,
        Lexical::Symbol("${" | "(" | ")" | "[" | "]" | "{" | "}" | "," | ":" | ";") => {
            TokenKind::Punctuation
        }
        Lexical::Symbol(_) => TokenKind::Operator,
        Lexical::Word => word(source, around),
    }
}

/// The first rule that fits counts.
fn word(word: &str, around: &Around) -> TokenKind {
    let is_member = matches!(around.before, Some("." | "?."));
    let is_name_in_object = around.bracket == Some("{")
        && matches!(around.before, Some("{" | ","))
        && around.behind == Some(":");
    match word {
        _ if is_member && around.behind == Some("(") => TokenKind::Function,
        _ if is_member || is_name_in_object => TokenKind::Field,
        _ if word.starts_with('$') => TokenKind::Meta,
        "true" | "false" => TokenKind::Boolean,
        "null" | "undefined" => TokenKind::Null,
        _ if is_keyword(word) => TokenKind::Keyword,
        "is" | "Number" | "String" => TokenKind::Function,
        _ if is_group(word) => TokenKind::Function,
        _ => TokenKind::Name,
    }
}
