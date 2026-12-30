//! The methods of texts (Queries reference, section 8). A character is a code point.

use std::borrow::Cow;
use std::rc::Rc;

use memchr::memmem;

use super::compare::position;
use super::got::Got;
use super::lists::range;
use super::read::{self, Text};
use super::work::{Res, Stop, TEXT_STEP_BYTES, Work};
use crate::query::Value;
use crate::query::lexer::is_space;
use crate::query::tree::Method;

pub(super) fn method<'a>(
    text: Text<'_, 'a>,
    method: Method,
    values: &[Got<'_, 'a>],
    work: &Work<'_>,
) -> Res<Value<'a>> {
    work.read(text.len())?;
    let missing = Ok(Value::Missing);
    // The arguments of all others but these are texts.
    match method {
        Method::Concat | Method::Join => return missing,
        Method::At => return character(&text, &values[0], work),
        Method::Slice => return slice(&text, values, work),
        Method::PadStart => return pad_start(text, values, work),
        _ => {}
    }
    let mut arguments = Vec::with_capacity(values.len());
    for value in values {
        let Some(argument) = read::text(value, work)? else {
            return missing;
        };
        arguments.push(argument);
    }
    match (method, &arguments[..]) {
        (Method::Includes, [part]) => {
            if part.len() > text.len() {
                return Ok(Value::Boolean(false));
            }
            // The search gets ready for all of it first.
            work.read(part.len())?;
            let found = memmem::find(text.as_bytes(), part.as_bytes());
            Ok(Value::Boolean(found.is_some()))
        }
        (Method::StartsWith, [start]) => Ok(Value::Boolean(text.starts_with(&**start))),
        (Method::EndsWith, [end]) => Ok(Value::Boolean(text.ends_with(&**end))),
        (Method::ToLowerCase, _) => change(&text, str::to_lowercase, work),
        (Method::ToUpperCase, _) => change(&text, str::to_uppercase, work),
        (Method::Trim, _) => {
            let start = text.len() - text.trim_start_matches(is_space).len();
            let trimmed = text[start..].trim_end_matches(is_space).len();
            if trimmed == text.len() {
                text.into_value(work)
            } else {
                text.part(start..start + trimmed, work)
            }
        }
        (Method::Split, [between]) => split(&text, between, work),
        (Method::ReplaceAll, [part, other]) => replace_all(&text, part, other, work),
        _ => missing,
    }
}

fn character<'a>(text: &Text<'_, 'a>, at: &Value<'_>, work: &Work<'_>) -> Res<Value<'a>> {
    let Some(at) = position(at, work)? else {
        return Ok(Value::Missing);
    };
    let distance = usize::try_from(at.unsigned_abs()).unwrap_or(usize::MAX);
    let mut characters = text.char_indices();
    let found = if at < 0 {
        characters.nth_back(distance - 1)
    } else {
        characters.nth(distance)
    };
    match found {
        Some((at, character)) => text.part(at..at + character.len_utf8(), work),
        None => Ok(Value::Missing),
    }
}

/// Where a character begins, or where the text ends.
fn place(text: &str, character: usize) -> usize {
    if text.is_ascii() {
        return character.min(text.len());
    }
    let mut characters = text.char_indices();
    characters.nth(character).map_or(text.len(), |(at, _)| at)
}

fn slice<'a>(text: &Text<'_, 'a>, values: &[Got<'_, 'a>], work: &Work<'_>) -> Res<Value<'a>> {
    let Some(range) = range(text.chars().count(), values, work)? else {
        return Ok(Value::Missing);
    };
    let start = place(text, range.start);
    let end = start + place(&text[start..], range.len());
    text.part(start..end, work)
}

fn pad_start<'a>(text: Text<'_, 'a>, values: &[Got<'_, 'a>], work: &Work<'_>) -> Res<Value<'a>> {
    let wanted = position(&values[0], work)?;
    let with = match values.get(1) {
        Some(value) => read::text(value, work)?,
        None => Some(Text::Long(" ")),
    };
    let (Some(wanted), Some(with)) = (wanted, with) else {
        return Ok(Value::Missing);
    };
    let wanted = usize::try_from(wanted.max(0)).unwrap_or(usize::MAX);
    let lacks = wanted.saturating_sub(text.chars().count());
    if lacks == 0 || with.is_empty() {
        return text.into_value(work);
    }
    work.read(with.len())?;
    let characters = with.chars().count();
    let (whole, rest) = (lacks / characters, lacks % characters);
    let rest = &with[..place(&with, rest)];
    // Counted before a byte is made: it can be more than there is.
    let length = whole.saturating_mul(with.len());
    let length = length.saturating_add(rest.len()).saturating_add(text.len());
    work.text(length)?;
    let mut made = String::with_capacity(length);
    if whole > 0 {
        made.push_str(&with);
        while made.len() < length - rest.len() - text.len() {
            let lacks = length - rest.len() - text.len() - made.len();
            made.extend_from_within(..made.len().min(lacks));
        }
    }
    made.push_str(rest);
    made.push_str(&text);
    Ok(Value::Text(Cow::Owned(made)))
}

/// So much of a text gets another case before the signal is asked again.
const PIECE_BYTES: usize = 1 << 20;

fn change<'a>(text: &str, change: fn(&str) -> String, work: &Work<'_>) -> Res<Value<'a>> {
    let made = change_by(PIECE_BYTES, text, change, work)?;
    Ok(Value::Text(Cow::Owned(made)))
}

/// Gives a text another case, piece by piece. The steps of all of it are counted before, so
/// nothing else asks for the signal until it is done.
fn change_by(
    most: usize,
    text: &str,
    change: impl Fn(&str) -> String,
    work: &Work<'_>,
) -> Res<String> {
    work.text(text.len())?;
    // Of all letters only this one looks at those around it.
    let has_sigma = text.len() > most && memmem::find(text.as_bytes(), "Σ".as_bytes()).is_some();
    let (first, mut rest) = text.split_at(piece(text, most, has_sigma));
    let mut made = change(first);
    made.reserve_exact(rest.len());
    // Some letters get longer. Whole steps of that are counted before the next piece is made,
    // so all pieces together cost what the text costs at once.
    let mut counted = 0;
    while !rest.is_empty() {
        let longer = made.len().saturating_sub(text.len());
        let whole = longer - longer % TEXT_STEP_BYTES as usize;
        work.text(whole - counted)?;
        counted = whole;
        if work.cancel().is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let (next, after) = rest.split_at(piece(rest, most, has_sigma));
        made.push_str(&change(next));
        rest = after;
    }
    work.text(made.len().saturating_sub(text.len()) - counted)?;
    Ok(made)
}

/// Where a piece ends whose letters change as they do within the whole text. A sigma looks over
/// marks such as `.` and `'` for the next letter, so where there is one a piece ends before a
/// character that ends a word for sure, and else it is longer.
fn piece(text: &str, most: usize, has_sigma: bool) -> usize {
    if text.len() <= most {
        return text.len();
    }
    let at = text.floor_char_boundary(most);
    if !has_sigma {
        return at;
    }
    let ends_a_word = |byte: &u8| matches!(byte, 0..=b' ' | b'"' | b',' | b'0'..=b'9');
    let end = text.as_bytes()[at..].iter().position(ends_a_word);
    end.map_or(text.len(), |more| at + more)
}

fn split<'a>(text: &Text<'_, 'a>, between: &str, work: &Work<'_>) -> Res<Value<'a>> {
    if between.len() > text.len() {
        return Ok(Value::List(Rc::new(vec![text.part(0..text.len(), work)?])));
    }
    // The search gets ready for all of it first.
    work.read(between.len())?;
    let mut parts = Vec::new();
    if between.is_empty() {
        let count = text.chars().count();
        work.spend_each(count)?;
        work.items(count)?;
        parts.reserve_exact(count);
        for (at, character) in text.char_indices() {
            parts.push(text.part(at..at + character.len_utf8(), work)?);
        }
    } else {
        let mut start = 0;
        for end in places(text, between).chain([text.len()]) {
            work.spend(1)?;
            work.items(1)?;
            parts.push(text.part(start..end, work)?);
            start = end + between.len();
        }
    }
    Ok(Value::List(Rc::new(parts)))
}

fn replace_all<'a>(text: &str, part: &str, other: &str, work: &Work<'_>) -> Res<Value<'a>> {
    if part.len() > text.len() {
        work.text(text.len())?;
        return Ok(Value::Text(Cow::Owned(text.to_owned())));
    }
    // The search gets ready for all of it first.
    work.read(part.len())?;
    if part.is_empty() {
        // It stands before each character and at the end.
        let count = text.chars().count() + 1;
        work.spend_each(count)?;
        work.text(text.len().saturating_add(count.saturating_mul(other.len())))?;
        return Ok(Value::Text(Cow::Owned(text.replace(part, other))));
    }
    let count = places(text, part).count();
    work.spend_each(count)?;
    let kept = text.len() - count * part.len();
    let length = kept.saturating_add(count.saturating_mul(other.len()));
    work.text(length)?;
    let mut made = String::with_capacity(length);
    let mut start = 0;
    for end in places(text, part) {
        made.push_str(&text[start..end]);
        made.push_str(other);
        start = end + part.len();
    }
    made.push_str(&text[start..]);
    Ok(Value::Text(Cow::Owned(made)))
}

/// Where a part that is not empty stands in a text, from the left and never over itself.
fn places(text: &str, part: &str) -> impl Iterator<Item = usize> {
    memmem::find_iter(text.as_bytes(), part.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use proptest::prelude::*;

    use super::super::work::{LIMITS, Limits};
    use super::*;
    use crate::cancel::Cancel;

    /// Every text of up to seven of these.
    #[test]
    fn a_text_in_pieces_changes_as_the_whole() {
        const LETTERS: [&str; 7] = ["Σ", "a", "'", " ", "\u{345}", "ß", "5"];
        let cancel = Cancel::new();
        let work = Work::new(&cancel, &LIMITS);
        for count in 0..=7 {
            for number in 0..LETTERS.len().pow(count) {
                let digits = (0..count).map(|at| number / LETTERS.len().pow(at) % LETTERS.len());
                let text: String = digits.map(|digit| LETTERS[digit]).collect();
                // The longer ones are many.
                let sizes = if count < 6 { 4..=9 } else { 5..=5 };
                for most in sizes {
                    for change in [str::to_lowercase, str::to_uppercase] {
                        let made = change_by(most, &text, change, &work);
                        assert_eq!(made, Ok(change(&text)), "{text:?} by {most}");
                    }
                }
            }
        }
    }

    /// Sigmas, marks that they look over, letters that get longer or shorter, letters with
    /// marks behind them, what half a surrogate pair is read as, and what ends a word.
    const SPECIAL: [&str; 22] = [
        "Σ", "σ", "ς", "İ", "ı", "ß", "ẞ", "ŉ", "ﬁ", "ΐ", "K", "Ⱥ", "e\u{301}", "\u{345}",
        "\u{fffd}", "\u{ad}", "'", ".", " ", "7", "a", "😀",
    ];

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4_000))]

        #[test]
        fn random_texts_in_pieces_change_as_the_whole(
            parts in prop::collection::vec(prop::sample::select(&SPECIAL[..]), 0..60),
            most in 4_usize..40,
        ) {
            let text = parts.concat();
            let cancel = Cancel::new();
            for change in [str::to_lowercase, str::to_uppercase] {
                let (whole, pieces) = (change(&text), Work::new(&cancel, &LIMITS));
                let made = change_by(most, &text, change, &pieces);
                prop_assert_eq!(made.as_ref(), Ok(&whole));
                // And they cost the same.
                let once = Work::new(&cancel, &LIMITS);
                change_by(usize::MAX, &text, change, &once).expect("nothing stops it");
                prop_assert_eq!(pieces.made(), once.made());
                prop_assert_eq!(pieces.counted(), once.counted());
            }
        }
    }

    /// Each of them at each place around the end of the first piece, as the program cuts it.
    #[test]
    fn letters_at_the_end_of_a_piece_change_as_in_the_whole() {
        let cancel = Cancel::new();
        let work = Work::new(&cancel, &LIMITS);
        let before = "b".repeat(PIECE_BYTES);
        for special in SPECIAL {
            for behind in ["", "c", "'c", " c", ".Σ Σ"] {
                for place in PIECE_BYTES - 5..=PIECE_BYTES + 1 {
                    let text = format!("{}{special}{behind}", &before[..place.min(PIECE_BYTES)]);
                    for change in [str::to_lowercase, str::to_uppercase] {
                        let made = change_by(PIECE_BYTES, &text, change, &work);
                        assert!(
                            made == Ok(change(&text)),
                            "{special:?} {behind:?} at {place}"
                        );
                    }
                }
            }
        }
    }

    /// A text that gets three times as long is stopped at its limit, and not when it is made.
    #[test]
    fn a_text_that_grows_stops_at_the_limit() {
        let text = "ΐ".repeat(1_000);
        let limits = Limits::new((text.len() as u64 + 640) / TEXT_STEP_BYTES, 0);
        let cancel = Cancel::new();
        let work = Work::new(&cancel, &limits);
        let made = Cell::new(0);
        let change = |piece: &str| {
            let upper = piece.to_uppercase();
            made.set(made.get() + upper.len());
            upper
        };
        let ended = change_by(64, &text, change, &work);
        assert_eq!(ended, Err(Stop::Failed));
        // One piece more at the most.
        let most = text.len() + 640 + 2 * 3 * 64;
        assert!(made.get() <= most, "{} of {most}", made.get());
    }

    /// Seen without a clock: once the signal is set, no other piece is begun.
    #[test]
    fn a_change_of_case_hears_the_signal() {
        for text in ["É".repeat(2 * PIECE_BYTES), "Σ ".repeat(2 * PIECE_BYTES)] {
            let cancel = Cancel::new();
            let work = Work::new(&cancel, &LIMITS);
            let largest = Cell::new(0);
            let begun = Cell::new(0);
            let change = |piece: &str| {
                largest.set(largest.get().max(piece.len()));
                begun.set(begun.get() + 1);
                if begun.get() == 2 {
                    cancel.cancel();
                }
                piece.to_lowercase()
            };
            let made = change_by(PIECE_BYTES, &text, change, &work);
            assert_eq!(made, Err(Stop::Cancelled));
            assert_eq!(begun.get(), 2);
            assert!(largest.get() <= PIECE_BYTES + 2, "{}", largest.get());
        }
    }
}
